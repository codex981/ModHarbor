using SteamKit2;
using SteamKit2.Internal;
using System.Text.Json;
using System.Text;
using System.Security.Cryptography;

namespace ModHarbor;

internal record SavedList(string Key,string Name,long Saved,Item[] Items);
internal record SubscriptionSnapshot(string Owner,long Synced,Item[] Items,Dictionary<string,string> Games);
internal record SubscriptionPage(uint Total,Item[] Items,Dictionary<string,string> Games);

internal sealed partial class Workshop
{
    public string AccountKey => Signed && client.SteamID!=null?
        Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes("ModHarbor/"+client.SteamID.ConvertToUInt64()))):"";

    // Ask for the owner's list, without restricting it to installed apps or local Workshop manifests.
    async Task<SubscriptionPage> UserPage(uint page,CancellationToken ct)
    {
        if(!Ready || !Signed || client.SteamID==null)throw new IOException("سجّل الدخول إلى Steam أولًا.");
        var request=new CPublishedFile_GetUserFiles_Request{
            steamid=client.SteamID.ConvertToUInt64(),type="mysubscriptions",appid=0,page=page,numperpage=50,
            return_apps=true,return_short_description=false,return_vote_data=false,return_kv_tags=false,
            ids_only=false, sortmethod="lastupdated"
        };
        var result=await published.GetUserFiles(request).ToTask().WaitAsync(ct);
        if(result.Result!=EResult.OK)throw new IOException("تعذّر جلب الاشتراكات من حساب Steam.");
        return MapSubscriptions(result.Body);
    }
    internal static SubscriptionPage MapSubscriptions(CPublishedFile_GetUserFiles_Response body)
    {
        var games=new Dictionary<string,string>();
        foreach(var g in body.apps)
            if(g.appid!=0&&!string.IsNullOrWhiteSpace(g.name))games[g.appid.ToString()]=g.name;
        List<Item> items=[];
        foreach(var file in body.publishedfiledetails)
        {
            if(file.publishedfileid==0)continue;
            var item=ConvertFile(file)??new Item(file.publishedfileid.ToString(),file.consumer_appid.ToString(),
                string.IsNullOrWhiteSpace(file.title)?"Workshop #"+file.publishedfileid:file.title);
            items.Add(item);
        }
        return new(body.total,items.ToArray(),games);
    }
    internal static async Task<SubscriptionSnapshot> Collect(string owner,Func<uint,CancellationToken,Task<SubscriptionPage>> fetch,
        IProgress<(int,uint)>? progress,CancellationToken ct)
    {
        var rows=new Dictionary<string,Item>();
        var names=new Dictionary<string,string>();
        for(uint page=1;;page++)
        {
            ct.ThrowIfCancellationRequested();
            var r=await fetch(page,ct);
            foreach(var (id,title) in r.Games)names[id]=title;
            int before=rows.Count;
            foreach(var item in r.Items)rows[item.Id]=item;
            progress?.Report((rows.Count,r.Total));
            if(rows.Count>=r.Total)break;
            if(rows.Count==before || page>=10000)
                throw new IOException("المزامنة غير مكتملة. احتُفظ بآخر قائمة ناجحة.");
        }
        ct.ThrowIfCancellationRequested();
        return new(owner,Format.Now,rows.Values.ToArray(),names);
    }
    public async Task<SubscriptionSnapshot> ReadSubscriptions(IProgress<(int,uint)> progress,CancellationToken ct)
    {
        using var timeout=CancellationTokenSource.CreateLinkedTokenSource(ct,lifetime.Token);
        timeout.CancelAfter(TimeSpan.FromMinutes(10));
        var snap=await Collect(AccountKey,UserPage,progress,timeout.Token);
        // Hydrate sparse records without dropping unavailable or deleted subscriptions.
        var thin=snap.Items.Where(i=>i.App=="0"||i.Time==0||i.Manifest.Length==0||string.IsNullOrWhiteSpace(i.Title)).Select(i=>i.Id).ToArray();
        if(thin.Length!=0)
        {
            try
            {
                var map=await Info(thin).WaitAsync(timeout.Token);
                for(int i=0;i<snap.Items.Length;i++)
                    if(map.TryGetValue(snap.Items[i].Id,out var detail))snap.Items[i]=detail;
            }
            catch(IOException){}
        }
        return snap;
    }
}

internal partial class HarborForm
{
    CancellationTokenSource? sync;
    readonly Dictionary<string,Item> choices=[];
    readonly HashSet<string> selectedForInstall=[];
    bool syncing=>sync!=null;
    SubscriptionSnapshot? Cached => Signed&&Data.Cloud?.Owner!=session!.AccountKey?null:Data.Cloud;
    async Task RefreshAccount()
    {
        RequireOnline();
        if(!Signed)throw new IOException("سجّل الدخول إلى Steam أولًا.");
        if(syncing)return;
        using var request=new CancellationTokenSource();
        sync=request;
        var cm=session!;
        State();
        try
        {
            var progress=new Progress<(int,uint)>(p=>{if(sync==request)Send(new{subscriptionProgress=new{received=p.Item1,total=p.Item2}});});
            var result=await cm.ReadSubscriptions(progress,request.Token);
            request.Token.ThrowIfCancellationRequested();
            if(cm!=session||!Signed||Data.Offline||IsDisposed)return;
            foreach(var item in result.Items)
                if(!result.Games.ContainsKey(item.App)&&Data.Games.TryGetValue(item.App,out var g))result.Games[item.App]=g.Name;
            var previous=Data.Cloud;
            Data.Cloud=result;
            try {lib.Save();} catch{Data.Cloud=previous;throw;}
            Send(new{subscriptionComplete=result.Items.Length});
        }
        catch(OperationCanceledException)when(request.IsCancellationRequested){}
        catch(Exception){Send(new{subscriptionFailed=true});}
        finally{sync=null;State();}
    }
    IEnumerable<Item> Selected(JsonElement req)
    {
        var source=req.GetProperty("source").GetString()??"";
        IEnumerable<Item> items=source switch
        {
            "account"=>Cached?.Items??[],
            "shop"=>choices.Values,
            "device"=>lib.Subscriptions.Values.Select(x=>x.Local),
            "library"=>Data.Mods.Values.Select(x=>x.Online??x.Local),
            _=>Data.Lists.FirstOrDefault(x=>x.Key==source)?.Items??[]
        };
        var keys=req.GetProperty("ids").EnumerateArray().Select(x=>Format.Id(x.GetString())).ToHashSet();
        return items.Where(i=>keys.Contains(i.Id)).DistinctBy(i=>i.Id);
    }
    async Task<object?> ListAction(JsonElement req,string action,string id)
    {
        if(action=="sync"){await RefreshAccount();return null;}
        if(action=="deleteList"){Data.Lists.RemoveAll(x=>x.Key==id);Save();return null;}
        var items=Selected(req).ToArray();
        if(items.Length==0)throw new IOException("حدّد مودًا واحدًا على الأقل.");
        if(action=="saveList")
        {
            var title=req.GetProperty("name").GetString()?.Trim();
            if(string.IsNullOrWhiteSpace(title)||title.Length>80)throw new IOException("اختر اسمًا للقائمة.");
            var list=new SavedList(Guid.NewGuid().ToString("N"),title,Format.Now,items);
            Data.Lists.Insert(0,list); Save();return list.Key;
        }
        RequireOnline();
        var ids=items.Select(i=>i.Id).Where(x=>!selectedForInstall.Contains(x)).ToArray();
        if(ids.Length==0)throw new IOException("هذا المود موجود في القائمة.");
        selectedForInstall.UnionWith(ids);
        try
        {
            var cm=Signed?session:null;
            var details=cm!=null?await cm.Info(ids):await Steam.Details(ids);
            RequireOnline();
            if(cm!=null&&(cm!=session||!Signed))throw new IOException("سجّل الدخول إلى Steam أولًا.");
            var jobs=new List<Job>();
            foreach(var mid in ids)
            {
                if(!details.TryGetValue(mid,out var item) || installing.Contains(mid)||Data.Queue.Any(j=>j.Item.Id==mid))continue;
                if(!Data.Games.TryGetValue(item.App,out var game))
                {
                    var name=Cached?.Games.GetValueOrDefault(item.App)??"Steam #"+item.App;
                    game=new Game(item.App,name);
                    Data.Games[item.App]=game;
                }
                var dir=Installer.ValidateRoot(lib.Root(game),lib.Home);
                jobs.Add(new Job(item,dir,Account:cm!=null));
            }
            Data.Queue.AddRange(jobs);Save();
            if(!paused)_=Pump();
            return new{added=jobs.Count,skipped=items.Length-jobs.Count};
        }
        finally{selectedForInstall.ExceptWith(ids);}
    }
}
