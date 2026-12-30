using System.Diagnostics;

namespace ModHarbor;

internal record TransferProgress(long Done,long Total,long BytesPerSecond,int? Seconds,int Percent,int Elapsed=0);
internal partial class HarborForm
{
    TransferProgress? transfer;
    async Task<Dictionary<string,Item>> DetailsFor(IEnumerable<string> values)
    {
        var ids=values.Distinct().ToArray();
        if(ids.Length==0)return [];
        RequireOnline();
        var owner=Signed?session:null;
        try
        {
            var cm=owner??await Connect();
            var found=await cm.Info(ids);
            RequireOnline();
            if(cm!=session)throw new OperationCanceledException();
            if(owner==null&&found.Count!=ids.Length)
                foreach(var pair in await Steam.Details(ids.Except(found.Keys)))found.TryAdd(pair.Key,pair.Value);
            return found;
        }
        catch(Exception) when(owner==null&&!Data.Offline&&!closing&&!Signed)
        {
            return await Steam.Details(ids);
        }
    }
    async Task<object> Review(string text)
    {
        var ids=await Steam.Expand(Steam.Parse(text));
        var items=await DetailsFor(ids);
        if(items.Count==0)throw new IOException("لا توجد مودات متاحة بهذه الأرقام. تأكّد من أن الصفحة عامة.");
        var requested=ids.Where(items.ContainsKey).Select(id=>items[id]).ToArray();
        var children=requested.SelectMany(lib.MissingDependencies).Except(ids).Distinct().ToArray();
        var extra=children.Take(2000-ids.Length).ToArray();
        if(extra.Length>0)
        {
            try{foreach(var pair in await DetailsFor(extra))items.TryAdd(pair.Key,pair.Value);}
            catch(Exception)when(!Data.Offline&&!closing){}
        }
        var missing=items.Values.Select(m=>m.App).Distinct().Where(a=>!Data.Games.ContainsKey(a)).ToArray();
        foreach(var group in missing.Chunk(5))
        {
            RequireOnline();
            foreach(var game in await Task.WhenAll(group.Select(Steam.Lookup)))Data.Games.TryAdd(game.Id,game);
        }
        RequireOnline();
        preview.Clear();
        foreach(var pair in items)preview[pair.Key]=pair.Value;
        lib.UpdateInfo(ids,items);Save();
        return new{items=extra.Where(items.ContainsKey).Select(id=>items[id]).Concat(requested).ToArray(),
            skipped=ids.Length-requested.Length, dependencies=children, warnings=items.Values.Where(i=>lib.Warn(i)).Select(i=>i.Id).ToArray(),
            incomplete=requested.Any(x=>x.Requires==null),unresolved=children.Count(id=>!items.ContainsKey(id))};
    }
    Action<long,long> ProgressMeter(CancellationToken token,Func<long> reused)
    {
        var timer=Stopwatch.StartNew();
        double last=-1;
        return (done,total)=>{
            if(token.IsCancellationRequested||active==null||active.Token!=token||total<=0)return;
            double elapsed=timer.Elapsed.TotalSeconds;
            if(done<total&&elapsed-last<.25)return;
            last=elapsed;
            long speed=(long)((done-reused())/Math.Max(.05,elapsed));
            int? remaining=speed>0?(int)Math.Min(int.MaxValue,Math.Ceiling((total-done)/(double)speed)):null;
            transfer=new(done,total,speed,remaining,(int)Math.Clamp(100d*done/total,0,100),(int)elapsed);
            Send(new{transfer});
        };
    }
}
