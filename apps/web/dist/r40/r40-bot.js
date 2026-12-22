// §6.14 Claude Duet（bot）:開 AI 窗的「AI 品牌」在 Claude 下面多一列(縮排),它是 Duet 席透過 GitHub 信箱(內建外掛「BOT 串接」)講話的 bot 席。
// 這一席在這台電腦沒有程式在跑:AI 模型寫「由 bot 決定」;第二大腦可綁(只讀,或打開「可寫回」);專案、角色、大腦寫進開席信。
// 信箱還沒接上(外掛關著、沒設定、沒有通行碼)⇒ 那一列旁邊寫「信箱還沒接上」,aibd 也不會開(mailbox_off)。
// 席位格寫上次醒來(最近一次收到它的回覆)。下次什麼時候醒是 bot 那邊排的,aibd 不知道,照實寫「由 bot 排」。
// 第 6 批(共用核心計畫第 5、11 節):每一家 bot 都照 aibd 的能力表(capabilities.bots)畫:掛在哪一家下面(parent)、名稱(name)、送法(transport:信箱類寫「信箱還沒接上」、模型「由 bot 決定」;
//   API 類寫「金鑰或設定還沒好」、模型「由設定決定」)、左邊清單的頭像抄 parent 那一家的。舊 aibd 沒有表 ⇒ 照舊只有 Claude Duet 一列(寫「這台的 AIB 還不能開」)。
// shell.js 是產生器的產出檔,不改它:這裡包住它的 choices(品牌選單那一份加縮排與原因)與 fd(設定格);r40-data.js 在 shell.js 載好後載這一支。
(function () {
  'use strict';
  const B = 'claudebot', NAME = 'Claude Duet（bot）';
  // 表上缺欄位時的預設(舊 aibd 的列只有 id / open / woke)
  const KNOWN = { claudebot: { parent: 'claude', name: NAME, transport: 'github_mailbox' }, grokapi: { parent: 'grok', name: 'Grok API（bot）', transport: 'api' } };
  if (typeof AIS !== 'object' || !AIS || AIS[B]) return;
  const api = window.r40data || {};
  const table = () => { const L = api._ver && api._ver.capabilities && api._ver.capabilities.bots; return Array.isArray(L) ? L.filter((x) => x && typeof x.id === 'string' && x.id) : null; };
  const rowOf = (id) => { const L = table(); return L ? L.find((x) => x.id === id) || null : null; };
  const kind = (id) => { const r = rowOf(id) || {}, k = KNOWN[id] || {}; return { parent: r.parent || k.parent || '', name: r.name || k.name || id, transport: r.transport || k.transport || 'github_mailbox' }; };
  // 這一頁有哪些 bot:表上每一列;沒有表 ⇒ 只有 Claude Duet(舊版的樣子)
  const ids = (() => { const L = table(); const out = L ? L.map((x) => x.id) : []; if (!out.includes(B)) out.unshift(B); return out; })();
  const mine = (k) => ids.includes(k);
  const isApi = (k) => kind(k).transport === 'api';
  // 每一列排在它那一家正下方:AIS 是 shell.js 的 const 物件,鍵的順序就是選單順序 ⇒ 拿掉重放(同一家幾列照表的順序)
  const all = Object.entries(AIS);
  for (const [k] of all) delete AIS[k];
  const placed = new Set();
  for (const [k, n] of all) { AIS[k] = n; for (const id of ids) if (kind(id).parent === k && !placed.has(id)) { AIS[id] = kind(id).name; placed.add(id); } }
  for (const id of ids) if (!placed.has(id) && (id === B || rowOf(id))) AIS[id] = kind(id).name; // 那一家不在選單上 ⇒ 排最後
  const shown = (k) => mine(k) && Object.prototype.hasOwnProperty.call(AIS, k);
  const d0 = typeof api.dfltName === 'function' ? api.dfltName : () => '';
  const pick = (k) => (isApi(k) ? '由設定決定' : '由 bot 決定');
  api.dfltName = (k) => (shown(k) ? pick(k) : d0(k));
  if (typeof MODELS === 'object' && MODELS) for (const id of ids) if (shown(id)) MODELS[id] = [['', pick(id)]];
  // 開不了的原因(白話);開得了回空字串
  const hint = (k) => {
    if (!mine(k)) return '';
    const r = rowOf(k);
    if (!r) return '這台的 AIB 還不能開';
    return r.open ? '' : isApi(k) ? '金鑰或設定還沒好' : '信箱還沒接上';
  };
  const label = (k, n) => (mine(k) ? '└ ' + n : n);
  const esc = (x) => String(x == null ? '' : x).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const two = (n) => String(n).padStart(2, '0');
  const woke = (full, k) => {
    const r = rowOf(k || B), t = r && r.woke && full ? r.woke[full] : null;
    if (!t) return '還沒醒來';
    const d = new Date(t * 1000);
    return '上次醒來 ' + (d.getMonth() + 1) + '/' + d.getDate() + ' ' + two(d.getHours()) + ':' + two(d.getMinutes());
  };
  window.r40bot = { id: B, ids, hint, label, woke, isBot: (k) => shown(k), kind, row: rowOf };
  // 設定格:第二大腦這一格空著(不設);席位格寫上次醒來 / 下次由 bot 排
  if (typeof fd === 'function') {
    const fd0 = fd;
    // eslint-disable-next-line no-global-assign
    fd = function (a, f) {
      if (!a || !mine(a.brand) || isApi(a.brand)) return fd0(a, f);
      // 第二大腦:跟別席同一格、同一個選單;bot 席每個大腦分「只讀」與「可寫回」兩列(值帶 #w = 可寫回,開席送 brain_write)
      if (f === 'brain') {
        const uid = String(a.brain || '').replace(/#w$/, ''), w = /#w$/.test(String(a.brain || ''));
        const nm = uid ? (typeof brain === 'function' ? brain(uid) : uid) + (w ? '(可寫回)' : '(只讀)') : '先不指定';
        return `<button class="fd" data-pick="brain" data-u="${esc(a.u)}" data-v="${esc(a.brain || '')}" aria-haspopup="dialog" title="第二大腦:${esc(nm)}"><em>第二大腦</em><b>${esc(nm)}</b></button>`;
      }
      if (f === 'seat' && a.seat !== 'new') {
        const full = (window.R40_FULL || {})[a.seat] || a.seat;
        const w = esc(woke(full, a.brand) + ' · 下次由 bot 排');
        return `<button class="fd" data-pick="seat" data-u="${esc(a.u)}" data-v="${esc(a.seat)}" aria-haspopup="dialog" title="席位:${esc(a.seat)} ${w}"><em>席位</em><b>${esc(a.seat)} <small>${w}</small></b></button>`;
      }
      return fd0(a, f);
    };
  }
  // 品牌選單:這一列縮排、開不了的寫原因
  if (typeof choices === 'function') {
    const c0 = choices;
    // eslint-disable-next-line no-global-assign
    choices = function () {
      const L = c0();
      if (typeof PK !== 'object' || !PK || !Array.isArray(L)) return L;
      if (PK.f === 'brain') {
        const a = typeof who === 'function' ? who(PK.u) : null;
        if (!a || !mine(a.brand) || isApi(a.brand)) return L;
        const out = [];
        for (const x of L) {
          if (!Array.isArray(x) || x[0] === '' || /#w$/.test(String(x[0]))) { if (Array.isArray(x) && x[0] === '') out.push(x); continue; }
          out.push([x[0], x[1], '只讀:它看得到,寫不回']);
          out.push([x[0] + '#w', x[1], '可寫回:它的要點會寫進這個大腦']);
        }
        return out;
      }
      if (PK.f !== 'brand') return L;
      return L.map((x) => (Array.isArray(x) && mine(x[0]) ? [x[0], label(x[0], x[1]), hint(x[0]) || x[2] || ''].concat(x.slice(3)) : x));
    };
  }
  // 左邊清單的頭像:brands.css(產生器出的,不改)只有各家的 .sbm.k-<家>;照抄它那一家(parent)那一條給 bot 席(同一個圖)。
  // 頁面不准塞 <style>(CSP):加在 brands.css 那張表自己身上(insertRule)
  const logo = (id) => {
    if (typeof document === 'undefined' || !document.styleSheets) return;
    const p = kind(id).parent; if (!p || !/^[a-z0-9_-]+$/.test(p) || !/^[a-z0-9_-]+$/.test(id)) return;
    const want = '.sbm.k-' + id + ' i', from = '.sbm.k-' + p + ' i';
    for (const sh of Array.from(document.styleSheets)) {
      let R; try { R = Array.from(sh.cssRules || []); } catch (e) { continue; }
      if (R.some((r) => r.selectorText === want)) return;
      const r = R.find((x) => x.selectorText === from);
      if (r) { sh.insertRule(r.cssText.replace(from, want), R.length); return; }
    }
  };
  for (const id of ids) try { logo(id); } catch (e) { /* 沒有樣式表就照舊 */ }
  if (typeof draw === 'function') try { draw(); } catch (e) { /* 外框還沒好 */ }
})();
