//! `aib-xtask page-rules [--dir ROOT]`
//!
//! Some files in `apps/web/dist/r40` ([`PAGES`]) are written by `apps/web/tools/*.mjs` from a page
//! that is not in this repository, so they cannot be regenerated here; and new tools are Rust, so
//! the `.mjs` gets no more rules. This step is the one that runs after the generator: every change
//! to a generated file is a [`Rule`] (id, the text that is there, the text that replaces it).
//!
//! A file is taken only at two known contents:
//!
//! - [`Page::base`] (what the generator wrote): each `old` must be there exactly once when its row
//!   is reached, and the outcome must be [`Page::result`]; then the file and its one line in
//!   `apps/web/tools/r40-gen.sums.json` are written;
//! - [`Page::result`] with that line right: nothing to do.
//!
//! Anything else is refused and nothing is written, not even the pages before it, so a hand edit of
//! a generated file is never covered up. A new row: go back to the generated file (undo the rows,
//! `git show` of the last generated one), add the row, run this, and put the sha it names into
//! `result`. After a new run of the generator: put the new sha into `base` and do the same.
//!
//! exit: 0 written or already applied, 1 refused, 2 cannot tell (a file could not be read, usage).

use sha2::{Digest, Sha256};
use std::path::Path;

const SUMS: &str = "apps/web/tools/r40-gen.sums.json";

/// One generated file.
struct Page {
    file: &'static str,
    /// sha256 (line ends as LF) of the file as the generator wrote it.
    base: &'static str,
    /// sha256 of the file with every row applied.
    result: &'static str,
    rules: &'static [Rule],
}

const PAGES: &[Page] = &[
    Page {
        file: "apps/web/dist/r40/shell.js",
        base: "4629f684401b6d8c2f624730328d6c641fe9d72dc759df792634a68ad646c8ea",
        result: "f7a3d9e2aa16cf81c01e2aa0a7ae6a60ba44df333652f5be9eb4902d19733077",
        rules: SHELL,
    },
    Page {
        file: "apps/web/dist/r40/chat-room40.js",
        base: "a8234ce639e40f8d8aefd993f485068c08f271735d19ae75c01cb7f2caa4f16b",
        result: "90eb2115f4351a3c5335219304aa4739af31f9e68e9c865070fd9f616c066931",
        rules: ROOM,
    },
    Page {
        file: "apps/web/dist/r40/chat-frame40.js",
        base: "baf63dc57dd9d38140c14fe9e4422619331cabed6e37c7417f35fda9e00acbb1",
        result: "3e68da4f2bf182ff5d89f9ac623ab945859f8a6fcd75b879a6f67ce5f0e61ae3",
        rules: FRAME,
    },
    Page {
        file: "apps/web/dist/r40/chat-group40.js",
        base: "29d9c501f1d63d41c4bbc8014f330f01acdc343b5dd1f68fc316b3ba3756a152",
        result: "a38e9947cc79e5c255bc02faa1f9fb3c8d4091a0ac7d0e3d4f549db3d75c3784",
        rules: GROUP,
    },
];

struct Rule {
    id: &'static str,
    old: &'static str,
    new: &'static str,
}

const SHELL: &[Rule] = &[
    // An opened seat whose model change will ask for the owner is not called unlocked.
    Rule {
        id: "P6b the owner's check is said before",
        old: "${L.some(a=>a.seat==='new'?S.mode==='dgrs':",
        new: "${L.some(a=>window.r40model&&r40model.asks&&r40model.asks(a))||L.some(a=>a.seat==='new'?S.mode==='dgrs':",
    },
    // Another brand and back again: the model (and the seat) chosen before is still there.
    Rule {
        id: "P1 brand round trip",
        old: "const pickBrand=(a,b)=>{if(b===a.brand)return;a.brand=b;a.model=b===S.aidef?S.modef:MODELS[b][0][0];if(a.seat!=='new')a.seat='new'};",
        new: "const pickBrand=(a,b)=>{if(b===a.brand)return;const M=a.bm=a.bm||{},o=M[b];m=u=>a.s.find(x=>x.id===u&&!x.old)?.m||'';M[a.brand]=[a.seat,a.model,m(a.seat)];a.brand=b;a.model=o?o[1]:b===S.aidef?S.modef:MODELS[b][0][0];if(a.seat!=='new')a.seat='new';if(o&&a.s.some(x=>x.id===o[0]&&x.ai===b&&!x.old)){a.seat=o[0];if(o[1]===o[2])a.model=m(o[0])}};",
    },
    // What a model change does to an opened seat is not the same for every brand (r40-model.js).
    Rule {
        id: "P2 hint",
        old: ":s&&a.model!==(s.m||'')?'<p class=\"hint\">會接回同一段對話,改用新的模型。</p>':''};",
        new: ":(t=>t?`<p class=\"hint\">${esc(t)}</p>`:'')(s&&window.r40model&&r40model.hint?r40model.hint(a):'')};",
    },
    // An opened seat: the second brain, the role and the project cannot change; say so, no menu.
    Rule {
        id: "P3 fields that cannot change",
        old: "role:()=>[a.role,ROLES[a.role],'']}[f]();\n return `<button class=\"fd\" data-pick=",
        new: "role:()=>[a.role,ROLES[a.role],'']}[f](),lk=window.r40data&&r40data.lock?r40data.lock(a,f):'';\n if(lk){const t=f==='pj'?T(r40data.pjOf((window.R40_FULL||{})[a.seat]))||'不綁專案':r40data.lockSay(a,f);return `<button class=\"fd off\" type=\"button\" aria-disabled=\"true\" title=\"${FL[f]}:${esc(lk)}\"><em>${FL[f]}</em><b>${esc(t)}</b></button>`}\n return `<button class=\"fd\" data-pick=",
    },
    Rule {
        id: "P3b the side panel says it",
        old: "['seat','brand','model','brain','role'].map(f=>fd(a,f)).join('')}</div>${hint(a)}",
        new: "['seat','brand','model','brain','role'].map(f=>fd(a,f)).join('')}</div>${lkn([a])}${hint(a)}",
    },
    Rule {
        id: "P3c the settings window says it",
        old: "${window.r40src&&r40src.row?r40src.row(o.code,panel):''}</div>${hint(c)}",
        new: "${window.r40src&&r40src.row?r40src.row(o.code,panel):''}</div>${lkn([c])}${hint(c)}",
    },
    // 「全部改成同一個」: other brands and what cannot change stay as they are, with their count.
    Rule {
        id: "P4 all the same, where it can be",
        old: "S.A.forEach(a=>{if(p.u==='*'?S.as.has(a.u):a.u===p.u)put(a)});",
        new: "{let no=0;S.A.forEach(a=>{if(p.u!=='*'){if(a.u===p.u)put(a);return}if(!S.as.has(a.u))return;if(p.f==='model'?v.slice(0,v.indexOf(':'))!==a.brand:a.seat!=='new'){no++;return}put(a)});S.mn=p.u==='*'&&window.r40data&&r40data.mulNote?r40data.mulNote(p.f,no):''}",
    },
    Rule {
        id: "P5 the note beside it",
        old: "aria-haspopup=\"dialog\">${FL[f]}</button>`).join('')}</div>`:''}<div class=\"tbl thin\">",
        new: "aria-haspopup=\"dialog\">${FL[f]}</button>`).join('')}${S.mn?`<span class=\"sm dim\" role=\"status\">${esc(S.mn)}</span>`:''}</div>`:''}${lkn(L)}<div class=\"tbl thin\">",
    },
    Rule {
        id: "P5b a new window has no old note",
        old: "review(){S.rp=0;review()}",
        new: "review(){S.rp=0;S.mn='';review()}",
    },
    // Whether some of them will wait in line is said before the button is pressed.
    Rule {
        id: "P6 the line before opening",
        old: "<span class=\"dim sm\">第 ${pg*10+1}–${Math.min(L.length,pg*10+10)} 位,共 ${L.length} 位</span></nav>`:''}<div class=\"acts\">",
        new: "<span class=\"dim sm\">第 ${pg*10+1}–${Math.min(L.length,pg*10+10)} 位,共 ${L.length} 位</span></nav>`:''}${(t=>t?`<p class=\"hint\" role=\"status\">${esc(t)}</p>`:'')(window.r40data&&r40data.queueNote?r40data.queueNote(L,S.open):'')}<div class=\"acts\">",
    },
    Rule {
        id: "P7 which place in line",
        old: "if(o.st!=='ok')return['load','開啟中…'];if(CW?.f",
        new: "const qa=o.st==='ok'?CW?.f.contentWindow?.__seatQueueAt?.(o.code):0;if(qa>0)return['load',r40data.queueAt(qa)];if(o.st!=='ok')return['load','開啟中…'];if(CW?.f",
    },
    Rule {
        id: "P3a one line under the fields",
        old: "function fd(a,f){",
        new: "const lkn=L=>(t=>t?`<p class=\"hint\">${esc(t)}</p>`:'')(window.r40data&&r40data.lockNote?r40data.lockNote(L):'');\nfunction fd(a,f){",
    },
    // A closed AI is seen as closed (r40-stop.js run / gone / cnt say which ones are).
    Rule {
        id: "G2 where the persona goes is said before it is opened",
        old: r#"const hint=a=>{const s=a.s.find(x=>x.id===a.seat);"#,
        new: r#"const hint=a=>hint0(a)+gos(a),gos=a=>(t=>t?`<p class="hint">${esc(t)}</p>`:'')(window.r40data&&r40data.goes?r40data.goes(a):''),hint0=a=>{const s=a.s.find(x=>x.id===a.seat);"#,
    },
    Rule {
        id: "Q1 what is off",
        old: r#"const srt=(p,L,f)=>{"#,
        new: r#"const isOff=o=>!!(window.r40stop&&r40stop.isOff&&r40stop.isOff(o)),clo=L=>[...L.filter(o=>!isOff(o)),...L.filter(isOff)],goneL=()=>window.r40stop&&r40stop.gone?r40stop.gone():[],cntW=L=>window.r40stop&&r40stop.cnt?r40stop.cnt(L.filter(o=>o.code)):'',CX=new Set;
const srt=(p,L,f)=>{"#,
    },
    Rule {
        id: "Q2 a closed one is seen as closed",
        old: "if(o.stop==='ing')return['load','停止中\u{2026}'];if(o.stop==='ed')return['idle','已停止'];if(o.stop==='dirty')return['warn','還沒停乾淨'];const w=CW?.f.contentWindow?.__seatState?.[o.code];",
        new: "const rk=o.stop==='ed'?'off':o.stop||globalThis.r40stop?.run?.(o.code).k;if(rk==='ing')return['load','停止中\u{2026}'];if(rk==='off')return['off','已關閉'];if(rk==='dirty')return['warn','還沒停乾淨'];if(rk==='unk'&&!CW?.f.contentWindow?.__act?.[o.code])return['unk','還不知道'];const w=CW?.f.contentWindow?.__seatState?.[o.code];",
    },
    Rule {
        id: "Q3 its picture",
        old: r#"const sav=(o,s='')=>`<span class="sav ${s}""#,
        new: r#"const sav=(o,s='')=>`<span class="sav ${s}${isOff(o)?' off':''}"${o.code?` data-ac="${esc(o.code)}"`:''}"#,
    },
    Rule {
        id: "Q4 closed ones that are no longer in S.open",
        old: r#"pgm()?S.A.map(a=>({ky:'h:'+a.u})):S.open){"#,
        new: r#"pgm()?S.A.map(a=>({ky:'h:'+a.u})):[...S.open,...goneL()]){"#,
    },
    Rule {
        id: "Q5 after the open ones, only on the screen",
        old: r#"p.ai=srt(k+'#ai',p.ai,ky);p.cs=srt(k+'#c',[...C.values()].filter(c=>c.up===k),c=>'p:'+c.id);"#,
        new: r#"p.ai=clo(srt(k+'#ai',p.ai,ky));p.cs=srt(k+'#c',[...C.values()].filter(c=>c.up===k),c=>'p:'+c.id);"#,
    },
    Rule {
        id: "Q6 the row",
        old: r#"const airow=(o,p)=>{const[r,t]=sst(o);return `<div class="tn">${rw('a:'+o.code,p+'#ai',o.n,`<button class="wr air ${o.k===S.room?'on':''}" data-room="${o.k}" title="開 ${esc(o.n)} 的個別對話">"#,
        new: r#"const cxOn=(k,c)=>CX.has(k)||c.some(o=>o.k===S.room),clm=(k,c,rail)=>{const op=cxOn(k,c),t=op?'收起已關閉的':`還有 ${c.length} 位已關閉`;return `<button type="button" class="${rail?'rb clm':'clm'}" data-clx="${esc(k)}" aria-expanded="${op}" ${rail?`data-tip="${t}|" aria-label="${t}">${op?'−':'+'+c.length}${!op&&globalThis.r40need?ndMk(c):''}`:`>${!op&&globalThis.r40need?ndMk(c):''}${t}`}</button>`},ndMk=L=>r40need.mark(r40need.many(L.filter(o=>o.code))),folded=(L,k,f,rail)=>{const c=L.filter(isOff);return c.length<3?L.map(f).join(''):(cxOn(k,c)?L:L.filter(o=>!isOff(o))).map(f).join('')+(cxOn(k,c)&&!CX.has(k)?'':clm(k,c,rail))};
document.addEventListener('click',e=>{const b=e.target.closest('[data-clx]');if(!b)return;const k=b.dataset.clx;if(CX.has(k))CX.delete(k);else CX.add(k);sdDraw();$$('[data-clx]').find(x=>x.dataset.clx===k)?.focus({preventScroll:true})});
const airow=(o,p)=>{const[r,t]=sst(o);return `<div class="tn">${rw('a:'+o.code,p+'#ai',o.n,`<button class="wr air ${o.k===S.room?'on':''} ${r==='off'||r==='unk'?r:''}" data-room="${o.k}" title="開 ${esc(o.n)} 的個別對話">"#,
    },
    Rule {
        id: "Q7 who works on the project",
        old: r#"${p.all.length?p.all.map(o=>`<button data-room="${o.k}" title="開 ${esc(o.n)} 的個別對話" aria-label="開 ${esc(o.n)} 的個別對話">${sav(o)}</button>`)"#,
        new: r#"${p.all.length?clo(p.all).map(o=>`<button data-room="${o.k}" title="開 ${esc(o.n)} 的個別對話${isOff(o)?' · 已關閉':''}" aria-label="開 ${esc(o.n)} 的個別對話${isOff(o)?' · 已關閉':''}">${sav(o)}</button>`)"#,
    },
    Rule {
        id: "Q8 how many are open",
        old: r#"${N&&tbAt()==='proj'&&pgAll(k)>p.all.length?p.all.length+' / '+pgAll(k):p.all.length} ${p.cat?ti().u:'位 AI'}</small>`}</button>`)}"#,
        new: r#"${cntW(p.all)||`${N&&tbAt()==='proj'&&pgAll(k)>p.all.length?p.all.length+' / '+pgAll(k):p.all.length} ${p.cat?ti().u:'位 AI'}`}</small>`}</button>`)}"#,
    },
    Rule {
        id: "Q9 more than two are one line",
        old: r#"p.ai.map(o=>airow(o,k)).join('')}${L.length?"#,
        new: r#"folded(p.ai,k,o=>airow(o,k))}${L.length?"#,
    },
    Rule {
        id: "Q10 the group chat counts who is open",
        old: r#"ok=S.open.filter(o=>o.st==='ok').length;"#,
        new: r#"ok=S.open.filter(o=>o.st==='ok'&&!isOff(o)).length;"#,
    },
    Rule {
        id: "Q11 the narrow column",
        old: r#"data-tip="${esc(p.t)}|分類 · ${p.all.length} ${ti().u}""#,
        new: r#"data-tip="${esc(p.t)}|分類 · ${cntW(p.all)||p.all.length+' '+ti().u}""#,
    },
    Rule {
        id: "Q12 the narrow column, its rows",
        old: r#"${(A0==='ai'?p.all:[]).map(o=>{const[r,t]=sst(o);return `<button class="rb wr ${o.k===S.room?'on':''}" data-room="${o.k}" data-tip="${esc(o.n)}|${esc(o.code)} · ${esc(t)}" aria-label="${esc(o.n)}">${sav(o)}<u data-st="${o.k}" data-r="${r}"></u></button>`}).join('')}"#,
        new: r#"${folded(A0==='ai'?clo(p.all):[],'p:'+p.id,o=>{const[r,t]=sst(o);return `<button class="rb wr ${o.k===S.room?'on':''} ${r==='off'||r==='unk'?r:''}" data-room="${o.k}" data-tip="${esc(o.n)}|${esc(o.code)} · ${esc(t)}" aria-label="${esc(o.n)}${r==='off'?' · 已關閉':''}">${sav(o)}<u data-st="${o.k}" data-r="${r}"></u></button>`},1)}"#,
    },
    Rule {
        id: "Q13 the tick changes it too",
        old: r#"const o=S.open.find(x=>x.k===e.dataset.st);if(!o)continue;const[r,t]=sst(o);if(e.dataset.r!==r)e.dataset.r=r;"#,
        new: r#"const o=S.open.find(x=>x.k===e.dataset.st)||goneL().find(x=>x.k===e.dataset.st);if(!o)continue;const[r,t]=sst(o);if(e.dataset.r!==r){e.dataset.r=r;const w=e.closest('.wr');if(w){w.classList.toggle('off',r==='off');w.classList.toggle('unk',r==='unk');w.querySelector('.sav')?.classList.toggle('off',r==='off')}}"#,
    },
    Rule {
        id: "A1 who worked on it, one function for the logos and for the next step",
        old: r#"const pjAI=()=>{const R=[],seen=new Set();for(const pid of S.ps)S.A.map(a=>[a,a.h.find(h=>h[0]===pid)]).filter(x=>x[1]).sort((x,y)=>x[1][1]<y[1][1]?1:x[1][1]>y[1][1]?-1:0).forEach(([a,h])=>{if(seen.has(a.u))return;seen.add(a.u);R.push({a,pid,id:h[2],why:(a.w||{})[h[2]]||''})});return R};"#,
        new: r#"const pjAI=()=>{const R=[],at=new Map(),hit=x=>!(S.only&&S.only[x.pid])||S.only[x.pid]===x.a.u;for(const pid of S.ps)pjOf(pid).forEach(x=>{const i=at.get(x.a.u);if(i==null)at.set(x.a.u,R.push(x)-1);else if(!hit(R[i])&&hit(x))R[i]=x});return R},pjOf=pid=>S.A.map(a=>[a,a.h.find(h=>h[0]===pid)]).filter(x=>x[1]).sort((x,y)=>x[1][1]<y[1][1]?1:x[1][1]>y[1][1]?-1:0).map(([a,h])=>({a,pid,id:h[2],why:(a.w||{})[h[2]]||''}));"#,
    },
    Rule {
        id: "A2 only the one that was pressed",
        old: r#"const k=[...S.ps].join('\n');if(S.pjKey===k)return;"#,
        new: r#"const k=[...S.ps].join('\n')+(S.only?JSON.stringify(S.only):'');if(S.pjKey===k)return;"#,
    },
    Rule {
        id: "A3 only the one that was pressed, the ticks",
        old: r#"const a=x.a;if(x.why||S.as.has(a.u))continue;"#,
        new: r#"const a=x.a;if(x.why||S.as.has(a.u)||(S.only&&S.only[x.pid]&&S.only[x.pid]!==a.u))continue;"#,
    },
    Rule {
        id: "A7 cleared",
        old: r#"clear(){S.ps.clear();S.as.clear();draw()}"#,
        new: r#"clear(){S.ps.clear();S.as.clear();S.only=null;S.pjKey=null;draw()}"#,
    },
    Rule {
        id: "A4 the logos",
        old: r#"${p.k?` · ${p.id==='aiflow'"#,
        new: r#"${pjL(p)?window.r40card.made(p):p.k?` · ${p.id==='aiflow'"#,
    },
    Rule {
        id: "A5 the old codes",
        old: r#"${p.oc?' · 舊席 '+esc(p.oc):''}${!cf&&catNm('p:'+p.id)?` · 在「${esc(catNm('p:'+p.id))}」`:''}</small></span>"#,
        new: r#"${p.oc&&!pjL(p)?' · 舊席 '+esc(p.oc):''}${!cf&&catNm('p:'+p.id)?` · 在「${esc(catNm('p:'+p.id))}」`:''}</small>${pjL(p)?window.r40card.pj(p):''}</span>"#,
    },
    Rule {
        id: "A6 which projects have logos",
        old: r#"function proj(){"#,
        new: "const pjL=p=>!!(window.r40card&&p.id!=='aiflow'&&p.k!=='\u{2014}'&&!p.isNew);\nfunction proj(){",
    },
    Rule {
        id: "Q14 a drag keeps their own order",
        old: r#"function mv(k,to){"#,
        new: r#"/* 畫面上運作中的往上、關掉的往後,都不是你排的:存順序時拿原本的順序,只把拖的這一位放到你放的鄰居旁邊 */
const ordOwn=(q,L,k)=>{if(!q.endsWith('#ai')||nai()||pgm())return L;const o=SD.ord[q]||[],at=new Map(o.map((x,i)=>[x,i])),n=new Map([...S.open,...goneL()].map((x,i)=>[ky(x),i])),g=flatG().find(p=>'p:'+p.id===q.slice(0,-3)),R=[...new Set([...L,...(g?g.ai.map(ky):[])])].filter(x=>x!==k).sort((a,b)=>(at.get(a)??1e4+(n.get(a)??0))-(at.get(b)??1e4+(n.get(b)??0))),off=kOff,z=off(k),i=L.indexOf(k),nx=L.slice(i+1).find(x=>off(x)===z),pv=L.slice(0,i).reverse().find(x=>off(x)===z),j=nx?R.indexOf(nx):pv?R.indexOf(pv)+1:R.length;R.splice(j,0,k);return R};
/* 關掉的排在後面(置頂的也是):置不置頂只跟同一段的比。放在 n 時,同段前面有幾位、同段置頂的有幾位 */
const kOff=x=>x.startsWith('a:')&&isOff([...S.open,...goneL()].find(y=>ky(y)===x)),pinAt=(r,k,n)=>{const z=kOff(k),I=r.filter(x=>kOff(x)===z);return[r.slice(0,n).filter(x=>kOff(x)===z).length,I.filter(x=>SD.pin.has(x)).length]};
function mv(k,to){"#,
    },
    Rule {
        id: "Q15a mv, pinned",
        old: r#"const P=r.filter(x=>SD.pin.has(x)).length;if(to<P)SD.pin.add(k);else if(to>P)SD.pin.delete(k)"#,
        new: r#"const[at,P]=pinAt(r,k,to);if(at<P)SD.pin.add(k);else if(at>P)SD.pin.delete(k)"#,
    },
    Rule {
        id: "Q15 mv",
        old: r#"r.splice(to,0,k);ordPut(p,r);sdDraw()}"#,
        new: r#"r.splice(to,0,k);ordPut(p,ordOwn(p,r,k));sdDraw()}"#,
    },
    Rule {
        id: "Q16 pin",
        old: r#"{SD.pin.add(k);ordPut(p,[k,...L.filter(x=>x!==k)])}"#,
        new: r#"{SD.pin.add(k);ordPut(p,ordOwn(p,[k,...L.filter(x=>x!==k)],k))}"#,
    },
    Rule {
        id: "Q17a put in a group, pinned",
        old: r#"c=r.filter(x=>SD.pin.has(x)).length;if(n<c)SD.pin.add(k);else if(n>c||to==null)SD.pin.delete(k)"#,
        new: r#"[at,c]=pinAt(r,k,n);if(at<c)SD.pin.add(k);else if(at>c||to==null)SD.pin.delete(k)"#,
    },
    Rule {
        id: "Q17 put in a group",
        old: r#"r.splice(n,0,k);ordPut(q,r);openTo(g);sdDraw()}"#,
        new: r#"r.splice(n,0,k);ordPut(q,ordOwn(q,r,k));openTo(g);sdDraw()}"#,
    },
    Rule {
        id: "Q18 one word",
        old: r#"`${x.id} · ${x.on?'在線':x.old?'已封存':'已停'}"#,
        new: r#"`${x.id} · ${x.on?'在線':x.old?'已封存':'已關閉'}"#,
    },
    Rule {
        id: "Q19 one word, the menu",
        old: r#"x.on?'使用中':x.old?'已封存':'已停']),['new'"#,
        new: r#"x.on?'使用中':x.old?'已封存':'已關閉']),['new'"#,
    },
    Rule {
        id: "Q20 one word, the field",
        old: r#"s.on?'使用中':s.old?'已封存':'已停'):'']"#,
        new: r#"s.on?'使用中':s.old?'已封存':'已關閉'):'']"#,
    },
    Rule {
        id: "Q22 out of quota has its own dot",
        old: r#"return w?[w.r,w.t]:['idle','閒置中']}"#,
        new: r#"return w?[w.q?'warn':w.r,w.t]:['idle','閒置中']}"#,
    },
    Rule {
        id: "Q21 one word, the card",
        old: r#"都停著 / 共 ${m} 席"#,
        new: r#"都已關閉 / 共 ${m} 席"#,
    },
    Rule {
        id: "D1 the open window is the dispatch form",
        old: r#"function review(){const pos="#,
        new: r#"function review(){if(window.r40dispatch)return r40dispatch.draw();const pos="#,
    },
    Rule {
        id: "D2 the way in from the AI page",
        old: r#"review(){S.rp=0;S.mn='';review()}"#,
        new: r#"review(){if(window.r40dispatch)return r40dispatch.open('');S.rp=0;S.mn='';review()}"#,
    },
    Rule {
        id: "D3 the button on the left, project and AI pages",
        old: r#"function sideIn(){if(pgm())return pgSide();tbHook();"#,
        new: r#"function sideIn(){const dpb=r=>window.r40dispatch?r40dispatch.btn(r):'';if(pgm())return dpb(mn())+pgSide();tbHook();"#,
    },
    Rule {
        id: "D4 the button on the left, narrow",
        old: r#"if(mn())return `<button class="rb" data-sdm data-tip="打開側欄|" aria-label="打開側欄">${IC2.r}</button><div class="tbv""#,
        new: r#"if(mn())return `<button class="rb" data-sdm data-tip="打開側欄|" aria-label="打開側欄">${IC2.r}</button>${dpb(1)}<div class="tbv""#,
    },
    Rule {
        id: "D5 the button on the left",
        old: r#" return `<div class="ph">${tbRow()}<button class="ic al" data-sda"#,
        new: r#" return `${dpb()}<div class="ph">${tbRow()}<button class="ic al" data-sda"#,
    },
    Rule {
        id: "D6 nobody open yet",
        old: r#"<button class="big" data-tab="ai">去選 AI</button>"#,
        new: r#"<button class="big" data-tab="ai">${window.r40dispatch?'<span data-dp="open">+ 派工</span>':'去選 AI'}</button>"#,
    },
    Rule {
        id: "D7 a ticked project goes straight to the form",
        old: r#"S.tab==='proj'?`<button class="big" data-tab="ai">"#,
        new: r#"S.tab==='proj'?`<button class="big" ${S.ps.size&&window.r40dispatch?'data-dp="pj"':'data-tab="ai"'}>"#,
    },
    Rule {
        id: "D1 the tab has its own name",
        old: r#"['talk','預覽'],['set','設定']];"#,
        new: r#"['talk','工作台'],['set','設定']];"#,
    },
    Rule {
        id: "D2 the words an AI translates",
        old: r#"const LGS=['專案','AI','預覽','設定',"#,
        new: r#"const LGS=['專案','AI','工作台','設定',"#,
    },
    Rule {
        id: "D3 how many wait for you, on the tab",
        old: r#"talk:S.uns};"#,
        new: r#"talk:globalThis.r40need?0:S.uns};"#,
    },
    Rule {
        id: "D4 the number itself",
        old: r#"${n[k]?`<i aria-label="${n[k]} 個">${n[k]}</i>`:''}</button>`).join('')}<button class="tab tabm""#,
        new: r#"${n[k]?`<i aria-label="${n[k]} 個">${n[k]}</i>`:''}${k==='talk'&&globalThis.r40need?r40need.mark('*'):''}</button>`).join('')}<button class="tab tabm""#,
    },
    Rule {
        id: "D5 beside the seat",
        old: r#":''}</span><code>${esc(o.code)}</code></button>`)}</div>`};"#,
        new: r#":''}</span><code>${esc(o.code)}</code></button>${o.code&&globalThis.r40need?r40need.go(o.code):''}`)}</div>`};"#,
    },
    Rule {
        id: "D6 a folded group adds them up",
        old: r#"<span class="lv l0">專案</span>':''}<span class="t">${esc(p.t)}</span>${L.length&&!N?"#,
        new: r#"<span class="lv l0">專案</span>':''}<span class="t">${!op&&globalThis.r40need?ndMk(p.all):''}${esc(p.t)}</span>${L.length&&!N?"#,
    },
    Rule {
        id: "D8 the narrow column",
        old: r#"<u data-st="${o.k}" data-r="${r}"></u></button>`},1)}"#,
        new: r#"<u data-st="${o.k}" data-r="${r}"></u>${o.code&&globalThis.r40need?r40need.mark(o.code):''}</button>`},1)}"#,
    },
];

/// The strip 「AI 在做什麼」: the same closed ones, on the far right.
const ROOM: &[Rule] = &[
    Rule {
        id: "N1 two more words",
        old: r#"NAME=Object.fromEntries(R);"#,
        new: r#"NAME=Object.assign(Object.fromEntries(R),{unk:'還不知道',off:'已關閉'});let ALL=SE;
/* 關掉的不靠動作紀錄:問外框它開著沒有(左欄同一份);讀不到又沒有新動作才寫還不知道 */
const RUN=(id)=>window.__seatRun?window.__seatRun(id):'on',OPN=new Set;"#,
    },
    Rule {
        id: "N2 what it does",
        old: r#"if(window.__seatQueued?.(s.id))return ['idle','排隊中'];const a=window.__act[s.id];"#,
        new: "if(window.__seatQueued?.(s.id))return ['idle','排隊中'];const a=window.__act[s.id],z=window.__seatRun?.(s.id);if(z==='off')return ['off','已關閉'];if(z==='ing')return ['idle','停止中\u{2026}'];if(z==='dirty')return ['idle','還沒停乾淨'];if(z==='unk'&&!a)return ['unk','還不知道'];",
    },
    Rule {
        id: "N3 at once",
        old: r#"||h.n==='you'||"#,
        new: r#"||h.n==='you'||NOW2[h.n]||NOW2[h.r]||"#,
    },
    Rule {
        id: "N3b at once, which",
        old: r#"const box=document.createElement('section');box.className='rm';"#,
        new: r#"const NOW2={off:1,unk:1};
const box=document.createElement('section');box.className='rm';"#,
    },
    Rule {
        id: "N4 who is on the strip",
        old: r#"const L=SE.filter((s)=>src[s.id]),by={};"#,
        new: r#"for(const s of SE)if(!src[s.id]&&RUN(s.id)==='off'){const e=window.__seatFace?.(s.id);if(e)src[s.id]=e}
 const G=window.__seatGone?window.__seatGone(SE):[];for(const s of G)src[s.id]=window.__seatFace(s.id);ALL=[...SE,...G];
 const L=ALL.filter((s)=>src[s.id]),by={};"#,
    },
    Rule {
        id: "N6 without the slots",
        old: r#":R.filter(([r])=>by[r])).map("#,
        new: r#":[...R,['unk','還不知道'],['off','已關閉']].filter(([r])=>by[r])).map("#,
    },
    Rule {
        id: "N7 how many are open",
        old: r#"<div class="plate sm"><b>AI 在做什麼</b><span>${L.length} 位</span></div>`;"#,
        new: r#"<div class="plate sm"><b>AI 在做什麼</b><span>${CNT(L)}</span></div>`;
 const lots=(r)=>{const o=by[r].filter((s)=>RUN(s.id)==='off').length;return r==='off'?o:r!=='unk'&&NAME[r]===undefined&&o>2?o:0};"#,
    },
    Rule {
        id: "N7b how many are open, the words",
        old: r#"const tip=(id)=>{"#,
        new: r#"const CNT=(L)=>{const o=L.filter((s)=>held[s.id]&&held[s.id].r==='off').length,u=L.filter((s)=>held[s.id]&&held[s.id].r==='unk').length;return o||u?['開著 '+(L.length-o-u),o?'已關閉 '+o:'',u?'還不知道 '+u:''].filter(Boolean).join(' · '):L.length+' 位'};
const tip=(id)=>{"#,
    },
    Rule {
        id: "N8 folded",
        old: r#"if(open)for(const [r] of live)for(const s of by[r]){const w="#,
        new: r#"if(open)for(const [r] of live){const n=lots(r),to=box.querySelector(`[data-in="${r}"]`);if(!n)continue;const b=document.createElement('button'),o=OPN.has(r);b.type='button';b.className='rmm';b.dataset.rmoff=r;b.setAttribute('aria-expanded',String(o));b.textContent=o?'收起已關閉的':r==='off'?'看是哪幾位':`還有 ${n} 位已關閉`;to.append(b)}
 if(open)for(const [r] of live)for(const s of by[r]){if(lots(r)&&!OPN.has(r)&&RUN(s.id)==='off')continue;const w="#,
    },
    Rule {
        id: "N9 its look",
        old: r#"b.className='rmb';b.dataset.rs=s.id;"#,
        new: r#"const zz=RUN(s.id)==='off'?'off':r==='unk'?'unk':'';b.className='rmb'+(zz?' '+zz:'');b.dataset.rs=s.id;"#,
    },
    Rule {
        id: "N10 its word",
        old: r#"if(p){p.removeAttribute('title');b.append(p)}box.querySelector(`[data-in="${r}"]`).append(b)}"#,
        new: r#"if(zz){const g=document.createElement('span');g.className='rmz2';g.textContent=NAME[zz];b.append(g)}else if(p){p.removeAttribute('title');b.append(p)}{const to=box.querySelector(`[data-in="${r}"]`),m=to.querySelector('.rmm');if(m)m.before(b);else to.append(b)}}"#,
    },
    Rule {
        id: "N11 the tip",
        old: r#"const tip=(id)=>{const s=SE.find((x)=>x.id===id),h=held[id]||{};"#,
        new: r#"const tip=(id)=>{const s=ALL.find((x)=>x.id===id),h=held[id]||{};if(h.r==='off')return `${s.n} · 已關閉 · ${({ en: 'Click to open it, then press Restart', ja: 'クリックして開き、「再起動」を押してください', ko: '클릭해 열고 「다시 시작」을 누르세요' })[(document.documentElement.lang || '').slice(0, 2)] || '點一下打開,按「再啟動」'}`;"#,
    },
    Rule {
        id: "N11b out of quota, the tip",
        old: r#"${h.l===NAME[h.r]||!h.l?NAME[h.r]:NAME[h.r]+'('+h.l+')'}"#,
        new: r#"${window.__seatState?.[id]?.q?(window.r40i18n?window.r40i18n.t(window.__seatState[id].t):window.__seatState[id].t):h.l===NAME[h.r]||!h.l?NAME[h.r]:NAME[h.r]+'('+h.l+')'}"#,
    },
    Rule {
        id: "N13 press with the keyboard",
        old: r#"e.stopPropagation();parent.postMessage({panel:b.dataset.rs||b.dataset.gzgo},location.origin)},true);"#,
        new: r#"e.stopPropagation();if(typeof ALL!=="undefined"&&ALL.some((x)=>x.gone&&x.id===b.dataset.rs)){window.__seatBack(b.dataset.rs);return}parent.postMessage({panel:b.dataset.rs||b.dataset.gzgo},location.origin)},true);"#,
    },
    Rule {
        id: "N12 press",
        old: r#"const b=t.closest('[data-rs]');if(b)seatTap(b.dataset.rs)});"#,
        new: r#"const f=t.closest('[data-rmoff]');if(f){const r=f.dataset.rmoff;if(OPN.has(r))OPN.delete(r);else OPN.add(r);draw(true);box.querySelector(`[data-rmoff="${r}"]`)?.focus({preventScroll:true});return}
 const y=t.closest('[data-rs]');if(y&&ALL.some((x)=>x.id===y.dataset.rs&&x.gone)){window.__seatBack(y.dataset.rs);return}
 const b=t.closest('[data-rs]');if(b)seatTap(b.dataset.rs)});"#,
    },
];

/// Pressing a closed AI opens its conversation, where it can be started again.
const FRAME: &[Rule] = &[
    Rule {
        id: "M1 a closed one opens too",
        old: r#"if(!b)return;cur=id;b.click();"#,
        new: r#"if(!b&&!(id&&window.__seatOpen?.(id,1)))return;cur=id;if(b)b.click();else window.__seatOpen(id);"#,
    },
    Rule {
        id: "M2 how many are open",
        old: r#"SE.length+' 位 AI')"#,
        new: r#"SE.filter((x)=>window.__seatRun?.(x.id)!=='off').length+' 位 AI')"#,
    },
];

/// No invisible character stands in the source as itself.
const GROUP: &[Rule] = &[Rule {
    id: "G1 the invisible mark after the @ is written as an escape",
    old: "\">@\u{2060}${E(s.n)}</b>`",
    new: r#"">@\u2060${E(s.n)}</b>`"#,
}];

fn sha(text: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for b in Sha256::digest(text.as_bytes()) {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// `old` is in `text` exactly once ⇒ the text with `new` in its place.
fn once(text: &str, id: &str, old: &str, new: &str) -> Result<String, String> {
    match text.matches(old).count() {
        1 => Ok(text.replacen(old, new, 1)),
        n => Err(format!(
            "{id}: the text to replace is there {n} times, want 1"
        )),
    }
}

fn apply(text: &str, rules: &[Rule]) -> Result<String, String> {
    rules
        .iter()
        .try_fold(text.to_string(), |t, r| once(&t, r.id, r.old, r.new))
}

#[derive(Debug, PartialEq, Eq)]
enum Done {
    /// The new page file and the new sums file.
    Write {
        page: String,
        sums: String,
    },
    Already,
}

/// What to do with one page file and the sums file (both with LF line ends).
fn plan(page: &str, sums: &str, p: &Page) -> Result<Done, String> {
    let (file, base, result) = (p.file, p.base, p.result);
    let now = sha(page);
    if now == result {
        return match sums.matches(result).count() {
            1 => Ok(Done::Already),
            n => Err(format!("{SUMS}: {result} is there {n} times, want 1")),
        };
    }
    if now != base {
        return Err(format!(
            "{file} is {now}: not what the generator wrote ({base}) and not that with every row \
             applied ({result}); it was changed by hand, or a row was added without going back to \
             the generated file"
        ));
    }
    let new = apply(page, p.rules)?;
    let got = sha(&new);
    if got != result {
        return Err(format!(
            "{file}: every row applied gives {got}, `result` says {result}"
        ));
    }
    let sums = once(sums, SUMS, base, result)?;
    Ok(Done::Write { page: new, sums })
}

fn read(root: &Path, rel: &str) -> Result<String, String> {
    std::fs::read_to_string(root.join(rel))
        .map(|t| t.replace("\r\n", "\n")) // a Windows checkout may have CRLF
        .map_err(|e| format!("{rel}: {e}"))
}

/// Every page is planned before any is written. Answers which ones were written.
fn step(root: &Path, pages: &[Page]) -> Result<Vec<&'static str>, (u8, String)> {
    let mut sums = read(root, SUMS).map_err(|e| (2, e))?;
    let mut out = Vec::new();
    for p in pages {
        let page = read(root, p.file).map_err(|e| (2, e))?;
        if let Done::Write { page, sums: s } = plan(&page, &sums, p).map_err(|e| (1, e))? {
            sums = s;
            out.push((p.file, page));
        }
    }
    let done = out.iter().map(|(file, _)| *file).collect();
    if !out.is_empty() {
        out.push((SUMS, sums));
    }
    for (rel, text) in &out {
        std::fs::write(root.join(rel), text).map_err(|e| (2, format!("{rel}: {e}")))?;
    }
    Ok(done)
}

pub fn run(rest: &[String]) -> u8 {
    let root = match rest {
        [] => ".",
        [flag, dir] if flag == "--dir" => dir.as_str(),
        _ => {
            eprintln!("usage: aib-xtask page-rules [--dir ROOT]");
            return 2;
        }
    };
    match step(Path::new(root), PAGES) {
        Ok(done) => {
            for p in PAGES {
                let said = if done.contains(&p.file) {
                    "applied to"
                } else {
                    "already in"
                };
                println!("page-rules: {} rows {said} {}", p.rules.len(), p.file);
            }
            0
        }
        Err((code, e)) => {
            eprintln!("page-rules: {e}");
            code
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: &[Rule] = &[
        Rule {
            id: "a",
            old: "one",
            new: "ONE",
        },
        Rule {
            id: "b",
            old: "ONE two",
            new: "three",
        },
    ];
    const FILE: &str = "apps/web/dist/r40/shell.js";
    const SECOND: &str = "apps/web/dist/r40/chat-room40.js";

    fn page(file: &'static str, base: &str, result: &str) -> Page {
        Page {
            file,
            base: base.to_string().leak(),
            result: result.to_string().leak(),
            rules: R,
        }
    }

    fn sums(of: &str) -> String {
        format!(
            "{{\n  \"other\": \"{}\",\n  \"shell.js\": \"{of}\"\n}}\n",
            sha("other")
        )
    }

    fn dir(files: &[(&str, &str)]) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        for (rel, text) in files {
            let p = d.path().join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        d
    }

    fn both(d: &tempfile::TempDir) -> (String, String) {
        (read(d.path(), FILE).unwrap(), read(d.path(), SUMS).unwrap())
    }

    #[test]
    fn rows_apply_in_order_and_one_sum_changes() {
        let (base, result) = (sha("one two\n"), sha("three\n"));
        let d = dir(&[(FILE, "one two\n"), (SUMS, &sums(&base))]);
        let p = [page(FILE, &base, &result)];
        assert_eq!(step(d.path(), &p), Ok(vec![FILE]));
        assert_eq!(both(&d), ("three\n".to_string(), sums(&result)));
        // the second run changes nothing
        assert_eq!(step(d.path(), &p), Ok(vec![]));
        assert_eq!(both(&d), ("three\n".to_string(), sums(&result)));
    }

    #[test]
    fn a_windows_checkout_is_the_same_file() {
        let (base, result) = (sha("one two\n"), sha("three\n"));
        let s = sums(&base).replace('\n', "\r\n");
        let d = dir(&[(FILE, "one two\r\n"), (SUMS, &s)]);
        assert!(step(d.path(), &[page(FILE, &base, &result)]).is_ok());
        assert_eq!(both(&d), ("three\n".to_string(), sums(&result)));
    }

    #[test]
    fn refusals_write_nothing() {
        let result = sha("three\n");
        for (text, base, want) in [
            // not there, and there twice
            (
                "two\n",
                sha("two\n"),
                "a: the text to replace is there 0 times",
            ),
            (
                "one one two\n",
                sha("one one two\n"),
                "a: the text to replace is there 2 times",
            ),
            // changed by hand
            ("one two!\n", sha("one two\n"), "changed by hand"),
            // the rows give something else than the pinned outcome
            ("one two.\n", sha("one two.\n"), "`result` says"),
        ] {
            let s = sums(&base);
            let d = dir(&[(FILE, text), (SUMS, &s)]);
            let (code, e) = step(d.path(), &[page(FILE, &base, &result)]).unwrap_err();
            assert_eq!(code, 1);
            assert!(e.contains(want), "{e}");
            assert_eq!(both(&d), (text.to_string(), s));
        }
    }

    #[test]
    fn a_later_page_that_is_refused_keeps_the_first_one_unwritten() {
        let (one, two, result) = (sha("one two\n"), sha("one two"), sha("three\n"));
        let s = sums(&one) + &two;
        let d = dir(&[(FILE, "one two\n"), (SECOND, "by hand"), (SUMS, &s)]);
        let p = [page(FILE, &one, &result), page(SECOND, &two, &sha("three"))];
        assert_eq!(step(d.path(), &p).unwrap_err().0, 1);
        assert_eq!(both(&d), ("one two\n".to_string(), s));
        // and once it is as the generator wrote it, both are written with their own sums
        std::fs::write(d.path().join(SECOND), "one two").unwrap();
        assert_eq!(step(d.path(), &p), Ok(vec![FILE, SECOND]));
        assert_eq!(read(d.path(), SECOND).unwrap(), "three");
        assert_eq!(both(&d).1, sums(&result) + &sha("three"));
    }

    #[test]
    fn the_sums_file_must_name_the_sha_once() {
        let (base, result) = (sha("one two\n"), sha("three\n"));
        let p = [page(FILE, &base, &result)];
        for s in ["{}".to_string(), sums(&base) + &base] {
            let d = dir(&[(FILE, "one two\n"), (SUMS, &s)]);
            assert!(step(d.path(), &p).is_err());
            assert_eq!(both(&d), ("one two\n".to_string(), s));
        }
        // applied, but the sums file still names the generated one
        let d = dir(&[(FILE, "three\n"), (SUMS, &sums(&base))]);
        assert!(step(d.path(), &p).is_err());
    }

    #[test]
    fn a_missing_file_is_not_a_refusal() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(step(d.path(), &[page(FILE, "x", "y")]).unwrap_err().0, 2);
    }

    /// Each file in the repository is the generated one plus the rows, nothing else: taking the
    /// rows out again (last one first) gives the generated file back, byte for byte.
    #[test]
    fn the_shipped_pages_are_the_generated_ones_plus_the_rows() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let sums = read(&root, SUMS).unwrap();
        for p in PAGES {
            let page = read(&root, p.file).unwrap();
            assert_eq!(plan(&page, &sums, p), Ok(Done::Already), "{}", p.file);
            let back = p
                .rules
                .iter()
                .rev()
                .try_fold(page, |t, r| once(&t, r.id, r.new, r.old))
                .unwrap();
            assert_eq!(sha(&back), p.base, "{}", p.file);
        }
    }
}
