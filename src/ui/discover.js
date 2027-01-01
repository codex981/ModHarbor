"use strict";
// Search is independent from adding a game to the installation library.
const browsedGames=new Map();
const knightGames=[{id:'367520',name:'Hollow Knight'},{id:'1030300',name:'Hollow Knight: Silksong'}];
function gameOptions(isExternal){
 const items=new Map(games.map(g=>[g.id,g]));
 const others=[...browsedGames.values()];
 if(isExternal){
   others.push(...knightGames,...db.packages.map(p=>({id:p.app,name:p.game||'Steam #'+p.app})));
 }
 for(const g of others)if(/^[1-9]\d{0,9}$/.test(g.id)&&!items.has(g.id))items.set(g.id,g);
 return [...items.values()];
}
function gameDropdown(external,value){
 const options=gameOptions(external);
 const group=(label,items)=>items.length?`<optgroup label="${html(label)}">${items.map(g=>option(g.id,g.name,value)).join('')}</optgroup>`:'';
 return group(label(144),options.filter(g=>state.gameRoots[g.id]))+group('Steam',options.filter(g=>!state.gameRoots[g.id]));
}
function pickCatalogGame(){
 dialog(words[26],`<p>${db.offline?label(151):'اكتب اسم اللعبة للبحث في Steam أو أدخل رقمها مباشرة.'}</p>
 <div class="flex"><label class="inset grow">${icon('search')}<input id="catalogTerm" maxlength="100" autocomplete="off" placeholder="${html(words[26])}"></label>${btn('catalogFind','بحث','search','secondary')}</div>
 <div id="catalogMatches" class="col scroll"></div>`);
 $('#catalogTerm').focus();showGameResults(gameOptions(current==='external'));
}
let catalogTimer,lookupVersion=0,shownGames=[];
function showGameResults(items){
 shownGames=items;
 $('#catalogMatches').innerHTML=items.slice(0,100).map(g=>`<div class="row flex">
 ${icon('gamepad-2')}<div class="grow"><b dir="auto">${html(g.name)}</b><small>Steam #${html(g.id)} ${state.gameRoots[g.id]?' · '+label(150):''}</small></div>
 ${btn('catalogChoose','اختيار','check','secondary compact',g.id)}</div>`).join('')||`<p>${label(118)}</p>`;
}
async function searchCatalogGames(){
 clearTimeout(catalogTimer);
 const out=$('#catalogMatches'),query=$('#catalogTerm')?.value.trim()||'',n=++lookupVersion;
 if(!out)return;
 const local=gameOptions(current==='external').filter(g=>g.id===query||g.name.toLowerCase().includes(query.toLowerCase()));
 if(!query||db.offline||query.length<2&&!/^\d+$/.test(query)){showGameResults(local);return;}
 out.innerHTML=icon('loader-circle','spin');
 let results=[];
 try{
   results=/^[1-9]\d{0,9}$/.test(query)?[await call('lookupGame',{id:query})]:await call('search',{text:query});
 }catch(e){if(n===lookupVersion&&out.isConnected&&!local.length){out.innerHTML='';throw e;}}
 if(n!==lookupVersion||!out.isConnected)return;
 const combined=new Map();
 for(const item of [...local,...results])if(!combined.has(item.id))combined.set(item.id,item);
 showGameResults([...combined.values()]);
}
async function selectCatalogGame(id){
 const g=shownGames.find(x=>x.id===id);
 if(!g)return;
 browsedGames.set(id,g);popup.close();
 if(current==='shop'){
   selected.delete('shop');browsing={app:id,text:'',sort:'overall',days:0,page:1,result:null};
   render();if(!db.offline)await loadShop();
 }else if(current==='external')setExternalGame(id);
}
document.addEventListener('input',e=>{
 if(e.target.id!=='catalogTerm')return;
 clearTimeout(catalogTimer);lookupVersion++;
 catalogTimer=setTimeout(()=>searchCatalogGames().catch(error),350);
});
document.addEventListener('keydown',e=>{
 if(e.key==='Enter'&&e.target.id==='catalogTerm')searchCatalogGames().catch(error);
});
