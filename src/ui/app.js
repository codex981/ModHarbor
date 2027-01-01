"use strict";
const $ = s=>document.querySelector(s);
const popup=$('dialog'), bridge=window.ipc, pending=new Map();
let libraryAll=false,seq=0, state, db, games, mods, current='home', app='', query='', status='', draft='', timer, latest, batch=[];
const html=s=>String(s??'').replace(/[&<>"']/g,x=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[x]));
function call(action,args={}) {
  return new Promise((resolve,reject)=>{
    pending.set(++seq,{resolve,reject});
    bridge.postMessage(JSON.stringify({seq,action,...args}));
  });
}
window.receive=m=>{
  if(m.smoke){smokeTest();return;}
  if(m.data) {
    state=m; db=m.data;
    applyColors();
    document.documentElement.classList.toggle('lite',db.lite);
    mods=Object.values(db.mods).filter(m=>!m.dismissed).sort((a,b)=>b.added-a.added||a.local.title.localeCompare(b.local.title));
    games=Object.values(db.games).filter(g=>!db.hidden.includes(g.id)).sort((a,b)=>a.name.localeCompare(b.name));
    render();
  } else if(m.notice){
    state.alerts=m.alerts;
    if($('#alertNumber'))$('#alertNumber').textContent=state.alerts.length;
    if(db.alerts)toast(m.notice.title+(m.notice.detail?' · '+m.notice.detail:''));
  } else if(m.scanTick){scanTick(m.scanTick);
  } else if(m.retrySeconds!==undefined){
    state.retrySeconds=m.retrySeconds;
    if($('#delay'))$('#delay').textContent=m.retrySeconds;
  } else if(m.transfer){state.transfer=m.transfer;if($('#meter'))$('#meter').innerHTML=meter();
  } else if(m.subscriptionProgress){
    syncCount=m.subscriptionProgress.received+' / '+m.subscriptionProgress.total;
    if($('#syncStatus'))$('#syncStatus').textContent=syncCount;
  } else if(m.subscriptionComplete!==undefined){syncError=false;selected.delete('account');toast('اكتملت مزامنة الاشتراكات · '+m.subscriptionComplete);
  } else if(m.subscriptionFailed){syncError=true;toast('تعذّرت المزامنة. احتُفظ بآخر قائمة مكتملة.',true);
  } else if(m.qr){
    if(loginPending && popup.open && $('#qr')){
      const img=document.createElement('img');img.alt='Steam Guard QR';img.src='data:image/png;base64,'+m.qr;$('#qr').replaceChildren(img);
    }
  } else if(m.releaseList){latest=m.releaseList;render();
  } else if(m.providerStatus){externalProviderStatus(m);
  } else if(m.externalProgress){externalProgress(m.externalProgress);
  } else if(m.progress) {
    state.phase=m.progress;
    if($('#phase')) $('#phase').textContent=m.progress;
  } else if(m.toast) toast(m.toast,m.failed);
  else {
    const handler=pending.get(m.seq);
    if(handler){pending.delete(m.seq);m.error?handler.reject(Error(m.error)):handler.resolve(m.result);}
  }
};
function toast(text,failed=false){
  if(!failed&&db?.alerts===false)return;
  const box=$('#toast');
  clearTimeout(timer);
  box.textContent=text;box.hidden=false;box.className=failed?'error':'';
  timer=setTimeout(()=>box.hidden=true,failed?7200:3600);
}
function error(e){
  const msg=e.message || String(e);
  if(!popup.open)return toast(msg,true);
  const target=$('dialog .error');if(target){target.textContent=msg;target.hidden=false;}
}
function icon(key,cls=''){return `<svg class="${cls}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${icons[key]||icons.package}</svg>`;}
function btn(action,label,symbol,cls='',id='',title=''){
  return `<button type="button" class="${cls} ${!label?'icon':''}" data-act="${action}" data-id="${html(id)}" aria-label="${html(title||label)}" title="${html(title||label)}">${symbol?icon(symbol):''}${html(label)}</button>`;
}
const option=(id,name,value)=>`<option value="${html(id)}" ${id===value?'selected':''}>${html(name)}</option>`;
const date=(t,time=false)=>t?new Date(t*1000).toLocaleString('ar-EG-u-nu-latn',{day:'numeric',month:'short',year:'numeric',...(time?{hour:'2-digit',minute:'2-digit'}:{})}):'غير معروف';
function size(n){if(!n)return '0';const i=Math.min(3,Math.floor(Math.log(n)/Math.log(1024)));return (n/1024**i).toFixed(i?1:0)+' '+(db.language==='ar'?['بايت','ك.ب','م.ب','غ.ب']:['B','KB','MB','GB'])[i];}
function thumb(m){
 const src=m.art&&db.mods[m.id]&&!db.mods[m.id].missing?'/thumb/'+encodeURIComponent(m.id):remoteImage(m.image,120);
 return `<span class="thumb">${icon('package')}${src?`<img alt="" loading="lazy" referrerpolicy="no-referrer" src="${html(src)}">`:''}</span>`;
}
document.addEventListener('error',e=>{if(e.target.tagName==='IMG')e.target.remove();},true);
function badge(label,cls='',symbol=''){return `<span class="badge ${cls}">${symbol?icon(symbol):''}${html(label)}</span>`;}
const nameOf=id=>db.games[id]?.name||browsedGames.get(id)?.name||(state.cloudVisible&&db.cloud?.games?.[id])||'Steam #'+id;
const root=id=>state.destinations[id]?.path||'';
const workshop=id=>state.workshops[id]||[];
function destination(id,child='',preview=false){
 const d=state.destinations[id];
 if(preview&&d&&!d.path)return '<small>'+words[4]+'</small>'+pathBox(d.planned);
 if(!d?.path&&usesWorkshop(id))return '';
 if(!d?.path)return `<small>${words[3]}</small>`;
 return (d.exists?'':`<small>${words[4]}</small>`)+pathBox(d.path+(child?'\\'+child:''));
}
function workshopPaths(id){
 return workshop(id).map((p,i)=>`<div class="sourcePath"><div class="between"><bdi>Steam Workshop</bdi>${btn('openSteam','فتح المجلد','folder-open','compact',id+':'+i)}</div>${pathBox(p)}</div>`).join('');
}
const pathBox=p=>`<div class="path">${html(p)}</div>`;
const gameMods=id=>mods.filter(m=>!m.missing&&!db.hidden.includes(m.local.app)&&(!id||m.local.app===id));
const updates=id=>gameMods(id).filter(m=>m.update&&!m.missing);
const pages={
  external:[words[15],'package'],shop:['تصفّح الورشة','globe'],subs:['اشتراكاتي','package-check'],home:['الرئيسية','house'],library:['مكتبة المودات','layers-3'],queue:['قائمة التنزيل','download'],history:['سجل التنزيلات','history'],
  releases:['تحديثات البرنامج','circle-arrow-up'],settings:['الإعدادات','settings']
};
function nav(id,count=0){
  const [name,symbol]=pages[id];
  return `<button class="${current===id?'active':''}" data-page="${id}" title="${name}">${icon(symbol)}<span>${name}</span>${count?`<i>${count}</i>`:''}</button>`;
}
function sidebar(){
  return `<div class="brand flex"><div class="mark">${icon('anchor')}</div><span>Mod<span>Harbor</span></span></div>
    <div class="navlabel">مساحة العمل</div><nav>${nav('home')}${nav('shop')}${nav('external')}${nav('library',gameMods('').length)}${nav('subs')}${nav('queue',db.queue.length)}${nav('history')}</nav>
    <div class="sidebottom"><button class="noticeBell compact flat" data-act="notices">${icon('inbox')}<span>${label(134)}</span><b id="alertNumber">${state.alerts.length||''}</b></button><div class="account">${accountButton()}</div><nav>${nav('releases',latest?.[0]?.newer?1:0)}${nav('settings')}</nav>
    <div class="version between"><span class="flex">${icon('globe')}مشروع عام</span><b dir="ltr">${html(state.version)}</b></div></div>`;
}
function header(actions='',title=''){
  return `<header class="between wrap"><h1>${html(title||pages[current][0])}</h1><div class="actions">${actions}</div></header>`;
}
function checkButton(id=''){
  if(db.offline)return btn('localMode','الوضع المحلي','hard-drive','compact secondary');
  return `<button data-act="check" data-id="${id}" ${state.checking?'disabled':''}>${icon('refresh-cw',state.checking?'spin':'')}${state.checking?'جارٍ الفحص…':'فحص التحديثات'}</button>`;
}
function empty(symbol,title,sub,action=''){
  return `<div class="empty">${icon(symbol)}<h3>${title}</h3><p>${sub}</p>${action}</div>`;
}
function usesWorkshop(id){
 return state.destinations[id]?.workshopManaged || workshop(id).length>0 ||
   mods.some(m=>m.source==='steam'&&!m.missing&&m.local.app===id);
}
function needsFolderWarning(id){
 const d=state.destinations[id];
 return !!d && db.folderWarnings && !d.exists && !usesWorkshop(id);
}
function folderAlert(id){
 const d=state.destinations[id],suggestion=state.suggested[id];
 if(!needsFolderWarning(id))return '';
 return `<section role="alert" class="folderAlert flex wrap">
  ${icon('folder-cog')}<div class="grow"><b>${d.chosen?'المجلد غير موجود.':words[12]}</b>
  ${suggestion?`<small>${label(82)}</small>${pathBox(suggestion)}`:''}</div>
  <div class="actions wrap">${suggestion?btn('suggest','اختيار','check','secondary compact',id):''}${btn('pick','اختيار مجلد','folder-open','primary compact',id)}</div></section>`;
}
function libraryNotes(id){
 const missing=missingRows(id).length;
 const hidden=Object.values(db.mods).filter(m=>m.dismissed&&(!id||id===m.local.app)&&!db.hidden.includes(m.local.app)).length;
 return (id?folderAlert(id):'')+(missing||hidden?`<div class="between wrap extraLine">
 <div class="actions wrap">${missing?btn('missingRows',(status==='missing'?label(130):'ملفات مفقودة')+' · '+(status==='missing'?gameMods(id).length:missing),'layers-3','compact secondary'):''}
 ${hidden?btn('restoreMods',words[11]+' · '+hidden,'archive-restore','compact',id):''}</div>
 ${missing?btn('removeMissing',words[8]+' · '+missing+' '+'ملفات مفقودة','trash-2','compact removeRecords'):''}</div>`:'');
}
function gameCard(g){
  const list=gameMods(g.id),n=updates(g.id).length;
  const cover=state.covers.includes(g.id)?'/cover/'+g.id:'https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/'+g.id+'/header.jpg';
  return `<article class="game" tabindex="0" data-act="game" data-id="${g.id}" aria-label="${html(g.name)}">
    <div class="cover">${icon(`gamepad-2`)}${(cover.startsWith(`/`)||remoteImage(cover))?`<img referrerpolicy="no-referrer" src="${cover}" loading="lazy" alt="">`:``}${btn("hideAsk","","x","removeGame",g.id,"إزالة من القائمة")}${n?badge(n+' تحديث','good','circle-arrow-up'):''}</div>
    <div class="gamebody between"><div class="grow"><h3 dir="auto" title="${html(g.name)}" class="clip">${html(g.name)}</h3>
      <div class="muted clip">${list.length?list.length+' مود':'لا توجد مودات'} ${workshop(g.id).length?' · Workshop':state.destinations[g.id]?.exists?' · مجلد مخصّص':''}</div>${needsFolderWarning(g.id)?`<small class="pathWarning">${state.destinations[g.id].chosen?'المجلد غير موجود.':words[12]}</small>`:''}</div>
      </div><div class="gamePath">${workshop(g.id).length?btn('openSteam','','folder-open','compact',g.id+':0','Steam Workshop · '+workshop(g.id)[0]):''}${btn('config',label(14),'folder-cog','compact flat',g.id)}${btn('pick','','folder-cog','compact',g.id,'اختيار مجلد')}</div></article>`;
}
function home(){
  const count=updates('').length;
  return header(`${sharing()}${db.lastCheck?`<small class="optional">آخر فحص · ${date(db.lastCheck,true)}</small>`:''}${checkButton()}`)+
  `<section class="hero"><div class="heroInner">${db.offline?`<h2>مكتبتك المحلية</h2><p>الاتصال بـ Steam متوقف. تصفّح الاشتراكات المثبّتة وانسخ المودات من جهازك.</p><div class="entry">${btn('subs','الاشتراكات المحلية','package-check','primary')}</div>`:`<h2>تنزيل مود جديد</h2><p>ألصق رابط المود أو المجموعة من <bdi>Steam Workshop</bdi></p>
  <div class="entry"><label class="inset grow">${icon('link-2')}<input id="url" dir="auto" autocomplete="off" placeholder="رابط أو رقم المود" value="${html(draft)}">${btn('paste','','clipboard-paste','','','لصق من الحافظة')}</label>
  <button class="primary" data-act="preview">معاينة ${icon('arrow-left')}</button></div>`}</div></section>
  ${repairNote()}${count?`<div class="infoline between"><div class="flex">${icon('circle-arrow-up')}تتوفر تحديثات لـ ${count} مود</div>${btn('outdated','عرض التحديثات','arrow-left','flat compact')}</div>`:''}
  <div class="section between wrap"><div class="flex"><h2>ألعابي</h2><span class="count">${games.length}</span></div>
  <div class="actions">${menuActions()}${db.hidden.length?btn('hidden','المخفية','archive-restore','flat compact'):''}${db.offline?'':btn('batch','روابط متعددة','list','flat compact')}${btn('add','إضافة لعبة','plus','compact')}</div></div>
  ${games.length?`<div class="games">${games.map(gameCard).join('')}</div>`:empty('gamepad-2','أضف لعبتك الأولى','أدخل رقم اللعبة لاختيار مجلد المودات، أو ألصق رابط مود في الأعلى لاكتشاف لعبته تلقائيًا.',btn('add','إضافة لعبة','plus','secondary'))}`;
}
const events={older:['إصدار محدد','good'],copy:['نُسخ محليًا','good'],download:['تم التثبيت','good'],update:['تم التحديث','good'],restore:['تم الاسترجاع','good'],cancel:['أُلغي',''],failed:['فشل التنزيل','bad']};
function statusOf(m){
  if(m.missing)return ['الملفات مفقودة','bad'];
  if(m.approvedId)return [label(46),'good'];
  if(!numeric(m.local.id))return ['مود خارجي',''];
  if(m.unavailable)return ['غير متاح','bad'];
  if(!m.local.time&&m.source==='manual'&&!unknown(m))return [label(46),'good'];
  if(!m.local.time)return ['نسخة مجهولة',''];
  if(m.update)return ['تحديث متاح','new'];
  if(!m.checked)return ['لم يُفحص',''];
  return ['محدّث','good'];
}
function modRow(m){
  const i=m.local, stat=statusOf(m);
  return `<div class="row flex wrap">${box("library",i.id)}${thumb(i)}<div class="grow"><h3 dir="auto" class="clip" title="${html(i.title)}">${html(i.title)}</h3>
    <small class="clip"><bdi>${html(nameOf(i.app))}</bdi> · ${html(i.version)||date(i.time)} · <bdi>${size(i.size)}</bdi>${numeric(i.id)||m.approvedId?' · #'+html(m.approvedId||i.id):''}</small>
    ${unknown(m)&&m.recommendation?`<small class="green">${words[10]} · <bdi>${html(m.recommendation.item.title)}</bdi> #${html(m.recommendation.item.id)}</small>`:''}</div>${db.pinned.includes(i.id)?badge('إصدار مثبّت','','lock-keyhole'):badge(...stat)}
    ${numeric(i.id)&&(m.update||m.missing)?btn('retry','',m.source==='steam'?'external-link':'download','green',i.id,m.source==='steam'?'فتح في Steam':'معاينة التنزيل'):''}
    ${unknown(m)?btn('inspect',label(15),'search','compact secondary',i.id):''}
    ${versionWarning(m.online||i)?badge(label(17),'new'):''}
    ${m.missing?btn('removeOne','','trash-2','removeRecords',i.id,words[8]):btn('modFolder','','folder-open','optional',i.id,'فتح المجلد')}${btn('detail','التفاصيل',null,'compact',i.id)}</div>`;
}
function historyRow(h){
  const i=h.item;
  return `<div class="row flex">${thumb(i)}<div class="grow"><h3 dir="auto" class="clip">${html(i.title)}</h3>
    <small class="clip"><bdi>${html(nameOf(i.app))}</bdi> · ${date(h.date,true)}</small>
    ${h.error?`<p class="red">${html(h.error)}</p>`:''}
    ${h.path?`<small class="clip" title="${html(h.path)}">نسخة ${date(i.time)} · <bdi dir="ltr">${html(h.path)}</bdi></small>`:''}</div>
    ${badge(...events[h.kind])}
    ${btn('historyAsk','','trash-2','flat red',String(db.history.indexOf(h)),label(40))}
    ${h.error?btn('retry','إعادة المحاولة','rotate-ccw','compact',i.id):btn('detail','التفاصيل',null,'compact',i.id)}</div>`;
}
function gameSelect(){
  return `<select id="appFilter" aria-label="تصفية حسب اللعبة">${option('','كل الألعاب',app)}${games.map(g=>option(g.id,g.name,app)).join('')}</select>`;
}
function toolbar(history){
  return `<div class="toolbar"><label class="inset grow">${icon('search')}<input type="search" id="query" placeholder="ابحث باسم المود أو رقمه" value="${html(query)}"></label>${gameSelect()}
    <select id="status" aria-label="تصفية حسب الحالة">${option('',history?'كل الحالات':label(130),status)}
    ${(history?Object.entries(events).map(([k,v])=>[k,v[0]]):[['update','تحديث متاح'],['managed','إدارة البرنامج'],['steam','من Steam'],['manual','مجلد يدوي'],['missing','ملفات مفقودة']]).map(([id,v])=>option(id,v,status)).join('')}</select>
    ${!history?btn('export','','upload','',app,'تصدير الروابط'):''}</div>`;
}
function filter(i){return !db.hidden.includes(i.app)&&(!app||i.app===app)&&(i.title+' '+i.id+' '+nameOf(i.app)).toLowerCase().includes(query.trim().toLowerCase());}
function rows(history){
  const filtered=history?db.history.filter(h=>filter(h.item)&&(!status||status===h.kind)):
    libraryFiltered();
  return filtered.length?filtered.map(history?historyRow:modRow).join(''):
    query||status?empty('search','لا توجد نتائج مطابقة','جرّب تغيير البحث أو التصفية.',btn('resetFilter','مسح الفلاتر','x','compact')):
    empty(history?'history':'package',history?'لا توجد عمليات تنزيل بعد':'لا توجد مودات هنا بعد',history?'ستجد هنا سجل التنزيل والتحديث والاسترجاع لكل لعبة.':'أضف رابطًا من الورشة أو افحص مجلد اللعبة للعثور على المودات الموجودة.',btn('new','تنزيل مود','plus','secondary',app));
}
function library(history=false){
  if(!history&&!app&&!libraryAll)return gameHub();
  const g=db.games[app],n=updates(app).filter(m=>m.source==='managed'&&!db.pinned.includes(m.local.id)).length;
  return header(history?(db.history.length?btn('historyAsk',label(41),'trash-2','compact red','-1'):'')+btn('new','تنزيل مود','plus','primary',app):btn('auditPick',label(64),'shield-check','compact secondary',app)+checkButton(app))+
   (g?`<section class="panel between wrap"><div class="grow"><h2 dir="auto" class="clip">${html(g.name)}</h2><small>${gameMods(app).length} مود · Steam #${app}</small>${workshopPaths(app)}</div>
    <div class="actions">${btn(history?'game':'history',history?'المودات':'سجل اللعبة',history?'layers-3':'history','compact',app)}
    ${btn('shop','','globe','',app,'تصفّح الورشة')}${btn('config',label(14),'folder-cog','compact',app)}${btn('pick','','folder-open','compact',app,'اختيار مجلد')}${btn('hideAsk','','x','',app,'إزالة من القائمة')}</div></section>`:'')+
   (!db.offline&&!history&&n?`<div class="infoline between">متاح للتحديث عبر البرنامج · ${n}${btn('updateAll','مراجعة التحديثات','download','compact secondary',app)}</div>`:'')+
   (!db.offline&&!history&&!state.checking&&gameMods(app).some(m=>!m.checked&&m.local.title.startsWith('Workshop'+' #'))?'<div class="infoline">اضغط «فحص التحديثات» لجلب أسماء المودات وصورها ومقارنة نسخها مع Steam.</div>':'')+
   (history?'':libraryNotes(app)+repairNote(app)+identityTools(app))+toolbar(history)+`${history?'':`<div id="selection">${selectionTools()}</div>`}<div class="col list" id="rows">${rows(history)}</div>`;
}
function queue(){
  return header(btn('batch','إضافة روابط','plus','primary'))+
   (db.queue.length?`<div class="between section"><h2>في الانتظار · ${db.queue.length}</h2>${btn('pause',state.paused?label(140):label(139),state.paused?'play':'pause','compact')}</div>
   <div class="col list">${db.queue.map((job,j)=>`<div class="row flex">${thumb(job.item)}
   <div class="grow"><h3 class="clip" dir="auto">${html(job.item.title)}</h3><small class="clip">${html(nameOf(job.item.app))} · <bdi>${size(job.item.size)}</bdi></small>
   <small class="clip" dir="ltr" title="${html(job.root)}">${html(job.root)}</small>${j===0&&(state.running||state.transfer)?`<div id="meter">${meter()}</div>`:''}</div>
   ${j===0&&state.running?`<span class="flex green small">${icon('loader-circle','spin')}<b id="phase">${html(state.phase)}</b></span>`:badge(state.paused?'متوقف':'انتظار')}
   ${btn('cancel','','x','',job.item.id,'إلغاء التنزيل')}</div>`).join('')}</div>`:empty('inbox','قائمة التنزيل فارغة','ألصق رابط مود أو أضف عدة روابط دفعة واحدة.',btn('new','إضافة مود','plus','secondary')))+
   (db.history.length?`<div class="section between"><h2>آخر العمليات</h2>${btn('history','السجل الكامل','history','compact flat')}</div><div class="col list">${db.history.slice(0,5).map(historyRow).join('')}</div>`:'');
}
function panel(symbol,title,text,action=''){
  return `<section class="panel"><div class="between"><div class="flex grow"><div class="mark">${icon(symbol)}</div><div class="grow"><h3>${title}</h3><p>${text}</p></div></div>${action}</div></section>`;
}
function settings(){
  return header()+`<div class="col">
   ${languagePanel()}${appearance()}${advancedSettings()}${panel('refresh-cw','فحص المودات عند التشغيل','يقارن معرّفات المودات وتواريخها مع Steam دون تثبيت التحديثات تلقائيًا.',`<label class="flex"><input id="auto" type="checkbox" ${db.checkOnStart?'checked':''}>تفعيل</label>`)}
   ${panel('hard-drive','بيانات البرنامج','تُحفظ المكتبة والسجل والإعدادات على هذا الجهاز.',btn('dataFolder','فتح المجلد','folder-open','compact'))}
   ${panel('file-text','روابط المودات','صدّر المكتبة كقائمة روابط أو استورد ملفًا نصيًا.',`<div class="actions">${btn('export','تصدير','upload','compact')}${btn('import','استيراد','download','compact')}</div>`)}
   <h2 class="section">مجلدات التثبيت</h2>
   ${games.map(g=>`<div class="row flex"><div class="grow"><h3 dir="auto">${html(g.name)}</h3><small class="clip" dir="ltr" title="${html(workshop(g.id)[0]||(state.destinations[g.id]?.exists?root(g.id):usesWorkshop(g.id)?'Steam Workshop':words[3]))}">${html(workshop(g.id)[0]||(state.destinations[g.id]?.exists?root(g.id):usesWorkshop(g.id)?'Steam Workshop':words[3]))}</small></div>${btn('config','تخصيص','folder-cog','compact',g.id)}</div>`).join('')}
   ${btn('add','إضافة لعبة','plus')}${btn('licenses','تراخيص المكوّنات','book-open','flat')}${resetPanel()}</div>`;
}
function releases(){
  const top=latest?.[0];
  return header(btn('releases','فحص الإصدارات','refresh-cw','primary'))+`<div class="col">
    ${panel('shield-check','ModHarbor · '+state.version,top?(top.newer?'يتوفر إصدار أحدث '+html(top.tag):'تستخدم أحدث إصدار مستقر.'):'الإصدار المثبّت على هذا الجهاز',top?.newer?btn('upgrade','تنزيل التحديث','download','compact'):btn('github','GitHub','external-link','compact'))}
    ${panel('globe','مستودع عام','تُحمّل الإصدارات مباشرة من GitHub دون حساب، ويُتحقق من بصمة كل ملف قبل حفظه.',state.stagedUpdate?btn('updatesFolder','فتح التحديث','folder-open','compact secondary'):'')}
    <div class="between section"><h2>سجل الإصدارات</h2>${btn('github','عرض على GitHub','external-link','compact flat')}</div>
    ${latest?.length?latest.map(r=>`<div class="panel"><div class="between"><h3>${html(r.tag)}</h3><small>${date(Date.parse(r.date)/1000)}</small></div><pre dir="auto">${html(db.language==='ar'?r.body.split(/\n(?:## English|ModHarbor [\d.]+ for Windows)/)[0]:r.body)}</pre></div>`).join(''):empty('history',latest?'لا توجد إصدارات منشورة':'افحص الإصدارات لعرض السجل','تظهر هنا ملاحظات كل إصدار مستقر من GitHub.')}
  </div>`;
}
function render(){
  if(!db)return;
  const input=document.activeElement?.id,pos=input?document.activeElement.selectionStart:0;
  $('#sidebar').hidden=!db.setupDone;
  if(!db.setupDone){$('#page').innerHTML=firstVisit();return;}
  $('#sidebar').innerHTML=sidebar();
  $('#page').innerHTML=({home,external:externalPage,shop:browsePage,subs:accountPage,library,queue,history:()=>library(true),settings,releases})[current]();
  if(input==='url'||input==='query'){
    const field=document.getElementById(input);if(field){field.focus();field.setSelectionRange(pos,pos);}
  }
}
function go(page,id='',filter=''){
  if(popup.open)popup.close();
  if(page==='library'){selected.delete('library');call('paths',{id}).catch(error);}
  current=page;app=id==='*'?'':id;status=filter;query='';libraryAll=id==='*'||!!filter;render();$('main').scrollTop=0;
}
function dialog(title,body,foot=''){
  popup.innerHTML=`<div class="between"><h2>${html(title)}</h2>${btn('close','','x','','','إغلاق')}</div><div class="col">${body}</div><div class="error" hidden></div>
    ${foot?`<footer>${btn('close','إلغاء',null,'flat')}${foot}</footer>`:''}`;
  if(!popup.open)popup.showModal();
}
function config(id,back=false){
  const g=db.games[id];
  dialog('مجلد التثبيت',`<div><h3 dir="auto">${html(g.name)}</h3>
    </div>${workshopPaths(id)}<div><b>مجلد التثبيت · ModHarbor</b>${destination(id)}<p>${label(81)}</p></div>
    <div class="flex wrap">${btn('pick','اختيار مجلد','folder-cog','secondary',id)}
      ${state.destinations[id]?.exists?btn('gameFolder','فتح المجلد','folder-open','',id):''}${g.folder?btn('reset','إعادة الافتراضي','rotate-ccw','compact flat',id):''}</div>
    ${state.suggested[id]&&state.suggested[id]!==root(id)?`<small>${label(5)}</small>${pathBox(state.suggested[id])}${btn('suggest','اختيار','check','compact',id)}`:''}
    <label class="flex wrap"><b>${label(44)}</b><input dir="ltr" class="grow" id="versionNumber" placeholder="1.6" maxlength="18" value="${html(g.gameVersion)}">${btn('gameVersion','حفظ','check','compact',id)}</label><p>${label(9)}</p>
    <hr><p>يفحص البرنامج المجلد تلقائيًا ويقرأ ملفات المودات الشائعة دون تغييرها.</p>
    ${btn('scan','فحص المجلد','folder-search','',id)}`,btn(back?'backPreview':'close',back?'العودة للمعاينة':'تم','check','primary'));
  popup.dataset.back=back?'yes':'';
}
function details(id){
  const m=db.mods[id],i=m.local,backup=[...db.history,...db.restorePoints].some(h=>h.item.id===id&&h.previous&&h.path===m.path);
  function version(label,item){
    return `<div><small>${label}</small><h3>${html(item?.version)||date(item?.time)}</h3><bdi class="code">${html(item?.manifest||'—')}</bdi></div>`;
  }
  if(!numeric(id)){
    dialog('تفاصيل المود',`<div class="flex localInfo">${thumb(i)}<div class="grow"><h3 dir="auto">${html(i.title)}</h3>${badge(...statusOf(m))}
      <p>${html(nameOf(i.app))} · ${html(i.version)||'نسخة مجهولة'} · <bdi>${size(i.size)}</bdi></p></div></div>
      ${pathBox(m.path)}
      ${m.approvedId?btn('workshop','Workshop #'+m.approvedId,'external-link','compact',m.approvedId):`<p>${m.recommendation?words[10]+' · '+html(m.recommendation.item.title)+' #'+html(m.recommendation.item.id):'لم يُعثر على رقم موثوق في الورشة. هذا المود محلي ولا يُحدّث تلقائيًا.'}</p>`}
      <div class="actions wrap">${unknown(m)?btn('inspect',label(15),'search','compact secondary',i.id):''}${m.missing?'':btn('modFolder','فتح المجلد','folder-open','compact',id)}</div>`);
    return;
  }
  dialog('تفاصيل المود',`<div class="flex">${thumb(i)}<div class="grow"><h3 dir="auto">${html(i.title)}</h3><p><bdi>${html(nameOf(i.app))}</bdi> · ${i.id} · <bdi>${size(i.size)}</bdi></p></div>${badge(...statusOf(m))}</div>
    <div class="details">${version('النسخة المحلية',i)}${version('آخر نسخة متاحة',m.unavailable?null:m.online)}</div>
    <p>نقارن تاريخ نشر النسخة ورقمها في Steam. آخر فحص · ${m.checked?date(m.checked,true):'لم يُفحص بعد'}</p>
    <div><small>${({managed:'يديره ModHarbor',steam:'تديره مكتبة Steam',manual:'ملفات مضافة يدويًا'})[m.source]}</small>${pathBox(m.path)}</div>
    ${m.source!=='managed'?'<p>ملفات المجلد الأصلي محمية من الاستبدال. استخدم الورشة للتحديث من Steam أو اختر مجلدًا منفصلًا للتنزيل.</p>':''}
    <div class="actions wrap">${btn('modFolder','فتح المجلد','folder-open','compact',id)}${btn('workshop','صفحة الورشة','external-link','compact',id)}${btn('history','سجل اللعبة','history','compact',i.app)}</div>
    ${btn('versions','سجل النسخ وتنزيل إصدار سابق','history','secondary',id)}${backup?btn('askRestore','استرجاع النسخة السابقة','archive-restore','flat',id):''}`,
    btn('verify','فحص اللعبة','refresh-cw','',id)+btn('retry',m.source==='steam'?'فتح في Steam':m.update?'مراجعة التحديث':'إعادة التنزيل','download','primary',id));
}
function showPreview(){
  const list=batch.items;
  const primary=list.filter(i=>!batch.dependencies?.includes(i.id));
  const apps=[...new Set(list.map(i=>i.app))];
  dialog('معاينة التنزيل',`${reviewNotes()}<div class="scroll col">
    ${list.map(i=>`<label class="row flex"><input type="checkbox" class="item" value="${i.id}" ${batch.excluded?.has(i.id)?'':'checked'}>${thumb(i)}
      <div class="grow"><h3 dir="auto" class="clip" title="${html(i.title)}">${html(i.title)}</h3>
      <small class="clip"><bdi>${html(nameOf(i.app))}</bdi> · ${date(i.time)} · <bdi>${size(i.size)}</bdi></small></div>
      ${batch.dependencies?.includes(i.id)?badge(label(18),'new'):''}${db.mods[i.id]?badge(...statusOf(db.mods[i.id])):''}</label>`).join('')}
    ${apps.map(id=>`<div><div class="between"><small>مجلد التثبيت · <bdi>${html(nameOf(id))}</bdi></small>${btn('choosePreview','تغيير','folder-cog','compact flat',id)}</div>${destination(id,'',true)}</div>`).join('')}</div>
    ${batch.skipped?`<p class="warn">عناصر غير متاحة · ${batch.skipped}</p>`:''}
    ${primary.length===1?btn('versions','سجل النسخ وتنزيل إصدار سابق','history','secondary',primary[0].id):''}
    <p>${state.signed?'التنزيل بحساب Steam.':'تنزيل كضيف'} سيُنشأ مجلد برقم كل مود، وتُحفظ نسخة احتياطية قبل استبدال المودات التي يديرها البرنامج.</p>`,
    btn('enqueue','بدء التنزيل','download','primary'));
  updateTotal();
}
function updateTotal(){
  const ids=[...document.querySelectorAll('dialog .item:checked')].map(el=>el.value);
  const button=$('dialog [data-act=enqueue]');
  button.disabled=ids.length===0;
  button.innerHTML=icon('download')+'بدء التنزيل'+(ids.length?' · '+ids.length:'');
  batch.excluded=new Set(batch.items.filter(i=>!ids.includes(i.id)).map(i=>i.id));
}
async function preview(text){
  if(!text?.trim())throw Error('أدخل رابط مود أو رقمه أولًا.');
  batch=await call('preview',{text});
  showPreview();
}
async function act(action,id){
  if(action.startsWith('ext'))return externalAction(action,id);
  switch(action){
    case 'close': popup.close();break;
    case 'game':go('library',id);break;
    case 'history':go('history',id);break;
    case 'outdated':go('library','','update');break;
    case 'resetFilter':go(current,app);break;
    case 'new':go('home');$('#url').focus();break;
    case 'removeOne':{const set=selections('library');set.clear();set.add(id);updateBoxes();await listsAction('removeAsk','');break;}
    case 'detail':if(db.mods[id])details(id);else if(numeric(id))await call('workshop',{id});break;
    case 'openSteam':{const [game,index]=id.split(':');await call('openSteam',{id:game,index:Number(index)});break;}
    case 'config':await call('paths',{id});config(id);break;
    case 'choosePreview':config(id,true);break;
    case 'backPreview':showPreview();break;
    case 'paste':
      draft=(await call('paste')).trim().replace(/[\r\n]+/g,' ');$('#url').value=draft;$('#url').focus();break;
    case 'batch':
      dialog('إضافة روابط متعددة',`<p>أدخل رابطًا أو رقمًا في كل سطر، حتى 2000 مود. لمعاينة مجموعة، ألصق رابطها وحده.</p>
        <textarea id="many" dir="ltr" placeholder="2009463077, 818773962">${html(draft)}</textarea>
        ${btn('import','استيراد من ملف نصي','file-text','flat')}`,btn('preview','معاينة','arrow-left','primary'));break;
    case 'import':{
      const file=await call('import');if(file!==null)await preview(file);break;
    }
    case 'preview':await preview($('dialog[open] #many')?.value??$('#url')?.value);break;
    case 'updateAll':await preview(updates(id).filter(m=>m.source==='managed'&&!db.pinned.includes(m.local.id)).slice(0,2000).map(m=>m.local.id).join(' '));break;
    case 'retry':
      if(db.mods[id]?.source==='steam')await call('workshop',{id});else await preview(id);break;
    case 'enqueue':{
      const ids=[...document.querySelectorAll('dialog .item:checked')].map(el=>el.value);
      const n=await call('enqueue',{ids});draft='';go('queue');
      toast(n?'أُضيف إلى قائمة التنزيل · '+n:'موجود في القائمة بالفعل');break;
    }
    case 'check':case 'verify':{
      const key=action==='verify'?db.mods[id].local.app:id;
      const count=await call('check',{id:key});
      if(action==='verify'){details(id);break;}
      const list=gameMods(key), unavailable=list.filter(m=>m.unavailable).length,unknown=list.filter(m=>!m.local.time).length;
      toast(!list.length?'لا توجد مودات لفحصها.':`اكتمل الفحص · ${count} تحديث متاح${unavailable?' · '+unavailable+' غير متاح':''}${unknown?' · '+unknown+' بنسخة مجهولة':''}`);
      break;
    }
    case 'catalogGame':pickCatalogGame();break;
    case 'catalogFind':await searchCatalogGames();break;
    case 'catalogChoose':await selectCatalogGame(id);break;
    case 'add':addGame();break;
    case 'saveGame':{
      const key=await call('add',{id:$('#gameId').value,name:db.offline?$('#gameName').value:''});
      await useDetected(key);break;
    }
    case 'pick':case 'repair':case 'suggest':case 'reset':{
      if(!popup.open)popup.dataset.back='';
      const path=await call(action,{id});
      if(path)changePrompt(id,path);break;
    }
    case 'scanAll':toast('أُضيفت مجلدات إلى المكتبة · '+await call('scanAll'));break;
    case 'scan':{
      const count=await call('scan',{id});
      go('library',id);toast(count?'أُضيفت مجلدات إلى المكتبة · '+count:'لم نعثر على مودات جديدة.');break;
    }
    case 'askRestore':confirmRestore(id);break;
    case 'restore':await call(action,{id,key:chosenBackup});popup.close();toast('تم استرجاع النسخة السابقة');break;
    case 'export':if(await call('export',{id}))toast('حُفظت روابط المودات');break;
    case 'releases':latest=await call(action);render();break;
    case 'upgrade':if(await call(action))toast('تم التحقق من الملف. أغلق البرنامج ثم شغّل النسخة المحفوظة.');break;
    case 'licenses':dialog('تراخيص المكوّنات',`<pre dir="ltr">${html(await call('license'))}</pre>`);break;
    default:await featureAction(action,id);
  }
}
document.addEventListener('click',async e=>{
  const target=e.target.closest('[data-act],[data-page]');if(!target)return;
  if(target.dataset.page){go(target.dataset.page);return;}
  if(target.getAttribute('aria-busy'))return;
  const {act:action,id}=target.dataset;
  const busy=action.startsWith('ext')||['removeMods','auditRun','updateChosen','requiredPreview','startWorkspace','applyPath','approveMatch','inspect','autoSearch','searchMatch','transfer','downloadList','saveList','sync','doBrowse','shopPreview','copyLocal','older','chooseGame','preview','retry','updateAll','verify','upgrade','releases','saveGame','import'].includes(action);
  const content=target.innerHTML;
  if(busy){
    target.setAttribute('aria-busy','true');target.disabled=true;
    target.innerHTML=icon('loader-circle','spin')+(target.classList.contains('icon')?'':'لحظة…');
  }
  try{await act(action,id||'');}catch(ex){error(ex);}
  finally{if(busy&&target.isConnected){target.innerHTML=content;target.disabled=false;target.removeAttribute('aria-busy');}}
});
document.addEventListener('keydown',e=>{
  if(e.key==='Enter'){
    if(e.target.id==='matchText'){$('[data-act=searchMatch]').click();return;}
    if(e.target.id==='listTitle')$('dialog [data-act=saveList]').click();
    else if(e.target.id==='url')$('[data-act=preview]').click();
    else if(e.target.classList.contains('game'))e.target.click();
    else if(e.target.id==='gameName')findGame().catch(error);
    else if(e.target.id==='browseTerm')loadShop().catch(error);
    else if(e.target.id==='gameId')$('[data-act=saveGame]').click();
  }
  if(e.ctrlKey&&e.key.toLowerCase()==='k'&&!popup.open&&db?.setupDone&&!db.offline){e.preventDefault();go('home');$('#url').focus();}
});
document.addEventListener('input',e=>{
  if(e.target.id==='gameName'){
    clearTimeout(searchTimer);searchGeneration++;$('#matches').innerHTML='';
    if(e.target.value.trim().length>=2)searchTimer=setTimeout(()=>findGame().catch(error),420);
  }
  if(e.target.id==='url')draft=e.target.value;
  if(e.target.id==='query'){query=e.target.value;$('#rows').innerHTML=current==='subs'?accountRows():rows(current==='history');if(current!=='history')updateBoxes();}
});
document.addEventListener('change',e=>{
  const t=e.target;
  if(t.id==='appFilter'){if(current==='library'){selected.delete('library');query='';status='';libraryAll=t.value==='';}app=t.value;render();}
  if(t.id==='status'){status=t.value;render();}
  if(t.id==='browseApp'){
    selected.delete('shop');$('#browseTerm').value='';
    if(!t.value){browsing.app='';browsing.result=null;browsing.text='';render();return;}
  }
  if(t.id==='browseApp'||t.id==='browseDays'||t.id==='browseOrder'){if($('#browseApp').value)loadShop().catch(error);}
  if(t.dataset.pref)call(t.dataset.pref,{value:t.checked}).then(()=>{if(t.dataset.pref==='offline'){browsing.result=null;if(db.offline)go('home');}}).catch(ex=>{t.checked=!t.checked;error(ex);});
  if(t.id==='auto')call('startup',{value:t.checked}).catch(error);
  if(t.classList.contains('item'))updateTotal();
});
popup.addEventListener('close',()=>{
  clearTimeout(searchTimer);
  if(loginPending){loginPending=false;call('abortLogin').catch(()=>{});}
  if(!popup.open)popup.replaceChildren();
});
async function smokeTest(){
 try{
  if(!$('[data-act=startWorkspace]')||!$('[data-switch=compatibility]')||!$('[data-switch=findGames]'))throw Error('setup');
  if(!$('[data-switch=alerts]')||!$('[data-switch=folderWarnings]')||$('#language').options[0].value!=='en'||$('#language').options[1].value!=='ar')throw Error('setup options');
  await themeChange('theme','black');
  await themeChange('accent','violet');
  const css=getComputedStyle(document.documentElement);
  if(css.getPropertyValue('--bg').trim()!=='#000'||css.getPropertyValue('--accent').trim()!=='#c4a2ff')throw Error('palette');
  if(parseColor('rgb(128, 64, 255)')!=='#8040ff'||parseColor('300,0,0')!==null||parseColor('#a0c')!=='#aa00cc')throw Error('rgb');
  await themeChange('theme','#f7f7f7');await themeChange('accent','#222288');
  if(!document.documentElement.classList.contains('bright')||css.getPropertyValue('--action').trim()!=='#222288')throw Error('custom');
  await themeChange('theme','black');await themeChange('accent','violet');
  await flowAction('startWorkspace','');
  if(!db.setupDone||!db.offline||db.findGames||db.accent!=='violet')throw Error('preferences');
  await call('add',{id:'431960',name:'Wallpaper Engine'});
  for(const key of Object.keys(pages))go(key);
  go('external');
  if(!$('[data-act=extLocal]')||$('[data-act=extSearch]')||!$('#extGame'))throw Error('external offline');
  externalPreview({title:'<script>',token:'mock',paths:['one.txt'],kind:'ZIP',target:'Mods',size:17,deps:[]});
  if(!$('#extConsent')||!$('[data-act=extInstall]').disabled||popup.querySelector('script'))throw Error('external review');
  popup.close();
  db.offline=false;
  if(!externalPage().includes('extSearch')||!externalPage().includes('GameBanana'))throw Error('external providers');
  go('shop');
  pickCatalogGame();
  showGameResults(knightGames);
  if(!$('#browseApp')||!$('[data-act=catalogChoose]'))throw Error('game picker');
  popup.close();go('external');
  pickCatalogGame();
  await selectCatalogGame('1030300');
  if(!$('#extLater')?.checked||!$('[data-act=extPortal]')||!$('[data-act=extIndex]')||db.games['1030300'])throw Error('preinstall game');
  feeds.set('1030300',[{index:0,name:'test',label:'<bad>',version:'1.0.0',description:'Test',deps:[]}]);
  render();if(!$('#feedResults')||$('#feedResults bad'))throw Error('catalog HTML');
  feeds.clear();
  await call('extSmokeBrowser');
  for(let i=0;i<75&&!db.packages.length;i++)await new Promise(resolve=>setTimeout(resolve,100));
  if(db.packages.length!==1||db.packages[0].app!=='1030300'||!$('[data-act=extDelete]'))throw Error('web download');
  await call('extRemoveSaved',{id:db.packages[0].id,approved:true});
  if(db.packages.length)throw Error('remove download');
  db.offline=true;
  const plan=await call('extSmoke');
  externalPreview(plan);
  $('#extConsent').click();
  if($('[data-act=extInstall]').disabled)throw Error('external consent');
  await externalAction('extInstall',plan.token);
  if(!await call('extSmokeState')||db.externalLog.length!==1||!$('[data-act=extUndo]'))throw Error('external install');
  await externalAction('extUndo',plan.token);
  await externalAction('extUndoOk',plan.token);
  if(await call('extSmokeState')||db.externalLog.length||$('[data-act=extUndo]'))throw Error('external undo');
  go('library','431960');config('431960');
  if(popup.querySelector('[data-act=gameFolder]')||popup.innerText.includes('AppData'))throw Error('path');
  popup.close();
  if(!$('.folderAlert')) throw Error('no path warning');
  state.workshops['431960']=['Workshop'];
  if(destination('431960')||folderAlert('431960')||gameCard(db.games['431960']).includes('pathWarning'))throw Error('Workshop folder');
  delete state.workshops['431960'];
  await call('preference',{id:'folderWarnings',value:false});
  if(folderAlert('431960'))throw Error('disabled folder warning');
  await call('preference',{id:'folderWarnings',value:true});
  if(!folderAlert('431960'))throw Error('enabled folder warning');
  await call('smokeMissing');
  if(gameMods('431960').length||missingRows(app).length!==226||!$('[data-act=missingRows]'))throw Error('missing filter');
  await listsAction('missingRows','');await listsAction('toggleAll','');
  if(selections('library').size!==226||!$('[data-act=removeAsk]'))throw Error('bulk selection');
  await listsAction('removeAsk','');await listsAction('removeMods','');
  if(Object.keys(db.mods).length)throw Error('remove');
  go('settings');
  if(!$('[data-act=scanDeep]'))throw Error('settings');
  const field=$('[data-color-text=accent]');
  field.value='rgb(101, 75, 230)';field.dispatchEvent(new Event('input',{bubbles:true}));
  if(css.getPropertyValue('--action').trim()!=='#654be6')throw Error('rgb input');
  await themeChange('accent','#654be6');
  if(db.accent!=='#654be6'||document.querySelector('#hoverSelect'))throw Error('stored rgb');
  await call('smokeDone',{value:true});
 }catch(e){await call('smokeDone',{value:false,issue:String(e)});}
}
call('init').catch(error);
