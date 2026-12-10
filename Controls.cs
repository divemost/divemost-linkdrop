// SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Windows.Forms;

// Native controls retain their keyboard, accessibility and event behavior.
internal static class UiShape {
    internal static GraphicsPath Rounded(RectangleF r,float radius){
        var p=new GraphicsPath(); float d=Math.Min(Math.Min(r.Width,r.Height),radius*2);
        if(d<=1){p.AddRectangle(r);return p;}
        p.AddArc(r.X,r.Y,d,d,180,90);p.AddArc(r.Right-d,r.Y,d,d,270,90);p.AddArc(r.Right-d,r.Bottom-d,d,d,0,90);p.AddArc(r.X,r.Bottom-d,d,d,90,90);p.CloseFigure();return p;
    }
    internal static void Box(Graphics g,RectangleF r,Color fill,Color border,float radius){
        // Fill two concentric shapes instead of stroking a centered pen on
        // a clipped edge. Straight edges occupy exactly one device pixel.
        if(r.Width<=2||r.Height<=2)return;
        var state=g.Save();
        try {
            g.SmoothingMode=SmoothingMode.AntiAlias;
            g.PixelOffsetMode=PixelOffsetMode.Half;
            // Callers supply the entire client extent, including both edges.
            using(var path=Rounded(r,radius))using(var brush=new SolidBrush(border))g.FillPath(brush,path);
            var inner=RectangleF.Inflate(r,-1,-1);
            using(var path=Rounded(inner,Math.Max(0,radius-1)))using(var brush=new SolidBrush(fill))g.FillPath(brush,path);
        } finally {g.Restore(state);}
    }
    internal static float Radius(Control c){return UiTheme.HighContrast?0:Math.Max(5,c.Font.Height*0.35f);}
}
internal class RoundedButton : Button {
    bool hover,pressed;
    internal RoundedButton(){SetStyle(ControlStyles.UserPaint|ControlStyles.AllPaintingInWmPaint|ControlStyles.OptimizedDoubleBuffer|ControlStyles.ResizeRedraw,true);FlatStyle=FlatStyle.Flat;UseVisualStyleBackColor=false;}
    protected override void OnMouseEnter(EventArgs e){base.OnMouseEnter(e);hover=true;Invalidate();}
    protected override void OnMouseLeave(EventArgs e){base.OnMouseLeave(e);hover=false;pressed=false;Invalidate();}
    protected override void OnMouseDown(MouseEventArgs e){base.OnMouseDown(e);if(e.Button==MouseButtons.Left)pressed=true;Invalidate();}
    protected override void OnMouseUp(MouseEventArgs e){base.OnMouseUp(e);pressed=false;Invalidate();}
    protected override void OnMouseCaptureChanged(EventArgs e){base.OnMouseCaptureChanged(e);pressed=false;Invalidate();}
    protected override void OnKeyDown(KeyEventArgs e){base.OnKeyDown(e);if(e.KeyCode==Keys.Space){pressed=true;Invalidate();}}
    protected override void OnKeyUp(KeyEventArgs e){base.OnKeyUp(e);pressed=false;Invalidate();}
    protected override void OnEnabledChanged(EventArgs e){base.OnEnabledChanged(e);pressed=false;hover=false;Invalidate();}
    protected override void OnGotFocus(EventArgs e){base.OnGotFocus(e);Invalidate();}
    protected override void OnLostFocus(EventArgs e){base.OnLostFocus(e);pressed=false;Invalidate();}
    protected override void OnPaint(PaintEventArgs e){
        if(UiTheme.HighContrast&&!(this is ThemeButton)&&!(this is SettingsButton)){base.OnPaint(e);return;}
        var g=e.Graphics;g.Clear(Parent==null?UiTheme.Background:Parent.BackColor);g.SmoothingMode=SmoothingMode.AntiAlias;
        bool main=String.Equals(Tag as string,"primary",StringComparison.Ordinal);Color bg=Enabled?(pressed?FlatAppearance.MouseDownBackColor:hover?FlatAppearance.MouseOverBackColor:BackColor):UiTheme.DisabledSurface;
        Color fg=Enabled?(main?UiTheme.OnPrimary:UiTheme.Text):UiTheme.DisabledText;
        Color border=Focused?UiTheme.Accent:Enabled&&main?bg:UiTheme.Border;
        UiShape.Box(g,new RectangleF(0,0,Width,Height),bg,border,UiShape.Radius(this));
        DrawContent(g,fg);if(Focused&&ShowFocusCues&&Width>8&&Height>8)ControlPaint.DrawFocusRectangle(g,Rectangle.Inflate(ClientRectangle,-4,-4),fg,bg);
    }
    protected virtual void DrawContent(Graphics g,Color fg){TextRenderer.DrawText(g,Text,Font,Rectangle.Inflate(ClientRectangle,-7,-2),fg,TextFormatFlags.HorizontalCenter|TextFormatFlags.VerticalCenter|TextFormatFlags.EndEllipsis|TextFormatFlags.SingleLine|TextFormatFlags.NoPrefix);}
}
// A themed section selector without the native TabControl frame.
internal sealed class SectionButton : RoundedButton {
    bool active;
    internal SectionButton(string title){Text=title;AccessibleName=title;Cursor=Cursors.Hand;Margin=Padding.Empty;Dock=DockStyle.Fill;}
    internal bool Active {get{return active;}set{active=value;AccessibleDescription=value?"Current section":"Open section";Invalidate();}}
    protected override void OnPaint(PaintEventArgs e){
        var g=e.Graphics;bool hover=ClientRectangle.Contains(PointToClient(Cursor.Position));
        Color bg=UiTheme.HighContrast&&active?SystemColors.Highlight:hover?UiTheme.Hover:UiTheme.Background,fg=UiTheme.HighContrast&&(active||hover)?SystemColors.HighlightText:active?UiTheme.Text:UiTheme.Muted;
        g.Clear(bg);
        TextRenderer.DrawText(g,Text,Font,new Rectangle(0,0,Width,Math.Max(1,Height-3)),fg,TextFormatFlags.HorizontalCenter|TextFormatFlags.VerticalCenter|TextFormatFlags.NoPrefix|TextFormatFlags.EndEllipsis);
        using(var b=new SolidBrush(UiTheme.Track))g.FillRectangle(b,0,Math.Max(0,Height-1),Width,1);
        if(active)using(var b=new SolidBrush(UiTheme.Accent))g.FillRectangle(b,0,Math.Max(0,Height-2),Width,2);
        if(Focused&&ShowFocusCues&&Width>8&&Height>8)ControlPaint.DrawFocusRectangle(g,Rectangle.Inflate(ClientRectangle,-3,-4),fg,bg);
    }
}
// Keep native CheckBox behavior while drawing a consistent themed indicator.
internal sealed class ThemeCheckBox : CheckBox {
    internal ThemeCheckBox(){SetStyle(ControlStyles.UserPaint|ControlStyles.AllPaintingInWmPaint|ControlStyles.OptimizedDoubleBuffer|ControlStyles.ResizeRedraw,true);UseVisualStyleBackColor=false;}
    protected override void OnCheckedChanged(EventArgs e){base.OnCheckedChanged(e);Invalidate();}
    protected override void OnGotFocus(EventArgs e){base.OnGotFocus(e);Invalidate();}
    protected override void OnLostFocus(EventArgs e){base.OnLostFocus(e);Invalidate();}
    protected override void OnEnabledChanged(EventArgs e){base.OnEnabledChanged(e);Invalidate();}
    protected override void OnPaint(PaintEventArgs e){
        if(UiTheme.HighContrast){base.OnPaint(e);return;}
        var g=e.Graphics;g.Clear(Parent==null?UiTheme.Background:Parent.BackColor);g.SmoothingMode=SmoothingMode.AntiAlias;
        int size=Math.Max(14,Font.Height-2),y=(Height-size)/2;
        Color fg=Enabled?UiTheme.Text:UiTheme.DisabledText;
        Color fill=Checked&&Enabled?UiTheme.Primary:Enabled?UiTheme.Surface:UiTheme.DisabledSurface;
        UiShape.Box(g,new RectangleF(0,y,size,size),fill,Checked&&Enabled?fill:Focused?UiTheme.Accent:UiTheme.Border,3);
        if(Checked)using(var pen=new Pen(Enabled?UiTheme.OnPrimary:UiTheme.DisabledText,1.7f)){pen.StartCap=pen.EndCap=LineCap.Round;pen.LineJoin=LineJoin.Round;g.DrawLines(pen,new[]{new PointF(size*.23f,y+size*.50f),new PointF(size*.43f,y+size*.70f),new PointF(size*.78f,y+size*.30f)});}
        var r=new Rectangle(size+9,0,Math.Max(1,Width-size-9),Height);
        TextRenderer.DrawText(g,Text,Font,r,fg,TextFormatFlags.Left|TextFormatFlags.VerticalCenter|TextFormatFlags.EndEllipsis|TextFormatFlags.SingleLine|TextFormatFlags.NoPrefix);
        if(Focused&&ShowFocusCues)ControlPaint.DrawFocusRectangle(g,Rectangle.Inflate(r,-1,-3),fg,BackColor);
    }
}
internal sealed class ThemeButton : RoundedButton {
    internal UiTheme.Choice? FixedChoice {get;private set;}
    internal ThemeButton():this(null){}
    internal ThemeButton(UiTheme.Choice? choice){FixedChoice=choice;AccessibleName="Appearance";AccessibleDescription="Choose system, light or dark theme";Text="Theme";}
    internal void SetSelected(bool selected){UiTheme.Role(this,selected?"primary":"secondary");AccessibleDescription=selected?"Current theme":"Choose theme";}
    protected override void DrawContent(Graphics g,Color fg){DrawGlyph(g,FixedChoice??UiTheme.Mode,fg,Width,Height);}
    internal static void DrawGlyph(Graphics g,UiTheme.Choice choice,Color fg,int width,int height){
        g.SmoothingMode=SmoothingMode.AntiAlias;
        float x=width/2f,y=height/2f,s=Math.Max(5,Math.Min(width,height)*.25f);
        using(var pen=new Pen(fg,Math.Max(1.35f,s*.22f))){pen.StartCap=pen.EndCap=LineCap.Round;pen.LineJoin=LineJoin.Round;
            if(choice==UiTheme.Choice.Light){g.DrawEllipse(pen,x-s*.48f,y-s*.48f,s*.96f,s*.96f);for(int i=0;i<8;i++){double a=i*Math.PI/4;g.DrawLine(pen,x+(float)Math.Cos(a)*s*.73f,y+(float)Math.Sin(a)*s*.73f,x+(float)Math.Cos(a)*s,y+(float)Math.Sin(a)*s);}}
            else if(choice==UiTheme.Choice.Dark){using(var path=new GraphicsPath()){path.AddArc(x-s*.9f,y-s*.9f,s*1.8f,s*1.8f,-100,-245);PointF end=path.GetLastPoint();path.AddBezier(end,new PointF(x-s*.15f,y+s*.65f),new PointF(x-s*.56f,y-s*.38f),new PointF(x-s*.156f,y-s*.886f));path.CloseFigure();g.DrawPath(pen,path);}}
            else{g.DrawRectangle(pen,x-s,y-s*.72f,s*2,s*1.36f);g.DrawLine(pen,x,y+s*.64f,x,y+s);g.DrawLine(pen,x-s*.45f,y+s,x+s*.45f,y+s);}
        }
    }
}
// A gear drawn in the same stroke weight and size as the appearance glyphs.
// Keep Button's native keyboard activation and accessible name in every theme.
internal sealed class SettingsButton : RoundedButton {
    internal SettingsButton(){Text="Settings";AccessibleName="Settings";AccessibleDescription="YouTube sign-in and advanced download options";}
    protected override void DrawContent(Graphics g,Color fg){
        float x=Width/2f,y=Height/2f,r=Math.Max(4,Math.Min(Width,Height)*.28f);
        var points=new PointF[32];
        // Eight evenly spaced teeth; inner and outer radii are proportional.
        for(int i=0;i<points.Length;i++){
            int corner=i%4;double angle=(i/4)*Math.PI/4+(corner-1.5)*Math.PI/18;
            float radius=(corner==1||corner==2)?r:r*.73f;
            points[i]=new PointF(x+(float)Math.Cos(angle)*radius,y+(float)Math.Sin(angle)*radius);
        }
        using(var pen=new Pen(fg,Math.Max(1.35f,r*.19f))){
            pen.LineJoin=LineJoin.Round;g.SmoothingMode=SmoothingMode.AntiAlias;g.DrawPolygon(pen,points);
            float inner=r*.31f;g.DrawEllipse(pen,x-inner,y-inner,inner*2,inner*2);
        }
    }
}
// A compact disclosure row, not a bordered action button. Keyboard activation
// is inherited from Button; text and accessible state follow the log visibility.
internal sealed class DetailsDisclosure : RoundedButton {
    bool expanded;
    internal DetailsDisclosure(){Text="Download details";AccessibleName="Download details";AccessibleDescription="Collapsed; press to expand";Cursor=Cursors.Hand;}
    internal bool Expanded {get{return expanded;}set{expanded=value;AccessibleDescription=value?"Expanded; press to collapse":"Collapsed; press to expand";Invalidate();}}
    protected override void OnPaint(PaintEventArgs e){
        var g=e.Graphics;Color bg=Parent==null?UiTheme.Background:Parent.BackColor;
        bool hover=ClientRectangle.Contains(PointToClient(Cursor.Position));
        Color fg=Enabled?(hover||Focused?UiTheme.Accent:UiTheme.Muted):UiTheme.DisabledText;
        g.Clear(bg);g.SmoothingMode=SmoothingMode.AntiAlias;
        int inset=Math.Max(4,Font.Height/4),icon=Math.Max(12,Font.Height),cy=Height/2;
        float x=inset+icon/2f,y=cy;
        using(var pen=new Pen(fg,1.6f)){pen.StartCap=pen.EndCap=LineCap.Round;pen.LineJoin=LineJoin.Round;
            if(expanded)g.DrawLines(pen,new[]{new PointF(x-4,y-2),new PointF(x,y+2),new PointF(x+4,y-2)});
            else g.DrawLines(pen,new[]{new PointF(x-2,y-4),new PointF(x+2,y),new PointF(x-2,y+4)});
        }
        int left=inset+icon+6;
        TextRenderer.DrawText(g,Text,Font,new Rectangle(left,0,Math.Max(1,Width-left-4),Height),fg,TextFormatFlags.Left|TextFormatFlags.VerticalCenter|TextFormatFlags.EndEllipsis|TextFormatFlags.SingleLine|TextFormatFlags.NoPrefix);
        if(Focused&&ShowFocusCues&&Width>8&&Height>8)ControlPaint.DrawFocusRectangle(g,Rectangle.Inflate(ClientRectangle,-2,-2),fg,bg);
    }
}
// DropDownList keeps its native popup, selection events and keyboard support.
// Paint over the closed native field (including its otherwise white arrow).
internal sealed class RoundedCombo : ComboBox {
    const int WM_PAINT=0x000F,WM_PRINTCLIENT=0x0318;
    bool hover;
    internal RoundedCombo(){DropDownStyle=ComboBoxStyle.DropDownList;DrawMode=DrawMode.OwnerDrawFixed;FlatStyle=FlatStyle.Flat;}
    protected override void WndProc(ref Message m){
        base.WndProc(ref m);
        if(UiTheme.HighContrast||IsDisposed||!IsHandleCreated||Width<12||Height<8)return;
        if(m.Msg==WM_PAINT){using(var g=Graphics.FromHwnd(Handle))PaintClosed(g);}
        else if(m.Msg==WM_PRINTCLIENT&&m.WParam!=IntPtr.Zero){using(var g=Graphics.FromHdc(m.WParam))PaintClosed(g);}
    }
    void PaintClosed(Graphics g){
        g.Clear(Parent==null?UiTheme.Background:Parent.BackColor);g.SmoothingMode=SmoothingMode.AntiAlias;
        Color bg=Enabled?(hover?UiTheme.Hover:UiTheme.Surface):UiTheme.DisabledSurface,fg=Enabled?UiTheme.Text:UiTheme.DisabledText;
        UiShape.Box(g,new RectangleF(0,0,Width,Height),bg,Focused?UiTheme.Accent:UiTheme.Border,UiShape.Radius(this));
        int arrowWidth=Math.Max(26,Font.Height+10);var r=new Rectangle(8,0,Math.Max(1,Width-arrowWidth-11),Height);
        TextRenderer.DrawText(g,SelectedIndex<0?"":GetItemText(SelectedItem),Font,r,fg,TextFormatFlags.Left|TextFormatFlags.VerticalCenter|TextFormatFlags.EndEllipsis|TextFormatFlags.SingleLine|TextFormatFlags.NoPrefix);
        float x=Width-arrowWidth/2f,y=Height/2f;using(var pen=new Pen(fg,1.6f)){pen.StartCap=pen.EndCap=LineCap.Round;pen.LineJoin=LineJoin.Round;g.DrawLines(pen,new[]{new PointF(x-4,y-2),new PointF(x,y+2),new PointF(x+4,y-2)});}
        if(Focused&&ShowFocusCues)ControlPaint.DrawFocusRectangle(g,Rectangle.Inflate(r,-1,-4),fg,bg);
    }
    protected override void OnMouseEnter(EventArgs e){base.OnMouseEnter(e);hover=true;Invalidate();}
    protected override void OnMouseLeave(EventArgs e){base.OnMouseLeave(e);hover=false;Invalidate();}
    protected override void OnSelectedIndexChanged(EventArgs e){base.OnSelectedIndexChanged(e);Invalidate();}
    protected override void OnEnabledChanged(EventArgs e){base.OnEnabledChanged(e);Invalidate();}
    protected override void OnGotFocus(EventArgs e){base.OnGotFocus(e);Invalidate();}
    protected override void OnLostFocus(EventArgs e){base.OnLostFocus(e);Invalidate();}
    protected override void OnDropDownClosed(EventArgs e){base.OnDropDownClosed(e);Invalidate();}
}
internal sealed class RoundedField : Panel {
    readonly TextBox input;
    internal RoundedField(TextBox input){this.input=input;SetStyle(ControlStyles.UserPaint|ControlStyles.AllPaintingInWmPaint|ControlStyles.OptimizedDoubleBuffer|ControlStyles.ResizeRedraw,true);Dock=DockStyle.Fill;Margin=new Padding(0,4,2,4);TabStop=false;AutoSize=false;input.Dock=DockStyle.None;input.Anchor=AnchorStyles.Top|AnchorStyles.Left;input.Margin=Padding.Empty;input.BorderStyle=BorderStyle.None;Controls.Add(input);input.GotFocus+=(s,e)=>Invalidate();input.LostFocus+=(s,e)=>Invalidate();input.EnabledChanged+=(s,e)=>{input.BackColor=input.Enabled?UiTheme.Surface:UiTheme.DisabledSurface;Invalidate();};}
    bool arranging;
    void ArrangeInput(){
        if(input==null||arranging||Width<2||Height<2)return;
        arranging=true;try{
            int inset=Math.Max(8,input.Font.Height/2);
            int h=input.PreferredHeight;
            var bounds=new Rectangle(inset,Math.Max(1,(ClientSize.Height-h)/2),Math.Max(1,ClientSize.Width-2*inset),h);
            if(input.Bounds!=bounds)input.Bounds=bounds;
        }finally{arranging=false;}
    }
    protected override void OnLayout(LayoutEventArgs e){base.OnLayout(e);ArrangeInput();}
    protected override void OnSizeChanged(EventArgs e){base.OnSizeChanged(e);ArrangeInput();}
    protected override void OnFontChanged(EventArgs e){base.OnFontChanged(e);ArrangeInput();}
    protected override void OnMouseDown(MouseEventArgs e){base.OnMouseDown(e);if(input!=null&&input.Enabled)input.Focus();}
    protected override void OnPaint(PaintEventArgs e){base.OnPaint(e);if(input==null)return;var g=e.Graphics;g.Clear(Parent==null?UiTheme.Background:Parent.BackColor);g.SmoothingMode=SmoothingMode.AntiAlias;UiShape.Box(g,new RectangleF(0,0,Width,Height),input.Enabled?UiTheme.Surface:UiTheme.DisabledSurface,input.Focused?UiTheme.Accent:UiTheme.Border,UiShape.Radius(this));}
}

// Render the approved logo once at the exact on-screen pixel size, without a second Zoom resample.
internal sealed class CrispLogo : PictureBox {
    Bitmap rendered;
    Image source;
    Size renderedSize;
    protected override void OnPaint(PaintEventArgs e){
        Image image=Image;
        if(image==null||ClientSize.Width<=0||ClientSize.Height<=0)return;
        float scale=Math.Min((float)ClientSize.Width/image.Width,(float)ClientSize.Height/image.Height);
        var size=new Size(Math.Max(1,(int)Math.Round(image.Width*scale)),Math.Max(1,(int)Math.Round(image.Height*scale)));
        if(rendered==null||source!=image||renderedSize!=size){
            if(rendered!=null)rendered.Dispose();
            rendered=new Bitmap(size.Width,size.Height,System.Drawing.Imaging.PixelFormat.Format32bppPArgb);
            using(var g=Graphics.FromImage(rendered))using(var attributes=new System.Drawing.Imaging.ImageAttributes()){
                g.CompositingMode=CompositingMode.SourceCopy;
                g.InterpolationMode=InterpolationMode.HighQualityBilinear;
                g.PixelOffsetMode=PixelOffsetMode.Half;
                attributes.SetWrapMode(WrapMode.TileFlipXY);
                g.DrawImage(image,new Rectangle(Point.Empty,size),0,0,image.Width,image.Height,GraphicsUnit.Pixel,attributes);
            }
            source=image;renderedSize=size;
        }
        e.Graphics.DrawImageUnscaled(rendered,(ClientSize.Width-size.Width)/2,(ClientSize.Height-size.Height)/2);
    }
    protected override void Dispose(bool disposing){if(disposing&&rendered!=null){rendered.Dispose();rendered=null;}base.Dispose(disposing);}
}
