using Microsoft.Win32;
using System.Text.RegularExpressions;
namespace ModHarbor;

internal partial class Library
{
    internal readonly Dictionary<string,string> Suggested=[];
    internal static readonly (string App,string Name,string Exe)[] KnownGames=[
        ("294100","RimWorld","RimWorldWin64.exe"),("413150","Stardew Valley","Stardew Valley.exe"),
        ("105600","Terraria","Terraria.exe"),("108600","Project Zomboid","ProjectZomboid64.exe")];

    internal static string[] VersionLabels(IEnumerable<string?> labels)=>labels.Where(s=>s!=null&&Regex.IsMatch(s,@"^[vV]?\d{1,4}\.\d{1,4}(?:\.\d{1,6})?\.?[xX]?$"))
        .Select(s=>s!.TrimStart('v','V').TrimEnd('x','X','.')).Distinct().ToArray();
    internal static string GameNumber(string text)
    {
        if(text.Trim()=="")return "";
        return VersionLabels([text.Trim()]).FirstOrDefault()??throw new InvalidDataException("1.6 / 1.6.0");
    }
    internal bool Warn(Item item,bool explicitScan=false)
    {
        if(!explicitScan&&!Data.Compatibility)return false;
        if(item.Incompatible)return true;
        string version=Data.Games.GetValueOrDefault(item.App)?.GameVersion??"";
        return version!=""&&item.Versions is {Length:>0} tags&&!tags.Any(t=>t==version||version.StartsWith(t+".")||t.StartsWith(version+"."));
    }
    internal IEnumerable<string> MissingDependencies(Item item)=>(item.Requires??[]).Where(id=>Format.Valid(id)&&
        id!=item.Id&&(!Data.Mods.TryGetValue(id,out var m)||m.Missing)&&!Data.Queue.Any(j=>j.Item.Id==id));
    internal void ClearHistory(string id,int index,string time)
    {
        if(index<0&&id!="")throw new InvalidDataException();
        if(index>=0&&(index>=Data.History.Count||Data.History[index].Item.Id!=id||
            Data.History[index].Date.ToString()!=time))throw new InvalidDataException();
        var removed=index<0?Data.History.ToArray():new[]{Data.History[index]};
        foreach(var h in removed)
            if(h.Previous!=null&&h.Backup!="")Data.RestorePoints.Add(h with {Error=""});
        if(index<0)Data.History.Clear();else Data.History.RemoveAt(index);
    }

    void Suggest(string id,string name,string folder,string? gamePath=null)
    {
        if(!Path.IsPathFullyQualified(folder)||!OrdinaryPath(Path.GetDirectoryName(folder)!))return;
        try{folder=Installer.ValidateRoot(folder,Home);}catch(Exception ex) when(ex is IOException or InvalidDataException or UnauthorizedAccessException){return;}
        Suggested.TryAdd(id,folder);
        Data.Games.TryAdd(id,new(id,name));
        var game=Data.Games[id];
        if(id=="294100"&&gamePath!=null&&game.GameVersion=="")
        {
            var ver=ReadSmall(Path.Combine(gamePath,"Version.txt"));
            if(ver!=null&&Regex.Match(ver,@"^\d+\.\d+(?:\.\d+)?") is {Success:true} match)
                Data.Games[id]=game=game with {GameVersion=match.Value};
        }
        if(!AutoFolders.TryGetValue(id,out var roots))AutoFolders[id]=roots=new(StringComparer.OrdinalIgnoreCase);
        roots.Add(folder);
        if(game.Folder==""&&!Data.Mods.Values.Any(m=>m.Local.App==id&&m.Source=="managed")&&!Directory.Exists(Root(game))&&
            !Data.DefaultPaths.Contains(id)&&!Data.Queue.Any(j=>j.Item.App==id))Data.Games[id]=game with {Folder=folder};
    }
    internal void InspectGame(string folder)
    {
        if(string.IsNullOrWhiteSpace(folder)||!Path.IsPathFullyQualified(folder)||folder.StartsWith('\\')||!Directory.Exists(folder)||!OrdinaryPath(folder))return;
        foreach(var g in KnownGames)
        {
            if(!File.Exists(Path.Combine(folder,g.Exe))&&!(g.App=="294100"&&RimRoot(folder)))continue;
            var mods=g.App switch{
                "108600"=>Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile),"Zomboid","mods"),
                "105600"=>Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments),"My Games","Terraria","tModLoader","Mods"),
                _=>Path.Combine(folder,"Mods")
            };
            if(g.App=="105600"&&!Directory.Exists(Path.GetDirectoryName(mods)))continue;
            Suggest(g.App,g.Name,mods,folder);
        }
    }
    internal void Discover(string? only=null)
    {
        if(only!=null)
        {
            InspectGame(only);
            foreach(var g in KnownGames)InspectGame(Path.Combine(only,g.Name));
            return;
        }
        var docs=Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments);
        foreach(var g in new[]{("227300","Euro Truck Simulator 2","mod"),("270880","American Truck Simulator","mod"),
            ("1222670","The Sims 4","Mods"),("394360","Hearts of Iron IV","mod")})
        {
            var path=g.Item1 switch {"1222670"=>"Electronic Arts","394360"=>"Paradox Interactive",_=>""};
            string folder=Path.Combine(docs,path,g.Item2);
            if(Directory.Exists(folder))Suggest(g.Item1,g.Item2,Path.Combine(folder,g.Item3));
        }
        var factorio=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData),"Factorio");
        if(Directory.Exists(factorio))Suggest("427520","Factorio",Path.Combine(factorio,"mods"));
        foreach(var root in new[]{Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles),Environment.GetFolderPath(Environment.SpecialFolder.ProgramFilesX86),
            Path.Combine(Path.GetPathRoot(Home)!,"GOG Games"),Path.Combine(Path.GetPathRoot(Home)!,"Games")})
            foreach(var g in KnownGames)InspectGame(Path.Combine(root,g.Name));
        foreach(var tree in new[]{Registry.LocalMachine,Registry.CurrentUser})
        foreach(var key in new[]{@"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",@"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"})
        try
        {
            using var uninstall=tree.OpenSubKey(key);
            foreach(var name in uninstall?.GetSubKeyNames()??[])
            {
                using var game=uninstall!.OpenSubKey(name);
                if(game?.GetValue("DisplayName") is string title&&KnownGames.Any(g=>title.StartsWith(g.Name,StringComparison.OrdinalIgnoreCase))
                    &&game.GetValue("InstallLocation") is string path)InspectGame(path);
            }
        }
        catch(Exception e) when(e is UnauthorizedAccessException or IOException or System.Security.SecurityException or ArgumentException){}
        foreach(var app in Suggested.Keys.ToArray())Scan(Data.Games[app]);
    }
}
