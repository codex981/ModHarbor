"use strict";
let removeRequest;
const missingRows=game=>mods.filter(m=>m.missing&&!db.hidden.includes(m.local.app)&&(!game||m.local.app===game));
let subTab='account',listKey='',selected=new Map(),syncError=false,syncCount='';
const numeric=i=>/^[1-9]\d*$/.test(i);
function selections(src){
  if(!selected.has(src))selected.set(src,new Set());
  return selected.get(src);
}
function box(src,id){
  if(src!=='library'&&!numeric(id))return '';
  return `<input type="checkbox" aria-label="تحديد المود" data-pick="${html(src)}" value="${html(id)}" ${selections(src).has(id)?'checked':''}>`;
}
function activeSource(){
  return current==='subs'?(subTab==='lists'?listKey:subTab):current==='shop'?'shop':'library';
}
function sourceItems(){
  if(current==='shop')return browsing.result?.items||[];
  if(current==='library')return libraryFiltered().map(m=>m.local);
  let entries=subTab==='device'?state.subscriptions.map(m=>({...m.local,title:db.mods[m.local.id]?.local.title||m.local.title})):
    subTab==='account'?(state.cloudVisible?db.cloud?.items||[]:[]):db.lists.find(l=>l.key===listKey)?.items||[];
  return entries.filter(i=>(!app||app===i.app)&&(!status||status===itemStatus(i))&&
    (i.title+' '+i.id+' '+nameOf(i.app)).toLowerCase().includes(query.trim().toLowerCase()));
}
function itemStatus(i){
  return db.mods[i.id]&&!db.mods[i.id].missing||state.subscriptions.some(m=>m.local.id===i.id&&!m.missing)?'present':'remote';
}
function selectionTools(){
  const src=activeSource(),set=selections(src);
  if(!src)return '';
  const available=sourceItems().filter(i=>src==='library'||numeric(i.id));
  if(src==='library'){
    const visible=new Set(available.map(i=>i.id));
    for(const id of set)if(!visible.has(id))set.delete(id);
  }
  const shareable=src!=='library'||!set.size||[...set].every(numeric);
  if(!available.length&&!set.size)return '';
  const all=available.length>0&&available.every(i=>set.has(i.id));
  return `<div class="bulk between wrap"><div class="actions">
   ${btn('toggleAll',all?'إلغاء تحديد الظاهر':current==='shop'?'تحديد الصفحة':'تحديد الكل','check-check','flat compact')}
   <span class="small" dir="ltr">${set.size} / ${available.length}</span>${set.size?btn('unselect','','x','','','مسح التحديد'):''}</div>
   <div class="actions wrap">${src==='library'&&set.size?btn('removeAsk',words[8]+' · '+set.size,'trash-2','compact removeRecords'):''}${shareable&&set.size?btn('shareOpen',label(12),'upload','compact',src):''}${shareable?btn('listName','حفظ القائمة','folder-plus','compact'):''}
   ${!shareable?'':!db.offline?btn('batchAsk','تنزيل المحدد','download','compact primary'):badge('وضع محلي')}</div></div>`;
}
function updateBoxes(){
  for(const x of document.querySelectorAll('[data-pick]')){
    x.checked=selections(x.dataset.pick).has(x.value);
    x.closest('.row,.shopCard')?.classList.toggle('picked',x.checked);
  }
  if($('#selection'))$('#selection').innerHTML=selectionTools();
}
function accountRows(){
  if(subTab==='lists'&&!listKey)return empty('folder','لا توجد قوائم محفوظة','حدّد المودات من الورشة أو المكتبة ثم اختر حفظ القائمة.');
  if(subTab==='account'&&!state.cloudVisible)return empty(state.syncing?'loader-circle':'cloud-download',
    state.syncing?'جارٍ جلب الاشتراكات…':syncError?'تعذّرت المزامنة':'اشتراكات حساب Steam',
    state.syncing?html(syncCount):'سجّل الدخول لمزامنة كل اشتراكاتك بما فيها المودات غير المثبتة، وحفظها على الجهاز.',
    db.offline?btn('localMode','الإعدادات','settings'):state.syncing?'':state.signed?btn('sync','إعادة المحاولة','refresh-cw','secondary'):btn('account','دخول Steam','gamepad-2','primary'));
  const rows=sourceItems(),src=activeSource();
  return rows.map(i=>{
    const present=itemStatus(i)==='present',device=subTab==='device';
    return `<div class="row flex ${selections(src).has(i.id)?'picked':''}">
      ${box(src,i.id)}${thumb(i)}
      <div class="grow"><h3 dir="auto" class="clip" title="${html(i.title)}">${html(i.title)}</h3>
      <small class="clip"><bdi>${html(nameOf(i.app))}</bdi> · ${i.id} · <bdi>${size(i.size)}</bdi> · ${date(i.time)}</small></div>
      ${device?btn('localFolder','','folder-open','',i.id,'فتح مجلد Steam')+btn('copyAsk','نسخ إلى اللعبة','copy','compact secondary',i.id):
         badge(present?'مثبّت':'غير مثبت',present?'good':'')+(!db.offline?btn('shopPreview','','download','',i.id,'معاينة التنزيل'):'')+
         (db.mods[i.id]?btn('detail','','info','',i.id,'التفاصيل'):'')}
    </div>`;
  }).join('')||empty('inbox','لا توجد عناصر مطابقة','غيّر الفلاتر أو حدّث القائمة.');
}
function accountPage(){
  const device=subTab==='device',saved=subTab==='lists',cloud=state.cloudVisible?db.cloud:null;
  if(saved&&!db.lists.some(x=>x.key===listKey))listKey=db.lists[0]?.key||'';
  const active=db.lists.find(l=>l.key===listKey);
  const items=device?state.subscriptions.map(m=>m.local):saved?active?.items||[]:cloud?.items||[];
  const gameIds=[...new Set(items.map(x=>x.app))].sort((x,y)=>nameOf(x).localeCompare(nameOf(y)));
  const tab=(key,name,n)=>btn('subTab',name+'  '+n,null,'compact '+(subTab===key?'secondary':'flat'),key);
  return header(device?btn('refreshLocal','فحص الجهاز','refresh-cw','compact'):saved?(active?btn('listDelete','حذف القائمة','trash-2','compact',listKey):''):
    db.offline?badge('وضع محلي'):state.signed?btn('sync',state.syncing?'جارٍ جلب الاشتراكات…':'مزامنة الحساب','refresh-cw','compact secondary'):accountButton())+
    `<div class="subtabs flex wrap">${tab('account','حساب Steam',cloud?.items.length||0)}${tab('device','على الجهاز',state.subscriptions.length)}${tab('lists','قوائمي',db.lists.length)}</div>
    ${saved&&active?`<div class="between wrap"><select id="listSelect">${db.lists.map(l=>option(l.key,l.name,listKey)).join('')}</select><small>${date(active.saved,true)} · ${active.items.length} مود</small></div>`:
     device?'<p>هذه ملفات مكتبة Steam المثبّتة على هذا الجهاز. يمكنك نسخها دون اتصال.</p>':
     !saved?`<div class="between wrap"><small id="syncStatus">${state.syncing?html(syncCount):syncError?'تعذّرت المزامنة. احتُفظ بآخر قائمة مكتملة.':cloud?'آخر مزامنة · '+date(cloud.synced,true):''}</small>
     ${db.offline?'':btn('onlineSubscriptions','فتح في المتصفح','external-link','flat compact',app)}</div>`:''}
    ${items.length?`<div class="toolbar"><label class="inset grow">${icon('search')}<input type="search" id="query" value="${html(query)}" placeholder="اسم المود أو رقمه"></label>
    <select id="appFilter">${option('','كل الألعاب',app)}${gameIds.map(id=>option(id,nameOf(id),app)).join('')}</select>
    ${device?'':`<select id="status">${option('','كل الحالات',status)}${option('remote','غير مثبت',status)}${option('present','مثبّت',status)}</select>`}</div>`:''}
    <div id="selection">${selectionTools()}</div><div id="rows" class="col list">${accountRows()}</div>`;
}
function libraryFiltered(){
  return mods.filter(m=>filter(m.local)&&(status==='missing'?m.missing:!m.missing&&(!status||m.source===status||(status==='update'&&m.update))));
}
function languagePanel(){
  return panel('globe','لغة الواجهة','تُحفظ اللغة على هذا الجهاز وتعمل دون اتصال.',`<select id="language" dir="auto" aria-label="Language">${Object.entries(state.languages).sort(([a],[b])=>({en:0,ar:1}[a]??2)-({en:0,ar:1}[b]??2)).map(([key,name])=>option(key,db.language==='ar'?new Intl.DisplayNames(['ar'],{type:'language'}).of(key):name,db.language)).join('')}</select>`);
}
function resetPanel(){
  return panel('rotate-ccw','تهيئة بيانات البرنامج','يحذف الإعدادات والسجل والقوائم والجلسة وملفات التخزين المؤقت ثم يغلق البرنامج. لا يحذف المودات أو النسخ الاحتياطية.',btn('resetAsk','تهيئة البيانات','trash-2','compact red'));
}
async function listsAction(action,id){
  const src=activeSource(), set=selections(src);
  const chosen=()=>{if(!set.size)throw Error('حدّد مودًا واحدًا على الأقل.');return [...set];};
  switch(action){
    case 'subTab':subTab=id;go('subs');break;
    case 'sync':if(!state.syncing){syncCount='';syncError=false;await call(action);}break;
    case 'toggleAll':{
      const items=sourceItems().filter(i=>src==='library'||numeric(i.id)),all=items.every(i=>set.has(i.id));
      items.forEach(i=>all?set.delete(i.id):set.add(i.id));updateBoxes();break;
    }
    case 'missingRows':selected.delete('library');go('library',app||'*',status==='missing'?'':'missing');break;
    case 'restoreMods':await call(action,{id:app});break;
    case 'removeAsk':case 'removeMissing':{
      const ids=action==='removeMissing'?missingRows(app).map(m=>m.local.id):chosen();
      const missingOnly=ids.every(k=>db.mods[k]?.missing);
      removeRequest={id:app,ids,missingOnly,approved:true};
      dialog(words[8],`<h3>${html(app?nameOf(app):'كل الألعاب')} · ${ids.length}</h3>
        <div class="scroll col">${ids.slice(0,5).map(k=>`<bdi class="clip">${html(db.mods[k]?.local.title)}</bdi>`).join('')}${ids.length>5?'…':''}</div>
        <p>${words[9]}</p>`,btn('removeMods',words[8],'trash-2','removeRecords'));break;
    }
    case 'removeMods':{
      if(!removeRequest)return;
      const n=await call(action,removeRequest);removeRequest=null;
      set.clear();popup.close();if(status==='missing'&&!missingRows(app).length)status='';render();toast(words[8]+' · '+n);break;
    }
    case 'unselect':set.clear();updateBoxes();break;
    case 'listName':dialog('حفظ القائمة',`<p>${chosen().length} مود · سيُحفظ الاسم والرقم واللعبة وتاريخ الإصدار للتصفح دون اتصال. لا يشمل ذلك ملفات المود.</p>
      <input id="listTitle" maxlength="80" placeholder="اسم القائمة">`,btn('saveList','حفظ','check','primary'));$('#listTitle').focus();break;
    case 'saveList':{
      listKey=await call('saveList',{source:src,ids:chosen(),name:$('#listTitle').value});set.clear();subTab='lists';go('subs');break;
    }
    case 'listDelete':dialog('حذف القائمة','<p>ستُحذف القائمة المحفوظة فقط. ستبقى ملفات المودات واشتراكات Steam.</p>',btn('deleteList','حذف القائمة','trash-2','red',id));break;
    case 'deleteList':await call(action,{id});selected.delete(id);listKey='';go('subs');break;
    case 'batchAsk':dialog('تنزيل المحدد',`<h3>${chosen().length} مود</h3><p>سيُضاف أحدث إصدار متاح من كل مود إلى قائمة التنزيل. تُستخدم مجلدات الألعاب المحفوظة، مع نسخ احتياطي قبل تحديث المودات التي يديرها البرنامج.</p>
     <small>${state.signed?'حساب Steam':'تنزيل كضيف'}</small>`,btn('downloadList','تأكيد التنزيل','download','primary'));break;
    case 'downloadList':{
      batch=await call(action,{source:src,ids:chosen()});showPreview();break;
    }
    case 'resetAsk':
      dialog('تهيئة بيانات البرنامج',`<div class="infoline">سيُغلق البرنامج وتُحذف كل بياناته المحلية. لا يمكن التراجع عن هذه العملية.</div><p>ستبقى المودات والنسخ الاحتياطية وملف التشغيل. ستحتاج إلى تحديد المجلدات المخصصة وتسجيل الدخول من جديد. قد تظهر المودات المثبّتة بعد فحص الجهاز مجددًا.</p>
        <label class="pref flex"><input type="checkbox" id="resetUnderstood">${label(83)}</label>`,
        btn('resetData','مسح البيانات والإغلاق','trash-2','red'));
      $('dialog [data-act=resetData]').disabled=true;break;
    case 'resetData':await call(action,{value:$('#resetUnderstood').checked});break;
    default:await flowAction(action,id);
  }
}
document.addEventListener('change',e=>{
  const el=e.target;
  if(el.dataset.pick){
    const set=selections(el.dataset.pick);el.checked?set.add(el.value):set.delete(el.value);updateBoxes();
  }
  if(el.id==='listSelect'){listKey=el.value;go('subs');}
  if(el.id==='language'){
    const draft=db.setupDone?null:Object.fromEntries([...document.querySelectorAll('.onboard [data-switch]')].map(x=>[x.dataset.switch,x.checked]));
    call('language',{id:el.value,draft,theme:db.theme,accent:db.accent,pictures:$('#pictures')?.value}).catch(error);
  }
});
document.addEventListener('DOMContentLoaded',()=>{
 document.querySelector('dialog').addEventListener('close',()=>{
   clearInterval(countdown);
   if(scanning)call('stopScan').catch(()=>{});
 });
});
