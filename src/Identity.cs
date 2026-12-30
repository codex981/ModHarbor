using System.Text.Json;
using System.Text.RegularExpressions;

namespace ModHarbor;

internal record MatchOffer(Item Item,bool Name,bool File,bool Size,bool Sample,int Score);
internal partial class Library
{
    internal static bool Candidate(Install m)=>m.Source=="manual"&&!m.Missing&&
        (!Format.Valid(m.Local.Id)||m.Unavailable||m.Local.Title.StartsWith("Workshop #",StringComparison.Ordinal));
    internal static MatchOffer Rank(string name,(string Fingerprint,long Bytes,string[] Files) probe,Item i,string sample="")
    {
        static string Clean(string value)=>Regex.Replace(value.ToLowerInvariant(),@"[^\p{L}\p{Nd}]","");
        string a=Clean(name),b=Clean(i.Title);
        bool same=a.Length>0&&a==b;
        var words=Regex.Split(name.ToLowerInvariant(),@"[^\p{L}\p{Nd}]+").Where(x=>x.Length>=3).Distinct().ToArray();
        int similar=words.Length>0?Math.Min(24,words.Count(x=>b.Contains(x))*10):0;
        bool file=probe.Files.Any(x=>x.Equals(Path.GetFileName(i.FileName),StringComparison.OrdinalIgnoreCase)||
            (b.Length>=4&&Clean(Path.GetFileNameWithoutExtension(x))==b));
        bool bytes=probe.Bytes>0&&probe.Bytes==i.Size;
        bool match=sample.Length>0&&probe.Fingerprint==sample;
        return new(i,same,file,bytes,match,(same?45:a.Length>=4&&b.Contains(a)||b.Length>=4&&a.Contains(b)?26:similar)+(file?30:0)+(bytes?25:0)+(match?100:0));
    }
    internal bool Link(Install old,Item target,string signature)
    {
        if(!Data.Mods.TryGetValue(old.Local.Id,out var live)||live!=old||!Candidate(old)||old.Local.App!=target.App||
            !Format.Valid(target.Id)||Data.Mods.TryGetValue(target.Id,out var prior)&&target.Id!=old.Local.Id&&prior.Source!="steam"||
            Data.Queue.Any(x=>x.Item.Id==target.Id)||signature==""||InspectFiles(old.Path).Fingerprint!=signature)
            throw new IOException("لم تتوفر بيانات صالحة. حاول مجددًا.");
        var previous=Data.Mods.GetValueOrDefault(target.Id);
        var next=old with {Local=old.Local with {Id=target.Id,Title=target.Title,Image=target.Image,Time=0,Manifest=""},
            Online=target,Checked=Format.Now,Unavailable=false};
        Data.Mods.Remove(old.Local.Id);Data.Mods[target.Id]=next;
        try{Save();}catch{Data.Mods.Remove(target.Id);if(previous!=null)Data.Mods[target.Id]=previous;Data.Mods[old.Local.Id]=old;throw;}
        return WriteIdentity(next);
    }
}

internal partial class HarborForm
{
    readonly Dictionary<string,(Install Original,string Signature,MatchOffer[] Offers)> proposals=[];
    async Task<object?> IdentityAction(JsonElement req,string action,string id)
    {
        if(action=="transfer")
        {
            var dir=Choose("اختر مجلد المودات",Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments));
            if(dir==null)return null;
            int count=lib.FindTransfers(Installer.ValidateRoot(dir,lib.Home));
            Save();return count;
        }
        if(action=="writeIndex")
        {
            int recorded=0,failed=0;
            foreach(var m in Data.Mods.Values.Where(m=>m.Local.App==id&&!m.Missing&&m.Source!="steam"&&Format.Valid(m.Local.Id)))
                if(lib.WriteIdentity(m))recorded++;else failed++;
            return new{recorded,failed};
        }
        if(action=="approveMatch")
        {
            if(!req.GetProperty("approved").GetBoolean()||!proposals.Remove(id,out var pending))throw new InvalidDataException();
            var target=pending.Offers.FirstOrDefault(x=>x.Item.Id==req.GetProperty("target").GetString())?.Item;
            if(target==null||installing.Contains(target.Id))throw new InvalidDataException();
            bool saved=lib.Link(pending.Original,target,pending.Signature);
            State();return saved;
        }
        proposals.Remove(id);
        var original=Data.Mods[id];
        if(!Library.Candidate(original))throw new InvalidDataException();
        string game=original.Local.App;
        var probe=await Task.Run(()=>Library.InspectFiles(original.Path));
        var term=req.GetProperty("text").GetString()?.Trim()??"";
        bool manual=term!="";
        bool byId=Format.Valid(term)||term.Contains("steamcommunity.com",StringComparison.OrdinalIgnoreCase);
        if(byId)term=Steam.Parse(term).Single();
        if(!manual)term=original.Local.Title;
        var options=new Dictionary<string,Item>();
        var samples=new Dictionary<string,string>();
        foreach(var sub in lib.Subscriptions.Values.Where(m=>m.Local.App==game&&!m.Missing).ToArray())
        {
            if(sub.Local.Size>0&&sub.Local.Size!=probe.Bytes)continue;
            if(sub.Local.Size==0&&!sub.Local.Title.Equals(original.Local.Title,StringComparison.OrdinalIgnoreCase))continue;
            try
            {
                var signature=await Task.Run(()=>Library.InspectFiles(sub.Path).Fingerprint);
                if(signature==probe.Fingerprint&&signature.Length>0)samples[sub.Local.Id]=signature;
            }
            catch(Exception ex)when(ex is IOException or UnauthorizedAccessException){}
        }
        foreach(var i in (Cached?.Items??[]).Concat(Data.Lists.SelectMany(x=>x.Items)).Concat(lib.Subscriptions.Values.Select(s=>s.Local)))
            if(i.App==game&&Format.Valid(i.Id))options.TryAdd(i.Id,i);
        if(!Data.Offline)
        {
            try
            {
                if(byId)
                {
                    var items=Signed?await session!.Info([term]):await Steam.Details([term]);
                    foreach(var i in items.Values)options[i.Id]=i;
                }
                else
                {
                    var cm=await Connect();
                    var query=manual?term:Regex.Replace(term,@"[_.-]+"," ").Trim();
                    var results=await cm.Browse(game,query[..Math.Min(query.Length,150)],1,"popular");
                    foreach(var i in results.Items)options[i.Id]=i;
                    if(results.Items.Length==0&&!manual&&probe.Files.FirstOrDefault(x=>Path.GetExtension(x) is ".dll" or ".pak" or ".jar" or ".scs") is {} filename)
                    {
                        var stem=Path.GetFileNameWithoutExtension(filename);
                        if(stem.Length is >2 and <150&&stem!=term)
                            foreach(var i in (await cm.Browse(game,stem,1,"popular")).Items)options[i.Id]=i;
                    }
                }
            }
            catch(Exception)when(options.Values.Any(i=>i.App==game&&(byId?i.Id==term:i.Title.Contains(term,StringComparison.OrdinalIgnoreCase)))){}
        }
        var offers=options.Values.Where(i=>i.App==game&&(!byId||i.Id==term)&&
            (i.Id==id||!Data.Mods.TryGetValue(i.Id,out var other)||other.Source=="steam"&&samples.ContainsKey(i.Id)))
            .Select(i=>Library.Rank(original.Local.Title,probe,i,samples.GetValueOrDefault(i.Id)??""))
            .Where(x=>byId||!manual&&x.Score>0||x.Item.Title.Contains(term,StringComparison.OrdinalIgnoreCase))
            .OrderByDescending(o=>o.Score).Take(8).ToArray();
        proposals[id]=(original,probe.Fingerprint,offers);
        return offers;
    }
}
