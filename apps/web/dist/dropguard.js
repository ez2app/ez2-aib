// 全頁拖檔防護(39ac5 12-07;aeb5c REVIEW-b42-page-9ae0a4e0dc N、REVIEW-dropguard-41798958e6 N1–N3,9ad07 派)。
// aibd 給的每一頁(index / contacts / saved)都載這一份,不各抄一份:
// - 拖的是檔案 ⇒ 擋住瀏覽器預設(不會直接打開那個檔、離開 AIB 頁)。拖字、拖卡片排序照舊。
// - 只有真的能放的地方顯示「可以放」的游標;其他地方顯示不可放,並跳一行提示寫原因(同一句一次拖曳只說一次)。
// - 頁面自己決定哪裡能放:window.aibDrop.accept(e) 回 '' = 可以放,回一句話 = 不能放的原因;沒設 ⇒ 整頁都不能放。
//   頁面也可以接手提示的顯示方式:window.aibDrop.say(msg);沒設 ⇒ 用這裡的一行小提示。
(() => {
  if (typeof window === 'undefined' || typeof document === 'undefined' || window.aibDrop) return;
  const NO = '這裡不能放檔案';
  const D = window.aibDrop = { accept: null, say: null, last: '' };
  const isFiles = (e) => !!(e && e.dataTransfer && [...(e.dataTransfer.types || [])].includes('Files'));
  const why = (e) => { try { return typeof D.accept === 'function' ? String(D.accept(e) || '') : NO; } catch (er) { return NO; } };
  function toast(m) {
    let t = document.getElementById('aibdroptip');
    if (!t) {
      t = document.createElement('div'); t.id = 'aibdroptip'; t.setAttribute('role', 'status');
      // 頁面 CSP 不准內聯樣式屬性:用 CSSOM 設(同 ws.js ctPaint 的做法)
      Object.assign(t.style, { position: 'fixed', left: '50%', bottom: '24px', transform: 'translateX(-50%)', zIndex: '2147483647', background: '#2a1d1d', color: '#f6c48b', border: '1px solid #6b3a3a', borderRadius: '8px', padding: '6px 12px', font: '13px/1.5 system-ui, sans-serif', pointerEvents: 'none' });
      (document.body || document.documentElement).appendChild(t);
    }
    t.textContent = m; clearTimeout(toast.t); toast.t = setTimeout(() => { if (t.isConnected) t.remove(); }, 4000);
  }
  function tell(m) {
    if (!m || m === D.last) return; D.last = m;
    if (typeof D.say === 'function') { try { D.say(m); return; } catch (er) { /* 頁面的提示壞了就用這裡的 */ } }
    toast(m);
  }
  document.addEventListener('dragover', (e) => {
    if (!isFiles(e)) return;
    e.preventDefault();
    const w = why(e);
    e.dataTransfer.dropEffect = w ? 'none' : 'copy';
    tell(w);
  });
  document.addEventListener('drop', (e) => {
    if (!isFiles(e)) return;
    const taken = e.defaultPrevented; D.last = '';
    if (taken) return; // 收檔的地方(例如輸入框的圖 / 長文)已經收下
    e.preventDefault(); tell(why(e) || NO);
  });
  // 拖出視窗或放開 ⇒ 下一次拖曳同一句可以再說
  document.addEventListener('dragleave', (e) => { if (isFiles(e) && !e.relatedTarget) D.last = ''; });
  document.addEventListener('dragend', () => { D.last = ''; });
})();
