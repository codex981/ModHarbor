using ModHarbor;
using Microsoft.Web.WebView2.Core;
using System.Security.Cryptography;
using System.Text.Json;

internal static class Tests
{
    static int n;
    static void Is(bool result, string name)
    {
        if (!result) throw new Exception(name);
        Console.WriteLine($"ok {++n} {name}");
    }
    static bool Throws(Action action)
    {
        try {action();return false;}
        catch (Exception e) when(e is IOException or InvalidDataException) {return true;}
    }
    [STAThread]
    static int Main(string[] args)
    {
        var dir=Path.GetFullPath(args.Length>1 ? args[1] : Path.Combine(Path.GetTempPath(),"Harbor-"+Guid.NewGuid().ToString("N")));
        Directory.CreateDirectory(dir);
        if (args.Contains("ui")) return Ui(dir,args);
        Run(dir,args).GetAwaiter().GetResult();
        return 0;
    }

    static async Task Run(string dir,string[] args)
    {
        Is(Steam.Parse("123\n"+Steam.Workshop+"123&searchtext=foo, 423").SequenceEqual(["123","423"]),"parse, deduplicate");
        Is(Throws(()=>Steam.Parse("https://example.com/?id=3")) && Throws(()=>Steam.Parse("123 +quit")) &&
            Throws(()=>Steam.Parse("-5")) && Throws(()=>Steam.Parse("0")),"invalid links and parameters");
        Is(Steam.Parse(string.Join("\r\n",Enumerable.Range(1,229).Select(i=>Steam.Workshop+i))).Length==229,"re-import large exported link list");
        var sample = Path.Combine(dir,"test-"+Guid.NewGuid().ToString("N"));
        var lib = new Library(sample);
        var fake = Path.Combine(sample,"fakeSteam","steamapps");
        var workshop=Directory.CreateDirectory(Path.Combine(fake,"workshop")).FullName;
        File.WriteAllText(Path.Combine(fake,"appmanifest_1.acf"),"\"appid\" \"1\" \"name\" \"Test Game\"");
        Directory.CreateDirectory(Path.Combine(workshop,"content","1","456"));
        File.WriteAllText(Path.Combine(workshop,"appworkshop_1.acf"),
            "\"WorkshopItemsInstalled\" { \"456\" { \"timeupdated\" \"123\" \"manifest\" \"90071992547419999\" } } \"WorkshopItemDetails\" {\"456\" {\"timeupdated\" \"125\"}}");
        File.WriteAllText(Path.Combine(workshop,"content","1","456","project.json"),"""{ "title":"Local offline name" }""");
        lib.Detect(Path.GetDirectoryName(fake));
        Is(lib.Subscriptions["456"].Local.Title=="Local offline name","local subscription title without network");
        var m=lib.Data.Mods["456"];
        Is(lib.Data.Games["1"].Detected && m.Source=="steam" && m.Local.Manifest=="90071992547419999" && m.Local.Time==123,"parse installed ACF, preserve 64-bit ID");
        var item = new Item("123","1","A",123,"255");
        var dest = Path.Combine(sample,"mods العربية");
        var source=Directory.CreateDirectory(Path.Combine(sample,"source")).FullName;
        var txt=Path.Combine(source,"data.txt");
        File.WriteAllText(txt,"v1");
        Is(Throws(()=>Installer.ValidateRoot(workshop,sample)) && Throws(()=>Installer.ValidateRoot("..",sample)), "protect Steam paths");
        var first=Installer.Deploy(item,source,dest,null,default);
        Is(File.ReadAllText(Path.Combine(first.Path,"data.txt"))=="v1","install");
        Is(Throws(()=>Installer.Deploy(item,source,dest,null,default)),"unmanaged folder protected");
        lib.Data.Games["1"]=new("1","Test Game",dest);
        Is(lib.Scan(lib.Data.Games["1"])==1 && lib.Data.Mods["123"].Source=="manual","scan existing local folders");
        lib.UpdateInfo(["123"],new(){["123"]=item});
        Is(!lib.Data.Mods["123"].Update && lib.Data.Mods["123"].Local.Time==0,"no invented version");
        var local = new Install(item,first.Path,"managed",Format.Now);
        lib.Data.Mods["123"]=local;
        var newer=item with { Time=124,Manifest="166" };
        lib.UpdateInfo(["123","456"],new(){["123"]=newer});
        Is(lib.Data.Mods["123"].Update && lib.Data.Mods["456"].Unavailable,"updates vs inaccessible items");
        Is((local with {Online=item with {Manifest="256"}}).Update && !(local with {Online=item}).Update,"manifest change");
        File.WriteAllText(txt,"v2");
        var second=Installer.Deploy(newer,source,dest,local,default);
        Is(Directory.Exists(second.Backup) && File.ReadAllText(Path.Combine(first.Path,"data.txt"))=="v2","backup before update");
        var restore=Installer.Revert(second,local with {Local=newer});
        Is(File.ReadAllText(Path.Combine(first.Path,"data.txt"))=="v1" && restore.Item.Time==123 &&
            File.ReadAllText(Path.Combine(restore.Backup,"data.txt"))=="v2","restore without losing current copy");
        try { Installer.Deploy(newer,source,dest,local,new CancellationToken(true)); throw new Exception("cancel"); }
        catch(OperationCanceledException) {Is(File.ReadAllText(Path.Combine(first.Path,"data.txt"))=="v1","cancel leaves files intact");}
        lib.Data.AutoMods=true;
        Is(lib.CanAuto(lib.Data.Mods["123"]), "automatic updates eligible");
        lib.Data.Hidden.Add("1");lib.Detect(Path.GetDirectoryName(fake));
        Is(!lib.CanAuto(lib.Data.Mods["123"]) && lib.Data.Hidden.Contains("1") && lib.Subscriptions.ContainsKey("456"),"hidden games stay hidden through detection");
        lib.Data.Hidden.Clear();lib.Data.Pinned.Add("123");
        Is(!lib.CanAuto(lib.Data.Mods["123"]), "version lock excludes auto-update");
        lib.Data.Pinned.Clear();lib.Data.Offline=true;
        Is(!lib.CanAuto(lib.Data.Mods["123"]),"offline excludes auto-update");
        lib.Data.History.AddRange([restore,second,first]);
        lib.Data.Queue.Add(new(item,dest));
        lib.Save();lib.Save();
        var copy = new Library(sample);
        Is(copy.Data.History.Count==3 && copy.Data.Queue[0].Item.Id=="123" && copy.Data.Games["1"].Folder==dest,"persist history, queue and paths");
        File.WriteAllText(Path.Combine(sample,"library.json"),"{oops");
        Is(new Library(sample).Data.History.Count==3,"recover from corrupt state");
        var releases=Releases.Parse("""[{"draft":false,"prerelease":false,"tag_name":"v2.0.1","assets":[],"body":"Hello","published_at":""},{"draft":true}]""");
        Is(releases.Count==1 && releases[0].Newer,"stable version comparison");
        await Releases.Verify(txt,"sha256:"+Convert.ToHexString(SHA256.HashData(File.ReadAllBytes(txt))));
        try {await Releases.Verify(txt,"sha256:0"); throw new Exception("digest mismatch missed");} catch(IOException){Is(true,"reject mismatched digest");}
        Is(Throws(()=>Workshop.SafeFile(dest,"../file")) && Throws(()=>Workshop.SafeFile(dest,@"abc\..\def")) &&
           Throws(()=>Workshop.SafeFile(dest,@"data.txt:secret")) && Throws(()=>Workshop.SafeFile(dest,"NUL.txt")), "reject unsafe files");
        if (args.Contains("workshop"))
        {
            using var timeout=new CancellationTokenSource(TimeSpan.FromMinutes(3));
            var games=await Steam.Search("RimWorld");
            Is(games.Any(g=>g.Id=="294100"),"search Steam by game name");
            using var cm=new Workshop();
            await cm.Connect(null,timeout.Token);
            Is(cm.Ready && !cm.Signed,"anonymous Workshop session");
            var results=await cm.Browse("294100","harmony",1,"search");
            Console.WriteLine($"Total {results.Total} files {results.Items.Length}");
            Is(results.Items.Any(i=>i.Id=="2009463077"),"in-app Workshop search");
            var harmony=(await cm.Info(["2009463077"]))["2009463077"];
            var history=await cm.History(harmony.Id);
            Is(history.Rows.Length>1 && history.Rows.Any(r=>r.Manifest==harmony.Manifest),"live Workshop history");
            var prior=history.Rows.First(r=>r.Manifest!=""&&r.Time<harmony.Time);
            var actual=await cm.Download(harmony with {Manifest=prior.Manifest,Time=prior.Time},Path.Combine(sample,"prior"),
                new Progress<string>(s=>{}),timeout.Token);
            Is(actual.Size>0 && actual.Manifest!=harmony.Manifest && actual.Time==prior.Time,"download earlier version with verified files");
            var current=await cm.Download(harmony,Path.Combine(sample,"current"),new Progress<string>(s=>{}),timeout.Token);
            Is(current.Size==harmony.Size && current.Manifest==harmony.Manifest,"download current version with verified files");
            var firstCopy=Installer.Deploy(actual,Path.Combine(sample,"prior"),dest,null,default);
            var newerCopy=Installer.Deploy(current,Path.Combine(sample,"current"),dest,new(actual,firstCopy.Path,"managed",Format.Now),default);
            var rollback=Installer.Revert(newerCopy,new(current,newerCopy.Path,"managed",Format.Now));
            Is(rollback.Item.Manifest==actual.Manifest,"real archive rollback");
        }
        if (args.Contains("steam"))
        {
            const string id="2009463077";
            Is((await Steam.Expand([id])).SequenceEqual([id]),"single item collection response");
            var details=await Steam.Details([id]);
            var info=details[id];
            var game=await Steam.Lookup(info.App);
            Is(info.App=="294100" && info.Time>0 && game.Name.Contains("RimWorld"),"live Steam metadata");
            var (download,folder)=await Steam.Fetch(Path.Combine(dir,"SteamCMD"),info,new Progress<string>(Console.WriteLine),default);
            Is(download.Manifest==info.Manifest && download.Time==info.Time,"actual download matches Steam API");
            var deployed=Installer.Deploy(download,folder,dest,null,default);
            Is(Directory.GetFiles(deployed.Path,"*",SearchOption.AllDirectories).Length>0,"live SteamCMD install");
        }
        if (args.Contains("github"))
        {
            var release=(await Releases.List()).First();
            Is(release.Tag=="v"+Releases.VersionString && !release.Newer,"public release API");
            var exe=await Releases.Download(release,dir);
            Is(File.Exists(exe),"public release download and digest verification");
        }
        Console.WriteLine("Tests passed: "+n);
    }
    static int Ui(string dir,string[] args)
    {
        Application.SetHighDpiMode(HighDpiMode.PerMonitorV2);
        Application.EnableVisualStyles();
        var lib=new Library(Path.Combine(dir,"Ui-"+Guid.NewGuid().ToString("N")));
        if (args.Contains("detect")) lib.Detect(Library.SteamRoot);
        if (args.Contains("features"))
        {
            var local=Directory.CreateDirectory(Path.Combine(lib.Home,"test-subscription")).FullName;
            File.WriteAllText(Path.Combine(local,"README.txt"),"offline");
            lib.Data.Games["4050000"]=new("4050000","Test Game");
            var copy=new Install(new("7650001","4050000","Local sample",123,"101"),local,"steam",Format.Now);
            lib.Subscriptions["7650001"]=copy;
            lib.Data.Mods["7650001"]=copy;
        }
        using var form=new HarborForm(lib);
        form.StartPosition=FormStartPosition.Manual;
        form.Location=new Point(-10000,-10000);
        form.ShowInTaskbar=false;
        int result=1;
        form.Shown+=async (_,_)=>{
            try
            {
                var view=form.View;
                for (var i=0;i<80 && (view.CoreWebView2==null || await view.ExecuteScriptAsync("!!document.querySelector('.hero')")!="true");i++) await Task.Delay(250);
                async Task Shot(string name)
                {
                    await Task.Delay(850);
                    await using var file=File.Create(Path.Combine(dir,name+".png"));
                    await view.CoreWebView2!.CapturePreviewAsync(CoreWebView2CapturePreviewImageFormat.Png,file);
                }
                await Shot("home");
                Is(await view.ExecuteScriptAsync("!!document.querySelector('.hero')")=="true","embedded UI loaded");
                Is(await view.ExecuteScriptAsync("document.fonts.check('600 15px Plex')")=="true","Arabic font loaded");
                await view.ExecuteScriptAsync("document.querySelector('[data-page=library]').click()");
                await Shot("library");
                await view.ExecuteScriptAsync("document.querySelector('[data-page=settings]').click();document.querySelector('[data-act=licenses]').click()");
                await Task.Delay(600);
                Is(await view.ExecuteScriptAsync("document.querySelector('dialog').innerText.includes('Lucide Icons')")=="true","third-party licenses available");
                await view.ExecuteScriptAsync("document.querySelector('dialog').close()");
                if (args.Contains("features"))
                {
                    async Task Js(string code)=>await view.ExecuteScriptAsync(code);
                    async Task Until(string expr,string name,int seconds=28)
                    {
                        for(int t=0;t<seconds*5;t++)
                        {
                            if(await view.ExecuteScriptAsync("!!("+expr+")")=="true"){Is(true,name);return;}
                            await Task.Delay(200);
                        }
                        var msg=await view.ExecuteScriptAsync("document.querySelector('dialog[open] .error')?.textContent||document.querySelector('#toast')?.textContent");
                        throw new Exception($"{name}: {msg}");
                    }
                    await Js("go('home');document.querySelector('.removeGame[data-id=\"4050000\"]').click();document.querySelector('[data-act=hide]').click()");
                    await Until("db.hidden.includes('4050000')&&!document.querySelector('.game[data-id=\"4050000\"]')","hide a game");
                    await Js("document.querySelector('[data-act=hidden]').click();document.querySelector('[data-act=unhide]').click()");
                    await Until("!db.hidden.includes('4050000')&&document.querySelector('.game[data-id=\"4050000\"]')","show a hidden game");
                    await Js("go('settings');document.querySelector('[data-pref=offline]').click()");
                    await Until("db.offline&&current==='home'","local-only mode");
                    await Js("go('subs','4050000');document.querySelector('[data-act=copyAsk]').click();document.querySelector('[data-act=copyLocal]').click()");
                    await Until("db.mods['7650001'].source==='managed'&&db.pinned.includes('7650001')","local copy without Steam connection");
                    Is(File.ReadAllText(Path.Combine(lib.Data.Mods["7650001"].Path,"README.txt"))=="offline","local copy integrity");
                    await Js("go('settings');document.querySelector('[data-pref=offline]').click()");
                    await Until("!db.offline","disable local mode");
                    await Js("go('home');document.querySelector('[data-act=add]').click();document.querySelector('#gameName').value='RimWorld';document.querySelector('[data-act=findGame]').click()");
                    await Until("document.querySelector('dialog [data-act=chooseGame][data-id=\"294100\"]')","game search from desktop");
                    await Shot("search");
                    await Js("document.querySelector('dialog [data-act=chooseGame][data-id=\"294100\"]').click()");
                    await Until("db.games['294100']&&document.querySelector('dialog [data-act=pick]')","select from Steam");
                    await Js("go('shop');document.querySelector('#browseApp').value='294100';document.querySelector('#browseTerm').value='harmony';document.querySelector('[data-act=doBrowse]').click()");
                    await Until("document.querySelector('[data-act=shopPreview][data-id=\"2009463077\"]')","browse Workshop in desktop");
                    await Shot("shop");
                    await Js("document.querySelector('[data-act=shopPreview][data-id=\"2009463077\"]').click()");
                    await Until("document.querySelector('dialog[open] [data-act=versions]')","preview versions action");
                    await Js("document.querySelector('dialog [data-act=versions]').click()");
                    await Until("document.querySelectorAll('dialog [data-act=oldAsk]').length>=2","version timeline");
                    await Shot("versions");
                    await Js("document.querySelectorAll('dialog [data-act=oldAsk]')[1].click();document.querySelector('dialog [data-act=older]').click()");
                    await Until("db.history[0]?.kind==='older'&&db.pinned.includes('2009463077')","install older version and pin it",120);
                    Is(lib.Data.Mods["2009463077"].Update,"newer version remains visible");
                    await Js("go('settings')");
                    await Shot("settings");
                    if(args.Contains("automatic"))
                    {
                        var chosen=lib.Data.Mods["2009463077"].Local;
                        await Js("go('library','294100');document.querySelector('[data-act=detail]').click();document.querySelector('[data-act=versions]').click()");
                        await Until("document.querySelector('dialog [data-act=pin]')","version lock available");
                        await Js("document.querySelector('dialog [data-act=pin]').click()");
                        await Until("!db.pinned.includes('2009463077')","unpin version");
                        await Js("go('settings');document.querySelector('[data-pref=autoMods]').click()");
                        await Until("db.history[0]?.kind==='update' && !state.running","automatic update of managed mod",180);
                        Is(lib.Data.Mods[chosen.Id].Local.Manifest!=chosen.Manifest,"automatic version changed");
                        await Js("go('settings');document.querySelector('[data-pref=autoMods]').click()");
                        await Until("!db.autoMods","disable automatic updates");
                        await Js("document.querySelector('[data-pref=offline]').click()");
                        await Until("db.offline","disconnect for backup test");
                        await Js("go('library','294100');document.querySelector('[data-act=detail]').click();document.querySelector('[data-act=versions]').click()");
                        await Until("document.querySelector('[data-act=backup]')","offline backup picker");
                        await Js("document.querySelector('[data-act=backup]').click();document.querySelector('[data-act=restore]').click()");
                        await Until("db.history[0]?.kind==='restore'&&db.pinned.includes('2009463077')","offline restore and pin");
                        Is(lib.Data.Mods[chosen.Id].Local.Manifest==chosen.Manifest,"restored selected archive correctly");
                        await Js("go('settings');document.querySelector('[data-pref=offline]').click()");
                        await Until("!db.offline","reconnect");
                    }
                    await Js("go('releases');document.querySelector('main [data-act=releases]').click()");
                    await Until("latest?.length>0","read GitHub releases without account");
                    await Shot("releases");
                    if(args.Contains("qr"))
                    {
                        await Js("go('home');document.querySelector('[data-act=account]').click()");
                        await Until("document.querySelector('#qr img')?.naturalWidth>40","temporary QR rendered locally");
                        await Js("document.querySelector('dialog [data-act=close]').click()");
                        await Until("!loginPending&&!popup.open&&!state.signed","cancel sign-in without credentials");
                    }
                }
                if (args.Contains("preview"))
                {
                    await view.ExecuteScriptAsync("document.querySelector('[data-page=home]').click();document.querySelector('#url').value='2009463077';document.querySelector('[data-act=preview]').click()");
                    for(var i=0;i<60 && await view.ExecuteScriptAsync("document.querySelector('dialog').innerText.includes('Harmony')")!="true";i++) await Task.Delay(300);
                    await Shot("preview");
                    Is(await view.ExecuteScriptAsync("document.querySelector('dialog').innerText.includes('Harmony')")=="true","Steam preview from desktop");
                    if (args.Contains("install"))
                    {
                        await view.ExecuteScriptAsync("document.querySelector('[data-act=enqueue]').click()");
                        await Task.Delay(700);
                        await Shot("queue");
                        for(int i=0;i<180 && lib.Data.History.Count==0;i++) await Task.Delay(1000);
                        var h=lib.Data.History.First();
                        Is(h.Kind=="download" && Directory.Exists(h.Path),"UI install finished "+h.Error);
                        await view.ExecuteScriptAsync("document.querySelector('[data-page=history]').click()");
                        await Shot("history");
                        Is(await view.ExecuteScriptAsync("document.querySelector('#rows').innerText.includes('Harmony')")=="true","history in UI");
                        await view.ExecuteScriptAsync("document.querySelector('[data-act=detail]').click();document.querySelector('[data-act=verify]').click()");
                        await Task.Delay(3000);
                        await Shot("detail");
                        Is(await view.ExecuteScriptAsync("document.querySelector('dialog').innerText.includes('محدّث')")=="true","UI version check");
                        Is(new Library(lib.Home).Data.History.First().Item.Id==h.Item.Id,"saved live history");
                    }
                }
                result=0;
            }
            catch(Exception e) {Console.WriteLine(e);}
            finally {form.Close();}
        };
        Application.Run(form);
        return result;
    }
}
