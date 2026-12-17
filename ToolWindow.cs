// SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Windows.Forms;

// WinGet is the only package manager used; nothing is installed without confirmation.
sealed class ToolWindow : Panel {
    sealed class Tool {
        public string Name, Exe, Id, VersionArg, Path, Version, Available;
        public bool Optional { get { return Name=="Deno"||Name=="Node.js"; } }
        public bool Usable, Managed, Update, Unknown, Portable;
        public Button Action; public Label Info, VersionLabel;
        public Tool(string name,string exe,string id,string arg){Name=name;Exe=exe;Id=id;VersionArg=arg;}
    }
    sealed class Result {public int Code=-1; public string Text="";public bool Timeout;}
    static Tool[] NewTools(){return new[]{new Tool("yt-dlp","yt-dlp.exe","yt-dlp.yt-dlp","--ignore-config --no-plugin-dirs --version"),new Tool("FFmpeg","ffmpeg.exe","Gyan.FFmpeg","-version"),new Tool("Deno","deno.exe","DenoLand.Deno","--version"),new Tool("Node.js","node.exe","OpenJS.NodeJS.LTS","--version")};}
    readonly Tool[] tools=NewTools();
    readonly Label summary=new Label(); readonly ThemedLogTextBox log=new ThemedLogTextBox(); readonly Button refresh=new RoundedButton();
    readonly ThemeProgress progress=new ThemeProgress(); readonly Label progressStatus=new Label(), transferStatus=new Label();
    readonly System.Windows.Forms.Timer transferTimer=new System.Windows.Forms.Timer{Interval=1000};
    readonly TransferTelemetry transfer=new TransferTelemetry();
    double stageStarted; bool downloadActive;
    bool working; string winget; bool catalogOk;
    readonly Button updateAll=new RoundedButton(); Tool activeTool;
    readonly Form owner;
    internal readonly SettingsPage Page=new SettingsPage();
    public event Action Changed;
    public bool Changing {get; private set;}
    public bool Checking {get{return working;}}
    public bool DownloaderPending {get;private set;}
    public bool LocalPending {get;private set;}
    public string Downloader {get;private set;}
    public string FFmpeg {get;private set;}
    public string Runtime {get;private set;}
    public int UpdateCount {get;private set;}
    public string UpdateKey {get;private set;}

    // This panel belongs to the main window for the entire session. Showing
    // Settings only attaches it to the dialog, even if a check is in progress.
    public ToolWindow(Form owner){
        this.owner=owner;
        Font=owner.Font;Dock=DockStyle.Fill;Visible=false;DownloaderPending=LocalPending=true;
        var top=new TableLayoutPanel{Dock=DockStyle.Top,Height=44,ColumnCount=3,RowCount=1,Margin=Padding.Empty};
        top.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));
        top.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute,104));
        top.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute,116));
        top.RowStyles.Add(new RowStyle(SizeType.Percent,100));
        summary.Dock=DockStyle.Fill;summary.TextAlign=ContentAlignment.MiddleLeft;summary.AutoEllipsis=true;
        refresh.Text="Check again";refresh.Dock=DockStyle.Fill;refresh.Click+=(s,e)=>Scan();
        updateAll.Text="Update all";updateAll.Dock=DockStyle.Fill;updateAll.Click+=(s,e)=>UpdateAll();
        top.Controls.Add(summary,0,0);top.Controls.Add(updateAll,1,0);top.Controls.Add(refresh,2,0);
        updateAll.Margin=refresh.Margin=new Padding(8,2,0,10);
        top.Padding=new Padding(0,0,SettingsPage.RightInset,0);
        Controls.Add(Page);Controls.Add(top);
        var root=new TableLayoutPanel{Dock=DockStyle.Top,AutoSize=true,AutoSizeMode=AutoSizeMode.GrowAndShrink,ColumnCount=1,RowCount=10};
        root.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));
        foreach(int h in new[]{46,58,58,58,58,28,106,26,12,26})root.RowStyles.Add(new RowStyle(SizeType.Absolute,h));
        var hint=new Label{Dock=DockStyle.Fill,TextAlign=ContentAlignment.MiddleLeft,Text="Some YouTube videos need a JavaScript runtime. Deno 2.3+ is preferred. Node.js 22+ also works. Only one is needed."};
        UiTheme.Role(hint,"muted");root.Controls.Add(hint,0,0);
        for(int i=0;i<tools.Length;i++){
            Tool tool=tools[i];var row=new TableLayoutPanel{Dock=DockStyle.Fill,ColumnCount=2,RowCount=2,Margin=new Padding(0,0,0,4)};row.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));row.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute,126));row.RowStyles.Add(new RowStyle(SizeType.Absolute,25));row.RowStyles.Add(new RowStyle(SizeType.Percent,100));
            var heading=new TableLayoutPanel{Dock=DockStyle.Fill,ColumnCount=2,RowCount=1,Margin=new Padding(0)};
            heading.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize));heading.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));heading.RowStyles.Add(new RowStyle(SizeType.Percent,100));
            heading.Controls.Add(new Label{Text=(tool.Name=="FFmpeg"?"FFmpeg + FFprobe":tool.Name)+(tool.Optional?"  ·  Optional":"  ·  Required"),Font=new Font(Font,FontStyle.Bold),AutoSize=true,Dock=DockStyle.Fill,TextAlign=ContentAlignment.MiddleLeft,Margin=new Padding(0)},0,0);
            tool.VersionLabel=new Label{Font=new Font(Font.FontFamily,8.5f),Dock=DockStyle.Fill,TextAlign=ContentAlignment.MiddleLeft,Margin=new Padding(8,0,0,0),AutoEllipsis=true};UiTheme.Role(tool.VersionLabel,"muted");heading.Controls.Add(tool.VersionLabel,1,0);row.Controls.Add(heading,0,0);
            tool.Info=new Label{Text="Checking…",Dock=DockStyle.Fill,Margin=new Padding(0),AutoEllipsis=true,TextAlign=ContentAlignment.TopLeft};row.Controls.Add(tool.Info,0,1);
            tool.Action=new RoundedButton{Text="Checking…",Enabled=false,Visible=false,Dock=DockStyle.Fill,Margin=new Padding(8,12,0,12)};row.Controls.Add(tool.Action,1,0);row.SetRowSpan(tool.Action,2);tool.Action.Click+=(s,e)=>ChangeTool(tool);root.Controls.Add(row,0,i+1);
        }
        root.Controls.Add(new Label{Text="Dependency details",Dock=DockStyle.Fill,TextAlign=ContentAlignment.MiddleLeft,Font=new Font(Font,FontStyle.Bold)},0,5);
        log.Dock=DockStyle.Fill;log.Multiline=true;log.ReadOnly=true;log.ScrollBars=ScrollBars.None;log.Font=new Font("Consolas",9);log.BackColor=UiTheme.Surface;log.WordWrap=true;root.Controls.Add(new ThemedLogPanel(log){Dock=DockStyle.Fill},0,6);
        progressStatus.Dock=DockStyle.Fill;progressStatus.TextAlign=ContentAlignment.MiddleLeft;progressStatus.AutoEllipsis=true;progressStatus.Text="Checking required tools…";UiTheme.Role(progressStatus,"muted");root.Controls.Add(progressStatus,0,7);
        progress.Dock=DockStyle.Fill;progress.Margin=new Padding(0,2,0,2);progress.AccessibleName="Dependency progress";root.Controls.Add(progress,0,8);
        transferStatus.Dock=DockStyle.Fill;transferStatus.TextAlign=ContentAlignment.MiddleLeft;transferStatus.AutoEllipsis=true;UiTheme.Role(transferStatus,"muted");root.Controls.Add(transferStatus,0,9);
        transferTimer.Tick+=(s,e)=>RefreshTransfer();Disposed+=(s,e)=>transferTimer.Dispose();
        Page.SetBody(root);
        refresh.Enabled=updateAll.Enabled=false;
    }
    void Notify(){if(Changed!=null)Changed();}
    void Busy(bool busy){
        working=busy;refresh.Enabled=!busy;
        updateAll.Enabled=!busy&&catalogOk&&winget!=null&&PendingUpdates().Length>0;
        foreach(Tool t in tools){
            t.Action.Enabled=t.Action.Visible=!busy&&ActionAllowed(t)&&(!t.Usable||!t.Update||t.Unknown);
        }
        if(!busy){
            activeTool=null;progress.Style=ProgressBarStyle.Blocks;transferTimer.Stop();transferStatus.Text="";
            Changing=false;
            var updates=PendingUpdates();UpdateCount=updates.Length;
            UpdateKey=String.Join("|",Array.ConvertAll(updates,t=>t.Id+":"+t.Available));
            PublishLocal();
        }else Notify();
    }
    void PublishLocal(){
        Downloader=tools[0].Usable?tools[0].Path:null;
        FFmpeg=tools[1].Usable?tools[1].Path:null;
        Runtime=SelectRuntime(tools[2].Usable?tools[2].Path:null,tools[3].Usable?tools[3].Path:null);
        DownloaderPending=LocalPending=false;Notify();
    }
    internal static string SelectRuntime(string deno,string node){
        return deno!=null?"deno:"+deno:node!=null?"node:"+node:null;
    }
    internal static bool CompatibleRuntime(string name,string line){
        string version=DisplayVersion(name,line);
        Version parsed;
        return Version.TryParse(version,out parsed)&&parsed.Build>=0&&parsed>=(name=="Deno"?new Version(2,3,0):new Version(22,0,0));
    }
    Tool[] PendingUpdates(){return Array.FindAll(tools,t=>t.Usable&&t.Managed&&t.Update);}
    // Only the compact version token belongs next to the name. The complete output remains in the log.
    internal static string DisplayVersion(string name,string raw){
        if(String.IsNullOrWhiteSpace(raw))return "";
        string pattern=name=="FFmpeg"?@"^ffmpeg\s+version\s+(\S+)":name=="Deno"?@"^deno\s+(\S+)":name=="Node.js"?@"^v(\d\S*)":@"^(\d\S*)";
        var m=Regex.Match(raw.Trim(),pattern,RegexOptions.IgnoreCase);if(!m.Success)return "Version unknown";
        string version=m.Groups[1].Value;if(name=="FFmpeg"){var release=Regex.Match(version,@"^n?(\d+(?:\.\d+)+)(?=$|[-+])");if(release.Success)version=release.Groups[1].Value;}
        return version.Length<=48?version:"Version unknown";
    }
    internal static string DependencyStatus(bool usable,bool present,bool update,bool unknown,bool managed,bool portable,string available){
        if(!usable)return present?"Needs repair or update":"Not installed";
        if(update)return "New version available"+(String.IsNullOrEmpty(available)?"":" — "+available);
        if(unknown||!managed||portable)return portable?"Installed locally — update manually":!managed?"Installed — update status unverified":"Update status unverified";
        return "Up to date";
    }
    void SetRowStatus(Tool t,string status,string role){if(t.Info.Text!=status)t.Info.Text=status;if(!String.Equals(t.Info.Tag as string,role,StringComparison.Ordinal)){UiTheme.Role(t.Info,role);UiTheme.ApplyControl(t.Info);}}
    void PublishRow(Tool t,bool checkedCatalog,string overrideStatus=null,string overrideRole=null){
        string version=t.Path==null?"":DisplayVersion(t.Name,t.Version);
        string status=overrideStatus??(t.Optional&&t.Path==null?"Not installed (optional)":checkedCatalog?DependencyStatus(t.Usable,t.Path!=null,t.Update,t.Unknown,t.Managed,t.Portable,t.Available):t.Usable?"Installed — checking updates…":t.Path==null?"Not installed":"Needs repair or update");
        string role=overrideRole??(t.Optional&&t.Path==null?"muted":status=="Up to date"?"success":!t.Usable||t.Update?"warning":t.Unknown?"muted":"");
        string action=t.Path!=null&&!t.Usable&&!t.Managed?"Options…":!t.Usable?(t.Path==null?"Install…":"Repair…"):t.Update?"Update…":t.Unknown?(t.Managed?"Try update…":t.Name=="yt-dlp"?"Self-update…":"Options…"):"No update";
        Post(()=>{t.VersionLabel.Text=version;SetRowStatus(t,status,role);t.Action.Text=action;});
    }
    static double Now(){return (double)Stopwatch.GetTimestamp()/Stopwatch.Frequency;}
    void Working(string text){progressStatus.Text=text;progress.Value=0;progress.Style=ProgressBarStyle.Marquee;stageStarted=Now();transfer.Reset();downloadActive=false;RefreshTransfer();transferTimer.Start();}
    void RefreshTransfer(){
        double now=Now();var elapsed=TimeSpan.FromSeconds(Math.Max(0,now-stageStarted));
        string time="Elapsed "+((int)elapsed.TotalMinutes).ToString("D2")+":"+elapsed.Seconds.ToString("D2");
        string text=time;
        if(transfer.HasSample){
            bool fresh=downloadActive&&transfer.Fresh(now);
            text=(fresh?"Downloaded ":"Last reported ")+TransferTelemetry.FormatBytes(transfer.Bytes)+" / "+TransferTelemetry.FormatBytes(transfer.Total);
            double rate;if(fresh&&transfer.TrySpeed(now,out rate))text+="   ·   ~"+TransferTelemetry.FormatBytes(rate)+"/s";
            text+="   ·   "+time;
        }else{text="Waiting for progress details   ·   "+time;}
        if(transferStatus.Text!=text)transferStatus.Text=text;
    }
    // WinGet console output is optional. Only recognize actual progress-bar lines,
    // never arbitrary percentages in package descriptions or installer logs.
    internal static bool TryWinGetProgress(string line,out int percent){double bytes,total;return TryWinGetProgress(line,out percent,out bytes,out total);}
    internal static bool TryWinGetProgress(string line,out int percent,out double bytes,out double totalBytes){
        percent=0;bytes=totalBytes=0;line=Clean(line);if(!Regex.IsMatch(line,@"[\u2580-\u259F]"))return false;
        var m=Regex.Match(line,@"(?<![\d.,-])(\d{1,3}(?:[.,]\d+)?)\s*%\s*$");double n;
        if(m.Success&&ParseAmount(m.Groups[1].Value,out n)&&n>=0&&n<=100){percent=(int)n;return true;}
        m=Regex.Match(line,@"(?i)(?<![\d.,-])(\d+(?:[.,]\d+)?)\s*(B|KB|MB|GB|TB|KiB|MiB|GiB|TiB)\s*/\s*(\d+(?:[.,]\d+)?)\s*(B|KB|MB|GB|TB|KiB|MiB|GiB|TiB)\s*$");double total;
        if(!m.Success||!ParseAmount(m.Groups[1].Value,out n)||!ParseAmount(m.Groups[3].Value,out total)||total<=0)return false;
        double b=n*Unit(m.Groups[2].Value),t=total*Unit(m.Groups[4].Value),ratio=b/t;
        if(Double.IsNaN(ratio)||Double.IsInfinity(b)||Double.IsInfinity(t)||ratio<0||ratio>1.01)return false;
        bytes=Math.Min(b,t);totalBytes=t;percent=Math.Min(100,(int)(ratio*100));return true;
    }
    static bool ParseAmount(string value,out double n){return Double.TryParse(value.Replace(',','.'),System.Globalization.NumberStyles.AllowDecimalPoint,System.Globalization.CultureInfo.InvariantCulture,out n);}
    static double Unit(string unit){int power="BKMGT".IndexOf(Char.ToUpperInvariant(unit[0]));return Math.Pow(1024,Math.Max(0,power));}
    void LiveWinGet(string line,string stage,double receivedAt,Tool t,string operation){
        if(activeTool!=t)return;
        int pct;double bytes,total;if(TryWinGetProgress(line,out pct,out bytes,out total)){
            progress.Style=ProgressBarStyle.Blocks;progress.Value=pct;SetRowStatus(t,total>0&&pct<100?"Downloading… "+pct+"%":total==0?operation+" "+pct+"%":operation,"");
            if(total>0){if(!downloadActive)transfer.Reset();downloadActive=true;transfer.Observe(bytes,total,receivedAt);progressStatus.Text=stage+(pct==100?" — Download reported complete":" — Downloading… "+pct+"%");}
            else{downloadActive=false;progressStatus.Text=stage+" — "+pct+"% (WinGet)";}
            RefreshTransfer();return;
        }
        string clean=Clean(line).Trim();if(clean.Length==0||Regex.IsMatch(clean,@"^[-\\|/]+$"))return;
        // A completed download is not a completed installation.
        downloadActive=false;SetRowStatus(t,operation,"");if(progress.Style!=ProgressBarStyle.Marquee){progress.Style=ProgressBarStyle.Marquee;progressStatus.Text=stage+" — processing…";}
        RefreshTransfer();Append(clean);
    }
    // Samples are timestamped on the reader thread, not when the UI queue drains.
    // WinGet reports rounded amounts; speed is an estimate, never network telemetry.
    internal sealed class TransferTelemetry {
        double anchorBytes,anchorTime,lastTime,lastGrowth,speed;
        internal double Bytes{get;private set;} internal double Total{get;private set;}
        internal bool HasSample{get;private set;}
        internal void Reset(){HasSample=false;Bytes=Total=anchorBytes=anchorTime=lastTime=lastGrowth=speed=0;}
        internal void Observe(double bytes,double total,double at){
            if(HasSample&&at<lastTime)return;
            if(!HasSample||total!=Total||bytes<Bytes||at-lastTime>5){Reset();HasSample=true;Bytes=anchorBytes=bytes;Total=total;lastTime=lastGrowth=anchorTime=at;return;}
            if(bytes>Bytes){if(at-lastGrowth>5){anchorBytes=bytes;anchorTime=at;speed=0;}lastGrowth=at;}
            Bytes=bytes;lastTime=at;
            if(at-anchorTime>=1&&bytes>anchorBytes){speed=(bytes-anchorBytes)/(at-anchorTime);anchorBytes=bytes;anchorTime=at;}
        }
        internal bool Fresh(double now){return HasSample&&now-lastTime<=5;}
        internal bool TrySpeed(double now,out double rate){rate=0;if(!Fresh(now)||now-lastGrowth>5||Bytes>=Total||speed<=0)return false;rate=speed;return true;}
        internal static string FormatBytes(double bytes){string[] units={"B","KiB","MiB","GiB","TiB"};int i=0;while(bytes>=1024&&i<units.Length-1){bytes/=1024;i++;}return bytes.ToString(i==0?"0":"0.##",System.Globalization.CultureInfo.InvariantCulture)+" "+units[i];}
    }
    internal static bool WinGetInstallAccepted(int code){return code==0||unchecked((uint)code)==0x8A15002Bu;}
    void UpdateAll(){
        if(working||winget==null)return;Tool[] list=PendingUpdates();if(list.Length==0)return;
        if(MessageBox.Show(this,"Update all dependencies with a verified WinGet update? Package and source agreements will be accepted. Windows may request permission.","Update dependencies",MessageBoxButtons.OKCancel,MessageBoxIcon.Question)!=DialogResult.OK)return;
        RunChanges(list);
    }
    void RunChanges(Tool[] list){
        Changing=true;Busy(true);summary.Text="Applying changes…";
        foreach(Tool t in list)SetRowStatus(t,"Pending","muted");
        ThreadPool.QueueUserWorkItem(delegate{
            try{
                bool accepted=true;
                for(int i=0;i<list.Length;i++){
                    Tool t=list[i];string stage=(i+1)+" of "+list.Length+" — "+t.Name;
                    string verb=t.Managed&&t.Usable?"upgrade":"install";
                    string operation=t.Usable?"Updating…":"Installing…";
                    string force=t.Managed&&!t.Usable?" --force":"";
                    string scope=verb=="install"&&!t.Managed?" --scope user":"";
                    Post(()=>{activeTool=t;SetRowStatus(t,operation,"");Working(stage+" — "+operation);Append(stage);});
                    var r=Run(winget,verb+" --id "+t.Id+" --exact --source winget --accept-source-agreements --accept-package-agreements --disable-interactivity --silent"+scope+force,900000,line=>{double at=Now();Post(()=>LiveWinGet(line,stage,at,t,operation));});
                    bool commandOk=!r.Timeout&&WinGetInstallAccepted(r.Code);if(!commandOk)accepted=false;
                    Post(()=>{activeTool=null;SetRowStatus(t,"Verifying installation…","");Working(stage+" — verifying…");Append(r.Timeout?"WinGet timed out.":"WinGet exit code: "+r.Code);});
                    CheckLocal(new[]{t},line=>Post(()=>Append(line)));
                    if(t.Usable)PublishRow(t,false,commandOk?"Installed — checking updates…":"Change not confirmed — checking version…",commandOk?"":"warning");
                    else PublishRow(t,false,"Installation not verified","error");
                    bool verifiedCatalog=CheckCatalog(new[]{t},winget,line=>Post(()=>Append(line)));
                    if(!t.Usable||!commandOk){accepted=false;PublishRow(t,true,t.Usable?"Change not confirmed — check again":"Installation not verified","error");}
                    else PublishRow(t,true);
                    // Do not infer update status from the installer return code alone.
                    if(!verifiedCatalog)catalogOk=false;
                }
                bool ready=Ready(tools),ok=accepted;
                Post(()=>{
                    summary.Text=ok?(ready?"Required tools ready":"Required tools need attention"):"Check changes in details";
                    progressStatus.Text=ok?(ready?"Required executables verified":"Required tools need attention"):"Dependency changes not fully verified";Busy(false);progress.Value=ok&&ready?100:0;
                });
            }catch(Exception ex){Post(()=>{foreach(Tool t in list)if(t==activeTool||t.Info.Text=="Pending"||t.Info.Text=="Verifying installation…"||t.Info.Text=="Installed — checking updates…")SetRowStatus(t,"Change not verified — check again","warning");Append(ex.Message);foreach(Tool t in list)t.Usable=false;summary.Text="Dependency changes failed. Retry or check again.";progressStatus.Text="Changes not verified";progress.Value=0;Busy(false);});}
        });
    }
    bool ActionAllowed(Tool t){
        if(t.Name=="Node.js"&&t.Path==null)return false;
        if(t.Name=="Deno"&&t.Path==null&&tools[3].Usable)return false;
        return !t.Usable||t.Update||t.Unknown;
    }
    void Append(string text){log.AppendBounded(text+Environment.NewLine,100000);}
    void Post(Action a){try{if(!owner.IsDisposed&&!owner.Disposing)owner.BeginInvoke(a);}catch(InvalidOperationException){}}
    // Capture stdout and stderr concurrently. No shell, no user-supplied arguments.
    static Result Run(string exe,string args,int timeout,Action<string> live){
        var r=new Result();if(exe==null){r.Text="Executable not found.";return r;}var b=new StringBuilder();
        bool stdoutDone=false,stderrDone=false;
        try{using(var p=new Process()){
            p.StartInfo=new ProcessStartInfo{FileName=exe,Arguments=args,UseShellExecute=false,CreateNoWindow=true,WindowStyle=ProcessWindowStyle.Hidden,RedirectStandardOutput=true,RedirectStandardError=true,WorkingDirectory=ProcessSupport.WorkingDirectory,StandardOutputEncoding=Encoding.UTF8,StandardErrorEncoding=Encoding.UTF8};
            Action<string,bool> receive=(line,stdout)=>{lock(b){if(line==null){if(stdout)stdoutDone=true;else stderrDone=true;Monitor.PulseAll(b);return;}if(b.Length<500000)b.AppendLine(line.Substring(0,Math.Min(8192,line.Length)));}if(live!=null)live(line.Substring(0,Math.Min(8192,line.Length)));};
            p.OutputDataReceived+=(sender,e)=>receive(e.Data,true);p.ErrorDataReceived+=(sender,e)=>receive(e.Data,false);
            p.Start();p.BeginOutputReadLine();p.BeginErrorReadLine();
            if(!p.WaitForExit(timeout>0?timeout:900000)){r.Timeout=true;ProcessSupport.StopTree(p);r.Text="Timed out.";return r;}
            // Some installers leave descendants holding the redirected pipes.
            // Bound the drain wait and mark the result unverified if EOF never arrives.
            var drain=Stopwatch.StartNew();lock(b){while(!stdoutDone||!stderrDone){int remaining=3000-(int)drain.ElapsedMilliseconds;if(remaining<=0)break;Monitor.Wait(b,remaining);}r.Text=b.ToString();if(!stdoutDone||!stderrDone){r.Timeout=true;return r;}}
            r.Code=p.ExitCode;
        }}catch(Exception ex){r.Text=ex.Message;}return r;
    }
    static string Clean(string s){return Regex.Replace(s,@"\x1B\[[0-?]*[ -/]*[@-~]","");}
    static bool HasId(Result r,string id){return r.Code==0&&Regex.IsMatch(Clean(r.Text),@"(?im)(?:^|\s)"+Regex.Escape(id)+@"(?:\s|$)");}
    static string FirstLine(string s){foreach(string line in s.Split(new[]{'\r','\n'},StringSplitOptions.RemoveEmptyEntries))if(line.Trim().Length>0)return line.Trim();return "Unknown version";}
    static bool NoMatches(Result r){return unchecked((uint)r.Code)==0x8A150014u;}
    // The local scan is independent of the catalog, so downloads need not wait for network checks.
    static void CheckLocal(Tool[] list,Action<string> report){
        foreach(Tool t in list){
            t.Path=MainWindow.FindTool(t.Exe);t.Version="";t.Available="";t.Usable=false;t.Managed=false;t.Update=false;t.Unknown=false;t.Portable=false;
            if(t.Path!=null){var result=Run(t.Path,t.VersionArg,8000,null);t.Usable=result.Code==0&&!result.Timeout;t.Version=FirstLine(result.Text);string local=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"tools")+Path.DirectorySeparatorChar;t.Portable=t.Path.StartsWith(local,StringComparison.OrdinalIgnoreCase);
                if(t.Usable&&t.Optional)t.Usable=CompatibleRuntime(t.Name,t.Version);
                if(t.Usable&&t.Name=="FFmpeg"){string probe=Path.Combine(Path.GetDirectoryName(t.Path),"ffprobe.exe");if(!File.Exists(probe)||Run(probe,"-version",8000,null).Code!=0){t.Usable=false;t.Version+="; ffprobe missing or unusable";}}
            }
            if(report!=null)report(t.Name+": "+(t.Path==null?"not found":t.Version+" | "+t.Path));
        }
    }
    static bool Ready(Tool[] list){foreach(Tool t in list)if(!t.Optional&&!t.Usable)return false;return true;}
    static bool CheckCatalog(Tool[] list,string winget,Action<string> report){
        var installed=Run(winget,"list --source winget --accept-source-agreements --disable-interactivity",22000,null);
        var updates=Run(winget,"list --upgrade-available --source winget --accept-source-agreements --disable-interactivity",22000,null);
        bool ok=(installed.Code==0||NoMatches(installed))&&(updates.Code==0||NoMatches(updates));
        foreach(Tool t in list){t.Managed=HasId(installed,t.Id)&&!t.Portable;t.Update=ok&&t.Managed&&HasId(updates,t.Id);if(t.Update){var m=Regex.Match(Clean(updates.Text),@"(?im)(?:^|\s)"+Regex.Escape(t.Id)+@"[ \t]+\S+[ \t]+(\S+)");if(m.Success)t.Available=m.Groups[1].Value;}t.Unknown=t.Usable&&(!ok||!t.Managed);}
        if(!ok&&report!=null)report("WinGet catalog check could not be verified. No update status is assumed.\r\n"+FirstLine(installed.Text)+"\r\n"+FirstLine(updates.Text));
        return ok;
    }
    public void Scan(){
        if(working)return;
        DownloaderPending=LocalPending=true;Runtime=null;Busy(true);Working("Checking installed tools…");summary.Text="Checking local versions…";
        log.Clear();
        foreach(Tool t in tools){SetRowStatus(t,"Checking…","muted");t.VersionLabel.Text="";}
        ThreadPool.QueueUserWorkItem(delegate{
            try{
                foreach(Tool t in tools){
                    Post(()=>progressStatus.Text="Checking "+t.Name+"…");
                    CheckLocal(new[]{t},line=>Post(()=>Append(line)));
                    PublishRow(t,false);
                    // Publish each verified path before probing optional runtimes.
                    string path=t.Usable?t.Path:null;
                    if(t==tools[0])Post(()=>{Downloader=path;DownloaderPending=false;Notify();});
                    if(t==tools[1])Post(()=>{FFmpeg=path;LocalPending=false;Notify();});
                }
                // The UI can use verified paths while WinGet still checks for updates.
                Post(()=>{PublishLocal();summary.Text="Checking for updates…";progressStatus.Text="Checking WinGet…";});
                winget=MainWindow.FindTool("winget.exe");
                catalogOk=CheckCatalog(tools,winget,line=>Post(()=>Append(line)));
                foreach(Tool t in tools)PublishRow(t,true);
                Post(()=>{
                    bool ready=Ready(tools);
                    summary.Text=!ready?"Required tools need attention":PendingUpdates().Length>0?"Updates available":"Required tools ready";
                    progressStatus.Text=catalogOk?"WinGet check complete":"WinGet updates could not be verified.";
                    progress.Value=ready?100:0;Busy(false);
                });
            }catch(Exception ex){Post(()=>{
                catalogOk=false;summary.Text="Check incomplete";progressStatus.Text="Select Check again to retry.";progress.Value=0;Append(ex.Message);
                foreach(Tool t in tools){if(LocalPending)t.Usable=false;t.Update=false;SetRowStatus(t,"Check incomplete","warning");}
                Busy(false);foreach(Tool t in tools)t.Action.Enabled=false;
            });}
        });
    }
    void ChangeTool(Tool t){
        if(working)return;
        if(!t.Managed&&t.Usable&&t.Name=="yt-dlp"&&t.Path!=null){
            if(MessageBox.Show(this,"Run the active yt-dlp executable's own stable-channel updater? It may refuse if installed by another package manager. The executable will only be replaced if yt-dlp supports self-updating.","Update yt-dlp",MessageBoxButtons.YesNo,MessageBoxIcon.Question)!=DialogResult.Yes)return;
            Changing=true;Busy(true);SetRowStatus(t,"Updating…","");Working("Updating yt-dlp…");summary.Text="Running yt-dlp self-update…";Append("yt-dlp --update");
            ThreadPool.QueueUserWorkItem(delegate{var r=Run(t.Path,"--ignore-config --no-plugin-dirs --update",600000,line=>Post(()=>Append(Clean(line))));Post(()=>{Append(r.Timeout?"Updater timed out; check the installed version before retrying.":"Updater exit code: "+r.Code);working=false;Changing=false;Scan();});});return;
        }
        if(t.Portable||(!t.Managed&&t.Path!=null)){
            string site=t.Name=="yt-dlp"?"https://github.com/yt-dlp/yt-dlp/releases":t.Name=="FFmpeg"?"https://www.gyan.dev/ffmpeg/builds/":t.Name=="Node.js"?"https://nodejs.org/en/download":"https://github.com/denoland/deno/releases";
            if(MessageBox.Show(this,"This executable is not confirmed to be managed by WinGet. Updating a different installation might not change the active tool. Open the official download page to update it manually?","Manual update",MessageBoxButtons.YesNo,MessageBoxIcon.Information)==DialogResult.Yes)try{using(var launched=Process.Start(new ProcessStartInfo(site){UseShellExecute=true})){} }catch(Exception ex){Append(ex.Message);}return;
        }
        if(winget==null){MessageBox.Show(this,"WinGet is unavailable. Install Microsoft App Installer or install the tools manually, then check again.","WinGet unavailable",MessageBoxButtons.OK,MessageBoxIcon.Information);return;}
        string verb=t.Managed&&t.Usable?"upgrade":"install";
        string force=t.Managed&&!t.Usable?" --force":"";
        if(MessageBox.Show(this,"Run WinGet to "+(force.Length>0?"reinstall":verb)+" "+t.Name+" from the winget catalog?\n\nThe installer may request additional permission. Package and source agreements will be accepted for this selected package.","Confirm tool change",MessageBoxButtons.YesNo,MessageBoxIcon.Question)!=DialogResult.Yes)return;
        RunChanges(new[]{t});
    }
}
