// 由 apps/web/tools/r40-chat.mjs 從 r40b 搬過來(chat-room40.js);要改請改 r40b 原稿或搬法，不要手改這個檔
/* AI 分隔室:輸入框下面那一排,照每一席「現在真的在做的事」分間。
   動作來自各席真的紀錄(只有時間、種類),在這裡重播 */
(function(){
const ACT=window.__ACTS,SE=window.__SEATS||[],F=window.__force={};
const R=[['you','等你決定'],['code','寫程式'],['run','執行測試'],['review','審核中'],['look','查資料'],['think','想與回覆'],['wait','等別席'],['idle','閒置中']],NAME=Object.assign(Object.fromEntries(R),{unk:'還不知道',off:'已關閉'});let ALL=SE;
/* 關掉的不靠動作紀錄:問外框它開著沒有(左欄同一份);讀不到又沒有新動作才寫還不知道 */
const RUN=(id)=>window.__seatRun?window.__seatRun(id):'on',OPN=new Set;
const DEMO=['code','review','look','you','idle','run','wait','think'];
let mode=window.__ACTMODE||'real',t0=0,c0=Date.now(),sig='',held={},open=true,size='s';
try{open=localStorage.getItem('aib.r40.rooms')!=='0';const z=localStorage.getItem('aib.r40.rooms.size');if(['s','m','l'].includes(z))size=z}catch(e){}
const SZ=[['s','小'],['m','中'],['l','大']];
const rows=(id)=>ACT.ev[id],at=(id,t)=>{const L=rows(id);if(!L)return null;let r=L[0];for(const e of L){if(e[0]>t)break;r=e}return r};
/* 從最熱鬧的那一刻開始播 */
const best=()=>{const L=SE.filter((s)=>rows(s.id));if(!L.length)return 0;let b=0,k=-1;for(let t=0;t<ACT.span-240;t+=5){const n=new Set(L.map((s)=>room(s,at(s.id,t)[1])).filter((x)=>x!=='idle'&&x!=='wait')).size;if(n>k){k=n;b=t}}return b};
const room=(s,st)=>s.rv&&(st==='look'||st==='run')?'review':st;
const now=()=>(t0+(Date.now()-c0)/1000*(mode==='fast'?10:1))%ACT.span;
function want(s,i){if(window.__seatQueued?.(s.id))return ['idle','排隊中'];const a=window.__act[s.id],z=window.__seatRun?.(s.id);if(z==='off')return ['off','已關閉'];if(z==='ing')return ['idle','停止中…'];if(z==='dirty')return ['idle','還沒停乾淨'];if(z==='unk'&&!a)return ['unk','還不知道'];if(a)return [a.r,a.l];const f=F[s.id];if(f&&f>Date.now())return ['think','想答案'];if(mode==='demo')return [DEMO[i%8],NAME[DEMO[i%8]]];const e=at(s.id,now());return e?[room(s,e[1]),e[2]]:['idle','閒置']}
/* 慢慢搬:新動作要撐過 12 秒,而且在原來那間至少待 25 秒才換;只有「等你決定」和剛收到你的話馬上換 */
function settle(s,i){const w=want(s,i),c=Date.now(),k=mode==='fast'?10:1,h=held[s.id]=held[s.id]||{r:w[0],n:w[0],at:c,in:c};h.l=w[1];
 if(w[0]!==h.n){h.n=w[0];h.at=c}
 const ac=!!window.__act[s.id],wa=h.ac;h.ac=ac;if(h.n!==h.r&&(ac||wa||mode==='demo'||h.n==='you'||NOW2[h.n]||NOW2[h.r]||F[s.id]>c||(c-h.at>12000/k&&c-h.in>25000/k))){h.r=h.n;h.in=c}
 return h.r}
const NOW2={off:1,unk:1};
const box=document.createElement('section');box.className='rm';box.setAttribute('aria-label','AI 現在在做什麼');
function draw(force){const pp=document.querySelector('.box.ctr>.pp');if(!pp)return;if(box.parentNode!==pp.parentNode||box.previousElementSibling!==pp)pp.after(box);
 const src={};for(const w of pp.querySelectorAll('.ppw')){const i=w.querySelector('[data-pph]');if(i)src[i.dataset.pph.replace(/^seat_/,'').slice(0,5)]=w}
 for(const s of SE)if(!src[s.id]&&RUN(s.id)==='off'){const e=window.__seatFace?.(s.id);if(e)src[s.id]=e}
 const G=window.__seatGone?window.__seatGone(SE):[];for(const s of G)src[s.id]=window.__seatFace(s.id);ALL=[...SE,...G];
 const L=ALL.filter((s)=>src[s.id]),by={};const SL=window.__r40AiSlots&&window.__r40AiSlots.view?window.__r40AiSlots:null;L.forEach((s,i)=>{const k=settle(s,i);if(SL)SL.feed(s.id,SL.homed(s.id)?want(s,i)[0]:k);else(by[k]=by[k]||[]).push(s)});const SV=SL?SL.view(L.map((s)=>s.id)):null;if(SV)for(const r of Object.keys(SV.cells))by[r]=SV.cells[r].seats.map((id)=>L.find((s)=>s.id===id)).filter(Boolean);
 const k=JSON.stringify([open,size,L.map((x)=>window.__seatQueued?.(x.id)?1:0).join(''),SV?SL.sig(SV):0,L.map((s)=>[s.id,held[s.id].r,src[s.id].querySelector('.lg')?.className||'',src[s.id].querySelector('progress')?.value])]);
 if(k===sig&&!force){for(const b of box.querySelectorAll('[data-rs]')){const t=tip(b.dataset.rs);if(b.title!==t)b.title=t}for(const a of document.querySelectorAll('.gz-ab[data-gzgo][title]')){const t=window.__seatTip(a.dataset.gzgo);if(t&&a.title!==t){a.title=t;a.setAttribute('aria-label',t)}}return}
 sig=k;const old={},oldr={};for(const b of box.querySelectorAll('[data-rs]'))old[b.dataset.rs]=b.getBoundingClientRect();for(const b of box.querySelectorAll('.rmc'))oldr[b.dataset.r]=b.getBoundingClientRect();const was=box.childElementCount;
 const keep=box.contains(document.activeElement)?document.activeElement.dataset:null,live=(SV?SV.order.map((r)=>[r,SL.name(r)]):[...R,['unk','還不知道'],['off','已關閉']].filter(([r])=>by[r])).map(([r,n])=>{const q=r==='idle'&&by[r]?by[r].filter((x)=>window.__seatQueued?.(x.id)).length:0;return [r,n,q]});
 box.className='rm z-'+size+(open?'':' shut');
 box.innerHTML=(open?`<div class="rms">${live.map(([r,n,q])=>(SV?SL.cell(r,n,SV):`<div class="rmc k-${r}" data-r="${r}"><h4>${n}<b>${by[r].length}</b></h4><div class="rmi" data-in="${r}"></div></div>`).replace('<b>',q?'<i class="rmq"> · 排隊 '+q+'</i><b>':'<b>')).join('')}${SV?SL.addH():''}<button class="rma" data-rmadd aria-label="再加一位 AI" title="再加一位 AI"></button></div><div class="rmz seg" role="group" aria-label="圖示大小">${SZ.map(([z,n])=>`<button data-rmz="${z}" aria-pressed="${z===size}" aria-label="圖示:${n}" title="圖示:${n}">${n}</button>`).join('')}</div>`:`<button class="rml" data-rmt aria-label="展開 ${L.length} 位 AI">${live.filter(([r])=>by[r]&&by[r].length).map(([r,n])=>`<span class="k-${r}">${n}<b>${by[r].length}</b></span>`).join('')}</button>`)+`<div class="plate sm"><b>AI 在做什麼</b><span>${CNT(L)}</span></div>`;
 const lots=(r)=>{const o=by[r].filter((s)=>RUN(s.id)==='off').length;return r==='off'?o:r!=='unk'&&NAME[r]===undefined&&o>2?o:0};
 if(open)for(const [r] of live){const n=lots(r),to=box.querySelector(`[data-in="${r}"]`);if(!n)continue;const b=document.createElement('button'),o=OPN.has(r);b.type='button';b.className='rmm';b.dataset.rmoff=r;b.setAttribute('aria-expanded',String(o));b.textContent=o?'收起已關閉的':r==='off'?'看是哪幾位':`還有 ${n} 位已關閉`;to.append(b)}
 if(open)for(const [r] of live)for(const s of by[r]){if(lots(r)&&!OPN.has(r)&&RUN(s.id)==='off')continue;const w=src[s.id].cloneNode(true),b=document.createElement('button');for(const x of w.querySelectorAll('[id],[data-seat],[data-pph]')){x.removeAttribute('id');x.removeAttribute('data-seat');x.removeAttribute('data-pph')}
  for(const x of w.querySelectorAll('.ppx,.ppcode,button:not(.ppi)'))if(!x.querySelector('.lg')&&!x.classList.contains('lg'))x.remove();
  const zz=RUN(s.id)==='off'?'off':r==='unk'?'unk':'';b.className='rmb'+(zz?' '+zz:'');b.dataset.rs=s.id;b.title=tip(s.id);b.setAttribute('aria-label',tip(s.id));const lg=w.querySelector('.lg'),c=document.createElement('small'),p=w.querySelector('progress');for(const a of ['role','tabindex','title','aria-label'])lg.removeAttribute(a);const i=document.createElement('span');i.className='rmo st-'+({you:'you',idle:'idle',wait:'wait',err:'err'}[SV?SL.st(s.id,r):r]||'work')+' '+lg.className;i.innerHTML=(window.__rmFace&&window.__rmFace(s.id,SV?SL.st(s.id,r):r))||lg.innerHTML;c.textContent=s.id;{const v=window.r40color&&window.r40color.css(s.id);if(v){c.className='sc';c.style.setProperty('--c',v)}}b.append(i,c);{const g=window.parent.r40badge&&window.parent.r40badge.html(s.id);if(g)b.insertAdjacentHTML('beforeend',g)}if(zz){const g=document.createElement('span');g.className='rmz2';g.textContent=NAME[zz];b.append(g)}else if(p){p.removeAttribute('title');b.append(p)}{const to=box.querySelector(`[data-in="${r}"]`),m=to.querySelector('.rmm');if(m)m.before(b);else to.append(b)}}
 if(SV&&open)SL.decorate(box,SV);if(keep){const e=keep.rs?box.querySelector(`[data-rs="${keep.rs}"]`):'rmt' in keep?box.querySelector('.rmt'):null;if(e)e.focus({preventScroll:true})}
 if(was&&!matchMedia('(prefers-reduced-motion:reduce)').matches){const E={duration:1400,easing:'cubic-bezier(.45,.05,.2,1)'};
  for(const b of box.querySelectorAll('.rmc')){const o=oldr[b.dataset.r],n=b.getBoundingClientRect();if(!o)b.animate([{opacity:0},{opacity:1}],{...E,duration:1100});else if(Math.abs(o.x-n.x)>1||Math.abs(o.width-n.width)>1)b.animate([{transform:`translateX(${o.x-n.x}px)`},{transform:'none'}],E)}
  for(const b of box.querySelectorAll('[data-rs]')){const o=old[b.dataset.rs],n=b.getBoundingClientRect(),c=b.closest('.rmc'),p=oldr[c.dataset.r],q=c.getBoundingClientRect(),dx=o&&o.x-n.x;if(!o)continue;
   if(Math.abs(dx)>1&&!(p&&Math.abs(p.x-q.x)>1))b.animate([{transform:`translateX(${dx}px)`},{transform:'none'}],E)}}
 window.__dlg?.mark();parent.postMessage('aib-rooms',location.origin)}
const CNT=(L)=>{const o=L.filter((s)=>held[s.id]&&held[s.id].r==='off').length,u=L.filter((s)=>held[s.id]&&held[s.id].r==='unk').length;return o||u?['開著 '+(L.length-o-u),o?'已關閉 '+o:'',u?'還不知道 '+u:''].filter(Boolean).join(' · '):L.length+' 位'};
const tip=(id)=>{const s=ALL.find((x)=>x.id===id),h=held[id]||{};if(h.r==='off')return `${s.n} · 已關閉 · ${({ en: 'Click to open it, then press Restart', ja: 'クリックして開き、「再起動」を押してください', ko: '클릭해 열고 「다시 시작」을 누르세요' })[(document.documentElement.lang || '').slice(0, 2)] || '點一下打開,按「再啟動」'}`;return `${s.n} · ${window.__seatState?.[id]?.q?(window.r40i18n?window.r40i18n.t(window.__seatState[id].t):window.__seatState[id].t):h.l===NAME[h.r]||!h.l?NAME[h.r]:NAME[h.r]+'('+h.l+')'} · ${({ en: "Click to open its own chat; double-click (or Shift+Enter) for stats and settings", ja: "クリックで個別の会話、ダブルクリック(または Shift+Enter)でデータと設定", ko: "클릭하면 개별 대화, 두 번 클릭(또는 Shift+Enter)하면 데이터와 설정" })[(document.documentElement.lang || "").slice(0, 2)] || "點一下開個別對話,連點兩下(或 Shift+Enter)看數據與設定"}`};
box.addEventListener('click',(e)=>{e.stopPropagation();const t=e.target;if(t.closest('[data-rmt]')){toggle();return}
 const z=t.closest('[data-rmz]');if(z){size=z.dataset.rmz;try{localStorage.setItem('aib.r40.rooms.size',size)}catch(x){}draw(true);box.querySelector(`[data-rmz="${size}"]`).focus({preventScroll:true});return}
 if(t.closest('[data-rmadd]')){parent.postMessage('aib-add',location.origin);return}
 const f=t.closest('[data-rmoff]');if(f){const r=f.dataset.rmoff;if(OPN.has(r))OPN.delete(r);else OPN.add(r);draw(true);box.querySelector(`[data-rmoff="${r}"]`)?.focus({preventScroll:true});return}
 const y=t.closest('[data-rs]');if(y&&ALL.some((x)=>x.id===y.dataset.rs&&x.gone)){window.__seatBack(y.dataset.rs);return}
 const b=t.closest('[data-rs]');if(b)seatTap(b.dataset.rs)});
function seatTap(id){if(tap.t&&tap.id===id){clearTimeout(tap.t);tap={};parent.postMessage({panel:id},location.origin);return}clearTimeout(tap.t);tap={id,t:setTimeout(()=>{tap={};window.__dlg.go(id)},250)}}
document.addEventListener('keydown',(e)=>{if(e.key!=='Enter'||!e.shiftKey||e.isComposing)return;const b=e.target&&e.target.closest&&e.target.closest('[data-rs],.gz-ab[data-gzgo]');if(!b||b.disabled)return;e.preventDefault();e.stopPropagation();if(typeof ALL!=="undefined"&&ALL.some((x)=>x.gone&&x.id===b.dataset.rs)){window.__seatBack(b.dataset.rs);return}parent.postMessage({panel:b.dataset.rs||b.dataset.gzgo},location.origin)},true);
window.__seatTap=seatTap;window.__seatTip=(id)=>SE.some((x)=>x.id===id)?tip(id):'';
let tap={};
function toggle(){open=!open;try{localStorage.setItem('aib.r40.rooms',open?'1':'0')}catch(x){}draw(true)}
window.__aiRooms={toggle,get open(){return open},names:R,
 info(id){const L=rows(id),sum={};if(L)for(let i=0;i<L.length;i++){const k=room(SE.find((s)=>s.id===id)||{},L[i][1]);sum[k]=(sum[k]||0)+((L[i+1]?L[i+1][0]:ACT.span)-L[i][0])}
  return {now:held[id]?.r||'idle',doing:held[id]&&held[id].n===held[id].r?held[id].l:'',sum:L?sum:null,from:ACT.from,to:ACT.to,ctx:+document.querySelector(`.rmb[data-rs="${id}"] progress`)?.value||SE.find((s)=>s.id===id)?.ctx||0}}};
addEventListener('message',(e)=>{if(e.origin!==location.origin)return;if(e.source===parent&&e.data&&e.data.theme){const h=document.documentElement;if(e.data.theme==='gold')delete h.dataset.theme;else h.dataset.theme=e.data.theme}});
addEventListener('message',(e)=>{if(e.origin!==location.origin)return;if(e.source===parent&&e.data&&e.data.acts){mode=e.data.acts;held={};draw(true)}});
window.__rooms={set:(t)=>{t0=t;c0=Date.now();held={};draw(true)},now,held:()=>held};
t0=best();setInterval(draw,400);new MutationObserver(()=>draw()).observe(document.querySelector('#app'),{childList:true,subtree:true});
})();
