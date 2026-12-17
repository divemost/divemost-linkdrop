// SPDX-License-Identifier: GPL-3.0-or-later
// Runs against offline tool fixtures in Windows CI and on Debian with check-startup.sh.
using System;
using System.Collections.Generic;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Windows.Forms;

static class StartupTest {
    static bool Windows {get{return Environment.OSVersion.Platform==PlatformID.Win32NT;}}
    static IEnumerable<Control> Children(Control parent){
        foreach(Control item in parent.Controls){
            yield return item;
            foreach(Control child in Children(item))yield return child;
        }
    }
    static void Check(bool ok,string message){
        if(!ok)throw new Exception(message);
    }
    static void Capture(Form window,string name){
        window.Refresh();
        var area=window.RectangleToScreen(window.ClientRectangle);
        using(var image=new Bitmap(area.Width,area.Height)){
            // The Windows runner may have no interactive desktop. Render just the form.
            if(Windows)window.DrawToBitmap(image,window.ClientRectangle);
            else using(var g=Graphics.FromImage(image))g.CopyFromScreen(area.Location,Point.Empty,area.Size);
            image.Save(Path.Combine("bin","screenshots",name+".png"),System.Drawing.Imaging.ImageFormat.Png);
        }
    }
    // Windows CI copies this test executable into its own tools directory
    // under each tool name. No production executable is involved in the mock.
    static void RunFixture(string name,string[] args,string marker){
        if(name=="yt-dlp"){
            if(!args.Contains("--version")){File.AppendAllText(marker+".runs","started\n");return;}
            while(!File.Exists(marker+".ready"))System.Threading.Thread.Sleep(50);
            Console.WriteLine("2026.01.01");
        }else if(name=="ffmpeg")Console.WriteLine("ffmpeg version 7.1");
        else if(name!="ffprobe"||marker.EndsWith("missing",StringComparison.Ordinal))Environment.ExitCode=1;
    }
    [STAThread] static void Main(string[] args){
        string scenario=Environment.GetEnvironmentVariable("SCENARIO");
        string dir=Environment.GetEnvironmentVariable("UI_TEST_DIR");
        Check(!String.IsNullOrEmpty(dir)&&(Windows?Environment.GetEnvironmentVariable("GITHUB_ACTIONS")=="true":
            Environment.GetEnvironmentVariable("HOME")==Path.Combine(dir,"home")),"Use Windows CI or check-startup.sh");
        string marker=Path.Combine(dir,scenario);
        string name=Path.GetFileNameWithoutExtension(Application.ExecutablePath);
        if(Windows&&name!="StartupTest"){RunFixture(name,args,marker);return;}
        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);
        UiTheme.Load();
        UiTheme.Set(UiTheme.Choice.Dark);
        using(var window=new MainWindow())
        using(var timer=new Timer{Interval=350}){
            var controls=Children(window).ToList();
            controls.OfType<TextBox>().Single(b=>b.AccessibleName=="Download folder").Text=Path.Combine(dir,"Downloads");
            var download=controls.OfType<Button>().Single(b=>b.Text=="Download");
            var cancel=controls.OfType<Button>().Single(b=>b.Text=="Cancel");
            var input=controls.OfType<TextBox>().Single(b=>b.AccessibleName=="Media links, separated by commas");
            var progress=controls.OfType<ThemeProgress>().Single();
            var state=controls.OfType<Label>().Single(l=>l.Text=="Checking required tools…");
            Func<Rectangle[]> bounds=()=>new[]{window.Bounds,download.RectangleToScreen(download.ClientRectangle),
                cancel.RectangleToScreen(cancel.ClientRectangle),progress.RectangleToScreen(progress.ClientRectangle)};
            Rectangle[] before=null;
            bool enabled=false;
            int ticks=0;
            timer.Tick+=delegate{
                try{
                    Check(++ticks<40,"Timed out in "+scenario+" at "+state.Text);
                    if(before==null){
                        before=bounds();enabled=download.Enabled;
                        if(scenario=="startup")Capture(window,"checking");
                        else{
                            input.Text="https://example.org/test";
                            download.PerformClick();
                            Check(cancel.Enabled&&!download.Enabled&&!input.Enabled,"Expected a cancellable request");
                            if(scenario=="cancel")cancel.PerformClick();
                        }
                        Check(!File.Exists(marker+".runs"),"Download started before verification");
                        File.WriteAllText(marker+".ready","");
                        return;
                    }
                    if(scenario=="queue"){
                        if(state.Text!="Download complete")return;
                        Check(File.ReadAllLines(marker+".runs").Length==1,"Expected exactly one download");
                    }else{
                        if(state.Text=="Checking required tools…"||cancel.Enabled)return;
                        Check(!File.Exists(marker+".runs"),"Unexpected download");
                        if(scenario=="startup")Capture(window,"ready");
                        Console.WriteLine("Download before {0} enabled={1}, after {2} enabled={3}",before[1],enabled,bounds()[1],download.Enabled);
                        Check(before.SequenceEqual(bounds()),"Window or action row moved");
                        Check(enabled&&input.Enabled&&download.Enabled==(scenario!="missing"),"Wrong button or input state");
                        if(scenario=="missing")Check(state.Text.Contains("FFmpeg"),"Missing tools need guidance");
                    }
                    Console.WriteLine("PASS "+scenario);
                    timer.Stop();window.Close();
                }catch(Exception e){Console.Error.WriteLine("::error::"+scenario+" "+e.Message);Console.Error.WriteLine(e);Environment.Exit(1);}
            };
            window.Shown+=(s,e)=>timer.Start();
            Application.Run(window);
        }
    }
}
