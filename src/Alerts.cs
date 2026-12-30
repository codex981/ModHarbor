using System.Text.Json;
namespace ModHarbor;

internal static class Labels
{
    static readonly Lazy<Dictionary<string,string[]>> Tables=new(()=>{
        using var stream=typeof(Labels).Assembly.GetManifestResourceStream("ModHarbor.ui.labels.json")!;
        return JsonSerializer.Deserialize<Dictionary<string,string[]>>(stream)!;
    });
    internal static string[] For(string language)=>Tables.Value.GetValueOrDefault(language)??Tables.Value["en"];
}
internal partial class HarborForm
{
    readonly List<object> alerts=[];
    NotifyIcon? notify;
    string? notifiedVersion;
    string Word(int index)=>Labels.For(Data.Language)[index];
    void SetPictures(string value)=>Data.Pictures=value is "small" or "off"?value:"full";
    void StopAlerts(){if(notify!=null){notify.Visible=false;notify.Dispose();notify=null;}}
    void Notice(int key,string detail="")
    {
        if(IsDisposed||closing||ResetRequested)return;
        var title=Word(key);
        alerts.Insert(0,new {title,detail,time=Format.Now});
        if(alerts.Count>40)alerts.RemoveAt(40);
        Send(new{notice=alerts[0],alerts});
        if(!Data.Alerts||!Visible||!ShowInTaskbar)return;
        try
        {
            if(notify==null)
            {
                notify=new NotifyIcon{Icon=Icon??SystemIcons.Application,Visible=true,Text=Text};
                notify.DoubleClick+=(_,_)=>{WindowState=FormWindowState.Normal;Activate();};
            }
            notify.ShowBalloonTip(5000,title,string.IsNullOrWhiteSpace(detail)?Text:detail[..Math.Min(160,detail.Length)],ToolTipIcon.Info);
        }
        catch(Exception ex)when(ex is InvalidOperationException or System.ComponentModel.Win32Exception or ArgumentException){}
    }
    void CheckNewVersion()
    {
        var latest=versions?.FirstOrDefault();
        if(latest is {Newer:true}&&notifiedVersion!=latest.Tag)
        {
            notifiedVersion=latest.Tag;Notice(106,latest.Tag);
        }
    }
    async Task CheckReleaseQuietly()
    {
        try
        {
            if(Data.Offline||!Data.Alerts||Data.AutoApp||IsDisposed)return;
            var found=await Releases.List();
            if(IsDisposed||Data.Offline||!Data.Alerts)return;
            versions=found;CheckNewVersion();Send(new {releaseList=versions});
        }
        catch(Exception e)when(e is HttpRequestException or IOException or OperationCanceledException or JsonException){}
    }
    async Task<object> Audit(string id)
    {
        if(id!=""&&!Data.Games.ContainsKey(id))throw new InvalidDataException();
        if(!Data.Offline)await Check(id);
        var installed=Data.Mods.Values.Where(m=>!m.Missing&&!Data.Hidden.Contains(m.Local.App)&&(id==""||m.Local.App==id)).ToArray();
        return installed.Select(m=>{
            var item=m.Online??m.Local;
            var game=Data.Games.GetValueOrDefault(item.App);
            var missing=lib.MissingDependencies(item).ToArray();
            return new{item,missing,warning=lib.Warn(item,true),unknown=m.Unavailable||!Format.Valid(m.Local.Id)||item.Requires==null||
                item.Versions is not {Length:>0}||string.IsNullOrEmpty(game?.GameVersion)};
        }).ToArray();
    }
}
