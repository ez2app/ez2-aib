// 由 apps/web/tools/r40-chat.mjs 從 r40b 搬過來(meet40.js);要改請改 r40b 原稿或搬法，不要手改這個檔
/* 開會小卡、完整對話、縮圖放大:共同對話和開發流程「討論」站共用這一份(r34)
   M = {key, title, at, summary, people:[{n,c}], rows:[{who:{n,c}, at, text, kind, mood, imgs:[{src,n,w}]}], end:[...]}
   外面給的字一律當文字畫;顏色只收 #RGB/#RRGGBB;圖只收 data:image/、https:、blob:。 */
window.AIBMeet=window.AIBMeet||(()=>{
const E=t=>String(t??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'})[c]);
const okC=c=>/^#[0-9a-f]{3}([0-9a-f]{3})?$/i.test(c||'')?c:'#8fa3b8',okU=u=>/^(data:image\/|https:|blob:)/.test(u||'')?u:'';
const X='<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>';
const MC={'開心':'g','期待':'g','安心':'g','放心':'g','輕鬆':'g','有信心':'g','感謝':'p','佩服':'p','好奇':'b','疑惑':'b','在想':'b','擔心':'o','有點擔心':'o','著急':'r','不同意':'r','累':'n','不好意思':'n'};
const MS=new Map(),LS=new Map();let seq=0,ov=null,lb=null,LG='zh-TW';
/* R22:畫面上的字四語;跟著預覽右上的語系按鈕換(外框送 {lg:[代碼,名稱,簡稱]} 進來) */
const TX={'zh-TW':{ai:n=>n+' 位 AI 開會',rows:n=>n+' 則發言',pics:n=>'附 '+n+' 張圖',open:'打開完整對話',part:(a,b)=>a+' 位 AI 參與 · 共 '+b+' 則發言',close:'關閉',big:'看大圖',prev:'上一張',next:'下一張',zoom:'放大看:',shot:n=>'截圖 '+n,click:'(點了放大)',end:'這場的結論',meet:'開會',link:'開會:'},
en:{ai:n=>n+' AIs met',rows:n=>n+(n===1?' message':' messages'),pics:n=>n+(n===1?' picture':' pictures'),open:'Open the whole talk',part:(a,b)=>a+' AIs · '+b+' messages',close:'Close',big:'Big picture',prev:'Previous',next:'Next',zoom:'Enlarge: ',shot:n=>'Screenshot '+n,click:' (click to enlarge)',end:'What they agreed',meet:'Meeting',link:'Meeting: '},
ja:{ai:n=>'AI '+n+' 人で会議',rows:n=>'発言 '+n+' 件',pics:n=>'画像 '+n+' 枚',open:'会話をすべて開く',part:(a,b)=>'AI '+a+' 人 · 発言 '+b+' 件',close:'閉じる',big:'拡大表示',prev:'前へ',next:'次へ',zoom:'拡大:',shot:n=>'スクリーンショット '+n,click:'(クリックで拡大)',end:'この会議の結論',meet:'会議',link:'会議:'},
ko:{ai:n=>'AI '+n+'명 회의',rows:n=>'발언 '+n+'개',pics:n=>'사진 '+n+'장',open:'전체 대화 열기',part:(a,b)=>'AI '+a+'명 · 발언 '+b+'개',close:'닫기',big:'크게 보기',prev:'이전',next:'다음',zoom:'크게 보기: ',shot:n=>'스크린샷 '+n,click:' (누르면 커짐)',end:'이번 회의 결론',meet:'회의',link:'회의: '}};
const tx=()=>TX[LG]||TX['zh-TW'],ON=new Set();
addEventListener('message',e=>{if(e.origin!==location.origin)return;if(e.data==='aib-meet-lang?'){try{e.source.postMessage({lg:[LG]},location.origin)}catch(_){}return}const g=e.data&&e.data.lg;if(!Array.isArray(g)||e.source!==parent)return;const v=TX[g[0]]?g[0]:'zh-TW';for(const f of document.querySelectorAll('iframe'))try{f.contentWindow.postMessage({lg:g},location.origin)}catch(_){}if(v===LG)return;LG=v;ON.forEach(f=>{try{f()}catch(_){}})});
const ch=n=>[...(String(n).replace(/^(AIB\s*2?(\.0)?|心\+)\s*/,'').trim()||String(n)||'?')][0];
const av=p=>`<span class="mt-av" data-st="--c:${okC(p.c)}" aria-hidden="true">${E(ch(p.n))}</span>`;
const moods=r=>(r.mood?(Array.isArray(r.mood[0])?r.mood:[r.mood]):[]).slice(0,3).map(v=>`<span class="mt-md m-${MC[v[1]]||'n'}">${E(v[0])} <b>${E(v[1])}</b>${v[2]?' · '+E(v[2]):''}</span>`).join('');
const put=M=>{M.key=String(M.key||('m'+ ++seq));MS.set(M.key,M);return M.key};
const pics=M=>(M.rows||[]).flatMap(r=>(r.imgs||[]).filter(x=>okU(x.src)).map(x=>({...x,by:r.who?.n,at:r.at})));
/* 一排縮圖;k = 這一排的名字(重畫時同一個名字蓋掉舊的,不會越積越多) */
function thumbsHTML(L,k,cls=''){L=(L||[]).filter(x=>okU(x.src));if(!L.length)return'';k=String(k||('l'+ ++seq));LS.set(k,L);const n=Math.min(L.length,4);
 return `<div class="mt-th n${n} ${E(cls)}">${L.slice(0,4).map((x,i)=>`<button type="button" data-mtimg="${E(k)}|${i}" aria-label="${E(tx().zoom+(x.n||tx().shot(i+1)))}" title="${E((x.n||tx().shot(i+1))+tx().click)}"><img src="${E(okU(x.src))}" alt="">${i===3&&L.length>4?`<i>+${L.length-4}</i>`:''}${/\bcap\b/.test(cls)?`<small>${E(x.n||tx().shot(i+1))}</small>`:''}</button>`).join('')}</div>`}
function cardHTML(M){const k=put(M),P=pics(M);
 return `<div class="mt-card" data-mt="${E(k)}"><div class="mt-h"><b>${E(M.title)}</b><span>${(M.people||[]).map(av).join('')}<small>${E(tx().ai((M.people||[]).length))} · ${E(tx().rows((M.rows||[]).length))}${P.length?' · '+E(tx().pics(P.length)):''}${M.at?' · '+E(M.at):''}</small></span></div>${M.summary?`<p class="mt-s">${E(M.summary)}</p>`:''}${thumbsHTML(P,k+'|all','sm')}<button type="button" class="mt-open" data-mtopen="${E(k)}">${E(tx().open)}</button></div>`}
const linkHTML=M=>`<button type="button" class="mt-link" data-mtopen="${E(put(M))}">${E(tx().link+M.title+' · '+tx().open)}</button>`;
function close(x){if(!x)return;const f=x.from;x.remove();f?.isConnected&&f.focus({preventScroll:true})}
function open(M,from){if(typeof M==='string')M=MS.get(M);if(!M)return;const k=put(M);close(ov);ov=document.createElement('div');ov.className='mt-ov';ov.setAttribute('role','dialog');ov.setAttribute('aria-modal','true');ov.setAttribute('aria-label',M.title||tx().meet);ov.from=from;const P=pics(M);
 ov.innerHTML=`<div class="mt-d"><header><div><h3>${E(M.title)}</h3><small>${E(tx().part((M.people||[]).length,(M.rows||[]).length))}${P.length?' · '+E(tx().pics(P.length)):''}${M.at?' · '+E(M.at):''}</small></div><button type="button" class="mt-x" data-mtclose aria-label="${E(tx().close)}">${X}</button></header><div class="mt-l">${(M.rows||[]).map((r,i)=>`<div class="mt-r${r.kind==='sum'?' sum':''}">${av(r.who||{})}<div><div class="mt-n"><b data-st="--c:${okC(r.who?.c)}">${E(r.who?.n||'AI')}</b>${r.at?`<time>${E(r.at)}</time>`:''}</div><p>${E(r.text)}</p>${thumbsHTML(r.imgs,k+'|r'+i)}${moods(r)?`<div class="mt-e">${moods(r)}</div>`:''}</div></div>`).join('')}${M.end?.length?`<div class="mt-r sum mt-end"><span class="mt-av" aria-hidden="true">✓</span><div><div class="mt-n"><b>${E(tx().end)}</b></div><ul>${M.end.map(x=>`<li>${E(x)}</li>`).join('')}</ul></div></div>`:''}</div></div>`;
 document.body.append(ov);ov.querySelector('[data-mtclose]').focus()}
function zoom(L,i,from){if(typeof L==='string')L=LS.get(L);if(!L?.length)return;close(lb);lb=document.createElement('div');lb.className='mt-lb';lb.setAttribute('role','dialog');lb.setAttribute('aria-modal','true');lb.setAttribute('aria-label',tx().big);lb.from=from;
 const draw=()=>{const x=L[i];lb.innerHTML=`<figure><img src="${E(okU(x.src))}" alt="${E(x.n||tx().shot(i+1))}"><figcaption>${E(x.n||tx().shot(i+1))}${x.by?' · '+E(x.by):''}${x.at?' · '+E(x.at):''}${L.length>1?' · '+(i+1)+'/'+L.length:''}${x.w?`<small>${E(x.w)}</small>`:''}</figcaption></figure>${L.length>1?'<button type="button" data-mtlb="-1" aria-label="'+E(tx().prev)+'">‹</button><button type="button" data-mtlb="1" aria-label="'+E(tx().next)+'">›</button>':''}<button type="button" data-mtlb="0" aria-label="${E(tx().close)}">${X}</button>`;lb.querySelector('[data-mtlb="0"]').focus()};
 lb.step=n=>{i=(i+n+L.length)%L.length;draw()};document.body.append(lb);draw()}
const unzoom=()=>{close(lb);lb=null},unopen=()=>{close(ov);ov=null};
document.addEventListener('click',e=>{const t=e.target.closest?.('[data-mtopen],[data-mtimg],[data-mtclose],[data-mtlb],.mt-ov,.mt-lb');if(!t)return;
 if(t.dataset.mtlb!=null){e.stopPropagation();const n=+t.dataset.mtlb;n?lb.step(n):unzoom();return}
 if(t.dataset.mtimg){e.stopPropagation();e.preventDefault();const s=t.dataset.mtimg,j=s.lastIndexOf('|');zoom(s.slice(0,j),+s.slice(j+1),t);return}
 if(t.dataset.mtopen){e.stopPropagation();e.preventDefault();open(t.dataset.mtopen,t);return}
 if(t.dataset.mtclose!=null){e.stopPropagation();unopen();return}
 if(t===e.target&&t.classList.contains('mt-lb')){e.stopPropagation();unzoom();return}
 if(t===e.target&&t.classList.contains('mt-ov')){e.stopPropagation();unopen()}},true);
document.addEventListener('keydown',e=>{if(lb){if(e.key==='Escape'){e.stopPropagation();e.preventDefault();unzoom()}else if(e.key==='ArrowRight'||e.key==='ArrowLeft'){e.stopPropagation();e.preventDefault();lb.step(e.key==='ArrowRight'?1:-1)}else if(e.key==='Tab'){e.preventDefault();const B=[...lb.querySelectorAll('button')],j=B.indexOf(document.activeElement);B[(j+(e.shiftKey?-1:1)+B.length)%B.length].focus()}return}
 if(ov){if(e.key==='Escape'){e.stopPropagation();e.preventDefault();unopen()}else if(e.key==='Tab'){const B=[...ov.querySelectorAll('button')];if(!B.length)return;const j=B.indexOf(document.activeElement);if(e.shiftKey?j<=0:j===B.length-1){e.preventDefault();B[e.shiftKey?B.length-1:0].focus()}}}},true);
if(parent!==window)try{parent.postMessage('aib-meet-lang?',location.origin)}catch(_){}
return{onLang:f=>ON.add(f),lang:()=>LG,cardHTML,linkHTML,thumbsHTML,open,zoom,isOpen:()=>!!(ov||lb),
 card:M=>{const d=document.createElement('div');d.className='mt-host';d.innerHTML=cardHTML(M);return d},
 link:M=>{const d=document.createElement('span');d.className='mt-host';d.innerHTML=linkHTML(M);return d.firstChild},
 thumbs:(L,k,cls)=>{const d=document.createElement('div');d.className='mt-host';d.innerHTML=thumbsHTML(L,k,cls);return d}}})();
