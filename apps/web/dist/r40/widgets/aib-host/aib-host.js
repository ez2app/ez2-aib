/* AIB 主機外掛(第一方，畫面那一半;b58db 12-15)。後端 18992(取樣器 host-sampler、資料流 host.samples@1、act host_limits_* / host_clean_plan)。
   規格:pending/SPEC-host-plugin-seat-source-9ad07-1215.md B、外掛規格 v1 r2 §8;樣稿 ~/wt.noindex/host-mock-9ad07/host-bar-fullpage.html(定稿)、host-bar-mock.html(面板)。
   只走 ctx(規格 §7 狗糧):這支不碰 fetch、不讀 r40 內部、不寫瀏覽器儲存。
   - 主機列每台一格(插槽 hostbar,per host):會動的小主機(直立 / 橫式):狀態燈、活動燈、風扇(三段轉速)、CPU 小曲線、空間條;平常不顯字，滑過出資訊卡(tip),點一下開面板。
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

  // 資料:{hosts:[…]} 或直接一個陣列;每台 name / kind / state / why / sampled_at / cpu / mem / disk / temp / lease / top_space / low
  let D = null; const HIST = new Map(), SEEN = new Map();
  const list = (d) => (Array.isArray(d) ? d : d && Array.isArray(d.hosts) ? d.hosts : []).filter((h) => h && typeof h.name === 'string' && h.name);
  const find = (k) => list(D).find((h) => h.name === k) || null;
  function feed(d) {
    D = d;
    for (const h of list(d)) { // CPU 小曲線:每筆新取樣一個點，留 14 個
      const c = num(h.cpu && h.cpu.used_pct), at = h.sampled_at;
      if (c == null || SEEN.get(h.name) === at) continue;
      SEEN.set(h.name, at); const L = HIST.get(h.name) || []; if (!L.length) for (let i = 0; i < 13; i++) L.push(c); L.push(c); while (L.length > 14) L.shift(); HIST.set(h.name, L);
    }
  }
  // 三段:off 連不上 / lowd 空間低於門檻 / busy 有人拿租約在做事或 CPU ≥ 60 / ok
  const stOf = (h) => (!h || h.state === 'offline' ? 'off' : h.low && h.low.below ? 'lowd' : (h.lease && h.lease.run) || (num(h.cpu && h.cpu.used_pct) || 0) >= 60 ? 'busy' : 'ok');
  const ST_TXT = { ok: '連得到 · 閒著', busy: '連得到 · 在做事', lowd: '空間偏少', off: '連不上' };
  const FAN = { off: 0, ok: 360 / 2.2, lowd: 360 / 1.4, busy: 360 / 0.6 }; // 度 / 秒(樣稿 spin 2.2 / 1.4 / 0.6 秒一圈)
  const short = (k) => k.replace(/[^\w-]/g, '').toUpperCase().slice(0, 8) || k.slice(0, 4);
  const gb = (v) => (num(v) == null ? '—' : (v >= 100 ? Math.round(v) : Math.round(v * 10) / 10) + 'G');
  const job = (h) => { if (!h) return '—'; if (h.state === 'offline') return '連不上' + (h.why ? ':' + h.why : ''); const L = h.lease; if (L && L.run) return (L.seat ? L.seat + ' 在用:' : '') + L.run + (num(L.queue) ? ` · 排隊 ${L.queue}` : ''); return '閒著' + (L && num(L.queue) ? ` · 排隊 ${L.queue}` : ''); };

  /* ---------- 一格 ---------- */
  const svg = (tag, a) => { const e = document.createElementNS(NS, tag); for (const k in a) e.setAttribute(k, a[k]); return e; };
  function rack(v, k) {
    const s = svg('svg', v ? { class: 'rkv', viewBox: '0 0 30 50', 'aria-hidden': 'true' } : { class: 'rk', viewBox: '0 0 120 32', 'aria-hidden': 'true' });
    const R = {};
    if (v) {
      s.append(svg('rect', { class: 'case', x: 1, y: 1, width: 28, height: 48, rx: 4 }));
      const t = svg('text', { x: 15, y: 7.6, class: 'hplate', 'text-anchor': 'middle' }); t.textContent = short(k); s.append(t);
      s.append(svg('rect', { class: 'bay', x: 4, y: 9.5, width: 17, height: 3.2, rx: 0.6 }), svg('rect', { class: 'bay', x: 4, y: 13.8, width: 17, height: 3.2, rx: 0.6 }), svg('rect', { class: 'u', x: 4, y: 19, width: 19, height: 10, rx: 1.2 }));
      R.ln = svg('polyline', { class: 'cpuln', points: '' }); s.append(R.ln);
      R.lp = svg('circle', { class: 'led p', cx: 7, cy: 33, r: 1.7 }); s.append(R.lp, svg('circle', { class: 'led', cx: 12, cy: 33, r: 1.4 }));
      s.append(svg('circle', { class: 'fanr', cx: 13, cy: 42, r: 4.6 }));
      R.sc = 0.8; R.dy = 0; R.fanAt = [13, 42, 4.6, 'M0 0l0-4M0 0l3.5 2M0 0l-3.5 2']; R.ledAt = [12, 33, 1.4];
      s.append(svg('rect', { class: 'diskbg', x: 24.6, y: 9.5, width: 2.2, height: 36, rx: 1.1 })); R.db = svg('rect', { class: 'diskbar', x: 24.6, y: 45.5, width: 2.2, height: 0, rx: 1.1 }); s.append(R.db);
      R.pt = (x, i) => `${5 + i * 1.25},${27 - x / 100 * 8}`; R.disk = (p) => { R.db.setAttribute('y', (9.5 + 36 * (1 - p)).toFixed(2)); R.db.setAttribute('height', (36 * p).toFixed(2)); };
    } else {
      s.append(svg('rect', { class: 'case', x: 1, y: 1, width: 118, height: 30, rx: 5 }), svg('rect', { class: 'u', x: 5, y: 5, width: 17, height: 18, rx: 1.5 }));
      for (const y of [6.5, 11.8, 17.1]) s.append(svg('rect', { class: 'bay', x: 6.5, y, width: 14, height: 4.2, rx: 0.7 }));
      s.append(svg('rect', { class: 'u', x: 24, y: 5, width: 40, height: 18, rx: 1.5 }));
      R.ln = svg('polyline', { class: 'cpuln', points: '' }); s.append(R.ln);
      const t = svg('text', { x: 67, y: 11, class: 'hplate' }); t.textContent = short(k); s.append(t);
      R.lp = svg('circle', { class: 'led p', cx: 69, cy: 17.5, r: 2 }); s.append(R.lp, svg('circle', { class: 'led', cx: 75, cy: 17.5, r: 1.6 }));
      s.append(svg('path', { class: 'vent', d: 'M84 7v15M87 7v15M90 7v15M93 7v15' }));
      s.append(svg('circle', { class: 'fanr', cx: 107, cy: 14.5, r: 7 }));
      R.sc = 104 / 120; R.dy = (28 - 32 * R.sc) / 2; R.fanAt = [107, 14.5, 7, 'M0 0l0-6M0 0l5.2 3M0 0l-5.2 3']; R.ledAt = [75, 17.5, 1.6];
      s.append(svg('rect', { class: 'diskbg', x: 5, y: 25.5, width: 110, height: 2.4, rx: 1.2 })); R.db = svg('rect', { class: 'diskbar', x: 5, y: 25.5, width: 0, height: 2.4, rx: 1.2 }); s.append(R.db);
      R.pt = (x, i) => `${26 + i * 2.6},${19 - x / 100 * 12}`; R.disk = (p) => R.db.setAttribute('width', (110 * p).toFixed(2));
    }
    // 會一直動的兩樣(風扇葉、活動燈)放在 SVG 上面的兩個小 span,只改 transform / opacity,交給合成器(SVG 屬性每格改會讓整格重新排版)
    const at = (x, y, r) => `left:${(2 + (x - r) * R.sc).toFixed(2)}px;top:${(2 + R.dy + (y - r) * R.sc).toFixed(2)}px;width:${(2 * r * R.sc).toFixed(2)}px;height:${(2 * r * R.sc).toFixed(2)}px`;
    const [fx, fy, fr, fd] = R.fanAt; R.fan = document.createElement('span'); R.fan.className = 'hfan'; R.fan.style.cssText = at(fx, fy, fr);
    R.fan.innerHTML = `<svg viewBox="${-fr} ${-fr} ${2 * fr} ${2 * fr}" aria-hidden="true"><path class="fanb" d="${fd}"/></svg>`;
    const [lx, ly, lr] = R.ledAt; R.la = document.createElement('span'); R.la.className = 'hled'; R.la.style.cssText = at(lx, ly, lr);
    return [s, R];
  }
  // 顏色(樣稿 auColor):負載 0–100 分成 20 段，慢慢追的時候一段換一次色，不是每一格都換
  function aurora(ld, st) {
    if (st === 'off') return ['hsl(40 12% 40%)', 'hsl(40 10% 28%)'];
    const t = Math.round(Math.min(1, ld / 100) * 20) / 20, f = (x) => Math.round(x);
    if (st === 'lowd') return [`hsl(${f(mix(28, 18, t))} 95% 58%)`, `hsl(${f(mix(38, 28, t))} 95% 70%)`];
    return [`hsl(${f(mix(44, 26, t))} ${f(mix(78, 95, t))}% ${f(mix(56, 58, t))}%)`, `hsl(${f(mix(190, 40, t))} ${f(mix(85, 95, t))}% ${f(mix(72, 66, t))}%)`];
  }
  function mount(el, ctx) {
    const k = ctx.key, v = ctx.style !== 'h';
    // 極光 = 兩層各一塊轉動的漸層(光暈 .hau 模糊外散、框線 .har 只露 1.4px):每格只改 transform,交給合成器，不重畫
    const box = document.createElement('span'); box.className = 'hbx';
    const au = document.createElement('span'), ar = document.createElement('span'), ai = document.createElement('i'), ri = document.createElement('i');
    au.className = 'hau'; ar.className = 'har'; au.append(ai); ar.append(ri);
    const [s, R] = rack(v, k); box.append(au, ar, s, R.fan, R.la); el.append(box);
    el.setAttribute('aria-label', k);
    // 動畫狀態(樣稿 frame()):角度、速度、負載都慢慢追(負載 0.35 / 秒、速度 0.4 / 秒 ⇒ 約 6–8 秒跟上)
    const A = { ang: Math.random() * 360, ld: 0, v: 0, fan: 0, led: 0, st: '', c1: '', c2: '', pts: '', dp: -1, a: '' };
    function draw() { // 資料來了:只改變了的屬性
      const h = find(k), st = stOf(h);
      if (A.st !== st) { A.st = st; el.dataset.s = st; el.classList.toggle('off', st === 'off'); el.classList.toggle('lowd', st === 'lowd'); }
      const L = HIST.get(k) || [], pts = L.map(R.pt).join(' ');
      if (pts !== A.pts) { A.pts = pts; R.ln.setAttribute('points', pts); }
      const fr = h && h.disk && num(h.disk.free_gb) != null && num(h.disk.total_gb) ? Math.min(1, h.disk.free_gb / h.disk.total_gb) : 0;
      if (Math.abs(fr - A.dp) > 0.002) { A.dp = fr; R.disk(fr); }
      const lab = k + ' · ' + ST_TXT[st]; if (A.a !== lab) { A.a = lab; el.setAttribute('aria-label', lab); }
    }
    const off1 = ctx.subscribe(STREAM, (d) => { feed(d); draw(); });
    draw();
    const still = ctx.reducedMotion;
    const paintAu = () => { const [c1, c2] = aurora(A.ld, A.st); if (c1 !== A.c1) { A.c1 = c1; box.style.setProperty('--au1', c1); } if (c2 !== A.c2) { A.c2 = c2; box.style.setProperty('--au2', c2); } };
    if (still) { box.classList.add('still'); paintAu(); }
    let acc = 0; // 極光轉得慢，20 fps 就很順;省下合成器每秒的模糊重疊
    const off2 = still ? () => {} : ctx.raf((dt0) => {
      acc += dt0; if (acc < 0.048) return; const dt = Math.min(0.1, acc); acc = 0;
      const h = find(k), cpu = A.st === 'off' ? 0 : num(h && h.cpu && h.cpu.used_pct) || 0;
      A.ld += (cpu - A.ld) * Math.min(1, dt * 0.35);
      const vT = A.st === 'off' ? 6 : mix(22, 75, Math.min(1, A.ld / 100));
      A.v += (vT - A.v) * Math.min(1, dt * 0.4); A.ang = (A.ang + A.v * dt) % 360;
      const rot = `rotate(${A.ang.toFixed(1)}deg)`; ai.style.transform = rot; ri.style.transform = rot;
      paintAu();
      const fs = FAN[A.st] || 0; if (fs) { A.fan = (A.fan + fs * dt) % 360; R.fan.style.transform = `rotate(${A.fan.toFixed(1)}deg)`; }
      A.led += dt; if (A.led > 0.16) { A.led = 0; const on = A.st !== 'off' && Math.random() < cpu / 100 + 0.1 ? '1' : '0.15'; if (R.la.style.opacity !== on) R.la.style.opacity = on; } // 活動燈照 CPU 閃
    });
    return () => { off1(); off2(); };
  }
  // 滑過的資訊卡(樣稿 tipHtml)
  function tip(k) {
    const h = find(k); if (!h) return '';
    const st = stOf(h), kind = KIND[h.kind] || '';
    if (h.kind === 'ez2') return `<b>${esc(k)}</b><div>${kind} · ${h.state === 'offline' ? '連不上' : '連得到'}</div>${h.why ? `<div class="d">${esc(h.why)}</div>` : ''}<div class="d">Ez2 主機只看狀態 · 點一下看細節</div>`;
    const c = num(h.cpu && h.cpu.used_pct), m = num(h.mem && h.mem.used_pct), t = num(h.temp && h.temp.c);
    return `<b>${esc(k)}</b><div>${kind ? kind + ' · ' : ''}${ST_TXT[st]}${h.state === 'slow' ? '(連線慢)' : ''}</div>`
      + (st === 'off' ? `<div class="d">${esc(job(h))}</div>` : `<div>CPU ${c == null ? '—' : Math.round(c) + '%'} · 記憶體 ${m == null ? '—' : Math.round(m) + '%'}</div><div>空間 剩 ${gb(h.disk && h.disk.free_gb)} / ${gb(h.disk && h.disk.total_gb)}${t != null ? ' · 溫度 ' + Math.round(t) + '°' : ''}</div><div class="d">現在:${esc(job(h))}</div>`)
      + '<div class="d">點一下看細節與空間設定</div>';
  }

  /* ---------- 面板 ---------- */
  const ON_LOW = [['warn', '提醒我'], ['auto_clean', '自動清理安全可清的'], ['no_compile', '不開新的編譯 / 測試']];
  const WHY = { not_wired: '這個功能還沒接上', not_permitted: '這個功能還沒接上', finger_cancel: '你按了取消，所以什麼都沒改', finger_denied: '驗證窗按了拒絕，所以什麼都沒改', finger_expired: '時間到了，所以什麼都沒改' };
  const why = (e) => WHY[e && e.code] || (e && e.status === 404 ? '這個功能還沒接上' : '沒有成功:' + ((e && (e.code || e.message)) || '連不上'));
  function panelMount(box, ctx, close) {
    const k = ctx.key, P = { lim: null, limErr: '', plan: null, planErr: '', busy: false, msg: '' };
    box.innerHTML = `<h2><span class="hpn"></span><small class="hps"></small><button type="button" class="hpx" aria-label="關閉" title="關閉">✕</button></h2>
      <div class="hpg"><div class="g">CPU<b data-hp="cpu">—</b></div><div class="g">記憶體<b data-hp="mem">—</b></div><div class="g">空間<b data-hp="disk">—</b></div><div class="g">溫度<b data-hp="temp">—</b></div></div>
      <div class="row"><span class="d">現在在做</span><span data-hp="job">—</span></div>
      <div class="sec" data-hp="topw"><h3>佔最多空間的</h3><div data-hp="top"></div></div>
      <div class="sec" data-hp="limw"><h3>空間低於門檻時</h3><div data-hp="lim"></div></div>
      <p class="note" data-hp="ez" hidden>Ez2 主機只看狀態</p>`;
    const q = (n) => box.querySelector(`[data-hp="${n}"]`);
    box.querySelector('.hpx').addEventListener('click', (e) => { e.stopPropagation(); close(); });
    const set = (e, t) => { if (e && e.textContent !== t) e.textContent = t; };
    let topSig = '';
    function stats() {
      const h = find(k), st = stOf(h), ez = h && h.kind === 'ez2';
      set(box.querySelector('.hpn'), k); set(box.querySelector('.hps'), [KIND[h && h.kind], '● ' + (ez ? (h.state === 'offline' ? '連不上' : '連得到') : ST_TXT[st])].filter(Boolean).join(' · '));
      box.dataset.s = st;
      q('ez').hidden = !ez; q('limw').hidden = ez || st === 'off'; box.querySelector('.hpg').hidden = ez;
      const c = num(h && h.cpu && h.cpu.used_pct), m = num(h && h.mem && h.mem.used_pct), t = num(h && h.temp && h.temp.c), off = st === 'off';
      set(q('cpu'), off || c == null ? '—' : Math.round(c) + '%'); set(q('mem'), off || m == null ? '—' : Math.round(m) + '%');
      set(q('disk'), off || !h || !h.disk || num(h.disk.free_gb) == null ? '—' : '剩 ' + gb(h.disk.free_gb)); set(q('temp'), off || t == null ? '—' : Math.round(t) + '°');
      set(q('job'), ez ? (h.why || '—') : job(h));
      const T = h && Array.isArray(h.top_space) ? h.top_space.filter((x) => x && x.label) : [];
      q('topw').hidden = ez || off || !T.length;
      const sig = JSON.stringify(T); if (sig !== topSig) { topSig = sig; q('top').innerHTML = T.slice(0, 5).map((x) => `<div class="row"><span>${esc(x.label)}</span><span class="d">${gb(x.gb)}</span></div>`).join(''); }
    }
    function limDraw() {
      const L = P.lim, dis = !L || P.busy ? ' disabled' : '';
      const plan = P.plan, items = plan ? (Array.isArray(plan) ? plan : plan.items || plan.list || []) : [];
      const sum = items.filter((x) => x && !x.skip && !x.in_use).reduce((a, x) => a + (num(x.gb) || 0), 0);
      q('lim').innerHTML = `<div class="th">剩不到 <input type="number" min="5" max="500" step="1" data-hpl="gb" value="${L ? esc(L.low_free_gb) : 25}"${dis} aria-label="門檻(G)"> G 時:</div>`
        + `<div role="radiogroup" aria-label="低於門檻時">${ON_LOW.map(([v, t]) => `<label class="ck"><input type="radio" name="hpl-${esc(k)}" value="${v}"${L && L.on_low === v ? ' checked' : ''}${dis}> ${t}</label>`).join('')}</div>`
        + (P.limErr ? `<p class="note bad">${esc(P.limErr)}</p>` : !L ? '<p class="note">讀取中…</p>' : '')
        + `<div class="hpb"><button type="button" class="btn pri" data-hpl="plan"${P.busy ? ' disabled' : ''}>立刻清理安全可清的…</button><button type="button" class="btn" data-hpl="save"${dis}>存設定</button></div>`
        + (P.msg ? `<p class="note" role="status">${esc(P.msg)}</p>` : '')
        + (P.planErr ? `<p class="note bad">${esc(P.planErr)}</p>` : '')
        + (plan ? `<div class="cl"><div class="note">會刪這些(你的檔案、對話紀錄、帳號資料都不碰;正在用的跳過):</div>${items.length ? items.map((x) => `<div class="row"><span>${x.skip || x.in_use ? '☐' : '☑'} ${esc(x.label)}${x.skip || x.in_use ? `(${esc(x.why || '正在用，跑完才可清')})` : ''}</span><span class="d">${gb(x.gb)}</span></div>`).join('') : '<div class="row"><span class="d">沒有可清的</span></div>'}`
          + `<div class="hpb"><button type="button" class="btn pri" data-hpl="clean" disabled title="這個功能還沒接上">確認清理 ${gb(sum)}</button><span class="tag">真的刪還沒接上(送審中),現在只列出</span></div></div>` : '');
    }
    q('lim').addEventListener('click', async (e) => {
      const b = e.target.closest('[data-hpl]'); if (!b || P.busy) return;
      if (b.dataset.hpl === 'save') {
        const g = Number(q('lim').querySelector('[data-hpl="gb"]').value), r = q('lim').querySelector('input[type=radio]:checked');
        if (!Number.isInteger(g) || g < 5 || g > 500) { P.msg = '門檻要是 5 到 500 的整數'; limDraw(); return; }
        P.busy = true; P.msg = ''; limDraw();
        try { const x = await ctx.act('host_limits_set', { host: k, low_free_gb: g, on_low: r ? r.value : 'warn' }); P.lim = Object.assign({}, P.lim, { low_free_gb: g, on_low: r ? r.value : 'warn' }, x && typeof x === 'object' && 'low_free_gb' in x ? x : {}); P.msg = '存好了'; } catch (x) { P.msg = why(x); }
        P.busy = false; limDraw();
      } else if (b.dataset.hpl === 'plan') {
        P.busy = true; P.planErr = ''; P.plan = null; limDraw();
        try { P.plan = await ctx.act('host_clean_plan', { host: k }); } catch (x) { P.planErr = why(x); }
        P.busy = false; limDraw();
      }
    });
    const off = ctx.subscribe(STREAM, (d) => { feed(d); stats(); });
    stats(); limDraw();
    ctx.act('host_limits_get', { host: k }).then((x) => { P.lim = x && typeof x === 'object' ? { low_free_gb: num(x.low_free_gb) || 25, on_low: x.on_low || 'warn' } : { low_free_gb: 25, on_low: 'warn' }; limDraw(); }, (x) => { P.limErr = why(x); limDraw(); });
    return () => off();
  }

  S.reg({
    id: 'aib-host', slot: 'hostbar', per: 'host', title: 'AIB 主機', stream: STREAM,
    permissions: { acts: ['host_limits_get', 'host_limits_set', 'host_clean_plan'], data: [STREAM] },
    hosts: (d) => list(d).map((h) => h.name),
    mount, tip, panel: { mount: panelMount },
    _t: { feed, stOf, aurora, job, hist: HIST }, // ws-static 在 vm 裡實跑
  });
})();
