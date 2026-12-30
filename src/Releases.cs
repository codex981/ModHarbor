using System.Diagnostics;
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
    static string Cli()
    {
        foreach (var root in new[]{Environment.SpecialFolder.ProgramFiles, Environment.SpecialFolder.LocalApplicationData})
        {
            var path = Path.Combine(Environment.GetFolderPath(root), "GitHub CLI", "gh.exe");
            if (File.Exists(path)) return path;
        }
        throw new IOException("ثبّت GitHub CLI ثم سجّل الدخول عبر gh auth login بحساب له صلاحية الوصول.");
    }
    static async Task<string> Run(TimeSpan timeout, params string[] args)
    {
        var start = new ProcessStartInfo(Cli())
        {
            UseShellExecute = false, CreateNoWindow = true, RedirectStandardOutput = true, RedirectStandardError = true,
            StandardOutputEncoding = System.Text.Encoding.UTF8, WorkingDirectory = Environment.SystemDirectory
        };
        start.Environment["GH_PROMPT_DISABLED"] = "1";
        start.Environment["GH_HOST"] = "github.com";
        foreach (var arg in args) start.ArgumentList.Add(arg);
        using var proc = Process.Start(start)!;
        using var limit = new CancellationTokenSource(timeout);
        using var stop = limit.Token.Register(() => {try {proc.Kill(true);} catch { }});
        var output = proc.StandardOutput.ReadToEndAsync();
        var errors = proc.StandardError.ReadToEndAsync();
        await proc.WaitForExitAsync(limit.Token);
        await errors;
        if (proc.ExitCode != 0) throw new IOException("تعذّر الاتصال بالمستودع الخاص. تحقّق من الشبكة وصلاحيات الحساب عبر gh auth status.");
        return await output;
    }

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
    internal static async Task<List<Release>> List() => Parse(await Run(TimeSpan.FromSeconds(40), "api", $"repos/{Repo}/releases?per_page=50"));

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
                await Run(TimeSpan.FromMinutes(15), "release", "download", release.Tag, "--repo", Repo, "--pattern", "ModHarbor.exe", "--dir", staging);
                var file = Path.Combine(staging, "ModHarbor.exe");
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
