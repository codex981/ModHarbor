# ModHarbor · 2.1.0 alpha 2

**External mods preview** · [Setup, sources and limitations](release/v2.1.0-alpha.2.md) · Build this branch with `.\release\Build-Rust.ps1 -SmokeTest`. The downloads below are for the stable version.

**تجربة المودات الخارجية** · [التثبيت والمصادر والقيود](release/v2.1.0-alpha.2.md) · روابط التنزيل أدناه تخص النسخة المستقرة.

Search Steam from Workshop or External mods without installing a game. Save supported downloads for later. Try the Hollow Knight and Silksong catalogs, or open a provider page in a dedicated window. See [Nexus download requirements](https://github.com/Nexus-Mods/node-nexus-api/blob/master/docs/classes/_nexus_.nexus.md) and [CurseForge distribution preferences](https://support.curseforge.com/support/solutions/articles/9000207877).

ابحث عن لعبة في Steam من صفحة Workshop أو المودات الخارجية قبل تثبيتها. احفظ الحزم للوقت المناسب، وتصفّح فهرسي Hollow Knight وSilksong أو افتح صفحة المود في نافذة الموقع.

## ModHarbor · Stable

[Download for Windows x64](https://github.com/codex981/ModHarbor/releases/download/v2.0.1/ModHarbor-2.0.1-win-x64.exe) · [ZIP and SHA-256](https://github.com/codex981/ModHarbor/releases/tag/v2.0.1) · [Changelog](CHANGELOG.md) · [Security](SECURITY.md)

[English](LANGUAGES.md#en) · [العربية](LANGUAGES.md#ar) · [Русский](LANGUAGES.md#ru) · [Türkçe](LANGUAGES.md#tr) · [Deutsch](LANGUAGES.md#de) · [Français](LANGUAGES.md#fr) · [Español](LANGUAGES.md#es) · [Português](LANGUAGES.md#pt) · [Italiano](LANGUAGES.md#it) · [简体中文](LANGUAGES.md#zh) · [日本語](LANGUAGES.md#ja) · [한국어](LANGUAGES.md#ko) · [हिन्दी](LANGUAGES.md#hi) · [Bahasa Indonesia](LANGUAGES.md#id) · [Tiếng Việt](LANGUAGES.md#vi) · [Polski](LANGUAGES.md#pl) · [Nederlands](LANGUAGES.md#nl) · [Українська](LANGUAGES.md#uk) · [فارسی](LANGUAGES.md#fa) · [ไทย](LANGUAGES.md#th) · [বাংলা](LANGUAGES.md#bn) · [עברית](LANGUAGES.md#he) · [اردو](LANGUAGES.md#ur) · [Svenska](LANGUAGES.md#sv) · [Čeština](LANGUAGES.md#cs) · [Română](LANGUAGES.md#ro) · [Ελληνικά](LANGUAGES.md#el) · [Magyar](LANGUAGES.md#hu) · [Dansk](LANGUAGES.md#da) · [Suomi](LANGUAGES.md#fi) · [Norsk](LANGUAGES.md#no) · [Bahasa Melayu](LANGUAGES.md#ms)

## English

ModHarbor is a Windows mod manager written in Rust. Browse Steam Workshop, inspect a collection, download a selection, and keep a local library for each game. The interface follows your Windows language on first launch. Change it any time in Settings.

1. Run the standalone EXE. For the ZIP, extract the entire folder and keep the loader DLL beside `ModHarbor.exe`. The interface uses [Microsoft WebView2](https://developer.microsoft.com/microsoft-edge/webview2/). These builds are unsigned.
2. Choose your colors, game discovery, update checks, notifications and folder reminders. You can use the library offline. Game discovery reads registered Steam libraries, including Workshop folders on other drives.
3. Choose a game or add it by name or Steam ID. Steam keeps control of its Workshop files. For a separate copy, confirm the destination in the download preview. Selecting a recognized RimWorld installation suggests its `Mods` folder.
4. Paste IDs or links, review requirements and queue the items. Verified chunks can be reused after interruption. Steam decides which items and older versions are available to guests. Sign in by QR only if needed. Verify the request in Steam Guard and never share your QR code.
5. Check the library for updates, missing files and local matches. Approve matches before linking. Removing entries from the library keeps files and subscriptions. Share a selection as text or save a list to browse offline.

**Upgrading** · The Rust releases share `%LOCALAPPDATA%\ModHarbor-Rust`. The separate 1.x profile is not automatically imported. Select your existing mod folder to scan it again. ModHarbor uses [steamwire](https://github.com/ZoniBoy00/steamwire) without a SteamCMD fallback.

**Building on Windows** · Use stable Rust, the Windows SDK and MSVC, or GNU Rust with LLVM-MinGW. Run `.\release\Build-Rust.ps1 -SmokeTest` for the local test suite and packaging. Output goes to `dist`.

## العربية

[تنزيل النسخة المستقرة](https://github.com/codex981/ModHarbor/releases/download/v2.0.1/ModHarbor-2.0.1-win-x64.exe) · [دليل الإصدار](release/v2.0.1.md)

يدير ModHarbor مكتبة مودات لكل لعبة. يمكنك تصفح Steam Workshop ومراجعة متطلبات المودات وتنزيل مجموعة منها وحفظ قوائمك للاستخدام دون اتصال. يبدأ بلغة Windows ويمكنك تغييرها من الإعدادات.

شغّل ملف EXE مباشرة. يستخرج البرنامج ملفاته في مجلد مؤقت ويحاول تنظيفه عند الخروج.

إذا اخترت ملف ZIP ففك ضغط الحزمة كاملة ثم شغّل `ModHarbor.exe`. أبقِ `WebView2Loader.dll` بجواره في حزمة GNU. يلزم [WebView2 Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) من Microsoft. الحزمة غير موقعة رقميًا ولا تحتاج إلى تثبيت ‎.NET.

- تظهر شاشة البداية مرة واحدة في ملف مستخدم جديد. اختر الخلفية ولون التمييز بشكل مستقل وفعّل أو عطّل الإشعارات وتذكير المجلد كلًا على حدة، ثم راجع اكتشاف الألعاب وفحص تحديثات المودات وتنبيهات التوافق واضغط «موافق».
- تستخدم نسخة Rust `%LOCALAPPDATA%\ModHarbor-Rust` للإعدادات والسجل والقوائم والمؤقتات. يبقى ملف مستخدم 1.4.0 منفصلًا. لا تستورد نسخة Rust إعداداته تلقائيًا. لإعادة التعرف على مودات سابقة يمكنك اختيار مجلدها أو استيراد مجلد يحوي سجلات النقل.
- افتح مجلد Workshop من بطاقة اللعبة أو مكتبتها. تظهر المجلدات الموجودة فعليًا في مكتبات Steam المسجلة. يحتفظ البرنامج بوجهة تثبيت مستقلة لنسخ المودات التي يديرها. إذا لم توجد وجهة بعد، توضح معاينة التنزيل مكان الإنشاء عند التثبيت.
- لتعديل المجلد اختر اللعبة ثم مجلد التثبيت. يُقترح مجلد `Mods` عند التعرف على مجلد RimWorld. راجع الوجهة قبل اعتماد النقل. النقل المباشر يعمل على وحدة التخزين نفسها. لن يكتب المدير في مجلد Steam Workshop.
- من الإعدادات تستطيع تشغيل الفحص العميق العادي أو طلب صلاحيات المسؤول لعامل منفصل. تُجمع النتائج التي تخص اللعبة نفسها وتُعرض مساراتها للاختيار. قد تحتاج النتائج غير المؤكدة إلى تحديد اللعبة يدويًا.
- يمكنك تصفح Workshop والبحث عن لعبة ومراجعة المتطلبات ومشاركة الأرقام أو الروابط واستيرادها. يدعم التنزيل المباشر حساب الضيف أو جلسة QR عند الحاجة، والاحتفاظ بالأجزاء التي اجتازت التحقق والاستئناف. قد يمنع Steam تنزيل ملفات أو إصدارات معينة.
- تحتفظ المكتبة بالنسخ السابقة للمودات التي يديرها البرنامج، ويدعم سجل الإصدارات تنزيل الملفات التي ما زال Steam يتيحها. تنبيهات التوافق تعتمد على بيانات الناشر. وضع العمل المحلي يمنع بدء اتصالات جديدة ويتيح تصفح القوائم المحفوظة.

## بناء المشروع

يلزم Rust مستقر وWindows x64. الخيار المعتاد هو أداة MSVC مع Windows SDK. يمكن أيضًا استخدام Rust GNU مع LLVM-MinGW ومجلد أدوات دون فراغات في المسار.

```powershell
.\release\Build-Rust.ps1 -SmokeTest
# GNU + LLVM-MinGW
.\release\Build-Rust.ps1 -LlvmBin C:\llvm-mingw\bin -SmokeTest
```

ينتج السكربت ملف تشغيل مستقلًا وملفًا مضغوطًا داخل `dist` مع تراخيص التبعيات. لا ينشر أي إصدار. تشمل الاختبارات المحلية بيانات وهمية ومجلدات مؤقتة وقناة التواصل مع عامل الفحص دون رفع الصلاحيات. اختبارات Steam الحية منفصلة وتتطلب الإنترنت. لا تُستخدم بيانات الدخول المحلية.

تستخدم النسخة اتصال Steam المباشر عبر steamwire دون مسار SteamCMD احتياطي.

[تفاصيل الأمان والبيانات](SECURITY.md) · [سجل التغييرات](CHANGELOG.md)
