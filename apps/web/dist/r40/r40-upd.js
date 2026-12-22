// r40 左上 AIB:有新版、升級、這一版裝在這台的時間(b58db 12-15;9ad07 派工 R40_TODO ver.next / ver.at,r40 = r40b 100%)
// r40b 的樣子在 shell.js(39ac5,不改):brandt() 畫 logo 與滑過的升級卡、upDlg() 畫升級窗、VN = { cur, at, next, seen, done }。
// 這支只把真的資料放進 VN,並把 upDlg 換成真的流程(照 ws.js updNew / updOpen / updDlgHtml / updGo / updPoll):
//   ver.at   = version.installed_at(ws.js verPre 同一欄);舊 aibd 沒有 ⇒ shell 照舊寫「還沒接上」
//   ver.next = update_check:aibd 算好 light(green 正式版 / yellow 預覽版),頁面不自己比版本;舊 aibd 沒 light ⇒ 看 newer 當綠燈
//   看過 = 點 logo 卡(shell 已設 VN.seen)⇒ update_seen {version}(記在 aibd 記憶體,不用瀏覽器儲存)
//   升級窗 = update_compare 的說明(最新 5 版,說明是外來的字 ⇒ esc + 丟雙向 / 零寬字)、aibd 的 plan 步驟、會停幾席、先備份勾選;
//            按鈕字照 owner_method_status(Touch ID / 登入密碼 / Windows Hello);沒有本人確認方式就不給按,照實說
//            update_apply {backup} 走 r40owner 本人驗證(版本與檔案由 aibd 填進核准視窗,頁面不送);之後每 2 秒問 update_status 畫到哪一步
// 只重畫 logo 那一塊(.brandt 換成 shell 的 brandt())和升級窗自己;6 小時問一次 update_check。
(function () {
  'use strict';
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const VER_RE = /^[0-9A-Za-z.+_-]{1,40}$/;
  const UPD_URL = /^https:\/\/github\.com\/ez2app\/ez2-aib\/releases\/tag\/aibd-v[0-9A-Za-z.-]{1,40}$/;
  const UPD_ALL = 'https://github.com/ez2app/ez2-aib/releases';
  const EVERY = 6 * 3600000;
  const W = { what: '這次改了什麼', loading: '讀取中…', noCmp: '讀不到版本說明,請打開發版頁看', more: '可能還有更早的版本沒列在這裡,看發版頁', cut: '(太長,這裡只顯示前段)', page: '打開發版頁', unsigned: '這些說明沒有簽章,以發版頁為準',
    steps: '會做這幾步', stops: '開著的 AI 席會停下;重啟後 AIB 會試著接回,管主機的席要你按「再啟動」', stopsN: (n) => '會停下 ' + n + ' 個開著的 AI 席;重啟後 AIB 會試著接回', hostsN: (n) => '其中管主機的 ' + n + ' 個要你按「再啟動」', dur: '時間看網路速度',
    backup: '先備份(執行檔、設定、資料庫)', noBackup: '不勾也會留上一版供退回,只是下次升級會蓋掉', verify: '這個檔案跟 GitHub 上的發版一致;還沒有程式簽章', noPw: 'AIB 不會在頁面上要你的密碼', nameBy: '版本以系統確認視窗為準',
    goTouch: '按指紋升級', goPw: '輸入登入密碼升級', goHello: '用 Windows Hello 升級', cannot: '這一版 AIB 還不能在這一頁升級', macAsk: '一鍵更新做好前,請跟你的 AI 說「幫我更新 AIB」', winGet: 'Windows:在發版頁下載 AIB-Setup.exe,雙擊安裝',
    winNoOwner: '這台電腦還沒設定 Windows Hello PIN,請到 設定 → 帳戶 → 登入選項 設一組 PIN,升級鈕就會出現', macNoOwner: '這台 Mac 現在沒有可用的本人確認方式(Touch ID 或登入密碼),所以不能在這裡升級', close: '稍後', fail: '沒有升級:', pub: '發版日期',
    s: { download: '下載新版', verify: '核對檔案', approve: '請你本人確認', backup: '停下開著的 AI 席、備份', swap: '換上新版', restart: '重啟', confirm_or_roll_back: '檢查新版;沒過就換回上一版' },
    ph: { download: '下載中…', verify: '核對檔案中…', approve: '等你確認', backup: '備份中…', swap: '換上新版中…', restart: '重啟中…', done: '升級完成', rolled_back: '新版沒通過檢查,已換回上一版', failed: '升級沒有完成' } };
  const PLAN = ['download', 'verify', 'approve', 'backup', 'swap', 'restart', 'confirm_or_roll_back'];
  const END = ['done', 'rolled_back', 'failed'];
  const plain = (t) => String(t || '').replace(/[\u061C\u200B-\u200F\u202A-\u202E\u2066-\u2069\uFEFF]/g, '').slice(0, 20000);
  const way = (d) => (!d ? '' : d.key_kind === 'touch_id' ? 'goTouch' : d.key_kind === 'login_password' ? 'goPw' : d.method === 'windows_hello' ? 'goHello' : '');
  const isWin = () => /Windows/i.test(navigator.userAgent || '');
  const ST = { act: null, ver: null, VN: null, info: null, at: 0, D: null };
  const has = (t) => { const v = ST.ver && ST.ver(), c = v && v.capabilities; return !!(c && Array.isArray(c.acts) && c.acts.includes(t)); };
  const pad = (n) => String(n).padStart(2, '0');

  /** 這一版裝在這台的時間(version.installed_at),頁面時區 */
  function installedAt(v) {
    const ms = v && typeof v.installed_at === 'string' && /^\d{4}-\d\d-\d\dT/.test(v.installed_at) ? Date.parse(v.installed_at) : NaN;
    if (!Number.isFinite(ms)) return '';
    const d = new Date(ms); return d.getFullYear() + '-' + pad(d.getMonth() + 1) + '-' + pad(d.getDate()) + ' ' + pad(d.getHours()) + ':' + pad(d.getMinutes());
  }
  /** 有新版才回(ws.js updNew):版本字、網址都核形狀 */
  function newer(i) {
    if (!i || i.disabled || i.newer !== true || typeof i.latest !== 'string' || !VER_RE.test(i.latest)) return null;
    const kind = !Object.prototype.hasOwnProperty.call(i, 'light') ? 'green' : ['green', 'yellow'].includes(i.light) ? i.light : ''; if (!kind) return null;
    return { kind, latest: i.latest, current: typeof i.current === 'string' && VER_RE.test(i.current) ? i.current : '', date: typeof i.published_at === 'string' && /^\d{4}-\d\d-\d\d/.test(i.published_at) ? i.published_at.slice(0, 10) : '', url: typeof i.url === 'string' && UPD_URL.test(i.url) ? i.url : '' };
  }
  // logo 那一塊換成 shell 的 brandt()(只動這一塊,不叫整頁重畫)
  function logo() {
    const b = document.querySelector('.brandt');
    if (!b || typeof brandt !== 'function') return;
    const t = document.createElement('div'); t.innerHTML = brandt(); const nb = t.firstElementChild;
    if (nb && b.outerHTML !== nb.outerHTML) b.replaceWith(nb);
  }
  function apply() {
    const VN = ST.VN; if (!VN) return;
    const n = newer(ST.info), sel = document.getElementById('ver');
    if (n) { VN.next = n.latest; if (n.current) VN.cur = window.r40data && typeof window.r40data.verWith === 'function' ? window.r40data.verWith(n.current) : n.current; /* r44:帶 local_label */ VN.kind = n.kind; VN.seen = !!(ST.info.seen === true && ST.info.latest === n.latest) || VN.seenVer === n.latest; VN.done = false; }
    if (sel) sel.value = n ? 'new' : 'same';
    logo();
  }
  async function check(force) {
    if (!ST.act || !has('update_check')) return;
    if (!force && ST.at && Date.now() - ST.at < EVERY) return;
    ST.at = Date.now();
    try { const r = await ST.act({ type: 'update_check' }); ST.info = r && typeof r === 'object' ? r : null; } catch (e) { return; }
    apply();
  }
  // 點 logo 的升級卡 = 看過(shell 已把 VN.seen 設好、紅點收起);記到 aibd
  document.addEventListener('click', (e) => {
    const VN = ST.VN, n = newer(ST.info);
    if (!VN || !n || !(e.target.closest && e.target.closest('.brandt.hasnew')) || VN.seenVer === n.latest) return;
    VN.seenVer = n.latest;
    if (has('update_seen')) ST.act({ type: 'update_seen', version: n.latest }).catch(() => {});
  });

  /* ---------- 升級窗(換掉 shell 的 upDlg;r40b 的 .updlg 外框與 class 照用)---------- */
  function notes(D) {
    if (D.cmpErr) return `<div class="unotes">${esc(W.noCmp)}</div>`;
    if (!D.cmp) return `<div class="unotes">${esc(W.loading)}</div>`;
    const L = Array.isArray(D.cmp.versions) ? D.cmp.versions.filter((v) => v && typeof v.version === 'string' && VER_RE.test(v.version)).slice(-5).reverse() : [];
    const more = D.cmp.may_be_more === true ? `<small>${esc(W.more)}</small>` : '';
    return (L.length ? `${L.some((v) => v.signed !== true) ? `<small>${esc(W.unsigned)}</small>` : ''}<div class="unotes">${L.map((v) => `<b>${esc(v.version)}</b><pre>${esc(plain(v.notes))}</pre>${v.truncated ? `<small>${esc(W.cut)}</small>` : ''}`).join('')}</div>` : `<div class="unotes">${esc(W.noCmp)}</div>`) + more;
  }
  function html() {
    const D = ST.D, n = newer(ST.info); if (!D || !n) return '';
    const can = has('update_apply') && !!way(D.own), win = isWin();
    const num = (v) => (Number.isInteger(v) && v >= 0 && v < 1000 ? v : null), seats = num(D.cmp && D.cmp.seats_running), hosts = num(D.cmp && D.cmp.host_seats);
    const stops = seats === null ? W.stops : W.stopsN(seats) + (hosts ? ' · ' + W.hostsN(hosts) : '');
    const plan = (Array.isArray(D.cmp && D.cmp.plan) ? D.cmp.plan : PLAN).filter((id) => PLAN.includes(id));
    const at = D.phase ? plan.indexOf(D.phase === 'done' ? '' : D.phase) : -1, fin = D.phase === 'done';
    const steps = `<ol class="usteps">${plan.map((id, i) => `<li class="${fin || (at >= 0 && i < at) ? 'ok' : i === at ? 'now' : ''}">${esc(W.s[id])}</li>`).join('')}</ol>`;
    const body = can ? `<div class="usec"><b>${esc(W.steps)}</b>${steps}<div class="ustop">${esc(stops)}</div><small>${esc(W.dur)}</small></div>`
      : !has('update_apply') ? `<div class="usec"><b>${esc(W.cannot)}</b><div class="ustop">${esc(win ? W.winGet : W.macAsk)}</div></div>`
        : D.own === undefined ? `<div class="usec"><div class="ustop">${esc(W.loading)}</div></div>`
          : `<div class="usec"><b>${esc(win ? W.winNoOwner : W.macNoOwner)}</b><small>${esc(W.noPw)}</small></div>`;
    const ph = D.phase ? `<div class="uphase" role="status">${esc(W.ph[D.phase] || D.phase)}</div>` : '';
    const opt = can && D.phase !== 'done' ? `<label class="ubk"><input type="checkbox" data-r40updbk${D.backup ? ' checked' : ''}${D.busy ? ' disabled' : ''}> ${esc(W.backup)}</label>${D.backup ? '' : `<small>${esc(W.noBackup)}</small>`}<small>${esc(W.verify)} · ${esc(W.noPw)}</small>` : '';
    return `<div class="ov"><div class="updlg" role="dialog" aria-modal="true" aria-labelledby="upt" data-r40upd><h3 id="upt">升級 AIB</h3>`
      + `<div class="ucmp"><div><small>目前</small><b>${esc(n.current || ST.VN.cur || '?')}</b></div><i aria-hidden="true">→</i><div class="new"><small>新版</small><b>${esc(n.latest)}</b>${n.date ? `<small>${esc(W.pub)} ${esc(n.date)}</small>` : ''}</div></div><small>${esc(W.nameBy)}</small>`
      + `<div class="usec"><b>${esc(W.what)}</b>${notes(D)}${n.url ? `<a class="s" href="${esc(n.url)}" target="_blank" rel="noopener noreferrer">${esc(W.page)}</a>` : D.cmp && D.cmp.releases === UPD_ALL ? `<a class="s" href="${esc(UPD_ALL)}" target="_blank" rel="noopener noreferrer">${esc(W.page)}</a>` : ''}</div>`
      + `${body}${ph}${D.err ? `<div class="ustop" data-st="color:var(--red)">${esc(W.fail + D.err)}</div>` : ''}`
      + `<div class="uact">${opt}<button class="s" data-upd="close">${D.phase === 'done' ? '完成' : esc(W.close)}</button>${can && D.phase !== 'done' ? `<button class="s g" data-r40updgo${D.busy ? ' disabled' : ''}>${esc(W[way(D.own)])}</button>` : ''}</div></div></div>`;
  }
  function paint() {
    const box = document.getElementById('over'); if (!box || !ST.D) return;
    if (!box.querySelector('[data-r40upd]') && box.innerHTML && !box.querySelector('.updlg')) return; // 別的窗(本人驗證)蓋在上面時先不畫
    const h = html(); if (!h) return;
    const f = document.activeElement && document.activeElement.matches && document.activeElement.matches('[data-r40updgo],[data-r40updbk],[data-upd]') ? (document.activeElement.hasAttribute('data-r40updgo') ? '[data-r40updgo]' : document.activeElement.hasAttribute('data-r40updbk') ? '[data-r40updbk]' : '[data-upd]') : '';
    box.innerHTML = h;
    const e = box.querySelector(f || '[data-upd]'); if (e) e.focus();
  }
  /** shell 的「升級」鈕叫的那個:換成真的 */
  function dlg() {
    if (!newer(ST.info)) return; // 沒有新版就不開(shell 只有 hasnew 時才有這顆)
    if (!ST.D || END.includes(ST.D.phase) || !ST.D.busy) ST.D = { backup: true, cmp: null, cmpErr: false, busy: false, phase: '', err: '', own: undefined };
    const D = ST.D;
    if (ST.VN) { ST.VN.seen = true; ST.VN.seenVer = ST.VN.next; }
    const box = document.getElementById('over'); if (box) box.innerHTML = ''; paint();
    if (has('owner_method_status')) ST.act({ type: 'owner_method_status' }).then((r) => { D.own = r && typeof r === 'object' ? r : null; paint(); }, () => { D.own = null; paint(); }); else D.own = null;
    if (has('update_compare')) ST.act({ type: 'update_compare' }).then((r) => { D.cmp = r && typeof r === 'object' ? r : {}; paint(); }, () => { D.cmpErr = true; paint(); }); else { D.cmpErr = true; paint(); }
  }
  async function poll(D, left) {
    if (ST.D !== D || left <= 0) return;
    try { const r = await ST.act({ type: 'update_status' }); if (r && typeof r.phase === 'string' && /^[a-z_]{1,20}$/.test(r.phase)) { D.phase = r.phase; if (r.error && /^[a-z0-9_]{1,60}$/.test(String(r.error))) D.err = String(r.error); if (END.includes(r.phase)) D.busy = false; paint(); if (!D.busy) return; } } catch (e) { /* 重啟中連不上是預期的,繼續問 */ }
    setTimeout(() => poll(D, left - 1), 2000);
  }
  async function go() {
    const D = ST.D; if (!D || D.busy || !has('update_apply') || !way(D.own)) return;
    D.busy = true; D.err = ''; D.phase = 'download'; paint();
    try { await window.r40owner.act('update_apply', { backup: D.backup === true }, '升級 AIB 到 ' + (ST.VN && ST.VN.next)); paint(); poll(D, 450); }
    catch (e) { D.busy = false; D.phase = ''; D.err = String((window.r40owner.said(e)) || (e && (e.code || (e.body && e.body.reason))) || '連不上').slice(0, 80); paint(); }
  }
  document.addEventListener('click', (e) => {
    const t = e.target.closest && e.target.closest('[data-r40updgo],[data-r40updbk]');
    if (!t) return;
    e.stopImmediatePropagation();
    if (t.hasAttribute('data-r40updbk')) { if (ST.D && !ST.D.busy) { ST.D.backup = !!t.checked; paint(); } return; }
    e.preventDefault(); if (!t.disabled) go();
  }, true);
  // 關窗(shell 的 data-upd="close" 會清 #over、整頁重畫一次):升級還在跑就留著狀態,下次打開接著畫
  document.addEventListener('click', (e) => { if (e.target.closest && e.target.closest('[data-r40upd] [data-upd="close"]') && ST.D && !ST.D.busy) ST.D = null; }, true);

  window.r40upd = {
    init(o) {
      ST.act = o.act; ST.ver = typeof o.ver === 'function' ? o.ver : null; ST.VN = o.VN || null;
      const v = ST.ver && ST.ver(); if (ST.VN) { const a = installedAt(v); if (a) ST.VN.at = a; }
      check(true); setInterval(() => { if (!document.hidden) check(false); }, 600000);
    },
    dlg, _st: ST, _newer: newer, _installedAt: installedAt, _html: html, _go: go, _apply: apply, // ws-static 在 vm 裡實跑
  };
  if (window.__r40updHook) window.__r40updHook();
})();
