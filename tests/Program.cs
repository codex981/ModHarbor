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
        lib.Detect(Path.GetDirectoryName(fake));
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
            Is(release.Tag=="v"+Releases.VersionString && !release.Newer,"private release API");
            var exe=await Releases.Download(release,dir);
            Is(File.Exists(exe),"private release download and digest verification");
        }
        Console.WriteLine("Tests passed: "+n);
    }
    static int Ui(string dir,string[] args)
    {
        Application.SetHighDpiMode(HighDpiMode.PerMonitorV2);
        Application.EnableVisualStyles();
        var lib=new Library(Path.Combine(dir,"Ui-"+Guid.NewGuid().ToString("N")));
        if (args.Contains("detect")) lib.Detect(Library.SteamRoot);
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
