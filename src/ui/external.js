"use strict";
const externalSites=['Thunderstore','GameBanana','ModDB','Nexus Mods','CurseForge','SMAPI','BepInEx','SKSE','Hollow Knight Modding API'];
const loaderPacks={
 '892970':['BepInExPack · Valheim','https://thunderstore.io/c/valheim/p/denikson/BepInExPack_Valheim/'],
 '1966720':['BepInExPack · Lethal Company','https://thunderstore.io/c/lethal-company/p/BepInEx/BepInExPack/'],
 '1030300':['BepInExPack · Silksong','https://thunderstore.io/c/hollow-knight-silksong/p/silksong_modding/BepInExPack_Silksong/']
};
let externalGame='',externalFolder='',externalText='',externalToken='',externalBusy=false,saveLater=false,providerStatus='';
let indexTerm='',indexOffset=0;
const externalReceipts=[],feeds=new Map();
function setExternalGame(id){
 externalGame=id;externalFolder='';indexTerm='';indexOffset=0;externalText='';saveLater=false;render();
}
function externalName(id){
 return gameOptions(true).find(g=>g.id===id)?.name||'Steam #'+id;
}
function externalRoot(){
 return externalFolder||state.gameRoots[externalGame]||'';
}
function externalFeed(){
 const rows=feeds.get(externalGame);
 if(!rows)return '';
 const q=indexTerm.trim().toLowerCase();
 const items=q?rows.filter(r=>(r.name+' '+r.label+' '+r.description).toLowerCase().includes(q)):rows;
 const pages=Math.max(1,Math.ceil(items.length/20));
 const page=Math.max(0,Math.min(indexOffset,pages-1));
 const nav=`<div class="between wrap"><b>${items.length} · ${page+1} / ${pages}</b><div class="actions">
  ${page?btn('extPage','السابق','arrow-left','compact',String(page-1)):''}
  ${page+1<pages?btn('extPage','التالي','arrow-right','compact',String(page+1)):''}</div></div>`;
 return nav+`<div class="feedRows">${items.slice(page*20,page*20+20).map(r=>`<article class="row flex wrap">
  <div class="grow"><h3 dir="auto">${html(r.label)} <small dir="ltr">v${html(r.version)}</small></h3>
  <small dir="auto">${html(r.description)}</small>
  ${r.deps.length?`<details><summary>${label(18)} · ${r.deps.length}</summary><div class="actions wrap">${r.deps.map(externalDependency).join('')}</div></details>`:''}</div>
  ${btn('extIndexFile',saveLater||!externalRoot()?words[27]:label(69),'download','compact secondary',String(r.index))}
 </article>`).join('')||empty('search','لا توجد نتائج لهذه اللعبة','غيّر كلمات البحث أو اختر لعبة أخرى.')}</div>`+nav;
}
function savedPackages(){
 const packages=db.packages.filter(p=>!externalGame||p.app===externalGame);
 if(!packages.length)return '';
 return `<section class="panel col external"><h3>${words[28]} · ${packages.length}</h3>
 <div class="scroll col">${packages.map(p=>`<div class="row flex wrap"><div class="grow"><b dir="auto">${html(p.title)}</b>
 <small dir="auto">${html(p.game)} · ${size(p.size)} · ${date(p.date,true)}</small></div>
 ${p.app===externalGame&&externalRoot()?btn('extSaved',words[18],'package-check','compact secondary',p.id):btn('extSelectSaved',p.app===externalGame?label(125):'اختيار','folder-open','compact',p.app)}
 ${btn('extDelete','','trash-2','compact red',p.id,words[31])}</div>`).join('')}</div></section>`;
}
function externalProviderStatus(m){
 providerStatus=m.providerStatus==='downloading'?label(111):m.providerStatus==='saved'?label(104)+' · '+externalName(m.game):'';
 if($('#providerStatus'))$('#providerStatus').textContent=providerStatus;
}
function externalPage(){
 const path=externalRoot(),pack=loaderPacks[externalGame],index=feeds.get(externalGame);
 const supported=knightGames.some(g=>g.id===externalGame);
 const previous=db.externalLog.filter(r=>r?.title&&!externalReceipts.some(x=>x.id===r.id));
 const site=i=>btn('extSite',externalSites[i],'external-link','compact flat',String(i));
 const quick=knightGames.map(g=>btn('extQuick',g.name,'gamepad-2','compact '+(g.id===externalGame?'secondary':'flat'),g.id)).join('');
 return header(db.offline?checkButton():'')+`<section class="panel col external">
    <div class="between wrap"><h3>${label(125)}</h3>${badge('ZIP / DLL · 256 MiB')}</div>
    <div class="flex wrap"><select id="extGame" class="grow" aria-label="${label(125)}">
    ${option('',externalFolder?label(125):label(114),externalGame)}${gameDropdown(true,externalGame)}</select>
    ${btn('catalogGame',words[26],'search','secondary')}
    ${btn('extFolder','اختيار مجلد','folder-open','compact')}</div>
    <div class="actions wrap">${quick}</div>
    ${path?pathBox(path):''}
    ${externalGame?`<label class="flex"><input type="checkbox" id="extLater" ${!path||saveLater?'checked':''} ${!path?'disabled':''}>${words[27]}</label>`:''}
    ${externalGame==='367520'?`<small>${label(18)} · Hollow Knight Modding API</small>`:''}
    ${db.offline?'':`<div class="actions wrap">${supported?btn('extIndex',words[29]+' · '+(externalGame==='367520'?'ModLinks':'Thunderstore'),'layers-3','primary compact'):''}${pack?btn('extLoader',pack[0],'download','secondary compact'):''}${externalGame==='367520'?site(8):''}${[5,6,7].map(site).join('')}</div>`}
  </section>
  <section class="panel col external">
    ${db.offline?'':`<div class="actions wrap">${[3,2,4].map(i=>btn('extPortal',externalSites[i],'globe','secondary',String(i))).join('')}</div>
    <small>${words[30]}</small><div id="providerStatus" role="status">${html(providerStatus)}</div>
    <div class="flex wrap"><label class="inset grow">${icon('link-2')}<input id="externalLink" maxlength="4096" dir="ltr" value="${html(externalText)}" placeholder="https://…">${btn('extPaste','','clipboard-paste','','','لصق من الحافظة')}</label>
      ${btn('extSearch',label(69),'download','primary')}</div>
      <details><summary>فتح في المتصفح</summary><div class="actions wrap">${[0,1,2,3,4].map(site).join('')}</div></details><hr>`}
    <div class="between wrap"><h3>${label(26)}</h3><div class="actions wrap">${btn('extRecent','ZIP · '+label(93),'history','compact')}${btn('extLocal','ZIP / DLL','folder-open','secondary')}</div></div>
    <small dir="ltr">Unity · BepInEx · MelonLoader · SMAPI · Skyrim · Fallout · World of Warcraft · Unreal Engine</small>
    <div id="externalStatus" role="status">${externalBusy?label(152):''}</div>
  </section>
  ${savedPackages()}
  ${!db.offline&&index?`<section class="panel col external" id="externalCatalog"><div class="between wrap"><h3 dir="auto">${html(externalName(externalGame))}</h3><label class="inset grow">${icon('search')}<input id="indexTerm" type="search" placeholder="بحث" value="${html(indexTerm)}"></label></div>
   <div id="feedResults">${externalFeed()}</div></section>`:''}
  ${previous.length?`<section class="panel col external"><div class="between wrap"><h3>${pages.history[0]}</h3>${btn('extClearAsk',label(41),'trash-2','compact red')}</div><div class="scroll col">${previous.map(r=>`<div class="row"><b dir="auto">${html(r.title)}</b><small>${date(r.date,true)} · ${html(r.kind)} · ${html(r.count)}</small>${pathBox(r.root)}</div>`).join('')}</div></section>`:''}
  ${externalReceipts.length?`<section class="panel col"><h3>${label(130)}</h3>${externalReceipts.map(r=>`<div class="row flex wrap"><div class="grow"><b dir="auto">${html(r.title)}</b>${pathBox(r.root)}</div>${btn('extUndo',words[19],'rotate-ccw','compact',r.id)}</div>`).join('')}</section>`:''}`;
}
function externalProgress({received,total}){
 const el=$('#externalStatus');
 if(el)el.textContent=[label(111),size(received),total?'/ '+size(total)+' · '+Math.floor(received*100/total)+'%':''].join(' ');
}
function externalDependency(dep){
 const entry=feeds.get(externalGame)?.find(x=>x.name===dep);
 if(entry)return btn('extIndexFile',dep,'download','compact',String(entry.index));
 return /^\w+-\w+-\d+\.\d+\.\d+$/.test(dep)?btn('extDep',dep,'download','compact',dep):badge(dep);
}
function externalPreview(p){
 externalToken=p.token;
 dialog(words[15],`<h3 dir="auto">${html(p.title)}</h3><div class="between wrap">${badge(p.kind,'good')}<b>${p.paths.length} · ${size(p.size)}</b></div>
 <b>${label(82)}</b>${pathBox(p.target)}
 ${p.deps.length?`<b>${label(18)}</b><div class="actions wrap">${p.deps.map(externalDependency).join('')}</div>`:''}
 <details><summary>${label(26)} · ${p.paths.length}</summary><pre dir="ltr" class="extPaths">${html(p.paths.join('\n'))}</pre></details>
 <label class="row flex"><input type="checkbox" id="extConsent"><span>${icon('shield-check')} ${html(words[20])}</span></label>`,
 btn('extInstall',words[18],'check','primary',p.token));
 const checkbox=$('#extConsent'),ok=$('[data-act=extInstall]');
 ok.disabled=true;
 checkbox.onchange=()=>ok.disabled=!checkbox.checked;
}
async function externalAction(action,id){
 if(externalBusy)throw Error(words[25]);
 if(action==='extQuick'){setExternalGame(id);return;}
 if(action==='extSelectSaved'){
  if(externalGame!==id){setExternalGame(id);return;}
  return externalAction('extFolder','');
 }
 if(action==='extDelete')return dialog(words[31],`<p>${html(db.packages.find(p=>p.id===id)?.title)}</p><p>${label(124)}</p>`,btn('extRemoveSaved',words[2],'trash-2','red',id));
 if(action==='extRemoveSaved'){await call(action,{id,approved:true});popup.close();return;}
 if(action==='extPage'){
  indexOffset=Number(id);$('#feedResults').innerHTML=externalFeed();$('#externalCatalog').scrollIntoView();return;
 }
 if(action==='extPortal'){
   if(!externalGame)return pickCatalogGame();
   return call('extPortal',{id:externalGame,gameName:externalName(externalGame),site:Number(id)});
 }
 if(action==='extIndex'){
   const game=externalGame;
   externalBusy=true;
   try{
     if(!feeds.has(game))feeds.set(game,await call('extIndex',{id:game}));
     if(game===externalGame&&current==='external'){
       indexTerm='';indexOffset=0;externalBusy=false;render();$('#externalCatalog')?.scrollIntoView();
     }
   }finally{externalBusy=false;}
   return;
 }
 if(action==='extClearAsk')return dialog(label(41),'<p>'+html(label(43))+'</p>',btn('extClearLog',label(41),'trash-2','red'));
 if(action==='extClearLog'){await call(action,{approved:true});popup.close();return;}
 if(action==='extSite')return call(action,{id});
 if(action==='extPaste'){externalText=(await call('paste')).trim().slice(0,4096);$('#externalLink').value=externalText;return;}
 if(action==='extFolder'){
   const game=externalGame,path=await call(action,{id:game});if(path&&game===externalGame){externalFolder=path;saveLater=false;render()}return;
 }
 if(action==='extUndo'){
   dialog(words[19],`<h3 dir="auto">${html(externalReceipts.find(r=>r.id===id)?.title)}</h3>`,btn('extUndoOk',words[19],'rotate-ccw','red',id));
   return;
 }
 if(action==='extUndoOk'){
   await call('extUndo',{id});const i=externalReceipts.findIndex(r=>r.id===id);if(i>=0)externalReceipts.splice(i,1);
   popup.close();render();return;
 }
 if(action==='extInstall'){
   if(!$('#extConsent')?.checked || externalToken!==id)return;
   const installed=await call(action,{id,accepted:true});
   externalToken='';
   externalReceipts.unshift(installed);popup.close();render();return;
 }
 const game=externalGame;
 if(!game&&!externalFolder)return pickCatalogGame();
 if(action==='extRecent'){
    const files=await call('extRecent');
    if(current!=='external'||game!==externalGame)return;
    if(!files.length)return externalAction('extLocal','');
    dialog('ZIP · '+label(93),`<div class="scroll col">${files.map((f,i)=>`<div class="row flex wrap"><div class="grow"><b dir="auto">${html(f.name)}</b><small>${size(f.size)} · ${date(f.time,true)}</small></div>${btn('extFromDownloads','معاينة','folder-open','secondary compact',String(i))}</div>`).join('')}</div>`);
    return;
 }
 externalBusy=true;
 try{
    let index=Number(id),requirements=action==='extIndexFile'?feeds.get(game)?.[index]?.deps||[]:[];
    const gameName=externalName(game);
    if(action==='extDep'){
      const [author,name,version]=id.split('-');
      id=`https://thunderstore.io/package/${author}/${name}/${version}/`;
    }
    if(popup.open)popup.close();
    if($('#externalStatus'))$('#externalStatus').textContent=label(152);
    if(['extSearch','extLoader','extDep'].includes(action)){
       const text=action==='extLoader'?loaderPacks[game][1]:action==='extDep'?id:externalText;
       const list=await call('extCatalog',{text,id:game,gameName});
       if(action==='extSearch'&&text.includes('?')){externalText='';if($('#externalLink'))$('#externalLink').value='';}
       if(list.browser)return;
       if(current!=='external'||game!==externalGame)return;
       if(list.length>1){dialog(label(69),`<div class="scroll col">${list.map((file,i)=>btn('extFile',file.title,'download','secondary',String(i))).join('')}</div>`);return;}
       index=0;requirements=list[0]?.deps||[];
    }
    let p;
    try{p=await call('extPrepare',{id:game,gameName,manual:!!externalFolder,later:!!game&&(saveLater||!externalRoot()),saved:action==='extSaved'?id:'',entry:action==='extIndexFile'?index:null,local:action==='extLocal',index,recent:action==='extFromDownloads'?index:null});
    }catch(e){
      if(requirements.length&&e.message.startsWith(words[23])&&current==='external'){
        dialog(label(18),`<p>${html(e.message)}</p><div class="actions wrap">${requirements.map(externalDependency).join('')}</div>`);return;
      }
      throw e;
    }
    if(p?.saved){
      toast(words[28]+' · '+p.saved.title);
      if(current==='external'&&game===externalGame)render();return;
    }
    if(p){
      if(current!=='external'||game!==externalGame||popup.open)await call('extDiscard',{id:p.token});
      else externalPreview(p);
    }
 }finally{
    externalBusy=false;
    if($('#externalStatus'))$('#externalStatus').textContent='';
 }
}
document.addEventListener('change',e=>{
 if(e.target.id==='extGame')setExternalGame(e.target.value);
 if(e.target.id==='extLater'){saveLater=e.target.checked;render();}
});
document.addEventListener('input',e=>{if(e.target.id==='externalLink')externalText=e.target.value;
 if(e.target.id==='indexTerm'){indexTerm=e.target.value;indexOffset=0;$('#feedResults').innerHTML=externalFeed();}});
document.addEventListener('keydown',e=>{if(e.key==='Enter'&&e.target.id==='externalLink')$('[data-act=extSearch]')?.click();});
document.addEventListener('DOMContentLoaded',()=>document.querySelector('dialog').addEventListener('close',()=>{
 if(externalToken&&!popup.open){call('extDiscard',{id:externalToken}).catch(()=>{});externalToken='';}
}));
