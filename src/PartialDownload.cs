using System.Security.Cryptography;
using System.Text.RegularExpressions;

namespace ModHarbor;

// A chunk is reusable only for this game, item, manifest and chunk ID. A partial write
// never replaces a finished chunk. The assembled file is checked against Steam's hash.
internal sealed class PartialDownload
{
    readonly string dir;
    internal PartialDownload(string home,Item item)
    {
        dir=Path.Combine(home,"Partial",Format.Id(item.App),Format.Id(item.Id),Format.Id(item.Manifest));
    }
    static bool SafePath(string path)
    {
        for(DirectoryInfo? p=new(path);p!=null;p=p.Parent)
            if(p.LinkTarget!=null||p.Exists&&p.Attributes.HasFlag(FileAttributes.ReparsePoint))return false;
        return true;
    }
    string FileName(byte[] id)
    {
        if(id.Length!=20||!SafePath(dir))throw new InvalidDataException("بيانات الملف غير متسقة.");
        return Path.Combine(dir,Convert.ToHexString(id)+".part");
    }
    internal bool HasData=>SafePath(dir)&&Directory.Exists(dir)&&Directory.EnumerateFiles(dir,"*.part").Any();
    internal async ValueTask<bool> Read(byte[] id,byte[] data,CancellationToken token)
    {
        string path=FileName(id);
        try
        {
            var f=new FileInfo(path);
            if(!f.Exists||f.LinkTarget!=null||f.Length!=data.Length+32L)return false;
            await using var stream=new FileStream(path,FileMode.Open,FileAccess.Read,FileShare.Read,65536,true);
            var expected=new byte[32];
            await stream.ReadExactlyAsync(expected,token);
            await stream.ReadExactlyAsync(data,token);
            return SHA256.HashData(data).AsSpan().SequenceEqual(expected);
        }
        catch(IOException){return false;}
    }
    internal async ValueTask Store(byte[] id,byte[] data,CancellationToken token)
    {
        string path=FileName(id);
        Directory.CreateDirectory(dir);
        var temp=Path.Combine(dir,Guid.NewGuid().ToString("N")+".tmp");
        try
        {
            await using(var stream=new FileStream(temp,FileMode.CreateNew,FileAccess.Write,FileShare.None,65536,true))
            {
                await stream.WriteAsync(SHA256.HashData(data),token);
                await stream.WriteAsync(data,token);
                await stream.FlushAsync(token);
            }
            File.Move(temp,path,true);
        }
        finally{if(File.Exists(temp))File.Delete(temp);}
    }
    internal void Clear()
    {
        try
        {
            if(!SafePath(dir)||!Directory.Exists(dir))return;
            foreach(var file in new DirectoryInfo(dir).EnumerateFiles())
                if(file.LinkTarget==null&&Regex.IsMatch(file.Name,@"^(?:[0-9A-F]{40}\.part|[0-9a-f]{32}\.tmp)$"))file.Delete();
            if(!Directory.EnumerateFileSystemEntries(dir).Any())Directory.Delete(dir);
        }
        catch(Exception ex)when(ex is UnauthorizedAccessException or IOException){}
    }
}

internal partial class HarborForm
{
    bool pauseCurrent;
    TaskCompletionSource? reconnect;
    int retrySeconds;
    PartialDownload? Cache(Item item)=>Format.Valid(item.Manifest)?new PartialDownload(lib.Home,item):null;
    internal static bool NetworkFailure(Exception e)=>e switch
    {
        SteamKit2.SteamKitWebRequestException web=>(int)web.StatusCode is 0 or 408 or 429 or >=500,
        HttpRequestException http=>http.StatusCode==null||(int)http.StatusCode is 408 or 429 or >=500,
        TimeoutException or System.Net.Sockets.SocketException or OperationCanceledException=>true,
        _=>e.InnerException!=null&&NetworkFailure(e.InnerException)
    };
    async Task InstallWithRetries(Job job,IProgress<string> report,CancellationToken token)
    {
        int attempt=0;
        while(true)
        {
            token.ThrowIfCancellationRequested();
            try
            {
                await InstallJob(job,report,token);
                if(attempt>0)Notice(109);
                return;
            }
            catch(Exception ex)when(!token.IsCancellationRequested&&(!job.Account||Signed)&&
                (NetworkFailure(ex)||!System.Net.NetworkInformation.NetworkInterface.GetIsNetworkAvailable()))
            {
                if(attempt==0)Notice(100);
                if(transfer!=null)transfer=transfer with {BytesPerSecond=0,Seconds=null};
                reconnect=new(TaskCreationOptions.RunContinuationsAsynchronously);
                var delay=Math.Min(60,3<<Math.Min(5,attempt++));
                try
                {
                    phase=Word(100);retrySeconds=delay;State();
                    while(retrySeconds>0&&!reconnect.Task.IsCompleted)
                    {
                        await Task.WhenAny(reconnect.Task,Task.Delay(1000,token));
                        token.ThrowIfCancellationRequested();
                        retrySeconds--;Send(new{retrySeconds});
                    }
                }
                finally{reconnect=null;retrySeconds=0;}
                phase=Word(101);State();
            }
        }
    }
}
