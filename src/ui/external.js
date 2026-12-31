"use strict";
const externalSites=['Thunderstore','GameBanana','ModDB','Nexus Mods','CurseForge','SMAPI','BepInEx','SKSE'];
const loaderPacks={
 '892970':['BepInExPack · Valheim','https://thunderstore.io/c/valheim/p/denikson/BepInExPack_Valheim/'],
 '1966720':['BepInExPack · Lethal Company','https://thunderstore.io/c/lethal-company/p/BepInEx/BepInExPack/']
};
let externalGame='',externalFolder='',externalText='',externalToken='',externalBusy=false;
const externalReceipts=[];
function externalPage(){
 const options=games.filter(g=>state.gameRoots?.[g.id]);
 if(externalGame&&!options.some(g=>g.id===externalGame))externalGame='';
 const path=externalGame?state.gameRoots[externalGame]:externalFolder;
 const pack=loaderPacks[externalGame];
 const previous=db.externalLog.filter(r=>r?.title&&!externalReceipts.some(x=>x.id===r.id));
 const site=i=>btn('extSite',externalSites[i],'external-link','compact flat',String(i));
 return header(db.offline?checkButton():'')+`<section class="panel col external">
    <div class="between wrap"><h3>${label(125)}</h3>${badge('ZIP · 256 MB')}</div>
    <div class="flex wrap"><select id="extGame" class="grow" dir="auto">
    ${option('',externalFolder?label(125):label(114),externalGame)}${options.map(g=>option(g.id,g.name,externalGame)).join('')}</select>
    ${btn('extFolder','اختيار مجلد','folder-open','secondary')}</div>
    ${path?pathBox(path):`<p>${label(122)}</p>`}
    ${db.offline?'':`<div class="actions wrap">${pack?btn('extLoader',pack[0],'download','secondary compact'):''}${[5,6,7].map(site).join('')}</div>`}
  </section>
  <section class="panel col external">
    ${db.offline?'':`<div class="between wrap"><h3 dir="ltr">Thunderstore · GameBanana · GitHub Releases</h3><div class="actions wrap">${site(0)}${site(1)}</div></div>
      <div class="flex wrap"><label class="inset grow">${icon('link-2')}<input id="externalLink" maxlength="800" dir="ltr" value="${html(externalText)}" placeholder="https://…">${btn('extPaste','','clipboard-paste','','','لصق من الحافظة')}</label>
      ${btn('extSearch',label(69),'download','primary')}</div><hr>`}
    <div class="between wrap"><h3>${words[22]}</h3><div class="actions wrap">${btn('extRecent','ZIP · '+label(93),'history','compact')}${btn('extLocal','ZIP','folder-open','secondary')}</div></div>
    ${db.offline?'':`<div class="actions wrap">${[2,3,4].map(site).join('')}</div>`}
    <small dir="ltr">BepInEx · MelonLoader · SMAPI · Skyrim · Fallout · World of Warcraft · Unreal Engine</small>
    <div id="externalStatus" role="status">${externalBusy?label(152):''}</div>
  </section>
  ${previous.length?`<section class="panel col external"><div class="between wrap"><h3>${pages.history[0]}</h3>${btn('extClearAsk',label(41),'trash-2','compact red')}</div><div class="scroll col">${previous.map(r=>`<div class="row"><b dir="auto">${html(r.title)}</b><small>${date(r.date,true)} · ${html(r.kind)} · ${html(r.count)}</small>${pathBox(r.root)}</div>`).join('')}</div></section>`:''}
  ${externalReceipts.length?`<section class="panel col"><h3>${label(130)}</h3>${externalReceipts.map(r=>`<div class="row flex wrap"><div class="grow"><b dir="auto">${html(r.title)}</b>${pathBox(r.root)}</div>${btn('extUndo',words[19],'rotate-ccw','compact',r.id)}</div>`).join('')}</section>`:''}`;
}
function externalProgress({received,total}){
 const el=$('#externalStatus');
 if(el)el.textContent=[label(111),size(received),total?'/ '+size(total)+' · '+Math.floor(received*100/total)+'%':''].join(' ');
}
function externalDependency(dep){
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
 if(action==='extClearAsk')return dialog(label(41),'<p>'+html(label(43))+'</p>',btn('extClearLog',label(41),'trash-2','red'));
 if(action==='extClearLog'){await call(action,{approved:true});popup.close();return;}
 if(action==='extSite')return call(action,{id});
 if(action==='extPaste'){externalText=(await call('paste')).trim().slice(0,800);$('#externalLink').value=externalText;return;}
 if(action==='extFolder'){
   const path=await call(action);if(path){externalGame='';externalFolder=path;render()}return;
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
 if(!game&&!externalFolder){$('#extGame')?.focus();throw Error(label(122));}
 if(action==='extRecent'){
    const files=await call('extRecent');
    if(current!=='external'||game!==externalGame)return;
    if(!files.length)return externalAction('extLocal','');
    dialog('ZIP · '+label(93),`<div class="scroll col">${files.map((f,i)=>`<div class="row flex wrap"><div class="grow"><b dir="auto">${html(f.name)}</b><small>${size(f.size)} · ${date(f.time,true)}</small></div>${btn('extFromDownloads','معاينة','folder-open','secondary compact',String(i))}</div>`).join('')}</div>`);
    return;
 }
 externalBusy=true;
 try{
    let index=Number(id),requirements=[];
    if(action==='extDep'){
      const [author,name,version]=id.split('-');
      id=`https://thunderstore.io/package/${author}/${name}/${version}/`;
    }
    if(popup.open)popup.close();
    if($('#externalStatus'))$('#externalStatus').textContent=label(152);
    if(['extSearch','extLoader','extDep'].includes(action)){
       const text=action==='extLoader'?loaderPacks[game][1]:action==='extDep'?id:externalText;
       const list=await call('extCatalog',{text});
       if(current!=='external'||game!==externalGame)return;
       if(list.length>1){dialog(label(69),`<div class="scroll col">${list.map((file,i)=>btn('extFile',file.title,'download','secondary',String(i))).join('')}</div>`);return;}
       index=0;requirements=list[0]?.deps||[];
    }
    let p;
    try{p=await call('extPrepare',{id:game,local:action==='extLocal',index,recent:action==='extFromDownloads'?index:null});
    }catch(e){
      if(requirements.length&&e.message.startsWith(words[23])&&current==='external'){
        dialog(label(18),`<p>${html(e.message)}</p><div class="actions wrap">${requirements.map(externalDependency).join('')}</div>`);return;
      }
      throw e;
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
 if(e.target.id==='extGame'){externalGame=e.target.value;render();}
});
document.addEventListener('input',e=>{if(e.target.id==='externalLink')externalText=e.target.value;});
document.addEventListener('keydown',e=>{if(e.key==='Enter'&&e.target.id==='externalLink')$('[data-act=extSearch]')?.click();});
document.addEventListener('DOMContentLoaded',()=>document.querySelector('dialog').addEventListener('close',()=>{
 if(externalToken&&!popup.open){call('extDiscard',{id:externalToken}).catch(()=>{});externalToken='';}
}));
