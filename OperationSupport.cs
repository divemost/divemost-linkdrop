// SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Security.AccessControl;
using System.Security.Principal;
using System.Text;

// Pure classification: only diagnostic lines can trigger authentication or retries.
internal sealed class AttemptOutcome {
    internal bool AuthRequired, ExtractorFailure, BrowserFailure, FormatFailure, MediaStarted;
    internal void Observe(string line) {
        if (String.IsNullOrEmpty(line)) return;
        if (line.StartsWith("LINKDROP:", StringComparison.Ordinal) || line.StartsWith("[download]", StringComparison.Ordinal) ||
            line.StartsWith("[Merger]", StringComparison.Ordinal) || line.StartsWith("[ExtractAudio]", StringComparison.Ordinal) ||
            line.StartsWith("[VideoRemuxer]", StringComparison.Ordinal)) MediaStarted = true;
        bool error = line.StartsWith("ERROR:", StringComparison.OrdinalIgnoreCase);
        if (!error) return;
        string s = line.ToLowerInvariant();
        bool expired = s.Contains("cookies are no longer valid") || s.Contains("cookies have expired");
        bool youtubeError=error&&(s.StartsWith("error: [youtube]")||s.StartsWith("error: [youtube:"));
        AuthRequired |= youtubeError && (expired || s.Contains("sign in to confirm your age") || s.Contains("age-restricted") ||
            s.Contains("not a bot") || s.Contains("login required") || s.Contains("sign in to confirm"));
        FormatFailure |= s.Contains("requested format is not available");
        ExtractorFailure |= FormatFailure || s.Contains("no video formats") || s.Contains("unable to extract") ||
            s.Contains("no formats found") || s.Contains("player response");
        BrowserFailure |= s.Contains("dpapi") || s.Contains("decrypt") || s.Contains("cookie database") ||
            s.Contains("cookie store") || s.Contains("app-bound");
    }
    internal bool MayAuthenticate(int exitCode, bool cancelled, bool activeAuth, bool testing, bool saved) {
        return exitCode != 0 && !cancelled && !MediaStarted && !activeAuth && !testing && saved && AuthRequired;
    }
    internal bool MayRetryClient(int exitCode, bool cancelled, bool activeAuth, int remaining) {
        return exitCode != 0 && !cancelled && !MediaStarted && !activeAuth && !AuthRequired && !BrowserFailure && ExtractorFailure && remaining > 0;
    }
}

// Bounded producer queue. Classification happens before truncation, so lost
// display lines never change authentication or fallback decisions.
internal sealed class OperationOutput {
    const int Capacity=2048, MaxLine=8192, MaxChars=512*1024;
    readonly object gate=new object();
    readonly Queue<string> lines=new Queue<string>();
    int omitted, chars; bool stdoutDone,stderrDone;
    internal readonly AttemptOutcome Outcome=new AttemptOutcome();
    internal void Receive(string line,bool stdout){if(line!=null){Add(line);return;}lock(gate){if(stdout)stdoutDone=true;else stderrDone=true;System.Threading.Monitor.PulseAll(gate);}}
    internal bool WaitForDrain(int milliseconds){var watch=Stopwatch.StartNew();lock(gate){while(!stdoutDone||!stderrDone){int left=milliseconds-(int)watch.ElapsedMilliseconds;if(left<=0)return false;System.Threading.Monitor.Wait(gate,left);}return true;}}
    internal void Add(string line) {
        if(line==null)return;
        lock(gate){
            Outcome.Observe(line);
            if(line.Length>MaxLine)line=line.Substring(0,MaxLine)+" [line truncated]";
            while(lines.Count>0&&(lines.Count>=Capacity||chars+line.Length>MaxChars)){chars-=lines.Dequeue().Length;omitted++;}
            lines.Enqueue(line);chars+=line.Length;
        }
    }
    internal string[] Drain(int limit) {
        lock(gate){
            var batch=new List<string>(Math.Min(limit,lines.Count)+1);
            if(omitted>0){batch.Add("[Linkdrop] "+omitted.ToString(CultureInfo.InvariantCulture)+" queued log lines omitted.");omitted=0;}
            while(lines.Count>0&&batch.Count<limit){string line=lines.Dequeue();chars-=line.Length;batch.Add(line);}
            return batch.ToArray();
        }
    }
}

internal static class ProcessSupport {
    // Keep the caller's Process object alive throughout termination. No shell.
    // Best-effort tree cancellation; a restricted OS or detached process may defeat it.
    internal static bool StopTree(Process process) {
        try {
            if(process.HasExited)return true;
            int pid=process.Id;
            try {
                using(var killer=Process.Start(new ProcessStartInfo {
                    FileName=Path.Combine(Environment.SystemDirectory,"taskkill.exe"),
                    Arguments="/PID "+pid.ToString(CultureInfo.InvariantCulture)+" /T /F",
                    UseShellExecute=false,CreateNoWindow=true,WorkingDirectory=Environment.SystemDirectory
                })) {
                    if(killer!=null&&!killer.WaitForExit(3000)){try{killer.Kill();}catch(InvalidOperationException){}}
                }
            } catch(System.ComponentModel.Win32Exception){} catch(InvalidOperationException){}
            if(!process.HasExited)process.Kill();
            return process.WaitForExit(3000);
        } catch(InvalidOperationException){try{return process.HasExited;}catch{return false;}}
          catch(System.ComponentModel.Win32Exception){return false;}
    }
    internal static string WorkingDirectory {get{return Environment.SystemDirectory;}}
}

internal static class PrivateCookieStorage {
    // Unique per attempt. Restrict inheritance before any sensitive data is written.
    internal static string Create(CookieFile cookie) {
        string root=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"Linkdrop");
        Directory.CreateDirectory(root);
        string dir=Path.Combine(root,"session-"+Guid.NewGuid().ToString("N"));
        var security=new DirectorySecurity();
        using(var identity=WindowsIdentity.GetCurrent()) {
            security.SetAccessRuleProtection(true,false);
            security.AddAccessRule(new FileSystemAccessRule(identity.User,FileSystemRights.FullControl,
                InheritanceFlags.ContainerInherit|InheritanceFlags.ObjectInherit,PropagationFlags.None,AccessControlType.Allow));
        }
        Directory.CreateDirectory(dir,security);
        string path=Path.Combine(dir,"cookies.txt");
        try{cookie.WriteCopy(path);return path;}
        catch{try{File.Delete(path);Directory.Delete(dir,false);}catch{}throw;}
    }
    internal static void Delete(string path) {
        File.Delete(path);
        // Directory deletion is non-recursive and limited to the generated location.
        string dir=Path.GetDirectoryName(path);if(Directory.Exists(dir))Directory.Delete(dir,false);
    }
}

// One item per canonical video. No parallel processes or cross-item authentication state.
internal sealed class DownloadBatch {
    internal const int MaxVideos=100;
    readonly string[] links;
    int completed, succeeded, failed;
    readonly List<string> failedLinks=new List<string>();
    internal DownloadBatch(string[] items){if(items==null||items.Length==0)throw new ArgumentException("No videos queued.");links=(string[])items.Clone();}
    internal int Total {get{return links.Length;}}
    internal int Number {get{return completed+1;}}
    internal int Failed {get{return failed;}}
    internal bool HasNext {get{return completed<links.Length;}}
    internal string Current {get{return links[completed];}}
    internal string Summary {get{return succeeded+" succeeded, "+failed+" failed, "+(Total-completed)+" unfinished ("+Total+" total).";}}
    internal string FailedReport {get{return failedLinks.Count==0?"":"Failed video links:"+Environment.NewLine+String.Join(Environment.NewLine,failedLinks.ToArray())+Environment.NewLine;}}
    internal void Record(bool success){if(!HasNext)throw new InvalidOperationException("Queue already finished.");if(success)succeeded++;else{failed++;failedLinks.Add(Current);}completed++;}
    internal static bool TryParse(string input,Func<string,string> canonicalize,out string[] result,out string error){
        result=null;error=null;
        if(String.IsNullOrWhiteSpace(input)){error="Paste at least one HTTP or HTTPS media link.";return false;}
        if(input.Length>65536){error="The link list is too long.";return false;}
        var unique=new HashSet<string>(StringComparer.Ordinal);var parsed=new List<string>();int position=0;
        foreach(string raw in input.Split(new[]{',','\r','\n'},StringSplitOptions.None)){
            string text=raw.Trim();if(text.Length==0)continue;position++;
            string canonical=canonicalize(text);
            if(canonical==null){error="Link "+position+" is invalid. Use HTTP or HTTPS media links separated by commas.";return false;}
            if(unique.Add(canonical)){if(parsed.Count==MaxVideos){error="Use at most "+MaxVideos+" different videos per batch.";return false;}parsed.Add(canonical);}
        }
        if(parsed.Count==0){error="Paste at least one HTTP or HTTPS media link.";return false;}
        result=parsed.ToArray();return true;
    }
}
