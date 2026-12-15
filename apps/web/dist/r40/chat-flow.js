// 由 apps/web/tools/r40-chat.mjs 從 r40b 搬過來(chat.js);要改請改 r40b 原稿或搬法，不要手改這個檔
// 金框裡的內容換成「這個專案」:框、把手、資源、鎖定倒數都是原本那一套
(()=>{const E=document.documentElement,w=document.createElement('div');w.className='flw';document.body.append(w);let f=null,q=[],rdy=false,un=0,lastT='';
const fp=document.createElement('div'),bd=document.createElement('div');bd.className='fbd';fp.className='plate fp';fp.append(document.createElement('b'),document.createElement('span'));
const put=()=>{const r=document.querySelector('.fr')?.getBoundingClientRect(),p=document.querySelector('.frh .plates');if(p&&fp.parentNode!==p)p.append(fp);const bx=document.querySelector('.box.ctr');const hh=bx?.querySelector(':scope>.frh');if(hh&&bd.nextSibling!==hh)hh.before(bd);if(!r)return;const h=r.height-44;Object.assign(w.style,{left:r.left+3+'px',top:r.top+24+'px',width:r.width-6+'px',height:Math.max(0,h)+'px',visibility:h<60?'hidden':''})};
const tick=()=>{if(E.classList.contains('fl')){put();const t=window.__grp?.last?.(),k=t?t.n+t.t:'';if(k&&k!==lastT){if(lastT){un++;parent.postMessage({flow:{unread:un}},'*')}lastT=k}}requestAnimationFrame(tick)};requestAnimationFrame(tick);
addEventListener('message',e=>{const m=e.data;if(!m)return;if(f&&e.source===f.contentWindow&&m.flow){if(m.flow.ready){rdy=true;q.forEach(x=>f.contentWindow.postMessage({fl:x},'*'));q=[];return}if(m.flow.title){fp.firstChild.textContent=m.flow.title;fp.lastChild.textContent=m.flow.sub}parent.postMessage(m,'*');return}
 if(e.source!==parent||!m.fl)return;if(m.fl.op==='close'){E.classList.remove('fl');un=0;return}
 if(!E.classList.contains('fl')){const t=window.__grp?.last?.();lastT=t?t.n+t.t:'';un=0}E.classList.add('fl');if(window.__dlg&&document.querySelector('.box.ctr')?.dataset.dz==='min')window.__dlg.set('f');put();
 if(!f){f=document.createElement('iframe');f.title='這個專案';f.src='flow.html';w.append(f)}rdy?f.contentWindow.postMessage({fl:m.fl},'*'):q.push(m.fl)})})();
