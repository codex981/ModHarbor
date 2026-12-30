using QRCoder;
using SteamKit2;
using SteamKit2.Authentication;
using SteamKit2.Internal;
using System.Security.Cryptography;
using System.Text.RegularExpressions;
using CDN = SteamKit2.CDN;

namespace ModHarbor;

internal record Revision(long Time, string Manifest, string Notes, string Min, string Max);
internal record Results(Item[] Items, uint Total);
internal record Timeline(Revision[] Rows, uint Total);

/// One short-lived CM session. Sign-in uses the Steam Mobile app. No tokens are persisted.
internal sealed partial class Workshop : IDisposable
{
    readonly SteamClient client = new();
    readonly CancellationTokenSource lifetime = new();
    readonly TaskCompletionSource connected = new(TaskCreationOptions.RunContinuationsAsynchronously);
    readonly TaskCompletionSource<EResult> logged = new(TaskCreationOptions.RunContinuationsAsynchronously);
    readonly Dictionary<uint,uint> depots = [];
    readonly PublishedFile published;
    readonly Dictionary<uint,CDN.Server[]> cachedServers=[];
    CDN.Client? downloadClient;
    public bool Signed {get; private set;}
    public bool Ready => logged.Task.IsCompletedSuccessfully && logged.Task.Result==EResult.OK && !lifetime.IsCancellationRequested;
    public Action? OnDisconnected;
    public Workshop()
    {
        var callbacks = new CallbackManager(client);
        callbacks.Subscribe<SteamClient.ConnectedCallback>(_=>connected.TrySetResult());
        callbacks.Subscribe<SteamUser.LoggedOnCallback>(x=>logged.TrySetResult(x.Result));
        callbacks.Subscribe<SteamClient.DisconnectedCallback>(_=>Lost());
        callbacks.Subscribe<SteamUser.LoggedOffCallback>(_=>Lost());
        published = client.GetHandler<SteamUnifiedMessages>()!.CreateService<PublishedFile>();
        _=Task.Run(async ()=>{
            try { while (!lifetime.IsCancellationRequested) await callbacks.RunWaitCallbackAsync(lifetime.Token); }
            catch (OperationCanceledException) { }
            catch { Lost(); }
        });
    }
    void Lost()
    {
        if(lifetime.IsCancellationRequested)return;
        lifetime.Cancel();
        OnDisconnected?.Invoke();
    }
    public void Dispose()
    {
        OnDisconnected=null;
        lifetime.Cancel();
        downloadClient?.Dispose();downloadClient=null;
        client.Disconnect();
    }
    public async Task Connect(IProgress<string>? qr, CancellationToken cancel)
    {
        using var wait=CancellationTokenSource.CreateLinkedTokenSource(lifetime.Token,cancel);
        wait.CancelAfter(TimeSpan.FromSeconds(40));
        client.Connect();
        await connected.Task.WaitAsync(wait.Token);
        var user=client.GetHandler<SteamUser>()!;
        if(qr==null) user.LogOnAnonymous();
        else
        {
            wait.CancelAfter(TimeSpan.FromMinutes(3));
            var auth=await client.Authentication.BeginAuthSessionViaQRAsync(new AuthSessionDetails{
                DeviceFriendlyName="ModHarbor for Windows", IsPersistentSession=false
            }).WaitAsync(wait.Token);
            void Show()
            {
                using var code=QRCodeGenerator.GenerateQrCode(auth.ChallengeURL,QRCodeGenerator.ECCLevel.M);
                using var png=new PngByteQRCode(code);
                qr.Report(Convert.ToBase64String(png.GetGraphic(6)));
            }
            auth.ChallengeURLChanged=Show;
            Show();
            var result=await auth.PollingWaitForResultAsync(wait.Token);
            wait.Token.ThrowIfCancellationRequested();
            user.LogOn(new SteamUser.LogOnDetails {Username=result.AccountName, AccessToken=result.RefreshToken,
                ShouldRememberPassword=false, LoginID=0x4d484252, MachineName="ModHarbor"});
        }
        var status=await logged.Task.WaitAsync(wait.Token);
        if(status!=EResult.OK) throw new IOException("لم يوافق Steam على تسجيل الدخول. "+status);
        Signed=qr!=null;
    }
    static Item? ConvertFile(PublishedFileDetails f)
    {
        if (f.publishedfileid==0 || f.consumer_appid==0 || f.file_type==2 || f.result!=1) return null;
        var url=f.preview_url??"";
        if (!Steam.IsImage(url)) url="";
        return new(f.publishedfileid.ToString(),f.consumer_appid.ToString(),f.title??"Workshop #"+f.publishedfileid,
            f.time_updated, f.hcontent_file==0?"":f.hcontent_file.ToString(),(long)f.file_size,url,FileName:f.filename??"",
            Requires:f.children.Where(c=>c.file_type!=2&&c.publishedfileid!=0&&c.publishedfileid!=f.publishedfileid)
                .Select(c=>c.publishedfileid.ToString()).Distinct().ToArray(),
            Versions:Library.VersionLabels(f.tags.Select(t=>t.tag)),Incompatible:f.incompatible,Subscribers:f.lifetime_subscriptions,Up:f.vote_data?.votes_up??0,Down:f.vote_data?.votes_down??0,Created:f.time_created);
    }
    public async Task<Results> Browse(string game,string text,uint page,string sort,uint days=0)
    {
        var app=uint.Parse(Format.Id(game));
        if(text.Length>160 || page is 0 or >1000) throw new IOException("جرّب بحثًا أقصر أو صفحة أخرى.");
        var req=new CPublishedFile_QueryFiles_Request {
            appid=app,search_text=text.Trim(),page=page,numperpage=18,return_details=true,return_children=true,return_tags=true,return_short_description=true,
            return_vote_data=true,
            query_type=sort switch {"new"=>1u,"updated"=>21u,"trend"=>3u,"popular"=>9u,"rating"=>0u,"votes"=>11u,
                _=>text.Trim().Length>0?12u:0u},days=days==0?30u:days
        };
        if(days is 1 or 7 or 30 or 365)
        {
            var span=new CPublishedFile_QueryFiles_Request.DateRange{timestamp_start=(uint)(Format.Now-days*86400L),timestamp_end=(uint)Format.Now};
            if(sort=="updated")req.date_range_updated=span;else req.date_range_created=span;
        }
        var r=await published.QueryFiles(req);
        if(r.Result!=EResult.OK) throw new IOException("تعذّر تصفح الورشة لهذه اللعبة. "+r.Result);
        return new(r.Body.publishedfiledetails.Select(ConvertFile).OfType<Item>().Where(f=>f.App==game).ToArray(),r.Body.total);
    }
    public async Task<Dictionary<string,Item>> Info(IEnumerable<string> ids)
    {
        Dictionary<string,Item> found=[];
        foreach(var batch in ids.Distinct().Chunk(50))
        {
            var req=new CPublishedFile_GetDetails_Request{includechildren=true,includetags=true};
            req.publishedfileids.AddRange(batch.Select(x=>ulong.Parse(Format.Id(x))));
            var resp=await published.GetDetails(req);
            if(resp.Result!=EResult.OK)throw new IOException("تعذّر الوصول إلى تفاصيل المودات.");
            foreach(var i in resp.Body.publishedfiledetails.Select(ConvertFile).OfType<Item>())found[i.Id]=i;
        }
        return found;
    }
    public async Task<Timeline> History(string id,uint start=0)
    {
        var reply=await published.GetChangeHistory(new CPublishedFile_GetChangeHistory_Request {
            publishedfileid=ulong.Parse(Format.Id(id)),startindex=start,count=20});
        if(reply.Result!=EResult.OK) throw new IOException("لم يُتح Steam سجل هذه الإضافة.");
        return new(reply.Body.changes.Select(r=>new Revision(r.timestamp,r.manifest_id==0?"":r.manifest_id.ToString(),
            r.change_description??"",r.snapshot_game_branch_min??"",r.snapshot_game_branch_max??"")).ToArray(),reply.Body.total);
    }
    async Task<uint> WorkshopDepot(uint app)
    {
        if(depots.TryGetValue(app,out var depot))return depot;
        var apps=client.GetHandler<SteamApps>()!;
        var tokens=await apps.PICSGetAccessTokens(app,null);
        tokens.AppTokens.TryGetValue(app,out var token);
        var result=await apps.PICSGetProductInfo(new SteamApps.PICSRequest(app,token),null);
        foreach(var response in result.Results??[])
            if(response.Apps.TryGetValue(app,out var product))
            {
                var value=product.KeyValues["depots"]["workshopdepot"].AsUnsignedInteger();
                if(value!=0)return depots[app]=value;
            }
        return depots[app]=app;
    }
    internal static string SafeFile(string folder,string file)
    {
        var parts=file.Replace('/','\\').Split('\\');
        if(parts.Any(s=>s.Length==0 || s is "." or ".." || s.EndsWith(' ') || s.EndsWith('.') ||
            s.IndexOfAny(Path.GetInvalidFileNameChars())>=0 || Regex.IsMatch(s,@"^(?:CON|PRN|AUX|NUL|COM\d|LPT\d)(\.|$)",RegexOptions.IgnoreCase)))
            throw new IOException("اسم ملف غير صالح في الحزمة.");
        var full=Path.GetFullPath(Path.Combine(folder,file));
        if(!Format.Inside(full,folder) || Format.Same(full,folder))throw new IOException("المسار خارج مجلد التثبيت.");
        return full;
    }
    static IOException Denied() => new("لم يسمح Steam بتنزيل هذه النسخة. قد تتطلب اللعبة حسابًا يملكها أو قد تكون النسخة غير متاحة.");
    public async Task<Item> Download(Item item,string folder,IProgress<string> progress,CancellationToken token,Action<long,long>? meter=null,PartialDownload? cache=null,Action<long>? reused=null)
    {
        var app=uint.Parse(Format.Id(item.App));
        var mid=ulong.Parse(Format.Id(item.Manifest));
        using var linked=CancellationTokenSource.CreateLinkedTokenSource(token,lifetime.Token);
        var ct=linked.Token;
        progress.Report("التحقق من إتاحة النسخة عبر Steam");
        var depot=await WorkshopDepot(app).WaitAsync(ct);
        var content=client.GetHandler<SteamContent>()!;
        var key=await client.GetHandler<SteamApps>()!.GetDepotDecryptionKey(depot,app).ToTask().WaitAsync(ct);
        if(key.Result!=EResult.OK) throw Denied();
        var code=await content.GetManifestRequestCode(depot,app,mid).WaitAsync(ct);
        if(code==0)throw Denied();
        if(!cachedServers.TryGetValue(app,out var servers))
            servers=cachedServers[app]=(await content.GetServersForSteamPipe().WaitAsync(ct)).Where(x=>
            x.Host!=null && (x.Type is "SteamCache" or "CDN") && (x.AllowedAppIds.Length==0||x.AllowedAppIds.Contains(app))).Take(5).ToArray();
        var cdn=downloadClient??=new CDN.Client(client);
        DepotManifest? manifest=null;
        CDN.Server? selected=null;
        string? authToken=null;
        Exception? lastError=null;
        foreach(var server in servers)
        {
            ct.ThrowIfCancellationRequested();
            try
            {
                authToken=null;
                try { manifest=await cdn.DownloadManifestAsync(depot,mid,code,server,key.DepotKey).WaitAsync(ct); }
                catch(SteamKitWebRequestException ex) when(ex.StatusCode==System.Net.HttpStatusCode.Forbidden)
                {
                    var auth=await content.GetCDNAuthToken(app,depot,server.Host!).WaitAsync(ct);
                    if(auth.Result!=EResult.OK)throw Denied();
                    authToken=auth.Token;
                    manifest=await cdn.DownloadManifestAsync(depot,mid,code,server,key.DepotKey,null,authToken).WaitAsync(ct);
                }
                if(manifest.ManifestGID!=mid || manifest.DepotID!=depot || manifest.FilenamesEncrypted)throw Denied();
                selected=server;break;
            }
            catch(Exception ex) when(ex is HttpRequestException or TimeoutException or SteamKitWebRequestException or IOException) {lastError=ex;}
        }
        if(selected==null||manifest?.Files==null){cachedServers.Remove(app);throw lastError??Denied();}
        var files=manifest.Files.Where(f=>!f.Flags.HasFlag(EDepotFileFlag.Directory)).ToArray();
        long total=files.Sum(f=>checked((long)f.TotalSize)),done=0;
        int shown=-1;meter?.Invoke(0,total);
        if(files.Length==0)throw new IOException("لا توجد ملفات للإصدار المطلوب.");
        var paths=new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        foreach(var f in files)
        {
            ct.ThrowIfCancellationRequested();
            string path=SafeFile(folder,f.FileName);
            if(!paths.Add(path)||!string.IsNullOrEmpty(f.LinkTarget)||f.Flags.HasFlag(EDepotFileFlag.Symlink))
                throw new IOException("الحزمة تحتوي على رابط أو ملف متكرر.");
            Directory.CreateDirectory(Path.GetDirectoryName(path)!);
            await using var output=new FileStream(path,FileMode.CreateNew,FileAccess.ReadWrite,FileShare.None,65536,true);
            foreach(var chunk in f.Chunks.OrderBy(x=>x.Offset))
            {
                ct.ThrowIfCancellationRequested();
                if(chunk.UncompressedLength>16*1024*1024 || chunk.Offset!=(ulong)output.Position ||
                    chunk.Offset>f.TotalSize || chunk.UncompressedLength>f.TotalSize-chunk.Offset)throw new IOException("بيانات الملف غير متسقة.");
                var data=new byte[chunk.UncompressedLength];
                if(cache!=null&&chunk.ChunkID is {Length:20} keyId&&await cache.Read(keyId,data,ct))
                {
                    await output.WriteAsync(data,ct);
                    done+=data.Length;reused?.Invoke(data.Length);meter?.Invoke(done,total);continue;
                }
                int count=0;
                for(int attempt=0;attempt<3;attempt++)
                {
                    try
                    {
                        var alternate=attempt==0?selected:servers.Where(s=>s.Host!=selected.Host).ElementAtOrDefault(attempt-1)??selected;
                        string? ticket=alternate==selected?authToken:null;
                        try{count=await cdn.DownloadDepotChunkAsync(depot,chunk,alternate,data,key.DepotKey,null,ticket).WaitAsync(ct);}
                        catch(SteamKitWebRequestException e)when(e.StatusCode==System.Net.HttpStatusCode.Forbidden&&alternate!=selected)
                        {
                            var permission=await content.GetCDNAuthToken(app,depot,alternate.Host!).WaitAsync(ct);
                            if(permission.Result!=EResult.OK)throw;
                            ticket=permission.Token;
                            count=await cdn.DownloadDepotChunkAsync(depot,chunk,alternate,data,key.DepotKey,null,ticket).WaitAsync(ct);
                        }
                        selected=alternate;authToken=ticket;break;
                    }
                    catch(Exception ex) when (attempt<2 && ex is HttpRequestException or SteamKitWebRequestException or TimeoutException)
                    {await Task.Delay(600*(attempt+1),ct);}
                }
                if(count!=data.Length)throw new IOException("الملف غير مكتمل.");
                if(cache!=null&&chunk.ChunkID is {Length:20} chunkId)await cache.Store(chunkId,data,ct);
                await output.WriteAsync(data,ct);
                done+=count;meter?.Invoke(done,total);
                int percent=(int)(100.0*done/Math.Max(1,total));
                if(shown!=percent)progress.Report("تنزيل النسخة · "+(shown=percent)+"%");
            }
            if((ulong)output.Length!=f.TotalSize)throw new IOException("حجم الملف غير مطابق.");
            output.Position=0;
            if(f.FileHash is {Length:20} && !(await SHA1.HashDataAsync(output,ct)).SequenceEqual(f.FileHash))
            {cache?.Clear();throw new IOException("فشل التحقق من سلامة ملف المود.");}
        }
        return item with {Size=total};
    }
}
