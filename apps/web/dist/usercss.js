// 自訂畫面(DECISION-custom-screen 甲):用戶自己的樣式 user.css 最後載入,只改樣子、功能照常。
// 規則(SPEC-custom-screen r1 + afb95 / aeb5c 會審):
//   - /__builtin/ 永遠不載入(樣式弄壞時從這裡回得來);還沒配對(配對頁)也不載入。
//   - 網址帶 ?look=draft 是「看改好的」:改載 /user-draft.css,只用只讀預覽 token(aibd 擋寫入,頁面也不送)。
//   - 樣式裡有 @import 或 @font-face(含跳脫寫法)就整份不用、照內建畫面(字型能把畫面上的碼畫成別的字)。
// 這支在 index.html 的 <head> 同步跑,ws.js 用 window.AIB_USER_CSS 讀狀態、配對畫面時關掉。
'use strict';
(function () {
  var p = location.pathname || '/';
  var builtin = p === '/__builtin' || p.indexOf('/__builtin/') === 0;
  var look = !builtin && /(?:^|[?&])look=draft(?:&|$)/.test(String(location.search || '').slice(1));
  var src = look ? '/user-draft.css' : '/user.css';
  var U = { builtin: builtin, look: look, src: src, state: 'none', why: '', link: null };
  // 註解先拿掉再找;at 規則名稱裡有反斜線(跳脫寫法)一律當成要躲過檢查
  U.bad = function (t) {
    var s = String(t).replace(/\/\*[\s\S]*?(?:\*\/|$)/g, ' ');
    if (/@[\w-]*\\/.test(s)) return 'escaped_at_rule';
    var m = /@(?:-[a-z]+-)?(import|font-face)\b/i.exec(s);
    return m ? m[1].toLowerCase() : '';
  };
  // 配對畫面出現時關掉、回到工作台再開(ws.js 每次畫面重畫時呼叫)
  U.pair = function (on) { if (U.link) U.link.disabled = !!on; };
  // 全頁唯一讀配對的地方(afb95 REVIEW-spec r4 L1-2):ws.js、tree.js 都經過 U.cred;預覽頁只認只讀預覽 token(aibpv_),
  // 從原分頁複製過來的完整配對就算清不掉也當沒有
  var KEY = 'aib.page_credential';
  function rawCred() { try { return sessionStorage.getItem(KEY) || ''; } catch (e) { return ''; } }
  U.cred = function () { var t = rawCred(); return look && t.indexOf('aibpv_') !== 0 ? '' : t; };
  window.AIB_USER_CSS = U;
  if (builtin) { U.state = 'builtin'; return; }
  if (look) {
    // 只讀預覽(SPEC r2):原分頁拿 web_preview 的一次性碼,放在 #look= 帶過來。一進來就從網址拿掉;
    // 從原分頁複製過來的配對一律清掉(這一頁只能拿只讀 token);換到 token 後重載,沒換到就停在「預覽已結束」
    var m = /(?:^|&)look=(aibpv_[A-Za-z0-9_-]{8,200})(?:&|$)/.exec(String(location.hash || '').slice(1));
    try { history.replaceState(null, '', p + (location.search || '')); } catch (e) { /* 舊瀏覽器:下一行重載也會拿掉 */ }
    var t0 = rawCred();
    if (m || t0.indexOf('aibpv_') !== 0) { try { sessionStorage.removeItem(KEY); } catch (e) { /* 沒有 */ } }
    if (m) {
      U.state = 'redeem';
      fetch('/api/v1/web/preview/redeem', { method: 'POST', headers: { 'Content-Type': 'application/x-www-form-urlencoded' }, body: 'code=' + encodeURIComponent(m[1]), credentials: 'omit', cache: 'no-store' })
        .then(function (r) { return r.ok ? r.json() : null; })
        .then(function (j) {
          if (j && typeof j.token === 'string' && /^aibpv_[A-Za-z0-9_-]{8,400}$/.test(j.token)) { sessionStorage.setItem(KEY, j.token); location.replace(p + (location.search || '')); return; }
          U.state = 'gone';
        }).catch(function () { U.state = 'gone'; });
      return;
    }
    if (t0.indexOf('aibpv_') !== 0) { U.state = 'gone'; return; }
  }
  if (!U.cred()) { U.state = 'unpaired'; return; }
  U.state = 'loading';
  fetch(src, { cache: 'no-store', credentials: 'omit' }).then(function (r) {
    var css = r.ok && /^text\/css\b/i.test(r.headers.get('content-type') || '');
    return css ? r.text() : '';
  }).then(function (t) {
    if (!t) { U.state = 'none'; return; }
    var why = U.bad(t);
    if (why) { U.state = 'refused'; U.why = why; return; }
    var l = document.createElement('link');
    l.rel = 'stylesheet'; l.href = src; l.id = 'aib-user-css';
    document.head.appendChild(l); // 最後載入:蓋過內建的同名設定
    U.link = l; U.state = 'on';
  }).catch(function () { U.state = 'none'; });
})();
