using System.Security.Cryptography;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace ModHarbor;

internal record Release(string Tag, string Body, string Date, bool Newer, string Digest);
internal static class Releases
{
    internal const string Repo = "codex981/ModHarbor";
    internal static readonly Version Current = typeof(Releases).Assembly.GetName().Version!;
    internal static string VersionString => Current.ToString(3);
    static readonly HttpClient Web = new() { Timeout=TimeSpan.FromMinutes(15) };
    static Releases() => Web.DefaultRequestHeaders.UserAgent.ParseAdd("ModHarbor/"+VersionString);

    internal static List<Release> Parse(string data)
    {
        using var doc = JsonDocument.Parse(data);
        List<(Version version, Release release)> list = [];
        foreach (var row in doc.RootElement.EnumerateArray())
        {
            if (row.GetProperty("draft").GetBoolean() || row.GetProperty("prerelease").GetBoolean()) continue;
            var tag = row.GetProperty("tag_name").ToString();
            if (!Regex.IsMatch(tag, @"\Av\d+\.\d+\.\d+\z") || !Version.TryParse(tag[1..], out var version)) continue;
            var digest = "";
            foreach (var file in row.GetProperty("assets").EnumerateArray())
                if (file.GetProperty("name").ToString() == "ModHarbor.exe" && file.TryGetProperty("digest", out var hash))
                    digest = hash.ToString();
            list.Add((version, new(tag, row.GetProperty("body").ToString(), row.GetProperty("published_at").ToString(),
                version > Current, digest)));
        }
        return list.OrderByDescending(x => x.version).Select(x => x.release).ToList();
    }
    internal static async Task<List<Release>> List()
    {
        using var timeout=new CancellationTokenSource(TimeSpan.FromSeconds(35));
        try { return Parse(await Web.GetStringAsync($"https://api.github.com/repos/{Repo}/releases?per_page=50",timeout.Token)); }
        catch(HttpRequestException) {throw new IOException("تعذّر الاتصال بإصدارات GitHub. حاول لاحقًا.");}
    }

    internal static async Task<string> Download(Release release, string parent)
    {
        if (!Regex.IsMatch(release.Digest, @"\Asha256:[a-fA-F0-9]{64}\z")) throw new IOException("لا توجد بصمة تحقق للملف في GitHub.");
        var dir = Path.Combine(parent, "ModHarbor-" + release.Tag);
        var exe = Path.Combine(dir, "ModHarbor.exe");
        if (!File.Exists(exe))
        {
            var staging = Directory.CreateTempSubdirectory("ModHarbor-").FullName;
            try
            {
                var file = Path.Combine(staging, "ModHarbor.exe");
                using var timeout=new CancellationTokenSource(TimeSpan.FromMinutes(15));
                try
                {
                    using var response=await Web.GetAsync($"https://github.com/{Repo}/releases/download/{release.Tag}/ModHarbor.exe",
                        HttpCompletionOption.ResponseHeadersRead,timeout.Token);
                    response.EnsureSuccessStatusCode();
                    await using var dest=new FileStream(file,FileMode.CreateNew,FileAccess.Write,FileShare.None,65536,true);
                    await response.Content.CopyToAsync(dest,timeout.Token);
                }
                catch(HttpRequestException){throw new IOException("تعذّر تنزيل ملف الإصدار من GitHub.");}
                await Verify(file, release.Digest);
                Directory.CreateDirectory(dir);
                File.Move(file, exe, false);
            }
            finally { Directory.Delete(staging, true); }
        }
        await Verify(exe, release.Digest);
        return exe;
    }
    internal static async Task Verify(string file, string digest)
    {
        await using var stream = File.OpenRead(file);
        var hash = Convert.ToHexString(await SHA256.HashDataAsync(stream));
        if (!string.Equals(digest, "sha256:" + hash, StringComparison.OrdinalIgnoreCase))
            throw new IOException("بصمة الملف لا تطابق البصمة المنشورة. لم يُعتمد التحديث.");
    }
}
