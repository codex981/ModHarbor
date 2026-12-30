using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;
using System.Xml;
using System.Xml.Linq;

namespace ModHarbor;

internal partial class Library
{
    static readonly HashSet<string> Packages = new(StringComparer.OrdinalIgnoreCase)
    {
        ".pak",".zip",".rar",".7z",".scs",".tmod",".gma",".vpk",".bsp",".package",".ts4script",".sims3pack",
        ".jar",".bsa",".ba2",".esp",".esl",".esm",".rpf",".asi",".mod",".mcpack",".mcaddon",".archive",
        ".bundle",".wad",".pk3",".pbo",".vmod",".fbmod",".dll",".lua",".smod",".utoc",".map"
    };
    static readonly string[] Metadata = ["manifest.json","modinfo.json","mod.json","project.json","info.json",
        "metadata.json","About/About.xml","ModInfo.xml","mod.xml","descriptor.mod","mod.info","mod.ini","modinfo.ini"];
    static bool Plain(FileSystemInfo f) => f.Exists && (f.Attributes & (FileAttributes.ReparsePoint|FileAttributes.System|FileAttributes.Hidden))==0;
    static bool OrdinaryPath(string path)
    {
        for(DirectoryInfo? dir=new(path);dir!=null;dir=dir.Parent)
            if(!dir.Exists || dir.Attributes.HasFlag(FileAttributes.ReparsePoint))return false;
        return true;
    }
    void DetectModFolders(string apps,string install,string id)
    {
        if(install.Length==0 || install is "." or ".." || install.IndexOfAny(Path.GetInvalidFileNameChars())>=0)return;
        var game=Path.Combine(apps,"common",install);
        if(Data.SetupDone&&Data.FindGames)InspectGame(game);
        foreach(var suffix in new[]{"Mods","Mod","BepInEx/plugins","Content/Paks/~mods","addons","Custom/Mods"})
        {
            var root=Path.GetFullPath(Path.Combine(game,suffix));
            if(!Directory.Exists(root))continue;
            if(!AutoFolders.TryGetValue(id,out var roots))AutoFolders[id]=roots=new(StringComparer.OrdinalIgnoreCase);
            roots.Add(root);
        }
    }
    internal int ScanAll()
    {
        int count=0;
        foreach(var game in Data.Games.Values.Where(x=>!Data.Hidden.Contains(x.Id)))
            count+=Scan(game);
        return count;
    }
    internal int Scan(Game g)
    {
        var roots=new HashSet<string>(StringComparer.OrdinalIgnoreCase){Root(g)};
        if(AutoFolders.TryGetValue(g.Id,out var extra))roots.UnionWith(extra);
        var existing=Data.Mods.Values.Where(x=>x.Local.App==g.Id).GroupBy(x=>x.Path,StringComparer.OrdinalIgnoreCase)
            .ToDictionary(x=>x.Key,x=>x.First(),StringComparer.OrdinalIgnoreCase);
        int added=0;
        foreach(string root in roots)
        {
            try
            {
                if(!Directory.Exists(root)||!OrdinaryPath(root)||Format.Same(root,Home)||
                   Format.Same(root,Path.GetPathRoot(root)!))continue;
                var top=new DirectoryInfo(root);
                var files=top.GetFileSystemInfos();
                // Treat a selected single mod folder as one item if it has its own manifest.
                bool single=Metadata.Any(x=>File.Exists(Path.Combine(root,x)));
                IEnumerable<FileSystemInfo> candidates=single?[top]:files;
                foreach(var f in candidates)
                {
                    try
                    {
                        if(f.Name.StartsWith('.')||!Plain(f)||f.Name.Equals("desktop.ini",StringComparison.OrdinalIgnoreCase))continue;
                        if(f is DirectoryInfo d)
                        {
                            if(!Format.Valid(d.Name) && !d.EnumerateFileSystemInfos().Any())continue;
                        }
                        else if(!Packages.Contains(f.Extension))continue;
                        if(existing.TryGetValue(f.FullName,out var prior)&&prior.Source!="manual")continue;
                        var item=Describe(f,g.Id);
                        var portable=prior==null?FromTransfer(f,g.Id):null;
                        if(portable!=null&&(!Format.Valid(item.Id)||item.Id==portable.Id))
                            item=portable;
                        else if(prior!=null&&Format.Valid(prior.Local.Id)&&(!Format.Valid(item.Id)||prior.Local.Id==item.Id))
                            item=prior.Local with { Version=item.Version.Length==0?prior.Local.Version:item.Version };
                        if(Data.Mods.TryGetValue(item.Id,out var other)&&!Format.Same(other.Path,f.FullName)&&(!other.Missing||other.Local.App!=g.Id))
                            item=item with {Id=LocalId(g.Id,f.FullName)};
                        if(prior!=null && prior.Local.Id!=item.Id)
                        {
                            if(Format.Valid(prior.Local.Id)&&!Format.Valid(item.Id))item=item with {Id=prior.Local.Id};
                            else Data.Mods.Remove(prior.Local.Id);
                        }
                        if(prior!=null&&item.Title.StartsWith("Workshop #",StringComparison.Ordinal))
                            item=item with {Title=prior.Local.Title,Image=prior.Local.Image};
                        var entry=new Install(item,f.FullName,"manual",prior?.Added??Format.Now,
                            prior?.Local.Id==item.Id?prior.Online:null,prior?.Checked??0,prior?.Unavailable??false);
                        Data.Mods[item.Id]=entry;
                        existing[f.FullName]=entry;
                        if(prior==null)added++;
                    }
                    catch(Exception ex) when(ex is IOException or UnauthorizedAccessException or ArgumentException){ }
                }
            }
            catch(Exception ex) when(ex is IOException or UnauthorizedAccessException or ArgumentException){ }
        }
        return added;
    }
    static string LocalId(string app,string path) =>
        "local-"+Convert.ToHexString(SHA256.HashData(Encoding.UTF8.GetBytes(app+"|"+path.ToUpperInvariant())))[..24];
    static string? ReadSmall(string path)
    {
        var f=new FileInfo(path);
        if(!f.Exists||!Plain(f)||f.Length is 0 or >524288||!OrdinaryPath(f.DirectoryName!))return null;
        return File.ReadAllText(path);
    }
    static Item Describe(FileSystemInfo f,string app)
    {
        string fileName=f is FileInfo?Path.GetFileNameWithoutExtension(f.Name):f.Name;
        string id=Format.Valid(fileName)?fileName:"", title="", version="";
        void FieldValue(string name,string? value)
        {
            value=value?.Trim().Trim('"');
            if(string.IsNullOrWhiteSpace(value)||value.Length>240)return;
            switch(name.Replace("_","").Replace("-","").ToLowerInvariant())
            {
                case "name":case "title":case "displayname":case "modname":
                    if(title.Length==0)title=value;break;
                case "version":case "modversion":case "versionnumber":
                    if(version.Length==0)version=value;break;
                case "publishedfileid":case "workshopid":case "steamworkshopid":case "remotefileid":case "steamidworkshop":
                    if(Format.Valid(value))id=value;break;
            }
        }
        if(f is DirectoryInfo)
        {
            foreach(var file in new[]{"About/PublishedFileId.txt","PublishedFileId.txt","WorkshopId.txt"})
                FieldValue("workshopid",ReadSmall(Path.Combine(f.FullName,file)));
        }
        foreach(var name in f is DirectoryInfo?Metadata:f.Extension.Equals(".mod",StringComparison.OrdinalIgnoreCase)?new[]{f.Name}:Array.Empty<string>())
        {
            string path=f is DirectoryInfo?Path.Combine(f.FullName,name):f.FullName;
            string? raw=ReadSmall(path);
            if(raw==null)continue;
            try
            {
                if(name.EndsWith(".json",StringComparison.OrdinalIgnoreCase))
                {
                    using var doc=JsonDocument.Parse(raw,new JsonDocumentOptions{AllowTrailingCommas=true,CommentHandling=JsonCommentHandling.Skip});
                    if(doc.RootElement.ValueKind==JsonValueKind.Object)
                        foreach(var field in doc.RootElement.EnumerateObject())
                            if(field.Value.ValueKind is JsonValueKind.String or JsonValueKind.Number)FieldValue(field.Name,field.Value.ToString());
                }
                else if(name.EndsWith(".xml",StringComparison.OrdinalIgnoreCase))
                {
                    using var reader=XmlReader.Create(new StringReader(raw),new XmlReaderSettings{DtdProcessing=DtdProcessing.Prohibit,XmlResolver=null});
                    foreach(var e in XDocument.Load(reader).Descendants().Take(100))
                        if(!e.HasElements)FieldValue(e.Name.LocalName,e.Attribute("value")?.Value??e.Value);
                }
                else
                {
                    foreach(Match m in Regex.Matches(raw,@"(?m)^[ \t]*([\w\-]+)[ \t]*=[ \t]*""?([^""\r\n]+)"))
                        FieldValue(m.Groups[1].Value,m.Groups[2].Value);
                }
            }
            catch(Exception ex) when(ex is JsonException or XmlException){ }
        }
        if(title.Length==0)title=Format.Valid(fileName)?"Workshop #"+fileName:fileName;
        return new(id.Length>0?id:LocalId(app,f.FullName),app,title,Size:f is FileInfo fileInfo?fileInfo.Length:0,Version:version);
    }
}
