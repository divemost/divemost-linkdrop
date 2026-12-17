// SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.IO;
using System.Drawing;
using System.Text;
using System.Linq;
using System.Runtime.InteropServices;

// Synthetic inputs only. Never read a real browser profile or real cookie export.
static class RegressionTests {
    static int checks;
    static void Check(bool ok,string name){checks++;if(!ok)throw new Exception("FAILED: "+name);Console.WriteLine("PASS: "+name);}
    [DllImport("shell32.dll",SetLastError=true,CharSet=CharSet.Unicode)]static extern IntPtr CommandLineToArgvW(string command,out int argc);
    [DllImport("kernel32.dll")]static extern IntPtr LocalFree(IntPtr p);
    static void QuoteRoundTrip(string value){int count;IntPtr p=CommandLineToArgvW("test.exe "+MainWindow.Quote(value),out count);if(p==IntPtr.Zero)throw new Exception("CommandLineToArgvW failed");try{Check(count==2&&Marshal.PtrToStringUni(Marshal.ReadIntPtr(p,IntPtr.Size))==value,"Argument quoting round-trip #"+(checks+1));}finally{LocalFree(p);}}
    static void CheckSettingsScrolling(){
        using(var page=new SettingsPage()){
            page.Size=new System.Drawing.Size(460,220);
            var contents=new System.Windows.Forms.Panel{Height=600};
            page.SetBody(contents);
            page.ScrollTo(10000);
            Check(contents.Parent.Top==-380,"Scroll to bottom without passing the final row");
            page.ScrollTo(-1);
            Check(contents.Parent.Top==0,"Clamp Settings scroll at top");
            page.Wheel(-60);
            Check(contents.Parent.Top==0,"Accumulate fractional wheel input");
            page.Wheel(-60);
            if(System.Windows.Forms.SystemInformation.MouseWheelScrollLines!=0)
                Check(contents.Parent.Top<0,"Wheel scrolls the Settings body");
            contents.Height=140;
            Check(contents.Parent.Top==0,"Collapsing preferences resets an out-of-range scroll offset");
        }
    }
    [STAThread] static int Main(){
        try{
            CheckSettingsScrolling();
            var settingsSize=new Size(752,720);
            Check(MainWindow.SettingsBounds(new Rectangle(92,45,840,455),new Rectangle(0,0,1024,680),settingsSize)==
                new Rectangle(136,12,752,656),"Short display keeps Settings tabs and footer on screen");
            Check(MainWindow.SettingsBounds(new Rectangle(-1920,0,1920,1040),new Rectangle(-1920,0,1920,1040),settingsSize)==
                new Rectangle(-1336,160,752,720),"Center Settings over a maximized secondary window");
            foreach(string value in new[]{"","space path","C:\\folder with space\\","a\"b","x\\\\\"y","日本語 – español","--dangerous-looking","a&b|c%"})QuoteRoundTrip(value);
            string id="dQw4w9WgXcQ",canonical="https://www.youtube.com/watch?v="+id;
            foreach(string link in new[]{canonical,"https://youtu.be/"+id,"https://www.youtube.com/shorts/"+id,"https://www.youtube.com/live/"+id})Check(MainWindow.VideoLink(link)==canonical,"Canonical video URL");
            foreach(string link in new[]{"https://evil@youtube.com/watch?v="+id,"https://youtube.com:444/watch?v="+id,"--help","https://youtube.com/watch?v=short"})Check(MainWindow.VideoLink(link)==null,"Rejected unsafe or invalid URL");
            Check(MainWindow.VideoLink("http://youtube.com/watch?v="+id)==canonical,"Direct HTTP YouTube canonicalized to HTTPS");
            string other="https://vimeo.com/123456789?token=AbC%2C123#t=10";
            Check(MainWindow.VideoLink(other)==other&&!MainWindow.IsYouTubeVideo(other),"Other website keeps signed query and fragment; no YouTube credentials");
            string lookalike="https://youtube.com.example.org/watch?v="+id;
            Check(MainWindow.VideoLink(lookalike)==lookalike&&!MainWindow.IsYouTubeVideo(lookalike),"Lookalike host is not YouTube authentication eligible");
            Check(MainWindow.IsYouTubeVideo(canonical)&&!MainWindow.IsYouTubeVideo("https://youtu.be/"+id),"Only canonical direct YouTube URL authorizes sign-in");
            foreach(string link in new[]{"file:///C:/test.mp4","ftp://example.com/test.mp4","https://user:pass@example.com/test","https://example.com/a b"})Check(MainWindow.VideoLink(link)==null,"Reject unsupported scheme or unsafe URL");
            string[] batchLinks;string batchError;
            string second="https://www.youtube.com/watch?v=ABCDEFGHIJK";
            Check(DownloadBatch.TryParse(canonical+",  "+second+", https://youtu.be/"+id+",",MainWindow.VideoLink,out batchLinks,out batchError)&&batchLinks.SequenceEqual(new[]{canonical,second}),"Comma-separated URLs preserve order and deduplicate canonical IDs");
            Check(DownloadBatch.TryParse(canonical+", "+other+", "+other,MainWindow.VideoLink,out batchLinks,out batchError)&&batchLinks.SequenceEqual(new[]{canonical,other}),"Mixed-site batch exact deduplication");
            Check(DownloadBatch.TryParse(canonical+", "+second,MainWindow.VideoLink,out batchLinks,out batchError),"Restore two-video test queue");
            var batch=new DownloadBatch(batchLinks);Check(batch.Number==1&&batch.Current==canonical,"First queue item");batch.Record(false);Check(batch.Number==2&&batch.Current==second&&batch.HasNext,"Failure advances to next item");batch.Record(true);Check(!batch.HasNext&&batch.Failed==1&&batch.Summary=="1 succeeded, 1 failed, 0 unfinished (2 total).","Mixed result summary");Check(batch.FailedReport.Contains(canonical)&&!batch.FailedReport.Contains(second),"Failed URLs available for retry");
            Check(DownloadBatch.TryParse(canonical+"\r\n"+second,MainWindow.VideoLink,out batchLinks,out batchError)&&batchLinks.Length==2,"Newline-separated links");
            batch=new DownloadBatch(batchLinks);Check(batch.Summary=="0 succeeded, 0 failed, 2 unfinished (2 total).","Unfinished queue summary");
            Check(!DownloadBatch.TryParse(canonical+", --help",MainWindow.VideoLink,out batchLinks,out batchError)&&batchLinks==null&&batchError.Contains("Link 2"),"Reject invalid queue before starting any item");
            Check(!DownloadBatch.TryParse(", ,",MainWindow.VideoLink,out batchLinks,out batchError),"Reject empty list");
            Check(!DownloadBatch.TryParse(String.Join(",",Enumerable.Range(0,101).Select(i=>"https://youtu.be/"+i.ToString("D11")).ToArray()),MainWindow.VideoLink,out batchLinks,out batchError),"Bound queue to 100 unique videos");
            var a=new AttemptOutcome();a.Observe("[info] Video title: sign in to confirm your age");Check(!a.MayAuthenticate(1,false,false,false,true),"Ordinary log text never enables authentication");
            a.Observe("ERROR: [youtube] Sign in to confirm your age");Check(a.MayAuthenticate(1,false,false,false,true),"Explicit authentication failure retries once");
            Check(!a.MayAuthenticate(0,false,false,false,true),"Success never retries");Check(!a.MayAuthenticate(1,true,false,false,true),"Cancellation never retries");Check(!a.MayAuthenticate(1,false,true,false,true),"No second authentication attempt");Check(!a.MayAuthenticate(1,false,false,true,true),"Explicit test never retries authentication");Check(!a.MayAuthenticate(1,false,false,false,false),"No saved method means no retry");
            a.Observe("LINKDROP: 10%");Check(!a.MayAuthenticate(1,false,false,false,true),"No authentication after media starts");
            a=new AttemptOutcome();a.Observe("ERROR: requested format is not available");Check(a.MayRetryClient(1,false,false,1)&&!a.AuthRequired,"Format failure may change client, not use cookies");Check(!a.MayRetryClient(1,false,true,1),"No client retries with authentication");Check(!a.MayRetryClient(1,false,false,0),"Exhausted retry budget");
            a=new AttemptOutcome();a.Observe("ERROR: disk full");Check(!a.MayRetryClient(1,false,false,3)&&!a.MayAuthenticate(1,false,false,false,true),"Disk error does not retry");
            a=new AttemptOutcome();a.Observe("ERROR: failed to write file named sign in to confirm your age");Check(!a.AuthRequired,"Unrelated error text never enables authentication");
            var output=new OperationOutput();output.Add("ERROR: [youtube] Sign in to confirm your age");for(int i=0;i<5000;i++)output.Add(new string('x',1000));var lines=output.Drain(Int32.MaxValue);Check(lines.Length<=2049&&lines.Sum(x=>x.Length)<530000,"Bounded log buffer");Check(output.Outcome.AuthRequired,"Dropped display lines retain retry classification");Check(output.Drain(20).Length==0,"Queue drains completely");Check(!output.WaitForDrain(1),"Missing EOF has bounded wait");output.Receive(null,true);output.Receive(null,false);Check(output.WaitForDrain(1),"Both EOF markers complete the drain");
            var size=new System.Drawing.Size(840,540);
            var border=new System.Windows.Forms.Padding(5,46,5,5);
            Check(MainWindow.MaximizeBounds(new Rectangle(0,0,1920,1080),new Rectangle(0,0,1920,1032))==
                new Rectangle(0,0,1920,1032),"Maximize leaves the bottom taskbar visible");
            Check(MainWindow.MaximizeBounds(new Rectangle(-1600,0,1600,900),new Rectangle(-1552,0,1552,900))==
                new Rectangle(48,0,1552,900),"Left taskbar uses monitor-relative coordinates");
            Check(MainWindow.MaximizeBounds(new Rectangle(0,-1200,1920,1200),new Rectangle(0,-1160,1920,1160))==
                new Rectangle(0,40,1920,1160),"Top taskbar on a display above the primary");
            Check(MainWindow.FrameHit(new System.Drawing.Point(20,25),size,border,false)==2,"Drag the integrated title");
            Check(MainWindow.FrameHit(new System.Drawing.Point(839,2),size,border,false)==14,"Resize from the top right");
            Check(MainWindow.FrameHit(new System.Drawing.Point(1,330),size,border,true)==1,"No resize when maximized");
            Check(MainWindow.CheckLink("https://youtu.be/"+id)==canonical,"Direct YouTube diagnostic URL");
            Check(MainWindow.CheckLink(canonical+","+second)==null,"Reject multiple diagnostic links");
            Check(MainWindow.CheckLink("")==null&&MainWindow.CheckLink(other)==other,"Format inspection requires one valid link");
            Check(ToolWindow.SelectRuntime(null,null)==null,"No JavaScript runtime required");
            Check(ToolWindow.SelectRuntime("deno.exe","node.exe")=="deno:deno.exe","Prefer Deno");
            Check(ToolWindow.SelectRuntime(null,"node.exe")=="node:node.exe","Compatible Node fallback");
            Check(ToolWindow.CompatibleRuntime("Node.js","v22.0.0")&&!ToolWindow.CompatibleRuntime("Node.js","v21.9.9"),"Node minimum version");
            Check(ToolWindow.CompatibleRuntime("Deno","deno 2.3.0 (stable)")&&!ToolWindow.CompatibleRuntime("Deno","deno 2.2.9"),"Deno minimum version");
            Check(!ToolWindow.CompatibleRuntime("Node.js","v22.0.0-rc.1")&&!ToolWindow.CompatibleRuntime("Deno","bad"),"Reject unverified runtimes");
            Check(ToolWindow.DisplayVersion("yt-dlp","2026.12.06")=="2026.12.06","Compact yt-dlp version");
            Check(ToolWindow.DisplayVersion("FFmpeg","ffmpeg version 9.1-full_build-www.gyan.dev Copyright (c)")=="9.1","Compact FFmpeg release version");
            Check(ToolWindow.DisplayVersion("FFmpeg","ffmpeg version N-12345-gabc")=="N-12345-gabc","Preserve FFmpeg development version");
            Check(ToolWindow.DisplayVersion("Deno","deno 2.9.9 (stable, release, x86_64-pc-windows-msvc)")=="2.9.9","Compact Deno version");
            Check(ToolWindow.DisplayVersion("Deno","Unexpected output")=="Version unknown","Do not invent a version");
            Check(ToolWindow.DependencyStatus(false,false,false,false,false,false,"")=="Not installed","Missing dependency status");
            Check(ToolWindow.DependencyStatus(true,true,true,false,true,false,"2.0")=="New version available — 2.0","Available version status");
            Check(ToolWindow.DependencyStatus(true,true,false,false,true,false,"")=="Up to date","Verified no-upgrade status");
            Check(ToolWindow.DependencyStatus(true,true,false,true,false,false,"")!="Up to date","External tool not declared current");
            Check(ToolWindow.DependencyStatus(true,true,false,true,true,false,"")!="Up to date","Failed catalog check not declared current");
            int percent;
            Check(ToolWindow.TryWinGetProgress("██████░░ 50%",out percent)&&percent==50,"WinGet reported percentage");
            Check(ToolWindow.TryWinGetProgress("████░░ 512 KB / 1 MB",out percent)&&percent==50,"WinGet mixed download units");
            Check(!ToolWindow.TryWinGetProgress("Installer description: 50%",out percent),"Ordinary log percent is not download telemetry");
            Check(!ToolWindow.TryWinGetProgress("████ 1000%",out percent),"Reject invalid percent");
            Check(!ToolWindow.TryWinGetProgress("████ 1 MB / 0 MB",out percent),"Invalid download denominator");
            double bytes,total,rate;
            Check(ToolWindow.TryWinGetProgress("████ 512 KB / 1 MB",out percent,out bytes,out total)&&bytes==524288&&total==1048576,"WinGet byte counts retained");
            Check(ToolWindow.TryWinGetProgress("████ 1,5 MiB / 3 MiB",out percent,out bytes,out total)&&percent==50&&bytes==1572864,"Decimal comma and IEC units");
            Check(ToolWindow.TryWinGetProgress("████ 50%",out percent,out bytes,out total)&&total==0,"Percentage alone does not invent bytes");
            Check(!ToolWindow.TryWinGetProgress("████ -1 MB / 2 MB",out percent,out bytes,out total),"Reject negative byte counts");
            var telemetry=new ToolWindow.TransferTelemetry();telemetry.Observe(0,10000,1);
            Check(!telemetry.TrySpeed(1,out rate),"First sample cannot establish speed");
            telemetry.Observe(1000,10000,1.1);Check(!telemetry.TrySpeed(1.1,out rate),"Buffered samples do not establish speed");
            telemetry.Observe(4000,10000,3);Check(telemetry.TrySpeed(3,out rate)&&rate==2000,"Speed from byte delta and elapsed time");
            telemetry.Observe(2000,10000,2);Check(telemetry.Bytes==4000,"Ignore out-of-order samples");
            Check(!telemetry.TrySpeed(9,out rate),"Stale speed hidden");
            telemetry.Observe(4000,10000,10);Check(!telemetry.TrySpeed(10,out rate),"Repeated rounded counts do not revive stale speed");
            telemetry.Observe(4500,10000,10.1);Check(!telemetry.TrySpeed(10.1,out rate),"Resume after stale reporting needs a new rate window");
            telemetry.Observe(100,20000,11);Check(telemetry.Bytes==100&&!telemetry.TrySpeed(11,out rate),"New transfer resets speed");
            telemetry.Observe(20000,20000,12);Check(!telemetry.TrySpeed(12,out rate),"No speed after download completed");
            telemetry.Reset();Check(!telemetry.HasSample&&ToolWindow.TransferTelemetry.FormatBytes(1572864)=="1.5 MiB","Clear package telemetry and format units");
            Check(ToolWindow.WinGetInstallAccepted(0)&&ToolWindow.WinGetInstallAccepted(unchecked((int)0x8A15002B))&&!ToolWindow.WinGetInstallAccepted(-1),"WinGet success and no applicable update handling");
            string dir=Path.Combine(Path.GetTempPath(),"linkdrop-test-"+Guid.NewGuid().ToString("N"));Directory.CreateDirectory(dir);
            try{string f=Path.Combine(dir,"synthetic.txt");File.WriteAllText(f,"# Netscape HTTP Cookie File\n");Check(!CookieFile.Read(f).Usable,"Empty cookie file");
                long future=(long)(DateTime.UtcNow.AddDays(1)-new DateTime(1970,1,1,0,0,0,DateTimeKind.Utc)).TotalSeconds;
                string row=".youtube.com\tTRUE\t/\tTRUE\t"+future+".75\tSID\tSYNTHETIC_VALUE";
                File.WriteAllText(f,"# Netscape HTTP Cookie File\n"+row+"\n.youtube.com\tTRUE\t/\tTRUE\t1\tSID\tEXPIRED\n.example.org\tTRUE\t/\tTRUE\t0\tSID\tUNRELATED\nmalformed\n");
                var c=CookieFile.Read(f);Check(c.Usable&&c.Active==1&&c.Auth==1&&c.Expired==1&&c.Skipped==2&&c.Normalized==1,"Cookie domain, expiry, malformed rows and timestamp filtering");Check(!c.Summary.Contains("SYNTHETIC_VALUE"),"Validation summary does not leak cookie value");
                string copy=Path.Combine(dir,"copy.txt");c.WriteCopy(copy);Check(CookieFile.Read(copy).Normalized==0,"Normalized copy can be re-read");
                File.WriteAllText(f,new string('x',4*1024*1024+1));bool rejected=false;try{CookieFile.Read(f);}catch(IOException){rejected=true;}Check(rejected,"Oversized cookie file rejected");
            }finally{Directory.Delete(dir,true);}
            Console.WriteLine("All "+checks+" checks passed.");return 0;
        }catch(Exception e){Console.Error.WriteLine(e.Message);return 1;}
    }
}
