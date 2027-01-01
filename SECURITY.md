# ModHarbor · Security and privacy

The external mods preview uses a separate profile in `%LOCALAPPDATA%\ModHarbor-External-Preview`. Download requests go to the selected provider over HTTPS without Steam credentials. The recent ZIP picker scans only the local Downloads folder on request. It does not upload file names. The preview records up to 100 local installation summaries, which can be cleared. Undo uses in-memory SHA-256 receipts and stops if files changed. Check package contents, publisher and game compatibility before installing. Archives are not malware-scanned or sandboxed by ModHarbor.

Nexus Mods, ModDB and CurseForge each use a separate WebView2 profile under `Providers`. Each window shows the host in its title. The provider window has no ModHarbor command bridge or script injection. The site may store cookies and receive information from your browser. Check the host before signing in, sign out on shared machines and do not share private download URLs. A download uses temporary storage before size and archive checks finish. Accepting a download does not approve installation. WebView2 or the site may decline an embedded sign-in.

Steam QR sign-in is optional. Confirm only requests you started, check the device in Steam Guard and never share a QR image. ModHarbor keeps the session in memory. Local lists, subscriptions and paths remain readable by your Windows account after sign-out.

Run the app as an ordinary user. The optional elevated scanner is a separate process. Review proposed destinations and matches before approving. File digests detect transfer errors and cannot prove a mod is safe. Get releases from this repository and check the published SHA-256. Builds are unsigned. Avoid posting private paths or sign-in data in bug reports.

## الأمان والخصوصية

تستخدم تجربة المودات الخارجية ملف إعدادات منفصلًا. لا تُرسل بيانات Steam إلى موفري الحزم. تُقرأ أسماء ملفات ZIP الحديثة محليًا عند الطلب. يمكنك مسح آخر 100 عملية تثبيت من سجل المصادر الخارجية. يعتمد التراجع على بصمات محفوظة في الذاكرة خلال الجلسة. لا يفحص البرنامج المودات بمضاد فيروسات. راجع الناشر والحزمة قبل الموافقة.

تُفتح مواقع Nexus Mods وModDB وCurseForge في نوافذ مستقلة لكل منها ملف WebView2 منفصل داخل مجلد Providers. راجع النطاق الذي يظهر في العنوان قبل تسجيل الدخول. لا تملك صفحات المواقع قناة لتنفيذ أوامر ModHarbor. قد يحفظ الموقع ملفات تعريف الارتباط. سجّل الخروج على الأجهزة المشتركة ولا تشارك روابط التنزيل الخاصة. تُحفظ الملفات مؤقتًا قبل إتمام فحص الحجم وبنية الحزمة. يتطلب التثبيت موافقة مستقلة.

## جلسة Steam

تسجيل الدخول اختياري. ينشئ التطبيق طلب مصادقة مؤقتًا عبر مكتبة `steamwire` ويولّد صورة QR محليًا. لا يطلب كلمة مرور ولا يكتب رمز الجلسة في مكتبة المودات. راجع الجهاز والموقع في Steam Guard وارفض أي طلب لم تبدأه. لا تشارك الرمز أو صورته. تسجيل الخروج يقطع جلسة التطبيق. يحتفظ الملف المحلي بقائمة الاشتراكات الأخيرة والقوائم التي حفظتها يدويًا.

## حدود الفحص

تعمل واجهة البرنامج بحساب المستخدم العادي. يطلب خيار المسؤول من Windows تشغيل نسخة من الملف التنفيذي للفحص فقط. يستقبل العامل معرّف قناة عشوائيًا. يحدد الأقراص الثابتة محليًا ويتجنب نقاط إعادة التحليل والمجلدات المستبعدة. يقرأ أسماء الملفات ومعرّفات الألعاب القصيرة ويكتب نتائج الفحص في قناة محلية. يتحقق التطبيق من هوية عملية العامل. لا يلزم تشغيل واجهة البرنامج بأكملها كمسؤول. استخدم حزمة موثوقة في مجلد لا يستطيع الآخرون تعديل ملفاته.

## الملفات المحلية

يحفظ البرنامج المكتبة ومسارات الألعاب والسجل والاشتراكات في `%LOCALAPPDATA%\ModHarbor-Rust`. يمكن لمن يملك وصولًا إلى حساب Windows قراءة هذه البيانات. يحتفظ `Partial` بأجزاء التنزيل لاستئنافها. تهيئة البيانات تستهدف ملفات البرنامج المؤقتة والإعدادات والسجل، وتبقى المودات ونسخها الاحتياطية وفهارس النقل في مكانها. قد يحتفظ Windows ببعض ملفات المتصفح المقفلة.

يُراجع التطبيق أسماء الملفات وحجمها وبصمات الأجزاء والملفات من بيان Steam. لا يضمن هذا الفحص خلو المود من البرمجيات الضارة. لا يشغّل المدير ملفات المود. راجع المصدر، خصوصًا للمودات التي تحوي تعليمات برمجية. يجب أن توافق على الربط المقترح للمودات المجهولة. لا تمنح سجلات النقل وحدها صلاحية استبدال الملفات.

## اقتراح الربط

يقرأ الفحص ملفات الوصف والصور داخل مجلد المود. تتم مقارنة الملفات وأحجامها وعينات محتواها على الجهاز. عند فحص التحديثات أو طلب البحث يدويًا، قد يُرسل اسم المود أو معرّفه إلى Steam، وقد يأتي الاسم من اسم مجلد المود نفسه إن غاب العنوان. لا تُرفع الصور المحلية أو عينات الملفات. لتجنّب هذا البحث استخدم الوضع المحلي. تبقى الاقتراحات قيد المراجعة حتى تؤكد الربط.

يعرض التطبيق السجلات المفقودة منفصلة عن المثبّتة. الإزالة من المكتبة لا تحذف ملفات المودات أو اشتراكات Steam أو السجل. يحفظ البرنامج حالة الإخفاء للعناصر التي لا تزال ملفاتها موجودة حتى تختار إظهارها.

## الشبكة

قد يتصل البرنامج بخدمات Steam وGitHub وصور Workshop وفق الإعدادات. الوضع المحلي يوقف بدء طلبات جديدة. قد يكتمل طلب كان قيد التنفيذ قبل التبديل. تعتمد التحديثات على بصمة الأصل المنشورة مع إصدار GitHub، ولا يُشغّل التحديث تلقائيًا. ملفات الإصدار غير موقعة. لا يوجد ضمان بانعدام الثغرات.

عند الإبلاغ عن خلل، لا ترفق رمز تسجيل الدخول أو مكتبتك الكاملة أو أسماء المجلدات الشخصية.
