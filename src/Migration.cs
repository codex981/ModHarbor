using System.Security.Cryptography;
using System.Text.Json;
namespace ModHarbor;

internal static partial class Installer
{
    internal static void Relocate(string source,string dest)
    {
        NoLink(source);NoLink(dest);
        if(Directory.Exists(dest)||File.Exists(dest)||Format.Inside(dest,source)||Format.Inside(source,dest))
            throw new IOException("المصدر والوجهة متداخلان.");
        Directory.CreateDirectory(Path.GetDirectoryName(dest)!);
        bool dir=Directory.Exists(source);
        // Native rename on one volume. Across volumes stage and check every file before cutover.
        if(Path.GetPathRoot(source)!.Equals(Path.GetPathRoot(dest),StringComparison.OrdinalIgnoreCase))
        {
            if(dir)Directory.Move(source,dest);else File.Move(source,dest);
            return;
        }
        var stage=Path.Combine(Path.GetDirectoryName(dest)!,".modharbor-"+Guid.NewGuid().ToString("N"));
        if(dir)CopyTree(source,stage,default);else File.Copy(source,stage);
        var originals=dir?Directory.GetFiles(source,"*",SearchOption.AllDirectories):[source];
        foreach(string file in originals)
        {
            string copy=dir?Path.Combine(stage,Path.GetRelativePath(source,file)):stage;
            using var a=File.OpenRead(file);
            using var b=File.OpenRead(copy);
            if(!SHA256.HashData(a).SequenceEqual(SHA256.HashData(b)))throw new IOException("فشل التحقق من سلامة ملف المود.");
        }
        // Keep a recovery copy on the original disk. Never recursively delete a user's source.
        string stash=Path.Combine(Path.GetDirectoryName(source)!,".modharbor-moved",Guid.NewGuid().ToString("N"));
        NoLink(stash);Directory.CreateDirectory(Path.GetDirectoryName(stash)!);
        if(dir)Directory.Move(stage,dest);else File.Move(stage,dest);
        try{if(dir)Directory.Move(source,stash);else File.Move(source,stash);}
        catch
        {
            if(dir)Directory.Move(dest,stage);else File.Move(dest,stage);
            throw;
        }
    }
}
internal partial class Library
{
    internal void ChangeFolder(Game game,string chosen,HashSet<string> manual,bool move=true)
    {
        string old=Root(game);
        if(!string.IsNullOrEmpty(chosen)&&Directory.Exists(chosen))chosen=ResolveFolder(game.Id,chosen);
        var updated=game with {Folder=chosen};
        string root=Installer.ValidateRoot(Root(updated),Home);
        var jobs=Data.Queue.Where(j=>j.Item.App==game.Id).ToArray();
        var moves=new List<(string Source,string Dest)>();
        var maps=new Dictionary<string,string>(StringComparer.OrdinalIgnoreCase);
        bool correcting=game.Id=="294100"&&RimRoot(old)&&Format.Same(root,Path.Combine(old,"Mods"));
        var modified=Data.Mods.Values.Where(m=>move&&m.Local.App==game.Id&&!m.Missing&&m.Source!="steam"&&
            (m.Source=="managed"||!correcting&&manual.Contains(m.Local.Id))&&
            (Format.Same(Path.GetDirectoryName(m.Path)!,old)||m.Source=="managed"&&game.Id=="294100"&&
             Format.Same(Path.GetDirectoryName(m.Path)!,Path.GetDirectoryName(old)!)&&RimRoot(Path.GetDirectoryName(old)!))).ToArray();
        modified=modified.Where(m=>!Format.Same(Path.GetDirectoryName(m.Path)!,root)).ToArray();
        if(modified.Length>0)
        {
            Installer.ValidateRoot(old,Home);
            if(!correcting&&!Format.Same(old,root)&&(Format.Inside(old,root)||Format.Inside(root,old)))throw new IOException("المصدر والوجهة متداخلان.");
        }
        void Plan(string src,string dest)
        {
            if(maps.ContainsKey(src))return;
            if(File.Exists(dest)||Directory.Exists(dest)||maps.Values.Contains(dest,StringComparer.OrdinalIgnoreCase))
                throw new IOException("يوجد مجلد بهذا الرقم خارج إدارة البرنامج. اختر وجهة أخرى أو انقل المجلد الموجود أولًا.");
            maps[src]=dest;
        }
        foreach(var m in modified)
        {
            Plan(m.Path,Path.Combine(root,Path.GetFileName(m.Path)));
            foreach(var h in Data.History.Concat(Data.RestorePoints).Where(h=>h.Item.Id==m.Local.Id&&Format.Same(h.Path==""?old:h.Path,m.Path)&&
                h.Backup!=""&&Directory.Exists(h.Backup)&&Format.Same(Path.GetDirectoryName(h.Backup)!,Path.Combine(Path.GetDirectoryName(m.Path)!,".modharbor-backups"))))
                Plan(h.Backup,Path.Combine(root,".modharbor-backups",Path.GetFileName(h.Backup)));
        }
        var snapshot=JsonSerializer.Serialize(Data,Format.Json);
        try
        {
            Directory.CreateDirectory(root);
            foreach(var pair in maps)
            {
                Installer.Relocate(pair.Key,pair.Value);
                moves.Add((pair.Key,pair.Value));
            }
            Data.Games[game.Id]=updated;
            if(chosen=="")Data.DefaultPaths.Add(game.Id);else Data.DefaultPaths.Remove(game.Id);
            foreach(var m in modified)
            {
                var target=maps[m.Path];
                Data.Mods.Remove(m.Local.Id);
                string key=Format.Valid(m.Local.Id)?m.Local.Id:LocalId(game.Id,target);
                Data.Mods[key]=m with {Path=target,Local=m.Local with {Id=key}};
            }
            foreach(var list in new[]{Data.History,Data.RestorePoints})
                for(int i=0;i<list.Count;i++)
                {
                    var h=list[i];
                    if(h.Item.App==game.Id&&maps.TryGetValue(h.Path,out var dest))
                        list[i]=h with {Path=dest,Backup=maps.GetValueOrDefault(h.Backup)??h.Backup};
                }
            foreach(var job in jobs)Data.Queue[Data.Queue.IndexOf(job)]=job with {Root=root};
            Save();
        }
        catch
        {
            var prior=JsonSerializer.Deserialize<Catalog>(snapshot,Format.Json)!;
            Data.Games=prior.Games;Data.Mods=prior.Mods;Data.History=prior.History;Data.Queue=prior.Queue;
            Data.RestorePoints=prior.RestorePoints;Data.DefaultPaths=prior.DefaultPaths;
            foreach(var pair in moves.AsEnumerable().Reverse())Installer.Relocate(pair.Dest,pair.Source);
            throw;
        }
        foreach(var m in modified.Where(m=>Format.Valid(m.Local.Id)))WriteIdentity(Data.Mods[m.Local.Id]);
        Scan(updated);Save();
    }
}

internal partial class HarborForm
{
    (Game Game,string Folder)? pendingFolder;
    object? FolderAction(JsonElement req,string id,string action)
    {
        var game=Data.Games[id];
        if(action=="applyPath")
        {
            if(pendingFolder is not {} change||change.Game!=game||running||checking||automaticBusy||installing.Count!=0||
               requestsInFlight>1)throw new IOException("انتظر انتهاء العمليات الجارية ثم أعد المحاولة.");
            var manual=req.GetProperty("manual").EnumerateArray().Select(x=>x.GetString()??"").ToHashSet();
            lib.ChangeFolder(game,change.Folder,manual,req.GetProperty("move").GetBoolean());
            pendingFolder=null;State();return true;
        }
        string? folder=action switch {
            "reset"=>"","repair"=>lib.Root(game),"suggest"=>lib.Suggested[id],_=>Choose("اختر مجلد المودات • "+game.Name,lib.Root(game))};
        if(folder==null)return null;
        if(folder!="")folder=Installer.ValidateRoot(lib.ResolveFolder(game.Id,Installer.ValidateRoot(folder,lib.Home)),lib.Home);
        pendingFolder=(game,folder);
        return lib.Root(game with {Folder=folder});
    }
}
