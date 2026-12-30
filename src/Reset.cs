namespace ModHarbor;

internal partial class Library
{
    // Called only after the WebView is disposed. Never traverse an installation root or a link.
    internal void ResetData(string? executable)
    {
        var root=Path.GetFullPath(Home);
        if(!OrdinaryPath(root) || Format.Same(root,Path.GetPathRoot(root)!))
            throw new IOException("مسار بيانات البرنامج غير آمن.");
        var keep=new HashSet<string>(StringComparer.OrdinalIgnoreCase)
        {
            Path.Combine(root,"Mods"),Path.Combine(root,"Transfer"),Path.Combine(root,"SteamCMD","steamapps","workshop","content")
        };
        if(!string.IsNullOrEmpty(executable))keep.Add(executable);
        foreach(var g in Data.Games.Values)keep.Add(Root(g));
        foreach(var m in Data.Mods.Values)keep.Add(m.Path);
        foreach(var j in Data.Queue)keep.Add(j.Root);
        foreach(var h in Data.History.Concat(Data.RestorePoints))
        {
            if(h.Path.Length>0)keep.Add(h.Path);
            if(h.Backup.Length>0)keep.Add(h.Backup);
        }
        var excluded=keep.Where(p=>Path.IsPathFullyQualified(p)&&Format.Inside(p,root)).ToArray();
        void Clear(FileSystemInfo node)
        {
            string path=node.FullName;
            if(!Format.Inside(path,root)||Format.Same(path,root)||node.LinkTarget!=null||
               node.Attributes.HasFlag(FileAttributes.ReparsePoint)||
               node.Name.Equals(".modharbor-backups",StringComparison.OrdinalIgnoreCase)||
               excluded.Any(p=>Format.Inside(path,p)))return;
            if(node is DirectoryInfo dir)
            {
                foreach(var child in dir.GetFileSystemInfos())Clear(child);
                if(!dir.EnumerateFileSystemInfos().Any())dir.Delete(false);
                return;
            }
            if(node.Attributes.HasFlag(FileAttributes.ReadOnly))File.SetAttributes(path,node.Attributes&~FileAttributes.ReadOnly);
            node.Delete();
        }
        foreach(var name in new[]{"Browser","SteamCMD","Updates","Partial"})
        {
            var folder=new DirectoryInfo(Path.Combine(root,name));
            if(folder.Exists)Clear(folder);
        }
        foreach(var file in new DirectoryInfo(root).GetFiles("library.json*"))
            if(file.Name is "library.json" or "library.json.tmp" or "library.json.bak" ||
               file.Name.StartsWith("library.json.invalid-",StringComparison.Ordinal) && long.TryParse(file.Name["library.json.invalid-".Length..],out _))
                Clear(file);
    }
}

internal partial class HarborForm
{
    internal bool ResetRequested {get;private set;}
    long resetAfter;
    void ConfirmReset(bool accepted)
    {
        if(!accepted||resetAfter==0||Environment.TickCount64<resetAfter)throw new IOException(Word(83));
        resetAfter=0;
        if(scanStop!=null||running||checking||syncing||installing.Count!=0||automaticBusy||connecting!=null||requestsInFlight>1)
            throw new IOException("انتظر انتهاء العمليات الجارية ثم أعد المحاولة.");
        schedule.Stop();
        ResetRequested=true;
        Disconnect();
        BeginInvoke(Close);
    }
    internal static void CleanAfterExit(Library library,string? executable)
    {
        for(int n=0;;n++)
        {
            try {library.ResetData(executable);return;}
            catch(Exception ex) when(n<30 && ex is IOException or UnauthorizedAccessException) {Thread.Sleep(300);}
        }
    }
}
