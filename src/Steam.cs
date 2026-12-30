using System.Diagnostics;
using System.IO.Compression;
using System.Text.Json;
using System.Text.RegularExpressions;
using System.Security.Cryptography.X509Certificates;
using System.Runtime.InteropServices;

namespace ModHarbor;

internal static class Steam
{
    internal const string Workshop = "https://steamcommunity.com/sharedfiles/filedetails/?id=";
    static readonly HttpClient Http = new() { Timeout = TimeSpan.FromSeconds(35) };
    static string Value(JsonElement element, string key) => element.TryGetProperty(key, out var data) ? data.ToString() : "";
    internal static bool IsImage(string value)=>Uri.TryCreate(value,UriKind.Absolute,out var uri)&&uri.Scheme=="https"&&
        uri.UserInfo==""&&uri.IsDefaultPort&&(uri.Host.EndsWith(".steamusercontent.com",StringComparison.OrdinalIgnoreCase)||
        uri.Host.EndsWith(".steamstatic.com",StringComparison.OrdinalIgnoreCase)||uri.Host=="steamuserimages-a.akamaihd.net");
    static long Number(JsonElement element, string key) => long.TryParse(Value(element, key), out var n) ? n : 0;
    internal const string SharePrefix="https://github.com/codex981/ModHarbor#mods=";
    internal static string Share(IEnumerable<string> selected,string kind)
    {
        var ids=selected.Select(Format.Id).Distinct().ToArray();
        if(ids.Length is 0 or >2000)throw new InvalidDataException("أدخل من رابط واحد إلى 2000 رابط.");
        return kind switch {
            "single"=>SharePrefix+string.Join("-",ids),
            "ids"=>string.Join(",",ids),
            "links"=>string.Join(Environment.NewLine,ids.Select(id=>Workshop+id)),
            _=>throw new InvalidDataException()
        };
    }
    internal static string[] Parse(string text)
    {
        if (text.Length > 300000) throw new InvalidDataException("القائمة طويلة جدًا.");
        var list = new List<string>();
        foreach (var word in Regex.Split(text.Trim(), @"[\s,،;]+").Where(s => s.Length > 0))
        {
            if(word.StartsWith(SharePrefix,StringComparison.OrdinalIgnoreCase))
            {
                foreach(var key in word[SharePrefix.Length..].Split('-'))list.Add(Format.Id(key));
                continue;
            }
            var id = word;
            if (Uri.TryCreate(word, UriKind.Absolute, out var uri) && uri.Scheme is "http" or "https"
                && uri.Host is "steamcommunity.com" or "www.steamcommunity.com"
                && uri.AbsolutePath.TrimEnd('/') is "/sharedfiles/filedetails" or "/workshop/filedetails")
                id = Regex.Match(uri.Query, @"[?&]id=([0-9]+)(?:&|$)").Groups[1].Value;
            if (!Format.Valid(id)) throw new InvalidDataException("ألصق رابط مود Steam Workshop أو رقمه، وافصل بين الروابط بمسافة أو سطر.");
            list.Add(id);
        }
        if (list.Count == 0 || list.Count > 2000) throw new InvalidDataException("أدخل من رابط واحد إلى 2000 رابط.");
        return list.Distinct().ToArray();
    }
    static async Task<JsonElement> Request(string method, string[] ids, string count)
    {
        var args = new Dictionary<string, string> { [count] = ids.Length.ToString() };
        for (int i = 0; i < ids.Length; i++) args[$"publishedfileids[{i}]"] = Format.Id(ids[i]);
        using var response = await Http.PostAsync("https://api.steampowered.com/ISteamRemoteStorage/" + method + "/v1/", new FormUrlEncodedContent(args));
        response.EnsureSuccessStatusCode();
        using var doc = JsonDocument.Parse(await response.Content.ReadAsStringAsync());
        return doc.RootElement.GetProperty("response").Clone();
    }
    internal static async Task<Dictionary<string, Item>> Details(IEnumerable<string> ids)
    {
        Dictionary<string, Item> result = [];
        foreach (var batch in ids.Distinct().Chunk(50))
        {
            var data = await Request("GetPublishedFileDetails", batch, "itemcount");
            foreach (var row in data.GetProperty("publishedfiledetails").EnumerateArray())
            {
                var id = Value(row, "publishedfileid");
                var app = Value(row, "consumer_app_id");
                if (Number(row, "result") != 1 || !Format.Valid(app) || !batch.Contains(id)) continue;
                var image = Value(row, "preview_url");
                if (!Uri.TryCreate(image, UriKind.Absolute, out var url) || url.Scheme != "https" ||
                    !(url.Host.EndsWith(".steamusercontent.com") || url.Host.EndsWith(".steamstatic.com") || url.Host == "steamuserimages-a.akamaihd.net")) image = "";
                var manifest = Value(row, "hcontent_file");
                result[id] = new(id, app, Value(row, "title"), Number(row, "time_updated"),
                    Format.Valid(manifest) ? manifest : "", Number(row, "file_size"), image, FileName:Value(row,"filename"),
                    Versions:row.TryGetProperty("tags",out var tags)&&tags.ValueKind==JsonValueKind.Array?
                        Library.VersionLabels(tags.EnumerateArray().Select(t=>Value(t,"tag"))):null,
                    Incompatible:Value(row,"incompatible") is "1" or "True" or "true");
            }
        }
        return result;
    }
    internal static async Task<string[]> Expand(string[] ids)
    {
        if (ids.Length != 1) return ids;
        var result = await Request("GetCollectionDetails", ids, "collectioncount");
        if (!result.TryGetProperty("collectiondetails", out var rows)) return ids;
        foreach (var row in rows.EnumerateArray())
        {
            if (Number(row, "result") != 1 || !row.TryGetProperty("children", out var children)) continue;
            var files = children.EnumerateArray().Where(child => Number(child, "filetype") != 2)
                .Select(child => Value(child, "publishedfileid")).Where(Format.Valid).Distinct().ToArray();
            if (files.Length is 0 or > 2000) throw new InvalidDataException("المجموعة تحتاج إلى ما بين 1 و2000 مود مباشر.");
            return files;
        }
        return ids;
    }
    internal static async Task<Game[]> Search(string term)
    {
        term=term.Trim();
        if(term.Length is <2 or >100)throw new IOException("اكتب حرفين على الأقل من اسم اللعبة.");
        var url="https://store.steampowered.com/api/storesearch/?term="+Uri.EscapeDataString(term)+"&cc=us&l=english";
        using var data=JsonDocument.Parse(await Http.GetStringAsync(url));
        return data.RootElement.GetProperty("items").EnumerateArray()
            .Where(i=>Value(i,"type")=="app" && Format.Valid(Value(i,"id")))
            .Select(i=>new Game(Value(i,"id"),Value(i,"name"))).DistinctBy(g=>g.Id).Take(15).ToArray();
    }
    internal static async Task<Game> Lookup(string id)
    {
        Format.Id(id);
        var name = "Steam #" + id;
        try
        {
            using var timeout = new CancellationTokenSource(TimeSpan.FromSeconds(7));
            using var doc = JsonDocument.Parse(await Http.GetStringAsync($"https://store.steampowered.com/api/appdetails?appids={id}&filters=basic&l=english", timeout.Token));
            if (doc.RootElement.TryGetProperty(id, out var record) && record.TryGetProperty("data", out var data) && data.TryGetProperty("name", out var title))
                name = title.ToString();
        }
        catch (Exception ex) when (ex is HttpRequestException or OperationCanceledException or JsonException) { }
        return new(id, name);
    }
    static async Task<string> EnsureClient(string dir, CancellationToken token)
    {
        Directory.CreateDirectory(dir);
        string path = Path.Combine(dir, "steamcmd.exe");
        if (!File.Exists(path))
        {
            var bytes = await Http.GetByteArrayAsync("https://steamcdn-a.akamaihd.net/client/installer/steamcmd.zip", token);
            using var zip = new ZipArchive(new MemoryStream(bytes));
            var temp = Path.Combine(dir, "bootstrap-" + Guid.NewGuid().ToString("N") + ".exe");
            try
            {
                (zip.GetEntry("steamcmd.exe") ?? throw new InvalidDataException("ملف SteamCMD غير مكتمل.")).ExtractToFile(temp);
                ValveSignature.Verify(temp);
                File.Move(temp, path);
            }
            finally { if (File.Exists(temp)) File.Delete(temp); }
        }
        else ValveSignature.Verify(path);
        return path;
    }
    internal static async Task<(Item item, string path)> Fetch(string dir, Item item, IProgress<string> progress, CancellationToken token)
    {
        var app = Format.Id(item.App);
        var id = Format.Id(item.Id);
        progress.Report("تجهيز SteamCMD");
        var exe = await EnsureClient(dir, token);
        var log = Path.Combine(dir, "logs", "console_log.txt");
        var pos = File.Exists(log) ? new FileInfo(log).Length : 0;
        var start = new ProcessStartInfo(exe)
        {
            UseShellExecute = false, CreateNoWindow = true, WorkingDirectory = dir,
            RedirectStandardOutput = true, RedirectStandardError = true,
            ArgumentList = { "+login", "anonymous", "+workshop_download_item", app, id, "validate", "+quit" }
        };
        progress.Report("اتصال بخوادم Steam");
        using var p = Process.Start(start) ?? throw new IOException("تعذّر تشغيل SteamCMD.");
        using var limit = CancellationTokenSource.CreateLinkedTokenSource(token);
        limit.CancelAfter(TimeSpan.FromHours(4));
        using var cancel = limit.Token.Register(() => { try { if (!p.HasExited) p.Kill(true); } catch { } });
        var err = p.StandardError.ReadToEndAsync(limit.Token);
        var output = new System.Text.StringBuilder();
        while (await p.StandardOutput.ReadLineAsync(limit.Token) is { } line)
        {
            if (line.Contains("Downloading item")) progress.Report("تنزيل الملفات والتحقق منها");
            else if (line.Contains("Downloading update")) progress.Report("تحديث SteamCMD " + Regex.Match(line, @"\d+%").Value);
            if (output.Length > 64000) output.Remove(0, 32000);
            output.AppendLine(line);
        }
        await p.WaitForExitAsync(limit.Token);
        await err;
        token.ThrowIfCancellationRequested();
        if (File.Exists(log))
        {
            using var fs = File.Open(log, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);
            if (pos <= fs.Length) fs.Position = pos;
            using var reader = new StreamReader(fs);
            output.Append(await reader.ReadToEndAsync(token));
        }
        var workshop = Path.Combine(dir, "steamapps", "workshop");
        var source = Path.Combine(workshop, "content", app, id);
        if (!Regex.IsMatch(output.ToString(), @"Success\.\s+Downloaded item " + id + @"\b", RegexOptions.IgnoreCase) || !Directory.Exists(source))
            throw new IOException("تعذّر التنزيل كضيف. تحقّق من الاتصال أو اشترك عبر Steam إذا كانت اللعبة تتطلب ملكيتها.");
        var versions = Library.ReadInstalled(Path.Combine(workshop, $"appworkshop_{app}.acf"), app);
        if (!versions.TryGetValue(id, out var installed) || installed.Time <= 0)
            throw new IOException("تعذّر تأكيد النسخة المنزّلة في سجل SteamCMD.");
        return (installed with {Title = item.Title, Image = item.Image}, source);
    }
}

// Verify the embedded Authenticode signature with Windows before starting SteamCMD.
internal static class ValveSignature
{
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct FileInfoNative
    {
        public uint Size;
        [MarshalAs(UnmanagedType.LPWStr)] public string Path;
        public IntPtr File, Subject;
    }
    [StructLayout(LayoutKind.Sequential)]
    struct TrustInfo
    {
        public uint Size;
        public IntPtr Policy, Sip;
        public uint Ui, Revocation, Choice;
        public IntPtr File;
        public uint Action;
        public IntPtr State, Url;
        public uint Flags, Context;
        public IntPtr Settings;
    }
    [DllImport("wintrust.dll", ExactSpelling = true)]
    static extern int WinVerifyTrust(IntPtr hwnd, ref Guid action, ref TrustInfo data);
    internal static void Verify(string path)
    {
        var action = new Guid("00AAC56B-CD44-11d0-8CC2-00C04FC295EE");
        var file = new FileInfoNative {Size = (uint)Marshal.SizeOf<FileInfoNative>(), Path = path};
        var ptr = Marshal.AllocHGlobal((int)file.Size);
        Marshal.StructureToPtr(file, ptr, false);
        try
        {
            var trust = new TrustInfo {Size = (uint)Marshal.SizeOf<TrustInfo>(), Ui = 2, Choice = 1, File = ptr};
            if (WinVerifyTrust(new IntPtr(-1), ref action, ref trust) != 0)
                throw new IOException("تعذّر التحقق من التوقيع الرقمي لـ SteamCMD.");
            // The certificate loader only accepts certificate files, not signed PE files.
#pragma warning disable SYSLIB0057
            using var cert = X509Certificate.CreateFromSignedFile(path);
#pragma warning restore SYSLIB0057
            if (!Regex.IsMatch(cert.Subject, @"(?:^|, )O=Valve(?: Corp\.?| Corporation)?(?:,|$)", RegexOptions.IgnoreCase))
                throw new IOException("ملف SteamCMD غير موقّع من Valve.");
        }
        finally { Marshal.DestroyStructure<FileInfoNative>(ptr); Marshal.FreeHGlobal(ptr); }
    }
}
