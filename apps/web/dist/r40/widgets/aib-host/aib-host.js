/* AIB 主機外掛(第一方，畫面那一半;b58db 12-15)。後端 18992(取樣器 host-sampler、資料流 host.samples@1、act host_limits_* / host_clean_plan)。
   規格:pending/SPEC-host-plugin-seat-source-9ad07-1215.md B、外掛規格 v1 r2 §8;樣稿 ~/wt.noindex/host-mock-9ad07/host-bar-fullpage.html(定稿)、host-bar-mock.html(面板)。
   只走 ctx(規格 §7 狗糧):這支不碰 fetch、不讀 r40 內部、不寫瀏覽器儲存。
   - 主機列每台一格(插槽 hostbar,per host):小螢幕(直立 / 平板;r45 起):狀態燈、CPU、小曲線、空間條，放大後多顯示記憶體、溫度、誰在用(都是真的讀數);滑過出資訊卡(tip),點一下開面板。
   - 外框極光：順時鐘、平滑、羽化外散;隨負載慢慢變快變暖(約 6–8 秒跟上);連不上 = 暗灰慢轉。全部在 ctx.raf(共用、≤ 30 fps、收著就停)裡改屬性，不重建 DOM。
     prefers-reduced-motion:不轉，只留靜態淡光。
   - 面板(插槽 panel):CPU / 記憶體 / 空間 / 溫度、現在在做什麼(誰拿租約)、佔最多空間的(面板開著才有)、空間門檻(host_limits_get / set)、
     「立刻清理安全可清的…」先列(host_clean_plan 只列不刪);真的刪另一顆(送 afb95 審)還沒接上，按鈕寫明。Ez2 主機只有狀態。 */
(function () {
  'use strict';
  const S = window.__r40Slots; if (!S) return;
  const NS = 'http://www.w3.org/2000/svg';
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const num = (v) => (typeof v === 'number' && Number.isFinite(v) ? v : null);
  const mix = (a, b, t) => a + (b - a) * t;
  const KIND = { lease: '測試機', managed: '登記的主機', ez2: 'Ez2 主機' };
  const STREAM = 'host.samples@1';

  // 資料(18992 規格 r4 §8,6e6786c313):{plugin_on, stream, asof, hosts:[{name, kind lease|managed|ez2, state waiting|ok|offline|unsupported, why?, os, sampled_at, age_s, cadence_s,
  //   cpu{used_pct}, mem{total_gb, used_pct}, disk{total_gb, free_gb, used_pct}, temp{state normal|throttled|warning, speed_limit_pct?}(Mac)|{max_c}(Linux), swap{total_gb, used_gb, used_pct, high},
  //   lease{state, owner?, what?(外來字，只放 textContent), since?(RFC 3339), queue?}, low}]};沒讀到的欄位不出現(不是 0、不准當正常)。lease / swap / top_space 有給才畫(18992 274e6ea3ce,9ad07 q_892bfcf0)
  let D = null; const HIST = new Map(), SEEN = new Map();
  const list = (d) => (Array.isArray(d) ? d : d && Array.isArray(d.hosts) ? d.hosts : []).filter((h) => h && typeof h.name === 'string' && h.name);
  const find = (k) => list(D).find((h) => h.name === k) || null;
  function feed(d) {
    D = d;
    for (const h of list(d)) { // CPU 小曲線:每筆新取樣一個點，留 14 個
      const c = num(h.cpu && h.cpu.used_pct), at = h.sampled_at;
      if (c == null || SEEN.get(h.name) === at) continue;
      SEEN.set(h.name, at); const L = HIST.get(h.name) || []; L.push(c); // r45:不先填假的(Andy「要真的」),兩筆以上才畫曲線
      while (L.length > 14) L.shift(); HIST.set(h.name, L);
    }
  }
  // 狀態:off 連不上 / wait 還沒有第一筆讀數 / uns 這一版不讀(Windows)/ lowd 空間低於門檻 / busy 有人拿租約在做事或 CPU ≥ 60 / ok
  const lowOf = (h) => h.low === true || !!(h.low && typeof h.low === 'object' && h.low.below);
  const stOf = (h) => (!h || h.state === 'offline' ? 'off' : h.state === 'waiting' ? 'wait' : h.state === 'not_read' ? 'nr' : h.state === 'unsupported' ? 'uns' : lowOf(h) ? 'lowd' : (h.lease && h.lease.owner) || (num(h.cpu && h.cpu.used_pct) || 0) >= 60 ? 'busy' : 'ok');
  const DIM = { off: 1, wait: 1, uns: 1, nr: 1 }; // 沒有讀數的:暗灰、慢轉、不閃(nr = Windows 沒讀,跟 uns 同一個樣子)
  const ST_TXT = { ok: '連得到 · 閒著', busy: '連得到 · 在做事', lowd: '空間偏少', off: '連不上', wait: '等第一筆讀數', uns: '這一版還不讀', nr: '沒有讀這台' };
  // offline / unsupported 的 why 碼 → 白話(四語,R22;18992 q_5e87 / q_aeb6d436408d39ac §3,9ad07 12-15 定 owner_key 那句);不認得的碼不印出來
  const WHY4 = {
    ssh_config_owner_key: ['這台用的是你本人的鑰匙,AI 不能用，請改成專用鑰匙', 'This host uses your personal key. AI can\'t use it; switch it to a dedicated key', 'このホストはあなた個人の鍵を使っています。AI は使えないので、専用の鍵に変えてください', '이 호스트는 본인 개인 키를 씁니다. AI는 쓸 수 없으니 전용 키로 바꿔 주세요'],
    ssh_config_override_failed: ['這台的連線設定蓋掉了 AIB 的安全設定，所以先不連', 'This host\'s connection settings override AIB\'s safety settings, so AIB won\'t connect', 'このホストの接続設定が AIB の安全設定を上書きするため、接続しません', '이 호스트의 연결 설정이 AIB 안전 설정을 덮어써서 연결하지 않습니다'],
    ssh_config_proxy_command: ['這台的連線設定要先跑另一個程式(ProxyCommand),AIB 不替它跑', 'This host\'s connection settings run another program first (ProxyCommand); AIB won\'t run it', 'このホストの接続設定は先に別のプログラム(ProxyCommand)を実行します。AIB は実行しません', '이 호스트의 연결 설정은 먼저 다른 프로그램(ProxyCommand)을 실행합니다. AIB는 실행하지 않습니다'],
    ssh_config_not_read: ['讀不懂這台的連線設定', 'Couldn\'t read this host\'s connection settings', 'このホストの接続設定を読めませんでした', '이 호스트의 연결 설정을 읽지 못했습니다'],
    'host key not known': ['這台的主機指紋還沒認過，請到「主機」頁確認', 'This host\'s key hasn\'t been confirmed yet; confirm it on the Hosts page', 'このホストの鍵はまだ確認されていません。「ホスト」ページで確認してください', '이 호스트의 키를 아직 확인하지 않았습니다. 「호스트」 페이지에서 확인하세요'],
    'no answer in time': ['等不到它回應', 'No answer in time', '時間内に応答がありません', '제때 응답이 없습니다'],
    'connection ended': ['連線斷了', 'The connection ended', '接続が切れました', '연결이 끊겼습니다'],
    'ssh did not start': ['這台電腦的 ssh 沒有啟動', 'ssh didn\'t start on this computer', 'このコンピューターで ssh が起動しませんでした', '이 컴퓨터에서 ssh가 시작되지 않았습니다'],
    // r45 Windows 沒讀的碼(18992 q_c2bed9d3 state not_read + code;9ad07 q_602ff356 定字):不寫數字;win_hash_differs 用警告色，其他三個一般灰字
    win_not_allowed: ['還沒允許讀這台 Windows', 'Reading this Windows host isn\'t allowed yet', 'この Windows の読み取りはまだ許可されていません', '이 Windows의 읽기를 아직 허용하지 않았습니다'],
    win_certutil_unread: ['核對不了這台的讀取程式，所以沒讀', 'Couldn\'t check this host\'s reader program, so it wasn\'t read', 'このホストの読み取りプログラムを確認できなかったため、読んでいません', '이 호스트의 읽기 프로그램을 확인할 수 없어 읽지 않았습니다'],
    win_hash_differs: ['這台的讀取程式跟你允許的那一版不同，所以沒讀', 'This host\'s reader program differs from the build you allowed, so it wasn\'t read', 'このホストの読み取りプログラムは許可した版と違うため、読んでいません', '이 호스트의 읽기 프로그램이 허용한 버전과 달라 읽지 않았습니다'],
    win_too_old: ['這台的讀取程式太舊，要更新才讀得到', 'This host\'s reader program is too old; update it to read', 'このホストの読み取りプログラムが古すぎます。更新すると読めます', '이 호스트의 읽기 프로그램이 너무 오래되었습니다. 업데이트해야 읽을 수 있습니다'],
    not_yet_windows_verified: ['Windows 主機這一版還沒驗過，先不讀', 'Windows hosts aren\'t verified in this version yet, so they aren\'t read', 'Windows ホストはこの版ではまだ検証していないため、読みません', 'Windows 호스트는 이 버전에서 아직 검증하지 않아 읽지 않습니다'],
  };
  const LI = { 'zh-TW': 0, en: 1, ja: 2, ko: 3 };
  let LANG = 'zh-TW';
  const WINWHY = ['AIB 只執行你允許過的那一版讀取程式', 'AIB only runs the reader build you allowed', 'AIB はあなたが許可した版の読み取りプログラムだけを実行します', 'AIB는 허용한 버전의 읽기 프로그램만 실행합니다']; // 滑過時多一行：為什麼不連 / 不讀
  const winCode = (h) => (h && h.state === 'not_read' && typeof h.code === 'string' && /^win_/.test(h.code) && WHY4[h.code] ? h.code : '');
  // not_read 看 code、unsupported 看 why;不認得的碼一律「讀不到」(9ad07 q_602ff356 (2))
  const whyTxt = (h) => { if (h && (h.state === 'not_read' || h.state === 'unsupported')) { const L = WHY4[h.state === 'not_read' ? h.code : h.why]; return L ? L[LI[LANG] || 0] : w4('na'); } const w = h && h.why; if (!w) return ''; const L = WHY4[w]; if (L) return L[LI[LANG] || 0]; return h.kind === 'ez2' ? String(w) : ''; }; // Ez2 的 why 是 aibd 寫好的白話(到期日等)
  // 溫度:Mac 只有三種狀態(不寫度數):正常 / 降速 N% / 有警告;Linux 寫度數。沒有這欄或狀態不認得 = 讀不到(null),不准寫正常
  const temp = (h) => { const T = h && h.temp; if (!T || typeof T !== 'object') return null; const c = num(T.max_c), p = num(T.speed_limit_pct); if (c != null) return Math.round(c) + '°';
    return T.state === 'normal' ? w4('ok') : T.state === 'throttled' ? (p != null && p < 100 ? w4('slow', Math.round(p)) : w4('slow0')) : T.state === 'warning' ? w4('twarn') : null; };
  const tempSev = (h) => { const T = h && h.temp; if (!T || typeof T !== 'object') return ''; const c = num(T.max_c); return c != null ? (c >= 95 ? 'bad' : c >= 85 ? 'hot' : '') : T.state === 'warning' ? 'bad' : T.state === 'throttled' ? 'hot' : ''; };
  const short = (k) => k.replace(/[^\w-]/g, '').toUpperCase().slice(0, 8) || k.slice(0, 4);
  const gb = (v) => (num(v) == null ? '—' : (v >= 100 ? Math.round(v) : Math.round(v * 10) / 10) + 'G');
  const job = (h) => { if (!h) return '—'; const st = stOf(h), w = whyTxt(h); if (st === 'nr') return w; if (DIM[st]) return ST_TXT[st] + (w ? ':' + w : ''); const L = h.lease; if (L && L.owner) return L.owner + ' 在用' + (L.what ? ':' + L.what : '') + (num(L.queue) ? ` · 排隊 ${L.queue}` : ''); return L ? '閒著' + (num(L.queue) ? ` · 排隊 ${L.queue}` : '') : '—'; };

  // r44(Andy 12-17 19:5x):小卡上一眼看得出 Mac / Windows / Linux。os 是取樣器給的(host_sampler.rs:macos / linux / other;Windows 主機由 aibd 主機資料標 windows);
  //   沒有或認不得就不畫(照原本的樣子)。系統名是產品名,四語都一樣
  const OS = { macos: ['Mac', 'M11.2 3.1c.6-.8 1-1.8.9-2.8-.9 0-2 .6-2.6 1.4-.6.7-1 1.7-.9 2.7 1 .1 2-.5 2.6-1.3zM13.8 11.6c0-1.9 1.6-2.9 1.7-2.9-.9-1.4-2.4-1.6-2.9-1.6-1.2-.1-2.4.7-3 .7s-1.6-.7-2.6-.7C5.6 7.2 4.2 8 3.5 9.4c-1.5 2.6-.4 6.4 1.1 8.5.7 1 1.5 2.2 2.6 2.1 1 0 1.4-.7 2.7-.7s1.6.7 2.7.6c1.1 0 1.8-1 2.5-2.1.8-1.2 1.1-2.3 1.1-2.4 0 0-2.4-.9-2.4-3.8z'],
    windows: ['Windows', 'M2 4.6l7-1v6.8H2zm8-1.1L20 2v8.4H10zM2 11.4h7v6.8l-7-1zm8 0h10V20l-10-1.4z'],
    linux: ['Linux', 'M10 2c-2 0-3.2 1.7-3.2 4 0 1.1.2 1.8-.3 2.9C5.6 10.8 4 12.6 4 15.2c0 1 .3 1.8.8 2.4-.6.4-1.3.9-1 1.6 .4.8 2 .5 3.2.5h6c1.2 0 2.8.3 3.2-.5.3-.7-.4-1.2-1-1.6.5-.6.8-1.4.8-2.4 0-2.6-1.6-4.4-2.5-6.3-.5-1.1-.3-1.8-.3-2.9C13.2 3.7 12 2 10 2zM8.6 5.6a.7.9 0 110 1.8 .7.9 0 010-1.8zm2.8 0a.7.9 0 110 1.8 .7.9 0 010-1.8zM10 8.2l1.6.9-1.6.8-1.6-.8z'] };
  const osOf = (h) => (h && typeof h.os === 'string' && OS[h.os] ? h.os : '');

  /* ---------- 一格:會動的小螢幕(r45 沙發定稿 FINAL-hostsofa ce1c07d5、SPEC-hostbar-look b3b9f978;Andy「裡面的 CPU/溫度/狀態要真的，因為用戶可能會放大」) ----------
     直立 24 × 40、平板 56 × 40(都 × --hb-k);螢幕上只畫讀到的數字：沒讀到寫「讀不到」或不畫，不畫 0、不沿用舊的。風扇與亂數閃燈拿掉(會動的都要對應真的讀數)。
     放大分三層，照實際畫出來的寬(不是倍率):平板 < 80 / < 150 px、直立 < 34 / < 66 px。平常一張(.hs0)、滑過放大另一張(.hs1),內容變了才重畫 */
  const W4 = { // 螢幕上的字(四語,R22);主機名、席代號、工作名是外來字,只走 textContent
    na: ['讀不到', 'No data', '読めません', '읽을 수 없음'], mem: ['記憶體', 'Memory', 'メモリ', '메모리'], memS: ['記憶', 'Mem', 'メモリ', '메모리'], disk: ['空間', 'Disk', 'ディスク', '디스크'],
    temp: ['溫度', 'Temp', '温度', '온도'], ok: ['正常', 'Normal', '正常', '정상'], off: ['連不上', 'Offline', '接続できません', '연결 안 됨'], wait: ['等讀數', 'Waiting', '待機中', '대기 중'],
    uns: ['還不讀', 'Not read', '未対応', '미지원'], nr: ['還不讀', 'Not read', '未読', '읽지 않음'], ez: ['連得到', 'Online', '接続中', '연결됨'], lowd: ['空間偏少', 'Low disk', '空き不足', '공간 부족'], swap: ['記憶體吃緊', 'Memory tight', 'メモリ逼迫', '메모리 부족'],
    free: [(g) => '剩 ' + g, (g) => g + ' free', (g) => '残り ' + g, (g) => g + ' 남음'], slow: [(p) => '降速 ' + p + '%', (p) => 'Throttled ' + p + '%', (p) => p + '% に減速', (p) => p + '%로 감속'], slow0: ['降速', 'Throttled', '減速中', '감속 중'], twarn: ['有警告', 'Warning', '警告あり', '경고 있음'],
    sAgo: [(n) => n + ' 秒前', (n) => n + 's ago', (n) => n + ' 秒前', (n) => n + '초 전'], mAgo: [(n) => n + ' 分前', (n) => n + ' min ago', (n) => n + ' 分前', (n) => n + '분 전'],
    use: [(s) => s + ' 在用', (s) => s + ' using', (s) => s + ' 使用中', (s) => s + ' 사용 중'], mins: [(n) => n + ' 分', (n) => n + ' min', (n) => n + ' 分', (n) => n + '분'],
    q: [(n) => '排 ' + n, (n) => n + ' queued', (n) => '待ち ' + n, (n) => '대기 ' + n],
    up: [(t) => '開機 ' + t, (t) => 'Up ' + t, (t) => '起動 ' + t, (t) => '가동 ' + t], days: [(n) => n + ' 天', (n) => n + ' d', (n) => n + ' 日', (n) => n + '일'], hrs: [(n) => n + ' 時', (n) => n + ' h', (n) => n + ' 時間', (n) => n + '시간'],
  };
  const svg = (tag, a) => { const e = document.createElementNS(NS, tag); for (const k in a) e.setAttribute(k, a[k]); return e; };
  const w4 = (key, a) => { const L = W4[key], x = L[LI[LANG] || 0]; return typeof x === 'function' ? x(a) : x; };
  const sevOf = (v) => (v >= 95 ? 'bad' : v >= 85 ? 'hot' : 'ok'); // 未滿 85 綠、85–94 橘、95 以上紅
  const HQ = { t: 'hq0', d: 'hq1', na: 'hq2', g: 'hq3', hot: 'hq4', bad: 'hq5' }, HQV = { ok: 'hqv0', hot: 'hqv1', bad: 'hqv2' };
  const tierOf = (px, hz) => (hz ? (px < 80 ? 1 : px < 150 ? 2 : 3) : (px < 34 ? 1 : px < 66 ? 2 : 3));
  // 一張螢幕要畫的東西(純資料，不含語言;ws-static 實跑)。lease / swap / temp 是後端欄位:有給才畫
  function scrModel(h, k) {
    const st = stOf(h), M = { st, name: k };
    if (st === 'nr') M.code = winCode(h);
    if (DIM[st]) return M;
    if (h.kind === 'ez2') { M.ez = true; return M; }
    const c = num(h.cpu && h.cpu.used_pct), m = num(h.mem && h.mem.used_pct), D0 = h.disk || {}, fg = num(D0.free_gb), tg = num(D0.total_gb);
    const du = num(D0.used_pct) != null ? D0.used_pct : fg != null && tg ? 100 * (1 - fg / tg) : null;
    M.cpu = c == null ? null : Math.round(c); const L = HIST.get(k) || []; if (L.length > 1) M.line = L.slice();
    M.mem = m == null ? null : Math.round(m); M.disk = du == null ? null : Math.round(du); M.free = fg == null ? null : gb(fg); M.low = st === 'lowd';
    M.temp = temp(h); M.tsev = tempSev(h); const ls = h.lease;
    if (ls && typeof ls.owner === 'string' && ls.owner) { M.who = ls.owner.slice(0, 12); if (typeof ls.what === 'string' && ls.what) M.run = ls.what.slice(0, 60); const t0 = typeof ls.since === 'string' ? Date.parse(ls.since) : NaN; if (Number.isFinite(t0)) M.mins = Math.max(0, Math.round((Date.now() - t0) / 60000)); }
    if (ls && num(ls.queue) > 0) M.queue = Math.round(ls.queue);
    M.alert = M.low ? 'lowd' : h.swap && h.swap.high === true ? 'swap' : ''; // swap 只看後端的 high(80% 起);沒有這欄 = 沒有 swap 或沒讀
    const up = num(h.up_s); if (up != null && up >= 0) M.up = Math.floor(up); // 開機多久(18992 r45):只在最大那一層畫;沒有這欄就不畫
    const ag = num(h.age_s), cd = num(h.cadence_s); if (ag != null) M.ago = Math.round(ag); M.stale = ag != null && cd != null && cd > 0 && ag > 3 * cd; // 超過 3 輪沒更新:整台變淡、寫多久前
    return M;
  }
  const upTxt = (s) => w4('up', s >= 86400 ? w4('days', Math.floor(s / 86400)) : s >= 3600 ? w4('hrs', Math.floor(s / 3600)) : w4('mins', Math.floor(s / 60)));
  const agoTxt = (s) => (s < 120 ? w4('sAgo', s) : w4('mAgo', Math.round(s / 60)));
  // 畫一張螢幕(只在內容變了才叫):清掉重建這一張 SVG 的子元素;回傳狀態燈(使用中會閃，由 ctx.raf 改 opacity)
  function scrPaint(s, M, hz, tier, F) {
    const W = hz ? 168 : 72, kids = [], lamps = [], dead = !!DIM[M.st];
    // 類名都加 hq 前綴(頁面上 ws.css 有 .sv、chat.css 有 .st / .na / .g 之類的通用類名，會撞到;測試機實走看到空間條被撐成大方塊、字疊在一起)
    const T = (x, y, z, t, cls, end) => { const e = svg('text', { x, y, 'font-size': z, class: 'hq ' + (HQ[cls] || 'hq0'), 'text-anchor': end || 'start' }); e.textContent = t; kids.push(e); return e; };
    const bar = (x, y, w, hh, v, cls) => { kids.push(svg('rect', { class: 'hqb', x, y, width: w, height: hh, rx: hh / 2 }), svg('rect', { class: 'hqv ' + (HQV[cls] || 'hqv0'), x, y, width: Math.max(hh, w * Math.min(100, v) / 100).toFixed(1), height: hh, rx: hh / 2 })); };
    const crv = (x, y, w, hh, sw) => { const L = M.line; if (!L) return; const p = L.map((v, i) => `${(x + i * w / (L.length - 1)).toFixed(1)},${(y + hh - Math.min(100, v) / 100 * hh).toFixed(1)}`).join(' ');
      kids.push(svg('polygon', { class: 'hqa', points: `${x},${y + hh} ${p} ${x + w},${y + hh}` }), svg('polyline', { class: 'hql', points: p, 'stroke-width': sw })); };
    const lamp = (cx, cy, r) => { const e = svg('circle', { class: 'hqp', cx, cy, r }); kids.push(e); lamps.push(e); };
    const pct = (v) => (v == null ? w4('na') : v + '%'), sv = (v) => (v == null ? 'na' : v >= 85 ? sevOf(v) : 't');
    kids.push(svg('rect', { class: 'case', x: 1, y: 1, width: W - 2, height: 118, rx: hz ? 14 : 11 }), svg('rect', { class: 'scr', x: 6, y: 6, width: W - 12, height: 108, rx: hz ? 9 : 7 }));
    const mid = (t, cls) => T(W / 2, hz ? 70 : 66, hz ? (tier > 1 ? 17 : 26) : (tier > 1 ? 13 : 16), t, cls || 'd', 'middle');
    if (dead || M.ez) { mid(w4(dead ? (M.st === 'nr' && !M.code ? 'na' : M.st) : 'ez'), M.code === 'win_hash_differs' ? 'hot' : 'd'); s.replaceChildren(...kids); return lamps; }
    const rows = []; if (F.m) rows.push(['mem', M.mem, pct(M.mem)]); if (F.dk) rows.push(['disk', M.disk, M.free == null ? w4('na') : w4('free', M.free)]);
    const big = (x, y, z, end) => T(x, y, M.cpu == null ? z * 0.55 : z, pct(M.cpu), M.cpu == null ? 'na' : 't', end);
    if (hz && tier === 1) { big(15, 46, 35); lamp(148, 24, 7); crv(14, 50, 140, 26, 5); if (F.dk && M.disk != null) bar(14, 82, 140, 7, M.disk, M.low ? 'hot' : sevOf(M.disk)); }
    else if (hz && tier === 2) {
      lamp(17, 23, 5); T(28, 29, 17, 'CPU', 'd'); big(154, 30, 24, 'end'); crv(14, 36, 140, 18, 3);
      let y = 74; for (const [n, v, t] of rows) { T(14, y, 17, w4(n), 'd'); T(154, y, 17, t, sv(v), 'end'); y += 20; }
      if (F.tp && rows.length < 2) { T(14, y, 15, w4('temp'), 'd'); T(154, y, 15, M.temp || w4('na'), M.temp ? (M.tsev || 't') : 'na', 'end'); }
    } else if (hz) {
      lamp(15, 17, 3.4); T(22, 21, 11, M.name, 't');
      if (M.alert) T(156, 20, 8.5, '⚠ ' + w4(M.alert), 'hot', 'end'); else if (F.ago && M.ago != null) T(156, 20, 8, agoTxt(M.ago), 'd', 'end');
      big(13, 47, 23); T(13, 57, 7.5, 'CPU', 'd'); crv(62, 27, 93, 28, 1.6);
      let y = 69; for (const [n, v, t] of rows) { T(13, y, 9, w4(n), 'd'); if (v != null) bar(48, y - 6, 62, 5, v, n === 'disk' && M.low ? 'hot' : sevOf(v)); T(156, y, 9, t, sv(v), 'end'); y += 12; }
      if (F.tp) { T(13, y, 9, w4('temp'), 'd'); T(156, y, 9, M.temp || w4('na'), M.temp ? (M.tsev || 't') : 'na', 'end'); }
      if (F.who && M.who) { T(13, 107, 8.5, M.who + (M.run ? ' · ' + M.run : ''), 'g'); const r = [M.mins != null ? w4('mins', M.mins) : '', M.queue ? w4('q', M.queue) : ''].filter(Boolean).join(' · '); if (r) T(156, 107, 8.5, r, 'd', 'end'); }
      else if (F.who && M.queue) T(156, 107, 8.5, w4('q', M.queue), 'd', 'end');
      if (!(F.who && M.who) && M.up != null) T(13, 107, 8.5, upTxt(M.up), 'd'); // 開機多久:左下角，有人在用時讓位
    } else if (tier === 1) { big(36, 38, 25, 'middle'); crv(11, 44, 50, 26, 4); if (F.dk && M.disk != null) bar(11, 80, 50, 6, M.disk, M.low ? 'hot' : sevOf(M.disk)); lamp(36, 14, 4); }
    else if (tier === 2) {
      lamp(14, 16, 3.6); big(36, 40, 22, 'middle'); crv(11, 45, 50, 16, 2.4);
      let y = 78; for (const [n, v] of rows) { T(11, y, 12, w4(n === 'mem' ? 'memS' : 'disk'), 'd'); T(62, y, 12, n === 'mem' ? pct(v) : M.free == null ? w4('na') : M.free, sv(v), 'end'); y += 16; }
    } else {
      lamp(13, 16, 2.8); T(19, 19, 9, M.name, 't'); big(11, 39, 18); T(61, 38, 7, 'CPU', 'd', 'end'); crv(11, 42, 50, 14, 1.4);
      let y = 67; for (const [n, v, t] of rows) { T(11, y, 7.5, w4(n), 'd'); T(61, y, 7.5, t, sv(v), 'end'); if (v != null) bar(11, y + 2.5, 50, 3, v, n === 'disk' && M.low ? 'hot' : sevOf(v)); y += 15; }
      if (F.tp) { T(11, y, 7.5, w4('temp'), 'd'); T(61, y, 7.5, M.temp || w4('na'), M.temp ? (M.tsev || 't') : 'na', 'end'); }
      const last = M.alert ? ['⚠ ' + w4(M.alert), 'hot'] : F.who && M.who ? [w4('use', M.who), 'g'] : F.ago && M.ago != null ? [agoTxt(M.ago), 'd'] : M.up != null ? [upTxt(M.up), 'd'] : null; if (last) T(11, Math.min(112, y + 12), 7, last[0], last[1]);
    }
    s.replaceChildren(...kids); return lamps;
  }
  // 顏色(樣稿 auColor):負載 0–100 分成 20 段，慢慢追的時候一段換一次色，不是每一格都換
  function aurora(ld, st) {
    if (DIM[st]) return ['hsl(40 12% 40%)', 'hsl(40 10% 28%)'];
    const t = Math.round(Math.min(1, ld / 100) * 20) / 20, f = (x) => Math.round(x);
    if (st === 'lowd') return [`hsl(${f(mix(28, 18, t))} 95% 58%)`, `hsl(${f(mix(38, 28, t))} 95% 70%)`];
    return [`hsl(${f(mix(44, 26, t))} ${f(mix(78, 95, t))}% ${f(mix(56, 58, t))}%)`, `hsl(${f(mix(190, 40, t))} ${f(mix(85, 95, t))}% ${f(mix(72, 66, t))}%)`];
  }
  function mount(el, ctx) {
    const k = ctx.key, hz = ctx.style === 'h'; LANG = ctx.lang;
    // 外框的樣子設定(r40-slots.js HB_LOOK;舊外框沒有 ctx.look 就照預設):螢幕顯示哪幾項、大小與滑過倍率(算三層)、狀態燈閃不閃、標誌光效。設定改了外框會整格重掛
    const lk = ctx.look || {}, on = (n) => lk[n] !== false, F = { m: on('m'), dk: on('dk'), tp: on('tp'), who: on('who'), ago: on('ago') };
    const base = (hz ? 56 : 24) * (num(lk.size) || 100) / 100, t0 = tierOf(base, hz), t1 = tierOf(base * (num(lk.zoom) || 160) / 100, hz);
    // 極光 = 兩層各一塊轉動的漸層(光暈 .hau 模糊外散、框線 .har 只露 1.4px):每格只改 transform,交給合成器，不重畫
    const box = document.createElement('span'); box.className = 'hbx';
    const au = document.createElement('span'), ar = document.createElement('span'), ai = document.createElement('i'), ri = document.createElement('i');
    au.className = 'hau'; ar.className = 'har'; au.append(ai); ar.append(ri);
    const vb = hz ? '0 0 168 120' : '0 0 72 120', cls = hz ? 'rk' : 'rkv';
    const s0 = svg('svg', { class: cls + ' hs0', viewBox: vb, 'aria-hidden': 'true' }), s1 = t1 !== t0 ? svg('svg', { class: cls + ' hs1', viewBox: vb, 'aria-hidden': 'true' }) : null; // 兩層一樣就只畫一張
    box.append(au, ar, s0); if (s1) box.append(s1); el.append(box);
    // r45:系統標誌由外框畫在坐墊前面(照這一格的 data-os);這裡只標系統、寫進 aria
    el.setAttribute('aria-label', k);
    // 動畫狀態(樣稿 frame()):角度、速度、負載都慢慢追(負載 0.35 / 秒、速度 0.4 / 秒 ⇒ 約 6–8 秒跟上)
    const A = { ang: Math.random() * 360, ld: 0, v: 0, br: 0, bt: 0, bl: 0, lo: '', og: -1, ol: -1, st: '', c1: '', c2: '', sig: '', tx: '', stale: false, a: '', os: null, lamps: [] };
    function draw() { // 資料來了:只改變了的
      const h = find(k), st = stOf(h);
      if (A.st !== st) { A.st = st; el.dataset.s = st; el.classList.toggle('off', !!DIM[st] && lk.bad !== false); el.classList.toggle('lowd', st === 'lowd'); } // 設定關掉「連不上的變灰、坐直、掛驚嘆號」就照一般的畫
      const M = scrModel(h, k), sig = JSON.stringify(M) + LANG;
      if (sig !== A.sig) { A.sig = sig; A.lamps = scrPaint(s0, M, hz, t0, F); if (s1) A.lamps = A.lamps.concat(scrPaint(s1, M, hz, t1, F)); A.lo = ''; }
      // 底下的字(設定:不顯示 / 名稱 / CPU):外框用 data-tx 畫在坐墊下面(CSS attr(),只當文字)
      const tx = lk.txt === 'name' ? k.slice(0, 10) : lk.txt === 'cpu' ? (DIM[st] ? w4(st) : M.cpu == null ? w4('na') : M.cpu + '%') : '';
      if (A.tx !== tx) { A.tx = tx; if (tx) el.dataset.tx = tx; else delete el.dataset.tx; }
      if (A.stale !== !!M.stale) { A.stale = !!M.stale; el.classList.toggle('stale', A.stale); }
      const o = osOf(h); if (A.os !== o) { A.os = o; el.dataset.os = o || ''; }
      const lab = k + (o ? ' · ' + OS[o][0] : '') + ' · ' + ST_TXT[st]; if (A.a !== lab) { A.a = lab; el.setAttribute('aria-label', lab); }
    }
    const off1 = ctx.subscribe(STREAM, (d) => { feed(d); draw(); });
    draw();
    const still = ctx.reducedMotion;
    const paintAu = () => { const [c1, c2] = aurora(A.ld, A.st); if (c1 !== A.c1) { A.c1 = c1; box.style.setProperty('--au1', c1); } if (c2 !== A.c2) { A.c2 = c2; box.style.setProperty('--au2', c2); } };
    if (still) { box.classList.add('still'); paintAu(); }
    let acc = 0; // 極光轉得慢，20 fps 就很順;省下合成器每秒的模糊重疊
    // 收合的、分頁藏起來的:外框的 ctx.raf 不叫(真的停);減少動態:不開，只留靜態淡光(CSS 預設值)
    const off2 = still ? () => {} : ctx.raf((dt0) => {
      acc += dt0; if (acc < 0.048) return; const dt = Math.min(0.1, acc); acc = 0;
      const h = find(k), cpu = DIM[A.st] ? 0 : num(h && h.cpu && h.cpu.used_pct) || 0;
      A.ld += (cpu - A.ld) * Math.min(1, dt * 0.35);
      const vT = DIM[A.st] ? 6 : mix(22, 75, Math.min(1, A.ld / 100));
      A.v += (vT - A.v) * Math.min(1, dt * 0.4); A.ang = (A.ang + A.v * dt) % 360;
      const rot = `rotate(${A.ang.toFixed(1)}deg)`; ai.style.transform = rot; ri.style.transform = rot;
      paintAu();
      // 狀態燈:有人在用才閃(0.6 秒換一次，只改 opacity,換了才寫);關掉「會閃」就不閃
      const lo = A.st === 'busy' && lk.busy !== false ? ((A.bl = (A.bl + dt) % 1.2) < 0.6 ? '1' : '0.3') : '';
      if (lo !== A.lo) { A.lo = lo; for (const e of A.lamps) e.style.opacity = lo; }
      // 系統標誌三層光(外框畫在坐墊前):光環跟主機外框同一個角度 A.ang 轉;光暈與圖案約 4 秒呼吸一輪。
      //   測試機實走(12-17 23:07,6 台 60 秒):寫在格子上的 CSS 變數 20 fps,開比關多約 8 個百分點 ⇒ 照規格降到 10 fps,
      //   改由外框的 ctx.badge 直接改三層的 transform / opacity(各自一層合成，不重算整格的樣式)。變不到 0.01 不送;沒有系統、連不上、光效關 = 不送(CSS 照靜態)
      const fx = A.os && !DIM[A.st] && ctx.badge ? (lk.fx === 0 || lk.fx === 1 ? lk.fx : 2) : 0;
      A.bt += dt;
      if (fx && A.bt >= 0.095) {
        A.br = (A.br + A.bt / 4) % 1; A.bt = 0; const w = (1 - Math.cos(A.br * 2 * Math.PI)) / 2, g = Math.round(22 + 40 * w) / 100, l = Math.round(84 + 16 * w) / 100;
        ctx.badge(g !== A.og ? (A.og = g) : null, fx === 2 ? Math.round(A.ang) : null, l !== A.ol ? (A.ol = l) : null);
      }
    });
    return () => { off1(); off2(); };
  }
  // 滑過的資訊卡(樣稿 tipHtml)
  function tip(k) {
    const h = find(k); if (!h) return '';
    const st = stOf(h), kind = KIND[h.kind] || '';
    if (h.kind === 'ez2') return `<b>${esc(k)}</b><div>${kind} · ${h.state === 'offline' ? '連不上' : '連得到'}</div>${h.why ? `<div class="d">${esc(whyTxt(h))}</div>` : ''}<div class="d">Ez2 主機只看狀態 · 點一下看細節</div>`;
    const c = num(h.cpu && h.cpu.used_pct), m = num(h.mem && h.mem.used_pct), t = temp(h), os = osOf(h) ? ' · ' + OS[osOf(h)][0] : typeof h.os === 'string' && h.os && h.os !== 'other' ? ' · ' + h.os : '';
    return `<b>${esc(k)}</b><div>${kind ? kind : ''}${esc(os)}${kind || os ? ' · ' : ''}${ST_TXT[st]}${num(h.slow_rounds) > 0 ? '(連線慢)' : ''}</div>`
      + (DIM[st] ? (whyTxt(h) ? `<div class="${winCode(h) === 'win_hash_differs' ? 'w' : 'd'}">${esc(whyTxt(h))}</div>` : '') + (winCode(h) ? `<div class="d">${esc(WINWHY[LI[LANG] || 0])}</div>` : '') : `<div>CPU ${c == null ? '—' : Math.round(c) + '%'} · 記憶體 ${m == null ? '—' : Math.round(m) + '%'}</div><div>空間 剩 ${gb(h.disk && h.disk.free_gb)} / ${gb(h.disk && h.disk.total_gb)}${t != null ? ' · 溫度 ' + esc(t) : ''}</div>${h.lease ? `<div class="d">現在:${esc(job(h))}</div>` : ''}`)
      + '<div class="d">點一下看細節與空間設定</div>';
  }

  /* ---------- 面板 ---------- */
  // 門檻全機一份(18992 r4 §8 / 6e6786c313:host_limits_get {} 不帶主機);選項照 aibd 回的 choices
  const ON_LOW = { warn: '提醒我', no_compile: '不開新的編譯 / 測試', auto_clean: '自動清理安全可清的(還沒開放)' }; // 這一版不會刪任何東西(host_limits.rs v1 deletes nothing):不能選(b58db 12-17 r45,9ad07 A3)
  const KIND_ROW = { build_tmp: '編譯暫存', bundle: '舊的交件包' };
  const WHY = { not_wired: '這個功能還沒接上', not_permitted: '這個功能還沒接上', finger_cancel: '你按了取消，所以什麼都沒改', finger_denied: '驗證窗按了拒絕，所以什麼都沒改', finger_expired: '時間到了，所以什麼都沒改',
    limits_unchanged: '跟原本一樣，沒有改', clean_plan_busy: '已經有一個在列了，等它列完再按' };
  const why = (e) => WHY[e && e.code] || (e && e.status === 404 ? '這個功能還沒接上' : '沒有成功:' + ((e && (e.code || e.message)) || '連不上'));
  const rows = (p) => { // host_clean_plan:遠端 {rows:[{kind, name, size_gb}], skipped:[{name, why}], total_gb};本機(host:"local")是 disk-clean 的 clean_scan(形狀不同，見 r40-widgets 空間格)
    if (!p || typeof p !== 'object') return { L: [], S: [], tot: null };
    const L = (Array.isArray(p.rows) ? p.rows : []).filter((x) => x && x.name).map((x) => ({ label: (KIND_ROW[x.kind] ? KIND_ROW[x.kind] + ' · ' : '') + x.name, gb: num(x.size_gb) != null ? x.size_gb : num(x.kb) != null ? x.kb / 1048576 : null }));
    const S = (Array.isArray(p.skipped) ? p.skipped : []).filter((x) => x && x.name).map((x) => ({ label: x.name }));
    return { L, S, tot: num(p.total_gb) != null ? p.total_gb : L.reduce((a, x) => a + (num(x.gb) || 0), 0) };
  };
  function panelMount(box, ctx, close) {
    const k = ctx.key, P = { lim: null, limErr: '', plan: null, planErr: '', busy: false, msg: '' }; LANG = ctx.lang;
    box.innerHTML = `<h2><span class="hpn"></span><small class="hps"></small><button type="button" class="hpx" aria-label="關閉" title="關閉">✕</button></h2>
      <div class="hpg"><div class="g">CPU<b data-hp="cpu">—</b></div><div class="g">記憶體<b data-hp="mem">—</b></div><div class="g">空間<b data-hp="disk">—</b></div><div class="g">溫度<b data-hp="temp">—</b></div></div>
      <div class="row" data-hp="jobw"><span class="d" data-hp="jobk">現在在做</span><span data-hp="job">—</span></div>
      <div class="sec" data-hp="topw"><h3>佔最多空間的</h3><div data-hp="top"></div></div>
      <div class="sec" data-hp="limw"><h3>空間低於門檻時 <small class="d">(所有主機共用一份)</small></h3><div data-hp="lim"></div></div>
      <p class="note" data-hp="ez" hidden>Ez2 主機只看狀態</p>`;
    const q = (n) => box.querySelector(`[data-hp="${n}"]`);
    box.querySelector('.hpx').addEventListener('click', (e) => { e.stopPropagation(); close(); });
    const set = (e, t) => { if (e && e.textContent !== t) e.textContent = t; };
    let topSig = '';
    function stats() {
      const h = find(k), st = stOf(h), ez = h && h.kind === 'ez2', dim = !!DIM[st];
      set(box.querySelector('.hpn'), k); set(box.querySelector('.hps'), [KIND[h && h.kind], h && typeof h.os === 'string' && h.os ? h.os : '', '● ' + (ez ? (h.state === 'offline' ? '連不上' : '連得到') : ST_TXT[st])].filter(Boolean).join(' · '));
      box.dataset.s = st;
      q('ez').hidden = !ez; q('limw').hidden = ez || dim; box.querySelector('.hpg').hidden = ez;
      const c = num(h && h.cpu && h.cpu.used_pct), m = num(h && h.mem && h.mem.used_pct), t = temp(h);
      set(q('cpu'), dim || c == null ? '—' : Math.round(c) + '%'); set(q('mem'), dim || m == null ? '—' : Math.round(m) + '%');
      set(q('disk'), dim || !h || !h.disk || num(h.disk.free_gb) == null ? '—' : '剩 ' + gb(h.disk.free_gb)); set(q('temp'), dim || t == null ? '—' : t);
      set(q('jobk'), dim || ez ? '狀態' : '現在在做'); q('jobw').hidden = !(dim || ez || (h && h.lease)); set(q('job'), ez ? (whyTxt(h) || '—') : job(h)); // 這版資料流沒有租約欄位:沒有就不留空行
      const T = h && Array.isArray(h.top_space) ? h.top_space.filter((x) => x && x.label) : [];
      q('topw').hidden = ez || dim || !T.length;
      const sig = JSON.stringify(T); if (sig !== topSig) { topSig = sig; q('top').innerHTML = T.slice(0, 5).map((x) => `<div class="row"><span>${esc(x.label)}</span><span class="d">${gb(x.gb)}</span></div>`).join(''); }
    }
    function limDraw() {
      const L = P.lim, dis = !L || P.busy ? ' disabled' : '';
      const C = L && Array.isArray(L.choices) && L.choices.length ? L.choices.filter((v) => ON_LOW[v]) : ['warn', 'no_compile', 'auto_clean'];
      const lo = L ? L.min : 5, hi = L ? L.max : 500;
      const { L: items, S: skip, tot } = rows(P.plan);
      q('lim').innerHTML = `<div class="th">剩不到 <input type="number" min="${esc(lo)}" max="${esc(hi)}" step="1" data-hpl="gb" value="${L ? esc(L.low_free_gb) : 25}"${dis} aria-label="門檻(G)"> G 時:</div>`
        + `<div role="radiogroup" aria-label="低於門檻時">${C.map((v) => `<label class="ck"><input type="radio" name="hpl-${esc(k)}" value="${v}"${L && L.on_low === v ? ' checked' : ''}${v === 'auto_clean' ? ' disabled' : dis}> ${ON_LOW[v]}</label>`).join('')}</div>`
        + '<p class="note">不管選哪一個，低於門檻時都會提醒你;「不開新的編譯 / 測試」是再多做的事。「自動清理」還沒開放：空間低於門檻時不會自動刪任何東西。</p>'
        + (L && L.on_low === 'auto_clean' ? '<p class="note bad">現在設成「自動清理」,但它還沒開放：空間低於門檻時不會自動刪任何東西，效果跟「不開新的編譯 / 測試」一樣。</p>' : '')
        + (L && typeof L.problem === 'string' && L.problem ? `<p class="note bad">${esc(L.problem)}</p>` : '')
        + (P.limErr ? `<p class="note bad">${esc(P.limErr)}</p>` : !L ? '<p class="note">讀取中…</p>' : '')
        + `<div class="hpb"><button type="button" class="btn pri" data-hpl="plan"${P.busy ? ' disabled' : ''}>立刻清理安全可清的…</button><button type="button" class="btn" data-hpl="save"${dis}>存設定</button></div>`
        + (P.msg ? `<p class="note" role="status">${esc(P.msg)}</p>` : '')
        + (P.planErr ? `<p class="note bad">${esc(P.planErr)}</p>` : '')
        + (P.plan ? `<div class="cl"><div class="note">會刪這些(你的檔案、對話紀錄、帳號資料都不碰;正在用的跳過):</div>${items.length ? items.map((x) => `<div class="row"><span>☑ ${esc(x.label)}</span><span class="d">${gb(x.gb)}</span></div>`).join('') : '<div class="row"><span class="d">沒有可清的</span></div>'}`
          + skip.map((x) => `<div class="row"><span>☐ ${esc(x.label)}(正在用或還不能清，跳過)</span></div>`).join('')
          + `<div class="hpb"><button type="button" class="btn pri" data-hpl="clean" disabled title="這個功能還沒接上">確認清理 ${gb(tot)}</button><span class="tag">真的刪還沒接上(送審中),現在只列出</span></div></div>` : '');
    }
    q('lim').addEventListener('click', async (e) => {
      const b = e.target.closest('[data-hpl]'); if (!b || P.busy) return;
      if (b.dataset.hpl === 'save') {
        const g = Number(q('lim').querySelector('[data-hpl="gb"]').value), r = q('lim').querySelector('input[type=radio]:checked'), lo = P.lim ? P.lim.min : 5, hi = P.lim ? P.lim.max : 500;
        if (!Number.isInteger(g) || g < lo || g > hi) { P.msg = `門檻要是 ${lo} 到 ${hi} 的整數`; limDraw(); return; }
        const body = {}; if (!P.lim || g !== P.lim.low_free_gb) body.low_free_gb = g; if (r && (!P.lim || r.value !== P.lim.on_low)) body.on_low = r.value; // 只送改了的(全機一份，不帶主機)
        if (!Object.keys(body).length) { P.msg = WHY.limits_unchanged; limDraw(); return; }
        P.busy = true; P.msg = ''; limDraw();
        try { const x = await ctx.act('host_limits_set', body); if (x && x.nothing) P.msg = WHY[x.nothing] || WHY.limits_unchanged; else { P.lim = Object.assign({}, P.lim, body, x && typeof x === 'object' && num(x.low_free_gb) != null ? { low_free_gb: x.low_free_gb } : {}, x && typeof x.on_low === 'string' ? { on_low: x.on_low } : {}); P.msg = '存好了,所有主機都照這個'; } } catch (x) { P.msg = why(x); }
        P.busy = false; limDraw();
      } else if (b.dataset.hpl === 'plan') {
        P.busy = true; P.planErr = ''; P.plan = null; limDraw();
        try { P.plan = await ctx.act('host_clean_plan', { host: k }); } catch (x) { P.planErr = why(x); }
        P.busy = false; limDraw();
      }
    });
    const off = ctx.subscribe(STREAM, (d) => { feed(d); stats(); });
    stats(); limDraw();
    ctx.act('host_limits_get', {}).then((x) => { const o = x && typeof x === 'object' ? x : {}; P.lim = { low_free_gb: num(o.low_free_gb) != null ? o.low_free_gb : num(o.default) || 25, on_low: o.on_low || 'warn', min: num(o.min) || 5, max: num(o.max) || 500, choices: o.choices, problem: o.problem }; limDraw(); }, (x) => { P.limErr = why(x); limDraw(); });
    return () => off();
  }

  S.reg({
    id: 'aib-host', slot: 'hostbar', per: 'host', title: 'AIB 主機', stream: STREAM,
    permissions: { acts: ['host_limits_get', 'host_limits_set', 'host_clean_plan'], data: [STREAM] },
    hosts: (d) => list(d).map((h) => h.name),
    mount, tip, panel: { mount: panelMount },
    _t: { feed, stOf, aurora, job, hist: HIST, whyTxt, temp, tempSev, upTxt, winCode, rows, osOf, OS, scrModel, scrPaint, tierOf, sevOf, w4, setLang: (l) => { LANG = l; } }, // ws-static 在 vm 裡實跑
  });
})();
