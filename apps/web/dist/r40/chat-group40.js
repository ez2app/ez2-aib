// 由 apps/web/tools/r40-chat.mjs 從 r40b 搬過來(chat-group40.js);要改請改 r40b 原稿或搬法，不要手改這個檔
/* 共同對話 = 通訊軟體式的群組。資料來自假伺服器的 posts;產品原本那份清單藏起來,不動它 */
(function(){
const SE=window.__SEATS||[],PO=window.__posts,ACT=window.__act,Q=(s,r=document)=>r.querySelector(s),QA=(s,r=document)=>[...r.querySelectorAll(s)];
const E=(t)=>String(t??'').replace(/[&<>"]/g,(c)=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;'}[c]));
const COL=['#5aa9ff','#ff8f6b','#57cc8a','#b692ff','#36c5d0','#f2789f','#b7c15a','#d69a6a','#8fa3ff','#7fd0b2'];
const IC={crown:'<svg viewBox="0 0 24 24"><path d="M4 18h16l1.4-9-5 3.4L12 5 7.6 12.4 2.6 9z" fill="currentColor"/></svg>',x:'<svg viewBox="0 0 24 24"><path d="M6 6l12 12M18 6L6 18"/></svg>'};
const sid=(m)=>String(m.from_seat||'').replace(/^seat_/,''),seat=(id)=>SE.find((s)=>s.id===id),ix=(id)=>SE.findIndex((s)=>s.id===id);
const name=(id)=>id==='andy'?'你':id==='system'?'AIB':(seat(id)?.n||'AI');
const ch=(n)=>{const t=n.replace(/^(AIB\s*2?(\.0)?|心\+)\s*/,'').trim()||n;return [...t][0]};
const col=(id)=>id==='andy'?'#e8b83a':id==='system'?'var(--dim)':(window.r40color&&window.r40color.css(id))||COL[Math.max(0,ix(id))%COL.length];
/* 右下角品牌小標;小頭像(收成一行、引用框)放不下就不畫,名片上用大一號 */
const BK={claude:'bc',codex:'bx',agy:'bg',grok:'bk',copilot:'bp'},BN={claude:'Claude',codex:'Codex',agy:'Antigravity',grok:'Grok',copilot:'Copilot'},bk=(id)=>{const k=seat(id)?.ai;return BK[k]?k:''};
/* r40-chat C9:品牌小標移到 chat-brands.css */
const bm=(id)=>bk(id)?`<span class="gz-bm ${BK[bk(id)]}"><i></i></span>`:'';
const av=(id,c='')=>`<span class="gz-av ${c}" data-st="--c:${col(id)}" aria-hidden="true">${id==='andy'?IC.crown:E(ch(name(id)))}${c.includes('s')&&!c.includes('k')?'':bm(id)+((window.parent.r40src&&window.parent.r40src.tag(id))||'')}</span>`;
const hm=(t)=>{const d=new Date(t);return String(d.getHours()).padStart(2,'0')+':'+String(d.getMinutes()).padStart(2,'0')};
const day=(t)=>{const d=new Date(t),n=new Date(),k=(x)=>x.toDateString();if(k(d)===k(n))return '今天';if(k(d)===k(new Date(n-864e5)))return '昨天';return (d.getMonth()+1)+'/'+d.getDate()};
const one=(t)=>String(t||'').replace(/\s+/g,' ').trim();
const bare=(t)=>{let h=String(t||'');for(const s of [...SE].sort((a,b)=>b.n.length-a.n.length))h=h.replaceAll('@'+s.n,'');h=h.replace(/(?<![A-Za-z0-9._%+-])[@@](全部|全員|大家(?!好|早|午安|晚安|辛苦)|所有人|(?:all|everyone)(?![A-Za-z0-9_]))/gi,'');return one(h)||one(t)};
const ALL=/(?<![A-Za-z0-9._%+-])[@@](全部|全員|大家(?!好|早|午安|晚安|辛苦)|所有人|(?:all|everyone)(?![A-Za-z0-9_]))/i,ALLG=new RegExp(ALL.source,'gi');window.__isAll=(t)=>ALL.test(String(t||''));
const body=(t)=>{let h=(window.__aibMd||E)(t).replace(ALLG,(x)=>`<b class="gz-at" data-st="--c:#e8b83a">${x}</b>`);for(const s of [...SE].sort((a,b)=>b.n.length-a.n.length))h=h.replaceAll('@'+E(s.n),`<b class="gz-at" data-st="--c:${col(s.id)}">@\u2060${E(s.n)}</b>`);return h};
const img=(k)=>window.__IMG[k]||k;
const box=document.createElement('section');box.className='gz';box.tabIndex=0;box.setAttribute('role','log');box.setAttribute('aria-label','共同對話');
const bar=document.createElement('div'),list=document.createElement('div'),typ=document.createElement('div'),dn=document.createElement('button'),rep=document.createElement('div');
bar.className='gz-bar';list.className='gz-l';typ.className='gz-t';dn.className='gz-dn aibback';dn.type='button';dn.innerHTML='<i><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 5v13M6 12.5l6 6 6-6"/></svg></i><span></span><em class="who" aria-hidden="true"></em>';rep.className='gz-rep';dn.hidden=rep.hidden=true;box.append(bar,list,typ);
/* 收合:off=收起來的,pin=你自己打開的(不再自動收) */
const off=new Set(),pin=new Set(),full=new Set();let auto=true,unseen=0,ubys=[],sv=0,stick=true,comp={re:'',imgs:[]};
const shut=new Set(),keepShut=()=>{try{localStorage.setItem('aib.r40.grp.fold',JSON.stringify({s:[...shut].slice(-300),o:[...pin].slice(-300)}))}catch(e){}};
try{const v=JSON.parse(localStorage.getItem('aib.r40.grp.fold')||'{}');for(const k of v.s||[]){shut.add(k);off.add(k)}for(const k of v.o||[])pin.add(k)}catch(e){}
try{auto=localStorage.getItem('aib.r40.grp.auto')!=='0'}catch(e){}
const key=(m)=>m.t||m.id,closed=(m)=>!m.t||PO.some((x)=>x.t===m.t&&x.kind==='sum');
const MC={'開心':'g','期待':'g','安心':'g','放心':'g','感謝':'p','佩服':'p','好奇':'b','疑惑':'b','在想':'b','擔心':'o','有點擔心':'o','著急':'r','不同意':'r','累':'n','不好意思':'n','輕鬆':'g','有信心':'g'},moods=(m)=>!m.mood?[]:(Array.isArray(m.mood[0])?m.mood:[m.mood]).slice(0,3);
const read=(m)=>Object.keys(m.reads||{}).length;
function bub(m,first){const id=sid(m),me=id==='andy',r=m.re&&PO.find((x)=>x.id===m.re),n=read(m),asks=m.ask?.length?m.ask.map((s)=>[s,PO.find((x)=>x.re===m.id&&sid(x)===s&&x.kind!=='sum')]):[];
 const rx={};for(const [e,w] of m.rx||[])(rx[e]=rx[e]||[]).push(name(w));
 const im=m.imgs||[];
 return `${me?'':`<button class="gz-ab" ${id==='system'?'disabled ':''}data-gzgo="${E(id)}" ${first?`aria-label="${E((window.__seatTip&&window.__seatTip(id))||'開 '+name(id)+' 的個別對話')}" title="${E((window.__seatTip&&window.__seatTip(id))||'開個別對話')}"`:'tabindex="-1" aria-hidden="true"'}>${first?av(id):''}</button>`}<div class="gz-c">${first&&!me?`<div class="gz-n" data-st="--c:${col(id)}">${E(name(id))}${id==='system'?'':`<small>${E(id)}</small>`}</div>`:''}<div class="gz-r"><div class="gz-b${me?'':' sc'}"${me?'':` data-st="--c:${col(id)}"`} title="點一下收成一行"><button class="gz-z" data-gzz="${m.id}" aria-label="收起這一則" title="收起這一則"><svg viewBox="0 0 24 24"><path d="M6 15l6-6 6 6"/></svg></button>${m.kind?`<span class="gz-k">${m.kind==='ask'?'遇事不決':'結論'}</span>`:''}${r?`<button class="gz-q" data-gzto="${r.id}" data-st="--c:${col(sid(r))}" title="跳到原本那一句"><b>${E(name(sid(r)))}</b><span>${E(bare(r.body)||'圖片')}</span>${r.imgs?.length&&(sid(r)==='andy'||sid(r)===id)?`<img src="${img(r.imgs[0])}" alt="">`:''}</button>`:m.re?'<div class="gz-q"><span>原訊息已不在</span></div>':''}${m.body?`<div class="gz-x${full.has(m.id)?' all':''}">${body(m.body)}</div><button class="gz-m" data-gzm="${m.id}" hidden>${full.has(m.id)?'收短':'展開全文'}</button>`:''}${m.body&&window.__r40Arts&&sid(m)!=='andy'&&sid(m)!=='system'&&!/^human:/.test(String(m.from_seat||''))?window.__r40Arts.block(m.body,'g:'+m.id,String(m.from_seat||'')):''}${m.meeting?AIBMeet.cardHTML(mtM(m))+((window.__r40Review&&window.__r40Review(m))||''):''}${im.length?`<div class="gz-i n${Math.min(im.length,3)}">${im.slice(0,3).map((k,i)=>`<button data-gzi="${m.id}:${i}" aria-label="放大第 ${i+1} 張圖"><img src="${img(k)}" alt="截圖 ${i+1}">${i===2&&im.length>3?`<i>+${im.length-3}</i>`:''}</button>`).join('')}</div>`:''}${m.file?`<div class="gz-f"><i>${E(m.file[0].split('.').pop().toUpperCase())}</i><span><b>${E(m.file[0])}</b><small>${E(m.file[1])}</small></span></div>`:''}${m.work?`<details class="gz-w"><summary>做了 ${m.work.length} 件事</summary><ul>${m.work.map((w)=>`<li>${E(w)}</li>`).join('')}</ul></details>`:''}</div><div class="gz-s"><button data-gzrd="${m.id}">${n?`已讀 ${n}`:'已送達'}</button><time>${hm(m.created)}</time></div><div class="gz-h"><button data-gzre="${m.id}">回覆</button><button data-gzup="${m.id}" aria-label="選一個表情">☺ 表情</button>${!me&&window.__r40Agree?window.__r40Agree.btn(m):''}</div></div>${moods(m).length||Object.keys(rx).length?`<div class="gz-e">${moods(m).map((v)=>`<span class="gz-md m-${MC[v[1]]||'n'}" tabindex="0" data-gzwho="m|${m.id}|${E(v[1])}">${E(v[0])} <b>${E(v[1])}</b>${v[2]?' · '+E(v[2]):''}</span>`).join('')}${Object.entries(rx).sort((a,b)=>(b[0]==='agree')-(a[0]==='agree')).map(([e,w])=>`<button class="gz-rx${e==='agree'?' gz-agc':''}${w.includes('你')?' on':''}" data-gzrx="${m.id}:${e}" data-gzwho="r|${m.id}|${e}" aria-label="${e==='agree'&&window.__r40Agree?E(window.__r40Agree.aria(w.length,w.join('、'))):`${e} ${w.length} 位:${E(w.join('、'))}`}">${e==='agree'?(window.__r40Agree?E(window.__r40Agree.word()):'認同'):e}<b>${w.length}</b></button>`).join('')}</div>`:''}${asks.length?`<div class="gz-ask"><b>已回 ${asks.filter((a)=>a[1]).length}/${asks.length}</b>${asks.map(([s,a])=>a?`<button data-gzto="${a.id}" title="${E(name(s))} 已回,點了跳過去">${av(s,'s')}<i>✓</i></button>`:`<span title="${E(name(s))} 還沒回">${av(s,'s wait')}</span>`).join('')}${asks.some((a)=>!a[1])?`<small>還沒回:${asks.filter((a)=>!a[1]).map(([s])=>E(name(s))).join('、')}</small>`:''}${m.t?`<button class="gz-zt" data-gzzt="${E(key(m))}">收起整串</button>`:''}</div>`:''}</div>`}
function mini(m,solo){const id=sid(m),k=solo?m.id:key(m),T=m.t&&!solo?PO.filter((x)=>x.t===k):[m],s=m.t&&!solo&&T.find((x)=>x.kind==='sum'),im=T.filter((x)=>sid(x)==='andy'||sid(x)===id).flatMap((x)=>x.imgs||[])[0];
 return `<button class="gz-o" data-gzopen="${E(k)}" title="點一下打開">${av(id,'s')}<b data-st="--c:${col(id)}">${E(name(id))}</b>${m.t&&!solo?'<em>遇事不決</em>':''}<span>${E(bare(m.body)||'圖片')}${s?` → ${T.length-2} 席已回,${E(one(s.body))}`:''}</span>${im?`<img src="${img(im)}" alt="">`:''}<i>${solo||!m.t?moods(m).map((v)=>E(v[0])).join(''):''}</i><time>${hm(m.created)}</time></button>`}
const sig=new Map();
function draw(){const near=atEnd(),rows=[];let p=null,d='';if(window.__olderHas&&window.__olderHas()){const w=window.__olderBusy&&window.__olderBusy();rows.push({id:'older',c:'gz-older',h:`<button type="button" data-gzolder${w?' disabled':''}>${w?'讀取中…':'看更早的對話'}</button>`})}
 for(const m of PO){const k=key(m),o=off.has(k),dd=day(m.created);if(dd!==d){d=dd;rows.push({id:'d'+dd,c:'gz-d',h:`<span>${dd}${window.__GROUPDEMO?' · 示範對話':''}</span>`});p=null}
  if(o){if(m.t&&PO.find((x)=>x.t===k)!==m)continue;rows.push({id:m.id,k,c:'gz-p min',h:mini(m)});p=null;continue}
  if(m.t&&off.has(m.id)){rows.push({id:m.id,k,c:'gz-p min',h:mini(m,true)});p=null;continue}
  if(m.kind==='review'){rows.push({id:m.id,k,c:'gz-d gz-rvl',h:`<span>${E(bare(m.body))}</span>`});p=null;continue}
  const id=sid(m),first=!p||sid(p)!==id||new Date(m.created)-new Date(p.created)>3e5||!!m.kind||p.kind==='ask';
  rows.push({id:m.id,k,c:'gz-p'+(id==='andy'?' me':'')+(first?' first':'')+(m.kind?' '+m.kind:''),h:bub(m,first)});p=m}
 const old=new Map([...list.children].map((x)=>[x.dataset.id,x]));let at=null;
 for(const r of rows){let x=old.get(r.id);const fresh=!x;if(!x){x=document.createElement('article');x.dataset.id=r.id}old.delete(r.id);
  const s=r.c+r.h;if(sig.get(r.id)!==s||fresh){const op=Q('details',x)?.open;x.className=r.c;x.innerHTML=r.h;if(op&&Q('details',x))Q('details',x).open=true;x.dataset.k=r.k||'';sig.set(r.id,s);
   if(fresh&&ready&&r.c.startsWith('gz-p')&&!r.c.includes('min')&&!matchMedia('(prefers-reduced-motion:reduce)').matches)x.animate([{opacity:0,transform:'translateY(10px)'},{opacity:1,transform:'none'}],{duration:280,easing:'cubic-bezier(.2,.7,.2,1)'})}
  const nx=at?at.nextSibling:list.firstChild;if(nx!==x)list.insertBefore(x,nx);at=x}
 for(const x of old.values()){sig.delete(x.dataset.id);x.remove()}
 for(const x of QA('.gz-x',list)){const b=x.nextElementSibling,h=x.scrollHeight-x.clientHeight>4||x.classList.contains('all');if(b.hidden===h)b.hidden=!h}
 if(near&&stick)end();bars()}
const ready0=performance.now();let ready=false;setTimeout(()=>{ready=true},600);
function typing(){const TU=window.__turn,L=TU?Object.keys(TU).filter((id)=>seat(id)).map((id)=>[id,{l:(ACT[id]&&ACT[id].l)||'想與回覆',at:TU[id]}]):Object.entries(ACT).filter(([id])=>seat(id));const near=atEnd(),now=Date.now();
 const k=L.map(([id,a])=>id+a.l).join();if(typ.dataset.k!==k){typ.dataset.k=k;typ.innerHTML=L.map(([id,a])=>`<div class="gz-ty" data-ty="${E(id)}">${av(id)}<div><div class="gz-n" data-st="--c:${col(id)}">${E(name(id))}</div><div class="gz-r"><span class="gz-dots" aria-label="正在回話"><i></i><i></i><i></i></span><span class="gz-do">${E(a.l)}<time></time></span></div></div></div>`).join('')}
 for(const x of QA('.gz-ty',typ)){const a=TU?{at:TU[x.dataset.ty]}:ACT[x.dataset.ty],s=a&&a.at?Math.floor((now-a.at)/1000):0,t=s>=2?` · ${s<60?s+' 秒':Math.floor(s/60)+' 分鐘'}`:'',y=Q('time',x);if(y.textContent!==t)y.textContent=t}
 if(near&&stick)end()}
let mine=0;const atEnd=()=>box.scrollHeight-box.scrollTop-box.clientHeight<60,end=()=>{if(up()){stick=false;return}go()},go=()=>{box.scrollTop=box.scrollHeight;mine=box.scrollTop},up=()=>box.isConnected&&stick&&box.clientHeight>0&&mine-box.scrollTop>8&&box.scrollHeight-box.clientHeight-box.scrollTop>8&&box.scrollHeight-box.clientHeight>=mine-8;
/* 說完、整則在上框線以上的,停下來才收;收的時候盯住第一則看得見的,畫面不跳 */
function keep(f){const top=box.getBoundingClientRect().top,a=[...list.children].find((x)=>x.getBoundingClientRect().bottom>top+1),y=a&&a.getBoundingClientRect().top,e=atEnd();f();draw();if(e&&stick)end();else if(a&&a.isConnected)box.scrollTop+=a.getBoundingClientRect().top-y;sv=box.scrollTop;bars()}
function fold(){if(!auto||box.hidden||!box.clientHeight)return;const top=box.getBoundingClientRect().top,by={};for(const x of list.children){const k=x.dataset.k;if(!k||off.has(k)||pin.has(k))continue;by[k]=Math.max(by[k]??-1e9,x.getBoundingClientRect().bottom)}
 const go=Object.keys(by).filter((k)=>by[k]<=top&&closed(PO.find((m)=>key(m)===k)));if(go.length)keep(()=>go.forEach((k)=>off.add(k)))}
function bars(){const n=off.size,t=box.scrollTop<40,o=pin.size;const h=n||o||!auto?`${n?`<button data-gzb="${t?'all':'top'}">${t?`打開上面 ${n} 則`:`↑ 上面收了 ${n} 則`}</button>`:o&&auto?'<button data-gzb="shut">再收起來</button>':''}<button data-gzb="auto" role="switch" aria-checked="${auto}">自動收合<i></i></button>`:'';if(bar.__h!==h){const f=bar.contains(document.activeElement)&&document.activeElement.dataset.gzb;bar.__h=h;bar.innerHTML=h;if(f)(Q(`[data-gzb="${f}"]`,bar)||box).focus({preventScroll:true})}bar.hidden=!h;
 const e=atEnd();if(e){unseen=0;ubys=[]}dn.hidden=e||box.hidden;dnPaint()}
/* 「回到最新」(9ad07 q_9d7271ca,跟 ws.js 那顆同一套 .aibback):往上捲離底就出現;有新的 = 整顆重點色 + N 則新訊息(99+)+ 最近三位的小頭像;多了箭頭點兩下;四語 */
const DNW={'zh-TW':['回到最新','{n} 則新訊息','{n} 則新訊息,回到最新'],en:['Back to latest','{n} new messages','{n} new messages, back to latest'],ja:['最新へ戻る','新着 {n} 件','新着 {n} 件、最新へ戻る'],ko:['최신으로','새 메시지 {n}개','새 메시지 {n}개, 최신으로']};
function dnPaint(){const W=DNW[(window.AIBMeet&&AIBMeet.lang&&AIBMeet.lang())||'zh-TW']||DNW['zh-TW'],n=unseen,num=n>99?'99+':String(n),k=(n?num+'|'+ubys.join(','):'')+W[0];if(dn.dataset.k===k)return;const prev=+(dn.dataset.n||0);dn.dataset.k=k;dn.dataset.n=n;dn.classList.toggle('new',n>0);
 const [x,y]=W[1].split('{n}');Q('span',dn).innerHTML=n?`${E(x)}<b>${num}</b>${E(y||'')}`:E(W[0]);dn.setAttribute('aria-label',n?W[2].replace('{n}',num):W[0]);
 Q('.who',dn).innerHTML=n?ubys.slice(-3).map((id)=>`<u data-st="--c:${col(id)}">${E(ch(name(id)))}</u>`).join(''):'';if(n>prev){dn.classList.remove('hop');void dn.offsetWidth;dn.classList.add('hop')}}
let tm=0,pt=0;box.addEventListener('scroll',()=>{if(box.isConnected&&box.clientHeight){if(box.scrollTop||!sv)sv=box.scrollTop}stick=atEnd();if(stick)mine=box.scrollTop;pop();bars();clearTimeout(tm);tm=setTimeout(fold,260)},{passive:true});
function jump(id){const m=PO.find((x)=>x.id===id);if(!m)return;if(off.has(key(m))||off.has(id))keep(()=>{for(const k of [key(m),id]){off.delete(k);shut.delete(k)}pin.add(key(m));keepShut()});stick=false;const x=Q(`[data-id="${id}"]`,list);if(!x)return;const b=x.getBoundingClientRect(),c=box.getBoundingClientRect();box.scrollTo({top:box.scrollTop+b.top-c.top-Math.max(40,(c.height-b.height)/2),behavior:'smooth'});x.classList.remove('hit');void x.offsetWidth;x.classList.add('hit');setTimeout(()=>x.classList.remove('hit'),1800)}
/* 已讀名單 */
let pp=null;function pop(html,a){if(pp){pp.remove();pp=null}if(!html)return;pp=document.createElement('div');pp.className='gz-pop';pp.setAttribute('role','dialog');pp.setAttribute('aria-label','已讀');pp.innerHTML=html;document.body.append(pp);const r=a.getBoundingClientRect(),w=pp.offsetWidth,h=pp.offsetHeight;pp.style.left=Math.max(8,Math.min(innerWidth-w-8,r.left+r.width/2-w/2))+'px';pp.style.top=(r.top-h-8>8?r.top-h-8:Math.min(innerHeight-h-8,r.bottom+8))+'px'}
const who=(m)=>{const f=sid(m),R=Object.entries(m.reads||{}).sort((a,b)=>a[1]-b[1]),N=SE.filter((s)=>s.id!==f&&!(m.reads||{})[s.id]);return `<h5>已讀 ${R.length}</h5>${R.map(([s,t])=>`<p>${av(s,'s')}<span>${E(name(s))}</span><time>${t>0?hm(t):'時間不明'}</time></p>`).join('')}${N.length?`<h5>已送達,還沒讀 ${N.length}</h5>${N.map((s)=>`<p>${av(s.id,'s wait')}<span>${E(s.n)}</span></p>`).join('')}`:''}`};
/* 誰按的 */
let hv=null,hk='';const cd=(id)=>id==='andy'?'':`<small>${E(id)}${bk(id)?' · '+BN[bk(id)]:''}</small>`;
function card(a){const k=a?a.dataset.gzwho:'';if(k===hk&&hv)return;hv?.remove();hv=null;hk=k;if(!a)return;const [t,id,v]=k.split('|'),m=PO.find((x)=>x.id===id);if(!m)return;let h='';
 if(t==='r'){const L=(m.rx||[]).filter((x)=>x[0]===v);h=`<h5>${v==='agree'&&window.__r40Agree?E(window.__r40Agree.head(L.length)):`${v} ${L.length} 位按的`}</h5>${L.map((x)=>`<p>${av(x[1],'s k')}<span>${E(name(x[1]))}${cd(x[1])}</span>${x[2]?`<time>${hm(x[2])}</time>`:''}</p>`).join('')}`}
 else{const q=moods(m).find((x)=>x[1]===v);if(!q)return;const f=sid(m);h=`<h5>${E(q[0])} ${E(q[1])}</h5><p>${av(f,'s k')}<span>${E(name(f))}${cd(f)}</span><time>自己寫的 · ${hm(m.created)}</time></p>${q[2]?`<p class="why">${E(q[2])}</p>`:''}`}
 hv=document.createElement('div');hv.className='gz-pop gz-who';hv.setAttribute('role','tooltip');hv.innerHTML=h;document.body.append(hv);const r=a.getBoundingClientRect(),w=hv.offsetWidth,H=hv.offsetHeight;hv.style.left=Math.max(8,Math.min(innerWidth-w-8,r.left+r.width/2-w/2))+'px';hv.style.top=(r.top-H-7>8?r.top-H-7:r.bottom+7)+'px'}
for(const [on,ev] of [[1,'pointerover'],[1,'focusin'],[0,'pointerleave'],[0,'focusout']])document.addEventListener(ev,(e)=>card(on&&!lb&&!pp&&e.target.closest?.('[data-gzwho]')||null),on?false:true);
document.addEventListener('scroll',()=>card(null),true);
/* 看大圖 */
let lb=null;function big(m,i,from){const L=m.imgs;unbig();lb=document.createElement('div');lb.className='gz-lb';lb.setAttribute('role','dialog');lb.setAttribute('aria-modal','true');lb.setAttribute('aria-label','看大圖');const put=()=>{lb.innerHTML=`${sid(m)!=='andy'?`<p class="gz-lbw" data-lbw>${E(name(sid(m)))}(${E(sid(m))})貼的圖</p>`:''}<figure><img src="${img(L[i])}" alt="截圖 ${i+1}"><figcaption>${E(name(sid(m)))} · ${hm(m.created)}${L.length>1?` · ${i+1}/${L.length}`:''}</figcaption></figure>${L.length>1?'<button data-lb="-1" aria-label="上一張">‹</button><button data-lb="1" aria-label="下一張">›</button>':''}<button data-lb="0" aria-label="關閉">${IC.x}</button>`};put();lb.from=from;lb.step=(n)=>{i=(i+n+L.length)%L.length;put();Q('[data-lb="0"]',lb).focus()};document.body.append(lb);Q('[data-lb="0"]',lb).focus()}
function unbig(){if(lb){const f=lb.from;lb.remove();lb=null;f?.isConnected&&f.focus({preventScroll:true})}}
/* 開會:小卡、完整對話、縮圖放大都交給共用的 meet34.js;這裡只把一則訊息換成它要的樣子 */
AIBMeet.onLang(()=>window.__grp?.changed());
const mtM=(m)=>{const T=m.meeting;return{key:m.id,title:T.title,at:hm(m.created),summary:T.summary,people:T.people.map((id)=>({n:name(id),c:col(id)})),rows:T.rows.map((r)=>({who:{n:name(r.id),c:col(r.id)},at:r.at,text:r.text,kind:r.kind,mood:r.mood,imgs:(r.imgs||[]).map((k,i)=>({src:img(k),n:(r.cap&&r.cap[i])||'截圖 '+(i+1)}))})),end:T.end||[]}};
let md=null;function meetDlg(m,from){const T=m?.meeting;if(!T)return;unmeet();md=document.createElement('div');md.className='gz-mtov';md.setAttribute('role','dialog');md.setAttribute('aria-modal','true');md.setAttribute('aria-label',T.title);md.from=from;
 md.innerHTML=`<div class="gz-mtd"><header><div><h3>${E(T.title)}</h3><small>${T.people.length} 位 AI 參與 · 共 ${T.rows.length} 則發言</small></div><button class="gz-mtx" data-mtclose aria-label="關閉">${IC.x}</button></header><div class="gz-mtl">${T.rows.map((r)=>`<div class="gz-mtr${r.kind==='sum'?' sum':''}">${av(r.id,'s')}<div><div class="gz-mtn"><b data-st="--c:${col(r.id)}">${E(name(r.id))}</b><time>${E(r.at)}</time></div><p>${E(r.text)}</p>${r.mood?`<div class="gz-e">${(Array.isArray(r.mood[0])?r.mood:[r.mood]).map((v)=>`<span class="gz-md m-${MC[v[1]]||'n'}">${E(v[0])} <b>${E(v[1])}</b>${v[2]?' · '+E(v[2]):''}</span>`).join('')}</div>`:''}</div></div>`).join('')}</div></div>`;
 document.body.append(md);Q('[data-mtclose]',md).focus()}
function unmeet(){if(md){const f=md.from;md.remove();md=null;f?.isConnected&&f.focus({preventScroll:true})}}
/* 回覆某一句、附圖 */
function comps(){const r=comp.re&&PO.find((x)=>x.id===comp.re);rep.hidden=!r&&!comp.imgs.length||box.hidden;rep.innerHTML=(r?`<div class="gz-q" data-st="--c:${col(sid(r))}"><b>回覆 ${E(name(sid(r)))}</b><span>${E(one(r.body)||'圖片')}</span></div>`:'')+comp.imgs.map((k,i)=>`<span class="gz-th"><img src="${img(k)}" alt="要送的圖 ${i+1}"><button data-gzrm="${i}" aria-label="拿掉這張圖">${IC.x}</button></span>`).join('')+(r?`<button class="gz-no" data-gzno aria-label="不回覆這一句">${IC.x}</button>`:'');window.__dlg?.place?.()}
window.__compose={take(){const c=comp;comp={re:'',imgs:[]};setTimeout(comps);stick=true;return c},add(k){comp.imgs.push(k);comps()},back(re,L){if(!comp.re)comp.re=re||'';comp.imgs.unshift(...L);comps()}};
const files=(L)=>{for(const f of L)if(/^image\//.test(f.type)){const r=new FileReader();r.onload=()=>window.__compose.add(r.result);r.readAsDataURL(f)}};
document.addEventListener('paste',(e)=>{const L=[...(e.clipboardData?.files||[])].filter((f)=>/^image\//.test(f.type));if(L.length&&!box.hidden){e.preventDefault();e.stopPropagation();files(L)}},true);
document.addEventListener('dragover',(e)=>{if(!box.hidden)e.preventDefault()},true);
document.addEventListener('drop',(e)=>{if(e.dataTransfer?.files.length&&!box.hidden){e.preventDefault();e.stopPropagation();files(e.dataTransfer.files)}},true);
function react(b){if(window.__r40React){const v=b.dataset.gzrx,i=v.indexOf(':');card(null);window.__r40React(v.slice(0,i),v.slice(i+1));return}card(null);if(window.__wsSay){window.__wsSay('這個功能還沒接上:表情選了不會存,別人也看不到','err');return}const v=b.dataset.gzrx,i=v.indexOf(':'),m=PO.find((x)=>x.id===v.slice(0,i)),e=v.slice(i+1);m.rx=m.rx||[];const j=m.rx.findIndex((r)=>r[0]===e&&r[1]==='andy');j<0?m.rx.push([e,'andy',Date.now()]):m.rx.splice(j,1);card(null);draw()}
/* 收這一則(或整串):盯住被點的那一則的上緣,收完它還在原地 */
function fold1(k){const x=Q(`[data-id="${k}"]`,list)||Q(`[data-k="${k}"]`,list),top=box.getBoundingClientRect().top,y=x?Math.max(x.getBoundingClientRect().top,top+34):0;stick=false;off.add(k);shut.add(k);pin.delete(k);keepShut();draw();const z=Q(`[data-gzopen="${k}"]`,list);if(z){box.scrollTop+=z.getBoundingClientRect().top-y;z.focus({preventScroll:true})}sv=box.scrollTop;stick=atEnd();if(stick)mine=box.scrollTop;bars()}
function tapFold(b){if(String(getSelection())||b.closest('.gz-ty'))return;const x=b.closest('[data-id]');if(x)fold1(x.dataset.id)}
/* 產品今晚的規則是沒 @ 就送不出;這裡照通訊軟體:沒 @ = 說給大家聽,回覆某一句 = 送給那一席 */
function own(){if(typeof window.__seatMode==='function'&&window.__seatMode()!=='shared')return false;const i=Q('#inp'),v=(i?.value||'').trim();if(!v&&!comp.imgs.length)return true;if((comp.imgs.length||comp.re)&&!window.__isAll(v)){const why=window.__atBad&&window.__atBad(v);if(why){window.__wsSay&&window.__wsSay(why,'err');return true}window.__say(v,SE.filter((s)=>v.includes('@'+s.n)||v.includes('@'+s.id)||v.includes('@seat_'+s.id)).map((s)=>'seat_'+s.id));if(i){i.value='';i.dispatchEvent(new Event('input',{bubbles:true}))}return true}if(window.__isAll(v)){window.__say(v,SE.map((s)=>'seat_'+s.id));if(i){i.value='';i.dispatchEvent(new Event('input',{bubbles:true}))}allHint();return true}if(SE.some((s)=>v.includes('@'+s.n)||v.includes('@'+s.id)||v.includes('@seat_'+s.id)))return false;{const why=window.__atBad&&window.__atBad(v);if(why){window.__wsSay&&window.__wsSay(why,'err');return true}}window.__say(v,[]);if(i){i.value='';i.dispatchEvent(new Event('input',{bubbles:true}))}return true}
/* @ 選單第一列放「全部」;打到 @全部 就先說會送給幾位 */
const hint=document.createElement('div');hint.className='gz-all';hint.setAttribute('role','status');
function allHint(){const i=Q('#inp'),b=Q('.box.ctr>.send'),on=!!b&&!box.hidden&&(window.__isAll(i?.value)||!!(window.__noAt&&window.__noAt(i?.value)));if(on&&b.nextElementSibling!==hint)b.after(hint);else if(!on)hint.remove();const t=`會送給全部 ${SE.length} 位`;if(hint.textContent!==t)hint.textContent=t}
const qy=()=>{const i=Q('#inp');if(!i)return null;const m=/[@@]([^\s@@]*)$/.exec(i.value.slice(0,i.selectionStart??i.value.length));return m&&m[1].toLowerCase()};
function allRow(){const p=Q('#atpop');if(!p||box.hidden)return;const q=qy(),on=q!==null&&['全部','all','大家','所有人','全員','everyone'].some((x)=>x.startsWith(q))&&!window.__isAll('@'+q),o=Q('[data-gzall]',p);if(on&&p.firstElementChild!==o||on&&!o){o?.remove();const x=document.createElement('button');x.type='button';x.dataset.gzall='1';x.innerHTML=`<b>@全部</b> ${SE.length} 位都會收到`;p.prepend(x)}else if(!on)o?.remove();for(const x of p.children)if(!x.dataset.gzall&&/@all/.test(x.textContent.trim())){const d=on?'none':'';if(x.style.display!==d)x.style.display=d}if(on&&p.hidden&&q)p.hidden=false}
document.addEventListener('pointerdown',(e)=>{if(e.target.closest?.('[data-gzall]')){e.preventDefault();e.stopPropagation();const i=Q('#inp'),c=i.selectionStart,a=i.value.slice(0,c).replace(/[@@][^\s@@]*$/,'@全部 ');i.value=a+i.value.slice(c);i.focus();i.setSelectionRange(a.length,a.length);i.dispatchEvent(new Event('input',{bubbles:true}))}},true);
document.addEventListener('input',(e)=>{if(e.target.id==='inp')setTimeout(()=>{allRow();allHint()})});
new MutationObserver(()=>{allRow();allHint()}).observe(Q('#app'),{childList:true,subtree:true});
let en=0;document.addEventListener('keydown',(e)=>{if(e.key!=='Enter'||e.isComposing||e.keyCode===229||box.hidden||e.target.id!=='inp'||e.shiftKey)return;const two=e.timeStamp-en<700&&Q('.box.ctr input[type=checkbox]')?.checked;en=e.timeStamp;if((e.metaKey||e.ctrlKey||two)&&own()){en=0;e.preventDefault();e.stopPropagation()}},true);
document.addEventListener('click',(e)=>{const t=e.target,g=(s)=>t.closest(s),stop=()=>{e.stopPropagation();e.preventDefault()};
 if(md){stop();if(g('[data-mtclose]')||!g('.gz-mtd'))unmeet();return}
 if(lb){stop();const b=g('[data-lb]');if(b&&+b.dataset.lb)lb.step(+b.dataset.lb);else if(b||!g('figure img'))unbig();return}
 const rd=g('[data-gzrd]');if(pp&&!g('.gz-pop'))pop();if(g('.gz-pop')){stop();const b=g('[data-gzrx]');if(b){react(b);pop()}return}
 if(!box.hidden&&g('[data-ct="shot"]')){stop();window.__r40Shot();return}
 if(!box.hidden&&g('[data-send="shared"]')&&own()){stop();return}
 if(!g('.gz,.gz-rep,.gz-dn'))return;
 if(g('.gz-w summary'))return;stop();let b;
 if(rd)pop(who(PO.find((m)=>m.id===rd.dataset.gzrd)),rd);
 else if(b=g('[data-gzopen]')){const k=b.dataset.gzopen;stick=false;keep(()=>{off.delete(k);shut.delete(k);pin.add(k);keepShut()});const x=Q(`[data-id="${k}"]`,list)||Q(`[data-k="${k}"]`,list);if(x){const r=x.getBoundingClientRect(),c=box.getBoundingClientRect(),d=Math.min(r.bottom+8-c.bottom,r.top-c.top-40);if(d>0)box.scrollTop+=d;stick=atEnd();if(stick)mine=box.scrollTop;sv=box.scrollTop;bars()}}
 else if(b=g('[data-gzzt]'))fold1(b.dataset.gzzt);else if(b=g('[data-gzz]'))fold1(b.dataset.gzz)
 else if(b=g('[data-gzto]'))jump(b.dataset.gzto);
 else if(b=g('[data-gzi]')){const [id,i]=b.dataset.gzi.split(':');big(PO.find((m)=>m.id===id),+i,b)}
 else if(g('[data-mtopen],[data-mtimg]')){/* meet34.js 自己處理 */}
 else if(b=g('[data-gzm]')){const i=b.dataset.gzm;stick=false;keep(()=>full.has(i)?full.delete(i):full.add(i))}
 else if(b=g('[data-gzgo]'))(window.__seatTap||window.__dlg.go)(b.dataset.gzgo);
 else if(b=g('[data-gzre]')){comp.re=b.dataset.gzre;comps();Q('#inp')?.focus()}
 else if(b=g('[data-gzup]'))pop(`<div class="gz-pk">${['👍','❤️','😂','😮','😢','🙏','🎉','🤔'].map((e)=>`<button data-gzrx="${b.dataset.gzup}:${e}" aria-label="${e}">${e}</button>`).join('')}</div>`,b);
 else if(b=g('[data-gzrx]'))react(b);
 else if((b=g('.gz-b'))||(b=g('.gz-n')))tapFold(b)
 else if(g('[data-gzno]')){comp.re='';comps()}
 else if(b=g('[data-gzrm]')){comp.imgs.splice(+b.dataset.gzrm,1);comps()}
 else if(g('.gz-dn')){stick=true;box.scrollTo({top:box.scrollHeight,behavior:'smooth'})}
 else if(b=g('[data-gzb]')){const k=b.dataset.gzb;if(k!=='top'&&k!=='auto')setTimeout(keepShut);if(k==='top')box.scrollTo({top:0,behavior:'smooth'});else if(k==='all')keep(()=>{for(const x of off)pin.add(x);off.clear();shut.clear()});else if(k==='shut'){pin.clear();stick=true;go();setTimeout(fold,60)}else{auto=!auto;try{localStorage.setItem('aib.r40.grp.auto',auto?'1':'0')}catch(x){}if(auto){pin.clear();fold();bars()}else keep(()=>{for(const x of [...off])if(!shut.has(x))off.delete(x)})}}},true);
document.addEventListener('keydown',(e)=>{if(md){if(e.key==='Escape')unmeet();else if(e.key==='Tab'){e.preventDefault();Q('[data-mtclose]',md)?.focus()}e.stopPropagation();return}if(lb){if(e.key==='Escape')unbig();else if(e.key==='ArrowLeft'||e.key==='ArrowRight')lb.step(e.key==='ArrowLeft'?-1:1);else if(e.key==='Tab'){const L=QA('button',lb),i=L.indexOf(document.activeElement);L[(i+(e.shiftKey?L.length-1:1))%L.length].focus()}e.preventDefault();e.stopPropagation()}else if(e.key==='Escape'&&pp){pop();e.stopPropagation()}},true);
document.addEventListener('error',(e)=>{if(e.target.tagName==='IMG'&&e.target.closest('.gz'))e.target.alt='圖打不開'},true);
let q=0;let live=null;const hole=document.createElement('div'),back=document.createElement('div');hole.className='gzs';back.className='gzbg';document.body.append(back,box);
const fit=(x,r)=>{const t=[r.left,r.top,r.width,r.height].map((v)=>v+'px').join(' ');if(x.__t===t)return;x.__t=t;Object.assign(x.style,{left:r.left+'px',top:r.top+'px',width:r.width+'px',height:r.height+'px'})};
function sit(){const r=hole.getBoundingClientRect(),f=Q('.box.ctr>.fr');if(f)fit(back,f.getBoundingClientRect());if(r.height>0)fit(box,r);const v=r.height>0?'':'none';if(box.style.display!==v){box.style.display=v;if(!v&&live)stick?go():box.scrollTop=sv}}
window.__grp={box,dn,rep,changed(isNew,me,from){if(isNew){if(me){stick=true;go()}else if(!atEnd()){const L=(Array.isArray(from)?from:[]).filter((id)=>id&&id!=='andy');unseen+=Math.max(1,L.length);for(const id of L){const j=ubys.indexOf(id);if(j>=0)ubys.splice(j,1);ubys.push(id)}ubys=ubys.slice(-3)}}if(q)return;q=1;setTimeout(()=>{q=0;draw();typing();setTimeout(fold,330)},0)},
 last(){const m=PO[PO.length-1];return m?{n:name(sid(m)),t:one(m.body)||'圖片'}:null},
 /* 產品每秒會把整個框重畫;清單不放進去,疊在框後面、對著一塊空位(.gzs)擺,捲動位置和選取的字才不會跑掉 */
 at(b,on){const tl=Q('.box.ctr>.tl'),sd=Q('.box.ctr>.send');if(tl&&hole.parentNode!==b)tl.after(hole);if(dn.parentNode!==b)b.append(dn);if(sd&&rep.nextElementSibling!==sd)sd.before(rep);
  if(b.dataset.grp!==(on?'1':''))b.dataset.grp=on?'1':'';sit();if(live!==on){live=on;box.hidden=!on;back.hidden=!on;hole.hidden=!on;sit();comps();if(on){draw();stick?go():box.scrollTop=sv}else pop()}
  const y=hole.offsetTop+hole.offsetHeight-44+'px';if(dn.style.top!==y)dn.style.top=y;bars()},
 resized(){sit();if(stick)end();bars()},state:()=>({off:[...off],pin:[...pin],shut:[...shut],auto})};
new ResizeObserver(()=>window.__grp.resized()).observe(hole);
draw();setInterval(()=>{if(typ.firstChild||Object.keys(window.__turn||ACT).length)typing()},500);
})();
