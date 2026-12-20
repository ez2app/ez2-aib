/* BOT 串接(duet-mailbox 這個內建外掛的一格;共用核心計畫第 12 節、第 4 批，Andy 12-20「外掛打開要先能設定共用類的，設定好，下方才是 tab
   各個 tab 就是對應不同品牌的ai」、選「變灰顯示」)。畫在外掛面板那一列底下(slot "card",r40-plug.js 給格子和 ctx)。
   上方共用設定：信箱 repo、GitHub 通行碼、私人同步 repo、安全上限、附件資料夾與保留天數、排程喚醒預設;每項寫「已設好」或還缺什麼。
   下方品牌分頁(Claude Duet、Grok、Dots、Muse):綁定狀態、API 金鑰、「測一下」(五段)。共用沒設好時分頁看得到但變灰，上面寫先完成哪一項。
   只走 ctx:不 fetch、不打 /api、不寫瀏覽器儲存。動作:
     bot_connect_status {} → {store, shared:{ready, first_missing, items[{id,title,ok,required,say}]}, settings:{revision, values, fields}, tabs[{brand,title,soon,bots[]}]}
     plugin_settings_get / plugin_settings_set {id:'duet-mailbox', expected_revision, patch}(只送改了的格)
     bot_key_set {bot, key}(要本人確認：回 202 由外框的確認窗處理);bot_key_forget {bot};bot_check {bot} → {ok, line, steps[{step,title,state,say}]}
   bot_api_set {bot, base_url, model}(第 5 批，Andy 12-20「外掛頁加兩格」):API 類 bot(Grok)的網址與模型;只改模型直接存，網址換了要本人確認(金鑰會送到那裡，回 202 由外框的確認窗處理)。
   金鑰：只在送出那一刻從輸入框讀，送完就清掉;不畫回頁面、不放進狀態、不寫進錯誤字。 */
(function () {
  'use strict';
  const C = window.__r40Card; if (!C) return;
  const ID = 'duet-mailbox';
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const KEYW = { key_set: '已存', no_key: '還沒存', key_file_too_open: '金鑰檔別人也讀得到，所以沒讀;請重存一次', key_unreadable: '存著的金鑰讀不懂，請重存一次' };
  const STORE = { keychain: '存在這台 Mac 的鑰匙圈，只有 aibd 讀得到', key_file: '存成只有你讀得到的金鑰檔' };
  const ERR = {
    bot_key_shape: '這不像 API 金鑰(只能有英數字和 - _ .),沒有存', bot_key_fields: '送出的內容不對，沒有存', bot_takes_no_key: '這家不用 API 金鑰',
    bot_unknown: '沒有這個 bot', plugin_off: '外掛關著', page_only: '只有這台 AIB 的內建頁能改這裡', key_store: '存不進去，沒有改動',
    store_unreadable: '設定檔讀不到', bot_api_shape: '網址要是 https:// 開頭，模型名稱只能有英數字和 . _ - : /,沒有存', bot_api_fields: '網址和模型都要填，沒有存', bot_api_write: '存不進去，沒有改動', bad_plugin_setting: '這個值不收', revision_conflict: '設定剛被別處改過，已重讀，請再按一次',
  };
  const FIELDS = [
    ['sync_repo', '私人同步 repo(帳號/repo 名稱)', 'text'], ['max_chars', '一封最多幾字(1000–8000)', 'number'], ['per_min', '每席每分鐘最多幾封(1–6)', 'number'],
    ['keep_days', '附件保留幾天(1–30)', 'number'], ['wake_times', '排程喚醒預設(例如 09:00,14:00)', 'text'],
  ];
  const STATE = { pass: ['✓', 'ok'], fail: ['✗', 'bad'], wait: ['…', 'wait'], not_run: ['–', 'dim'] };
  const old = (e) => /unknown_act|HTTP 404|not_wired/.test((e && e.code) || '');

  function mount(el, ctx) {
    const S = { st: null, err: '', tab: 'claude', busy: '', msg: '', check: {}, form: {}, key: {}, api: {} };
    let dead = false;
    const said = (e) => ERR[e && e.code] || ctx.said(e) || '沒有成功';
    const ready = () => !!(S.st && S.st.shared && S.st.shared.ready);

    function sharedHtml() {
      const sh = S.st.shared || {}, items = Array.isArray(sh.items) ? sh.items : [];
      let h = '<h4 class="bc-h">共用設定</h4><ul class="bc-items">';
      h += items.map((i) => {
        const [mark, cls] = i.ok ? ['已設好', 'ok'] : i.required ? ['要先完成', 'bad'] : ['還沒設', 'dim'];
        return `<li data-bcitem="${esc(i.id)}"><b>${esc(i.title)}</b><span class="bc-st ${cls}">${mark}</span><small>${esc(i.say)}</small></li>`;
      }).join('') + '</ul>';
      const v = (S.st.settings && S.st.settings.values) || {};
      h += '<div class="bc-form">' + FIELDS.map(([k, label, type]) => {
        const cur = k in S.form ? S.form[k] : v[k] == null ? '' : v[k];
        return `<label class="bc-lab">${esc(label)}<input class="bc-in" type="${type}" data-bcf="${k}" value="${esc(cur)}"${S.busy ? ' disabled' : ''}></label>`;
      }).join('') + `<button type="button" class="bc-sm" data-bc="save"${S.busy ? ' disabled' : ''}>${S.busy === 'save' ? '存檔中…' : '存共用設定'}</button></div>`;
      if (!sh.ready && sh.first_missing) h += `<p class="bc-gate" role="status">先完成「${esc(sh.first_missing.title)}」:${esc(sh.first_missing.say)}。完成後下面的分頁才能用。</p>`;
      return h;
    }

    function botHtml(b, off) {
      const dis = off || S.busy ? ' disabled' : '';
      let h = `<div class="bc-bot" data-bcbot="${esc(b.id)}"><div class="bc-line"><b>${esc(b.name)}</b><span class="bc-st ${b.wired ? 'ok' : 'dim'}">${b.wired ? '已接上' : '還沒接上(之後的批次)'}</span></div>`;
      if (b.via === 'github_mailbox') {
        const w = Number.isInteger(b.woke) ? new Date(b.woke * 1000).toLocaleString() : '還沒有';
        h += `<p class="bc-dim">綁定：上方共用設定的信箱 repo 與 GitHub 通行碼 · 上次醒來:${esc(w)} · 共送出 ${Number(b.letters_out) || 0} 封、收回 ${Number(b.replies_in) || 0} 封</p>`;
      }
      if (b.needs_key) {
        h += `<p class="bc-line">API 金鑰:<span class="bc-st ${b.key === 'key_set' ? 'ok' : 'dim'}">${esc(KEYW[b.key] || '—')}</span><small class="bc-dim">${esc(STORE[S.st.store] || '')}</small></p>`
          + `<div class="bc-two"><input class="bc-in" type="password" autocomplete="off" spellcheck="false" placeholder="貼上 API 金鑰" data-bckey="${esc(b.id)}"${dis}>`
          + `<button type="button" class="bc-sm" data-bc="key" data-bcid="${esc(b.id)}"${dis}>${S.busy === 'key:' + b.id ? '存入中…' : '存金鑰'}</button>`
          + (b.key && b.key !== 'no_key' ? `<button type="button" class="bc-link" data-bc="forget" data-bcid="${esc(b.id)}"${dis}>刪掉金鑰</button>` : '') + '</div>';
      }
      if (b.via === 'api') {
        const a = b.api || {}, f = S.api[b.id] || {};
        const val = (k) => (k in f ? f[k] : a[k] || '');
        h += `<p class="bc-line">網址與模型:<span class="bc-st ${a.base_url && a.model ? 'ok' : 'dim'}">${a.base_url && a.model ? '已設好' : '還沒設'}</span><small class="bc-dim">改網址要本人確認，因為金鑰會送到那裡</small></p>`
          + `<div class="bc-two"><label class="bc-lab">網址<input class="bc-in" type="url" spellcheck="false" placeholder="https://…/v1" data-bcapi="base_url" data-bcid="${esc(b.id)}" value="${esc(val('base_url'))}"${dis}></label>`
          + `<label class="bc-lab">模型名稱<input class="bc-in" type="text" spellcheck="false" data-bcapi="model" data-bcid="${esc(b.id)}" value="${esc(val('model'))}"${dis}></label>`
          + `<button type="button" class="bc-sm" data-bc="api" data-bcid="${esc(b.id)}"${dis}>${S.busy === 'api:' + b.id ? '存檔中…' : '存網址與模型'}</button></div>`;
      }
      h += `<button type="button" class="bc-sm" data-bc="check" data-bcid="${esc(b.id)}"${dis}>${S.busy === 'check:' + b.id ? '測試中…' : '測一下'}</button>`;
      const r = S.check[b.id];
      if (r && Array.isArray(r.steps)) {
        h += `<p class="bc-line ${r.ok ? 'ok' : 'bc-msg'}">${esc(r.line)}</p><ol class="bc-steps">` + r.steps.map((s) => {
          const [m, c] = STATE[s.state] || STATE.not_run;
          return `<li class="${c}"><span>${m}</span> ${esc(s.title)}:${esc(s.say)}</li>`;
        }).join('') + '</ol>';
      }
      return h + '</div>';
    }

    function tabsHtml() {
      const off = !ready(), T = Array.isArray(S.st.tabs) ? S.st.tabs : [];
      if (!T.some((t) => t.brand === S.tab) && T.length) S.tab = T[0].brand;
      let h = `<div class="bc-tabs${off ? ' bc-grey' : ''}" role="tablist">` + T.map((t) => `<button type="button" role="tab" data-bctab="${esc(t.brand)}" aria-selected="${t.brand === S.tab}"${off ? ' aria-disabled="true"' : ''}>${esc(t.title)}</button>`).join('') + '</div>';
      const t = T.find((x) => x.brand === S.tab);
      h += `<div class="bc-pane${off ? ' bc-grey' : ''}" role="tabpanel">`;
      if (!t) h += '<p class="bc-dim">—</p>';
      else if (t.soon) h += `<p class="bc-dim">${esc(t.title)} 還沒開放，之後接上會出現在這裡。</p>`;
      else h += t.bots.map((b) => botHtml(b, off)).join('');
      return h + '</div>';
    }

    function paint() {
      if (dead) return;
      let h = '<div class="bc">';
      if (S.err) h += `<p class="bc-bad">${esc(S.err)}</p>`;
      else if (!S.st) h += '<p class="bc-dim">讀取中…</p>';
      else h += sharedHtml() + tabsHtml();
      if (S.msg) h += `<p class="bc-msg" role="alert">${esc(S.msg)}</p>`;
      el.innerHTML = h + '</div>';
    }

    async function status() {
      try { const r = await ctx.act('bot_connect_status', {}); S.st = r && r.shared && Array.isArray(r.tabs) ? r : null; S.err = S.st ? '' : '讀不到 BOT 串接的狀態'; }
      catch (e) { S.st = null; S.err = old(e) ? '這個功能還沒接上' : said(e); }
      paint();
    }

    async function run(busy, fn) {
      if (S.busy) return;
      S.busy = busy; S.msg = ''; paint();
      try { await fn(); } catch (e) { S.msg = said(e); }
      S.busy = ''; paint();
    }

    function saveShared() {
      return run('save', async () => {
        const v = (S.st.settings && S.st.settings.values) || {}, patch = {};
        for (const [k, , type] of FIELDS) {
          if (!(k in S.form)) continue;
          const raw = String(S.form[k]).trim(), val = type === 'number' ? (raw === '' ? null : Number(raw)) : raw;
          if (val !== v[k]) patch[k] = val;
        }
        if (!Object.keys(patch).length) { S.msg = '沒有改動'; return; }
        try { await ctx.act('plugin_settings_set', { id: ID, expected_revision: S.st.settings.revision, patch }); S.form = {}; S.msg = '共用設定已存'; }
        finally { await status(); }
      });
    }

    function keySet(bot) {
      const inp = el.querySelector(`[data-bckey="${bot}"]`), key = inp ? String(inp.value || '').trim() : '';
      if (inp) inp.value = '';
      if (!key) { S.msg = '先貼上 API 金鑰'; paint(); return undefined; }
      return run('key:' + bot, async () => { await ctx.act('bot_key_set', { bot, key }); S.msg = '金鑰已存'; await status(); });
    }

    function apiSet(bot) {
      const pick = (k) => { const i = el.querySelector(`[data-bcapi="${k}"][data-bcid="${bot}"]`); return i ? String(i.value || '').trim() : ''; };
      const base_url = pick('base_url'), model = pick('model');
      if (!base_url || !model) { S.msg = '網址和模型都要填'; paint(); return undefined; }
      return run('api:' + bot, async () => { await ctx.act('bot_api_set', { bot, base_url, model }); delete S.api[bot]; S.msg = '網址與模型已存'; await status(); });
    }

    const click = (e) => {
      const b = e.target.closest && e.target.closest('[data-bc],[data-bctab]'); if (!b || b.disabled) return;
      e.preventDefault();
      if (b.hasAttribute('data-bctab')) { S.tab = b.getAttribute('data-bctab'); paint(); return; }
      const k = b.getAttribute('data-bc'), bot = b.getAttribute('data-bcid');
      if (k === 'save') saveShared();
      else if (k === 'key' && ready()) keySet(bot);
      else if (k === 'api' && ready()) apiSet(bot);
      else if (k === 'forget' && ready()) run('forget:' + bot, async () => { await ctx.act('bot_key_forget', { bot }); S.msg = '金鑰已刪掉'; await status(); });
      else if (k === 'check' && ready()) run('check:' + bot, async () => { S.check[bot] = await ctx.act('bot_check', { bot }); });
    };
    const input = (e) => {
      const t = e.target; if (!t || !t.getAttribute) return;
      if (t.getAttribute('data-bcf')) S.form[t.getAttribute('data-bcf')] = t.value;
      const k = t.getAttribute('data-bcapi'), id = t.getAttribute('data-bcid');
      if (k && id) (S.api[id] = S.api[id] || {})[k] = t.value;
    };
    el.addEventListener('click', click); el.addEventListener('input', input);
    paint(); status();
    return () => { dead = true; el.removeEventListener('click', click); el.removeEventListener('input', input); };
  }

  C.reg({
    id: ID, slot: 'card', title: 'BOT 串接',
    permissions: { acts: ['bot_connect_status', 'plugin_settings_set', 'bot_key_set', 'bot_key_forget', 'bot_check', 'bot_api_set'] },
    mount,
  });
})();
