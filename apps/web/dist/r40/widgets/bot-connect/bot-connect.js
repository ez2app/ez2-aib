/* BOT 串接(duet-mailbox 這個內建外掛的一格;共用核心計畫第 12 節、第 4 批，Andy 12-20「外掛打開要先能設定共用類的，設定好，下方才是 tab
   各個 tab 就是對應不同品牌的ai」、選「變灰顯示」)。畫在外掛面板那一列底下(slot "card",r40-plug.js 給格子和 ctx)。
   上方共用設定：信箱 repo、GitHub 通行碼、私人同步 repo、安全上限、附件資料夾與保留天數、排程喚醒預設;每項寫「已設好」或還缺什麼。
   下方品牌分頁(Claude Duet、Grok、Dots、Muse):綁定狀態、API 金鑰、「測一下」(五段)。共用沒設好時分頁看得到但變灰，上面寫先完成哪一項。
   只走 ctx:不 fetch、不打 /api、不寫瀏覽器儲存。動作:
     bot_connect_status {} → {store, shared:{ready, first_missing, items[{id,title,ok,required,say}]}, settings:{revision, values, fields}, tabs[{brand,title,soon,bots[]}]}
     plugin_settings_get / plugin_settings_set {id:'duet-mailbox', expected_revision, patch}(只送改了的格)
     bot_key_set {bot, key}(要本人確認：回 202 由外框的確認窗處理);bot_key_forget {bot};bot_check {bot} → {ok, line, steps[{step,title,state,say}]}
   bot_api_set {bot, base_url, model}(第 5 批，Andy 12-20「外掛頁加兩格」):API 類 bot(Grok)的網址與模型;只改模型直接存，網址換了要本人確認(金鑰會送到那裡，回 202 由外框的確認窗處理)。
   bot_codex_set {bot, endpoint, thread_id}(第 8 批 Dots):Codex 桌面版 App Server 的位址(只收這台電腦的 ws://127.0.0.1:埠、localhost、[::1],Mac/Linux 也可 unix:///路徑)與桌面對話編號(UUID);直接存，不送金鑰。
   用量(28):bots[].api 多 {sent_day, per_day}、bots[].codex 多 {sent, replied, waiting}、最外層 synced_at(上次同步，unix 秒);sent_day 或 sent 是 null ＝紀錄讀不到，那時不送。
   金鑰：只在送出那一刻從輸入框讀，送完就清掉;不畫回頁面、不放進狀態、不寫進錯誤字。
   第 9 批(Andy 12-20):bot 席預設的連線方式改成「本機資料夾」:預設用第二大腦外掛設定的資料夾，在裡面的 aib-bots 底下每一席一個資料夾(inbox、outbox),
   aibd 只讀寫這些，不碰第二大腦的其他檔;可以在這裡改成別的資料夾(local_folder,留空＝第二大腦的)。第二大腦沒設資料夾時，這一格變灰、寫先去設第二大腦。
   GitHub 信箱和 Email 改成備用(給連不到這台電腦的雲端 bot)。回應多一段 local = {available, source, path, why, fallbacks[{id,title}]}。
   共用設定多一格「寄件信箱」(備用 Email 送法的寄件地址;信箱 Andy 自己建，這裡只存地址、不存密碼)。
   Muse 分頁(走本機資料夾：@Muse 時 aibd 把信放進這一席的 inbox,Muse 大約每分鐘看一次、從 outbox 回到同一串):座位代號、每小時上限(預設 30)、這一小時已送幾封;
   兩格都走 plugin_settings_set。tabs[].muse = {via, via_title, seat, seat_ok, per_hour, table_per_hour, cap_now, unlimited, sent_last_hour, wired, spec_pending[], paused[]};spec_pending 是還在等 Muse 規格書的項目。
   「長時間不限制」(Andy 12-20):每個 bot 一個開關，預設關;打開後那個 bot 不受每小時上限，直到你手動關掉。存在共用設定 unlimited_bots(逗號分隔的 bot 代號)。
   開著時照樣有：同一封不送兩次、每分鐘上限、卡住提醒、bot 互相回覆的迴圈偵測(偵測到就暫停那一席，bots[].paused / muse.paused 列出，按「繼續」送 bot_resume {seat})。 */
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
    store_unreadable: '設定檔讀不到', bot_api_shape: '網址要是 https:// 開頭，模型名稱只能有英數字和 . _ - : /,沒有存', bot_api_fields: '網址和模型都要填，沒有存', bot_api_write: '存不進去，沒有改動', bot_codex_shape: '位址要是這台電腦的 ws://127.0.0.1:埠號(Mac、Linux 也可以 unix:///路徑),對話編號要是 UUID,沒有存', bot_codex_fields: '位址和對話編號都要填，沒有存', bot_codex_write: '存不進去，沒有改動', bot_not_codex: '這家不是 Codex 桌面版', bad_plugin_setting: '這個值不收', bot_resume_fields: '不是一個席位，沒有改動', bot_resume_write: '存不進去，沒有改動', revision_conflict: '設定剛被別處改過，已重讀，請再按一次',
  };
  const FIELDS = [
    ['sync_repo', '私人同步 repo(帳號/repo 名稱)', 'text'], ['max_chars', '一封最多幾字(1000–8000)', 'number'], ['per_min', '每席每分鐘最多幾封(1–6)', 'number'], ['api_per_day', 'API bot(Grok 等，用多少付多少)24 小時內最多幾封(1–1000)', 'number'],
    ['keep_days', '附件保留幾天(1–30)', 'number'], ['wake_times', '排程喚醒預設(例如 09:00,14:00)', 'text'],
    ['local_folder', '本機資料夾(留空＝用第二大腦外掛設定的資料夾)', 'text'],
    ['sender_mailbox', '寄件信箱(備用的 Email 送法用;只填地址，不填密碼)', 'email'],
  ];
  const MUSE_FIELDS = [['muse_seat', '座位代號(在 shell 開好 musebot safe 席後貼上)', 'text'], ['muse_per_hour', '每小時最多幾封(1–120)', 'number']];
  const STATE = { pass: ['✓', 'ok'], fail: ['✗', 'bad'], wait: ['…', 'wait'], not_run: ['–', 'dim'] };
  const onList = (v) => String((v && v.unlimited_bots) || '').split(',').map((w) => w.trim()).filter((w) => /^[a-z0-9]{1,32}$/.test(w));
  const old = (e) => /unknown_act|HTTP 404|not_wired/.test((e && e.code) || '');

  function mount(el, ctx) {
    const S = { st: null, err: '', tab: 'claude', busy: '', msg: '', check: {}, form: {}, key: {}, api: {}, codex: {} };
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
      if (Number.isInteger(S.st.synced_at)) h += `<p class="bc-dim">上次同步:${esc(new Date(S.st.synced_at * 1000).toLocaleString())}</p>`;
      const v = (S.st.settings && S.st.settings.values) || {};
      h += '<div class="bc-form">' + FIELDS.map(([k, label, type]) => {
        const cur = k in S.form ? S.form[k] : v[k] == null ? '' : v[k];
        const grey = k === 'local_folder' && S.st.local && S.st.local.available === false;
        return `<label class="bc-lab${grey ? ' bc-grey' : ''}">${esc(label)}<input class="bc-in" type="${type}" spellcheck="false" data-bcf="${k}" value="${esc(cur)}"${S.busy || grey ? ' disabled' : ''}></label>`
          + (grey ? '<small class="bc-dim">第二大腦還沒設資料夾：先到「第二大腦」外掛設好，這一格才能用。</small>' : '');
      }).join('') + `<button type="button" class="bc-sm" data-bc="save"${S.busy ? ' disabled' : ''}>${S.busy === 'save' ? '存檔中…' : '存共用設定'}</button></div>`;
      if (!sh.ready && sh.first_missing) h += `<p class="bc-gate" role="status">先完成「${esc(sh.first_missing.title)}」:${esc(sh.first_missing.say)}。完成後下面的分頁才能用。</p>`;
      return h;
    }

    function longRunHtml(id, on, paused, dis) {
      let h = `<label class="bc-line"><input type="checkbox" data-bc="long" data-bcid="${esc(id)}"${on ? ' checked' : ''}${dis}> 長時間不限制`
        + `<span class="bc-st ${on ? 'bad' : 'dim'}">${on ? '開著:不受每小時上限，直到你關掉' : '關著'}</span></label>`
        + '<small class="bc-dim">開著時照樣不會重複送同一封、卡住提醒照常，bot 之間互相回覆會自動暫停那一席。</small>';
      const P = Array.isArray(paused) ? paused : [];
      // the seat's own name where the page knows it (the code alone otherwise, small)
      const nm = (s) => { try { return typeof window.__seatNameOf === 'function' ? String(window.__seatNameOf(s) || '') : ''; } catch (e) { return ''; } };
      if (P.length) h += '<ul class="bc-items">' + P.map((p) => `<li><b>${esc(nm(p.seat) || p.seat)}</b>${nm(p.seat) ? ` <small class="bc-dim">${esc(p.seat)}</small>` : ''}<span class="bc-st bad">已暫停(bot 互相回覆)</span>`
        + `<button type="button" class="bc-sm" data-bc="resume" data-bcseat="${esc(p.seat)}"${dis}>${S.busy === 'resume:' + p.seat ? '處理中…' : '繼續'}</button></li>`).join('') + '</ul>';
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
        if ('sent_day' in a) h += a.sent_day == null ? '<p class="bc-bad">每日用量紀錄讀不到，為了不多花錢先不送。</p>' : `<p class="bc-dim">24 小時內已送 ${Number(a.sent_day) || 0} 封 · 每日上限 ${Number(a.per_day) || 0} 封(上方共用設定可調)</p>`;
      }
      if (b.via === 'codex_desktop') {
        const a = b.codex || {}, f = S.codex[b.id] || {}, set = a.endpoint && a.thread_id;
        const val = (k) => (k in f ? f[k] : a[k] || '');
        h += `<p class="bc-line">Codex 桌面版:<span class="bc-st ${set ? 'ok' : 'dim'}">${set ? '已設好' : '還沒設'}</span><small class="bc-dim">只收這台電腦的位址;信會排進那條桌面對話，桌面版開著、那條對話閒著才會跑</small></p>`
          + `<div class="bc-two"><label class="bc-lab">App Server 位址<input class="bc-in" type="text" spellcheck="false" placeholder="ws://127.0.0.1:…" data-bccodex="endpoint" data-bcid="${esc(b.id)}" value="${esc(val('endpoint'))}"${dis}></label>`
          + `<label class="bc-lab">桌面對話編號<input class="bc-in" type="text" spellcheck="false" placeholder="xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx" data-bccodex="thread_id" data-bcid="${esc(b.id)}" value="${esc(val('thread_id'))}"${dis}></label>`
          + `<button type="button" class="bc-sm" data-bc="codex" data-bcid="${esc(b.id)}"${dis}>${S.busy === 'codex:' + b.id ? '存檔中…' : '存位址與對話'}</button></div>`;
        if ('sent' in a) h += a.sent == null ? '<p class="bc-bad">送信紀錄讀不到，為了不重複送先不送。</p>' : `<p class="bc-dim">共送出 ${Number(a.sent) || 0} 封、收回 ${Number(a.replied) || 0} 封 · 還在等 ${Number(a.waiting) || 0} 封</p>`;
      }
      h += longRunHtml(b.id, !!b.unlimited, b.paused, dis);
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

    function museHtml(t, off) {
      const m = t.muse || {}, dis = off || S.busy ? ' disabled' : '', v = (S.st.settings && S.st.settings.values) || {};
      const L = S.st.local || {};
      let h = `<div class="bc-bot" data-bcbot="muse"><div class="bc-line"><b>${esc(t.title)}</b><span class="bc-st dim">還沒接上(等 Muse 規格書)</span></div>`;
      h += `<p class="bc-dim">送法:${esc(m.via_title || '本機資料夾')}。在共同對話 @Muse 時，aibd 把信放進本機資料夾裡這一席的 inbox(只有你讀得到),Muse 大約每分鐘看一次、從 outbox 回到同一串。不用網址、模型或金鑰。</p>`;
      if (L.available === false) h += '<p class="bc-gate" role="status">第二大腦還沒設資料夾：先到「第二大腦」外掛設好，Muse 才有地方收信。</p>';
      h += `<p class="bc-line">座位代號:<span class="bc-st ${m.seat_ok ? 'ok' : 'dim'}">${m.seat ? (m.seat_ok ? '已設好' : '格式不對') : '還沒填'}</span><small class="bc-dim">這一小時已送 ${Number(m.sent_last_hour) || 0} 封，${m.cap_now == null ? '長時間不限制開著' : `上限 ${Number(m.cap_now) || 30} 封(取這裡的設定和內建上限 ${Number(m.table_per_hour) || 60} 封中較小的)`}</small></p>`;
      h += '<div class="bc-form">' + MUSE_FIELDS.map(([k, label, type]) => {
        const cur = k in S.form ? S.form[k] : v[k] == null ? '' : v[k];
        return `<label class="bc-lab">${esc(label)}<input class="bc-in" type="${type}" spellcheck="false" data-bcf="${k}" value="${esc(cur)}"${dis}></label>`;
      }).join('') + `<button type="button" class="bc-sm" data-bc="muse"${dis}>${S.busy === 'muse' ? '存檔中…' : '存 Muse 設定'}</button></div>`;
      h += longRunHtml('musebot', !!m.unlimited, m.paused, dis);
      const p = Array.isArray(m.spec_pending) ? m.spec_pending : [];
      if (p.length) h += `<p class="bc-dim">等 Muse 規格書再接上的部分:${p.map(esc).join('、')}。</p>`;
      return h + '</div>';
    }

    function tabsHtml() {
      const off = !ready(), T = Array.isArray(S.st.tabs) ? S.st.tabs : [];
      if (!T.some((t) => t.brand === S.tab) && T.length) S.tab = T[0].brand;
      let h = `<div class="bc-tabs${off ? ' bc-grey' : ''}" role="tablist">` + T.map((t) => `<button type="button" role="tab" data-bctab="${esc(t.brand)}" aria-selected="${t.brand === S.tab}"${off ? ' aria-disabled="true"' : ''}>${esc(t.title)}</button>`).join('') + '</div>';
      const t = T.find((x) => x.brand === S.tab);
      h += `<div class="bc-pane${off ? ' bc-grey' : ''}" role="tabpanel">`;
      if (!t) h += '<p class="bc-dim">—</p>';
      else if (t.muse) h += museHtml(t, off);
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

    function saveShared(list, busy) {
      return run(busy || 'save', async () => {
        const v = (S.st.settings && S.st.settings.values) || {}, patch = {};
        for (const [k, , type] of list || FIELDS) {
          if (!(k in S.form)) continue;
          const raw = String(S.form[k]).trim(), val = type === 'number' ? (raw === '' ? null : Number(raw)) : raw;
          if (val !== v[k]) patch[k] = val;
        }
        if (!Object.keys(patch).length) { S.msg = '沒有改動'; return; }
        try { await ctx.act('plugin_settings_set', { id: ID, expected_revision: S.st.settings.revision, patch }); for (const k of Object.keys(patch)) delete S.form[k]; S.msg = busy === 'muse' ? 'Muse 設定已存' : '共用設定已存'; }
        finally { await status(); }
      });
    }

    function longRun(bot, on) {
      return run('long:' + bot, async () => {
        const v = (S.st.settings && S.st.settings.values) || {}, l = onList(v).filter((w) => w !== bot);
        if (on) l.push(bot);
        try { await ctx.act('plugin_settings_set', { id: ID, expected_revision: S.st.settings.revision, patch: { unlimited_bots: l.join(',') } }); S.msg = on ? '長時間不限制已打開' : '長時間不限制已關掉'; }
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

    function codexSet(bot) {
      const pick = (k) => { const i = el.querySelector(`[data-bccodex="${k}"][data-bcid="${bot}"]`); return i ? String(i.value || '').trim() : ''; };
      const endpoint = pick('endpoint'), thread_id = pick('thread_id');
      if (!endpoint || !thread_id) { S.msg = '位址和對話編號都要填'; paint(); return undefined; }
      return run('codex:' + bot, async () => { await ctx.act('bot_codex_set', { bot, endpoint, thread_id }); delete S.codex[bot]; S.msg = '位址與對話已存'; await status(); });
    }

    const click = (e) => {
      const b = e.target.closest && e.target.closest('[data-bc],[data-bctab]'); if (!b || b.disabled) return;
      e.preventDefault();
      if (b.hasAttribute('data-bctab')) { S.tab = b.getAttribute('data-bctab'); paint(); return; }
      const k = b.getAttribute('data-bc'), bot = b.getAttribute('data-bcid');
      if (k === 'save') saveShared(FIELDS, 'save');
      else if (k === 'muse' && ready()) saveShared(MUSE_FIELDS, 'muse');
      else if (k === 'long' && ready()) longRun(bot, !!b.checked);
      else if (k === 'resume' && ready()) { const seat = b.getAttribute('data-bcseat'); run('resume:' + seat, async () => { await ctx.act('bot_resume', { seat }); S.msg = '已繼續'; await status(); }); }
      else if (k === 'key' && ready()) keySet(bot);
      else if (k === 'api' && ready()) apiSet(bot);
      else if (k === 'codex' && ready()) codexSet(bot);
      else if (k === 'forget' && ready()) run('forget:' + bot, async () => { await ctx.act('bot_key_forget', { bot }); S.msg = '金鑰已刪掉'; await status(); });
      else if (k === 'check' && ready()) run('check:' + bot, async () => { S.check[bot] = await ctx.act('bot_check', { bot }); });
    };
    const input = (e) => {
      const t = e.target; if (!t || !t.getAttribute) return;
      if (t.getAttribute('data-bcf')) S.form[t.getAttribute('data-bcf')] = t.value;
      const k = t.getAttribute('data-bcapi'), id = t.getAttribute('data-bcid');
      if (k && id) (S.api[id] = S.api[id] || {})[k] = t.value;
      const c = t.getAttribute('data-bccodex');
      if (c && id) (S.codex[id] = S.codex[id] || {})[c] = t.value;
    };
    el.addEventListener('click', click); el.addEventListener('input', input);
    paint(); status();
    return () => { dead = true; el.removeEventListener('click', click); el.removeEventListener('input', input); };
  }

  C.reg({
    id: ID, slot: 'card', title: 'BOT 串接',
    permissions: { acts: ['bot_connect_status', 'plugin_settings_set', 'bot_key_set', 'bot_key_forget', 'bot_check', 'bot_api_set', 'bot_resume', 'bot_codex_set'] },
    mount,
  });
})();
