"use strict";
let browsing={app:'',text:'',sort:'popular',page:1,result:null},searchTimer,searchGeneration=0;
let loginPending=false,versionInfo={},chosenBackup='',chosenOld;
function accountButton(){
  if(db.offline)return btn('localMode','وضع محلي','hard-drive','secondary');
  return state.signed?btn('account','حساب Steam','circle-check','secondary'):btn('account','دخول Steam','gamepad-2');
}
function advancedSettings(){
  const toggle=(key,on)=>`<label class="flex"><input data-pref="${key}" type="checkbox" ${on?'checked':''}>تفعيل</label>`;
  return panel('gamepad-2','حساب Steam',state.signed?'متصل لهذه الجلسة. تُستخدم صلاحيات حسابك للتنزيل.':'الدخول اختياري عبر رمز QR للألعاب التي تتطلب حسابًا.',accountButton())+
   panel('hard-drive','الوضع المحلي','يوقف اتصالات Steam وفحص التحديثات وينهي جلسة الحساب. يمكنك تصفّح الملفات المحفوظة ونسخها واسترجاعها.',toggle('offline',db.offline))+
   panel('cloud-download','تحديث المودات تلقائيًا','عند التشغيل وكل ساعة أثناء فتح البرنامج. يشمل المودات التي يديرها البرنامج في مجلدها الحالي ويستثني الألعاب المخفية والنسخ المثبّتة على إصدار محدد.',toggle('autoMods',db.autoMods))+
   panel('circle-arrow-up','تنزيل تحديثات البرنامج تلقائيًا','يفحص GitHub عند التشغيل وكل ساعة ويحفظ الإصدار بعد التحقق منه. شغّله يدويًا من صفحة التحديثات.',toggle('autoApp',db.autoApp))+
   (db.hidden.length?panel('archive-restore','الألعاب المخفية',db.hidden.length+' ألعاب مخفية من القوائم. ملفاتها وسجلها محفوظان.',btn('hidden','إدارة القائمة','list','compact')):'');
}
function showHidden(){
  if(!db.hidden.length){popup.close();toast('أُعيدت كل الألعاب إلى القائمة');return;}
  dialog('الألعاب المخفية',db.hidden.map(id=>`<div class="row between"><bdi class="grow">${html(nameOf(id))}</bdi>${btn('unhide','إعادة','rotate-ccw','secondary compact',id)}</div>`).join(''));
}
function addGame(){
  dialog('إضافة لعبة',`<p>${db.offline?'ابحث في الألعاب المحفوظة على الجهاز أو أضف رقم اللعبة يدويًا.':'اكتب اسم اللعبة للبحث في Steam أو أدخل رقمها مباشرة.'}</p>
    <div class="flex"><label class="inset grow">${icon('search')}<input id="gameName" placeholder="اسم اللعبة، مثل RimWorld" autocomplete="off" maxlength="100"></label>${btn('findGame','بحث','search','secondary')}</div>
    <div id="matches" class="col scroll"></div>
    <hr><label class="small" for="gameId">إضافة برقم Steam App ID</label>
    <div class="flex"><input id="gameId" class="grow" dir="ltr" inputmode="numeric" maxlength="10" placeholder="294100">
    ${btn('saveGame','إضافة بالرقم','plus','primary')}</div>`);
  $('#gameName').focus();
}
async function findGame(){
  const term=$('#gameName')?.value.trim()||'',out=$('#matches'),seq=++searchGeneration;
  clearTimeout(searchTimer);
  if(!out)return;
  if(term.length<2){out.innerHTML='<small>اكتب حرفين على الأقل</small>';return;}
  out.innerHTML=`<div class="flex muted">${icon('loader-circle','spin')}بحث عن اللعبة…</div>`;
  const res=await call('search',{text:term});
  if(seq!==searchGeneration||!out.isConnected)return;
  out.innerHTML=res.map(g=>`<div class="row flex">${icon('gamepad-2')}<div class="grow"><h3 dir="auto">${html(g.name)}</h3><small>Steam #${g.id}</small></div>
    ${btn('chooseGame',db.hidden.includes(g.id)?'إعادة':db.games[g.id]?'اختيار':'إضافة','plus','compact secondary',g.id)}</div>`).join('')||'<p>لم نجد لعبة مطابقة. جرّب الاسم الإنجليزي أو رقم اللعبة.</p>';
}
function account(){
  if(db.offline)return act('localMode','');
  if(state.signed){
    dialog('حساب Steam',`<div class="infoline">${icon('circle-check')} متصل عبر تطبيق Steam لهذه الجلسة.</div>
      <p>تُستخدم صلاحيات الحساب لتنزيل المودات التي يحق له الوصول إليها. ينتهي الاتصال عند إغلاق البرنامج أو تشغيل الوضع المحلي.</p>`,btn('signOut','تسجيل الخروج','x'));
    return;
  }
  dialog('تسجيل الدخول إلى Steam',`<p>امسح الرمز بواسطة Steam Guard في تطبيق Steam على هاتفك وراجع تفاصيل طلب الدخول قبل تأكيده.</p>
    <div id="qr" class="qr">${icon('loader-circle','spin')}<small>جارٍ الاتصال بـ Steam…</small></div>
    <p>لا تشارك الرمز مع أي شخص. لن يطلب ModHarbor كلمة مرورك، وتنتهي الجلسة عند إغلاق البرنامج.</p>`,btn('close','متابعة كضيف','arrow-left'));
  loginPending=true;
  call('signIn').then(()=>{
    if(loginPending){loginPending=false;popup.close();toast('تم تسجيل الدخول إلى Steam');}
  }).catch(e=>{if(loginPending&&popup.open){if($('#qr'))$('#qr').hidden=true;error(e);}loginPending=false;});
}
function browsePage(){
  const o=browsing, r=o.result;
  const controls=`<div class="toolbar">
    <select id="browseApp" aria-label="اللعبة">${option('','اختر لعبة',o.app)}${games.map(g=>option(g.id,g.name,o.app)).join('')}</select>
    <label class="inset grow">${icon('search')}<input type="search" id="browseTerm" value="${html(o.text)}" maxlength="160" placeholder="ابحث داخل الورشة"></label>
    <select id="browseOrder" aria-label="ترتيب">${option('popular','الأكثر اشتراكًا',o.sort)}${option('new','الأحدث',o.sort)}${option('trend','الرائجة',o.sort)}</select>
    ${btn('doBrowse','بحث','search','primary')}</div>`;
  const title=header(btn('add','إضافة لعبة','plus','compact')+(!db.offline?btn('browse','فتح في المتصفح','external-link','compact',o.app):''));
  if(db.offline)return title+empty('hard-drive','الوضع المحلي مفعّل','تصفّح ملفات Steam المثبّتة أو أوقف الوضع المحلي للبحث في الورشة.',btn('subs','اشتراكاتي المحلية','package','secondary'));
  if(!games.length)return title+empty('gamepad-2','أضف لعبة للبدء','ابحث عن لعبتك بالاسم أو الرقم.',btn('add','إضافة لعبة','plus','primary'));
  if(!r)return title+controls+(o.busy?empty('loader-circle','جارٍ تحميل المودات…',''):empty('gamepad-2','اختر لعبة لتصفّح موداتها','يمكنك عرض المودات حسب رواجها أو البحث بالاسم.'));
  const found=r.items.map(i=>`<article class="shopCard">
     <div class="cover">${icon('package')}${i.image?`<img src="${html(i.image)}" loading="lazy" referrerpolicy="no-referrer" alt="">`:''}
       ${db.mods[i.id]?badge('في المكتبة','good','check'):''}</div>
     <div class="col"><h3 dir="auto" class="clip" title="${html(i.title)}">${html(i.title)}</h3>
      <div class="between"><small>${date(i.time)}</small><small dir="ltr">${size(i.size)}</small></div>
      <div class="flex">${btn('shopPreview','معاينة','download','compact secondary grow',i.id)}${btn('workshop','','external-link','',i.id,'صفحة المود')}</div></div></article>`).join('');
  return title+controls+`<div class="between section"><h3>${r.total.toLocaleString('en-US')} نتيجة</h3>
  <div class="flex">${o.page>1?btn('prevShop','','chevron-right','','','السابق'):''}<small>صفحة ${o.page}</small>${r.total>o.page*18?btn('nextShop','','chevron-left','','','التالي'):''}</div></div>
  ${found?`<div class="games">${found}</div>`:empty('search','لا توجد نتائج لهذه اللعبة','غيّر كلمات البحث أو اختر لعبة أخرى.')}`;
}
async function loadShop(page=1){
  const id=$('#browseApp')?.value||'';
  if(!id)throw Error('اختر اللعبة أولًا');
  const o=browsing={app:id,text:$('#browseTerm').value,sort:$('#browseOrder').value,page,result:null,busy:true};
  render();
  try{
    o.result=await call('workshopBrowse',{id,text:o.text,sort:o.sort,page});
  }finally{
    o.busy=false;if(current==='shop'&&o===browsing){render();$('main').scrollTop=0;}
  }
}
function subscriptions(){
  return header(btn('refreshLocal','فحص الجهاز','refresh-cw','compact')+(!db.offline?btn('onlineSubscriptions','اشتراكات الحساب','external-link','compact',app):''))+
   `<p>المودات التي نزّلها Steam على هذا الجهاز. يمكنك نسخها إلى مجلد اللعبة دون اتصال. الاشتراكات غير المنزّلة تظهر في حساب Steam فقط.</p>
    <div class="toolbar"><label class="inset grow">${icon('search')}<input type="search" id="query" value="${html(query)}" placeholder="اسم المود أو رقمه"></label>${gameSelect()}</div>
    <div class="col list" id="rows">${localRows()}</div>`;
}
function localRows(){
  return state.subscriptions.filter(m=>!db.hidden.includes(m.local.app)&&filter(m.local)).map(m=>{
    const i=m.local,cached=db.mods[i.id]?.local||i;
    return `<div class="row flex">${thumb(cached)}<div class="grow"><h3 dir="auto" class="clip">${html(cached.title)}</h3><small class="clip"><bdi>${html(nameOf(i.app))}</bdi> · ${date(i.time)} · <bdi>${size(i.size)}</bdi></small></div>
      ${btn('localFolder','','folder-open','',i.id,'فتح مجلد Steam')}${btn('copyAsk','نسخ إلى اللعبة','copy','compact secondary',i.id)}</div>`;
  }).join('')||empty('inbox','لا توجد عناصر محلية مطابقة','نزّل الاشتراكات في Steam أولًا ثم افحص الجهاز مجددًا.');
}
function showVersions(){
  const {id,page,remote,backups,item,loading,issue}=versionInfo;
  const pinned=db.pinned.includes(id);
  const saves=backups.map(b=>`<div class="row between"><div><b>${date(b.item.time,true)}</b><small class="clip">حُفظت · ${date(b.date,true)}</small></div>
    ${btn('backup','استرجاع','archive-restore','compact',b.key)}</div>`).join('');
  const list=remote?.rows.map((r,i)=>`<section class="revision">
    <div class="between"><h3>${date(r.time,true)}</h3>
    ${!r.manifest?badge('سجل فقط'):db.mods[id]?.local.manifest===r.manifest?badge('مثبّت','good','check'):btn('oldAsk','تنزيل هذه النسخة','download','compact secondary',String(i))}</div>
    ${r.manifest?`<small class="code">${html(r.manifest)}</small>`:''}
    ${r.min||r.max?`<p>${html(r.min)} – ${html(r.max)}</p>`:''}
    ${r.notes?`<details><summary>ملاحظات التحديث</summary><pre dir="auto">${html(r.notes)}</pre></details>`:''}</section>`).join('')||'';
  dialog('سجل النسخ',`<div class="between wrap"><bdi class="clip grow">${html(item.title)}</bdi>
    ${db.mods[id]?.source==='managed'?btn('pin',pinned?'السماح بالتحديث التلقائي':'تثبيت الإصدار الحالي',pinned?'refresh-cw':'lock-keyhole','compact',id):''}</div>
    <div class="scroll col">${saves?'<h3>نسخ محفوظة على الجهاز</h3>'+saves:''}
    <h3>نسخ Steam Workshop</h3>
    ${loading?`<span class="flex">${icon('loader-circle','spin')}جارٍ جلب السجل…</span>`:list||`<p>${html(issue||'لا توجد نسخ متاحة.')}</p>`}</div>
    ${!db.offline?'<p>يخضع التنزيل لصلاحيات Steam وتوفّر ملفات الإصدار. اختيار نسخة من السجل يوقف تحديث هذا المود تلقائيًا.</p>':''}
    ${remote?.total>20?`<div class="between">${page>1?btn('prevVer','السابق','chevron-right','compact'):''}<small>صفحة ${page}</small>${page*20<remote.total?btn('nextVer','التالي','chevron-left','compact'):''}</div>`:''}`);
}
async function versionsFor(id,page=1){
  const item=batch?.items?.find(i=>i.id===id)||db.mods[id]?.local;
  if(!item)return;
  const view=versionInfo={id,item,page,remote:null,backups:[],loading:!db.offline,issue:db.offline?'الاتصال متوقف. لا تظهر إلا النسخ المحفوظة.':''};
  if(db.mods[id])view.backups=await call('backups',{id});
  showVersions();
  if(db.offline)return;
  try{view.remote=await call('versions',{id,page});}catch(ex){view.issue=ex.message;}
  view.loading=false;
  if(popup.open&&versionInfo===view&&$('dialog .revision,dialog .scroll')&&$('dialog h2')?.textContent==='سجل النسخ')showVersions();
}
function confirmRestore(id,key=''){
  chosenBackup=key;
  dialog('استرجاع نسخة محفوظة','<p>أغلق اللعبة أولًا. سيحفظ البرنامج النسخة الحالية ويثبّت اختيارك حتى تسمح بالتحديث التلقائي من سجل النسخ.</p>',btn('restore','استرجاع','archive-restore','primary',id));
}
async function featureAction(action,id){
  switch(action){
    case 'hideAsk':dialog('إزالة اللعبة من القائمة',`<p>ستُخفى لعبة <bdi>${html(nameOf(id))}</bdi> من القوائم، مع الاحتفاظ بالملفات وسجل التنزيلات. يمكنك إعادتها من الإعدادات.</p>`,btn('hide','إزالة من القائمة','x','primary',id));break;
    case 'hide':await call('hide',{id,value:true});go('home');toast('أُخفيت اللعبة من القائمة');break;
    case 'hidden':showHidden();break;
    case 'unhide':await call('hide',{id,value:false});showHidden();break;
    case 'findGame':await findGame();break;
    case 'chooseGame':await call('chooseGame',{id});if(current==='shop'){browsing.app=id;render();}config(id);break;
    case 'account':account();break;
    case 'signOut':await call(action);popup.close();toast('تم تسجيل الخروج');break;
    case 'localMode':go('settings');break;
    case 'shop':browsing={app:id,text:'',sort:'popular',page:1,result:null};go('shop');if(id)await loadShop();break;
    case 'doBrowse':await loadShop();break;
    case 'prevShop':await loadShop(browsing.page-1);break;
    case 'nextShop':await loadShop(browsing.page+1);break;
    case 'shopPreview':await preview(id);break;
    case 'subs':go('subs',id);break;
    case 'refreshLocal':toast('عناصر Steam على الجهاز · '+await call('refreshLocal'));break;
    case 'copyAsk':{
      const i=state.subscriptions.find(m=>m.local.id===id).local;
      dialog('نسخ المود المحلي',`<h3 dir="auto">${html(i.title)}</h3><p>سيبقى المود الأصلي في مكتبة Steam. تُحفظ نسخة احتياطية إذا كان المجلد المستهدف يديره البرنامج. تتوقف التحديثات التلقائية لهذه النسخة.</p>${pathBox(root(i.app)+'\\'+id)}
        ${btn('config','تغيير مجلد اللعبة','folder-cog','flat compact',i.app)}`,btn('copyLocal','تأكيد النسخ','copy','primary',id));break;
    }
    case 'copyLocal':await call(action,{id});popup.close();toast('اكتمل النسخ دون اتصال');break;
    case 'versions':await versionsFor(id);break;
    case 'prevVer':await versionsFor(versionInfo.id,versionInfo.page-1);break;
    case 'nextVer':await versionsFor(versionInfo.id,versionInfo.page+1);break;
    case 'backup':confirmRestore(versionInfo.id,id);break;
    case 'pin':await call(action,{id,value:!db.pinned.includes(id)});showVersions();break;
    case 'oldAsk':{
      const {item,remote}=versionInfo;
      chosenOld=remote.rows[+id];
      dialog('تنزيل إصدار محدد',`<bdi>${html(item.title)}</bdi><b>${date(chosenOld.time,true)}</b>
        <p>سيُحفَظ المود الحالي الذي يديره البرنامج كنسخة احتياطية. سيُستثنى هذا الإصدار من التحديث التلقائي.</p>
        ${pathBox(root(item.app)+'\\'+item.id)}<small>${state.signed?'حساب Steam':'تنزيل كضيف'}</small>`,btn('older','تأكيد التنزيل','download','primary',item.id));break;
    }
    case 'older':await call(action,{id,manifest:chosenOld.manifest});go('queue');break;
    default:await call(action,{id});
  }
}
