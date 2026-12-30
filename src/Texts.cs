using System.Text;
using System.Text.Json;
using System.Text.RegularExpressions;

namespace ModHarbor;

internal static class Texts
{
    static readonly Regex Phrases=new(@"[\u0621-\u064a](?:[\u0621-\u065f\u0670-\u06ff،؛؟…«»0-9 ]|(?:SteamCMD|Steam Guard|Steam Workshop|Steam App ID|Steam|GitHub CLI|GitHub|Workshop|ModHarbor|WebView2|QR|ID|RimWorld)|(?:\. (?=[\u0621-\u064a])))*(?:[\u0621-\u065f\u0670-\u06ff،؛؟…»0-9]|SteamCMD|Steam Guard|Steam Workshop|Steam App ID|Steam|GitHub CLI|GitHub|Workshop|ModHarbor|WebView2|QR|ID|RimWorld)",RegexOptions.Compiled);
    internal static readonly Dictionary<string,string> Languages =new()
    {
        ["ar"]="العربية",["en"]="English",["ru"]="Русский",["tr"]="Türkçe",["de"]="Deutsch",
        ["fr"]="Français",["es"]="Español",["pt"]="Português",["it"]="Italiano",["zh"]="简体中文",
        ["ja"]="日本語",["ko"]="한국어",["hi"]="हिन्दी",["id"]="Bahasa Indonesia",["vi"]="Tiếng Việt",
        ["pl"]="Polski",["nl"]="Nederlands",["uk"]="Українська",["fa"]="فارسی",["th"]="ไทย",
        ["bn"]="বাংলা",["he"]="עברית",["ur"]="اردو",["sv"]="Svenska",["cs"]="Čeština",["ro"]="Română",
        ["el"]="Ελληνικά",["hu"]="Magyar",["da"]="Dansk",["fi"]="Suomi",["no"]="Norsk",["ms"]="Bahasa Melayu"
    };
    internal static string DeviceLanguage(string locale)
    {
        string lang=locale.Split('-','_')[0].ToLowerInvariant();
        lang=lang switch {"nb" or "nn"=>"no","iw"=>"he","in"=>"id",_=>lang};
        return Languages.ContainsKey(lang)?lang:"en";
    }
    static readonly Lazy<Dictionary<string,Dictionary<string,string>>> Translations=new(()=>
    {
        using var stream=typeof(Texts).Assembly.GetManifestResourceStream("ModHarbor.ui.languages.json");
        return stream==null?new():JsonSerializer.Deserialize<Dictionary<string,Dictionary<string,string>>>(stream)!;
    });
    static string Resolve(string key,string lang) =>
        Translations.Value.GetValueOrDefault(lang)?.GetValueOrDefault(key)??
        Translations.Value.GetValueOrDefault("en")?.GetValueOrDefault(key)??key;
    static string Arabic(string text)=>text.Replace("Mod<span>Harbor","مود <span>هاربور")
        .Replace("ModHarbor","مود هاربور").Replace("GitHub CLI","أداة غيت هب").Replace("GitHub","غيت هب")
        .Replace("Steam Guard","حارس ستيم").Replace("Steam Workshop","ورشة ستيم").Replace("Steam App ID","رقم اللعبة في ستيم")
        .Replace("SteamCMD","أداة ستيم").Replace("Steam","ستيم").Replace("Workshop #","الورشة #")
        .Replace("RimWorld","ريم وورلد").Replace("WebView2","مكوّن عرض الويب").Replace("QR","الاستجابة السريعة")
        .Replace("Language","اللغة");
    public static string Translate(string text,string lang)=>lang=="ar"?Arabic(text):Phrases.Replace(text,m=>Resolve(m.Value,lang));
    public static Stream Render(Stream raw,string name,string language)
    {
        if(!Languages.ContainsKey(language))language="ar";
        using var reader=new StreamReader(raw);
        string src=reader.ReadToEnd();
        if(name=="index.html")
        {
            var dir=language is "ar" or "he" or "fa" or "ur"?"rtl":"ltr";
            src=src.Replace("lang=\"ar\" dir=\"rtl\"",$"lang=\"{language}\" dir=\"{dir}\"");
        }
        else if(language!="ar")
        {
            // Translate only static UI phrases, before Steam metadata or user input reaches the view.
            src=Phrases.Replace(src,m=>JsonEncodedText.Encode(Resolve(m.Value,language)).ToString().Replace("$","\\u0024"));
            src=src.Replace("ar-EG-u-nu-latn",language);
        }
        else src=Arabic(src);
        return new MemoryStream(Encoding.UTF8.GetBytes(src));
    }
}
