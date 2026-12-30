using System.Security.Cryptography;
using System.Text;
using System.Text.Json;

namespace ModHarbor;

// Companion files only describe mods. A transferred index cannot set a path, grant ownership,
// enable automatic updates, open a URL, or instruct the installer to run a job.
internal record PortableMod(int Schema,string Game,string Name,Item Item,string Signature);

internal partial class Library
{
    static string IndexFolder(string path)=>Path.Combine(path,".modharbor");
    static string IndexFile(string path,string app)=>Path.Combine(IndexFolder(Path.GetDirectoryName(path)!),
        Format.Id(app)+"-"+Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(Path.GetFileName(path).ToUpperInvariant())))+".json");

    internal static (string Fingerprint,long Bytes,string[] Files) InspectFiles(string path)
    {
        bool folder=Directory.Exists(path);
        if(!OrdinaryPath(folder?path:Path.GetDirectoryName(path)!))throw new IOException("المجلد غير موجود.");
        var settings=new EnumerationOptions {RecurseSubdirectories=true,MaxRecursionDepth=12,
            IgnoreInaccessible=true,AttributesToSkip=FileAttributes.ReparsePoint|FileAttributes.Hidden|FileAttributes.System};
        var files=folder?new DirectoryInfo(path).EnumerateFiles("*",settings)
            .Where(f=>!Path.GetRelativePath(path,f.FullName).Split(Path.DirectorySeparatorChar).Any(x=>x.StartsWith(".modharbor",StringComparison.OrdinalIgnoreCase)))
            .Take(5001).OrderBy(f=>f.FullName,StringComparer.OrdinalIgnoreCase).ToArray():new[]{new FileInfo(path)};
        using var digest=IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
        long size=0;
        var buffer=new byte[8192];
        int sample=0;
        foreach(var f in files)
        {
            if(!Plain(f))throw new IOException("ملفات المود غير موجودة.");
            string rel=folder?Path.GetRelativePath(path,f.FullName):f.Extension;
            digest.AppendData(Encoding.UTF8.GetBytes(rel.ToLowerInvariant()+"\0"+f.Length.ToString(System.Globalization.CultureInfo.InvariantCulture)+"\0"));
            size+=f.Length;
            if(sample++<12)
            {
                using var stream=f.OpenRead();
                int n=(int)Math.Min(f.Length,buffer.Length);
                stream.ReadExactly(buffer.AsSpan(0,n));
                digest.AppendData(buffer.AsSpan(0,n));
            }
        }
        return (files.Length==0?"":Convert.ToHexString(digest.GetHashAndReset()),files.Length>5000?-1:size,
            files.Take(250).Select(f=>f.Name).ToArray());
    }

    static PortableMod? ReadIdentity(string file)
    {
        try
        {
            var json=ReadSmall(file);
            if(json==null||json.Length>16384)return null;
            var rec=JsonSerializer.Deserialize<PortableMod>(json,Format.Json);
            if(rec is not {Schema:1,Game.Length:>0 and <=140,Name.Length:>0 and <=255,Signature.Length:64,
                Item: {Title.Length:>0 and <=500,Version.Length:<=240,Manifest.Length:<=20}}||
                !Format.Valid(rec.Item.Id)||!Format.Valid(rec.Item.App)||!uint.TryParse(rec.Item.App,out _)||
                rec.Item.Time<0||rec.Item.Time>253402300799||rec.Item.Size<0||
                (rec.Item.Manifest!=""&&!Format.Valid(rec.Item.Manifest))||
                rec.Name is "." or ".."||rec.Name.IndexOfAny(Path.GetInvalidFileNameChars())>=0)return null;
            return rec;
        }
        catch(Exception e) when(e is IOException or UnauthorizedAccessException or JsonException or ArgumentException){return null;}
    }
    internal bool WriteIdentity(Install install,bool onlyMissing=false)
    {
        if(install.Source=="steam"||install.Missing||!Format.Valid(install.Local.Id))return false;
        string? temporary=null;
        try
        {
            string path=install.Path;
            var root=Installer.ValidateRoot(Path.GetDirectoryName(path)!,Home);
            var file=IndexFile(path,install.Local.App);
            if(File.Exists(file))
            {
                if(onlyMissing)return true;
                if(ReadIdentity(file)==null)return false;
            }
            var signature=InspectFiles(path).Fingerprint;
            if(signature.Length==0)return false;
            var item=install.Local with { Image="",FileName="",Requires=null,Versions=null,Incompatible=false };
            var record=new PortableMod(1,Data.Games.GetValueOrDefault(item.App)?.Name??"Steam #"+item.App,Path.GetFileName(path),item,signature);
            var index=IndexFolder(root);
            Directory.CreateDirectory(index);
            if(!OrdinaryPath(index))return false;
            temporary=Path.Combine(index,Guid.NewGuid().ToString("N")+".tmp");
            using(var stream=new FileStream(temporary,FileMode.CreateNew,FileAccess.Write,FileShare.None))
                JsonSerializer.Serialize(stream,record,Format.Json);
            File.Move(temporary,file,true);
            return true;
        }
        catch(Exception e) when(e is IOException or UnauthorizedAccessException or ArgumentException or InvalidDataException){return false;}
        finally{if(temporary!=null)try{File.Delete(temporary);}catch(IOException){}catch(UnauthorizedAccessException){}}
    }
    internal void RecordExisting()
    {
        foreach(var m in Data.Mods.Values.Where(m=>m.Source=="managed"))WriteIdentity(m,true);
    }
    static Item? FromTransfer(FileSystemInfo f,string app)
    {
        var rec=ReadIdentity(IndexFile(f.FullName,app));
        if(rec==null||rec.Item.App!=app||!rec.Name.Equals(f.Name,StringComparison.OrdinalIgnoreCase))return null;
        try
        {
            if(InspectFiles(f.FullName).Fingerprint!=rec.Signature)return null;
            return rec.Item with {Image="",FileName="",Requires=null,Versions=null,Incompatible=false};
        }
        catch(Exception e) when(e is IOException or UnauthorizedAccessException){return null;}
    }
    internal int FindTransfers(string? selected=null)
    {
        try{return DiscoverTransfers(selected);}
        catch(Exception e)when(selected==null&&e is IOException or UnauthorizedAccessException or ArgumentException){return 0;}
    }
    int DiscoverTransfers(string? selected)
    {
        int found=0;
        var mods=selected??Path.Combine(Home,"Mods");
        if(!OrdinaryPath(mods))return 0;
        IEnumerable<string> roots=Directory.Exists(IndexFolder(mods))?[mods]:
            Directory.EnumerateDirectories(mods).Where(p=>Format.Valid(Path.GetFileName(p))&&OrdinaryPath(p)).Take(5000);
        foreach(string folder in roots)
        {
            var index=IndexFolder(folder);
            if(!OrdinaryPath(index))continue;
            var seen=new HashSet<string>();
            foreach(string file in Directory.EnumerateFiles(index,"*.json").Take(10000))
            {
                var rec=ReadIdentity(file);
                if(rec==null||seen.Contains(rec.Item.App))continue;
                string app=rec.Item.App;
                var path=Path.Combine(folder,rec.Name);
                if(!Format.Same(file,IndexFile(path,app))||!File.Exists(path)&&!Directory.Exists(path))continue;
                if(selected==null&&Path.GetFileName(folder)!=app)continue;
                FileSystemInfo entry=Directory.Exists(path)?new DirectoryInfo(path):new FileInfo(path);
                if(!Plain(entry)||FromTransfer(entry,app)==null)continue;
                seen.Add(app);
                Data.Games.TryAdd(app,new Game(app,rec.Game));
                var current=Data.Games[app];
                if(selected!=null)
                {
                    Data.Hidden.Remove(app);
                    // Import a secondary folder without silently replacing an existing destination.
                    if(current.Folder==""&&!Directory.Exists(Root(current)))
                        Data.Games[app]=current with {Folder=folder};
                    Scan(current with {Folder=folder});
                }
                found++;
                if(selected==null)break;
            }
        }
        return found;
    }
}
