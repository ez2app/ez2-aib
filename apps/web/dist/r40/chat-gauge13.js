// 由 apps/web/tools/r40-chat.mjs 從 r40b 搬過來(chat-gauge13.js);要改請改 r40b 原稿或搬法，不要手改這個檔
/* 框線右上的即時曲線:CPU / 記憶體 / 空間 / 溫度。
   省電:有新數字才動一下(約半秒)就靜止;看不到就不量;60 秒沒操作收成一格,5 分鐘沒操作放慢到 10 秒 */
(function(){
const REC=window.__RES,OS=window.__OS||'mac',N=26;
const M={cpu:{n:'CPU',w:106,ev:2,warn:70,hot:90,bad:'偏高'},mem:{n:'記憶體',w:117,ev:10,warn:80,hot:92,bad:'偏高'},disk:{n:'空間',w:114,ev:60,bad:'偏少'},temp:{n:'溫度',w:104,ev:10,warn:80,hot:95,bad:'偏高'}},K=Object.keys(M),RANK=['cpu','temp','mem','disk'];
let mode=window.__RESMODE||'real',fold=false,idle=false,last=Date.now(),t0=Date.now(),due={},open='',tm=0;
try{fold=localStorage.getItem('aib.r40.gauge')==='0'}catch(e){}
const raw=(k,t)=>{const L=REC[k];let r=L[0];for(const x of L){if(x[0]>t)break;r=x}return r};
const clock=()=>REC&&REC.live?Date.now()/1000:(240+(Date.now()-t0)/1000)%(REC?REC.span:1);
const at=(k,t)=>{if(!REC||!(REC[k]&&REC[k].length)||(k==='temp'&&OS!=='mac'))return null;const x=REC.live?raw(k,t):raw(k,(t+REC.span)%REC.span);if(mode==='hot'&&!REC.live){if(k==='cpu')return Math.min(99,86+x[1]/8);if(k==='mem')return Math.min(97,x[1]+46);if(k==='temp')return x[1]+44}return k==='disk'?100-x[1]/x[2]*100:x[1]};
const free=()=>raw('disk',clock());
const ev=(k)=>{if(!REC||!REC.live)return M[k].ev;const L=REC[k],g=L&&L.length>1?Math.round(L[L.length-1][0]-L[L.length-2][0]):0;return Math.max(M[k].ev,g>0?g:10)};
const H={};const fill=()=>{for(const k of K){const c=clock();H[k]=at(k,c)===null?null:Array.from({length:N},(_,i)=>at(k,c-(N-1-i)*ev(k)));due[k]=Date.now()+ev(k)*1000}};
const lv=(k)=>{const h=H[k];if(!h)return 0;if(k==='disk'){const f=free()[1];return f<10?2:f<25?1:0}const v=k==='cpu'?(h[N-1]+h[N-2]+h[N-3])/3:h[N-1];return v>=M[k].hot?2:v>=M[k].warn?1:0};
const val=(k)=>{const h=H[k];if(!h)return '讀不到';const v=h[N-1];return k==='disk'?'剩 '+Math.round(free()[1])+'G':Math.round(v)+(k==='temp'?'°':'%')};
/* 圓順的線;小圖自動放大起伏,大圖用真的 0–100 */
function path(L,w,h,lo,hi){const s=w/(L.length-2),y=(v)=>h-1.5-(v-lo)/(hi-lo)*(h-3),P=L.map((v,i)=>[(i-1)*s,y(v)]);let d='M'+P[0].map((x)=>x.toFixed(1));for(let i=1;i<P.length;i++){const a=P[i-1],b=P[i],m=(a[0]+b[0])/2;d+=`C${m.toFixed(1)},${a[1].toFixed(1)} ${m.toFixed(1)},${b[1].toFixed(1)} ${b[0].toFixed(1)},${b[1].toFixed(1)}`}return {d,s,y:P[P.length-1][1]}}
const span=(k)=>{const a=Math.min(...H[k]),b=Math.max(...H[k]);if(k==='cpu')return [0,Math.max(40,b*1.15)];const c=(a+b)/2,r=Math.max(6,(b-a)*.7);return [c-r,c+r]};
const SVG=(w,h)=>`<svg viewBox="0 0 ${w} ${h}" width="${w}" height="${h}" aria-hidden="true"><g><path class="ar"/><path class="li"/></g><circle r="2.2" cx="${w-2.5}"/></svg>`;
const bx=document.createElement('div');bx.className='gs';bx.setAttribute('role','group');bx.setAttribute('aria-label','這台電腦的即時狀況');
bx.innerHTML=`<button class="gf" data-gf><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 5l7 7-7 7"/></svg></button>${K.map((k)=>`<div class="gw" data-w="${k}"><button class="g" data-g="${k}"><b>${M[k].n}</b>${SVG(30,18)}<span></span></button></div>`).join('')}`;
const pn=document.createElement('div');pn.className='gp';pn.setAttribute('role','dialog');
const calm=()=>matchMedia('(prefers-reduced-motion:reduce)').matches;
function paint(k,mv){const c=bx.querySelector(`[data-g="${k}"]`);if(!H[k])return;const l=lv(k),[a,b]=span(k),p=path(H[k],30,18,a,b);c.dataset.l=l;
 c.querySelector('b').textContent=M[k].n+(l?M[k].bad:'');c.querySelector('span').textContent=val(k);c.setAttribute('aria-label',`${M[k].n} ${val(k)}${l?' '+M[k].bad:''},點開看最近 10 分鐘`);c.title='點開看最近 10 分鐘';
 c.querySelector('.li').setAttribute('d',p.d);c.querySelector('.ar').setAttribute('d',p.d+`L30,18L${-p.s},18Z`);c.querySelector('circle').setAttribute('cy',p.y.toFixed(1));
 if(mv&&!calm())c.querySelector('g').animate([{transform:`translateX(${p.s}px)`},{transform:'none'}],{duration:520,easing:'cubic-bezier(.4,0,.2,1)'})}
/* 哪幾格要露出來:沒有的不佔位;放不下時先收最不急的;收合或閒置只留最該注意的一格 */
function shown(){const L=K.filter((k)=>H[k]).sort((a,b)=>lv(b)-lv(a)||RANK.indexOf(a)-RANK.indexOf(b));if(fold||idle)return L.slice(0,1);const w=bx.parentNode?bx.parentNode.clientWidth:1100,ph=w<480;let room=w/2-(ph?24:32)-(ph?8:18)-(ph?6:33);const r=[];for(const k of L){const n=M[k].w+(lv(k)?26:0);if(r.length&&n>room)break;room-=n;r.push(k)}return r}
function fit(){const s=shown();for(const w of bx.querySelectorAll('.gw')){const o=!s.includes(w.dataset.w);w.classList.toggle('off',o);w.firstChild.tabIndex=o?-1:0}{let d=bx.querySelector('[data-todo="res.gauge"]');if(!s.length&&!d){d=document.createElement('button');d.type='button';d.className='g gdash';d.dataset.todo='res.gauge';d.textContent='—';d.title='這台電腦的即時狀況:讀不到';d.setAttribute('aria-label',d.title);d.addEventListener('click',(e)=>{e.stopPropagation();window.__r40Todo&&window.__r40Todo()});bx.append(d)}else if(s.length&&d)d.remove()}
 const f=bx.querySelector('.gf'),o=!(fold||idle);if(f.getAttribute('aria-expanded')!==String(o)){f.setAttribute('aria-expanded',o);f.setAttribute('aria-label',o?'往右收起來':'往左展開');f.title=f.getAttribute('aria-label')}}
function big(){parent.postMessage({gauge:!!open},location.origin);if(!open){pn.remove();return}const k=open,m=M[k],h=H[k];if(pn.parentNode!==bx.parentNode)bx.parentNode.append(pn);
 const keep=pn.contains(document.activeElement)&&document.activeElement.dataset.gt;
 let g='<p class="no">這台讀不到'+m.n+',所以平常不佔位置。</p>';
 if(h){const c=clock(),n=REC.live?Math.max(3,Math.min(62,Math.floor((c-REC[k][0][0])/10)+2)):62,L=Array.from({length:n},(_,i)=>at(k,c-(n-1-i)*10)),W=5.5*(n-2),p=path(L,W,104,0,100),T=k==='cpu'?raw('topc',c)[1]:k==='mem'?raw('topm',c)[1]:null,d=free();
  g=`<div class="gbig" data-l="${lv(k)}"><svg viewBox="0 0 330 104" width="100%" role="img" aria-label="最近 10 分鐘的${m.n}"><path class="gr" d="M0,1.5H330M0,52H330M0,102.5H330"/><g transform="translate(${330-W} 0)"><path class="ar" d="${p.d}L${W},104L${-p.s},104Z"/><path class="li" d="${p.d}"/></g></svg><i>${k==='temp'?'100°':'100%'}</i><i>50</i><i>0</i></div><div class="ax"><span>${n<62?REC.at+' 開始量':'10 分鐘前'}</span><span>現在</span></div>${T&&T.length?`<h5>最吃${m.n==='CPU'?' CPU':m.n}的</h5><ul>${T.map(([n,v])=>`<li>${n}<b>${k==='cpu'?v+'%':v+' GB'}</b></li>`).join('')}</ul>`:k==='disk'?`<p>共 ${d[2]}G,剩 ${Math.round(d[1])}G。</p>`:''}`}
 pn.setAttribute('aria-label',m.n);pn.innerHTML=`<header><b>${m.n}</b><strong data-l="${lv(k)}">${val(k)}${lv(k)?' '+m.bad:''}</strong><button data-gx aria-label="關閉">✕</button></header><nav>${K.filter((x)=>H[x]||x===k).map((x)=>`<button data-gt="${x}" aria-pressed="${x===k}">${M[x].n}<small>${val(x)}</small></button>`).join('')}</nav>${g}<footer>每 ${ev(k)} 秒一個新數字 · 看不到這個畫面時不量<br>${REC&&REC.live?`從 ${REC.at} 開始量(這一頁打開才開始量,更早的沒有紀錄)`:`預覽播的是這台 Mac 今天 ${REC?REC.at:'—'}–${REC?REC.to:'—'} 的真實紀錄${mode==='hot'?',再調高成吃緊的樣子':''}`}</footer>`;
 if(keep)pn.querySelector(`[data-gt="${keep}"]`)?.focus()}
const seen=()=>{const f=window.frameElement;return !document.hidden&&innerWidth>0&&!(f&&f.closest('[inert],[hidden]'))};
function tick(){clearTimeout(tm);const c=Date.now(),id=c-last>60000;if(id!==idle){idle=id;fit()}
 if(seen()){const slow=c-last>300000;for(const k of K)if(H[k]&&c>=due[k]){const v=at(k,clock());H[k].push(v);H[k].shift();due[k]=c+(slow?Math.max(10,ev(k)):ev(k))*1000;if(!bx.querySelector(`[data-w="${k}"]`).classList.contains('off'))paint(k,true);else paint(k);window.__gn=(window.__gn||0)+1}fit();if(open)big()}
 tm=setTimeout(tick,c-last>300000?10000:2000)}
const all=()=>{fill();for(const k of K)paint(k);fit();big()};
function act(){last=Date.now();if(idle){idle=false;fit();tick()}}
for(const e of ['pointermove','pointerdown','keydown','wheel'])addEventListener(e,act,{passive:true,capture:true});
addEventListener('message',(e)=>{if(e.origin!==location.origin)return;if(e.source!==parent||!e.data)return;if(e.data.act)act();if(e.data.res){mode=e.data.res;all()}});
document.addEventListener('visibilitychange',()=>{if(!document.hidden){all();tick()}});
document.addEventListener('click',(e)=>{const t=e.target.closest('[data-gf],[data-g],[data-gt],[data-gx]');if(!t){if(open&&!e.target.closest('.gp')){open='';big()}return}e.stopPropagation();e.preventDefault();const d=t.dataset;
 if('gf' in d){fold=!fold;idle=false;try{localStorage.setItem('aib.r40.gauge',fold?'0':'1')}catch(x){}fit()}else if(d.g){open=open===d.g?'':d.g;big()}else if(d.gt){open=d.gt;big()}else{const k=open;open='';big();bx.querySelector(`[data-g="${k}"]`)?.focus()}},true);
document.addEventListener('keydown',(e)=>{if(e.key==='Escape'&&open){e.stopPropagation();const k=open;open='';big();bx.querySelector(`[data-g="${k}"]`)?.focus()}},true);
window.__dlg.hd.append(bx);addEventListener('resize',fit);all();tick();
window.__gauge={quiet(s){last=Date.now()-s*1000;tick()},get shown(){return shown()},get idle(){return idle}};
})();
