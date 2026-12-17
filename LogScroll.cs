// SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Runtime.InteropServices;
using System.Windows.Forms;

// Native read-only edit retains text selection, copy, accessibility and keyboard
// navigation. The visible scrollbar is a separate themed control; no timers.
internal sealed class ThemedLogTextBox : TextBox {
    const int EM_GETRECT=0xB2, EM_GETLINECOUNT=0xBA, EM_GETFIRSTVISIBLELINE=0xCE, EM_LINESCROLL=0xB6, EM_LINEINDEX=0xBB, EM_POSFROMCHAR=0xD6;
    [StructLayout(LayoutKind.Sequential)] struct NativeRect { public int Left,Top,Right,Bottom; }
    [DllImport("user32.dll")] static extern IntPtr SendMessage(IntPtr h,int m,IntPtr w,IntPtr l);
    [DllImport("user32.dll",EntryPoint="SendMessageW")] static extern IntPtr SendRect(IntPtr h,int m,IntPtr w,ref NativeRect r);
    internal event EventHandler ViewChanged;
    int wheelRemainder, measuredPitch;
    bool viewPending;
    internal int TotalLines {get{return IsHandleCreated?Math.Max(1,SendMessage(Handle,EM_GETLINECOUNT,IntPtr.Zero,IntPtr.Zero).ToInt32()):1;}}
    internal int FirstLine {get{return IsHandleCreated?Math.Max(0,SendMessage(Handle,EM_GETFIRSTVISIBLELINE,IntPtr.Zero,IntPtr.Zero).ToInt32()):0;}}
    int NativeLinePitch(){
        // Font.Height rounds the managed font metrics and can differ from the
        // actual EDIT row pitch (notably at fractional Windows DPI scales).
        // Read two real wrapped-line origins instead of guessing that pitch.
        if(measuredPitch>0)return measuredPitch;
        int first=FirstLine,total=TotalLines;
        for(int line=first;line<Math.Min(total-1,first+3);line++){
            int a=SendMessage(Handle,EM_LINEINDEX,new IntPtr(line),IntPtr.Zero).ToInt32();
            int b=SendMessage(Handle,EM_LINEINDEX,new IntPtr(line+1),IntPtr.Zero).ToInt32();
            if(a<0||b<0||b>=TextLength)continue;
            int pa=unchecked((int)SendMessage(Handle,EM_POSFROMCHAR,new IntPtr(a),IntPtr.Zero).ToInt64());
            int pb=unchecked((int)SendMessage(Handle,EM_POSFROMCHAR,new IntPtr(b),IntPtr.Zero).ToInt64());
            if(pa==-1||pb==-1)continue;
            int pitch=(short)(pb>>16)-(short)(pa>>16);
            if(pitch>0&&pitch<=Math.Max(4,Font.Height*2)){measuredPitch=pitch;break;}
        }
        return measuredPitch>0?measuredPitch:Math.Max(1,Font.Height);
    }
    internal int PageLines {get{
        if(!IsHandleCreated)return 1;
        NativeRect r=new NativeRect();SendRect(Handle,EM_GETRECT,IntPtr.Zero,ref r);
        return Math.Max(1,(r.Bottom-r.Top)/NativeLinePitch());
    }}
    internal int LastLine {get{return Math.Max(0,TotalLines-PageLines);}}
    internal void ScrollTo(int line){if(!IsHandleCreated)return;int delta=Math.Max(0,Math.Min(LastLine,line))-FirstLine;if(delta!=0)SendMessage(Handle,EM_LINESCROLL,IntPtr.Zero,new IntPtr(delta));NotifyView();}
    internal void ScrollBy(int lines){ScrollTo(FirstLine+lines);}
    // The final full page is the end of the range, not the caret's location.
    internal void FollowEnd(){if(Visible&&!UiTheme.HighContrast)ScrollTo(LastLine);}
    // One edit and one scroll per output batch. Preserve a reader's position
    // when viewing older output; the last page still follows incoming text.
    internal void AppendBounded(string batch,int limit){
        if(String.IsNullOrEmpty(batch)||IsDisposed)return;
        bool follow=!Visible||FirstLine>=Math.Max(0,LastLine-1);
        int first=FirstLine,start=SelectionStart,length=SelectionLength,removed=0;
        int budget=Math.Max(1024,limit);
        if(batch.Length>=budget){batch=batch.Substring(batch.Length-budget);int newline=batch.IndexOf('\n');if(newline>=0)batch=batch.Substring(newline+1);removed=TextLength;Clear();}
        else if(TextLength+batch.Length>budget){
            int excess=TextLength+batch.Length-budget;
            string previous=Text;int next=previous.IndexOf('\n',Math.Min(previous.Length,excess));
            removed=next<0?previous.Length:next+1;
            if(removed>0){Select(0,removed);SelectedText="";}
        }
        Select(TextLength,0);AppendText(batch);
        if(follow){if(UiTheme.HighContrast)ScrollToCaret();else FollowEnd();}
        else{
            int selection=Math.Max(0,Math.Min(TextLength,start-removed));
            Select(selection,Math.Max(0,Math.Min(length-Math.Max(0,removed-start),TextLength-selection)));
            if(removed==0)ScrollTo(first);else ScrollTo(0);
        }
    }

    void NotifyView(){
        if(viewPending||!IsHandleCreated||IsDisposed||Disposing)return;
        viewPending=true;
        try{BeginInvoke((Action)delegate{viewPending=false;if(IsDisposed||Disposing)return;var handler=ViewChanged;if(handler!=null)handler(this,EventArgs.Empty);});}
        catch(InvalidOperationException){viewPending=false;}
    }
    protected override void OnHandleDestroyed(EventArgs e){viewPending=false;measuredPitch=0;base.OnHandleDestroyed(e);}
    protected override void OnHandleCreated(EventArgs e){base.OnHandleCreated(e);NotifyView();}
    protected override void OnTextChanged(EventArgs e){base.OnTextChanged(e);NotifyView();}
    protected override void OnSizeChanged(EventArgs e){measuredPitch=0;base.OnSizeChanged(e);NotifyView();}
    protected override void OnFontChanged(EventArgs e){measuredPitch=0;base.OnFontChanged(e);NotifyView();}
    protected override void WndProc(ref Message m){
        if(m.Msg==0x020A && !UiTheme.HighContrast){ // WM_MOUSEWHEEL
            int delta=(short)((m.WParam.ToInt64()>>16)&0xffff);wheelRemainder+=delta;
            int steps=wheelRemainder/120;wheelRemainder%=120;
            int lines=SystemInformation.MouseWheelScrollLines;
            if(steps!=0&&lines!=0)ScrollBy(-steps*(lines<0?PageLines:lines));m.Result=IntPtr.Zero;return;
        }
        base.WndProc(ref m);
        // Avoid recursive native calls: query messages do not notify.
        switch(m.Msg){case 0x000F:case 0x0115:case 0x0101:case 0x0202:case 0x020A:case EM_LINESCROLL:case 0xB7: NotifyView();break;}
    }
}
internal sealed class ThemedLogPanel : Panel {
    readonly ThemedLogTextBox text;
    readonly ThemedScrollbar bar;
    internal ThemedLogPanel(ThemedLogTextBox text){this.text=text;SetStyle(ControlStyles.UserPaint|ControlStyles.AllPaintingInWmPaint|ControlStyles.OptimizedDoubleBuffer|ControlStyles.ResizeRedraw,true);Margin=new Padding(0,0,0,5);Padding=new Padding(6);UiTheme.Role(this,"surface");
        text.BorderStyle=BorderStyle.None;text.ScrollBars=ScrollBars.None;text.Dock=DockStyle.Fill;text.Margin=Padding.Empty;
        bar=new ThemedScrollbar(text){Dock=DockStyle.Right,Width=14,Margin=Padding.Empty};Controls.Add(text);Controls.Add(bar);bar.BringToFront();
        text.ViewChanged+=(s,e)=>bar.Sync();
    }
    protected override void OnLayout(LayoutEventArgs e){base.OnLayout(e);if(bar==null)return;int w=Math.Max(12,Font.Height*3/4);if(bar.Width!=w)bar.Width=w;}
    protected override void OnPaint(PaintEventArgs e){base.OnPaint(e);if(Width<3||Height<3)return;e.Graphics.Clear(Parent==null?UiTheme.Background:Parent.BackColor);UiShape.Box(e.Graphics,ClientRectangle,UiTheme.Surface,UiTheme.Border,UiShape.Radius(this));}
    internal void ApplyTheme(){if(bar==null)return;bar.Visible=!UiTheme.HighContrast;text.ScrollBars=UiTheme.HighContrast?ScrollBars.Vertical:ScrollBars.None;bar.Sync();bar.Invalidate();Invalidate();}
}
internal sealed class ThemedScrollbar : Control {
    readonly Action<int> move;
    readonly ThemedLogTextBox text;
    readonly int step;
    int first,total,page;bool hover,drag;int grab;
    internal ThemedScrollbar(ThemedLogTextBox text):this(text.ScrollTo,1,"Download details scrollbar"){this.text=text;}
    internal ThemedScrollbar(Action<int> move,int step,string name){
        this.move=move;this.step=step;
        SetStyle(ControlStyles.UserPaint|ControlStyles.AllPaintingInWmPaint|ControlStyles.OptimizedDoubleBuffer|ControlStyles.ResizeRedraw|ControlStyles.Selectable,true);
        TabStop=true;AccessibleName=name;AccessibleRole=AccessibleRole.ScrollBar;
    }
    internal void Sync(){
        if(IsDisposed||text.IsDisposed||!text.IsHandleCreated)return;
        SetRange(text.FirstLine,text.TotalLines,text.PageLines);
    }
    internal void SetRange(int offset,int length,int visible){
        if(offset==first&&total==length&&page==visible)return;
        first=offset;total=length;page=visible;
        AccessibleDescription=Last==0?"All visible":text!=null?String.Format("Line {0} of {1}",first+1,total):Math.Round(first*100.0/Last)+"%";
        Invalidate();
    }
    void ScrollBy(int delta){if(text!=null)text.ScrollBy(delta);else move(first+delta);}
    int Last{get{return Math.Max(0,total-page);}}
    Rectangle Track(){
        int width=Math.Max(1,text==null?Math.Min(Width-6,Math.Max(6,Font.Height/3)):Width-6);
        return new Rectangle((Width-width)/2,2,width,Math.Max(1,Height-4));
    }
    Rectangle Thumb(){
        Rectangle track=Track();int h=track.Height;
        int length=Last==0?h:Math.Min(h,Math.Max(20,(int)Math.Round(h*(double)page/Math.Max(1,total))));
        int travel=h-length;
        int offset=Last==0?0:first>=Last?travel:(int)Math.Round(travel*(double)Math.Max(0,first)/Last);
        return new Rectangle(track.X,track.Y+offset,track.Width,length);
    }
    protected override void OnPaint(PaintEventArgs e){var g=e.Graphics;g.Clear(text==null?UiTheme.Background:UiTheme.Surface);if(Last==0||Height<6)return;g.SmoothingMode=SmoothingMode.AntiAlias;Rectangle track=Track();using(var p=UiShape.Rounded(track,track.Width/2f))using(var b=new SolidBrush(UiTheme.Track))g.FillPath(b,p);Rectangle thumb=Thumb();using(var p=UiShape.Rounded(thumb,thumb.Width/2f))using(var b=new SolidBrush(drag||hover||Focused?UiTheme.Accent:UiTheme.Border))g.FillPath(b,p);if(Focused&&ShowFocusCues)ControlPaint.DrawFocusRectangle(g,ClientRectangle,UiTheme.Text,UiTheme.Surface);}
    protected override void OnMouseEnter(EventArgs e){base.OnMouseEnter(e);hover=true;Invalidate();}
    protected override void OnMouseLeave(EventArgs e){base.OnMouseLeave(e);hover=false;Invalidate();}
    protected override void OnMouseDown(MouseEventArgs e){base.OnMouseDown(e);if(e.Button!=MouseButtons.Left||Last==0)return;Focus();var t=Thumb();if(t.Contains(e.Location)){grab=e.Y-t.Y;drag=true;Capture=true;Invalidate();}else ScrollBy(e.Y<t.Top?-page:page);}
    protected override void OnMouseMove(MouseEventArgs e){base.OnMouseMove(e);if(!drag)return;Rectangle track=Track();int travel=track.Height-Thumb().Height;if(travel>0){int offset=Math.Max(0,Math.Min(travel,e.Y-grab-track.Top));move(offset==travel?Last:(int)Math.Round(offset*(double)Last/travel));}}
    protected override void OnMouseUp(MouseEventArgs e){base.OnMouseUp(e);drag=false;Capture=false;Invalidate();}
    protected override void OnMouseCaptureChanged(EventArgs e){base.OnMouseCaptureChanged(e);if(!Capture){drag=false;Invalidate();}}
    protected override void OnMouseWheel(MouseEventArgs e){base.OnMouseWheel(e);int lines=SystemInformation.MouseWheelScrollLines;if(lines!=0)ScrollBy(-e.Delta/120*(lines<0?page:step*lines));}
    protected override bool IsInputKey(Keys k){switch(k&Keys.KeyCode){case Keys.Up:case Keys.Down:case Keys.PageUp:case Keys.PageDown:case Keys.Home:case Keys.End:return true;default:return base.IsInputKey(k);}}
    protected override void OnKeyDown(KeyEventArgs e){base.OnKeyDown(e);switch(e.KeyCode){case Keys.Up:ScrollBy(-step);break;case Keys.Down:ScrollBy(step);break;case Keys.PageUp:ScrollBy(-page);break;case Keys.PageDown:ScrollBy(page);break;case Keys.Home:move(0);break;case Keys.End:move(Last);break;default:return;}e.Handled=true;e.SuppressKeyPress=true;}
    protected override void OnGotFocus(EventArgs e){base.OnGotFocus(e);Invalidate();}
    protected override void OnLostFocus(EventArgs e){base.OnLostFocus(e);Invalidate();}
}

// An outer clipping panel keeps the themed scroll thumb independent of the
// moving content, including when a sign-in choice adds or removes rows.
internal sealed class SettingsPage : Panel {
    // Shared by the scrolling content, fixed dependency actions and footer.
    internal const int RightInset=26;
    readonly Panel canvas=new Panel();
    readonly ThemedScrollbar bar;
    Control body;
    int offset,wheelRemainder;
    internal SettingsPage(){
        Dock=DockStyle.Fill;
        Padding=new Padding(0,0,RightInset,0);
        bar=new ThemedScrollbar(ScrollTo,18,"Settings scrollbar");
        Controls.Add(canvas);Controls.Add(bar);
    }
    internal void SetBody(Control content){
        body=content;body.Dock=DockStyle.Top;
        canvas.Controls.Add(body);
        body.SizeChanged+=(s,e)=>Arrange();
        WatchFocus(body);
        Arrange();
    }
    void WatchFocus(Control control){
        control.GotFocus+=(s,e)=>{
            if(!control.TabStop||!control.Visible)return;
            int y=PointToClient(control.PointToScreen(Point.Empty)).Y;
            if(y<0)ScrollTo(offset+y-6);
            else if(y+control.Height>Height)ScrollTo(offset+y+control.Height-Height+6);
        };
        foreach(Control child in control.Controls)WatchFocus(child);
    }
    protected override void OnSizeChanged(EventArgs e){base.OnSizeChanged(e);Arrange();}
    void Arrange(){
        if(body==null||ClientSize.Width<=0||ClientSize.Height<=0)return;
        int gutter=Math.Max(18,Font.Height+3);
        bar.SetBounds(Width-gutter+4,0,gutter-4,Height);
        canvas.Width=Math.Max(1,Width-Math.Max(gutter+4,Padding.Right));
        canvas.Height=body.Height;
        bar.Visible=body.Height>Height;
        ScrollTo(offset);
    }
    internal void ScrollTo(int value){
        offset=Math.Max(0,Math.Min(value,body.Height-Height));
        canvas.Top=-offset;
        bar.SetRange(offset,body.Height,Height);
    }
    internal void Wheel(int delta){
        int lines=SystemInformation.MouseWheelScrollLines;
        wheelRemainder+=delta;
        int ticks=wheelRemainder/120;wheelRemainder%=120;
        if(ticks!=0)ScrollTo(offset-ticks*(lines<0?Height:lines*Font.Height));
    }
}

// Wheel input can be delivered to a focused combo even when the pointer is
// over another control. Intercept it for this modal dialog only.
internal sealed class SettingsWheel : IMessageFilter {
    readonly Form dialog;
    readonly Func<SettingsPage> current;
    internal SettingsWheel(Form dialog,Func<SettingsPage> current){this.dialog=dialog;this.current=current;}
    public bool PreFilterMessage(ref Message message){
        const int WM_MOUSEWHEEL=0x20A;
        if(message.Msg!=WM_MOUSEWHEEL||Form.ActiveForm!=dialog||!dialog.Enabled)return false;
        var page=current();
        var combo=dialog.ActiveControl as ComboBox;
        bool open=combo!=null&&combo.DroppedDown;
        if(!open&&!dialog.RectangleToScreen(dialog.ClientRectangle).Contains(Cursor.Position))return false;
        if(open)combo.DroppedDown=false;
        var log=Control.FromHandle(message.HWnd) as ThemedLogTextBox;
        if(log!=null&&log.RectangleToScreen(log.ClientRectangle).Contains(Cursor.Position))return false;
        page.Wheel(unchecked((short)(message.WParam.ToInt64()>>16)));
        return true;
    }
}
