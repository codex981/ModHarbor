"use strict";
function themes(){
 const palette=['harbor','black','ocean','violet','amber'];
 function group(key,title){
   const choices=palette.filter(k=>key==='theme'||k!=='black');
   return `<div class="palette"><b>${title}</b><div class="flex wrap themes" role="group" aria-label="${html(title)}">${choices.map(k=>`<button class="swatch compact" data-${key}="${k}" data-act="${key}" data-id="${k}" aria-pressed="${k===db[key]}"><i></i>${label(48+palette.indexOf(k))}${k===db[key]?icon('check'):''}</button>`).join('')}</div></div>`;
 }
 return `<div class="paletteBox">${group('theme',words[0])}${group('accent',words[1])}</div>`;
}
function pictures(){
 return `<label class="pref between wrap"><span class="grow"><b class="pictureTitle">${label(53)}</b><small>${label(54)}</small></span><select id="pictures">${['full','small','off'].map((k,n)=>option(k,label(55+n),db.pictures)).join('')}</select></label>`;
}
function remoteImage(raw,width=340){
 if(!raw||db.offline||db.pictures==='off')return '';
 if(db.pictures!=='small')return raw;
 try{
  const u=new URL(raw);
  if(u.hostname.endsWith('.steamusercontent.com')||u.hostname==='steamuserimages-a.akamaihd.net'){
   u.searchParams.set('imw',width);u.searchParams.set('imh',width);u.searchParams.set('ima','fit');
   return u.href;
  }
 }catch{return '';}
 return raw;
}
function themeChange(key,id){
 db[key]=id;document.documentElement.dataset[key]=id;
 document.querySelectorAll('.swatch[data-act="'+key+'"]').forEach(b=>{
  b.setAttribute('aria-pressed',b.dataset.id===id);b.querySelector('svg')?.remove();
  if(b.dataset.id===id)b.insertAdjacentHTML('beforeend',icon('check'));
 });
 if(db.setupDone)return call('preference',{id:key,value:id});
}
function repairNote(id){
 if(!state.repairPath||id&&id!=='294100')return '';
 return `<div class="notice between wrap"><div class="grow"><b>RimWorld · ${label(82)}</b>${pathBox(root('294100'))}</div>${btn('repair',label(30),'folder-cog','compact','294100')}</div>`;
}
function menuActions(id=''){
 return btn('auditPick',label(64),'shield-check','compact secondary',id);
}
function gamePrompt(id,all=false){
 return `<select id="chooseScope" class="wide" aria-label="اختر لعبة">${option('',all?label(144):'اختر لعبة',id)}${games.map(g=>option(g.id,g.name,id)).join('')}</select>`;
}
function pickGameShare(id=''){
 sharingIds=[];
 dialog(label(12),`<p>${label(70)}</p>${gamePrompt(id)}<div id="gameShareRows" class="col"></div>`);
 refreshGameShare();
}
function refreshGameShare(){
 const id=$('#chooseScope').value,area=$('#gameShareRows');
 if(!id){area.innerHTML='';return;}
 const list=gameMods(id).filter(m=>numeric(m.local.id));
 area.innerHTML=`<div class="between wrap"><div class="actions">${btn('shareAll','تحديد الكل','check-check','compact')+btn('shareNone','مسح التحديد','x','compact flat')}</div><small id="selectedTotal">0 / ${list.length}</small></div>
 <div class="scroll col">${list.map(m=>`<label class="row flex"><input class="shareChoice" type="checkbox" value="${m.local.id}">${thumb(m.local)}<bdi class="clip grow">${html(m.local.title)}</bdi>${badge(...statusOf(m))}</label>`).join('')}</div>
 <small>${label(149)} ${label(146)}</small><div class="actions wrap">${btn('shareChosen',label(71),'upload','primary')+(!db.offline?btn('updateChosen',label(72),'refresh-cw','secondary'):'')}</div>`;
 countShares();
}
function countShares(){
 const choices=[...document.querySelectorAll('.shareChoice')];
 sharingIds=choices.filter(el=>el.checked).map(el=>el.value);
 $('#selectedTotal').textContent=sharingIds.length+' / '+choices.length;
 document.querySelectorAll('[data-act=shareChosen],[data-act=updateChosen]').forEach(b=>b.disabled=sharingIds.length===0);
}
function auditPicker(id){
 dialog(label(64),`<p>${label(65)}</p>${gamePrompt(id,true)}<small>${label(135)}</small>`,btn('auditRun',label(64),'shield-check','primary'));
}
let requiredMods=[];
async function runAudit(){
 const id=$('#chooseScope').value;
 const rows=await call('audit',{id});
 if(!popup.open||!$('#chooseScope'))return;
 requiredMods=[...new Set(rows.flatMap(x=>x.missing))];
 const warnings=rows.filter(x=>x.warning),unknown=rows.filter(x=>x.unknown);
 rows.sort((a,b)=>(b.missing.length+Number(b.warning))-(a.missing.length+Number(a.warning)));
 dialog(label(64),`<div class="actions wrap">${badge(label(17)+' · '+warnings.length,warnings.length?'new':'good')}${badge(label(67)+' · '+requiredMods.length,requiredMods.length?'bad':'good')}${badge(label(68)+' · '+unknown.length)}</div>
 <small>${label(135)}</small>
 <div class="scroll col">${rows.map(({item:i,warning,unknown,missing})=>`<div class="row flex wrap">${thumb(i)}<div class="grow"><h3 class="clip" dir="auto">${html(i.title)}</h3><small>${html(nameOf(i.app))} · ${html(db.games[i.app]?.gameVersion||'?')} / ${html(i.versions?.join(' · ')||'?')}</small>
 ${missing.length?`<p class="warn">${label(67)} · ${missing.map(x=>'#'+html(x)).join('، ')}</p>`:''}</div>
 ${warning?badge(label(17),'new'):missing.length?'':unknown?badge(label(68)):badge(label(66),'good')}</div>`).join('')||'<p>لا توجد مودات هنا بعد</p>'}</div>`,
 requiredMods.length&&!db.offline?btn('requiredPreview',label(69),'download','primary'):btn('close','تم','check','primary'));
}
function desktopNotices(){
 dialog(label(134),`<p>${label(126)}</p><div class="scroll col">${state.alerts.map(x=>`<div class="row"><b>${html(x.title)}</b><p dir="auto">${html(x.detail)}</p><small>${date(x.time,true)}</small></div>`).join('')||label(136)}</div>`);
}
let scanning=false,foundGames=[];
async function useDetected(game){
 const key=$('#gameName')?.dataset.candidate;
 if(!key)return config(game);
 await call('chooseDetected',{id:key,game});
 if(state.suggested[game])return act('suggest',game);
 config(game);
}
function scanner(){
 dialog(label(74),`<p>${label(75)}</p><small>${label(133)}</small><div id="counters" class="flex wrap"></div><div id="findResults" class="scroll col"></div>`,btn('deepNormal',label(76),'search','primary')+btn('deepAdmin',label(132),'shield-check','compact'));
}
function scanTick(p){
 const box=$('#counters');
 if(box)box.innerHTML=badge(label(78)+' · '+p.scanned)+badge(label(79)+' · '+p.denied);
}
async function startDeep(admin){
 if(scanning)return;
 scanning=true;foundGames=[];scanTick({scanned:0,denied:0});
 const out=$('#findResults');
 out.innerHTML=`<progress class="meter"></progress>${btn('stopDeep',label(77),'x','compact')}`;
 const foot=popup.querySelector('footer');foot.hidden=true;foot.setAttribute("inert","");
 try{
  const hits=await call('deepScan',{admin});
  if(!out.isConnected)return;
  foundGames=hits.flatMap(h=>h.locations.map(l=>({...l,name:h.name,id:h.id})));
  out.innerHTML=`<b>${hits.length?label(80)+' · '+hits.length:label(118)}</b>`+hits.map(h=>`<div class="row col"><bdi>${html(h.name)}</bdi>${h.locations.map(l=>`<div class="between"><div class="grow">${pathBox(l.path)}</div>${btn('chooseDetected','اختيار','plus','compact',l.key)}</div>`).join('')}</div>`).join('');
 }catch(e){if(out.isConnected)out.textContent=e.message||String(e);}
 finally{scanning=false;foot.hidden=false;foot.removeAttribute("inert");}
}
function shopStats(i){
 const n=(i.up||0)+(i.down||0);
 return `<div class="between stats"><small title="${label(96)}">${icon('package-check')} ${Number(i.subscribers||0).toLocaleString()}</small><small title="${label(97)}">${icon('circle-check')} ${n?Math.round(i.up*100/n)+'%':'—'}</small></div>`;
}
function sortFields(o){
 return `<select id="browseOrder" aria-label="ترتيب">${[['overall',85],['popular',87],['rating',86],['votes',97],['new',89],['updated',88]].map(([k,n])=>option(k,label(n),o.sort)).join('')}${option('trend','الرائجة',o.sort)}</select>
 <select id="browseDays" aria-label="${label(90)}">${[0,1,7,30,365].map((d,i)=>option(String(d),label(91+i),String(o.days||0))).join('')}</select>`;
}
let countdown;
async function armReset(el){
 const b=$('dialog [data-act=resetData]');
 clearInterval(countdown);b.disabled=true;
 const accepted=el.checked;
 b.textContent='مسح البيانات والإغلاق';
 if(!await call('armReset',{value:accepted})||!el.isConnected||!el.checked)return;
 const end=performance.now()+5000;
 function tick(){
  if(!el.checked||!el.isConnected){clearInterval(countdown);return;}
  const left=Math.ceil((end-performance.now())/1000);
  b.textContent='مسح البيانات والإغلاق'+(left>0?' · '+left:'');
  if(left<=0){b.disabled=false;clearInterval(countdown);}
 }
 tick();countdown=setInterval(tick,100);
}
document.addEventListener('change',e=>{
 const t=e.target;
 if(t.id==='resetUnderstood')armReset(t).catch(error);
 if(t.id==='chooseScope'&&$('#gameShareRows'))refreshGameShare();
 if(t.classList.contains('shareChoice'))countShares();
 if(t.id==='pictures'&&db.setupDone)call('preference',{id:'pictures',value:t.value}).catch(error);
});
async function extras(action,id){
 switch(action){
 case 'auditPick':auditPicker(id);break;
 case 'auditRun':await runAudit();break;
 case 'requiredPreview':await preview(requiredMods.join(','));break;
 case 'shareAll':case 'shareNone':document.querySelectorAll('.shareChoice').forEach(el=>el.checked=action==='shareAll');countShares();break;
 case 'shareChosen':shareDialog('',[...sharingIds]);break;
 case 'updateChosen':{
  const game=$('#chooseScope').value,chosen=new Set(sharingIds);
  await call('check',{id:game});
  const ids=gameMods(game).filter(m=>chosen.has(m.local.id)&&m.update&&m.source==='managed'&&!m.missing).map(m=>m.local.id);
  if(!ids.length)throw Error(label(113));
  await preview(ids.join(','));break;
 }
 case 'notices':desktopNotices();break;
 case 'scanDeep':scanner();break;
 case 'deepNormal':case 'deepAdmin':await startDeep(action==='deepAdmin');break;
 case 'stopDeep':await call('stopScan');break;
 case 'chooseDetected':{
  const match=foundGames.find(h=>h.key===id);
  if(match?.id==='candidate'){
   addGame();$('#gameName').dataset.candidate=id;$('#gameName').value=match.name.slice(0,100);
   $('#matches').innerHTML=pathBox(match.path);break;
  }
  const game=await call('chooseDetected',{id});config(game);break;
 }
 default:await call(action,{id});
 }
}
// Keep the first visible frame of animated previews without hiding the thumbnail.
document.addEventListener('load',event=>{
 const img=event.target;
 if(!db?.lite||img.tagName!=='IMG'||!img.closest('.cover,.thumb')||!img.naturalWidth)return;
 const frame=document.createElement('canvas'),scale=Math.min(1,Math.max(96,img.clientWidth*1.5)/img.naturalWidth,700/img.naturalHeight);
 frame.width=Math.max(1,Math.round(img.naturalWidth*scale));frame.height=Math.max(1,Math.round(img.naturalHeight*scale));
 frame.setAttribute('aria-hidden','true');
 frame.getContext('2d').drawImage(img,0,0,frame.width,frame.height);
 img.replaceWith(frame);
},true);
