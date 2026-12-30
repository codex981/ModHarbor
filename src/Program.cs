using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text.Json;
using Microsoft.Web.WebView2.Core;
using Microsoft.Web.WebView2.WinForms;

namespace ModHarbor;

internal static class Program
{
    [STAThread]
    static void Main(string[] args)
    {
        if(args is ["--read-game-folders",var nonce]){Environment.ExitCode=DeepScan.Worker(nonce);return;}
        using var guard = new Mutex(true, @"Local\ModHarbor.Desktop", out bool created);
        if (!created) {MessageBox.Show("التطبيق مفتوح بالفعل.", "ModHarbor");return;}
        ApplicationConfiguration.Initialize();
        try
        {
            var lib = new Library(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "ModHarbor"));
            lib.RepairGameRoots();lib.Detect(Library.SteamRoot);
            if(lib.Data.SetupDone&&lib.Data.FindGames)lib.Discover();
            lib.FindTransfers();
            lib.ScanAll();
            lib.RecordExisting();
            using var window=new HarborForm(lib);
            Application.Run(window);
            if(window.ResetRequested)
            {
                window.Dispose();
                HarborForm.CleanAfterExit(lib,Environment.ProcessPath);
                MessageBox.Show(Texts.Translate("تمت تهيئة البيانات. أعد تشغيل البرنامج.",lib.Data.Language),"ModHarbor");
            }
        }
        catch (Exception ex) {MessageBox.Show(ex.Message,"ModHarbor",MessageBoxButtons.OK,MessageBoxIcon.Error);}
    }
}

internal partial class HarborForm : Form
{
    const string Origin = "https://modharbor.local/";
    internal readonly WebView2 View = new() { Dock = DockStyle.Fill, DefaultBackgroundColor = Color.FromArgb(12,16,22) };
    readonly Library lib;
    Catalog Data => lib.Data;
    readonly Dictionary<string, Item> preview = [];
    List<Release>? versions;
    bool running, paused, checking, closing, initialized;
    int requestsInFlight;
    CancellationTokenSource? active;
    string phase = "";
    [DllImport("dwmapi.dll")]
    static extern int DwmSetWindowAttribute(IntPtr handle, int attr, ref int value, int size);
    internal HarborForm(Library library)
    {
        lib = library; paused = Data.Queue.Count > 0;
        Text = Data.Language=="ar"?"مود هاربور":"ModHarbor";
        BackColor = View.DefaultBackgroundColor;
        StartPosition = FormStartPosition.CenterScreen;
        MinimumSize = new Size(810, 580);
        ClientSize = new Size(1216, 778);
        Icon = Icon.ExtractAssociatedIcon(Environment.ProcessPath!);
        Controls.Add(View);
        Shown += async (_, _) =>
        {
            int dark = 1;
            DwmSetWindowAttribute(Handle,20,ref dark,4);
            try { await Init(); }
            catch (Exception e)
            {
                MessageBox.Show("تعذّر تشغيل الواجهة. تحقّق من تثبيت Microsoft Edge WebView2 Runtime.\n"+e.Message,Text);
                Close();
            }
        };
        schedule.Tick+=async (_,_)=>{await Automatic(false);await CheckReleaseQuietly();};
        FormClosed+=(_,_)=>{schedule.Dispose();StopAlerts();scanStop?.Cancel();Disconnect();};
        FormClosing += (_, e) =>
        {
            if(installing.Count!=0){e.Cancel=true;MessageBox.Show(Texts.Translate("انتظر انتهاء النسخ المحلي.",Data.Language),Text);return;}
            if (running)
            {
                e.Cancel = true;
                if (closing || MessageBox.Show(this,Texts.Translate("هناك تنزيل جارٍ. هل تريد إيقافه وحفظ قائمة الانتظار؟",Data.Language),Text,MessageBoxButtons.YesNo) != DialogResult.Yes) return;
                closing = true; paused = true; active?.Cancel();
            }
            else if(!ResetRequested)lib.Save();
        };
    }

    async Task Init()
    {
        var env = await CoreWebView2Environment.CreateAsync(null,Path.Combine(lib.Home,"Browser"));
        await View.EnsureCoreWebView2Async(env);
        var core = View.CoreWebView2;
        core.Settings.AreDefaultContextMenusEnabled = false;
        core.Settings.AreDevToolsEnabled = false;
        core.Settings.IsPasswordAutosaveEnabled=false;
        core.Settings.IsGeneralAutofillEnabled=false;
        core.PermissionRequested+=(_,e)=>e.State=CoreWebView2PermissionState.Deny;
        core.DownloadStarting+=(_,e)=>e.Cancel=true;
        core.Settings.IsStatusBarEnabled = false;
        core.Settings.IsZoomControlEnabled = false;
        core.Settings.AreBrowserAcceleratorKeysEnabled = false;
        core.NewWindowRequested += (_,e) => e.Handled = true;
        core.NavigationStarting += (_,e) => e.Cancel = e.Uri != Origin;
        core.AddWebResourceRequestedFilter("*",CoreWebView2WebResourceContext.All);
        core.WebResourceRequested += (_,e) =>
        {
            if(!e.Request.Uri.StartsWith(Origin,StringComparison.OrdinalIgnoreCase))
            {
                if(!e.Request.Uri.StartsWith("data:image/png;base64,",StringComparison.Ordinal)&&(Data.Offline||Data.Pictures=="off"||!Steam.IsImage(e.Request.Uri)))e.Response=env.CreateWebResourceResponse(null,403,"Local mode","");
                return;
            }
            var name = new Uri(e.Request.Uri).AbsolutePath.TrimStart('/');
            if (name == "") name = "index.html";
            Stream? stream = null;
            try
            {
                if(name=="terms.js")stream=new MemoryStream(System.Text.Encoding.UTF8.GetBytes("const terms="+JsonSerializer.Serialize(Labels.For(Data.Language))+";"));
                else if (name.StartsWith("cover/") && lib.Covers.TryGetValue(name[6..], out var art))
                    stream = new MemoryStream(File.ReadAllBytes(art));
                else if (!name.Contains('/'))
                    stream = typeof(Program).Assembly.GetManifestResourceStream("ModHarbor.ui." + name);
            }
            catch (IOException) {}
            var mime = Path.GetExtension(name) switch {
                ".html" => "text/html; charset=utf-8", ".css" => "text/css; charset=utf-8", ".js" => "application/javascript; charset=utf-8",
                ".woff2" => "font/woff2", ".svg" => "image/svg+xml", ".txt" => "text/plain; charset=utf-8", _ => "image/jpeg" };
            if(stream!=null && (name.EndsWith(".js")&& name!="icons.js"&&name!="terms.js" || name=="index.html"))stream=Texts.Render(stream,name,Data.Language);
            e.Response = env.CreateWebResourceResponse(stream,stream==null ? 404 : 200,stream==null?"Not found":"OK",
                "Content-Type: "+mime+"\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff");
        };
        core.WebMessageReceived += async (_,e) =>
        {
            if (e.Source != Origin || ResetRequested || closing) return;
            using var doc = JsonDocument.Parse(e.WebMessageAsJson);
            var arg = doc.RootElement;
            int seq = arg.GetProperty("seq").GetInt32();requestsInFlight++;
            try
            {
                var result = await HandleRequest(arg);
                Send(new {seq, result});
            }
            catch (Exception ex) { Send(new {seq, error = Texts.Translate(Friendly(ex),Data.Language)}); }
            finally{requestsInFlight--;}
        };
        core.Navigate(Origin);
    }

    static string Friendly(Exception e) => e switch
    {
        HttpRequestException => "تعذّر الاتصال بخدمة Steam. تحقّق من الإنترنت وأعد المحاولة.",
        UnauthorizedAccessException => "لا توجد صلاحية للكتابة هنا. اختر مجلدًا آخر.",
        OperationCanceledException => "أُلغيت العملية أو انتهت مهلة الاتصال.",
        KeyNotFoundException or JsonException => "لم تتوفر بيانات صالحة. حاول مجددًا.",
        IOException or InvalidDataException => e.Message,
        _ => "لم تكتمل العملية. تحقّق من اتصال Steam وصلاحية الوصول ثم أعد المحاولة."
    };
    void Send(object data)
    {
        if(IsDisposed || View.IsDisposed || ResetRequested)return;
        var json=JsonSerializer.Serialize(data,Format.Json);
        if(Data.Language!="ar"||json.Contains("\"progress\"")||json.Contains("\"toast\"")||json.Contains("\"phase\""))
        {
            var message=System.Text.Json.Nodes.JsonNode.Parse(json)!.AsObject();
            foreach(var key in new[]{"phase","toast","progress"})
                if(message[key]!=null)message[key]=Texts.Translate(message[key]!.ToString(),Data.Language);
            if(message["data"]?["history"] is System.Text.Json.Nodes.JsonArray history)
                foreach(var h in history)if(h?["error"]!=null)h["error"]=Texts.Translate(h["error"]!.ToString(),Data.Language);
            json=message.ToJsonString();
        }
        View.CoreWebView2.PostWebMessageAsJson(json);
    }
    void State() => Send(new { data = Data, running, paused, checking, phase, transfer, retrySeconds, alerts, home = lib.Home, covers = lib.Covers.Keys,
        signed=Signed, subscriptions=lib.Subscriptions.Values, stagedUpdate, syncing, cloudVisible=Cached!=null, languages=Texts.Languages, suggested=lib.Suggested, repairPath=RepairPath(),
        version = Releases.VersionString, ready = File.Exists(Path.Combine(lib.Home,"SteamCMD","steamcmd.exe")) });
    void Save() { lib.Save(); State(); }
    static void Open(string url) => Process.Start(new ProcessStartInfo(url) { UseShellExecute = true });
    static void Folder(string path)
    {
        if(File.Exists(path))path=Path.GetDirectoryName(path)!;
        if (!Directory.Exists(path)) throw new IOException("المجلد غير موجود.");
        Process.Start(new ProcessStartInfo("explorer.exe") {UseShellExecute = false, ArgumentList = {path}});
    }
    string? Choose(string title, string initial)
    {
        using var picker = new FolderBrowserDialog {Description=Texts.Translate(title,Data.Language), UseDescriptionForTitle=true, InitialDirectory=initial, ShowNewFolderButton=true};
        return picker.ShowDialog(this)==DialogResult.OK ? picker.SelectedPath : null;
    }
    async Task Check(string app,bool automatic=false)
    {
        RequireOnline();
        if (checking) throw new IOException("الفحص جارٍ بالفعل.");
        checking = true; State();
        try
        {
            lib.Detect(Library.SteamRoot);
            if(app=="")lib.ScanAll();else lib.Scan(Data.Games[app]);
            var ids = Data.Mods.Values.Where(m => Format.Valid(m.Local.Id) && (app=="" || m.Local.App==app) && !Data.Hidden.Contains(m.Local.App) && (!automatic||Data.CheckOnStart||m.Source=="managed")).Select(m=>m.Local.Id).ToArray();
            var items=await DetailsFor(ids);
            lib.UpdateInfo(ids,items);
            var available=ids.Count(mid=>Data.Mods.TryGetValue(mid,out var m)&&m.Update&&!m.Missing);
            if(available>0)Notice(107,available.ToString());
            if (app == "") Data.LastCheck = Format.Now;
            lib.Save();
        }
        finally {checking=false;State();}
    }
    void StartWorkspace()
    {
        State();
        if(!initialized&&Data.SetupDone){initialized=true;schedule.Start();_=Automatic(true);_=CheckReleaseQuietly();}
    }
    async Task<object?> HandleRequest(JsonElement req)
    {
        string Get(string name) => req.TryGetProperty(name,out var value) ? value.ToString() : "";
        var id = Get("id");
        var action=Get("action");
        if(action is "check" or "preview" or "workshop" or "browse" or "github" or "releases" or "upgrade" or "enqueue" or "pause")
            RequireOnline();
        switch (action)
        {
            case "deepScan":return await FindDeep(req.GetProperty("admin").GetBoolean());
            case "stopScan":scanStop?.Cancel();break;
            case "chooseDetected":return ChooseDetected(id,Get("game"));
            case "audit":return await Audit(id);
            case "init":
                StartWorkspace();return false;
            case "setup":
                if(Data.SetupDone)return false;
                Data.Lite=req.GetProperty("lite").GetBoolean();
                Data.Alerts=req.GetProperty("alerts").GetBoolean();SetPictures(Get("pictures"));
                if(Get("theme") is "harbor" or "black" or "ocean" or "violet" or "amber")Data.Theme=Get("theme");
                Data.FindGames=req.GetProperty("findGames").GetBoolean();
                if(Data.FindGames){lib.Detect(Library.SteamRoot);lib.Discover();}
                Data.Offline=req.GetProperty("offline").GetBoolean();
                Data.CheckOnStart=req.GetProperty("check").GetBoolean();
                Data.AutoApp=req.GetProperty("updates").GetBoolean();
                Data.SetupDone=true;
                try{lib.Save();}catch{Data.SetupDone=false;throw;}
                StartWorkspace();return true;
            case "hoverSelect":Data.HoverSelect=req.GetProperty("value").GetBoolean();Save();break;
            case "share":
            {
                var ids=req.GetProperty("ids").EnumerateArray().Select(x=>Format.Id(x.GetString()));
                var content=Steam.Share(ids,Get("kind"));
                if(Get("destination")=="file")
                {
                    using var save=new SaveFileDialog{FileName="ModHarbor.txt",Filter="Text (*.txt)|*.txt"};
                    if(save.ShowDialog(this)!=DialogResult.OK)return false;
                    File.WriteAllText(save.FileName,content);
                }
                else Clipboard.SetText(content);
                return true;
            }
            case "match":case "approveMatch":case "transfer":case "writeIndex":
                return await IdentityAction(req,action,id);
            case "check":
                await Check(id); return Data.Mods.Values.Count(m => (id=="" || m.Local.App==id) && !Data.Hidden.Contains(m.Local.App) && m.Update);
            case "clearHistory":
                if(!req.GetProperty("approved").GetBoolean())throw new InvalidDataException();
                lib.ClearHistory(id,req.GetProperty("index").GetInt32(),Get("time"));lib.Save();Save();break;
            case "preference":
                switch(id)
                {
                    case "pictures":SetPictures(Get("value"));break;
                    case "alerts":Data.Alerts=req.GetProperty("value").GetBoolean();if(!Data.Alerts)StopAlerts();break;
                    case "lite":Data.Lite=req.GetProperty("value").GetBoolean();break;
                    case "compatibility":Data.Compatibility=req.GetProperty("value").GetBoolean();break;
                    case "findGames":Data.FindGames=req.GetProperty("value").GetBoolean();if(Data.FindGames)lib.Discover();break;
                    case "theme":if(Get("value") is "harbor" or "black" or "ocean" or "violet" or "amber")Data.Theme=Get("value");break;
                }
                Save();break;
            case "gameVersion":
                Data.Games[id]=Data.Games[id] with {GameVersion=Library.GameNumber(Get("value"))};Save();break;
            case "startup": Data.CheckOnStart = req.GetProperty("value").GetBoolean(); Save(); break;
            case "paste": return Clipboard.ContainsText() ? Clipboard.GetText() : "";
            case "preview":return await Review(Get("text"));
            case "add":
            {
                var key = Format.Id(id.Trim());
                if(!uint.TryParse(key,out _))throw new IOException("رقم اللعبة غير صالح.");
                if (Data.Games.TryGetValue(key,out var existing)){Data.Hidden.Remove(key);Save();return existing.Id;}
                var name = Get("name").Trim();
                Game game = name.Length == 0 ? (Data.Offline?new Game(key,"Steam #"+key):await Steam.Lookup(key)) : new Game(key,name[..Math.Min(120,name.Length)]);
                Data.Games.TryAdd(key,game); lib.Scan(Data.Games[key]);Save(); return key;
            }
            case "pick": case "reset": case "repair": case "suggest": case "applyPath":return FolderAction(req,id,action);
            case "discover":
            {
                var dir=Choose(Word(125),Environment.GetFolderPath(Environment.SpecialFolder.ProgramFiles));
                if(dir==null)return null;
                var before=lib.Suggested.Count;
                lib.Discover(dir);lib.ScanAll();Save();return lib.Suggested.Count-before;
            }
            case "scanAll":if(Data.FindGames)lib.Discover();lib.FindTransfers();var total=lib.ScanAll();Save();return total;
            case "scan":
                var count = lib.Scan(Data.Games[id]); Save(); return count;
            case "gameFolder":
                var root=Installer.ValidateRoot(lib.Root(Data.Games[id]),lib.Home);
                Directory.CreateDirectory(root);Folder(root);break;
            case "modFolder": Folder(Data.Mods[id].Path); break;
            case "dataFolder": Folder(lib.Home); break;
            case "workshop": Open(Steam.Workshop+Format.Id(id)); break;
            case "browse": Open("https://steamcommunity.com/workshop/"+(id==""?"":"browse/?appid="+Format.Id(id)));break;
            case "github": Open("https://github.com/"+Releases.Repo+"/releases");break;
            case "releases": versions=await Releases.List();CheckNewVersion();return versions;
            case "upgrade":
            {
                var latest = versions?.FirstOrDefault() ?? throw new IOException("افحص التحديثات أولًا.");
                var folder = Choose("اختر مجلد حفظ الإصدار "+latest.Tag,Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments));
                if (folder==null) return false;
                var file = await Releases.Download(latest,folder);
                Notice(108,latest.Tag);Folder(Path.GetDirectoryName(file)!);return true;
            }
            case "enqueue":
            {
                var jobs = new List<Job>();
                foreach (var value in req.GetProperty("ids").EnumerateArray())
                {
                    var key = Format.Id(value.GetString());
                    if (installing.Contains(key) || Data.Queue.Any(j=>j.Item.Id==key) || jobs.Any(j=>j.Item.Id==key)) continue;
                    var item = preview.TryGetValue(key,out var i) ? i : Data.Mods[key].Online ?? Data.Mods[key].Local;
                    var target = Installer.ValidateRoot(lib.Root(Data.Games[item.App]),lib.Home);
                    jobs.Add(new(item,target,Account:Signed));
                }
                Data.Queue.AddRange(jobs);Save();
                if (!paused) _ = Pump();
                return jobs.Count;
            }
            case "retryNow":reconnect?.TrySetResult();break;
            case "pause":
                if(paused && Data.Queue.Any(j=>j.Account) && !Signed)throw new IOException("سجّل الدخول لاستئناف مهام الحساب.");
                if(running&&!paused){paused=true;pauseCurrent=true;active?.Cancel();}
                else if(!running)paused=!paused;
                State();if (!paused) _=Pump();break;
            case "cancel":
                if (running && Data.Queue.FirstOrDefault()?.Item.Id==id) active?.Cancel();
                else {foreach(var j in Data.Queue.Where(j=>j.Item.Id==id))Cache(j.Item)?.Clear();Data.Queue.RemoveAll(j=>j.Item.Id==id);Save();}
                break;
            case "restore":
            {
                if (installing.Contains(id)||Data.Queue.Any(j=>j.Item.Id==id)) throw new IOException("انتظر اكتمال التنزيل.");
                var m = Data.Mods[id];
                var entry = Data.History.Concat(Data.RestorePoints).FirstOrDefault(h=>h.Item.Id==id && h.Path==m.Path && h.Previous!=null && Directory.Exists(h.Backup) && (Get("key")=="" || Path.GetFileName(h.Backup)==Get("key")))
                    ?? throw new IOException("لا توجد نسخة احتياطية متاحة.");
                Remember(Installer.Revert(entry,m),m.Online); Data.Pinned.Add(id);Save(); break;
            }
            case "export":
            {
                var mods = Data.Mods.Values.Where(m=>Format.Valid(m.Local.Id) && !Data.Hidden.Contains(m.Local.App) && (id=="" || m.Local.App==id)).ToArray();
                if (mods.Length==0) throw new IOException("لا توجد روابط للتصدير.");
                using var save = new SaveFileDialog {FileName="Workshop"+(id!=""?"-"+id:"")+".txt", Filter="Text (*.txt)|*.txt"};
                if (save.ShowDialog(this)!=DialogResult.OK) return false;
                File.WriteAllLines(save.FileName,mods.Select(m=>Steam.Workshop+m.Local.Id));
                return true;
            }
            case "import":
            {
                using var open = new OpenFileDialog {Filter="Text (*.txt)|*.txt"};
                if (open.ShowDialog(this)!=DialogResult.OK) return null;
                if (new FileInfo(open.FileName).Length>600000) throw new IOException("الملف كبير جدًا.");
                return File.ReadAllText(open.FileName);
            }
            case "license":
                return string.Join("\n\n",new[]{"Plex","Lucide","WebView2","WebView2Notice","Dotnet","Desktop","DotnetNotices","SteamKit","SteamKitNotices","LGPL","QRCoder","ZstdSharp","Protobuf","Apache"}.Select(x=>{
                    using var input=typeof(Program).Assembly.GetManifestResourceStream("ModHarbor.ui."+x+".txt");
                    return input==null?"":x+"\n"+new StreamReader(input).ReadToEnd();
                }));
            default: return await Feature(req,action,id);
        }
        return null;
    }
    void Remember(Entry entry,Item? online)
    {
        Data.Mods[entry.Item.Id] = new(entry.Item,entry.Path,"managed",entry.Date,online,online==null?0:Format.Now);
        Data.History.Insert(0,entry);
        if(!lib.WriteIdentity(Data.Mods[entry.Item.Id]))Send(new{toast="لم يُحفظ ملف النقل.",failed=true});
    }
    async Task Pump()
    {
        if (Data.Offline || running || paused || Data.Queue.Count==0) return;
        running=true;
        try
        {
            while (!paused && Data.Queue.Count>0)
            {
                var job = Data.Queue[0]; var item = job.Item;
                if(job.Account && !Signed){paused=true;Send(new {toast="سجّل الدخول ثم استأنف القائمة.",failed=true});break;}
                pauseCurrent=false;transfer=null;active = new(); var cts=active;
                phase="تجهيز التنزيل"; State();
                try
                {
                    var progress = new Progress<string>(s=>{if(cts==active) {phase=s;Send(new {progress=s});}});
                    await InstallWithRetries(job,progress,cts.Token);
                    Cache(item)?.Clear();
                    Notice(104,item.Title);
                    Send(new {toast="اكتمل تثبيت "+item.Title});
                }
                catch (Exception e)
                {
                    if ((closing||pauseCurrent)&&cts.IsCancellationRequested){paused=true;break;}
                    if(job.Account&&!Signed&&!cts.IsCancellationRequested){paused=true;Notice(103);break;}
                    if(!cts.IsCancellationRequested&&Cache(item)?.HasData==true)
                    {
                        paused=true;Notice(110,item.Title);Send(new{toast=Friendly(e),failed=true});break;
                    }
                    if(cts.IsCancellationRequested)Cache(item)?.Clear();
                    else Notice(105,item.Title);
                    var message=cts.IsCancellationRequested?"أُلغي التنزيل":Friendly(e);
                    Data.History.Insert(0,new(item,cts.IsCancellationRequested?"cancel":"failed",Format.Now,"",message));
                    Send(new {toast=message,failed=true});
                }
                finally {active=null;cts.Dispose();}
                Data.Queue.RemoveAt(0);lib.Save();
            }
        }
        catch (Exception ex) { paused=true;Send(new {toast=Friendly(ex),failed=true}); }
        finally
        {
            running=false;phase="";if(!paused)transfer=null;State();
            if (closing) BeginInvoke(Close);
        }
    }
}
