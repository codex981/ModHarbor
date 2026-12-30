using System.Text.Json;

namespace ModHarbor;

internal partial class HarborForm
{
    Workshop? session;
    CancellationTokenSource? connecting;
    bool Signed => session is {Ready:true,Signed:true};
    readonly System.Windows.Forms.Timer schedule=new(){Interval=60*60*1000};
    readonly Dictionary<(string id,string manifest),Revision> revisions=[];
    readonly Dictionary<string,Game> suggestions=[];
    readonly HashSet<string> installing=[];
    bool automaticBusy;
    string? stagedUpdate;

    void RequireOnline()
    {
        if(Data.Offline)throw new IOException("الوضع المحلي مفعّل. أوقفه للاتصال بالإنترنت.");
    }
    void Disconnect()
    {
        sync?.Cancel();connecting?.Cancel();
        session?.Dispose(); session=null;
    }
    async Task<Workshop> Connect(bool signIn=false)
    {
        RequireOnline();
        if(connecting!=null)throw new IOException("جارٍ الاتصال بـ Steam. انتظر اكتمال العملية.");
        if(session is {Ready:true} && (!signIn || Signed))return session;
        if(running && signIn)throw new IOException("انتظر توقف التنزيلات قبل تسجيل الدخول.");
        Disconnect();
        using var attempt=new CancellationTokenSource();
        connecting=attempt;
        var cm=new Workshop();
        session=cm;
        cm.OnDisconnected=()=>{
            if(!IsDisposed && IsHandleCreated)BeginInvoke(()=>{
                if(session!=cm)return;
                var signed=cm.Signed;
                Disconnect();State();
                if(signed) Send(new {toast="انتهت جلسة Steam. يمكنك تسجيل الدخول مجددًا.",failed=true});
            });
        };
        try
        {
            var qr=signIn?new Progress<string>(png=>{if(session==cm && connecting==attempt)Send(new{qr=png});}):null;
            await cm.Connect(qr,attempt.Token);
            if(attempt.IsCancellationRequested || session!=cm || Data.Offline)throw new OperationCanceledException();
            return cm;
        }
        catch
        {
            if(session==cm) Disconnect();
            cm.Dispose();
            throw;
        }
        finally {connecting=null; State();}
    }

    async Task Automatic(bool startup)
    {
        if(Data.Offline || automaticBusy || closing || IsDisposed)return;
        automaticBusy=true;
        try
        {
            if((Data.AutoMods || (startup && Data.CheckOnStart)) && !checking && connecting==null)
            {
                try
                {
                    await Check("",true);
                    if(Data.AutoMods && !Data.Offline && !IsDisposed)
                    {
                        var eligible=Data.Mods.Values.Where(lib.CanAuto).ToArray(); // Missing prerequisites and version warnings require review.
                        foreach(var mod in eligible)
                            Data.Queue.Add(new(mod.Online!,lib.Root(Data.Games[mod.Local.App]),Account:Signed,Automatic:true));
                        if(eligible.Length>0)
                        {
                            Save(); Send(new {toast="أُضيفت تحديثات تلقائية إلى القائمة · "+eligible.Length});
                            if(!paused)_=Pump();
                        }
                    }
                }
                catch(Exception){Send(new{toast="تعذّر فحص المودات تلقائيًا. أعد المحاولة من المكتبة.",failed=true});}
            }
            if(Data.AutoApp && !Data.Offline && !IsDisposed)
            {
                try
                {
                    versions=await Releases.List();CheckNewVersion();
                    if(versions.FirstOrDefault() is {Newer:true} next && stagedUpdate!=next.Tag && Data.AutoApp && !Data.Offline)
                    {
                        await Releases.Download(next,Path.Combine(lib.Home,"Updates"));
                        stagedUpdate=next.Tag;Notice(108,next.Tag);State();
                        Send(new {toast="نُزّل تحديث البرنامج وتحقّقنا منه. افتح «تحديثات البرنامج» لتشغيله."});
                    }
                    Send(new {releaseList=versions});
                }
                catch(Exception){Send(new{toast="تعذّر جلب تحديثات البرنامج من GitHub.",failed=true});}
            }
        }
        finally {automaticBusy=false;}
    }
    async Task<object?> Feature(JsonElement req,string action,string id)
    {
        string Read(string key)=>req.TryGetProperty(key,out var v)?v.ToString():"";
        bool Flag()=>req.GetProperty("value").GetBoolean();
        uint Page()=>uint.TryParse(Read("page"),out var pg)&&pg is >0 and <=1000?pg:1;
        switch(action)
        {
            case "armReset":resetAfter=Flag()?Environment.TickCount64+5000:0;return resetAfter!=0;
            case "resetData":ConfirmReset(Flag());break;
            case "language":
                if(!Texts.Languages.ContainsKey(id))return false;
                Data.Language=id;
                Text=id=="ar"?"مود هاربور":"ModHarbor";
                if(!Data.SetupDone&&req.TryGetProperty("draft",out var draft)&&draft.ValueKind==JsonValueKind.Object)
                {
                    Data.Lite=draft.GetProperty("lite").GetBoolean();
                    Data.Alerts=draft.GetProperty("alerts").GetBoolean();
                    Data.FindGames=draft.GetProperty("findGames").GetBoolean();
                    Data.CheckOnStart=draft.GetProperty("check").GetBoolean();
                    Data.AutoApp=draft.GetProperty("updates").GetBoolean();
                    Data.Offline=draft.GetProperty("offline").GetBoolean();
                    SetPictures(Read("pictures"));
                    if(Read("theme") is "harbor" or "black" or "ocean" or "violet" or "amber")Data.Theme=Read("theme");
                }
                lib.Save();
                BeginInvoke(()=>View.CoreWebView2.Reload());return true;
            case "sync":case "saveList":case "deleteList":case "downloadList":
                return await ListAction(req,action,id);
            case "hide":
                if(!Data.Games.ContainsKey(id))return false;
                if(Flag())Data.Hidden.Add(id);else Data.Hidden.Remove(id);
                Save();break;
            case "pin":
                if(Flag())Data.Pinned.Add(id);else Data.Pinned.Remove(id);
                Save();break;
            case "autoMods":Data.AutoMods=Flag();Save();if(Data.AutoMods)_=Automatic(false);break;
            case "autoApp":Data.AutoApp=Flag();Save();if(Data.AutoApp)_=Automatic(false);break;
            case "updatesFolder":Folder(Path.Combine(lib.Home,"Updates"));break;
            case "offline":
                if(running || checking || installing.Count>0 || automaticBusy)throw new IOException("انتظر انتهاء العملية الحالية أو ألغِ التنزيل أولًا.");
                Data.Offline=Flag();
                if(Data.Offline){Disconnect();paused=Data.Queue.Count>0;}
                Save();break;
            case "signIn":await Connect(true);if(Signed)_=RefreshAccount();return Signed;
            case "abortLogin":connecting?.Cancel();break;
            case "signOut":
                if(running)throw new IOException("أوقف التنزيل أولًا.");
                Disconnect(); State();break;
            case "search":
            {
                var term=Read("text").Trim();
                var hits=Data.Games.Values.Where(g=>g.Name.Contains(term,StringComparison.OrdinalIgnoreCase)).ToList();
                if(!Data.Offline && term.Length>=2)
                {
                    try { hits.AddRange(await Steam.Search(term)); }
                    catch(HttpRequestException) when(hits.Count!=0){ }
                }
                suggestions.Clear();
                foreach(var g in hits.DistinctBy(x=>x.Id))suggestions[g.Id]=g;
                return suggestions.Values;
            }
            case "chooseGame":
            {
                var g=suggestions[id];
                Data.Games.TryAdd(id,g);
                Data.Hidden.Remove(id);lib.Scan(Data.Games[id]);Save();return id;
            }
            case "workshopBrowse":
            {
                var cm=await Connect();
                var result=await cm.Browse(Data.Games[id].Id,Read("text"),Page(),Read("sort"),uint.TryParse(Read("days"),out var d)?d:0);
                foreach(var i in result.Items)choices[i.Id]=i;
                return result;
            }
            case "onlineSubscriptions":
                RequireOnline();
                Open("https://steamcommunity.com/my/myworkshopfiles/?browsefilter=mysubscriptions"+(id==""?"":"&appid="+Format.Id(id)));
                break;
            case "refreshLocal":
                lib.Detect(Library.SteamRoot);lib.ScanAll();Save();return lib.Subscriptions.Count;
            case "localFolder":Folder(lib.Subscriptions[id].Path);break;
            case "copyLocal":
            {
                var sub=lib.Subscriptions[id];
                if(Data.Queue.Any(x=>x.Item.Id==id)||!installing.Add(id))throw new IOException("هناك عملية لهذا المود.");
                try
                {
                    var old=Data.Mods.GetValueOrDefault(id);
                    var dir=Installer.ValidateRoot(lib.Root(Data.Games[sub.Local.App]),lib.Home);
                    var entry=await Task.Run(()=>Installer.Deploy(sub.Local,sub.Path,dir,old,default));
                    Remember(entry with {Kind="copy"},old?.Online);
                    Data.Pinned.Add(id);
                    Save();return entry.Path;
                }
                finally{installing.Remove(id);}
            }
            case "versions":
            {
                var cm=await Connect();
                var timeline=await cm.History(Format.Id(id),(Page()-1)*20);
                foreach(var r in timeline.Rows)if(Format.Valid(r.Manifest)) revisions[(id,r.Manifest)]=r;
                return timeline;
            }
            case "older":
            {
                RequireOnline();
                var manifest=Read("manifest");
                var revision=revisions[(id,manifest)];
                var item=preview.GetValueOrDefault(id)??Data.Mods[id].Online??Data.Mods[id].Local;
                if(Data.Queue.Any(x=>x.Item.Id==id)||installing.Contains(id))throw new IOException("هذا المود موجود في القائمة.");
                var dir=Installer.ValidateRoot(lib.Root(Data.Games[item.App]),lib.Home);
                var chosen=item with {Time=revision.Time,Manifest=manifest,Size=0};
                Data.Queue.Add(new(chosen,dir,Historical:true,Account:Signed));
                Save();if(!paused)_=Pump();break;
            }
            case "backups":
                return Data.History.Concat(Data.RestorePoints).Where(h=>h.Item.Id==id && h.Previous!=null &&
                    h.Path==Data.Mods[id].Path && Directory.Exists(h.Backup)).Select(h=>new {key=Path.GetFileName(h.Backup),item=h.Previous,h.Date}).ToArray();
        }
        return null;
    }

    async Task InstallJob(Job job, IProgress<string> progress, CancellationToken ct)
    {
        RequireOnline();
        if(job.Account&&!Signed)throw new IOException("سجّل الدخول مجددًا لاستئناف التنزيل بالحساب.");
        var item=job.Item;
        string? temp=null;
        try
        {
            Item download;
            string source;
            try
            {
                if(!Format.Valid(item.Manifest))throw new IOException("لا يتوفر ملف لهذه النسخة على خوادم Steam.");
                var cm=await Connect();
                if(job.Account && !cm.Signed)throw new IOException("أعد تسجيل الدخول بحساب Steam.");
                temp=Path.Combine(lib.Home,"Transfer",Guid.NewGuid().ToString("N"));
                Directory.CreateDirectory(temp);
                long reused=0;
                var cache=Cache(item);
                if(cache?.HasData==true){phase=Word(112);State();}
                download=await cm.Download(item,temp,progress,ct,ProgressMeter(ct,()=>reused),cache,n=>reused+=n);
                source=temp;
            }
            catch(Exception ex)when(!job.Account&&!job.Historical&&!ct.IsCancellationRequested&&!Data.Offline&&Cache(item)?.HasData!=true&&
                !NetworkFailure(ex)&&ex is IOException or HttpRequestException or TimeoutException or SteamKit2.SteamKitWebRequestException or OperationCanceledException)
            {
                transfer=null;State();
                (download,source)=await Steam.Fetch(Path.Combine(lib.Home,"SteamCMD"),item,progress,ct);
            }
            ct.ThrowIfCancellationRequested();
            phase="تثبيت الملفات";State();
            var old=Data.Mods.GetValueOrDefault(item.Id);
            ct.ThrowIfCancellationRequested();
            if(job.Automatic && (!Data.AutoMods || Data.Hidden.Contains(item.App) || Data.Pinned.Contains(item.Id) ||
                old?.Source!="managed" || !Format.Same(old.Path,Path.Combine(job.Root,item.Id)) ||
                !Format.Same(job.Root,lib.Root(Data.Games[item.App]))))throw new IOException("تم تخطي التحديث بعد تغيّر الإعدادات.");
            var entry=await Task.Run(()=>Installer.Deploy(download,source,Installer.ValidateRoot(job.Root,lib.Home),old,ct));
            var newest=job.Historical ? (old?.Online??preview.GetValueOrDefault(item.Id)) :
                (download.Time>item.Time?download:item);
            Remember(job.Historical?entry with {Kind="older"}:entry,newest);
            if(job.Historical)Data.Pinned.Add(item.Id);
            else if(!job.Automatic)Data.Pinned.Remove(item.Id);
        }
        finally
        {
            if(temp!=null && Directory.Exists(temp))
            {
                try {Directory.Delete(temp,true);}catch(IOException){}catch(UnauthorizedAccessException){}
            }
        }
    }
}
