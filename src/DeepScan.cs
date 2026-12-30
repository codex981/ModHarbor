using System.Diagnostics;
using System.IO.Pipes;
using System.Text.Json;

namespace ModHarbor;
internal record ScanTick(int Scanned,int Denied,string? App=null,string? Directory=null);
internal static class DeepScan
{
    internal static IEnumerable<string> LocalDrives()=>DriveInfo.GetDrives().Where(d=>d.DriveType==DriveType.Fixed&&d.IsReady).Select(d=>d.RootDirectory.FullName);
    internal static IEnumerable<ScanTick> Walk(IEnumerable<string> roots,CancellationToken ct)
    {
        int visited=0,skipped=0;
        var todo=new Stack<string>(roots);
        var skip=new HashSet<string>(StringComparer.OrdinalIgnoreCase){
            "Windows","$RECYCLE.BIN","System Volume Information",".git","node_modules",".modharbor-backups","WinSxS","SoftwareDistribution"};
        var watch=Stopwatch.StartNew();
        while(todo.TryPop(out var folder))
        {
            ct.ThrowIfCancellationRequested();
            string? found=null;
            try
            {
                var dir=new DirectoryInfo(folder);
                if(dir.Attributes.HasFlag(FileAttributes.ReparsePoint)||skip.Contains(dir.Name))continue;
                visited++;
                var files=new HashSet<string>(StringComparer.OrdinalIgnoreCase);
                bool exe=false,modFolder=false;
                foreach(var entry in dir.EnumerateFileSystemInfos())
                {
                    ct.ThrowIfCancellationRequested();
                    if(entry.Attributes.HasFlag(FileAttributes.ReparsePoint))continue;
                    if(entry is DirectoryInfo child)
                    {
                        if(child.Name.ToLowerInvariant() is "mods" or "mod" or "bepinex" or "addons")modFolder=true;
                        if(!skip.Contains(child.Name))todo.Push(child.FullName);continue;
                    }
                    if(entry.Extension.Equals(".exe",StringComparison.OrdinalIgnoreCase)){exe=true;files.Add(entry.Name);}
                    if(entry.Name.Equals("steam_appid.txt",StringComparison.OrdinalIgnoreCase))files.Add(entry.Name);
                }
                if(exe)
                {
                    foreach(var g in Library.KnownGames)
                        if(files.Contains(g.Exe)){found=g.App;break;}
                    if(files.Contains("RimWorldWin.exe")||files.Contains("RimWorldWin32.exe"))found="294100";
                    if(found==null&&files.Contains("steam_appid.txt"))
                    {
                        var appFile=new FileInfo(Path.Combine(folder,"steam_appid.txt"));
                        if(appFile.Length is >0 and <40&&appFile.LinkTarget==null)
                        {
                            var id=File.ReadAllText(appFile.FullName).Trim();
                            if(Format.Valid(id)&&uint.TryParse(id,out _)&&id!="480")found=id;
                        }
                    }
                    if(found==null&&modFolder)found="candidate";
                }
            }
            catch(Exception e)when(e is IOException or UnauthorizedAccessException or System.Security.SecurityException or ArgumentException){skipped++;}
            if(found!=null||watch.ElapsedMilliseconds>350)
            {
                yield return new(visited,skipped,found,found==null?null:folder);
                watch.Restart();
            }
        }
        yield return new(visited,skipped);
    }
    // The separate elevated process only searches fixed local drives. No custom command,
    // path to write, or application profile is accepted via its command line or pipe.
    internal static int Worker(string nonce)
    {
        if(!Guid.TryParseExact(nonce,"N",out _))return 2;
        try
        {
            using var pipe=new NamedPipeServerStream("ModHarbor.Scan."+nonce,PipeDirection.Out,1,PipeTransmissionMode.Byte,
                PipeOptions.Asynchronous|PipeOptions.CurrentUserOnly);
            using var timeout=new CancellationTokenSource(TimeSpan.FromSeconds(30));
            pipe.WaitForConnectionAsync(timeout.Token).GetAwaiter().GetResult();
            using var writer=new StreamWriter(pipe){AutoFlush=true};
            foreach(var tick in Walk(LocalDrives(),CancellationToken.None))writer.WriteLine(JsonSerializer.Serialize(tick));
            return 0;
        }
        catch{return 1;}
    }
    internal static async Task Elevated(Action<ScanTick> take,CancellationToken ct)
    {
        var nonce=Guid.NewGuid().ToString("N");
        using var pipe=new NamedPipeClientStream(".","ModHarbor.Scan."+nonce,PipeDirection.In,PipeOptions.Asynchronous|PipeOptions.CurrentUserOnly,
            System.Security.Principal.TokenImpersonationLevel.Identification);
        var info=new ProcessStartInfo(Environment.ProcessPath!){UseShellExecute=true,Verb="runas",WindowStyle=ProcessWindowStyle.Hidden,
            ArgumentList={"--read-game-folders",nonce}};
        using var child=Process.Start(info)??throw new IOException();
        await pipe.ConnectAsync(30000,ct);
        using var reader=new StreamReader(pipe);
        while(await reader.ReadLineAsync(ct) is {} line)
        {
            var tick=JsonSerializer.Deserialize<ScanTick>(line);
            if(tick!=null)take(tick);
        }
        await child.WaitForExitAsync(ct);
        if(child.ExitCode!=0)throw new IOException();
    }
}

internal partial class Library
{
    internal static bool RimRoot(string folder)=>File.Exists(Path.Combine(folder,"RimWorldWin64.exe"))||
        File.Exists(Path.Combine(folder,"RimWorldWin.exe"))||File.Exists(Path.Combine(folder,"RimWorldWin32.exe"))||
        Directory.Exists(Path.Combine(folder,"RimWorldWin64_Data"))||Directory.Exists(Path.Combine(folder,"Data","Core","About"))||
        (Path.GetFileName(folder).StartsWith("RimWorld",StringComparison.OrdinalIgnoreCase)&&Directory.Exists(Path.Combine(folder,"Mods")));
    internal string ResolveFolder(string app,string chosen)
    {
        var root=Path.TrimEndingDirectorySeparator(Path.GetFullPath(chosen));
        if(new[]{"Mods","Mod","~mods","addons","plugins"}.Contains(Path.GetFileName(root),StringComparer.OrdinalIgnoreCase))return root;
        if(app=="294100"&&RimRoot(root))return Path.Combine(root,"Mods");
        if(app=="294100"&&RimRoot(Path.Combine(root,"RimWorld")))return Path.Combine(root,"RimWorld","Mods");
        if(app=="413150"&&File.Exists(Path.Combine(root,"Stardew Valley.exe")))return Path.Combine(root,"Mods");
        if(app is "227300" or "270880" or "1222670" or "394360" or "427520" or "105600" or "108600" &&
            Suggested.TryGetValue(app,out var known)&&Directory.EnumerateFiles(root,"*.exe").Any())return known;
        foreach(var suffix in new[]{"Mods","Mod","BepInEx/plugins","Content/Paks/~mods","addons","Custom/Mods"})
            if(Directory.Exists(Path.Combine(root,suffix))&&Directory.EnumerateFiles(root,"*.exe").Any())
                return Path.GetFullPath(Path.Combine(root,suffix));
        return root;
    }
    internal void RepairGameRoots()
    {
        if(!Data.Games.TryGetValue("294100",out var game)||game.Folder==""||!Directory.Exists(game.Folder)||
            !RimRoot(game.Folder)||!OrdinaryPath(game.Folder))return;
        var correct=ResolveFolder(game.Id,game.Folder);
        if(Format.Same(correct,game.Folder))return;
        Suggested[game.Id]=correct;
        Data.Games[game.Id]=game with {Folder=correct};
        foreach(var row in Data.Mods.Values.Where(m=>m.Local.App==game.Id&&m.Source=="manual"&&
            Format.Same(Path.GetDirectoryName(m.Path)!,game.Folder)&&!Format.Valid(m.Local.Id)).ToArray())Data.Mods.Remove(row.Local.Id);
        for(int i=0;i<Data.Queue.Count;i++)
            if(Data.Queue[i].Item.App==game.Id&&Format.Same(Data.Queue[i].Root,game.Folder))Data.Queue[i]=Data.Queue[i] with {Root=correct};
    }
}
internal partial class HarborForm
{
    CancellationTokenSource? scanStop;
    readonly Dictionary<string,(string App,string Folder)> detected=[];
    async Task<object?> FindDeep(bool admin)
    {
        if(scanStop!=null)throw new IOException("الفحص جارٍ بالفعل.");
        using var request=scanStop=new CancellationTokenSource();
        detected.Clear();
        var results=new List<object>();
        var progress=new Progress<ScanTick>(tick=>{if(scanStop==request)Send(new{scanTick=tick});});
        void Take(ScanTick tick)
        {
            ((IProgress<ScanTick>)progress).Report(tick);
            if(tick.App is not {} id||(id!="candidate"&&!Format.Valid(id))||tick.Directory is not {} path||!Path.IsPathFullyQualified(path)||path.StartsWith('\\'))return;
            var unique=Guid.NewGuid().ToString("N");
            detected[unique]=(id,path);
            var name=Path.GetFileName(path);
            results.Add(new {key=unique,name,id,path});
        }
        try
        {
            if(admin)await DeepScan.Elevated(Take,request.Token);
            else await Task.Run(()=>{foreach(var tick in DeepScan.Walk(DeepScan.LocalDrives(),request.Token))Take(tick);});
            return results;
        }
        finally{scanStop=null;}
    }
    internal string? RepairPath()
    {
        if(!Data.Games.TryGetValue("294100",out var game)||Data.Hidden.Contains("294100"))return null;
        var root=lib.Root(game);
        var parent=Path.GetDirectoryName(root);
        if(parent==null||!Path.GetFileName(root).Equals("Mods",StringComparison.OrdinalIgnoreCase))return null;
        return Data.Mods.Values.Any(m=>m.Local.App==game.Id&&m.Source=="managed"&&!m.Missing&&Format.Same(Path.GetDirectoryName(m.Path)!,parent))
            &&Library.RimRoot(parent)?parent:null;
    }
    string ChooseDetected(string key,string appId)
    {
        if(scanStop!=null||!detected.TryGetValue(key,out var pick))throw new InvalidDataException();
        lib.InspectGame(pick.Folder);
        var app=pick.App=="candidate"?Format.Id(appId):pick.App;
        if(!uint.TryParse(app,out _))throw new InvalidDataException();
        Data.Games.TryAdd(app,new Game(app,Path.GetFileName(pick.Folder)));
        var folder=lib.ResolveFolder(app,pick.Folder);
        if(!Format.Same(folder,pick.Folder))lib.Suggested[app]=Installer.ValidateRoot(folder,lib.Home);
        Data.Hidden.Remove(app);
        Save();return app;
    }
}
