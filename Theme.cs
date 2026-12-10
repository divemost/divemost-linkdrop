// SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Windows.Forms;
using Microsoft.Win32;

// One palette for all Linkdrop windows. Native dialogs remain Windows-managed.
internal static class UiTheme {
    internal enum Choice { System, Light, Dark }
    internal static Choice Mode { get; private set; }
    internal static bool Dark { get; private set; }
    internal static bool HighContrast { get; private set; }
    static Color C(int r,int g,int b) { return Color.FromArgb(r,g,b); }
    internal static Color Background {get{return HighContrast?SystemColors.Control:Dark?C(22,28,30):C(246,249,248);}}
    internal static Color Surface {get{return HighContrast?SystemColors.Window:Dark?C(32,40,43):Color.White;}}
    internal static Color Text {get{return HighContrast?SystemColors.ControlText:Dark?C(235,242,241):C(25,41,43);}}
    internal static Color Muted {get{return HighContrast?SystemColors.ControlText:Dark?C(190,205,205):C(69,87,89);}}
    internal static Color DisabledSurface {get{return HighContrast?SystemColors.Control:Dark?C(30,38,40):C(232,239,237);}}
    internal static Color DisabledText {get{return HighContrast?SystemColors.GrayText:Dark?C(156,174,175):C(84,101,103);}}
    internal static Color Border {get{return HighContrast?SystemColors.WindowText:Dark?C(102,123,124):C(132,153,151);}}
    internal static Color Primary {get{return HighContrast?SystemColors.Highlight:Dark?C(96,216,197):C(0,100,91);}}
    internal static Color OnPrimary {get{return HighContrast?SystemColors.HighlightText:Dark?C(13,40,36):Color.White;}}
    internal static Color Accent {get{return HighContrast?SystemColors.HotTrack:Dark?C(112,222,205):C(0,100,91);}}
    internal static Color Warning {get{return HighContrast?SystemColors.ControlText:Dark?C(246,201,119):C(124,77,5);}}
    internal static Color Error {get{return HighContrast?SystemColors.ControlText:Dark?C(255,172,174):C(157,27,38);}}
    internal static Color Hover {get{return HighContrast?SystemColors.Highlight:Dark?C(47,65,66):C(227,241,237);}}
    internal static Color Track {get{return HighContrast?SystemColors.ControlDark:Dark?C(53,66,68):C(218,231,228);}}
    internal static void Load(){
        Mode=Choice.System;
        try{using(var key=Registry.CurrentUser.OpenSubKey(@"Software\Linkdrop\Appearance")){int n=key==null?0:Convert.ToInt32(key.GetValue("Theme",0));if(n>=0&&n<=2)Mode=(Choice)n;}}catch{}
        Refresh();
    }
    internal static bool Refresh(){
        bool old=Dark,oldHc=HighContrast;HighContrast=SystemInformation.HighContrast;
        Dark=Mode==Choice.Dark;
        if(Mode==Choice.System){try{using(var key=Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")){Dark=key!=null&&Convert.ToInt32(key.GetValue("AppsUseLightTheme",1))==0;}}catch{Dark=false;}}
        if(HighContrast)Dark=false;
        return old!=Dark||oldHc!=HighContrast;
    }
    internal static bool Set(Choice mode){Mode=mode;Refresh();try{using(var key=Registry.CurrentUser.CreateSubKey(@"Software\Linkdrop\Appearance")){if(key==null)return false;key.SetValue("Theme",(int)mode,RegistryValueKind.DWord);}return true;}catch{return false;}}
    internal static void Role(Control c,string role){c.Tag=role;}
    static bool Is(Control c,string role){return String.Equals(c.Tag as string,role,StringComparison.Ordinal);}
    internal static void Apply(Form form){form.SuspendLayout();try{PaintTree(form);if(form.IsHandleCreated)TitleBar(form);else {form.HandleCreated-=FormHandle;form.HandleCreated+=FormHandle;}}finally{form.ResumeLayout(true);form.Invalidate(true);}}
    static void FormHandle(object sender,EventArgs e){TitleBar((Form)sender);}
    [DllImport("dwmapi.dll")]static extern int DwmSetWindowAttribute(IntPtr hwnd,int attr,ref int value,int size);
    static void TitleBar(Form f){try{int val=Dark?1:0;if(DwmSetWindowAttribute(f.Handle,20,ref val,4)!=0)DwmSetWindowAttribute(f.Handle,19,ref val,4);}catch(DllNotFoundException){}catch(EntryPointNotFoundException){}}
    internal static void ApplyControl(Control c){PaintTree(c);}
    static void PaintTree(Control c){
        c.ForeColor=Is(c,"muted")?Muted:Is(c,"warning")?Warning:Is(c,"error")?Error:Is(c,"success")?Accent:Text;
        if(c is Form||c is TableLayoutPanel||c is Panel||c is Label||c is CheckBox||c is PictureBox)c.BackColor=Is(c,"surface")?Surface:Background;
        if(c is Button){var b=(Button)c;bool main=Is(b,"primary");b.UseVisualStyleBackColor=false;b.FlatStyle=FlatStyle.Flat;b.FlatAppearance.BorderSize=1;b.FlatAppearance.BorderColor=main?Primary:Border;b.BackColor=main?Primary:Surface;b.ForeColor=main?OnPrimary:Text;b.FlatAppearance.MouseOverBackColor=HighContrast?b.BackColor:main?(Dark?C(126,232,215):C(0,84,76)):Hover;b.FlatAppearance.MouseDownBackColor=HighContrast?b.BackColor:main?(Dark?C(70,194,174):C(0,76,69)):Track;}
        var combo=c as ComboBox;if(combo!=null){combo.BackColor=Surface;combo.ForeColor=Text;combo.FlatStyle=FlatStyle.Flat;combo.DrawMode=DrawMode.OwnerDrawFixed;combo.ItemHeight=Math.Max(22,combo.Font.Height+6);combo.DrawItem-=ComboItem;combo.DrawItem+=ComboItem;}
        var box=c as TextBoxBase;if(box!=null){box.BackColor=box.Enabled?Surface:DisabledSurface;box.ForeColor=box.Enabled?Text:DisabledText;box.BorderStyle=box.Parent is RoundedField||box is ThemedLogTextBox?BorderStyle.None:BorderStyle.FixedSingle;var rich=box as RichTextBox;if(rich!=null&&rich.TextLength>0){int start=rich.SelectionStart,len=rich.SelectionLength;rich.SelectAll();rich.SelectionColor=Text;rich.Select(start,len);}}
        var link=c as LinkLabel;if(link!=null){link.LinkColor=Accent;link.ActiveLinkColor=Accent;link.VisitedLinkColor=Accent;}
        var logPanel=c as ThemedLogPanel;if(logPanel!=null)logPanel.ApplyTheme();
        foreach(Control child in c.Controls)PaintTree(child);
    }
    static void ComboItem(object sender,DrawItemEventArgs e){if(e.Index<0)return;var c=(ComboBox)sender;bool selected=(e.State&DrawItemState.Selected)!=0;Color bg=selected?Hover:Surface,fg=c.Enabled?(HighContrast&&selected?SystemColors.HighlightText:Text):DisabledText;using(var b=new SolidBrush(bg))e.Graphics.FillRectangle(b,e.Bounds);var r=Rectangle.Inflate(e.Bounds,-6,0);TextRenderer.DrawText(e.Graphics,c.GetItemText(c.Items[e.Index]),e.Font,r,fg,TextFormatFlags.VerticalCenter|TextFormatFlags.Left|TextFormatFlags.EndEllipsis|TextFormatFlags.NoPrefix);if((e.State&DrawItemState.Focus)!=0)e.DrawFocusRectangle();}
}

// Paint only a thin track and determinate/indeterminate fill; no animation when idle.
internal sealed class ThemeProgress : Control {
    int value,offset;ProgressBarStyle style;readonly Timer timer;
    internal ThemeProgress(){SetStyle(ControlStyles.UserPaint|ControlStyles.AllPaintingInWmPaint|ControlStyles.OptimizedDoubleBuffer|ControlStyles.ResizeRedraw,true);AccessibleName="Download progress";AccessibleRole=AccessibleRole.ProgressBar;TabStop=false;timer=new Timer{Interval=40};timer.Tick+=(s,e)=>{offset=(offset+8)%Math.Max(1,Width+Width/3);Invalidate();};}
    internal int Value {get{return value;}set{int next=Math.Max(0,Math.Min(100,value));if(this.value==next)return;this.value=next;AccessibleDescription=this.value+" percent";Invalidate();}}
    internal ProgressBarStyle Style {get{return style;}set{if(style==value)return;style=value;timer.Enabled=style==ProgressBarStyle.Marquee;AccessibleDescription=timer.Enabled?"Working":this.value+" percent";Invalidate();}}
    internal int MarqueeAnimationSpeed {get{return timer.Interval;}set{timer.Interval=Math.Max(25,value);}}
    protected override void OnPaint(PaintEventArgs e){base.OnPaint(e);var g=e.Graphics;g.Clear(UiTheme.Background);g.SmoothingMode=System.Drawing.Drawing2D.SmoothingMode.AntiAlias;int w=Width,h=Math.Min(8,Height);if(w<=0||h<=0)return;int y=(Height-h)/2;float radius=UiTheme.HighContrast?0:h/2f;using(var path=UiShape.Rounded(new RectangleF(0,y,w,h),radius)){using(var b=new SolidBrush(UiTheme.Track))g.FillPath(b,path);var clip=g.Save();g.SetClip(path);int x=0,fill=w*value/100;if(style==ProgressBarStyle.Marquee){int seg=Math.Max(1,w/3);x=Math.Max(0,offset-seg);fill=Math.Max(0,Math.Min(w,offset)-x);}if(fill>0)using(var b=new SolidBrush(UiTheme.Accent))using(var segment=UiShape.Rounded(new RectangleF(x,y,fill,h),radius))g.FillPath(b,segment);g.Restore(clip);}}
    protected override void Dispose(bool disposing){if(disposing)timer.Dispose();base.Dispose(disposing);}
}
