// 共用的檢查燈(aeb5c 12-16;COUNCIL-r40-chat-next6 開工前第 6 項):「讀不到 / 還沒跑 / 跳過」六項共用一個元件，跳過不給綠。
// 外框提供，每個第一方外掛的卡(交件卡、卡住提醒…)都用它，不自己畫燈。規則(條件 A):
//   - 只有 {state:'pass', source:'ledger'} 而且(有要對的 sha 時)sha 一字不差 ⇒ 綠。其他一律不是綠。
//   - state 只認 pass / fail / not_run / skipped 四個字;'ok'、'green'、true、缺欄位、不是物件 ⇒ 讀不到。
//   - 跳過 = 沒驗，畫成灰的「跳過(沒驗)」,不是綠。
//   - sha 對不上(或任一邊不是完整的 40 / 64 位小寫十六進位)⇒「不是這一版」,不是綠;不准用前綴比。
//   - 不是收據帳本來的(作者自己填的)⇒ 加「作者自報」;作者說通過畫成「作者說通過(沒核)」,不是綠。
//   - 每顆燈都有字與符號，不只靠顏色;字用 textContent 放，不當 HTML。
//   - set() 同一個結果不碰 DOM(燈各自更新、閒置 0 重畫)。
// 給頁面:window.R40Lamp;給 node 測試:module.exports。資料的來源(帳本 v2 → 這個形狀)由核心轉，外掛不自己轉。
(function (root) {
  'use strict';
  const STATES = ['pass', 'fail', 'not_run', 'skipped'];
  const SHA = /^(?:[0-9a-f]{40}|[0-9a-f]{64})$/;
  // R22 四語。glyph 與字一起畫，色盲也分得出
  const WORDS = {
    'zh-TW': { pass: '通過', fail: '沒過', not_run: '還沒跑', skipped: '跳過(沒驗)', unread: '讀不到', stale: '不是這一版', claimed: '作者說通過(沒核)', self: '作者自報' },
    en: { pass: 'Passed', fail: 'Failed', not_run: 'Not run yet', skipped: 'Skipped (not checked)', unread: "Can't read", stale: 'Not this version', claimed: 'Author says passed (not checked)', self: "author's own word" },
    ja: { pass: '合格', fail: '不合格', not_run: '未実行', skipped: 'スキップ(未検証)', unread: '読み取れない', stale: 'この版ではない', claimed: '作成者は合格と申告(未確認)', self: '作成者の自己申告' },
    ko: { pass: '통과', fail: '실패', not_run: '아직 실행 안 됨', skipped: '건너뜀(검증 안 됨)', unread: '읽을 수 없음', stale: '이 버전 아님', claimed: '작성자가 통과라고 함(확인 안 됨)', self: '작성자 자체 보고' },
  };
  const GLYPH = { pass: '●', fail: '✕', not_run: '○', skipped: '⊘', unread: '?', stale: '◌', claimed: '◍' };
  const own = (o, k) => Object.prototype.hasOwnProperty.call(o, k);

  // 一筆原始結果 → {st, self}。st 是 pass / fail / not_run / skipped / unread / stale / claimed 之一;只有 st === 'pass' 是綠
  function judge(raw, want) {
    if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return { st: 'unread', self: false };
    const s = own(raw, 'state') ? raw.state : undefined;
    if (typeof s !== 'string' || !STATES.includes(s)) return { st: 'unread', self: false };
    const self = raw.source !== 'ledger';
    if (s === 'not_run') return { st: 'not_run', self };
    if (want && own(want, 'sha')) {
      if (typeof want.sha !== 'string' || !SHA.test(want.sha) || typeof raw.sha !== 'string' || raw.sha !== want.sha) return { st: 'stale', self };
    }
    if (s === 'pass' && self) return { st: 'claimed', self };
    return { st: s, self };
  }
  const green = (raw, want) => judge(raw, want).st === 'pass';
  const langOf = (lang) => (typeof lang === 'string' && own(WORDS, lang) ? lang : 'zh-TW');
  function say(raw, want, lang) {
    const j = judge(raw, want), W = WORDS[langOf(lang)];
    const text = W[j.st] + (j.self && j.st !== 'claimed' ? '・' + W.self : '');
    return { st: j.st, self: j.self, glyph: GLYPH[j.st], text, cls: 'r40-lamp r40-lamp-' + j.st + (j.self ? ' r40-lamp-self' : '') };
  }
  const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  function html(raw, want, lang) {
    const t = say(raw, want, lang);
    return '<span class="' + t.cls + '" data-lamp="' + t.st + '" role="img" aria-label="' + esc(t.text) + '"><i aria-hidden="true">' + t.glyph + '</i>' + esc(t.text) + '</span>';
  }
  // 原地更新一顆燈:結果沒變 ⇒ 不碰 DOM,回 false
  function set(el, raw, want, lang) {
    const t = say(raw, want, lang), key = t.cls + '|' + t.text;
    if (el.__lamp === key) return false;
    el.__lamp = key;
    el.className = t.cls;
    el.setAttribute('data-lamp', t.st);
    el.setAttribute('role', 'img');
    el.setAttribute('aria-label', t.text);
    el.textContent = t.glyph + ' ' + t.text;
    return true;
  }
  const api = Object.freeze({ STATES: Object.freeze(STATES.slice()), judge, green, say, html, set });
  if (typeof module === 'object' && module && module.exports) module.exports = api;
  else root.R40Lamp = api;
})(typeof window !== 'undefined' ? window : this);
