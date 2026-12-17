// SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Text;
using System.Text.RegularExpressions;
using System.Windows.Forms;

// Linkdrop: local, account-free front end for yt-dlp. No external .NET packages.
static class Program {
    // Per-user, per-interactive-session names remain stable across releases.
    static string InstanceName { get { return @"Local\Divemost.Linkdrop." + System.Security.Principal.WindowsIdentity.GetCurrent().User.Value; } }
    static string SetupMarker { get { return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"Linkdrop","setup-v1.complete"); } }
    [System.Runtime.InteropServices.DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr window);
    [System.Runtime.InteropServices.DllImport("user32.dll")] static extern bool FlashWindow(IntPtr window,bool invert);
    static void ActivateExisting(){
        Form window=Form.ActiveForm;
        if(window==null){foreach(Form form in Application.OpenForms)if(form.Visible&&!form.IsDisposed)window=form;}
        if(window==null)return;
        if(window.WindowState==FormWindowState.Minimized)window.WindowState=FormWindowState.Normal;
        window.Activate();
        if(!SetForegroundWindow(window.Handle))FlashWindow(window.Handle,true);
    }
    static bool HasCompletedSetup(){return File.Exists(SetupMarker);}
    static bool SaveCompletedSetup(){
        try{Directory.CreateDirectory(Path.GetDirectoryName(SetupMarker));File.WriteAllText(SetupMarker,"verified\r\n");return true;}
        catch(IOException){return false;}catch(UnauthorizedAccessException){return false;}catch(System.Security.SecurityException){return false;}
    }
    [STAThread] static void Main() {
        Application.EnableVisualStyles(); Application.SetCompatibleTextRenderingDefault(false); UiTheme.Load();
        // Create the activation event before taking the mutex, so a second launch
        // during initialization can signal the first without opening a second UI.
        try{
            using(var activate=new System.Threading.EventWaitHandle(false,System.Threading.EventResetMode.AutoReset,InstanceName+".activate"))
            using(var instance=new System.Threading.Mutex(false,InstanceName+".mutex")){
                bool owns=false;
                try{
                    try{owns=instance.WaitOne(0);}catch(System.Threading.AbandonedMutexException){owns=true;}
                    if(!owns){activate.Set();return;}
                    using(var activationTimer=new Timer{Interval=200}){
                        activationTimer.Tick+=(a,b)=>{if(activate.WaitOne(0))ActivateExisting();};
                        activationTimer.Start();
                        if(!HasCompletedSetup()){
                            using(var setup=new ToolWindow(true)){
                                if(setup.ShowDialog()!=DialogResult.OK || setup.AllUsable!=true)return;
                            }
                            if(!SaveCompletedSetup())MessageBox.Show("Setup completed, but Linkdrop could not save the setup marker. Setup will be checked again next time.","Linkdrop",MessageBoxButtons.OK,MessageBoxIcon.Warning);
                        }
                        // Subsequent launches verify tools on a worker thread. Download
                        // remains disabled until readiness is established independently.
                        using(var window=new MainWindow())Application.Run(window);
                    }
                }finally{if(owns)instance.ReleaseMutex();}
            }
        }catch(UnauthorizedAccessException){MessageBox.Show("Linkdrop could not acquire its single-instance lock. Close other copies and try again.","Linkdrop",MessageBoxButtons.OK,MessageBoxIcon.Warning);}
        catch(System.Threading.WaitHandleCannotBeOpenedException){MessageBox.Show("Linkdrop could not initialize its single-instance lock.","Linkdrop",MessageBoxButtons.OK,MessageBoxIcon.Warning);}
    }
}
sealed class MainWindow : Form {
    // The one place the app version lives in code; keep in step with VERSION.
    internal const string AppVersion="0.24.1";
    Color ink {get{return UiTheme.Text;}} Color muted {get{return UiTheme.Muted;}} Color teal {get{return UiTheme.Accent;}}
    readonly ToolTip appearanceTip = new ToolTip();
    readonly TextBox url = new TextBox(), folder = new TextBox();
    readonly ThemedLogTextBox log = new ThemedLogTextBox();
    readonly ComboBox mode = new RoundedCombo(), format = new RoundedCombo(), quality = new RoundedCombo();
    readonly SettingsButton settingsButton = new SettingsButton();
    readonly DetailsDisclosure detailsToggle = new DetailsDisclosure();
    TableLayoutPanel mainLayout; Panel detailsHost, mainHost; bool detailsVisible;
    int videoCodec=0, audioCodec=0;
    bool activeAuth;
    readonly Button start = new RoundedButton(), cancel = new RoundedButton(), browse = new RoundedButton(), paste = new RoundedButton();
    readonly Label state = new Label(), qualityLabel = new Label(), formatLabel = new Label(), detail = new Label();
    readonly ThemeProgress progress = new ThemeProgress();
    Process running; bool cancelled, closeAfterOperation, cancellationPending; int? deferredExit;
    readonly Timer outputTimer=new Timer{Interval=80};
    OperationOutput operationOutput; StringBuilder displayBatch; string ytdlp, ffmpeg, deno;
    
    bool toolsHealthy=false, localCheckPending=true, dependencyScanRunning=false;
    string dependencyStatus="Checking dependencies…";
    int pendingDependencyUpdates; string pendingUpdateKey, notifiedUpdateKey; bool dialogOpen;
    readonly Timer notificationTimer=new Timer{Interval=750};
    string selectedClient = "default", cookieFile = null;
    bool autoFallback = true, diagnostics = false, inspecting;
    readonly Queue<string> clients = new Queue<string>();
    string activeLink, activeTarget, activeClient;
    DownloadBatch batch;
    string cookieCopy;
    string browserSpec=null; bool testingAuth=false;
    string savedBrowserName;
    bool Authenticated {get{return cookieFile!=null||browserSpec!=null;}}
    string PreferencePath {get{return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"Linkdrop","browser-preference.txt");}}
    string[] ReadBrowserPreference(){try{return File.ReadAllLines(PreferencePath);}catch{return new string[0];}}

    // Only the explicitly selected method and path are persisted, never cookie values.
    void LoadSignIn(){
        try{using(var key=Microsoft.Win32.Registry.CurrentUser.OpenSubKey(@"Software\Linkdrop\SignIn")){
            if(key==null)return;var entry=key.GetValue("SelectionV2") as string[];
            string method=entry!=null&&entry.Length==2?entry[0]:entry==null?key.GetValue("Method","") as string:"none";
            string path=entry!=null&&entry.Length==2?entry[1]:entry==null?key.GetValue("Path","") as string:null;
            if(String.IsNullOrEmpty(path)||!Path.IsPathRooted(path))return;
            if(method=="file")cookieFile=path;
            else if(method=="Firefox"||method=="LibreWolf"){if(path.Contains("::"))return;savedBrowserName=method;browserSpec="firefox:"+path;}
        }}catch{}
    }
    void PersistSignIn(string method,string path){
        using(var key=Microsoft.Win32.Registry.CurrentUser.CreateSubKey(@"Software\Linkdrop\SignIn")){
            if(key==null)throw new IOException("Could not save sign-in settings.");
            // Store method and path together; revocation is one registry write.
            key.SetValue("SelectionV2",new[]{method,path??""},Microsoft.Win32.RegistryValueKind.MultiString);
            // Old releases may be used again; do not leave their previous authorization behind.
            try{key.SetValue("Method","none");key.DeleteValue("Path",false);}catch(System.Security.SecurityException){}catch(UnauthorizedAccessException){}catch(IOException){}
        }
    }
    static readonly string[] ClientIds = {"default","android_vr","web_embedded","mweb","web","tv","ios","android"};
    static readonly string[] ClientLabels = {"Automatic (yt-dlp default)","Android VR","Embedded web","Mobile web","Web","TV","iOS","Android"};
    public MainWindow() {
        Text = "Linkdrop "+AppVersion; Font = new Font("Segoe UI", 10f); ForeColor=ink;
        BackColor=UiTheme.Background; ClientSize=new Size(840, 590); MinimumSize=new Size(740, 520);
        AutoScaleMode=AutoScaleMode.Font; StartPosition=FormStartPosition.CenterScreen;
        var root=new TableLayoutPanel { Dock=DockStyle.None, Anchor=AnchorStyles.Top|AnchorStyles.Left, Padding=new Padding(26,22,26,18), ColumnCount=1, RowCount=14,AutoScroll=false,GrowStyle=TableLayoutPanelGrowStyle.FixedSize };
        root.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));
        mainHost=new Panel{Dock=DockStyle.Fill,Margin=Padding.Empty}; Controls.Add(mainHost);mainHost.Controls.Add(root);mainLayout=root;
        mainHost.Resize+=(a,b)=>CenterMainContent();LoadSignIn();
        int[] heights={50,34,24,38,28,24,38,24,38,32,0,28,0,42};
        for(int i=0;i<heights.Length;i++) root.RowStyles.Add(i==10?new RowStyle(SizeType.Percent,100):new RowStyle(SizeType.Absolute,heights[i]));
        var ownedIcon=System.Drawing.Icon.ExtractAssociatedIcon(Application.ExecutablePath);Icon=ownedIcon;Disposed+=(a,b)=>{if(ownedIcon!=null)ownedIcon.Dispose();};
        var brand=new TableLayoutPanel{Dock=DockStyle.Fill,ColumnCount=3,RowCount=1,Margin=new Padding(0)};
        brand.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute,58));brand.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));brand.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute,44));
        brand.RowStyles.Add(new RowStyle(SizeType.Percent,100));
        var mark=new CrispLogo{Dock=DockStyle.Fill,SizeMode=PictureBoxSizeMode.Zoom,Margin=new Padding(0,0,8,2)};
        using(var stream=System.Reflection.Assembly.GetExecutingAssembly().GetManifestResourceStream("Linkdrop.logo.png")){if(stream!=null)using(var image=Image.FromStream(stream))mark.Image=new Bitmap(image);}
        mark.Disposed+=(a,b)=>{if(mark.Image!=null)mark.Image.Dispose();};
        var head=LabelOf("Linkdrop",24f,true);brand.Controls.Add(mark,0,0);brand.Controls.Add(head,1,0);
        var headerActions=new FlowLayoutPanel{Dock=DockStyle.Fill,FlowDirection=FlowDirection.RightToLeft,WrapContents=false,Margin=Padding.Empty,Padding=new Padding(0,10,0,0),TabStop=false};
        StyleButton(settingsButton,"Settings",false);settingsButton.Dock=DockStyle.None;settingsButton.Size=new Size(32,28);settingsButton.Margin=Padding.Empty;settingsButton.TabIndex=0;
        appearanceTip.SetToolTip(settingsButton,"Settings");settingsButton.AccessibleDescription="Appearance, sign-in, advanced options and dependencies";
        settingsButton.Click+=(a,b)=>{dialogOpen=true;try{ShowSettings();}finally{dialogOpen=false;}};headerActions.Controls.Add(settingsButton);
        brand.Controls.Add(headerActions,2,0);root.Controls.Add(brand,0,0);
        var sub=LabelOf("Save video or audio from supported websites. YouTube sign-in is optional.",10f,false); UiTheme.Role(sub,"muted"); root.Controls.Add(sub,0,1);
        root.Controls.Add(LabelOf("Video links (separate with commas)",10f,true),0,2); url.Dock=DockStyle.Fill; url.Margin=new Padding(0,6,8,4);url.AccessibleName="Media links, separated by commas";url.MaxLength=65536;
        StyleButton(paste,"Paste",false); paste.Click+=(s,e)=>{try { if(Clipboard.ContainsText()) url.Text=Clipboard.GetText().Trim().Replace("\r\n",",").Replace("\r",",").Replace("\n",","); }catch(Exception ex){state.Text=ex.Message;} };
        paste.Margin=new Padding(6,4,0,4);root.Controls.Add(Line(new RoundedField(url),paste,88),0,3);
        root.Controls.Add(LabelOf("Download settings",10f,true),0,4);
        var labels=Three(); labels.Controls.Add(LabelOf("Content",10f,false),0,0); labels.Controls.Add(formatLabel,1,0); labels.Controls.Add(qualityLabel,2,0);
        formatLabel.Text="Format"; qualityLabel.Text="Quality"; foreach(Control c in labels.Controls) { c.Dock=DockStyle.Fill; ((Label)c).TextAlign=ContentAlignment.MiddleLeft;c.Margin=new Padding(0);c.Font=new Font("Segoe UI",10f);UiTheme.Role(c,"muted"); }
        var settings = Three(); SetupCombo(mode,new string[]{"Video + audio","Video only","Audio only"}); SetupCombo(format,new string[0]); SetupCombo(quality,new string[0]);
        mode.AccessibleName="Content";format.AccessibleName="Output format";quality.AccessibleName="Quality";settings.Controls.Add(mode,0,0); settings.Controls.Add(format,1,0); settings.Controls.Add(quality,2,0);quality.Margin=new Padding(0,4,0,4);
        // Use two rows in the root rather than compressing labels and controls.
        root.Controls.Add(labels,0,5); root.RowStyles[5].Height=24; root.Controls.Add(settings,0,6); root.RowStyles[6].Height=38;
        root.Controls.Add(LabelOf("Save to",10f,true),0,7); root.RowStyles[7].Height=24;
        folder.Text=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile),"Downloads"); folder.Dock=DockStyle.Fill; folder.Margin=new Padding(0,6,8,4);folder.AccessibleName="Download folder";
        StyleButton(browse,"Browse…",false); browse.Click+=(s,e)=>{using(var dlg=new FolderBrowserDialog()){dlg.Description="Select the download folder"; if(Directory.Exists(folder.Text))dlg.SelectedPath=folder.Text; if(dlg.ShowDialog(this)==DialogResult.OK)folder.Text=dlg.SelectedPath;}};
        browse.Margin=new Padding(6,4,0,4);root.Controls.Add(Line(new RoundedField(folder),browse,100),0,8); root.RowStyles[8].Height=38;
        // Keep progress and the compact task actions on one line, after the status and its explanation.
        var actions=new TableLayoutPanel {Dock=DockStyle.Fill, ColumnCount=3,RowCount=1,Margin=Padding.Empty};
        actions.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));
        actions.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute,106));actions.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute,148));actions.RowStyles.Add(new RowStyle(SizeType.Percent,100));
        StyleButton(cancel,"Cancel",false);cancel.Margin=new Padding(0,3,8,4);cancel.Enabled=false;cancel.TabIndex=0;
        StyleButton(start,"Download",true);start.Font=new Font(Font,FontStyle.Bold);start.TabIndex=1;
        start.Click+=(s,e)=>StartOperation(false);cancel.Click+=(s,e)=>CancelDownload();
        progress.Dock=DockStyle.Fill;progress.Margin=new Padding(0,2,18,2);actions.Controls.Add(progress,0,0);
        actions.Controls.Add(cancel,1,0);actions.Controls.Add(start,2,0);root.Controls.Add(actions,0,13);
        state.Text="Ready to download"; state.Dock=DockStyle.Fill; state.Font=new Font(Font,FontStyle.Bold); state.AutoEllipsis=true; state.TextAlign=ContentAlignment.MiddleLeft; state.TextChanged+=(s,e)=>UpdateStateColor();root.Controls.Add(state,0,11);
        // The explanation sits directly under the status line; its row collapses when empty.
        UiTheme.Role(detail,"muted");detail.Dock=DockStyle.Fill;detail.Margin=Padding.Empty;detail.TextAlign=ContentAlignment.MiddleLeft;detail.AutoEllipsis=true;root.Controls.Add(detail,0,12);
        detail.TextChanged+=(a,b)=>RefreshDetailLayout();
        detailsToggle.Dock=DockStyle.Fill;detailsToggle.Margin=Padding.Empty;detailsToggle.Click+=(s,e)=>SetDetails(!detailsVisible);root.Controls.Add(detailsToggle,0,9);
        log.Multiline=true; log.ReadOnly=true; log.ScrollBars=ScrollBars.None; log.WordWrap=true; log.Dock=DockStyle.Fill; log.BackColor=UiTheme.Surface; log.Font=new Font("Consolas",9f); log.Margin=new Padding(0,0,0,5); detailsHost=new Panel{Dock=DockStyle.Fill,Margin=Padding.Empty,Padding=new Padding(0,0,0,10),MinimumSize=Size.Empty};
        detailsHost.Controls.Add(new ThemedLogPanel(log){Dock=DockStyle.Fill});root.Controls.Add(detailsHost,0,10);detailsHost.Controls[0].Visible=false;
        mode.SelectedIndexChanged+=(s,e)=>SetFormats(); format.SelectedIndexChanged+=(s,e)=>SetQualities(); SetFormats(); RefreshTools(); Shown+=(s,e)=>StartBackgroundCheck();
        AcceptButton=start;
        foreach(Control child in root.Controls)child.TabIndex=root.GetRow(child);
        Shown+=(s,e)=>url.Focus();
        Disposed+=(s,e)=>{appearanceTip.Dispose();outputTimer.Dispose();notificationTimer.Dispose();};
        notificationTimer.Tick+=(s,e)=>NotifyDependencyUpdates();notificationTimer.Start();
        outputTimer.Tick+=(s,e)=>DrainOutput(256);
        Activated+=(s,e)=>{if(UiTheme.Refresh()){UiTheme.Apply(this);UpdateStateColor();}};
        UiTheme.Apply(this);UpdateStateColor(); Shown+=(s,e)=>{RefreshDetailLayout();SetDetails(false);};
        LocationChanged+=(s,e)=>CenterMainContent();
        FormClosing+=(s,e)=>{if(running==null){CleanupCookie();return;}e.Cancel=true;if(closeAfterOperation)return;
            if(MessageBox.Show(this,"An operation is running. Cancel it and close?","Linkdrop",MessageBoxButtons.YesNo,MessageBoxIcon.Question)!=DialogResult.Yes)return;
            closeAfterOperation=true;CancelDownload();};
    }
    void CenterMainContent(){
        if(mainHost==null||mainLayout==null||mainHost.ClientSize.Width<=0)return;
        // Font autoscaling has already scaled fixed rows. Use that same ratio
        // for the width cap, and work in the process's Windows logical space.
        double scale=mainLayout.RowStyles.Count>1?Math.Max(0.75,mainLayout.RowStyles[1].Height/34.0):1;
        double work=Screen.FromControl(this).WorkingArea.Width/scale;
        // 880 at 1080p, grows gently on wider logical desktops, capped at 1120.
        double limit=Math.Min(1120,880+Math.Max(0,work-1920)*0.20);
        int width=Math.Min(mainHost.ClientSize.Width,(int)Math.Round(limit*scale));
        // A collapsed log must not stretch the footer away from the inputs.
        int height=mainHost.ClientSize.Height;
        if(!detailsVisible&&mainLayout.RowStyles.Count==mainLayout.RowCount)height=Math.Min(height,MainFixedHeight());
        Rectangle bounds=new Rectangle((mainHost.ClientSize.Width-width)/2,0,width,Math.Max(0,height));
        if(mainLayout.Bounds!=bounds)mainLayout.Bounds=bounds;
    }
    int MainFixedHeight(){
        int height=mainLayout.Padding.Vertical;
        foreach(RowStyle row in mainLayout.RowStyles)if(row.SizeType==SizeType.Absolute)height+=(int)Math.Ceiling(row.Height);
        return height;
    }
    int MainTargetHeight(){return MainFixedHeight()+(detailsVisible?Math.Max(170,Font.Height*12):0);}
    void ConfigureMainMinimum(){
        // Reserve room for meaningful details when present, preserving the expanded log.
        int chrome=Height-ClientSize.Height;
        int work=Screen.FromControl(this).WorkingArea.Height;
        int fixedHeight=MainFixedHeight();
        int targetHeight=MainTargetHeight();
        mainLayout.AutoScroll=targetHeight+chrome>work-12;
        mainLayout.AutoScrollMinSize=mainLayout.AutoScroll?new Size(0,targetHeight):Size.Empty;
        MinimumSize=new Size(MinimumSize.Width,Math.Min(fixedHeight+chrome,Math.Max(1,work-12)));
    }
    const int DetailRow=12;
    void RefreshDetailLayout(){
        if(mainLayout==null||mainLayout.RowStyles.Count<=DetailRow)return;
        float height=String.IsNullOrWhiteSpace(detail.Text)?0:mainLayout.RowStyles[1].Height;
        if(mainLayout.RowStyles[DetailRow].Height==height)return;
        mainLayout.RowStyles[DetailRow].Height=height;
        // Resize with the row in both directions, so a cleared explanation
        // never leaves an empty band under the actions.
        if(Visible&&IsHandleCreated)SetDetails(detailsVisible);
        else{CenterMainContent();mainLayout.PerformLayout();}
    }
    void SetDetails(bool show){
        bool changed=detailsVisible!=show;detailsVisible=show;
        detailsToggle.Expanded=show;detailsHost.Controls[0].Visible=show;
        // Only the open log absorbs spare height; collapsed content remains compact.
        int maxHeight=Math.Max(1,Screen.FromControl(this).WorkingArea.Height-(Height-ClientSize.Height)-12);
        int targetHeight=MainTargetHeight();
        ConfigureMainMinimum();
        if(WindowState==FormWindowState.Normal){
            int desired=Math.Min(targetHeight,maxHeight);
            if(show){if(ClientSize.Height<desired)ClientSize=new Size(ClientSize.Width,desired);}
            else ClientSize=new Size(ClientSize.Width,desired);
        }
        CenterMainContent();
        mainLayout.PerformLayout();
        if(show&&changed)log.FollowEnd();
    }
    void UpdateStateColor(){string t=state.Text.ToLowerInvariant();string role=t.Contains("failed")||t.Contains("could not")||t.Contains("missing")||t.Contains("invalid")?"error":t.Contains("complete")||t.Contains("passed")?"success":t.Contains("cancelled")?"warning":"normal";UiTheme.Role(state,role);state.ForeColor=role=="error"?UiTheme.Error:role=="success"?UiTheme.Accent:role=="warning"?UiTheme.Warning:UiTheme.Text;}
    Label LabelOf(string t,float size,bool bold){return new Label{Text=t,Font=new Font("Segoe UI",Math.Max(10f,size),bold?FontStyle.Bold:FontStyle.Regular),Dock=DockStyle.Fill,TextAlign=ContentAlignment.MiddleLeft,Margin=new Padding(0),AutoEllipsis=true};}
    void StyleButton(Button b,string text,bool primary){b.Text=text;b.Dock=DockStyle.Fill;b.Margin=new Padding(primary?0:6,3,0,4);UiTheme.Role(b,primary?"primary":"secondary");b.Cursor=Cursors.Hand;}
    TableLayoutPanel Line(Control first,Control second,int w){var t=new TableLayoutPanel{Dock=DockStyle.Fill,Margin=new Padding(0),ColumnCount=2,RowCount=1};t.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));t.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute,w));t.RowStyles.Add(new RowStyle(SizeType.Percent,100));t.Controls.Add(first,0,0);t.Controls.Add(second,1,0);return t;}
    TableLayoutPanel Three(){var t=new TableLayoutPanel{Dock=DockStyle.Fill,Margin=new Padding(0),ColumnCount=3,RowCount=1};for(int i=0;i<3;i++)t.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100f/3));t.RowStyles.Add(new RowStyle(SizeType.Percent,100));return t;}
    void SetupCombo(ComboBox c,string[] items){c.DropDownStyle=ComboBoxStyle.DropDownList;c.Dock=DockStyle.Fill;c.Margin=new Padding(0,4,12,4);c.Items.AddRange(items);if(items.Length>0)c.SelectedIndex=0;}
    void Replace(ComboBox c,string[] items){c.BeginUpdate();try{c.Items.Clear();c.Items.AddRange(items);c.SelectedIndex=0;}finally{c.EndUpdate();}}
    void SetFormats(){Replace(format,mode.SelectedIndex==2?new string[]{"MP3","M4A","Opus","FLAC","WAV","Original audio"}:new string[]{"MP4","MKV"});}
    void SetQualities(){if(format.SelectedIndex<0)return;if(mode.SelectedIndex!=2){qualityLabel.Text="Maximum resolution";Replace(quality,new string[]{"Best available","2160p (4K)","1440p","1080p","720p","480p","360p"});}else{qualityLabel.Text="Encoding quality";bool lossless=format.Text=="FLAC"||format.Text=="WAV"||format.Text=="Original audio";Replace(quality,lossless?new string[]{"Source quality"}:new string[]{"Best (variable)","320 kbps","192 kbps","128 kbps"});} }
    internal static string FindTool(string name){var dirs=new List<string>(); dirs.Add(Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"tools")); string local=Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);dirs.Add(Path.Combine(local,@"Microsoft\WinGet\Links")); foreach(string scope in new string[]{Environment.GetEnvironmentVariable("PATH"),Environment.GetEnvironmentVariable("PATH",EnvironmentVariableTarget.User),Environment.GetEnvironmentVariable("PATH",EnvironmentVariableTarget.Machine)}) if(!String.IsNullOrEmpty(scope))dirs.AddRange(scope.Split(';'));foreach(string raw in dirs){try{string d=Environment.ExpandEnvironmentVariables(raw.Trim().Trim('"'));if(!Path.IsPathRooted(d))continue;string f=Path.Combine(d,name);if(File.Exists(f))return Path.GetFullPath(f);}catch{}}return null;}
    void RefreshTools(){
        if(running==null&&batch==null){ytdlp=FindTool("yt-dlp.exe"); ffmpeg=FindTool("ffmpeg.exe"); deno=FindTool("deno.exe");}
        start.Enabled=running==null&&!localCheckPending&&toolsHealthy&&ytdlp!=null&&ffmpeg!=null&&deno!=null;
        if(running==null&&localCheckPending){state.Text="Checking required tools…";detail.Text="You can paste links and choose settings in the meantime.";}
        else if(running==null&&!start.Enabled){state.Text="Required tools are missing or unusable";detail.Text="Open Settings > General > Manage dependencies to install or repair them.";}
        else if(running==null&&(state.Text=="Required tools are missing or unusable"||state.Text=="Checking required tools…")){state.Text="Ready to download";detail.Text="";}
    }
    void PostCheck(Action action){try{if(!IsDisposed&&!Disposing)BeginInvoke(action);}catch(InvalidOperationException){}}
    void StartBackgroundCheck(){
        if(dependencyScanRunning)return;
        dependencyScanRunning=true;localCheckPending=true;dependencyStatus="Checking dependencies…";RefreshTools();
        ToolWindow.BackgroundCheck(ready=>PostCheck(()=>{toolsHealthy=ready;localCheckPending=false;dependencyStatus=ready?"Tools ready; checking updates…":"Required tools need attention; checking updates…";RefreshTools();}),
            (status,updates,key)=>PostCheck(()=>{dependencyScanRunning=false;dependencyStatus=status;pendingDependencyUpdates=updates;pendingUpdateKey=key;RefreshTools();}));
    }
    void NotifyDependencyUpdates(){
        if(dialogOpen||running!=null||batch!=null||dependencyScanRunning||pendingDependencyUpdates<=0||String.IsNullOrEmpty(pendingUpdateKey)||pendingUpdateKey==notifiedUpdateKey||Form.ActiveForm!=this)return;
        notifiedUpdateKey=pendingUpdateKey;dialogOpen=true;
        try{using(var notice=new Form{Text="Linkdrop — Dependency updates",Font=Font,ClientSize=new Size(420,170),FormBorderStyle=FormBorderStyle.FixedDialog,StartPosition=FormStartPosition.CenterParent,MinimizeBox=false,MaximizeBox=false,ShowInTaskbar=false}){
            var panel=new TableLayoutPanel{Dock=DockStyle.Fill,Padding=new Padding(20),ColumnCount=1,RowCount=3};panel.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));panel.RowStyles.Add(new RowStyle(SizeType.Absolute,30));panel.RowStyles.Add(new RowStyle(SizeType.Percent,100));panel.RowStyles.Add(new RowStyle(SizeType.Absolute,40));notice.Controls.Add(panel);
            panel.Controls.Add(LabelOf("Dependency updates available",14,true),0,0);var text=LabelOf(pendingDependencyUpdates+" dependency update(s) available. Open the manager to review and install them.",10,false);text.AutoEllipsis=false;panel.Controls.Add(text,0,1);
            var open=new RoundedButton{DialogResult=DialogResult.OK};StyleButton(open,"Review updates",true);var later=new RoundedButton{DialogResult=DialogResult.Cancel};StyleButton(later,"Later",false);panel.Controls.Add(Line(open,later,100),0,2);notice.AcceptButton=open;notice.CancelButton=later;UiTheme.Apply(notice);
            if(notice.ShowDialog(this)==DialogResult.OK)ManageTools(this);
        }}finally{dialogOpen=false;}
    }
    void ManageTools(IWin32Window owner){
        if(running!=null||batch!=null||dependencyScanRunning)return;
        using(var d=new ToolWindow(false)){d.ShowDialog(owner);if(d.AllUsable.HasValue)toolsHealthy=d.AllUsable.Value;}
        StartBackgroundCheck();
    }
    void ShowSettings(){
        using(var d=new Form {Text="Linkdrop — Settings",Font=Font,ClientSize=new Size(680,650),FormBorderStyle=FormBorderStyle.FixedDialog,StartPosition=FormStartPosition.CenterParent,MinimizeBox=false,MaximizeBox=false,ShowInTaskbar=false,BackColor=BackColor,AutoScaleMode=AutoScaleMode.Font}){
            var dialogIcon=System.Drawing.Icon.ExtractAssociatedIcon(Application.ExecutablePath);d.Icon=dialogIcon;d.Disposed+=(a,b)=>{if(dialogIcon!=null)dialogIcon.Dispose();};
            var shell=new TableLayoutPanel{Dock=DockStyle.Fill,Padding=new Padding(22,16,22,18),ColumnCount=1,RowCount=3};
            shell.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));shell.RowStyles.Add(new RowStyle(SizeType.Absolute,42));shell.RowStyles.Add(new RowStyle(SizeType.Percent,100));shell.RowStyles.Add(new RowStyle(SizeType.Absolute,54));d.Controls.Add(shell);
            var strip=new TableLayoutPanel{Dock=DockStyle.Fill,Margin=Padding.Empty,ColumnCount=3,RowCount=1};
            strip.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute,110));strip.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute,148));strip.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));strip.RowStyles.Add(new RowStyle(SizeType.Percent,100));
            var generalTab=new SectionButton("General");var signTab=new SectionButton("YouTube sign-in");var advancedTab=new SectionButton("Advanced");
            strip.Controls.Add(generalTab,0,0);strip.Controls.Add(signTab,1,0);strip.Controls.Add(advancedTab,2,0);
            strip.Paint+=(a,b)=>{using(var pen=new Pen(UiTheme.Track))b.Graphics.DrawLine(pen,0,strip.Height-1,strip.Width,strip.Height-1);};shell.Controls.Add(strip,0,0);
            var pages=new Panel{Dock=DockStyle.Fill,Margin=new Padding(0,10,0,8),BorderStyle=BorderStyle.None};shell.Controls.Add(pages,0,1);
            var sign=new Panel{Dock=DockStyle.Fill,AutoScroll=true,BorderStyle=BorderStyle.None};var tech=new Panel{Dock=DockStyle.Fill,AutoScroll=true,BorderStyle=BorderStyle.None};pages.Controls.Add(tech);pages.Controls.Add(sign);
            var general=new Panel{Dock=DockStyle.Fill,AutoScroll=true};pages.Controls.Add(general);
            Action<int> showSection=delegate(int selected){general.Visible=selected==0;sign.Visible=selected==1;tech.Visible=selected==2;generalTab.Active=selected==0;signTab.Active=selected==1;advancedTab.Active=selected==2;};
            generalTab.Click+=(a,b)=>showSection(0);signTab.Click+=(a,b)=>showSection(1);advancedTab.Click+=(a,b)=>showSection(2);showSection(0);
            // Settings list: description on the left, its control on the right.
            var gt=new TableLayoutPanel{Dock=DockStyle.Top,AutoSize=true,AutoSizeMode=AutoSizeMode.GrowAndShrink,ColumnCount=3,RowCount=3,Margin=Padding.Empty,GrowStyle=TableLayoutPanelGrowStyle.FixedSize};
            gt.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,60));gt.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute,24));gt.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,40));
            for(int i=0;i<3;i++)gt.RowStyles.Add(new RowStyle(SizeType.Absolute,80));general.Controls.Add(gt);
            var settingColumns=new TableLayoutPanel[3];var settingDescriptions=new Label[3];
            Action<int,string,Label,Control> addSetting=delegate(int row,string heading,Label description,Control control){
                var textColumn=new TableLayoutPanel{Dock=DockStyle.Fill,ColumnCount=1,RowCount=2,Margin=new Padding(0,8,0,8),TabStop=false};
                textColumn.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));
                textColumn.RowStyles.Add(new RowStyle(SizeType.Absolute,24));textColumn.RowStyles.Add(new RowStyle(SizeType.Percent,100));
                textColumn.Controls.Add(LabelOf(heading,10,true),0,0);
                description.AutoEllipsis=false;description.TextAlign=ContentAlignment.TopLeft;UiTheme.Role(description,"muted");textColumn.Controls.Add(description,0,1);
                gt.Controls.Add(textColumn,0,row);settingColumns[row]=textColumn;settingDescriptions[row]=description;
                // Fixed-height control, vertically centred however tall the row grows.
                control.Dock=DockStyle.None;control.Anchor=AnchorStyles.Left|AnchorStyles.Right;control.Margin=Padding.Empty;
                control.TabIndex=row;
                gt.Controls.Add(control,2,row);
            };
            var theme=new RoundedCombo{AccessibleName="Appearance"};SetupCombo(theme,new[]{"System","Light","Dark"});theme.SelectedIndex=(int)UiTheme.Mode;
            addSetting(0,"Appearance",LabelOf("Choose the colour theme.",10,false),theme);
            var depStatus=LabelOf(dependencyStatus,10,false);
            var manage=new RoundedButton();StyleButton(manage,"Manage dependencies…",false);manage.Height=36;
            addSetting(1,"Dependencies",depStatus,manage);
            var release=LabelOf(AppVersion+" — Windows preview",10,false);
            var releases=new RoundedButton();StyleButton(releases,"View GitHub releases…",false);releases.Height=36;
            addSetting(2,"Linkdrop updates",release,releases);
            // Rows start at their autoscaled 80px and grow when a description wraps
            // past it (long dependency status, large text), so nothing is clipped.
            float[] settingBase=null;
            Action fitSettings=delegate{
                if(settingBase==null)return;
                bool resized=false;
                for(int r=0;r<3;r++){
                    Label desc=settingDescriptions[r];if(desc.Width<=0)continue;
                    int textHeight=TextRenderer.MeasureText(desc.Text,desc.Font,new Size(desc.Width,int.MaxValue),TextFormatFlags.WordBreak|TextFormatFlags.TextBoxControl).Height;
                    float needed=Math.Max(settingBase[r],settingColumns[r].Margin.Vertical+settingColumns[r].RowStyles[0].Height+textHeight+4);
                    if(gt.RowStyles[r].Height!=needed){gt.RowStyles[r].Height=needed;resized=true;}
                }
                if(resized)gt.PerformLayout();
            };
            d.Shown+=(a,b)=>{settingBase=new float[3];for(int r=0;r<3;r++)settingBase[r]=gt.RowStyles[r].Height;fitSettings();};
            foreach(Label desc in settingDescriptions){desc.SizeChanged+=(a,b)=>fitSettings();desc.TextChanged+=(a,b)=>fitSettings();}
            releases.Click+=(a,b)=>{try{using(var launched=Process.Start(new ProcessStartInfo("https://github.com/divemost/divemost-linkdrop/releases"){UseShellExecute=true})){} }catch{MessageBox.Show(d,"Could not open GitHub releases.");}};
            // Live status while the background check completes; dialog timer is owned by this form.
            var depTimer=new Timer{Interval=500};depTimer.Tick+=(a,b)=>{depStatus.Text=dependencyStatus;manage.Enabled=!dependencyScanRunning&&running==null&&batch==null;};depTimer.Start();d.Disposed+=(a,b)=>depTimer.Dispose();manage.Enabled=!dependencyScanRunning;
            manage.Click+=(a,b)=>ManageTools(d);
            var t=new TableLayoutPanel{Dock=DockStyle.Top,AutoSize=true,AutoSizeMode=AutoSizeMode.GrowAndShrink,Padding=new Padding(0,4,0,4),ColumnCount=1,RowCount=11};
            t.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));
            foreach(int h in new[]{48,24,40,24,40,24,40,60,78,40,40})t.RowStyles.Add(new RowStyle(SizeType.Absolute,h));
            sign.Controls.Add(t);
            var intro=LabelOf("Linkdrop tries every download without signing in first. Save a sign-in method for videos that require an account.",10,false);intro.AutoEllipsis=false;t.Controls.Add(intro,0,0);
            t.Controls.Add(LabelOf("How would you like to connect?",10,true),0,1);
            var method=new RoundedCombo{AccessibleName="Sign-in method"};SetupCombo(method,new[]{"No sign-in fallback","Use an exported cookie file","Use my browser"});t.Controls.Add(method,0,2);
            var browserLabel=LabelOf("Your web browser",9,true);t.Controls.Add(browserLabel,0,3);
            var browser=new RoundedCombo{AccessibleName="Your web browser"};SetupCombo(browser,new string[0]);var kinds=BrowserKind.All();browser.Items.AddRange(kinds);if(kinds.Length>0)browser.SelectedIndex=0;t.Controls.Add(browser,0,4);
            var profileLabel=LabelOf("Browser profile",9,true);t.Controls.Add(profileLabel,0,5);
            var profile=new RoundedCombo{AccessibleName="Browser profile"};SetupCombo(profile,new string[0]);var pick=new RoundedButton();StyleButton(pick,"Browse...",false);
            var fileLabel=LabelOf("No cookie file selected",9,false);fileLabel.BackColor=UiTheme.Background;fileLabel.ForeColor=UiTheme.Text;
            var profileRow=new TableLayoutPanel{Dock=DockStyle.Fill,Margin=new Padding(0),ColumnCount=2,RowCount=1};profileRow.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));profileRow.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute,142));profileRow.RowStyles.Add(new RowStyle(SizeType.Percent,100));
            // Exactly one control occupies the left cell at a time; the button owns its own column.
            profileRow.Controls.Add(profile,0,0);profileRow.Controls.Add(pick,1,0);t.Controls.Add(profileRow,0,6);
            var validation=LabelOf("",9,false);validation.AutoEllipsis=false;t.Controls.Add(validation,0,7);
            var note=LabelOf("",9,false);note.AutoEllipsis=false;t.Controls.Add(note,0,8);
            var help=new RoundedButton();StyleButton(help,"How to export cookies",false);help.Click+=(a,b)=>ShowCookieHelp(d);
            t.Controls.Add(help,0,9);
            var test=new RoundedButton();StyleButton(test,"Save and test connection",false);t.Controls.Add(test,0,10);
            var at=new TableLayoutPanel{Dock=DockStyle.Top,AutoSize=true,AutoSizeMode=AutoSizeMode.GrowAndShrink,Padding=new Padding(0,4,0,4),ColumnCount=1,RowCount=11};at.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));foreach(int h in new[]{42,24,40,34,34,24,40,24,40,68,40})at.RowStyles.Add(new RowStyle(SizeType.Absolute,h));tech.Controls.Add(at);
            var explanation=LabelOf("Leave these settings unchanged unless a download fails and you need to troubleshoot.",10,false);explanation.AutoEllipsis=false;at.Controls.Add(explanation,0,0);
            at.Controls.Add(LabelOf("Player client",10,true),0,1);
            var c=new RoundedCombo();SetupCombo(c,ClientLabels);c.SelectedIndex=Math.Max(0,Array.IndexOf(ClientIds,selectedClient));at.Controls.Add(c,0,2);
            var f=new ThemeCheckBox{Text="Retry with alternative clients if extraction fails",Checked=autoFallback,Dock=DockStyle.Fill};at.Controls.Add(f,0,3);
            var v=new ThemeCheckBox{Text="Detailed diagnostics (anonymous attempts only)",Checked=diagnostics,Dock=DockStyle.Fill};at.Controls.Add(v,0,4);
            at.Controls.Add(LabelOf("Video codec (source)",10,true),0,5);
            var vc=new RoundedCombo();SetupCombo(vc,new[]{"Automatic","H.264 / AVC (widely compatible)","VP9","AV1"});vc.SelectedIndex=videoCodec;at.Controls.Add(vc,0,6);
            at.Controls.Add(LabelOf("Audio codec (source)",10,true),0,7);
            var ac=new RoundedCombo();SetupCombo(ac,new[]{"Automatic","AAC","Opus"});ac.SelectedIndex=audioCodec;at.Controls.Add(ac,0,8);
            var codecHelp=LabelOf("Source codecs are strict choices. Choose MKV for VP9 / Opus video downloads. Audio-only downloads may convert to the chosen output format; select Original audio to avoid conversion.",9,false);codecHelp.AutoEllipsis=false;at.Controls.Add(codecHelp,0,9);
            var inspectHere=new RoundedButton();StyleButton(inspectHere,"Inspect available formats",false);at.Controls.Add(inspectHere,0,10);
            var ok=new RoundedButton();StyleButton(ok,"Save",true);var back=new RoundedButton{DialogResult=DialogResult.Cancel};StyleButton(back,"Cancel",false);var dialogActions=Line(ok,back,108);dialogActions.Padding=new Padding(0,9,0,0);dialogActions.Paint+=(a,b)=>{using(var pen=new Pen(UiTheme.Track))b.Graphics.DrawLine(pen,0,0,dialogActions.Width,0);};shell.Controls.Add(dialogActions,0,2);d.AcceptButton=ok;d.CancelButton=back;
            foreach(var combo in new[]{method,browser,profile,c,vc,ac})combo.Margin=new Padding(0,3,0,3);
            foreach(var button in new[]{help,test,inspectHere})button.Margin=new Padding(0,3,0,3);
            pick.Margin=new Padding(8,3,0,3);profile.Margin=new Padding(0,3,0,3);
            pick.Dock=DockStyle.None;pick.Anchor=AnchorStyles.Top|AnchorStyles.Left|AnchorStyles.Right;
            Action alignProfile=delegate{int h=profile.Height;if(h<12)h=profile.PreferredHeight;if(h>0&&pick.Height!=h)pick.Height=h;};
            profile.SizeChanged+=(a,b)=>alignProfile();profileRow.Layout+=(a,b)=>alignProfile();alignProfile();
            intro.TextAlign=ContentAlignment.TopLeft;explanation.TextAlign=ContentAlignment.TopLeft;
            validation.TextAlign=ContentAlignment.TopLeft;validation.Padding=new Padding(0,8,0,0);
            note.TextAlign=ContentAlignment.TopLeft;note.Padding=new Padding(0,4,0,0);
            codecHelp.TextAlign=ContentAlignment.TopLeft;codecHelp.Padding=new Padding(0,7,0,0);UiTheme.Role(codecHelp,"muted");
            string chosen=cookieFile;var pref=browserSpec!=null?new[]{savedBrowserName,browserSpec.Substring("firefox:".Length)}:ReadBrowserPreference();bool doTest=false,doInspect=false;
            if(pref.Length==2){for(int i=0;i<kinds.Length;i++)if(kinds[i].Name==pref[0]){browser.SelectedIndex=i;break;}}
            Action populate=delegate{profile.Items.Clear();var k=browser.SelectedItem as BrowserKind;if(k==null)return;foreach(string path in k.Profiles())profile.Items.Add(new BrowserProfile(path));if(profile.Items.Count>0)profile.SelectedIndex=0;};
            populate();
            if(pref.Length==2){var k=browser.SelectedItem as BrowserKind;if(k!=null&&k.Name==pref[0]&&k.HasStore(pref[1])){int found=-1;for(int i=0;i<profile.Items.Count;i++)if(String.Equals(((BrowserProfile)profile.Items[i]).PathValue,pref[1],StringComparison.OrdinalIgnoreCase))found=i;if(found<0)found=profile.Items.Add(new BrowserProfile(pref[1]));profile.SelectedIndex=found;}}
            Action refresh=delegate{
                bool useBrowser=method.SelectedIndex==2,useFile=method.SelectedIndex==1;
                browser.Visible=browserLabel.Visible=useBrowser;browser.Enabled=kinds.Length>0;profileLabel.Visible=profileRow.Visible=useBrowser||useFile;v.Enabled=true;
                t.RowStyles[3].Height=useBrowser?24:0;t.RowStyles[4].Height=useBrowser?40:0;t.RowStyles[5].Height=useBrowser||useFile?24:0;t.RowStyles[8].Height=useBrowser?78:60;t.RowStyles[6].Height=useBrowser||useFile?40:0;t.RowStyles[9].Height=40;help.Visible=true;pick.Enabled=useFile||browser.SelectedItem!=null;test.Enabled=!useBrowser||browser.SelectedItem!=null;
                profileLabel.Text=useFile?"Cookie file":"Browser profile";pick.Text=useFile?"Choose file...":"Browse...";
                if(useFile){if(profileRow.Controls.Contains(profile))profileRow.Controls.Remove(profile);if(!profileRow.Controls.Contains(fileLabel))profileRow.Controls.Add(fileLabel,0,0);}
                else{if(profileRow.Controls.Contains(fileLabel))profileRow.Controls.Remove(fileLabel);if(!profileRow.Controls.Contains(profile)){profileRow.Controls.Add(profile,0,0);UiTheme.ApplyControl(profile);}}
                fileLabel.Text=chosen==null?"No file selected":Path.GetFileName(chosen);
                UiTheme.Role(validation,"muted");validation.ForeColor=muted;UiTheme.Role(note,useBrowser||useFile?"warning":"muted");note.ForeColor=useBrowser||useFile?UiTheme.Warning:muted;
                if(useBrowser){
                    var k=browser.SelectedItem as BrowserKind;
                    if(k==null){validation.Text="No supported browser detected. Install Firefox or LibreWolf, open it once, sign in, then reopen this window. Or use a cookie file.";note.Text="Only Firefox and LibreWolf support direct browser sign-in in this version.";}
                    else{validation.Text=profile.SelectedItem==null?"No profile found. Sign into YouTube in "+k.Name+", then reopen this window. To find a custom profile, open about:profiles in that browser and select its Root Directory using Browse.":"Sign into YouTube in "+k.Name+" using this profile before testing.";note.Text="Privacy: saving authorizes future sign-in retries and explicit tests using this profile, including across restarts. yt-dlp may read cookies for other sites. Use your own dedicated profile. Select No sign-in fallback to revoke access.";}
                }
                else if(useFile){note.Text="Cookie files are sensitive. Only the file location is remembered. Linkdrop reads it on a sign-in retry or explicit test. Select No sign-in fallback to revoke access.";if(chosen==null)validation.Text="Select a Netscape-format cookie file.";else try{var report=CookieFile.Read(chosen);validation.Text=report.Summary;UiTheme.Role(validation,report.Usable?"success":"error");validation.ForeColor=report.Usable?teal:UiTheme.Error;}catch{validation.Text="Cannot read cookie file. Export again.";UiTheme.Role(validation,"error");validation.ForeColor=UiTheme.Error;}}
                else{validation.Text="No browser or cookie-file access. Saving clears any remembered sign-in method.";note.Text="You can download public videos without signing in. If YouTube requires verification, choose one of the sign-in options.";}
            };
            browser.SelectedIndexChanged+=(a,b)=>{populate();refresh();};profile.SelectedIndexChanged+=(a,b)=>refresh();method.SelectedIndexChanged+=(a,b)=>refresh();
            pick.Click+=(a,b)=>{if(method.SelectedIndex==2){using(var dlg=new FolderBrowserDialog()){dlg.Description="Select the browser profile folder (not the cookie database file)";if(dlg.ShowDialog(d)==DialogResult.OK){var k=browser.SelectedItem as BrowserKind;if(k==null||!k.HasStore(dlg.SelectedPath)){MessageBox.Show(d,"No compatible cookie store found in this profile folder. Check the browser and profile path.","Browser profile",MessageBoxButtons.OK,MessageBoxIcon.Warning);return;}profile.SelectedIndex=profile.Items.Add(new BrowserProfile(dlg.SelectedPath));}}}else if(method.SelectedIndex==1){using(var dlg=new OpenFileDialog{Filter="Cookie text files (*.txt)|*.txt|All files (*.*)|*.*",CheckFileExists=true,Multiselect=false})if(dlg.ShowDialog(d)==DialogResult.OK){chosen=dlg.FileName;refresh();}}};
            Func<bool> commit=delegate{
                string spec=null,saveMethod="none",savePath=null;
                if(method.SelectedIndex==2){var k=browser.SelectedItem as BrowserKind;var pr=profile.SelectedItem as BrowserProfile;if(k==null||pr==null||!k.HasStore(pr.PathValue)){MessageBox.Show(d,"Choose a detected browser and a valid profile first.","YouTube sign-in",MessageBoxButtons.OK,MessageBoxIcon.Warning);return false;}if(pr.PathValue.Contains("::")){MessageBox.Show(d,"Unsupported profile path.");return false;}spec=k.Engine+":"+pr.PathValue;saveMethod=k.Name;savePath=pr.PathValue;}
                if(method.SelectedIndex==1){try{if(chosen==null||!CookieFile.Read(chosen).Usable)throw new IOException();}catch{MessageBox.Show(d,"Select a usable cookie file first.","Cookie validation",MessageBoxButtons.OK,MessageBoxIcon.Warning);return false;}}
                if(method.SelectedIndex==1){saveMethod="file";savePath=chosen;}
                try{PersistSignIn(saveMethod,savePath);}catch{MessageBox.Show(d,"Could not save sign-in settings. Check your Windows user permissions.","Sign-in settings",MessageBoxButtons.OK,MessageBoxIcon.Warning);return false;}
                bool themeSaved=UiTheme.Set((UiTheme.Choice)theme.SelectedIndex);UiTheme.Apply(this);UiTheme.Apply(d);UpdateStateColor();if(!themeSaved)detail.Text="Appearance changed; Windows could not save the preference.";
                selectedClient=ClientIds[c.SelectedIndex];autoFallback=f.Checked;cookieFile=method.SelectedIndex==1?chosen:null;browserSpec=spec;savedBrowserName=spec==null?null:saveMethod;diagnostics=v.Checked;videoCodec=vc.SelectedIndex;audioCodec=ac.SelectedIndex;return true;
            };
            ok.Click+=(a,b)=>{if(commit())d.DialogResult=DialogResult.OK;};
            test.Click+=(a,b)=>{if(!IsYouTubeVideo(FirstVideoLink(url.Text))){MessageBox.Show(d,"The first link must be a direct YouTube video before testing YouTube sign-in.","Test access",MessageBoxButtons.OK,MessageBoxIcon.Information);return;}if(!toolsHealthy||localCheckPending){MessageBox.Show(d,"Required tools are not ready. Check dependencies first.");return;}if(method.SelectedIndex==0){MessageBox.Show(d,"Choose a sign-in method before testing the connection.");return;}if(commit()){doTest=true;d.DialogResult=DialogResult.OK;}};
            inspectHere.Click+=(a,b)=>{if(FirstVideoLink(url.Text)==null){MessageBox.Show(d,"Paste valid media links in the main window first. Formats are inspected for the first link.");return;}if(!toolsHealthy||localCheckPending){MessageBox.Show(d,"Required tools are not ready.");return;}if(commit()){doInspect=true;d.DialogResult=DialogResult.OK;}};
            method.SelectedIndex=browserSpec!=null?2:cookieFile!=null?1:0;refresh();UiTheme.Apply(d);
            d.Load+=(a,b)=>{var work=Screen.FromControl(this).WorkingArea;int w=Math.Min(d.Width,Math.Max(1,work.Width-24));int h=Math.Min(d.Height,Math.Max(1,work.Height-24));if(d.Width!=w||d.Height!=h)d.Size=new Size(w,h);};
            if(d.ShowDialog(this)==DialogResult.OK){RefreshTools();if(doTest)StartOperation(true,true);else if(doInspect)StartOperation(true);}
        }
    }
    void ShowCookieHelp(IWin32Window owner){
        using(var d=new Form{Text="How to export YouTube cookies",Font=Font,ClientSize=new Size(680,590),MinimumSize=new Size(560,440),StartPosition=FormStartPosition.CenterParent,MinimizeBox=false,ShowInTaskbar=false,BackColor=BackColor,AutoScaleMode=AutoScaleMode.Font}){
            var dialogIcon=System.Drawing.Icon.ExtractAssociatedIcon(Application.ExecutablePath);d.Icon=dialogIcon;d.Disposed+=(a,b)=>{if(dialogIcon!=null)dialogIcon.Dispose();};
            var t=new TableLayoutPanel{Dock=DockStyle.Fill,Padding=new Padding(24),ColumnCount=1,RowCount=6};
            t.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));
            foreach(int h in new[]{34,30,30,30,0,42})t.RowStyles.Add(h==0?new RowStyle(SizeType.Percent,100):new RowStyle(SizeType.Absolute,h));
            d.Controls.Add(t);
            t.Controls.Add(LabelOf("Export cookies from your browser",16,true),0,0);
            string[] labels={"Chrome / Edge / Helium / Brave — Get cookies.txt LOCALLY","Firefox / LibreWolf — cookies.txt","Official yt-dlp cookie export instructions"};
            string[] links={"https://chromewebstore.google.com/detail/get-cookiestxt-locally/cclelndahbckbenkjhflpdbgdldlbecc","https://addons.mozilla.org/en-US/firefox/addon/cookies-txt/","https://github.com/yt-dlp/yt-dlp/wiki/Extractors#exporting-youtube-cookies"};
            for(int i=0;i<labels.Length;i++){
                string target=links[i];
                var link=new LinkLabel{Text=labels[i],Dock=DockStyle.Fill,TextAlign=ContentAlignment.MiddleLeft,LinkColor=teal,Margin=new Padding(0)};
                link.LinkClicked+=(a,b)=>{try{using(var launched=Process.Start(new ProcessStartInfo(target){UseShellExecute=true})){} }catch(Exception){MessageBox.Show(d,"Could not open the browser. Open this address manually:\n"+target,"Browser link",MessageBoxButtons.OK,MessageBoxIcon.Information);}};
                t.Controls.Add(link,0,i+1);
            }
            var instructions=new RichTextBox{ReadOnly=true,ScrollBars=RichTextBoxScrollBars.Vertical,WordWrap=true,Dock=DockStyle.Fill,BackColor=Color.White,ForeColor=ink,Margin=new Padding(0,8,0,6),DetectUrls=false,Font=new Font("Segoe UI",10f)};
            using(var bold=new Font(instructions.Font,FontStyle.Bold)){
                Action<string,string> section=delegate(string heading,string body){instructions.SelectionStart=instructions.TextLength;instructions.SelectionFont=bold;instructions.AppendText(heading+"\r\n");instructions.SelectionFont=instructions.Font;instructions.AppendText(body+"\r\n\r\n");};
                section("1. Install the extension","Use the link for your browser above. Choose a trusted extension that exports cookies locally.");
                section("2. Allow private browsing","Chrome / Edge / Helium / Brave: open the extension's Details page and enable Allow in incognito (or InPrivate).\r\nFirefox / LibreWolf: open about:addons, select the extension and allow Run in Private Windows.");
                section("3. Sign into YouTube","Close other private windows. Open a new private window and sign into your own YouTube account. Make sure the intended video plays and complete any required verification.");
                section("4. Export the cookie file","In the same tab, visit https://www.youtube.com/robots.txt. Open the extension and export only youtube.com cookies in Netscape (cookies.txt) format. Save the file in a private folder.");
                section("5. Close the private window","Close the window without signing out. Do not reuse the exported browser session.");
                section("6. Import the file into Linkdrop","Open Settings (gear), choose YouTube sign-in and Use an exported cookie file, select the file and check the validation message. Click Save or Save and test connection. The file location is remembered; normal downloads use it only if YouTube asks for sign-in.");
                section("If something goes wrong","An empty file usually means the extension lacks private-window or site access. If YouTube rejects the session, verify that the video plays and export a fresh file. There is no fixed renewal schedule.");
                section("Keep your account safe","Cookie files can grant access to your account. Never share them, upload them to chat or include them with Linkdrop.exe. Each user must export their own file. Linkdrop cannot verify account age or guarantee that YouTube will accept a session.");
            }
            t.Controls.Add(instructions,0,4);
            var done=new RoundedButton{DialogResult=DialogResult.OK};StyleButton(done,"Close",true);t.Controls.Add(done,0,5);d.AcceptButton=done;d.CancelButton=done;
            d.Shown+=(a,b)=>{done.Focus();instructions.SelectionStart=0;instructions.SelectionLength=0;instructions.ScrollToCaret();};
            UiTheme.Apply(d);d.ShowDialog(owner);
        }
    }
    // Canonical direct YouTube videos alone are eligible for saved YouTube sign-in.
    internal static bool IsYouTubeVideo(string link){
        return link!=null&&Regex.IsMatch(link,@"\Ahttps://www\.youtube\.com/watch\?v=[A-Za-z0-9_-]{11}\z",RegexOptions.CultureInvariant);
    }
    internal static string VideoLink(string text){
        if(String.IsNullOrWhiteSpace(text))return null;
        text=text.Trim();
        foreach(char c in text)if(Char.IsControl(c)||Char.IsWhiteSpace(c)||c=='\\')return null;
        Uri u;if(!Uri.TryCreate(text,UriKind.Absolute,out u)||
            (u.Scheme!="https"&&u.Scheme!="http")||!String.IsNullOrEmpty(u.UserInfo)||String.IsNullOrEmpty(u.Host)||
            !u.IsWellFormedOriginalString())return null;
        string h=u.IdnHost.ToLowerInvariant();string id=null;
        bool youtube=h=="youtu.be"||h=="youtube.com"||h.EndsWith(".youtube.com",StringComparison.Ordinal);
        if(youtube){
            // Never authorize credentials for non-standard ports or unknown YouTube endpoints.
            if(!u.IsDefaultPort)return null;
            if(h=="youtu.be"){var m=Regex.Match(u.AbsolutePath,@"^/([A-Za-z0-9_-]{11})/?$");if(m.Success)id=m.Groups[1].Value;}
            else if(u.AbsolutePath=="/watch"){var m=Regex.Match(u.Query,@"(?:^\?|&)v=([A-Za-z0-9_-]{11})(?:&|$)");if(m.Success)id=m.Groups[1].Value;}
            else{var m=Regex.Match(u.AbsolutePath,@"^/(?:shorts|live|embed)/([A-Za-z0-9_-]{11})/?$");if(m.Success)id=m.Groups[1].Value;}
            if(id!=null)return "https://www.youtube.com/watch?v="+id;
            if(h=="youtu.be"||u.AbsolutePath=="/watch"||Regex.IsMatch(u.AbsolutePath,@"^/(shorts|live|embed)(/|$)"))return null;
        }
        // Preserve signed query strings, case and fragments for other extractors.
        return text;
    }
    // Quote each argument per Windows CommandLineToArgvW rules, never use a shell.
    internal static string Quote(string s){var b=new StringBuilder("\"");int slash=0;foreach(char c in s){if(c=='\\'){slash++;continue;}if(c=='"'){b.Append('\\',slash*2+1);b.Append('"');}else{b.Append('\\',slash);b.Append(c);}slash=0;}b.Append('\\',slash*2);b.Append('"');return b.ToString();}
    List<string> Args(string link,string target){var a=new List<string>{"--ignore-config","--no-cookies","--no-cookies-from-browser","--no-playlist","--playlist-items","1","--abort-on-error","--no-overwrites","--windows-filenames","--newline","--progress","--color","never","--no-plugin-dirs","--no-remote-components","--ffmpeg-location",Path.GetDirectoryName(ffmpeg),"--no-js-runtimes","--js-runtimes","deno:"+deno,"-P",target,"-o","%(title).150B ["+(IsYouTubeVideo(link)?"":"%(extractor_key)s-")+"%(id)s] ["+(mode.SelectedIndex==2?"audio":mode.SelectedIndex==1?"video-only":"video")+"-"+format.Text.ToLowerInvariant()+"-"+quality.Text.Split(' ')[0]+CodecSuffix()+"].%(ext)s","--progress-template","download:LINKDROP:%(progress._percent_str)s | %(progress._speed_str)s | ETA %(progress._eta_str)s"};
        if(IsYouTubeVideo(link)&&activeAuth&&cookieCopy!=null){a.Remove("--no-cookies");a.AddRange(new[]{"--cookies",cookieCopy});}
        if(IsYouTubeVideo(link)&&activeClient!="default")a.AddRange(new[]{"--extractor-args","youtube:player_client="+activeClient});
        if(IsYouTubeVideo(link)&&activeAuth&&browserSpec!=null){a.Remove("--no-cookies-from-browser");a.AddRange(new[]{"--cookies-from-browser",browserSpec});}
        if(diagnostics&&!activeAuth)a.Add("--verbose");
        if(testingAuth){a.AddRange(new[]{"--simulate","--print","id","--",link});return a;}
        if(inspecting){a.AddRange(new[]{"--simulate","--list-formats","--",""+link});return a;}
        string vf=new[]{"","[vcodec~='^(avc1|avc3|h264)']","[vcodec~='^(vp9|vp09)']","[vcodec~='^(av01|av1)']"}[videoCodec];
        string af=new[]{"","[acodec~='^(mp4a|aac)']","[acodec^=opus]"}[audioCodec];
        if(mode.SelectedIndex==2){
            bool original=format.Text=="Original audio";
            string selector="ba"+af+(original?"":"/b"+af);
            a.AddRange(new[]{"-f",selector});
            if(!original){a.AddRange(new[]{"-x","--audio-format",format.Text.ToLowerInvariant()});if(format.Text!="FLAC"&&format.Text!="WAV")a.AddRange(new[]{"--audio-quality",quality.SelectedIndex==0?"0":quality.Text.Split(' ')[0]+"K"});}
        }else{
            string cap=quality.SelectedIndex==0?"":"[height<="+new[]{"","2160","1440","1080","720","480","360"}[quality.SelectedIndex]+"]";
            string v=format.Text=="MP4"?"[ext=mp4]":"";string audio=format.Text=="MP4"?"[ext=m4a]":"";
            string selector=mode.SelectedIndex==1?"bv"+v+cap+vf:"bv"+v+cap+vf+"+ba"+audio+af+"/b"+v+cap+vf+af;
            a.AddRange(new[]{"-f",selector,"--remux-video",format.Text.ToLowerInvariant()});if(mode.SelectedIndex==0)a.AddRange(new[]{"--merge-output-format",format.Text.ToLowerInvariant()});
        }
        a.Add("--");a.Add(link);return a;
    }
    string CodecSuffix(){return (mode.SelectedIndex!=2&&videoCodec!=0?"-"+new[]{"","h264","vp9","av1"}[videoCodec]:"")+(mode.SelectedIndex!=1&&audioCodec!=0?"-source-"+new[]{"","aac","opus"}[audioCodec]:"");}
    void Busy(bool busy){foreach(Control c in new Control[]{url,folder,mode,format,quality,browse,paste,settingsButton})c.Enabled=!busy;cancel.Enabled=busy;start.Enabled=!busy&&!localCheckPending&&toolsHealthy&&ytdlp!=null&&ffmpeg!=null&&deno!=null;}
    void CleanupCookie(){if(cookieCopy!=null){try{PrivateCookieStorage.Delete(cookieCopy);cookieCopy=null;}catch(Exception){Append("Could not remove the temporary cookie copy. Check the Linkdrop application data folder.");}}}
    static string FirstVideoLink(string input){string[] links;string error;return DownloadBatch.TryParse(input,VideoLink,out links,out error)?links[0]:null;}
    string ItemState(string text){return batch!=null&&batch.Total>1?"Video "+batch.Number+" of "+batch.Total+" — "+text:text;}
    void StartOperation(bool list,bool testAuth=false){
        if(running!=null)return;RefreshTools();if(!start.Enabled)return;
        string[] links;string parseError;if(!DownloadBatch.TryParse(url.Text,VideoLink,out links,out parseError)){state.Text="Invalid video links";detail.Text=parseError;url.Focus();return;}
        if(testAuth&&!IsYouTubeVideo(links[0])){state.Text="YouTube link required";detail.Text="Sign-in tests are limited to direct YouTube videos.";return;}
        try{
            string dest=folder.Text.Trim();if(!Path.IsPathRooted(dest))throw new IOException("Select an absolute download folder.");dest=Path.GetFullPath(dest);if(!list)Directory.CreateDirectory(dest);
            if(!list&&format.Text=="MP4"&&mode.SelectedIndex!=2&&(videoCodec==2||(mode.SelectedIndex==0&&audioCodec==2)))throw new IOException("Choose MKV for VP9 or Opus, or change the source codecs under Settings > Advanced.");
            log.Clear();cancelled=false;inspecting=list;testingAuth=testAuth;activeLink=links[0];activeTarget=dest;activeAuth=testAuth&&IsYouTubeVideo(activeLink)&&Authenticated;
            batch=list?null:new DownloadBatch(links);
            if(list&&links.Length>1)Append("Multiple links supplied; inspecting/testing the first video only.");
            if(batch!=null&&batch.Total>1)Append("Queued "+batch.Total+" unique videos. Downloading sequentially with the same settings.");
            if(list)SetDetails(true);
            progress.Value=0;deferredExit=null;closeAfterOperation=false;
            CleanupCookie();if(cookieCopy!=null)throw new IOException("Remove the temporary cookie file before starting again.");
            if(batch!=null)BeginBatchItem();
            else {if(activeAuth)PrepareAuthentication();QueueClients();LaunchAttempt();}
        }catch(Exception ex){FailStart(ex);}
    }
    void BeginBatchItem(){
        activeLink=batch.Current;activeAuth=false;progress.Style=ProgressBarStyle.Blocks;progress.Value=0;
        if(batch.Total>1)Append("=== Video "+batch.Number+" of "+batch.Total+": "+activeLink+" ===");
        QueueClients();LaunchAttempt();
    }
    void CompleteBatchItem(bool success,string reason){
        // Called only after the current process has exited and its output drained.
        if(batch==null)throw new InvalidOperationException("No active download queue.");
        Append((success?"Completed: ":"Failed: ")+batch.Current+" — "+reason);
        batch.Record(success);
        if(cookieCopy!=null){StopBatch("Temporary cookie cleanup failed. Resolve this before retrying.");return;}
        if(batch.HasNext){try{BeginBatchItem();}catch(Exception ex){FailStart(ex);}return;}
        string summary=batch.Summary;bool failed=batch.Failed>0;AppendBatch(batch.FailedReport);batch=null;Busy(false);
        progress.Style=ProgressBarStyle.Blocks;progress.Value=failed?0:100;
        state.Text=failed?"Batch finished — some downloads failed":"Batch download complete";detail.Text=summary;
        Append(summary);if(failed)SetDetails(true);
    }
    void StopBatch(string reason){
        string summary=batch==null?"":batch.Summary;if(batch!=null)AppendBatch(batch.FailedReport);batch=null;Busy(false);progress.Style=ProgressBarStyle.Blocks;progress.Value=0;
        state.Text=cancelled?"Batch cancelled":"Batch stopped";detail.Text=summary+" "+reason;Append(summary+" "+reason);SetDetails(true);
    }
    void QueueClients(){clients.Clear();if(!IsYouTubeVideo(activeLink)){clients.Enqueue("default");return;}clients.Enqueue(activeAuth?"default":selectedClient);
        // Authenticated attempts use yt-dlp's automatic client selection.
        if(!activeAuth&&autoFallback&&!testingAuth)foreach(string c in new[]{"default","android_vr","web_embedded","mweb"})if(c!=selectedClient)clients.Enqueue(c);
    }
    void PrepareAuthentication(){
        if(!IsYouTubeVideo(activeLink))throw new InvalidOperationException("Saved sign-in is only available for direct YouTube videos.");
        if(browserSpec!=null){string path=browserSpec.Substring("firefox:".Length);if(!File.Exists(Path.Combine(path,"cookies.sqlite")))throw new IOException("Saved browser profile is unavailable. Select it again in Settings > YouTube sign-in.");}
        if(cookieFile!=null){CookieFile report;try{report=CookieFile.Read(cookieFile);}catch{throw new IOException("Saved cookie file is missing or unreadable. Select a fresh export in Settings > YouTube sign-in.");}if(!report.Usable)throw new IOException(report.Summary);cookieCopy=PrivateCookieStorage.Create(report);Append("Cookie validation: "+report.Summary.Replace("\n"," "));}
    }
    void FailStart(Exception ex){outputTimer.Stop();operationOutput=null;running=null;CleanupCookie();if(batch!=null&&batch.Total>1){StopBatch("Could not start operation: "+ex.Message);return;}batch=null;Busy(false);progress.Style=ProgressBarStyle.Blocks;state.Text="Could not start operation";detail.Text=ex.Message;Append(ex.Message);SetDetails(true);}
    void LaunchAttempt(){
        activeClient=clients.Dequeue();var buffer=new OperationOutput();operationOutput=buffer;
        Append("--- "+(activeAuth?"Saved sign-in":"No sign-in")+" | Client: "+activeClient+" | "+(testingAuth?"Test access":inspecting?"List formats":"Download")+" ---");
        var args=Args(activeLink,activeTarget);var p=new Process();
        p.StartInfo=new ProcessStartInfo{FileName=ytdlp,Arguments=String.Join(" ",args.ConvertAll(Quote).ToArray()),UseShellExecute=false,CreateNoWindow=true,RedirectStandardOutput=true,RedirectStandardError=true,StandardOutputEncoding=Encoding.UTF8,StandardErrorEncoding=Encoding.UTF8,WorkingDirectory=ProcessSupport.WorkingDirectory};
        p.StartInfo.EnvironmentVariables["PYTHONIOENCODING"]="utf-8";p.OutputDataReceived+=(s,e)=>buffer.Receive(e.Data,true);p.ErrorDataReceived+=(s,e)=>buffer.Receive(e.Data,false);running=p;Busy(true);state.Text=ItemState(testingAuth?"Testing video access…":inspecting?"Inspecting formats…":"Connecting to website…");detail.Text=activeAuth?"Using saved sign-in…":"Trying without sign-in…";progress.Style=ProgressBarStyle.Marquee;progress.MarqueeAnimationSpeed=28;
        try{p.Start();p.BeginOutputReadLine();p.BeginErrorReadLine();outputTimer.Start();}catch{ProcessSupport.StopTree(p);p.Dispose();running=null;throw;}
        System.Threading.ThreadPool.QueueUserWorkItem(delegate{int code=-1;try{while(!p.WaitForExit(1000)){}if(buffer.WaitForDrain(5000))code=p.ExitCode;else{buffer.Add("[Linkdrop] Process exited, but output did not close. Completion could not be verified.");try{p.CancelOutputRead();p.CancelErrorRead();}catch(InvalidOperationException){}}}catch(Exception){buffer.Add("[Linkdrop] Could not verify process completion.");}try{BeginInvoke((Action)delegate{CompleteAttempt(p,code);});}catch{p.Dispose();}});
    }
    void DrainOutput(int limit){
        if(operationOutput==null)return;
        string[] lines=operationOutput.Drain(limit);if(lines.Length==0)return;
        displayBatch=new StringBuilder();
        try{foreach(string line in lines)HandleLine(line);}
        finally{string batch=displayBatch.ToString();displayBatch=null;if(batch.Length>0)AppendBatch(batch);}
    }
    void Append(string s){if(displayBatch!=null){displayBatch.AppendLine(s);return;}AppendBatch(s+Environment.NewLine);}
    void AppendBatch(string text){log.AppendBounded(text,100000);}
    void CompleteAttempt(Process p,int code){
        if(running!=p){p.Dispose();return;}
        if(cancellationPending){deferredExit=code;return;}
        Finish(p,code);
    }
    void HandleLine(string line){if(cookieCopy!=null)line=line.Replace(cookieCopy,"[cookie file]");if(browserSpec!=null)line=line.Replace(browserSpec.Substring(browserSpec.IndexOf(':')+1),"[browser profile]");if(line.StartsWith("LINKDROP:")){if(cancelled)return;string t=line.Substring(9).Trim();detail.Text=t;state.Text=ItemState("Downloading…");var m=Regex.Match(t,@"([0-9]+(?:\.[0-9]+)?)%");double pct;if(m.Success&&Double.TryParse(m.Groups[1].Value,System.Globalization.NumberStyles.Float,System.Globalization.CultureInfo.InvariantCulture,out pct)){progress.Style=ProgressBarStyle.Blocks;progress.Value=Math.Max(0,Math.Min(100,(int)pct));}return;}Append(line);if(!cancelled&&(line.StartsWith("[Merger]")||line.StartsWith("[ExtractAudio]")||line.StartsWith("[VideoRemuxer]"))){state.Text=ItemState("Processing media…");progress.Style=ProgressBarStyle.Marquee;detail.Text="FFmpeg is preparing the output file.";}}
    void Finish(Process p,int code){
        outputTimer.Stop();DrainOutput(Int32.MaxValue);
        var outcome=operationOutput.Outcome;operationOutput=null;
        p.Dispose();running=null;
        bool authRejected=IsYouTubeVideo(activeLink)&&outcome.AuthRequired;
        bool browserError=activeAuth&&browserSpec!=null&&outcome.BrowserFailure;
        if(closeAfterOperation){CleanupCookie();batch=null;Close();return;}
        if(IsYouTubeVideo(activeLink)&&code!=-1&&outcome.MayAuthenticate(code,cancelled,activeAuth,testingAuth,Authenticated)){
            Append("YouTube requested sign-in. Retrying once using the saved method.");
            activeAuth=true;
            try{PrepareAuthentication();}catch(Exception ex){
                if(batch!=null&&batch.Total>1){CleanupCookie();CompleteBatchItem(false,"Sign-in unavailable: "+ex.Message);return;}
                FailStart(ex);return;
            }
            try{QueueClients();LaunchAttempt();return;}catch(Exception ex){FailStart(ex);return;}
        }
        if(IsYouTubeVideo(activeLink)&&code!=-1&&outcome.MayRetryClient(code,cancelled,activeAuth,clients.Count)){Append("Extraction failed. Trying another client.");try{LaunchAttempt();return;}catch(Exception ex){FailStart(ex);return;}}
        CleanupCookie();
        if(batch!=null&&batch.Total>1){
            if(cancelled){StopBatch("Partial downloads may remain and can be resumed.");return;}
            if(code==-1){StopBatch("Completion unverified. Check the output folder before retrying.");return;}
            string reason=code==0?(activeAuth?"Saved with sign-in.":"Saved without sign-in."):browserError?"Browser cookies inaccessible.":authRejected?"YouTube requires valid sign-in.":outcome.FormatFailure?"Selected quality or source codec unavailable.":"Exit code "+code;
            CompleteBatchItem(code==0,reason);return;
        }
        batch=null;Busy(false);progress.Style=ProgressBarStyle.Blocks;progress.Value=code==0&&!cancelled?100:0;
        if(cancelled){state.Text="Operation cancelled";detail.Text="Partial downloads may remain and can be resumed.";}
        else if(code==0){state.Text=testingAuth?"Video access test passed":inspecting?"Format inspection complete":"Download complete";detail.Text=testingAuth?"Video metadata accessible; this does not prove signed-in status or guarantee download.":inspecting?"Available streams are listed in Download details.":(activeAuth?"Saved with your sign-in. Your file is in the selected folder.":"Saved without sign-in. Your file is in the selected folder.");}
        else{state.Text=code==-1?"Operation completion unverified":"Operation failed (exit code "+code+")";detail.Text=code==-1?"Check the output folder and Download details before retrying.":browserError?"Browser cookies inaccessible. Check your Firefox or LibreWolf profile, or import a cookie file.":activeAuth&&authRejected?"Authentication rejected. Verify account access in your browser or export fresh cookies.":authRejected?"YouTube requires sign-in or verification. Open Settings > YouTube sign-in.":outcome.FormatFailure?"Selected quality or source codec is unavailable. Try Automatic codecs or MKV.":"See Download details for the reason.";SetDetails(true);}
    }
    void CancelDownload(){
        var p=running;if(p==null||cancellationPending)return;
        cancelled=true;cancellationPending=true;cancel.Enabled=false;state.Text="Cancelling…";
        System.Threading.ThreadPool.QueueUserWorkItem(delegate{
            bool stopped=ProcessSupport.StopTree(p);
            PostCheck(()=>{
                cancellationPending=false;
                if(deferredExit.HasValue){int code=deferredExit.Value;deferredExit=null;Finish(p,code);return;}
                if(!stopped){closeAfterOperation=false;cancel.Enabled=true;state.Text="Cancellation incomplete";detail.Text="Try cancelling again or wait for the operation to finish.";}
            });
        });
    }
}
