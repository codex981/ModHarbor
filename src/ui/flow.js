"use strict";
const label=k=>terms[k];
function prefRow(key,title,value,text=''){
 return `<label class="pref between"><span><b>${html(title)}</b>${text?`<small>${html(text)}</small>`:''}</span><input type="checkbox" data-switch="${key}" ${value?'checked':''}></label>`;
}
function firstVisit(){
 return `<section class="onboard col"><div class="flex brand"><div class="mark">${icon('anchor')}</div><span>Mod<span>Harbor</span></span></div>
 <div><h1>${label(0)}</h1><p>${label(1)}</p></div>
 ${languagePanel()}${themes()}<h3>${label(2)}</h3><div class="setupPrefs">
 ${prefRow('lite',label(3),db.lite,label(4))}
 ${pictures()}${prefRow('findGames',label(5),db.findGames,label(60))}${prefRow('alerts',label(58),db.alerts,label(59))}
 ${prefRow('check','فحص المودات عند التشغيل',db.checkOnStart,label(61))}
 ${prefRow('updates','تنزيل تحديثات البرنامج تلقائيًا',db.autoApp,label(62))}
 ${prefRow('compatibility',label(8),db.compatibility,label(9))}
 ${prefRow('offline','الوضع المحلي',db.offline,label(63))}</div>
 ${btn('startWorkspace',words[2],'check','primary')}</section>`;
}
function appearance(){
 return `<section class="panel col"><h3>${label(7)}</h3>
 ${themes()}
 <div class="setupPrefs">${prefRow('lite',label(3),db.lite,label(4))}${pictures()}${prefRow('findGames',label(5),db.findGames,label(60))}${prefRow('alerts',label(58),db.alerts,label(59))}
 ${prefRow('compatibility',label(8),db.compatibility,label(9))}</div>
 <div class="actions wrap">${btn('scanAll','فحص الجهاز','folder-search','compact')+btn('scanDeep',label(74),'search','compact flat')+btn('discover',label(5),'folder-search','compact')+btn('transfer',label(10),'folder-open','compact')+btn('security',label(11),'shield-check','compact')}</div></section>`;
}
function sharing(){
 return btn('shareOpen',label(12),'upload','compact secondary')+btn('receive',label(13),'download','compact');
}
function gameHub(){
 return header(menuActions()+btn('transfer',label(10),'folder-open','compact')+btn('add','إضافة لعبة','plus','compact primary'))+
 `<section class="panel between wrap"><div><h2>اختر لعبة</h2><small>${games.length} · ${label(14)}</small></div>
 <div class="actions wrap"><select id="appFilter" aria-label="اختر لعبة">${option('','اختر لعبة','')}${games.map(g=>option(g.id,g.name,'')).join('')}</select>
 ${btn('allGames','كل الألعاب','layers-3','compact')}</div></section>
 <div class="section between wrap"><h2>ألعابي</h2><div class="actions wrap">${sharing()}</div></div>
 <div class="games">${games.map(gameCard).join('')}</div>`;
}
function unknown(m){return m.source==='manual'&&!m.missing&&(!numeric(m.local.id)||m.unavailable||m.local.title.startsWith('Workshop'+' #'));}
function identityTools(id){
 const list=gameMods(id).filter(unknown);
 return `<div class="between wrap extraLine"><div class="actions wrap">${list.length?btn('inspect',label(15)+' · '+list.length,'search','compact secondary'):''}
 ${id?btn('writeIndex',label(16),'hard-drive','compact',id):''}</div><div class="actions wrap">${sharing()}</div></div>`;
}
function versionWarning(i){
 const version=db.games[i.app]?.gameVersion, tags=i.versions||[];
 return db.compatibility&&(i.incompatible||!!version&&tags.length&&!tags.some(t=>t===version||t.startsWith(version+'.')||version.startsWith(t+'.')));
}
function reviewNotes(){
 let rows=batch.items.filter(i=>versionWarning(i)||batch.warnings?.includes(i.id));
 return `<div class="between wrap"><div class="actions">${btn('previewAll','تحديد الكل','check-check','compact')+btn('previewNone','مسح التحديد','x','compact')}</div><small>${batch.items.length} مود</small></div>
 ${rows.length?`<div class="notice">${label(17)}<small>${rows.map(i=>html(i.title)+' · '+html(db.games[i.app]?.gameVersion||'?')+' / '+html(i.versions?.join(', ')||'Steam')).join('<br>')}</small></div>`:''}
 ${batch.dependencies?.length?`<div class="notice">${label(18)} · ${batch.dependencies.length}
 <small>${batch.dependencies.map(id=>'#'+id).join(', ')} ${batch.unresolved?(' · '+batch.unresolved+' غير متاح'):''}</small></div>`:''}
 ${batch.incomplete?`<small>${label(42)}</small>`:''}`;
}
function paging(o,r){
 return `<div class="between section wrap"><h3>${r.total.toLocaleString()} نتيجة</h3>
 <div class="actions">${o.page>1?btn('prevShop','السابق','chevron-right','compact'):''}<small>صفحة ${o.page} / ${Math.max(1,Math.ceil(r.total/18))}</small>${r.total>o.page*18?btn('nextShop','التالي','chevron-left','compact'):''}</div></div>`;
}
function meter(){
 const t=state.transfer;
 const clock=s=>s==null?'—':Math.floor(s/60)+':'+String(s%60).padStart(2,'0');
 const retry=state.retrySeconds>0?`<div class="between wrap"><small>${label(129)} <b id="delay">${state.retrySeconds}</b></small>${btn('retryNow',label(102),'refresh-cw','compact')}</div>`:'';
 if(!t)return `<progress class="meter"></progress>${retry}`;
 return `<progress class="meter" max="100" value="${t.percent}"></progress><div class="between statline wrap"><b>${t.percent}%</b><bdi>${size(t.done)} / ${size(t.total)}</bdi><span>${label(99)} · ${size(t.bytesPerSecond)}/${db.language==='ar'?'ث':'s'}</span><span>${label(98)} · <bdi>${clock(state.paused?null:t.seconds)}</bdi></span><span>${label(143)} · <bdi>${clock(t.elapsed)}</bdi></span></div>${retry}`;
}
function shareDialog(src,manual){
 if(!manual&&!src){pickGameShare(current==='library'?app:'');return;}
 const scope=src||(current==='library'?'library':'');
 const ids=manual||(scope?[...selections(scope)]:[]);
 const collection=ids.length?ids:gameMods(current==='library'?app:'').map(m=>m.local.id).filter(numeric);
 if(!collection.length)throw Error('لا توجد روابط للتصدير.');
 sharingIds=collection;
 dialog(label(12),`<h3>${collection.length} مود</h3><p>${label(19)}</p>
  <div class="shareChoices">${btn('shareCopy',label(20),'link-2','secondary','single')+btn('shareCopy',label(21),'copy','','ids')+btn('shareCopy','روابط المودات','copy','','links')}</div>
  <hr><div class="actions wrap"><select id="shareType">${option('links','روابط المودات','links')+option('ids',label(117),'links')+option('single',label(20),'links')}</select>${btn('shareFile',label(116),'file-text','', 'file')}</div>
  <small>${label(22)}</small>`);
}
let sharingIds=[],inspection=0;
function received(){
 dialog(label(13),`<p>${label(22)}</p><textarea id="many" autocomplete="off" dir="ltr" placeholder="123,456">${html(draft)}</textarea>
 <div class="actions wrap">${btn('receivePaste','لصق من الحافظة','clipboard-paste','secondary')+btn('import','استيراد من ملف نصي','file-text','flat')}</div>`,btn('preview','معاينة','arrow-left','primary'));
 $('#many').focus();
}
function matchPicker(key=''){
 const list=gameMods(app).filter(unknown);
 if(!list.length){popup.close();return;}
 const id=key||list[0].local.id,m=db.mods[id];
 dialog(label(15),`<select class="wide" id="matchLocal">${list.map(x=>option(x.local.id,x.local.title,id)).join('')}</select>
 ${pathBox(m.path)}<p>${label(23)}</p>
 <div class="actions wrap">${btn('autoSearch',label(24),'search','compact secondary',id)}<input class="grow" id="matchText" placeholder="اسم المود أو رقمه">${btn('searchMatch','بحث','search','compact',id)}</div>
 <div id="offers" class="col"></div>`);
}
async function candidates(id,term){
 const request=++inspection,out=$('#offers');
 out.innerHTML='جارٍ الفحص…';
 const offers=await call('match',{id,text:term});
 if(request!==inspection||!out.isConnected)return;
 out.innerHTML=offers.map((m,n)=>`<label class="row flex"><input type="radio" name="offer" value="${m.item.id}" ${n===0?'checked':''}>${thumb(m.item)}
 <div class="grow"><h3 dir="auto">${html(m.item.title)}</h3><small>Steam #${m.item.id} · ${size(m.item.size)}</small>
 <div class="flex wrap">${[m.name&&label(25),m.file&&label(26),m.size&&label(27),m.sample&&label(28)].filter(Boolean).map(x=>badge(x,'good')).join('')}</div></div>
 ${btn('workshop','','external-link','',m.item.id,'صفحة الورشة')}</label>`).join('')||'<p>لا توجد نتائج مطابقة</p>';
 if(offers.length)out.innerHTML+=btn('linkAsk',label(29),'link-2','primary',id);
}
function changePrompt(id,path){
 const g=db.games[id],old=(id==='294100'&&state.repairPath)||root(id);
 const local=gameMods(id).filter(m=>!m.missing&&m.source!=='steam'&&m.path.slice(0,m.path.lastIndexOf('\\')).toLowerCase()===old.replace(/\\+$/,'').toLowerCase());
 const manual=local.filter(m=>m.source==='manual'&&!(id==='294100'&&state.repairPath));
 dialog(label(14),`<h3>${html(g.name)}</h3>${destination(id)}<small>${label(82)}</small>${pathBox(path)}
  <label class="flex"><input id="moveFiles" type="checkbox" checked>${label(30)} · ${local.filter(m=>m.source==='managed').length}</label>
  ${manual.length?`<details><summary>${label(31)} · ${manual.length}</summary><button data-act="manualAll" class="flat compact">تحديد الكل</button>
  <div class="scroll col">${manual.map(m=>`<label class="flex"><input type="checkbox" class="moveManual" value="${m.local.id}"><bdi>${html(m.local.title)}</bdi></label>`).join('')}</div></details>`:''}
  <p>${label(32)}</p>`,btn('applyPath','حفظ','check','primary',id));
}
let clearRequest;
async function flowAction(action,id){
 switch(action){
  case 'startWorkspace':{
    const settings=Object.fromEntries([...document.querySelectorAll('[data-switch]')].map(x=>[x.dataset.switch,x.checked]));
    await call('setup',{...settings,pictures:$('#pictures').value,theme:db.theme,accent:db.accent});break;
  }
  case 'accent':case 'theme':await themeChange(action,id);break;
  case 'security':dialog(label(11),`<div class="notice">${label(33)}</div><p>${label(34)}</p><p>${label(35)}</p><p>${label(36)}</p>`);break;
  case 'allGames':go('library','*');break;
  case 'shareOpen':shareDialog(id);break;
  case 'shareCopy':case 'shareFile':
    if(await call('share',{kind:id==='file'?$('#shareType').value:id,destination:id==='file'?'file':'copy',ids:sharingIds})){
     popup.close();toast(id==='file'?'حُفظت روابط المودات':label(37));
    }break;
  case 'receive':received();break;
  case 'receivePaste':$('#many').value=await call('paste');break;
  case 'previewAll':case 'previewNone':
    document.querySelectorAll('dialog .item').forEach(x=>x.checked=action==='previewAll');updateTotal();break;
  case 'inspect':matchPicker(id);if($('#matchLocal'))await candidates($('#matchLocal').value,'');break;
  case 'autoSearch':await candidates(id,'');break;
  case 'searchMatch':await candidates(id,$('#matchText').value);break;
  case 'linkAsk':{
    const target=$('[name=offer]:checked'), row=target.closest('.row');
    dialog(label(29),`<h3>${html(db.mods[id].local.title)}</h3>${pathBox(db.mods[id].path)}
     <div class="notice"><bdi>${html(row.querySelector('h3').textContent)}</bdi> · Steam #${target.value}</div>
     <p>${label(38)}</p><input type="hidden" id="approvedId" value="${target.value}">`,btn('approveMatch',label(29),'check','primary',id));break;
  }
  case 'approveMatch':{
    const indexed=await call(action,{id,approved:true,target:$('#approvedId').value});popup.close();
    toast(indexed?'تم':label(39),!indexed);break;
  }
  case 'historyAsk':{
    const h=db.history[Number(id)];
    clearRequest={id:h?.item.id||'',index:Number(id),time:String(h?.date||''),approved:true};
    dialog(h?label(40):label(41),`<h3>${html(h?.item.title||'سجل التنزيلات')}</h3><p>${label(43)}</p>`,btn('historyDo',h?label(40):label(41),'trash-2','red'));break;
  }
  case 'historyDo':await call('clearHistory',clearRequest);popup.close();break;
  case 'writeIndex':{
    const result=await call(action,{id});toast(label(16)+' · '+result.recorded+(result.failed?' / '+label(39)+' · '+result.failed:''),!!result.failed);break;
  }
  case 'transfer':case 'discover':{
    const n=await call(action);if(n!==null)toast(label(action==='transfer'?10:5)+' · '+n);break;
  }
  case 'manualAll':document.querySelectorAll('.moveManual').forEach(x=>x.checked=true);break;
  case 'applyPath':{
    const manual=[...document.querySelectorAll('.moveManual:checked')].map(x=>x.value);
    const back=popup.dataset.back==='yes';
    await call(action,{id,move:$('#moveFiles').checked,manual});config(id,back);break;
  }
  case 'gameVersion':await call(action,{id,value:$('#versionNumber').value});config(id,popup.dataset.back==='yes');break;
  default:await extras(action,id);
 }
}
document.addEventListener('change',e=>{
 const el=e.target;
 if(el.id==='matchLocal')matchPicker(el.value);
 if(el.dataset.switch&&db.setupDone)call('preference',{id:el.dataset.switch,value:el.checked}).catch(error);
 if(el.id==='hoverSelect')call('hoverSelect',{value:el.checked}).catch(error);
});
let hoverTimer;
document.addEventListener('pointerover',e=>{
 const card=e.target.closest('.shopCard');
 if(!card||!db?.hoverSelect||e.pointerType==='touch'||e.target.closest('button,input,label'))return;
 clearTimeout(hoverTimer);
 hoverTimer=setTimeout(()=>{
  const box=card.querySelector('[data-pick]');
  if(card.isConnected&&card.matches(':hover')&&!popup.open&&!box.checked)box.click();
 },550);
});
document.addEventListener('pointerout',()=>clearTimeout(hoverTimer));
document.addEventListener('scroll',()=>clearTimeout(hoverTimer),true);
document.addEventListener('click',e=>{
 const card=e.target.closest('.shopCard');
 if(card&&!e.target.closest('button,input,label'))card.querySelector('[data-pick]').click();
});
