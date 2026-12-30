using System.Text.Json;
using System.Text.RegularExpressions;
using Microsoft.Win32;

namespace ModHarbor;

internal static class Format
{
    internal static readonly JsonSerializerOptions Json = new(JsonSerializerDefaults.Web);
    internal static long Now => DateTimeOffset.UtcNow.ToUnixTimeSeconds();
    internal static bool Valid(string? id) => id != null && Regex.IsMatch(id, @"\A[1-9][0-9]{0,19}\z") && ulong.TryParse(id, out _);
    internal static string Id(string? id) => Valid(id) ? id! : throw new InvalidDataException("رقم Steam غير صالح.");
    internal static bool Same(string a, string b) => string.Equals(Path.TrimEndingDirectorySeparator(Path.GetFullPath(a)),
        Path.TrimEndingDirectorySeparator(Path.GetFullPath(b)), StringComparison.OrdinalIgnoreCase);
    internal static bool Inside(string child, string parent) => Same(child, parent) ||
        Path.GetFullPath(child).StartsWith(Path.TrimEndingDirectorySeparator(Path.GetFullPath(parent)) + Path.DirectorySeparatorChar, StringComparison.OrdinalIgnoreCase);
}

internal record Game(string Id, string Name, string Folder = "", bool Detected = false,string GameVersion = "");
internal record Item(string Id, string App, string Title, long Time = 0, string Manifest = "", long Size = 0, string Image = "", string Version = "", string FileName = "",string[]? Requires=null,string[]? Versions=null,bool Incompatible=false,long Subscribers=0,long Up=0,long Down=0,long Created=0);
internal record Install(Item Local, string Path, string Source, long Added, Item? Online = null, long Checked = 0, bool Unavailable = false)
{
    public bool Missing => !Directory.Exists(Path) && !File.Exists(Path);
    public bool Update => !Unavailable && Online != null && Local.Time > 0 &&
        (Online.Time > Local.Time || (Online.Time == Local.Time && Online.Manifest.Length > 0 &&
        Local.Manifest.Length > 0 && Local.Manifest != Online.Manifest));
}
internal record Entry(Item Item, string Kind, long Date, string Path = "", string Error = "", string Backup = "", Item? Previous = null);
internal record Job(Item Item, string Root, bool Historical=false, bool Account=false, bool Automatic=false);
internal class Catalog
{
    public Dictionary<string, Game> Games { get; set; } = [];
    public Dictionary<string, Install> Mods { get; set; } = [];
    public List<Entry> History { get; set; } = [];
    public List<Job> Queue { get; set; } = [];
    public HashSet<string> Hidden {get;set;} = [];
    public HashSet<string> Pinned {get;set;} = [];
    public bool Offline {get;set;}
    public bool AutoMods {get;set;}
    public bool AutoApp {get;set;}
    public string Language {get;set;}=Texts.DeviceLanguage(System.Globalization.CultureInfo.CurrentUICulture.Name);
    public bool Lite {get;set;}
    public string Pictures {get;set;}="full";
    public bool Alerts {get;set;}=true;
    public bool Compatibility {get;set;}=true;
    public HashSet<string> DefaultPaths {get;set;}=[];
    public bool FindGames {get;set;}=true;
    public string Theme {get;set;}="harbor";
    public List<Entry> RestorePoints {get;set;}=[];
    public bool SetupDone {get;set;}
    public bool HoverSelect {get;set;}
    public SubscriptionSnapshot? Cloud {get;set;}
    public List<SavedList> Lists {get;set;}=[];
    public long LastCheck { get; set; }
    public bool CheckOnStart { get; set; }
}

internal partial class Library
{
    internal readonly string Home;
    internal readonly Catalog Data;
    internal readonly Dictionary<string,Install> Subscriptions=[];
    internal readonly Dictionary<string,HashSet<string>> AutoFolders=[];
    internal readonly Dictionary<string, string> Covers = [];
    internal string Root(Game game) => game.Folder != "" ? game.Folder : Path.Combine(Home, "Mods", Format.Id(game.Id));

    internal Library(string home)
    {
        Home = Directory.CreateDirectory(home).FullName;
        var file = Path.Combine(Home, "library.json");
        Catalog? Read(string name) => JsonSerializer.Deserialize<Catalog>(File.ReadAllText(name), Format.Json);
        if (!File.Exists(file)) Data = new();
        else
        {
            try { Data = Read(file) ?? throw new JsonException(); }
            catch (JsonException)
            {
                Data = Read(file + ".bak") ?? throw new InvalidDataException("تعذّر قراءة المكتبة والنسخة الاحتياطية.");
                File.Copy(file, file + ".invalid-" + Format.Now);
                File.Copy(file + ".bak", file, true);
            }
        }
    }
    internal void Save()
    {
        var file = Path.Combine(Home, "library.json");
        using (var stream = new FileStream(file + ".tmp", FileMode.Create, FileAccess.Write, FileShare.None))
        {
            JsonSerializer.Serialize(stream, Data, Format.Json);
            stream.Flush(true);
        }
        if (File.Exists(file)) File.Replace(file + ".tmp", file, file + ".bak");
        else File.Move(file + ".tmp", file);
    }

    static string Field(string text, string key) =>
        Regex.Match(text, "\"" + key + "\"\\s+\"([^\"]*)\"", RegexOptions.IgnoreCase).Groups[1].Value;
    internal static Dictionary<string, Item> ReadInstalled(string file, string app)
    {
        Dictionary<string, Item> items = [];
        if (!File.Exists(file)) return items;
        var block = Regex.Match(File.ReadAllText(file), @"""WorkshopItemsInstalled""\s*\{((?:[^{}]|\{[^{}]*\})*)\}", RegexOptions.IgnoreCase).Groups[1].Value;
        foreach (Match row in Regex.Matches(block, @"""(\d+)""\s*\{([^{}]*)\}"))
        {
            var id = row.Groups[1].Value;
            if (!Format.Valid(id)) continue;
            var data = row.Groups[2].Value;
            long.TryParse(Field(data, "timeupdated"), out var time);
            long.TryParse(Field(data, "size"), out var size);
            items[id] = new(id, app, "Workshop #" + id, time, Field(data, "manifest"), size);
        }
        return items;
    }
    // Some games store a display title alongside the installed mod. Only read bounded, local metadata.
    internal static string LocalTitle(string path,string fallback)
    {
        if(!fallback.StartsWith("Workshop #",StringComparison.Ordinal))return fallback;
        try
        {
            if(new DirectoryInfo(path).LinkTarget!=null)return fallback;
            var file=new FileInfo(Path.Combine(path,"project.json"));
            if(file.LinkTarget==null && file.Exists && file.Length is >0 and <=524288)
            {
                using var stream=file.OpenRead();
                using var project=JsonDocument.Parse(stream,new JsonDocumentOptions{AllowTrailingCommas=true,CommentHandling=JsonCommentHandling.Skip});
                if(project.RootElement.ValueKind==JsonValueKind.Object && project.RootElement.TryGetProperty("title",out var name)
                    && name.ValueKind==JsonValueKind.String && name.GetString()?.Trim() is {Length: >0 and <=220} title)
                    return title;
            }
        }
        catch(Exception ex) when(ex is IOException or JsonException or UnauthorizedAccessException) {}
        return fallback;
    }

    internal static string? SteamRoot => Registry.GetValue(@"HKEY_CURRENT_USER\Software\Valve\Steam", "SteamPath", null) as string;
    internal void Detect(string? steam)
    {
        Subscriptions.Clear();AutoFolders.Clear();
        if (string.IsNullOrEmpty(steam) || !Directory.Exists(steam)) return;
        var libraries = new HashSet<string>(StringComparer.OrdinalIgnoreCase){Path.GetFullPath(steam)};
        var config = Path.Combine(steam, "steamapps", "libraryfolders.vdf");
        if (File.Exists(config))
            foreach (Match m in Regex.Matches(File.ReadAllText(config), @"""path""\s+""([^""]+)"""))
            {
                var folder = m.Groups[1].Value.Replace(@"\\", @"\");
                if (Path.IsPathFullyQualified(folder) && !folder.StartsWith(@"\")) libraries.Add(Path.GetFullPath(folder));
            }
        foreach (var root in libraries)
        {
            var apps = Path.Combine(root, "steamapps");
            if (!Directory.Exists(apps)) continue;
            try
            {
                foreach (var path in Directory.GetFiles(apps, "appmanifest_*.acf"))
                {
                    var s = File.ReadAllText(path);
                    var id = Field(s, "appid");
                    var title = Field(s, "name");
                    if (!Format.Valid(id) || id == "228980" || title == "") continue;
                    Data.Games[id] = new(id, title, Data.Games.GetValueOrDefault(id)?.Folder ?? "", true,Data.Games.GetValueOrDefault(id)?.GameVersion??"");
                    DetectModFolders(apps,Field(s,"installdir"),id);
                    var art = Path.Combine(steam, "appcache", "librarycache", id);
                    if (Directory.Exists(art))
                    {
                        var cover = Directory.EnumerateFiles(art, "library_hero.jpg", new EnumerationOptions {
                            RecurseSubdirectories=true, MaxRecursionDepth=1, IgnoreInaccessible=true,
                            AttributesToSkip=FileAttributes.ReparsePoint }).FirstOrDefault();
                        if (cover!=null) Covers[id] = cover;
                    }
                    var workshop = Path.Combine(apps, "workshop");
                    foreach (var (mid, info) in ReadInstalled(Path.Combine(workshop, $"appworkshop_{id}.acf"), id))
                    {
                        var dir = Path.Combine(workshop, "content", id, mid);
                        if (!Directory.Exists(dir)) continue;
                        var old = Data.Mods.GetValueOrDefault(mid);
                        var local=info with {Title=LocalTitle(dir,old?.Local.Title??info.Title),Image=old?.Local.Image??""};
                        Subscriptions[mid]=new(local,dir,"steam",old?.Added??Format.Now);
                        if (old == null || old.Source == "steam")
                            Data.Mods[mid] = new(local,
                                dir, "steam", old?.Added ?? Format.Now, old?.Online, old?.Checked ?? 0, old?.Unavailable ?? false);
                    }
                }
            }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
        }
    }
    internal bool CanAuto(Install m) => Data.AutoMods && !Data.Offline && m.Update && !m.Missing &&
        m.Source=="managed" && !Warn(m.Online!)&&!MissingDependencies(m.Online!).Any() && !Data.Hidden.Contains(m.Local.App) && !Data.Pinned.Contains(m.Local.Id) &&
        !Data.Queue.Any(j=>j.Item.Id==m.Local.Id) && Data.Games.TryGetValue(m.Local.App,out var game) &&
        Format.Same(m.Path,Path.Combine(Root(game),m.Local.Id));
    internal void UpdateInfo(IEnumerable<string> ids, Dictionary<string, Item> items)
    {
        foreach (var id in ids)
        {
            if (!Data.Mods.TryGetValue(id, out var m)) continue;
            if (items.TryGetValue(id, out var info) && m.Local.App == info.App)
                Data.Mods[id] = m with {Local = m.Local with {Title = info.Title, Image = info.Image}, Online = info, Checked = Format.Now, Unavailable = false};
            else Data.Mods[id] = m with {Checked = Format.Now, Unavailable = true};
        }
    }
}

internal static partial class Installer
{
    static void NoLink(string path)
    {
        var info = new DirectoryInfo(path);
        for (;info != null;info = info.Parent)
            if (info.LinkTarget != null || (info.Exists && info.Attributes.HasFlag(FileAttributes.ReparsePoint)))
                throw new IOException("اختر مجلدًا عاديًا دون روابط رمزية.");
    }
    internal static string ValidateRoot(string folder, string home)
    {
        if (!Path.IsPathFullyQualified(folder) || folder.StartsWith(@"\") || Format.Same(folder, Path.GetPathRoot(folder)!))
            throw new IOException("اختر مجلدًا محليًا مخصصًا للمودات.");
        folder = Path.GetFullPath(folder);
        if (Format.Inside(folder,Path.Combine(home,"Partial"))||Format.Inside(folder, Path.Combine(home, "SteamCMD")) || Format.Inside(folder, Path.Combine(home, "Browser")) || Format.Inside(folder, Path.Combine(home, "Transfer")) || Format.Inside(folder, Path.Combine(home,"Updates")) || Format.Same(folder,home) ||
            Regex.IsMatch(folder, @"[\\/]steamapps[\\/]workshop([\\/]|$)", RegexOptions.IgnoreCase))
            throw new IOException("لا يمكن الكتابة في مكتبة Steam أو ملفات التشغيل. اختر مجلد مودات مستقلًا.");
        NoLink(folder);
        return folder;
    }
    static void CopyTree(string source, string target, CancellationToken token)
    {
        Directory.CreateDirectory(target);
        foreach (var file in new DirectoryInfo(source).EnumerateFileSystemInfos())
        {
            token.ThrowIfCancellationRequested();
            if (file.Attributes.HasFlag(FileAttributes.ReparsePoint)) throw new IOException("المود يحتوي على رابط غير مدعوم.");
            var to = Path.Combine(target, file.Name);
            if (file is DirectoryInfo) CopyTree(file.FullName, to, token);
            else File.Copy(file.FullName, to);
        }
    }
    internal static Entry Deploy(Item item, string from, string root, Install? old, CancellationToken token)
    {
        var dest = Path.Combine(root, Format.Id(item.Id));
        NoLink(from); NoLink(root); NoLink(dest);
        if (Format.Inside(root, from) || Format.Inside(from, dest)) throw new IOException("المصدر والوجهة متداخلان.");
        var exists = Directory.Exists(dest);
        if (exists && !(old?.Source == "managed" && Format.Same(dest, old.Path) && old.Local.Id == item.Id && old.Local.App == item.App))
            throw new IOException("يوجد مجلد بهذا الرقم خارج إدارة البرنامج. اختر وجهة أخرى أو انقل المجلد الموجود أولًا.");
        if (!Directory.EnumerateFileSystemEntries(from).Any()) throw new IOException("لم يتم العثور على ملفات المود.");
        var uid = Guid.NewGuid().ToString("N");
        var temp = Path.Combine(root, ".modharbor-" + uid);
        var backup = "";
        try
        {
            CopyTree(from, temp, token);
            token.ThrowIfCancellationRequested();
            if (exists)
            {
                var backups = Path.Combine(root, ".modharbor-backups");
                NoLink(backups);
                Directory.CreateDirectory(backups);
                backup = Path.Combine(backups, item.Id + "-" + uid);
                Directory.Move(dest, backup);
            }
            try { Directory.Move(temp, dest); }
            catch
            {
                if (backup != "" && !Directory.Exists(dest)) Directory.Move(backup, dest);
                throw;
            }
            return new(item, exists ? "update" : "download", Format.Now, dest, "", backup, exists ? old!.Local : null);
        }
        finally { if (Directory.Exists(temp)) Directory.Delete(temp, true); }
    }
    internal static Entry Revert(Entry entry, Install current)
    {
        if (entry.Previous == null || current.Source != "managed" || !Format.Same(current.Path, entry.Path) ||
            entry.Item.Id != current.Local.Id || !Directory.Exists(entry.Backup) ||
            !Format.Same(Path.GetDirectoryName(entry.Backup)!, Path.Combine(Path.GetDirectoryName(entry.Path)!, ".modharbor-backups")))
            throw new IOException("النسخة الاحتياطية غير متاحة لهذا المسار.");
        NoLink(entry.Path); NoLink(entry.Backup);
        var swap = Path.Combine(Path.GetDirectoryName(entry.Backup)!, entry.Item.Id + "-" + Guid.NewGuid().ToString("N"));
        Directory.Move(entry.Path, swap);
        try { Directory.Move(entry.Backup, entry.Path); }
        catch { Directory.Move(swap, entry.Path); throw; }
        return new(entry.Previous, "restore", Format.Now, entry.Path, "", swap, current.Local);
    }
}
