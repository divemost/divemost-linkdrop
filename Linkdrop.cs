// SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using System.Windows.Forms;

// Linkdrop: local, account-free front end for yt-dlp. No external .NET packages.
static class Program {
    // Per-user, per-interactive-session names remain stable across releases.
    static string InstanceName { get { return @"Local\Divemost.Linkdrop." + System.Security.Principal.WindowsIdentity.GetCurrent().User.Value; } }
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
                        using(var window=new MainWindow())Application.Run(window);
                    }
                }finally{if(owns)instance.ReleaseMutex();}
            }
        }catch(UnauthorizedAccessException){MessageBox.Show("Linkdrop could not acquire its single-instance lock. Close other copies and try again.","Linkdrop",MessageBoxButtons.OK,MessageBoxIcon.Warning);}
        catch(System.Threading.WaitHandleCannotBeOpenedException){MessageBox.Show("Linkdrop could not initialize its single-instance lock.","Linkdrop",MessageBoxButtons.OK,MessageBoxIcon.Warning);}
    }
}
// Both windows own the entire client area. Keep native sizing hit tests on
// the main window, but never let activation paint a second, classic frame.
class LinkdropWindow : Form {
    const int WM_NCPAINT=0x85,WM_NCACTIVATE=0x86;
    const int DWMWA_WINDOW_CORNER_PREFERENCE=33,DWMWA_BORDER_COLOR=34;
    const int DWMWCP_DONOTROUND=1,DWMWCP_ROUND=2,DWMWA_COLOR_NONE=-2;
    [DllImport("dwmapi.dll")] static extern int DwmSetWindowAttribute(IntPtr hwnd,int attribute,ref int value,int size);
    [DllImport("user32.dll")] static extern bool ReleaseCapture();
    [DllImport("user32.dll",EntryPoint="SendMessageW")] static extern IntPtr SendCaption(IntPtr hwnd,int msg,IntPtr button,IntPtr position);
    bool nativeCorners,frameReady;
    FormWindowState lastState;
    internal LinkdropWindow(){
        FormBorderStyle=FormBorderStyle.None;
        DoubleBuffered=true;
    }
    internal void DragCaption(object sender,MouseEventArgs e){
        if(e.Button!=MouseButtons.Left||Environment.OSVersion.Platform!=PlatformID.Win32NT)return;
        var pos=Cursor.Position;
        ReleaseCapture();
        SendCaption(Handle,0xA1,(IntPtr)2,(IntPtr)((pos.Y<<16)|(pos.X&0xffff)));
    }
    protected override void WndProc(ref Message m){
        if(Environment.OSVersion.Platform==PlatformID.Win32NT){
            if(m.Msg==WM_NCPAINT){m.Result=IntPtr.Zero;return;}
            // DefWindowProc still processes activation, but skips its frame redraw.
            if(m.Msg==WM_NCACTIVATE)m.LParam=new IntPtr(-1);
        }
        base.WndProc(ref m);
    }
    bool SetDwm(int attribute,int value){
        try{return DwmSetWindowAttribute(Handle,attribute,ref value,sizeof(int))==0;}
        catch(DllNotFoundException){return false;}
        catch(EntryPointNotFoundException){return false;}
    }
    protected override void OnHandleCreated(EventArgs e){
        base.OnHandleCreated(e);
        if(Environment.OSVersion.Platform!=PlatformID.Win32NT)return;
        SetDwm(DWMWA_BORDER_COLOR,DWMWA_COLOR_NONE);
        // DWM may accept the hint but ignore it for a frameless fixed dialog.
        nativeCorners=MaximizeBox&&SetDwm(DWMWA_WINDOW_CORNER_PREFERENCE,DWMWCP_ROUND);
        frameReady=true;
        UpdateCorners();
    }
    protected override void OnHandleDestroyed(EventArgs e){
        frameReady=false;
        base.OnHandleDestroyed(e);
    }
    protected override void OnResize(EventArgs e){
        base.OnResize(e);
        if(frameReady&&IsHandleCreated&&(!nativeCorners||lastState!=WindowState))UpdateCorners();
    }
    void UpdateCorners(){
        lastState=WindowState;
        if(lastState==FormWindowState.Minimized)return;
        bool round=lastState==FormWindowState.Normal;
        if(nativeCorners){
            SetDwm(DWMWA_WINDOW_CORNER_PREFERENCE,round?DWMWCP_ROUND:DWMWCP_DONOTROUND);
        }else if(!round)Region=null;
        else if(Width>0&&Height>0){
            // Older Windows versions have no DWM corner preference.
            using(var path=UiShape.Rounded(new RectangleF(0,0,Width,Height),Math.Max(7,Font.Height/2)))
                Region=new Region(path);
        }
    }
}

sealed class MainWindow : LinkdropWindow {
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
    OperationOutput operationOutput; StringBuilder displayBatch; readonly ToolWindow dependencies;
    string notifiedUpdateKey; bool dialogOpen,downloadRequested;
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
    readonly CaptionButton maximize=new CaptionButton("Maximize");
    readonly Font titleFont=new Font("Segoe UI",13f,FontStyle.Bold);
    Image logo;
    const int WM_GETMINMAXINFO=0x24,WM_NCCALCSIZE=0x83,WM_NCHITTEST=0x84;
    const int WS_SYSMENU=0x80000,WS_THICKFRAME=0x40000,WS_MINIMIZEBOX=0x20000,WS_MAXIMIZEBOX=0x10000;
    [StructLayout(LayoutKind.Sequential)]
    struct MinMaxInfo {
        public Point Reserved,MaxSize,MaxPosition,MinTrackSize,MaxTrackSize;
    }
    internal static Rectangle MaximizeBounds(Rectangle monitor,Rectangle work){
        // MINMAXINFO takes a monitor-relative position, including on monitors
        // to the left of or above the primary display.
        return new Rectangle(work.Left-monitor.Left,work.Top-monitor.Top,work.Width,work.Height);
    }

    [DllImport("user32.dll",EntryPoint="SendMessageW")]
    static extern IntPtr SendMessage(IntPtr hwnd,int message,IntPtr wParam,IntPtr lParam);
    protected override void OnHandleCreated(EventArgs e){
        base.OnHandleCreated(e);
        // Borderless windows still need the large icon for the taskbar and Alt+Tab.
        if(Environment.OSVersion.Platform==PlatformID.Win32NT&&Icon!=null){
            const int WM_SETICON=0x80;
            SendMessage(Handle,WM_SETICON,(IntPtr)1,Icon.Handle);
            SendMessage(Handle,WM_SETICON,IntPtr.Zero,Icon.Handle);
        }
    }

    // Keep Windows sizing, snapping, the system menu and taskbar commands.
    // The title and buttons share our client area instead of a second caption.
    protected override CreateParams CreateParams {
        get{
            var cp=base.CreateParams;
            if(Environment.OSVersion.Platform==PlatformID.Win32NT)
                cp.Style|=WS_SYSMENU|WS_THICKFRAME|WS_MINIMIZEBOX|WS_MAXIMIZEBOX;
            return cp;
        }
    }
    protected override void WndProc(ref Message m){
        if(m.Msg==WM_GETMINMAXINFO&&Environment.OSVersion.Platform==PlatformID.Win32NT){
            // Preserve WinForms tracking limits. Constrain the actual window, not
            // just its client RECT, so no unpainted frame covers the taskbar.
            base.WndProc(ref m);
            var screen=Screen.FromHandle(m.HWnd);
            Rectangle bounds=MaximizeBounds(screen.Bounds,screen.WorkingArea);
            var info=(MinMaxInfo)Marshal.PtrToStructure(m.LParam,typeof(MinMaxInfo));
            info.MaxPosition=bounds.Location;
            info.MaxSize=new Point(bounds.Width,bounds.Height);
            Marshal.StructureToPtr(info,m.LParam,false);
            m.Result=IntPtr.Zero;return;
        }
        if(m.Msg==WM_NCCALCSIZE&&Environment.OSVersion.Platform==PlatformID.Win32NT){
            // The custom title bar fills the window in both states.
            m.Result=IntPtr.Zero;return;
        }
        if(m.Msg==WM_NCHITTEST){
            long pos=m.LParam.ToInt64();
            Point p=PointToClient(new Point(unchecked((short)pos),unchecked((short)(pos>>16))));
            m.Result=(IntPtr)FrameHit(p,ClientSize,Padding,WindowState==FormWindowState.Maximized);
            return;
        }
        base.WndProc(ref m);
    }
    internal static int FrameHit(Point p,Size size,Padding padding,bool maximized){
        const int client=1,caption=2,left=10,right=11,top=12,topLeft=13,topRight=14,bottom=15,bottomLeft=16,bottomRight=17;
        if(!maximized){
            bool l=p.X<padding.Left,r=p.X>=size.Width-padding.Right;
            if(p.Y<padding.Left)return l?topLeft:r?topRight:top;
            if(p.Y>=size.Height-padding.Bottom)return l?bottomLeft:r?bottomRight:bottom;
            if(l||r)return l?left:right;
        }
        return p.Y<padding.Top?caption:client;
    }
    protected override void OnPaint(PaintEventArgs e){
        base.OnPaint(e);
        int height=Padding.Top,side=height*2/3;
        if(logo!=null&&side>0){
            e.Graphics.InterpolationMode=System.Drawing.Drawing2D.InterpolationMode.HighQualityBicubic;
            e.Graphics.DrawImage(logo,new Rectangle(height/3,(height-side)/2,side,side));
            TextRenderer.DrawText(e.Graphics,"Linkdrop",titleFont,new Rectangle(height+6,0,Width/2,height),
                UiTheme.Text,TextFormatFlags.VerticalCenter|TextFormatFlags.Left|TextFormatFlags.SingleLine);
        }
    }
    void ToggleMaximize(){
        WindowState=WindowState==FormWindowState.Maximized?FormWindowState.Normal:FormWindowState.Maximized;
    }
    void BuildCaption(){
        using(var stream=System.Reflection.Assembly.GetExecutingAssembly().GetManifestResourceStream("Linkdrop.logo.png")){
            if(stream!=null)using(var image=Image.FromStream(stream))logo=new Bitmap(image);
        }
        Disposed+=(s,e)=>{if(logo!=null)logo.Dispose();titleFont.Dispose();};
        var minimize=new CaptionButton("Minimize");var close=new CaptionButton("Close");
        minimize.Click+=(s,e)=>WindowState=FormWindowState.Minimized;
        maximize.Click+=(s,e)=>ToggleMaximize();
        close.Click+=(s,e)=>Close();
        settingsButton.Click+=(s,e)=>{dialogOpen=true;try{ShowSettings();}finally{dialogOpen=false;}};
        settingsButton.AccessibleDescription="Appearance, sign-in, advanced options and dependencies";
        Button[] buttons={settingsButton,minimize,maximize,close};
        for(int i=0;i<buttons.Length;i++){
            Button b=buttons[i];b.TabIndex=i;b.Cursor=Cursors.Hand;
            b.Anchor=AnchorStyles.Top|AnchorStyles.Right;
            b.SetBounds(ClientSize.Width-Padding.Right-(buttons.Length-i)*46,Padding.Left,46,Padding.Top-Padding.Left);
            Controls.Add(b);b.BringToFront();appearanceTip.SetToolTip(b,b.Text);
        }
        Resize+=(s,e)=>{
            string name=WindowState==FormWindowState.Maximized?"Restore":"Maximize";
            if(maximize.Text!=name){
                maximize.Text=maximize.AccessibleName=name;appearanceTip.SetToolTip(maximize,name);maximize.Invalidate();
            }
            Invalidate();
        };
    }
    public MainWindow() {
        Padding=new Padding(5,46,5,5);
        Text = "Linkdrop "+AppVersion; Font = new Font("Segoe UI", 10f); ForeColor=ink;
        BackColor=UiTheme.Background; ClientSize=new Size(840, 590); MinimumSize=new Size(740, 520);
        AutoScaleMode=AutoScaleMode.Font; StartPosition=FormStartPosition.CenterScreen;
        dependencies=new ToolWindow(this);
        dependencies.Changed+=RefreshTools;
        Disposed+=(s,e)=>dependencies.Dispose();
        var root=new TableLayoutPanel { Dock=DockStyle.None, Anchor=AnchorStyles.Top|AnchorStyles.Left, Padding=new Padding(22,4,22,16), ColumnCount=1, RowCount=14,AutoScroll=false,GrowStyle=TableLayoutPanelGrowStyle.FixedSize };
        root.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));
        mainHost=new Panel{Dock=DockStyle.Fill,Margin=Padding.Empty}; Controls.Add(mainHost);mainHost.Controls.Add(root);mainLayout=root;
        mainHost.Resize+=(a,b)=>CenterMainContent();LoadSignIn();
        int[] heights={0,34,24,38,28,24,38,24,38,32,0,28,0,42};
        for(int i=0;i<heights.Length;i++) root.RowStyles.Add(i==10?new RowStyle(SizeType.Percent,100):new RowStyle(SizeType.Absolute,heights[i]));
        ShowIcon=true;
        var ownedIcon=System.Drawing.Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        if(ownedIcon!=null){Icon=ownedIcon;Disposed+=(a,b)=>ownedIcon.Dispose();}
        BuildCaption();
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
        mode.SelectedIndexChanged+=(s,e)=>SetFormats(); format.SelectedIndexChanged+=(s,e)=>SetQualities(); SetFormats(); RefreshTools(); Shown+=(s,e)=>dependencies.Scan();
        AcceptButton=start;
        foreach(Control child in root.Controls)child.TabIndex=root.GetRow(child);
        Shown+=(s,e)=>url.Focus();
        Disposed+=(s,e)=>{appearanceTip.Dispose();outputTimer.Dispose();notificationTimer.Dispose();};
        notificationTimer.Tick+=(s,e)=>NotifyDependencyUpdates();notificationTimer.Start();
        outputTimer.Tick+=(s,e)=>DrainOutput(256);
        Activated+=(s,e)=>{if(UiTheme.Refresh()){UiTheme.Apply(this);UpdateStateColor();}};
        UiTheme.Apply(this);UpdateStateColor(); Load+=(s,e)=>{RefreshDetailLayout();SetDetails(false);};
        LocationChanged+=(s,e)=>CenterMainContent();
        FormClosing+=(s,e)=>{if(running==null){downloadRequested=false;CleanupCookie();return;}e.Cancel=true;if(closeAfterOperation)return;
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
        int chrome=Height-ClientSize.Height+Padding.Vertical;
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
        // Preserve a manually enlarged window. Only auto-fit if it was compact.
        bool compact=ClientSize.Height<=MainFixedHeight()+Padding.Vertical+1;
        mainLayout.RowStyles[DetailRow].Height=height;
        // Resize with the row in both directions, so a cleared explanation
        // never leaves an empty band under the actions.
        if(Visible&&IsHandleCreated&&compact&&!detailsVisible)SetDetails(false);
        else if(Visible&&IsHandleCreated){ConfigureMainMinimum();CenterMainContent();mainLayout.PerformLayout();}
        else{CenterMainContent();mainLayout.PerformLayout();}
    }
    void SetDetails(bool show){
        bool changed=detailsVisible!=show;detailsVisible=show;
        detailsToggle.Expanded=show;detailsHost.Controls[0].Visible=show;
        // Only the open log absorbs spare height; collapsed content remains compact.
        int maxHeight=Math.Max(1,Screen.FromControl(this).WorkingArea.Height-(Height-ClientSize.Height)-12);
        int targetHeight=MainTargetHeight()+Padding.Vertical;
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
    void PostCheck(Action action){try{if(!IsDisposed&&!Disposing)BeginInvoke(action);}catch(InvalidOperationException){}}
    bool CanDownload {get{return !dependencies.LocalPending&&!dependencies.Changing&&dependencies.Downloader!=null&&dependencies.FFmpeg!=null;}}
    bool CanRequestDownload {get{return CanDownload||(dependencies.LocalPending&&!dependencies.Changing);}}
    string toolStatus;
    void ShowToolStatus(string message){
        toolStatus=message;
        state.Text=message;
        detail.Text="";
    }
    void RefreshTools(){
        if(running!=null||batch!=null)return;
        if(downloadRequested){
            if(dependencies.LocalPending)return;
            // Consume the click once. Optional tool and catalog checks also notify us.
            downloadRequested=false;
            Busy(false);
            if(CanDownload){StartOperation(false);return;}
        }
        start.Enabled=CanRequestDownload;
        // Keep dependency updates on the existing status line. The separate
        // detail row changes the window height and is reserved for operations.
        if(dependencies.LocalPending){
            if(state.Text!="Invalid video links")ShowToolStatus("Checking required tools…");
        }else if(!start.Enabled){
            string missing=dependencies.Downloader!=null?"FFmpeg and FFprobe":dependencies.FFmpeg!=null?"yt-dlp":"yt-dlp, FFmpeg and FFprobe";
            ShowToolStatus(dependencies.Changing?"Updating tools…":"Missing or unusable "+missing+". See Settings > Dependencies.");
        }else if(state.Text==toolStatus){
            // A later catalog notification must not replace a validation error or download result.
            toolStatus=null;state.Text="Ready to download";
        }
    }
    void NotifyDependencyUpdates(){
        if(dialogOpen||running!=null||batch!=null||dependencies.Checking||dependencies.UpdateCount<=0||String.IsNullOrEmpty(dependencies.UpdateKey)||dependencies.UpdateKey==notifiedUpdateKey||Form.ActiveForm!=this)return;
        notifiedUpdateKey=dependencies.UpdateKey;dialogOpen=true;
        try{using(var notice=new Form{Text="Linkdrop — Dependency updates",Font=Font,ClientSize=new Size(420,170),FormBorderStyle=FormBorderStyle.FixedDialog,StartPosition=FormStartPosition.CenterParent,MinimizeBox=false,MaximizeBox=false,ShowInTaskbar=false}){
            var panel=new TableLayoutPanel{Dock=DockStyle.Fill,Padding=new Padding(20),ColumnCount=1,RowCount=3};panel.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));panel.RowStyles.Add(new RowStyle(SizeType.Absolute,30));panel.RowStyles.Add(new RowStyle(SizeType.Percent,100));panel.RowStyles.Add(new RowStyle(SizeType.Absolute,40));notice.Controls.Add(panel);
            panel.Controls.Add(LabelOf("Dependency updates available",14,true),0,0);var text=LabelOf(dependencies.UpdateCount+" dependency update(s) available. Open the manager to review and install them.",10,false);text.AutoEllipsis=false;panel.Controls.Add(text,0,1);
            var open=new RoundedButton{DialogResult=DialogResult.OK};StyleButton(open,"Review updates",true);var later=new RoundedButton{DialogResult=DialogResult.Cancel};StyleButton(later,"Later",false);panel.Controls.Add(Line(open,later,100),0,2);notice.AcceptButton=open;notice.CancelButton=later;UiTheme.Apply(notice);
            if(notice.ShowDialog(this)==DialogResult.OK)ShowSettings(1);
        }}finally{dialogOpen=false;}
    }
    static TableLayoutPanel StackSections(params Control[] sections){
        var layout=new TableLayoutPanel{Dock=DockStyle.Top,AutoSize=true,AutoSizeMode=AutoSizeMode.GrowAndShrink,ColumnCount=1,RowCount=sections.Length,Margin=Padding.Empty};
        layout.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));
        for(int i=0;i<sections.Length;i++){
            layout.RowStyles.Add(new RowStyle(SizeType.AutoSize));
            sections[i].Margin=Padding.Empty;
            layout.Controls.Add(sections[i],0,i);
        }
        return layout;
    }
    Label SectionTitle(string text,bool divider){
        var title=LabelOf(text,12,true);title.AutoSize=true;title.Padding=new Padding(0,divider?22:4,0,10);
        if(divider)title.Paint+=(a,b)=>{using(var pen=new Pen(UiTheme.Track))b.Graphics.DrawLine(pen,0,5,title.Width,5);};
        return title;
    }
    TableLayoutPanel SettingRow(string heading,string description,Control control,int controlWidth=320){
        var label=LabelOf(description,10,false);label.AutoSize=true;label.AutoEllipsis=false;UiTheme.Role(label,"muted");
        var name=LabelOf(heading,10,true);name.AutoSize=true;
        var left=StackSections(name,label);left.Margin=new Padding(0,6,16,12);
        var row=new TableLayoutPanel{Dock=DockStyle.Top,AutoSize=true,AutoSizeMode=AutoSizeMode.GrowAndShrink,ColumnCount=2,RowCount=1};
        row.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));row.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute,controlWidth));
        row.RowStyles.Add(new RowStyle(SizeType.AutoSize));
        control.Dock=DockStyle.None;control.Anchor=AnchorStyles.Left|AnchorStyles.Right;control.Margin=Padding.Empty;
        row.Controls.Add(left,0,0);row.Controls.Add(control,1,0);return row;
    }
    TableLayoutPanel PreferenceLine(Label label,Control choice){
        var line=Line(label,choice,320);
        label.Margin=new Padding(0,0,12,0);
        return line;
    }
    static TableLayoutPanel PreferenceGroup(params int[] heights){
        var group=new TableLayoutPanel{Dock=DockStyle.Top,AutoSize=true,AutoSizeMode=AutoSizeMode.GrowAndShrink,
            Padding=new Padding(0,4,0,4),ColumnCount=1,RowCount=heights.Length};
        group.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));
        // Let wrapped instructions and warnings take exactly as many lines as needed.
        foreach(int h in heights)group.RowStyles.Add(h==0?new RowStyle(SizeType.AutoSize):new RowStyle(SizeType.Absolute,h));
        return group;
    }
    internal static Rectangle SettingsBounds(Rectangle owner,Rectangle work,Size preferred){
        // Keep the tab strip and footer accessible even when the owner is
        // close to an edge or the dialog has been scaled for larger fonts.
        int inset=Math.Min(12,Math.Min(work.Width,work.Height)/4);
        work.Inflate(-inset,-inset);
        int width=Math.Min(preferred.Width,work.Width),height=Math.Min(preferred.Height,work.Height);
        int x=owner.Left+(owner.Width-width)/2,y=owner.Top+(owner.Height-height)/2;
        return new Rectangle(Math.Max(work.Left,Math.Min(x,work.Right-width)),
            Math.Max(work.Top,Math.Min(y,work.Bottom-height)),width,height);
    }
    void ShowSettings(int initialTab=0){
        using(var d=new LinkdropWindow {Text="Linkdrop — Settings",Font=Font,ClientSize=new Size(752,720),StartPosition=FormStartPosition.Manual,MinimizeBox=false,MaximizeBox=false,ShowInTaskbar=false,BackColor=BackColor,AutoScaleMode=AutoScaleMode.Font}){
            var dialogIcon=System.Drawing.Icon.ExtractAssociatedIcon(Application.ExecutablePath);d.Icon=dialogIcon;d.Disposed+=(a,b)=>{if(dialogIcon!=null)dialogIcon.Dispose();};
            var shell=new TableLayoutPanel{Dock=DockStyle.Fill,Padding=new Padding(32,10,6,20),ColumnCount=1,RowCount=3};
            shell.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));shell.RowStyles.Add(new RowStyle(SizeType.Absolute,42));shell.RowStyles.Add(new RowStyle(SizeType.Percent,100));shell.RowStyles.Add(new RowStyle(SizeType.Absolute,48));d.Controls.Add(shell);
            var strip=new TableLayoutPanel{Dock=DockStyle.Fill,Margin=Padding.Empty,ColumnCount=5,RowCount=1};
            foreach(int width in new[]{132,152,94})strip.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute,width));
            strip.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));
            strip.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute,46));
            var dismiss=new CaptionButton("Close"){Dock=DockStyle.Fill,Margin=Padding.Empty,DialogResult=DialogResult.Cancel};
            strip.Controls.Add(dismiss,4,0);
            strip.MouseDown+=d.DragCaption;
            shell.MouseDown+=d.DragCaption;
            strip.RowStyles.Add(new RowStyle(SizeType.Percent,100));
            var generalTab=new SectionButton("Preferences");var depTab=new SectionButton("Dependencies");var aboutTab=new SectionButton("About");
            strip.Controls.Add(generalTab,0,0);strip.Controls.Add(depTab,1,0);strip.Controls.Add(aboutTab,2,0);
            strip.Paint+=(a,b)=>{using(var pen=new Pen(UiTheme.Track))b.Graphics.DrawLine(pen,0,strip.Height-1,strip.Width,strip.Height-1);};shell.Controls.Add(strip,0,0);
            var pages=new Panel{Dock=DockStyle.Fill,Margin=new Padding(0,16,0,12),BorderStyle=BorderStyle.None};shell.Controls.Add(pages,0,1);
            var general=new SettingsPage();
            var about=new SettingsPage();
            pages.Controls.Add(general);pages.Controls.Add(about);pages.Controls.Add(dependencies);
            Action<int> showSection=delegate(int selected){
                general.Visible=generalTab.Active=selected==0;
                dependencies.Visible=depTab.Active=selected==1;
                about.Visible=aboutTab.Active=selected==2;
            };
            generalTab.Click+=(a,b)=>showSection(0);depTab.Click+=(a,b)=>showSection(1);aboutTab.Click+=(a,b)=>showSection(2);
            showSection(initialTab);
            d.FormClosing+=(a,b)=>{if(dependencies.Changing){b.Cancel=true;showSection(1);}};
            var theme=new RoundedCombo{AccessibleName="Appearance"};SetupCombo(theme,new[]{"System","Light","Dark"});theme.SelectedIndex=(int)UiTheme.Mode;
            var releases=new RoundedButton();StyleButton(releases,"View GitHub releases…",false);releases.Height=32;
            about.SetBody(StackSections(SectionTitle("Linkdrop "+AppVersion+"  ·  Windows preview",false),
                SettingRow("Linkdrop updates","Check GitHub for newer versions.",releases,174),
                SectionTitle("Licence",true),new Label{Text="GNU General Public License v3.0 or later",AutoSize=true}));
            releases.Click+=(a,b)=>{try{using(var launched=Process.Start(new ProcessStartInfo("https://github.com/divemost/divemost-linkdrop/releases"){UseShellExecute=true})){} }catch{MessageBox.Show(d,"Could not open GitHub releases.");}};
            var t=PreferenceGroup(0,42,42,42,0,0,40,32,42);
            var intro=LabelOf("Downloads start anonymously. Choose a sign-in method for YouTube videos that require an account.",10,false);
            intro.AutoEllipsis=false;t.Controls.Add(intro,0,0);
            var method=new RoundedCombo{AccessibleName="Sign-in method"};
            SetupCombo(method,new[]{"No sign-in fallback","Use an exported cookie file","Use my browser"});
            t.Controls.Add(PreferenceLine(LabelOf("Sign-in method",10,true),method),0,1);
            var browser=new RoundedCombo{AccessibleName="Your web browser"};SetupCombo(browser,new string[0]);
            var browserLine=PreferenceLine(LabelOf("Web browser",10,true),browser);t.Controls.Add(browserLine,0,2);
            var profileLabel=LabelOf("Browser profile",10,true);
            var profile=new RoundedCombo{AccessibleName="Browser profile",DropDownWidth=320};SetupCombo(profile,new string[0]);var pick=new RoundedButton();StyleButton(pick,"Browse...",false);
            var fileLabel=LabelOf("No cookie file selected",9,false);fileLabel.BackColor=UiTheme.Background;fileLabel.ForeColor=UiTheme.Text;
            var profileRow=new TableLayoutPanel{Dock=DockStyle.Fill,Margin=new Padding(0),ColumnCount=2,RowCount=1};profileRow.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));profileRow.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute,104));profileRow.RowStyles.Add(new RowStyle(SizeType.Percent,100));
            // Exactly one control occupies the left cell at a time; the button owns its own column.
            profileRow.Controls.Add(profile,0,0);profileRow.Controls.Add(pick,1,0);
            var profileLine=PreferenceLine(profileLabel,profileRow);t.Controls.Add(profileLine,0,3);
            var validation=LabelOf("",9,false);validation.AutoEllipsis=false;t.Controls.Add(validation,0,4);
            var note=LabelOf("",9,false);note.AutoEllipsis=false;t.Controls.Add(note,0,5);
            var help=new RoundedButton();StyleButton(help,"How to export cookies",false);help.Click+=(a,b)=>ShowCookieHelp(d);
            t.Controls.Add(help,0,6);
            string first=FirstVideoLink(url.Text)??"";
            var testLink=new TextBox{AccessibleName="Direct YouTube video link",Text=first};
            var testHint=LabelOf("",10,false);UiTheme.Role(testHint,"muted");
            var test=new RoundedButton();StyleButton(test,"Save and test access",false);
            t.Controls.Add(testHint,0,7);t.Controls.Add(Line(new RoundedField(testLink),test,174),0,8);
            var at=PreferenceGroup(0,42,34,34,42,42,0,32,42);
            var explanation=LabelOf("Leave these settings unchanged unless you need to troubleshoot.",10,false);
            explanation.AutoEllipsis=false;at.Controls.Add(explanation,0,0);
            var c=new RoundedCombo{AccessibleName="Player client"};SetupCombo(c,ClientLabels);c.SelectedIndex=Math.Max(0,Array.IndexOf(ClientIds,selectedClient));
            at.Controls.Add(PreferenceLine(LabelOf("Player client",10,true),c),0,1);
            var f=new ThemeCheckBox{Text="Retry with alternative clients if extraction fails",Checked=autoFallback,Dock=DockStyle.Fill};at.Controls.Add(f,0,2);
            var v=new ThemeCheckBox{Text="Detailed diagnostics (anonymous attempts only)",Checked=diagnostics,Dock=DockStyle.Fill};at.Controls.Add(v,0,3);
            var vc=new RoundedCombo{AccessibleName="Video codec"};SetupCombo(vc,new[]{"Automatic","H.264 / AVC (widely compatible)","VP9","AV1"});vc.SelectedIndex=videoCodec;
            at.Controls.Add(PreferenceLine(LabelOf("Video codec (source)",10,true),vc),0,4);
            var ac=new RoundedCombo{AccessibleName="Audio codec"};SetupCombo(ac,new[]{"Automatic","AAC","Opus"});ac.SelectedIndex=audioCodec;
            at.Controls.Add(PreferenceLine(LabelOf("Audio codec (source)",10,true),ac),0,5);
            var codecHelp=LabelOf("Choose MKV for VP9 or Opus video downloads. Select Original audio to avoid audio conversion.",9,false);
            codecHelp.AutoEllipsis=false;at.Controls.Add(codecHelp,0,6);
            var formatLink=new TextBox{AccessibleName="Video link for format inspection",Text=first};
            var formatHint=LabelOf("",10,false);UiTheme.Role(formatHint,"muted");
            var inspectHere=new RoundedButton();StyleButton(inspectHere,"List available formats",false);
            at.Controls.Add(formatHint,0,7);at.Controls.Add(Line(new RoundedField(formatLink),inspectHere,174),0,8);
            general.SetBody(StackSections(SectionTitle("General",false),SettingRow("Appearance","Choose the colour theme.",theme),
                SectionTitle("Cookies && sign-in",true),t,SectionTitle("Advanced",true),at));
            var ok=new RoundedButton();StyleButton(ok,"Save",true);
            var back=new RoundedButton{DialogResult=DialogResult.Cancel};StyleButton(back,"Cancel",false);
            var dialogActions=Line(new Panel(),Line(back,ok,104),200);
            back.Margin=Padding.Empty;
            ok.Margin=new Padding(8,0,0,0);
            dialogActions.Padding=new Padding(0,16,0,0);dialogActions.Margin=new Padding(0,0,SettingsPage.RightInset,0);dialogActions.Paint+=(a,b)=>{using(var pen=new Pen(UiTheme.Track))b.Graphics.DrawLine(pen,0,0,dialogActions.Width,0);};shell.Controls.Add(dialogActions,0,2);d.AcceptButton=ok;d.CancelButton=back;
            foreach(var combo in new[]{method,browser,profile,c,vc,ac})combo.Margin=new Padding(0,3,0,3);
            help.Dock=DockStyle.None;help.Anchor=AnchorStyles.Left;help.Size=new Size(184,32);help.Margin=Padding.Empty;
            test.Margin=inspectHere.Margin=new Padding(6,5,0,5);
            pick.Margin=new Padding(8,3,0,3);profile.Margin=new Padding(0,3,0,3);
            pick.Dock=DockStyle.None;pick.Anchor=AnchorStyles.Top|AnchorStyles.Left|AnchorStyles.Right;
            Action alignProfile=delegate{int h=profile.Height;if(h<12)h=profile.PreferredHeight;if(h>0&&pick.Height!=h)pick.Height=h;};
            profile.SizeChanged+=(a,b)=>alignProfile();profileRow.Layout+=(a,b)=>alignProfile();alignProfile();
            foreach(var text in new[]{intro,explanation,validation,note,codecHelp}){
                text.AutoSize=true;text.TextAlign=ContentAlignment.TopLeft;
                // Include wrapping in the group's preferred height before the
                // outer stack positions the next section.
                text.Parent.SizeChanged+=(a,b)=>{
                    int width=((Control)a).ClientSize.Width;
                    if(width>0&&text.MaximumSize.Width!=width)text.MaximumSize=new Size(width,0);
                };
                text.Padding=new Padding(0,text==intro||text==explanation?0:8,0,12);
            }
            UiTheme.Role(codecHelp,"muted");
            // A missing saved profile stays unavailable until an explicit selection.
            string chosen=cookieFile;bool doTest=false,doInspect=false;
            bool browsersLoaded=false;
            Action populate=delegate{
                profile.Items.Clear();
                var kind=browser.SelectedItem as BrowserKind;
                if(kind==null)return;
                foreach(string path in kind.Profiles())profile.Items.Add(new BrowserProfile(path));
                // Never substitute the first detected profile for a missing saved one.
                var pref=browserSpec!=null?new[]{savedBrowserName,browserSpec.Substring("firefox:".Length)}:ReadBrowserPreference();
                if(pref.Length!=2||pref[0]!=kind.Name||!kind.HasStore(pref[1]))return;
                foreach(BrowserProfile entry in profile.Items){
                    if(String.Equals(entry.PathValue,pref[1],StringComparison.OrdinalIgnoreCase)){
                        profile.SelectedItem=entry;return;
                    }
                }
                profile.SelectedIndex=profile.Items.Add(new BrowserProfile(pref[1]));
            };
            Action loadBrowsers=delegate{
                if(browsersLoaded)return;
                browsersLoaded=true;
                var kinds=BrowserKind.All();
                browser.Items.AddRange(kinds);
                if(kinds.Length>0)browser.SelectedIndex=Math.Max(0,Array.FindIndex(kinds,k=>k.Name==savedBrowserName));
            };
            Action checks=delegate{
                string issue=dependencies.Changing?"Wait for the current tool change to finish.":dependencies.DownloaderPending?"Checking yt-dlp…":dependencies.Downloader==null?"Check yt-dlp on the Dependencies tab.":null;
                bool selected=method.SelectedIndex==2?profile.SelectedItem!=null:method.SelectedIndex==1&&chosen!=null;
                string testIssue=issue??(!selected?"Choose a profile or cookie file to test access.":!IsYouTubeVideo(CheckLink(testLink.Text))?"Enter a direct YouTube video link to test access.":null);
                string formatIssue=issue??(CheckLink(formatLink.Text)==null?"Enter one video link to list available formats.":null);
                test.Enabled=testIssue==null;inspectHere.Enabled=formatIssue==null;
                testHint.Text=testIssue??"Test access with the selected sign-in without downloading the video.";
                formatHint.Text=formatIssue??"List formats anonymously using saved settings. No download.";
                ok.Enabled=back.Enabled=dismiss.Enabled=!dependencies.Changing;
            };
            testLink.TextChanged+=(a,b)=>checks();formatLink.TextChanged+=(a,b)=>checks();
            float signScale=1;
            Action refresh=delegate{
                bool useBrowser=method.SelectedIndex==2,useFile=method.SelectedIndex==1;
                browserLine.Visible=useBrowser;browser.Enabled=browser.Items.Count>0;profileLine.Visible=useBrowser||useFile;
                // Collapsed fields must not remain in the tab order.
                bool signIn=useBrowser||useFile;
                t.RowStyles[2].Height=useBrowser?42*signScale:0;
                t.RowStyles[3].Height=signIn?42*signScale:0;
                t.RowStyles[6].Height=useFile?40*signScale:0;
                t.RowStyles[7].Height=signIn?32*signScale:0;
                t.RowStyles[8].Height=signIn?42*signScale:0;
                help.Visible=useFile;pick.Enabled=useFile||browser.SelectedItem!=null;
                validation.Visible=note.Visible=testHint.Visible=test.Parent.Visible=signIn;
                checks();
                profileLabel.Text=useFile?"Cookie file":"Browser profile";pick.Text=useFile?"Choose file...":"Browse...";
                if(useFile){if(profileRow.Controls.Contains(profile))profileRow.Controls.Remove(profile);if(!profileRow.Controls.Contains(fileLabel))profileRow.Controls.Add(fileLabel,0,0);}
                else{if(profileRow.Controls.Contains(fileLabel))profileRow.Controls.Remove(fileLabel);if(!profileRow.Controls.Contains(profile)){profileRow.Controls.Add(profile,0,0);UiTheme.ApplyControl(profile);}}
                fileLabel.Text=chosen==null?"No file selected":Path.GetFileName(chosen);
                UiTheme.Role(validation,"muted");validation.ForeColor=muted;UiTheme.Role(note,useBrowser||useFile?"warning":"muted");note.ForeColor=useBrowser||useFile?UiTheme.Warning:muted;
                if(useBrowser){
                    var k=browser.SelectedItem as BrowserKind;
                    if(k==null){validation.Text="No supported browser detected. Install Firefox or LibreWolf, open it once, sign in, then reopen this window. Or use a cookie file.";note.Text="Only Firefox and LibreWolf support direct browser sign-in in this version.";}
                    else{validation.Text=profile.SelectedItem==null?(browserSpec!=null?"Saved profile unavailable. Choose a profile to replace it, or select No sign-in fallback to clear it.":"Choose a profile or browse to its root folder. You can find it in about:profiles."):"Sign into YouTube in "+k.Name+" using this profile before testing.";note.Text="Privacy: saving authorizes future sign-in retries and explicit tests using this profile, including across restarts. yt-dlp may read cookies for other sites. Use your own dedicated profile. Select No sign-in fallback to revoke access.";}
                }
                else if(useFile){note.Text="Cookie files are sensitive. Only the file location is remembered. Linkdrop reads it on a sign-in retry or explicit test. Select No sign-in fallback to revoke access.";if(chosen==null)validation.Text="Select a Netscape-format cookie file.";else try{var report=CookieFile.Read(chosen);validation.Text=report.Summary;UiTheme.Role(validation,report.Usable?"success":"error");validation.ForeColor=report.Usable?teal:UiTheme.Error;}catch{validation.Text="Cannot read cookie file. Export again.";UiTheme.Role(validation,"error");validation.ForeColor=UiTheme.Error;}}
                else{validation.Text="No browser or cookie-file access. Saving clears any remembered sign-in method.";note.Text="You can download public videos without signing in. If YouTube requires verification, choose one of the sign-in options.";}
            };
            browser.SelectedIndexChanged+=(a,b)=>{populate();refresh();};profile.SelectedIndexChanged+=(a,b)=>refresh();method.SelectedIndexChanged+=(a,b)=>{if(method.SelectedIndex==2)loadBrowsers();refresh();};
            pick.Click+=(a,b)=>{if(method.SelectedIndex==2){using(var dlg=new FolderBrowserDialog()){dlg.Description="Select the browser profile folder (not the cookie database file)";if(dlg.ShowDialog(d)==DialogResult.OK){var k=browser.SelectedItem as BrowserKind;if(k==null||!k.HasStore(dlg.SelectedPath)){MessageBox.Show(d,"No compatible cookie store found in this profile folder. Check the browser and profile path.","Browser profile",MessageBoxButtons.OK,MessageBoxIcon.Warning);return;}profile.SelectedIndex=profile.Items.Add(new BrowserProfile(dlg.SelectedPath));}}}else if(method.SelectedIndex==1){using(var dlg=new OpenFileDialog{Filter="Cookie text files (*.txt)|*.txt|All files (*.*)|*.*",CheckFileExists=true,Multiselect=false})if(dlg.ShowDialog(d)==DialogResult.OK){chosen=dlg.FileName;refresh();}}};
            Func<bool> commit=delegate{
                string spec=null,saveMethod="none",savePath=null;
                bool keepMissing=method.SelectedIndex==2&&browserSpec!=null&&profile.SelectedItem==null;
                if(keepMissing){spec=browserSpec;saveMethod=savedBrowserName;savePath=spec.Substring("firefox:".Length);}
                else if(method.SelectedIndex==2){var k=browser.SelectedItem as BrowserKind;var pr=profile.SelectedItem as BrowserProfile;if(k==null||pr==null||!k.HasStore(pr.PathValue)){MessageBox.Show(d,"Choose a detected browser and a valid profile first.","YouTube sign-in",MessageBoxButtons.OK,MessageBoxIcon.Warning);return false;}if(pr.PathValue.Contains("::")){MessageBox.Show(d,"Unsupported profile path.");return false;}spec=k.Engine+":"+pr.PathValue;saveMethod=k.Name;savePath=pr.PathValue;}
                if(method.SelectedIndex==1){try{if(chosen==null||!CookieFile.Read(chosen).Usable)throw new IOException();}catch{MessageBox.Show(d,"Select a usable cookie file first.","Cookie validation",MessageBoxButtons.OK,MessageBoxIcon.Warning);return false;}}
                if(method.SelectedIndex==1){saveMethod="file";savePath=chosen;}
                try{PersistSignIn(saveMethod,savePath);}catch{MessageBox.Show(d,"Could not save sign-in settings. Check your Windows user permissions.","Sign-in settings",MessageBoxButtons.OK,MessageBoxIcon.Warning);return false;}
                bool themeSaved=UiTheme.Set((UiTheme.Choice)theme.SelectedIndex);UiTheme.Apply(this);UiTheme.Apply(d);UpdateStateColor();if(!themeSaved)detail.Text="Appearance changed; Windows could not save the preference.";
                selectedClient=ClientIds[c.SelectedIndex];autoFallback=f.Checked;cookieFile=method.SelectedIndex==1?chosen:null;browserSpec=spec;savedBrowserName=spec==null?null:saveMethod;diagnostics=v.Checked;videoCodec=vc.SelectedIndex;audioCodec=ac.SelectedIndex;return true;
            };
            ok.Click+=(a,b)=>{if(commit())d.DialogResult=DialogResult.OK;};
            string checkUrl=null;
            test.Click+=(a,b)=>{if(test.Enabled&&commit()){checkUrl=CheckLink(testLink.Text);doTest=true;d.DialogResult=DialogResult.OK;}};
            inspectHere.Click+=(a,b)=>{if(inspectHere.Enabled){checkUrl=CheckLink(formatLink.Text);doInspect=true;d.DialogResult=DialogResult.OK;}};
            method.SelectedIndex=browserSpec!=null?2:cookieFile!=null?1:0;refresh();UiTheme.Apply(d);
            d.Load+=(a,b)=>{
                signScale=t.RowStyles[1].Height/42f;
                refresh();
                d.Bounds=SettingsBounds(Bounds,Screen.FromControl(this).WorkingArea,d.Size);
            };
            var wheel=new SettingsWheel(d,()=>general.Visible?general:about.Visible?about:dependencies.Page);
            Application.AddMessageFilter(wheel);
            dependencies.Changed+=checks;
            try{d.ShowDialog(this);}
            finally{Application.RemoveMessageFilter(wheel);dependencies.Changed-=checks;dependencies.Visible=false;pages.Controls.Remove(dependencies);}
            if(d.DialogResult==DialogResult.OK&&(doTest||doInspect))StartOperation(true,doTest,checkUrl);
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
                section("6. Import the file into Linkdrop","Open Settings (gear), choose Cookies and sign-in and Use an exported cookie file, select the file and check the validation message. Click Save or Save and test access. The file location is remembered; normal downloads use it only if YouTube asks for sign-in.");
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
    List<string> Args(string link,string target){var a=new List<string>{"--ignore-config","--no-cookies","--no-cookies-from-browser","--no-playlist","--playlist-items","1","--abort-on-error","--no-overwrites","--windows-filenames","--newline","--progress","--color","never","--no-plugin-dirs","--no-remote-components","--no-js-runtimes"};
        if(dependencies.Runtime!=null)a.AddRange(new[]{"--js-runtimes",dependencies.Runtime});
        if(!inspecting)a.AddRange(new[]{"--ffmpeg-location",Path.GetDirectoryName(dependencies.FFmpeg),"-P",target,"-o","%(title).150B ["+(IsYouTubeVideo(link)?"":"%(extractor_key)s-")+"%(id)s] ["+(mode.SelectedIndex==2?"audio":mode.SelectedIndex==1?"video-only":"video")+"-"+format.Text.ToLowerInvariant()+"-"+quality.Text.Split(' ')[0]+CodecSuffix()+"].%(ext)s","--progress-template","download:LINKDROP:%(progress._percent_str)s | %(progress._speed_str)s | ETA %(progress._eta_str)s"});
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
    void Busy(bool busy){foreach(Control c in new Control[]{url,folder,mode,format,quality,browse,paste,settingsButton})c.Enabled=!busy;cancel.Enabled=busy;start.Enabled=!busy&&CanRequestDownload;}
    void CleanupCookie(){if(cookieCopy!=null){try{PrivateCookieStorage.Delete(cookieCopy);cookieCopy=null;}catch(Exception){Append("Could not remove the temporary cookie copy. Check the Linkdrop application data folder.");}}}
    internal static string CheckLink(string input){
        string[] links;string error;
        return DownloadBatch.TryParse(input,VideoLink,out links,out error)&&links.Length==1?links[0]:null;
    }
    static string FirstVideoLink(string input){string[] links;string error;return DownloadBatch.TryParse(input,VideoLink,out links,out error)?links[0]:null;}
    string ItemState(string text){return batch!=null&&batch.Total>1?"Video "+batch.Number+" of "+batch.Total+" — "+text:text;}
    void StartOperation(bool list,bool testAuth=false,string checkUrl=null){
        if(running!=null||downloadRequested||dependencies.Changing)return;
        if(list&&(dependencies.DownloaderPending||dependencies.Downloader==null))return;
        if(!list&&!CanRequestDownload)return;
        string[] links;string parseError;if(!DownloadBatch.TryParse(list?checkUrl:url.Text,VideoLink,out links,out parseError)){state.Text="Invalid video links";detail.Text=parseError;url.Focus();return;}
        if(!list&&dependencies.LocalPending){
            // Freeze the validated input and settings until the user cancels
            // or all required tools pass. Never start a process on an unverified path.
            downloadRequested=true;Busy(true);
            state.Text="Waiting for required tools before downloading…";detail.Text="";
            return;
        }
        if(testAuth&&(!Authenticated||!IsYouTubeVideo(links[0]))){state.Text="YouTube link required";detail.Text="Sign-in tests are limited to direct YouTube videos.";return;}
        try{
            string dest=folder.Text.Trim();if(!list){if(!Path.IsPathRooted(dest))throw new IOException("Select an absolute download folder.");dest=Path.GetFullPath(dest);Directory.CreateDirectory(dest);}
            if(!list&&format.Text=="MP4"&&mode.SelectedIndex!=2&&(videoCodec==2||(mode.SelectedIndex==0&&audioCodec==2)))throw new IOException("Choose MKV for VP9 or Opus, or change the source codecs under Settings > Preferences > Advanced.");
            log.Clear();cancelled=false;inspecting=list;testingAuth=testAuth;activeLink=links[0];activeTarget=dest;activeAuth=testAuth&&IsYouTubeVideo(activeLink)&&Authenticated;
            batch=list?null:new DownloadBatch(links);
            if(!list&&dependencies.Runtime==null&&IsYouTubeVideo(activeLink))Append("Some YouTube videos need Deno or Node.js. See Settings > Dependencies.");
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
        if(!activeAuth&&autoFallback&&!inspecting)foreach(string c in new[]{"default","android_vr","web_embedded","mweb"})if(c!=selectedClient)clients.Enqueue(c);
    }
    void PrepareAuthentication(){
        if(!IsYouTubeVideo(activeLink))throw new InvalidOperationException("Saved sign-in is only available for direct YouTube videos.");
        if(browserSpec!=null){string path=browserSpec.Substring("firefox:".Length);if(!File.Exists(Path.Combine(path,"cookies.sqlite")))throw new IOException("Saved browser profile is unavailable. Select it again in Settings > Preferences > Cookies and sign-in.");}
        if(cookieFile!=null){CookieFile report;try{report=CookieFile.Read(cookieFile);}catch{throw new IOException("Saved cookie file is missing or unreadable. Select a fresh export in Settings > Preferences > Cookies and sign-in.");}if(!report.Usable)throw new IOException(report.Summary);cookieCopy=PrivateCookieStorage.Create(report);Append("Cookie validation: "+report.Summary.Replace("\n"," "));}
    }
    void FailStart(Exception ex){outputTimer.Stop();operationOutput=null;running=null;CleanupCookie();if(batch!=null&&batch.Total>1){StopBatch("Could not start operation: "+ex.Message);return;}batch=null;Busy(false);progress.Style=ProgressBarStyle.Blocks;state.Text="Could not start operation";detail.Text=ex.Message;Append(ex.Message);SetDetails(true);}
    void LaunchAttempt(){
        activeClient=clients.Dequeue();var buffer=new OperationOutput();operationOutput=buffer;
        Append("--- "+(activeAuth?"Saved sign-in":"No sign-in")+" | Client: "+activeClient+" | "+(testingAuth?"Test access":inspecting?"List formats":"Download")+" ---");
        var args=Args(activeLink,activeTarget);var p=new Process();
        p.StartInfo=new ProcessStartInfo{FileName=dependencies.Downloader,Arguments=String.Join(" ",args.ConvertAll(Quote).ToArray()),UseShellExecute=false,CreateNoWindow=true,WindowStyle=ProcessWindowStyle.Hidden,RedirectStandardOutput=true,RedirectStandardError=true,StandardOutputEncoding=Encoding.UTF8,StandardErrorEncoding=Encoding.UTF8,WorkingDirectory=ProcessSupport.WorkingDirectory};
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
        if(!inspecting&&IsYouTubeVideo(activeLink)&&code!=-1&&outcome.MayAuthenticate(code,cancelled,activeAuth,testingAuth,Authenticated)){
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
        else{state.Text=code==-1?"Operation completion unverified":"Operation failed (exit code "+code+")";detail.Text=code==-1?"Check the output folder and Download details before retrying.":browserError?"Browser cookies inaccessible. Check your Firefox or LibreWolf profile, or import a cookie file.":activeAuth&&authRejected?"Authentication rejected. Verify account access in your browser or export fresh cookies.":authRejected?"YouTube requires sign-in or verification. Open Settings > Preferences > Cookies and sign-in.":outcome.FormatFailure?"Selected quality or source codec is unavailable. Try Automatic codecs or MKV.":"See Download details for the reason.";SetDetails(true);}
    }
    void CancelDownload(){
        if(downloadRequested){
            downloadRequested=false;Busy(false);RefreshTools();
            return;
        }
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
