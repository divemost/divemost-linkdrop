// SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.Collections.Generic;
using System.IO;
using Microsoft.Win32;

// Detect only supported Gecko browsers, without opening any cookie database.
sealed class BrowserKind {
    public readonly string Name, Engine, Root;
    readonly string executable, installFolder;
    BrowserKind(string name,string root,string exe,string folder){Name=name;Engine="firefox";Root=root;executable=exe;installFolder=folder;}
    public override string ToString(){return Name;}
    public static BrowserKind[] All(){
        string r=Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData);
        var candidates=new[]{new BrowserKind("Firefox",Path.Combine(r,"Mozilla","Firefox","Profiles"),"firefox.exe","Mozilla Firefox"),new BrowserKind("LibreWolf",Path.Combine(r,"librewolf","Profiles"),"librewolf.exe","LibreWolf")};
        var detected=new List<BrowserKind>();
        foreach(var b in candidates)if(b.Detected())detected.Add(b);
        return detected.ToArray();
    }
    bool Detected(){
        if(Profiles().Count>0)return true;
        try{
            foreach(string parent in new[]{Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles),Environment.GetFolderPath(Environment.SpecialFolder.ProgramFilesX86),Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"Programs")}){
                if(!String.IsNullOrEmpty(parent)&&File.Exists(Path.Combine(parent,installFolder,executable)))return true;
            }
        }catch(IOException){}catch(UnauthorizedAccessException){}
        foreach(var hive in new[]{RegistryHive.CurrentUser,RegistryHive.LocalMachine})foreach(var view in new[]{RegistryView.Registry32,RegistryView.Registry64})try{
            using(var baseKey=RegistryKey.OpenBaseKey(hive,view))using(var key=baseKey.OpenSubKey(@"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\"+executable)){
                if(key!=null){string p=key.GetValue(null) as string;if(!String.IsNullOrEmpty(p)&&File.Exists(p.Trim('"')))return true;}
            }
        }catch{}
        return false;
    }
    public List<string> Profiles(){
        var result=new List<string>();var seen=new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        Action<string> add=delegate(string p){try{p=Path.GetFullPath(p);if(HasStore(p)&&seen.Add(p))result.Add(p);}catch{}};
        // profiles.ini also lists profiles stored outside the default Profiles folder.
        try{
            string parent=Path.GetDirectoryName(Root),ini=Path.Combine(parent,"profiles.ini");
            if(File.Exists(ini)){
                string path=null;bool relative=true,isProfile=false,isDefault=false;
                Action flush=delegate{if(isProfile&&!String.IsNullOrEmpty(path)){string p=relative?Path.Combine(parent,path):path;int count=result.Count;add(p);if(isDefault&&result.Count>count){result.RemoveAt(result.Count-1);result.Insert(0,Path.GetFullPath(p));}}};
                using(var stream=new FileStream(ini,FileMode.Open,FileAccess.Read,FileShare.ReadWrite))
                using(var reader=new StreamReader(stream)){
                if(stream.Length>1024*1024)throw new IOException("Profile list is too large.");
                string raw;while((raw=reader.ReadLine())!=null){
                    string line=raw.Trim();
                    if(line.StartsWith("[")){flush();path=null;relative=true;isDefault=false;isProfile=line.StartsWith("[Profile",StringComparison.OrdinalIgnoreCase);}
                    else if(isProfile){if(line.StartsWith("Path="))path=line.Substring(5);else if(line.StartsWith("IsRelative="))relative=line.Substring(11)!="0";else if(line=="Default=1")isDefault=true;}
                }
                flush();
                }
            }
            add(Root);if(Directory.Exists(Root))foreach(string p in Directory.GetDirectories(Root))add(p);
        }catch(IOException){}catch(UnauthorizedAccessException){}catch(ArgumentException){}
        return result;
    }
    public bool HasStore(string p){try{return Directory.Exists(p)&&File.Exists(Path.Combine(p,"cookies.sqlite"));}catch{return false;}}
}
sealed class BrowserProfile {
    public readonly string PathValue;
    public BrowserProfile(string p){PathValue=p;}
    public override string ToString(){return Path.GetFileName(PathValue.TrimEnd('\\','/'));}
}
