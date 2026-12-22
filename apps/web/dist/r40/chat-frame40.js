// 由 apps/web/tools/r40-chat.mjs 從 r40b 搬過來(chat-frame40.js);要改請改 r40b 原稿或搬法，不要手改這個檔
/* 嵌在框線上的外框(照 1.x 艦長室):左邊名牌、中間把手、右邊即時曲線,都跨在上緣線上。
   對話一塊框、AI 分隔室一塊框;product 的節點不搬,只在後面墊框 */
(function(){
const SZ=[['min','一行'],['f','全開']],SE=window.__SEATS||[],Q=(s)=>document.querySelector(s);
let size='f',last='f';
try{const z=localStorage.getItem('aib.r40.dlg');if(SZ.some(([k])=>k===z))size=z;if(size!=='min')last=size}catch(e){}
const el=(c,h)=>{const x=document.createElement('div');x.className=c;x.innerHTML=h;return x};
const fr=el('fr',''),hd=el('frh',`<div class="plates"><div class="plate"><b>共同對話</b><span></span></div><button class="pbt bk" data-back title="回共同對話"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M15 5l-7 7 7 7"/></svg><span>共同對話</span></button><button class="pbt st" data-panel title="這一位的數據與設定">數據與設定</button></div><button class="pull" data-fmin></button>`),bt=el('frb','<button class="pull" data-fold></button>'),ln=el('frl','<button data-fmin title="展開對話"><b></b><span></span></button>');
fr.setAttribute('aria-hidden','true');
const text=(q,v)=>{const x=typeof q==='string'?hd.querySelector(q):q;if(x.textContent!==v)x.textContent=v};
function place(){const b=Q('.box.ctr'),rm=Q('.rm');if(!b||!rm)return;
 for(const x of [fr,hd,bt,ln])if(x.parentNode!==b)b.append(x);
 if(b.dataset.dz!==size)b.dataset.dz=size;
 const me=SE.find((x)=>x.id===cur);hd.classList.toggle('one',!!me);text('.plate b',me?me.n:'共同對話');text('.plate span',me?me.id:SE.filter((x)=>window.__seatRun?.(x.id)!=='off').length+' 位 AI');
 const g=bt.firstChild,ro=window.__aiRooms.open;g.setAttribute('aria-expanded',ro);g.setAttribute('aria-label',ro?'把下面的 AI 收起來':'展開下面的 AI');g.title=g.getAttribute('aria-label');
 const p=hd.querySelector('.pull'),o=size!=='min';p.setAttribute('aria-expanded',o);p.setAttribute('aria-label',o?'把對話收成一行':'展開對話');p.title=p.getAttribute('aria-label');
 window.__grp?.at(b,!cur);const tl=TL(),gl=!cur&&window.__grp?.last();
 if(!o&&gl){text(ln.querySelector('b'),gl.n);text(ln.querySelector('span'),gl.t)}else if(!o&&tl){const m=[...tl.querySelectorAll('.msg:not(.runl)')].pop();if(m){const s=SE.find((x)=>m.textContent.includes(x.n));text(ln.querySelector('b'),s&&!m.classList.contains('me')?s.n:'最後一句');const v=m.querySelector('.msg-pv');text(ln.querySelector('span'),(v&&v.textContent.trim()?v:m.querySelector('.msg-det-in')||m).textContent.replace(/\s+/g,' ').trim())}}
 const t=26,h=rm.offsetTop-t-(window.__aiRooms.open?46:22);if(h>0&&fr.style.height!==h+'px')fr.style.height=h+'px';const y=t+h+'px';if(h>0&&bt.style.top!==y)bt.style.top=y}
let cur='';const TL=()=>Q('.box.ctr>.gzs:not([hidden])')||Q('.box.ctr>.tl');
function mark(){for(const b of document.querySelectorAll('.rmb'))b.toggleAttribute('data-on',b.dataset.rs===cur)}
function go(id){id=SE.some((s)=>s.id===id)?id:'';if(id!==cur){const b=document.querySelector(id?`.pp [data-openseat^="seat_${id}"]`:'.ctrhd [data-mode="shared"]');if(!b&&!(id&&window.__seatOpen?.(id,1)))return;cur=id;if(b)b.click();else window.__seatOpen(id);if(size==='min')set(last);parent.postMessage({room:id},location.origin)}place();mark()}
function set(k){if(k===size)return;move(()=>{size=k;if(k!=='min')last=k;try{localStorage.setItem('aib.r40.dlg',k)}catch(e){}})}
function move(f){const tl=TL(),a=tl?tl.offsetHeight:0,rm=Q('.rm'),ra=rm.getBoundingClientRect();f();place();
 const z=tl?tl.offsetHeight:0,rb=rm.getBoundingClientRect();
 if(!matchMedia('(prefers-reduced-motion:reduce)').matches){const E={duration:520,easing:'cubic-bezier(.45,.05,.2,1)'};
  if(a&&z)tl.animate([{height:a+'px',flex:'0 0 auto'},{height:z+'px',flex:'0 0 auto'}],E);
  else rm.animate([{transform:`translateY(${ra.y-rb.y}px)`},{transform:'none'}],E)}
 if(tl&&!tl.classList.contains('gzs'))tl.scrollTop=tl.scrollHeight;parent.postMessage('aib-rooms',location.origin)}
document.addEventListener('click',(e)=>{const q=e.target.closest('[data-fold],[data-back],[data-panel]');if(q){e.stopPropagation();e.preventDefault();if('fold' in q.dataset)move(()=>window.__aiRooms.toggle());else if('back' in q.dataset)go('');else parent.postMessage({panel:cur},location.origin);return}
 const m=e.target.closest('[data-fmin]');if(!m)return;e.stopPropagation();e.preventDefault();const was=m.closest('.frl');set(size==='min'?last:'min');if(was)hd.querySelector('.pull').focus({preventScroll:true})},true);
const ro=new ResizeObserver(()=>{place();parent.postMessage('aib-rooms',location.origin)});
const look=()=>{place();for(const s of ['.box.ctr','.box.ctr>.tl','.box.ctr>.ctw','.box.ctr>.rowb','.box.ctr>.send','.box.ctr>.gz-rep','.rm']){const x=Q(s);if(x&&!x.__ro){x.__ro=1;ro.observe(x)}}};
new MutationObserver(look).observe(Q('#app'),{childList:true,subtree:true});addEventListener('resize',place);
window.__dlg={hd,place,set,go,mark,get cur(){return cur}};look();
})();
