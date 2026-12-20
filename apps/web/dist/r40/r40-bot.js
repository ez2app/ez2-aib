// §6.14 Claude Duet（bot）:開 AI 窗的「AI 品牌」在 Claude 下面多一列(縮排),它是 Duet 席透過 GitHub 信箱(內建外掛「BOT 串接」)講話的 bot 席。
// 這一席在這台電腦沒有程式在跑:AI 模型寫「由 bot 決定」;第二大腦可綁(只讀,或打開「可寫回」);專案、角色、大腦寫進開席信。
// 信箱還沒接上(外掛關著、沒設定、沒有通行碼)⇒ 那一列旁邊寫「信箱還沒接上」,aibd 也不會開(mailbox_off)。
// 席位格寫上次醒來(最近一次收到它的回覆)。下次什麼時候醒是 bot 那邊排的,aibd 不知道,照實寫「由 bot 排」。
// shell.js 是產生器的產出檔,不改它:這裡包住它的 choices(品牌選單那一份加縮排與原因)與 fd(設定格);r40-data.js 在 shell.js 載好後載這一支。
(function () {
  'use strict';
  const B = 'claudebot', NAME = 'Claude Duet（bot）';
  // 第 5 批 Grok API（bot）:aibd 的能力表列出它(capabilities.bots 有 grokapi)才在 Grok 正下方多一列;模型寫「由設定決定」(網址和模型在 aibd 的設定檔)
  const G = 'grokapi', GNAME = 'Grok API（bot）', mine = (k) => k === B || k === G;
  if (typeof AIS !== 'object' || !AIS || AIS[B]) return;
  // 排在 Claude 正下方:AIS 是 shell.js 的 const 物件,鍵的順序就是選單順序 ⇒ 拿掉重放
  const all = Object.entries(AIS);
  for (const [k] of all) delete AIS[k];
  for (const [k, n] of all) { AIS[k] = n; if (k === 'claude') AIS[B] = NAME; }
  if (!AIS[B]) AIS[B] = NAME;
  const api = window.r40data || {};
  const rowOf = (id) => { const L = api._ver && api._ver.capabilities && api._ver.capabilities.bots; return Array.isArray(L) ? L.find((x) => x && x.id === id) || null : null; };
  if (rowOf(G)) {
    const all2 = Object.entries(AIS);
    for (const [k] of all2) delete AIS[k];
    for (const [k, n] of all2) { AIS[k] = n; if (k === 'grok') AIS[G] = GNAME; }
    if (!AIS[G]) AIS[G] = GNAME;
  }
  const d0 = typeof api.dfltName === 'function' ? api.dfltName : () => '';
  api.dfltName = (k) => (k === B ? '由 bot 決定' : k === G ? '由設定決定' : d0(k));
  if (typeof MODELS === 'object' && MODELS) { MODELS[B] = [['', '由 bot 決定']]; if (AIS[G]) MODELS[G] = [['', '由設定決定']]; }
  const row = () => {
    const L = api._ver && api._ver.capabilities && api._ver.capabilities.bots;
    return Array.isArray(L) ? L.find((x) => x && x.id === B) || null : null;
  };
  // 開不了的原因(白話);開得了回空字串
  const hint = (k) => {
    if (k === G) { const g = rowOf(G); return !g ? '這台的 AIB 還不能開' : g.open ? '' : '金鑰或設定還沒好'; }
    if (k !== B) return '';
    const r = row();
    if (!r) return '這台的 AIB 還不能開';
    return r.open ? '' : '信箱還沒接上';
  };
  const label = (k, n) => (mine(k) ? '└ ' + n : n);
  const esc = (x) => String(x == null ? '' : x).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const two = (n) => String(n).padStart(2, '0');
  const woke = (full) => {
    const r = row(), t = r && r.woke && full ? r.woke[full] : null;
    if (!t) return '還沒醒來';
    const d = new Date(t * 1000);
    return '上次醒來 ' + (d.getMonth() + 1) + '/' + d.getDate() + ' ' + two(d.getHours()) + ':' + two(d.getMinutes());
  };
  window.r40bot = { id: B, hint, label, woke, isBot: mine };
  // 設定格:第二大腦這一格空著(不設);席位格寫上次醒來 / 下次由 bot 排
  if (typeof fd === 'function') {
    const fd0 = fd;
    // eslint-disable-next-line no-global-assign
    fd = function (a, f) {
      if (!a || a.brand !== B) return fd0(a, f);
      // 第二大腦:跟別席同一格、同一個選單;bot 席每個大腦分「只讀」與「可寫回」兩列(值帶 #w = 可寫回,開席送 brain_write)
      if (f === 'brain') {
        const uid = String(a.brain || '').replace(/#w$/, ''), w = /#w$/.test(String(a.brain || ''));
        const nm = uid ? (typeof brain === 'function' ? brain(uid) : uid) + (w ? '(可寫回)' : '(只讀)') : '先不指定';
        return `<button class="fd" data-pick="brain" data-u="${esc(a.u)}" data-v="${esc(a.brain || '')}" aria-haspopup="dialog" title="第二大腦:${esc(nm)}"><em>第二大腦</em><b>${esc(nm)}</b></button>`;
      }
      if (f === 'seat' && a.seat !== 'new') {
        const full = (window.R40_FULL || {})[a.seat] || a.seat;
        const w = esc(woke(full) + ' · 下次由 bot 排');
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
        if (!a || a.brand !== B) return L;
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
  // 左邊清單的頭像:brands.css(產生器出的,不改)只有 .sbm.k-claude;照抄那一條給 bot 席(同一個 Claude 圖)。
  // 頁面不准塞 <style>(CSP):加在 brands.css 那張表自己身上(insertRule)
  const logo = () => {
    if (typeof document === 'undefined' || !document.styleSheets) return;
    const want = '.sbm.k-' + B + ' i';
    for (const sh of Array.from(document.styleSheets)) {
      let R; try { R = Array.from(sh.cssRules || []); } catch (e) { continue; }
      if (R.some((r) => r.selectorText === want)) return;
      const r = R.find((x) => x.selectorText === '.sbm.k-claude i');
      if (r) { sh.insertRule(r.cssText.replace('.sbm.k-claude i', want), R.length); return; }
    }
  };
  try { logo(); } catch (e) { /* 沒有樣式表就照舊 */ }
  if (typeof draw === 'function') try { draw(); } catch (e) { /* 外框還沒好 */ }
})();
