// r40 左下「佈景」(b58db 12-15 起頭;39ac5 12-17 r45 改寫:底色、重點色、可改名的自訂;9ad07 派,Andy 同意外觀,
//   示意 pending/VIEW-theme-ground-accent-size-9ad07-1217.html a88e4b59350f3212、算色 theme-derive-9ad07-1217.js 54ce6111eb9f7200 照搬在下面)。
// - 底色:深色 / 淺色 / 奶油(護眼)#f6efda / ＋自訂。重點色:金 / 藍 / 綠 / 粉玫瑰金 #d9a3ac / ＋自訂。
// - 已選中的再點一下 = 開編輯:自訂的可改名、改色、刪;內建的只能改名(不能改色、不能刪)。
// - 存這個瀏覽器的 localStorage 'aib.r40.look' {v:2, ground, accent, names:{內建鍵: 名}, myG:[[id, 名, #rrggbb]], myA:[...]};
//   舊資料 {accent} 照讀。讀回來的色碼只收 #rrggbb,名稱一律當純文字(esc);內建名稱沒改過走四語(r40-i18n),改過照人寫的字(data-no-t)。
// - data-theme 仍只有深 / 淺(現有的 light 規則照用):深色 / 淺色 × 金 / 藍 / 綠 = 原本的 data-theme + data-accent,不蓋任何變數(值一個都不變)。
//   其他組合(奶油、自訂底色,或粉玫瑰金、自訂重點色)⇒ 照算色結果用 CSSOM 蓋在 <html> 上;奶油與自訂底色另標 data-ground,寫死顏色的幾處跟著換。
// - 外框、對話框(r40-chat-data 也載這支)、主機整頁(r40-ez)都讀同一份,一邊換了另一邊靠 storage 事件跟上。
// - 字的大小(r46,39ac5 12-18;Andy「字的大小 很重要,做回來」):小 13 / 中 15(預設)/ 大 18 / 自訂 11–22 的整數 px,存在同一份 aib.r40.look 的 fz。
//   不是 15 時:<html> 設 --fz = px ÷ 15,並插入這一頁的 r40-size-<頁>.css(tools/r40-size.mjs 產生:每條寫死的字級 / 行高乘上 --fz)。
//   是 15 就把變數和那張表都拿掉 ⇒ 預設時畫面跟沒有這個功能一樣。流程頁(flow.html)只套字的大小,不套顏色(顏色還沒進流程頁)。
(function (root) {
  'use strict';
  /* ---------- 算色(照抄 9ad07 theme-derive 54ce6111eb9f7200;外加 extras:他的函式沒涵蓋的變數) ---------- */
  const h2r = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16) / 255), r2h = (r) => '#' + r.map((v) => Math.round(Math.min(1, Math.max(0, v)) * 255).toString(16).padStart(2, '0')).join('');
  function hsl(h) { const [r, g, b] = h2r(h), M = Math.max(r, g, b), m = Math.min(r, g, b), d = M - m, l = (M + m) / 2; let H = 0; if (d) { H = M === r ? ((g - b) / d) % 6 : M === g ? (b - r) / d + 2 : (r - g) / d + 4; H = (H * 60 + 360) % 360; } return [H, d ? d / (1 - Math.abs(2 * l - 1)) : 0, l]; }
  function hex(H, S, L) { S = Math.min(1, Math.max(0, S)); L = Math.min(1, Math.max(0, L)); const c = (1 - Math.abs(2 * L - 1)) * S, x = c * (1 - Math.abs((H / 60) % 2 - 1)), m = L - c / 2, t = H < 60 ? [c, x, 0] : H < 120 ? [x, c, 0] : H < 180 ? [0, c, x] : H < 240 ? [0, x, c] : H < 300 ? [x, 0, c] : [c, 0, x]; return r2h(t.map((v) => v + m)); }
  const lum = (h) => { const f = (v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4), [r, g, b] = h2r(h).map(f); return 0.2126 * r + 0.7152 * g + 0.0722 * b; };
  const cr = (a, b) => { const x = lum(a), y = lum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
  function fit(H, S, L, bgs, min, dir) { let k = L; for (let i = 0; i < 100; i++) { const c = hex(H, S, k); if (bgs.every((b) => cr(c, b) >= min)) return c; k += dir * 0.01; if (k < 0 || k > 1) break; } return dir < 0 ? '#000000' : '#ffffff'; }
  function derive(base, g) {
    const light = g.light, B = [g.bg, g.panel, g.panel2]; const [H, S0, L0] = hsl(base), S = S0, o = {};
    if (!light) {
      let g0 = Math.max(L0, 0.45); while (g0 < 0.92 && lum(hex(H, S * 0.95, g0 - 0.05)) < 0.2) g0 += 0.01;
      const gold = fit(H, S, g0, B, 4.5, 1), L = hsl(gold)[2]; o.gold = gold; o['gold-hi'] = hex(H, S, Math.min(0.9, L + 0.06)); o['gold-lo'] = hex(H, S * 0.95, L - 0.05); o.gold2 = hex(H, S, Math.min(0.92, L + 0.14)); o.gold3 = hex(H, S * 0.8, L - 0.1);
      o.goldbg = hex(H, S * 0.45, 0.085); o['gold-cap'] = hex(H, S * 0.4, 0.06); o['gold-hov'] = hex(H, S * 0.45, 0.13); o['gold-line'] = hex(H, S * 0.45, 0.24); o['gold-soft'] = fit(H, S * 0.55, 0.7, [o['gold-cap'], o['gold-hov']], 4.5, 1); o['gold-pale'] = fit(H, S * 0.8, 0.77, [o['gold-cap'], o['gold-hov']], 4.5, 1);
      o['gold-deep'] = o.ink = o['gold-ink'] = fit(H, Math.min(S, 0.8), 0.09, [o.gold, o['gold-lo'], o['gold-hi']], 4.5, -1); o['gold-arrow'] = hex(H, S, Math.min(0.9, L + 0.04)); o['gold-tx'] = gold; return o;
    }
    let L = Math.min(L0, 0.74); while (L < 0.9 && lum(hex(H, S, L - 0.04)) < 0.2) L += 0.01; o.gold = hex(H, S, L);
    const wOk = cr('#ffffff', o.gold) >= 4.5; o.ink = o['gold-ink'] = wOk ? '#ffffff' : fit(H, Math.min(S, 0.8), 0.12, [o.gold], 4.5, -1);
    o['gold-hi'] = hex(H, S, Math.min(0.9, L + 0.08)); o['gold-lo'] = hex(H, S, L - 0.04); o['gold-deep'] = fit(H, Math.min(S, 0.9), 0.12, [o.gold, o['gold-hi'], o['gold-lo']], 4.5, -1);
    o.goldbg = hex(H, S * 0.7, 0.955); o['gold-cap'] = hex(H, S * 0.7, 0.955); o['gold-hov'] = hex(H, S * 0.75, 0.89); o['gold-line'] = hex(H, S * 0.6, 0.76);
    // 9ad07 r45 P1:重點色當字的地方(標題、選中的工具)淺底用這個深一階;選中 / 滑過的淺色底也要 ≥ 4.5
    const tx = fit(H, S * 0.85, Math.min(L0, 0.42), B.concat([o.goldbg, o['gold-cap'], o['gold-hov']]), 4.5, -1);
    o['gold-soft'] = o['gold-pale'] = fit(H, S, 0.3, [o['gold-cap'], o['gold-hov']], 4.5, -1); o.gold2 = fit(H, S, 0.2, [o['gold-hov']], 4.5, -1); o.gold3 = o['gold-lo']; o['gold-arrow'] = tx; o['gold-tx'] = tx; return o;
  }
  const GROUND = { dark: { light: false, bg: '#0c0d10', panel: '#15171c', panel2: '#1d2028', line: '#2a2e40', text: '#e9e6dc', dim: '#a09d92' }, light: { light: true, bg: '#f4f5f7', panel: '#ffffff', panel2: '#eceff4', line: '#d8dde6', text: '#1b1e24', dim: '#5a6170' } };
  function ground(base) {
    const [H, S0, L0] = hsl(base);
    if (lum(base) > 0.18) { const L = Math.max(L0, 0.86), S = Math.min(S0, 0.75), o = { light: true, bg: hex(H, S, L), panel: hex(H, S, L + (1 - L) * 0.6), panel2: hex(H, S * 0.8, L - 0.04), line: hex(H, S * 0.5, L - 0.13) }, B = [o.bg, o.panel, o.panel2]; o.text = fit(H, Math.min(S, 0.25), 0.14, B, 7, -1); o.dim = fit(H, Math.min(S, 0.18), 0.38, B, 4.5, -1); return o; }
    const L = Math.min(L0, 0.14), S = Math.min(S0, 0.6), o = { light: false, bg: hex(H, S, L), panel: hex(H, S * 0.9, L + 0.03), panel2: hex(H, S * 0.85, L + 0.065), line: hex(H, S * 0.7, L + 0.14) }, B = [o.bg, o.panel, o.panel2]; o.text = fit(H, Math.min(S, 0.2), 0.9, B, 7, 1); o.dim = fit(H, Math.min(S, 0.12), 0.62, B, 4.5, 1); return o;
  }
  // 兩色照比例混(t = b 的份量)
  const mix = (a, b, t) => { const x = h2r(a), y = h2r(b); return r2h(x.map((v, i) => v + (y[i] - v) * t)); };
  const rgba = (h, a) => { const [r, g, b] = h2r(h).map((v) => Math.round(v * 255)); return `rgba(${r},${g},${b},${a})`; };
  // 照原色的色相 / 彩度,只動明暗到每個底都 ≥ min
  const keep = (c, bgs, min, light) => { if (bgs.every((b) => cr(c, b) >= min)) return c; const [H, S, L] = hsl(c); return fit(H, S, L, bgs, min, light ? -1 : 1); };
  const SC = { dark: ['#fe707a', '#ffc1a2', '#d79700', '#ded90c', '#5cc02f', '#02f4bb', '#04bbc0', '#92ddff', '#68a5ff', '#cecafe', '#d775f4', '#feb9db'], light: ['#77001e', '#9e4500', '#523702', '#6a6705', '#1a4901', '#057558', '#034648', '#066d8e', '#013980', '#6443cc', '#600176', '#ac1377'] }; // r40-extra.css 席名 12 色
  // 9ad07 的函式沒涵蓋的(ws.css / shell.css 也在用):卡片、線 2、AI / 你的泡泡、綠 / 紅、玻璃(g1 … glow)、席名 12 色、外框頂列兩色
  function extras(g) {
    const B = [g.bg, g.panel, g.panel2], L = g.light, o = {};
    o.card = g.panel; o.line2 = mix(g.line, g.dim, 0.35); o.ai = L ? mix(g.panel2, g.bg, 0.4) : mix(g.panel2, g.text, 0.03);
    o.me = keep(mix(g.panel, '#4d8fe0', L ? 0.16 : 0.24), [], 0, L); if (cr(o.me, g.text) < 7) o.me = mix(g.panel, '#4d8fe0', L ? 0.1 : 0.16);
    o.green = keep(L ? '#18794a' : '#58c78b', B, 4.5, L); o.red = keep(L ? '#b3362d' : '#ee8078', B, 4.5, L);
    if (L) { o.g1 = g.panel; o.g2 = rgba(g.panel, 0.72); o.ed = g.line; o.ed2 = mix(g.line, g.dim, 0.55); o.hi = g.panel; o.pop = rgba(g.panel, 0.97); o.glow = `radial-gradient(900px 480px at 82% -8%,${g.panel2},transparent 70%)`; }
    else { o.g1 = 'rgba(255,255,255,.085)'; o.g2 = 'rgba(255,255,255,.028)'; o.ed = 'rgba(255,255,255,.13)'; o.ed2 = 'rgba(255,255,255,.34)'; o.hi = 'rgba(255,255,255,.16)'; o.pop = rgba(g.panel, 0.93); o.glow = `radial-gradient(900px 480px at 82% -8%,${rgba(g.line, 0.5)},transparent 70%)`; }
    SC[L ? 'light' : 'dark'].forEach((c, i) => { o['sc' + i] = keep(c, B, 4.5, L); });
    o.hd1 = L ? g.panel : mix(g.panel, g.text, 0.04); o.hd2 = L ? g.panel2 : g.bg; o.cardtx = g.text; // 外框頂列漸層、頭像卡(原本寫死 #fff / #1c1e24)
    return o;
  }
  /* ---------- 存讀 ---------- */
  const KEY = 'aib.r40.look', NMAX = 20, MYMAX = 12;
  const FZ0 = 15, FZMIN = 11, FZMAX = 22, FZS = [['13', '小', 13], ['15', '中(預設)', 15], ['18', '大', 18]];
  // 字太大 / 太小時面板上的提醒(Andy 12-18「字過大時,要跳警示,可能影嚮 xxx 外觀之類的」):門檻和會受影響的地方只寫在這一張表,
  //   面板照表畫、檢查照表比。最大到 22:量到 24 時小視窗對話框上方的 AI 名字整個不見、左下分頁字被切,所以不開到 24。每一列 = [從幾 px 起(含), 到幾 px 止(含), 會怎樣];內容來自 Windows 測試機實量(pending/WIN-walk-39ac5-1218/r46fz)。
  const FZWARN = [
    [11, 12, '字比較小,有些地方可能不容易看清楚'],
    [20, 22, '左欄要往下捲才看得到全部'],
    [20, 22, '比較長的 AI 名字會被「…」截掉'],
    [20, 22, '視窗比較小時,佈景面板也要往下捲'],
    [20, 22, '視窗比較小時,對話框上方的 AI 名字幾乎看不到'],
    [22, 22, '「AI 在做什麼」下面的代號會擠在一起'],
  ];
  const fzWarn = (v) => { const L = FZWARN.filter((x) => v >= x[0] && v <= x[1]); return L.length ? `<div class="lkfzw" role="note"><b>${v < FZ0 ? '字這麼小,可能會:' : '字這麼大,可能會影響:'}</b><ul>${L.map((x) => `<li>${x[2]}</li>`).join('')}</ul><button type="button" data-r40fzs="15">回到預設大小</button></div>` : ''; };
  const FZOK = (v) => Number.isInteger(v) && v >= FZMIN && v <= FZMAX;
  const BG = [['dark', '深色', '#0c0d10'], ['light', '淺色', '#f4f5f7'], ['paper', '奶油(護眼)', '#f6efda']];
  const BA = [['gold', '金(預設)', '#e0ab1f'], ['blue', '藍', '#4da6ff'], ['green', '綠', '#58c78b'], ['rose', '粉玫瑰金', '#d9a3ac']];
  const OKC = (v) => typeof v === 'string' && /^#[0-9a-f]{6}$/i.test(v);
  const nm = (v) => String(v == null ? '' : v).replace(/[\u0000-\u001f\u007f\u061C\u200B-\u200F\u202A-\u202E\u2066-\u2069\uFEFF]/g, '').trim().slice(0, NMAX); // 控制字、零寬、雙向控制都拿掉(跟 ws.js updPlain 同一組;afb95 L1)
  const IDOK = (v) => typeof v === 'string' && /^my[0-9a-z]{1,24}$/.test(v);
  const myList = (L) => (Array.isArray(L) ? L : []).filter((x) => Array.isArray(x) && IDOK(x[0]) && nm(x[1]) && OKC(x[2])).slice(0, MYMAX).map((x) => [x[0], nm(x[1]), x[2].toLowerCase()]);
  let MEM = null; // 瀏覽器不給存時，這一頁先記在這裡
  function read() {
    let o = {}; try { o = JSON.parse(MEM || localStorage.getItem(KEY) || '{}') || {}; } catch (e) { o = {}; }
    const myG = myList(o.myG), myA = myList(o.myA), names = {};
    if (o.names && typeof o.names === 'object') for (const [k, v] of Object.entries(o.names)) if ([...BG, ...BA].some((b) => b[0] === k) && nm(v)) names[k] = nm(v);
    const has = (L, my, v) => L.some((b) => b[0] === v) || my.some((x) => x[0] === v);
    return { accent: has(BA, myA, o.accent) ? o.accent : 'gold', ground: has(BG, myG, o.ground) ? o.ground : '', names, myG, myA, fz: FZOK(o.fz) ? o.fz : FZ0, auto: o.auto === true };
  }
  // 跟著電腦自動換深淺(預設關):開著就照電腦現在的深淺，自己選的底色留著，關掉再用
  const DK = typeof matchMedia === 'function' ? matchMedia('(prefers-color-scheme: dark)') : null;
  const eff = (L) => (L.auto && DK ? Object.assign({}, L, { ground: DK.matches ? 'dark' : 'light' }) : L);
  function save(L) { const s = String(JSON.stringify({ v: 2, ground: L.ground || undefined, accent: L.accent, names: L.names, myG: L.myG, myA: L.myA, auto: L.auto ? true : undefined, fz: L.fz !== FZ0 && FZOK(L.fz) ? L.fz : undefined })); try { localStorage.setItem(KEY, s); MEM = null; } catch (e) { MEM = s; /* 存不了:這一頁照樣換 */ } }
  const findG = (L, k) => BG.find((b) => b[0] === k) || L.myG.find((x) => x[0] === k) || null;
  const findA = (L, k) => BA.find((b) => b[0] === k) || L.myA.find((x) => x[0] === k) || BA[0];
  /* ---------- 套用 ---------- */
  // 要不要用算色:深 / 淺 × 金 / 藍 / 綠 = 原本的 CSS(一個值都不蓋);其他都算
  function plan(L, curTheme) {
    const gk = L.ground || (curTheme === 'light' ? 'light' : 'dark'), gb = findG(L, gk) || BG[0], ab = findA(L, L.accent);
    const builtinG = gk === 'dark' || gk === 'light', builtinA = ['gold', 'blue', 'green'].includes(ab[0]);
    const g = builtinG ? GROUND[gk] : ground(gb[2]), vars = {};
    if (!builtinG) { for (const k of ['bg', 'panel', 'panel2', 'line', 'text', 'dim']) vars[k] = g[k]; Object.assign(vars, extras(g)); }
    if (!builtinG || !builtinA) Object.assign(vars, derive(ab[2], g));
    return { theme: g.light ? 'light' : '', accent: builtinA && builtinG ? (ab[0] === 'gold' ? '' : ab[0]) : '', ground: builtinG ? '' : 'custom', vars, g, nx: nixie(ab[2], ab[0] === 'gold', g) };
  }
  // r46 真空管時鐘跟著色系(39ac5 12-18;Andy 選「乙」,樣張 pending/VIEW-nixie-theme-39ac5-1218.html,色碼照那份的算式):
  //   深色底 × 金(預設)= null ⇒ 什麼都不設,widgets/nixie.css 原樣(畫面一位元不變);深色底 × 其他重點色 = 深色燈管、字跟重點色;
  //   淺色 / 奶油 / 自訂淺底 = 煙燻玻璃。值寫進 --nx-*,樣式在 widgets/r40-widgets.css 的 :root[data-nx] 那幾條(照搬的 nixie.css 不手改)。
  const NXK = ['s1', 's2', 'line', 't1', 't2', 'lit', 'hi', 'glow', 'ghost', 'dot'];
  function nixie(acc, gold, g) {
    let o;
    if (!g.light) { if (gold) return null; o = { kind: 'dark', s1: mix('#15161a', acc, 0.08), s2: mix('#08090b', acc, 0.05), line: mix('#2a2c33', acc, 0.3), t1: mix('#1c1d22', acc, 0.14), t2: mix('#0b0c0f', acc, 0.06), lit: mix(acc, '#ffffff', 0.38), glow: acc, ghost: mix(acc, '#000000', 0.12), dot: mix(acc, '#ffffff', 0.2) }; }
    else o = { kind: 'smoke', s1: mix(mix('#6a625a', g.bg, 0.12), acc, 0.08), s2: mix('#4a433d', acc, 0.06), line: mix('#8a8177', acc, 0.3), t1: mix('#4d453e', acc, 0.1), t2: mix('#2f2a26', acc, 0.05), lit: gold ? '#ffc27a' : mix(acc, '#ffffff', 0.5), glow: gold ? '#ff8a1e' : acc, ghost: gold ? '#ff9a3c' : mix(acc, '#ffffff', 0.1), dot: gold ? '#ffb35c' : mix(acc, '#ffffff', 0.3) };
    o.hi = mix(o.lit, '#ffffff', 0.4); return o;
  }
  // 這一頁是哪一張字級表(只有這四頁有;其他頁只設變數)
  const DOC = (() => { const m = typeof location !== 'undefined' && /\/r40\/(shell|chat|flow|ez2)\.html$/.exec(location.pathname || ''); return m ? m[1] : ''; })();
  function size(L) {
    const h = document.documentElement, st = h.style, on = FZOK(L.fz) && L.fz !== FZ0;
    if (st && st.setProperty) { if (on) st.setProperty('--fz', String(Math.round((L.fz / FZ0) * 10000) / 10000)); else if (st.removeProperty) st.removeProperty('--fz'); }
    if (!DOC || typeof document.getElementById !== 'function') return;
    const l = document.getElementById('r40fz');
    if (on && !l) { const x = document.createElement('link'); x.id = 'r40fz'; x.rel = 'stylesheet'; x.href = 'r40-size-' + DOC + '.css'; (document.head || h).append(x); }
    else if (!on && l) l.remove();
  }
  let SET = [], T0 = null;
  function apply(L) {
    const h = document && document.documentElement; if (!h) return null;
    L = eff(L); size(L); if (DOC === 'flow') return null;
    // 沒選過底色的人:預覽或跟著電腦蓋上去之前，記下原本是深是淺;拿掉時換回來
    if (L.ground && T0 === null && !read().ground) T0 = h.dataset.theme === 'light' ? 'light' : 'dark';
    else if (!L.ground && T0 !== null) { if (T0 === 'light') h.dataset.theme = 'light'; else delete h.dataset.theme; T0 = null; }
    const P = plan(L, h.dataset.theme === 'light' ? 'light' : '');
    if (L.ground) { if (P.theme) h.dataset.theme = 'light'; else delete h.dataset.theme; }
    if (P.accent) h.dataset.accent = P.accent; else delete h.dataset.accent;
    if (P.ground) h.dataset.ground = P.ground; else delete h.dataset.ground;
    const st = h.style;
    if (st && st.setProperty) { for (const k of SET) if (!(k in P.vars)) st.removeProperty('--' + k); for (const [k, v] of Object.entries(P.vars)) st.setProperty('--' + k, v); if (P.ground || Object.keys(P.vars).length) st.colorScheme = P.theme ? 'light' : 'dark'; else st.colorScheme = ''; }
    if (st && st.setProperty) for (const k of NXK) { if (P.nx) st.setProperty('--nx-' + k, P.nx[k]); else if (st.removeProperty) st.removeProperty('--nx-' + k); }
    if (P.nx) h.dataset.nx = P.nx.kind; else delete h.dataset.nx;
    SET = Object.keys(P.vars);
    return P;
  }
  /* ---------- 面板 ---------- */
  const T = (s) => (root.r40i18n && typeof root.r40i18n.t === 'function' ? root.r40i18n.t(s) : s);
  const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  let ED = null; // {k:'g'|'a', id, hex, name, builtin}
  const label = (L, b, builtin) => (builtin && L.names[b[0]] ? `<span data-no-t>${esc(L.names[b[0]])}</span>` : builtin ? esc(b[1]) : `<span data-no-t>${esc(b[1])}</span>`);
  function row(L, k) {
    const base = k === 'g' ? BG : BA, my = k === 'g' ? L.myG : L.myA, cur = k === 'g' ? (L.ground || (document.documentElement.dataset.theme === 'light' ? 'light' : 'dark')) : L.accent;
    const b = (x, bi) => { const on = x[0] === cur; return `<button type="button" class="${on ? 'on' : ''}" aria-pressed="${on}" data-r40${k === 'g' ? 'gnd' : 'acc'}="${esc(x[0])}"><i class="lkdot" data-st="background:${x[2]}"></i>${label(L, x, bi)}</button>`; };
    return `<div class="seg">${base.map((x) => b(x, true)).join('')}${my.map((x) => b(x, false)).join('')}${my.length < MYMAX ? `<button type="button" data-r40lknew="${k}">＋ 自訂</button>` : ''}</div>`;
  }
  function editor(L) {
    if (!ED) return '';
    const bi = ED.builtin;
    return `<div class="lked" data-r40lked="${ED.k}"><label class="lkr"><span>名稱</span><input type="text" maxlength="${NMAX}" data-r40lkname value="${esc(ED.name)}"></label>`
      + (bi ? `<p class="dim">內建的只能改名稱;要別的顏色,請按「＋ 自訂」另存一個。</p>` : `<label class="lkr"><span>顏色</span><input type="color" data-r40lkcolor value="${esc(ED.hex)}"><input type="text" maxlength="7" data-r40lkhex value="${esc(ED.hex)}" aria-label="色碼"></label><p class="dim" data-r40lksay>${ED.say ? esc(ED.say) : ED.k === 'g' ? '選一個底色就好,卡片、線和字會自動配。' : '選一個顏色就好,其餘深淺自動配。'}</p>`)
      + `<div class="lkb"><button type="button" class="go sm2" data-r40lksave>存起來</button><button type="button" class="k sm2" data-r40lkcancel>取消</button>${!bi && ED.id ? '<button type="button" class="k sm2" data-r40lkdel>刪掉</button>' : ''}</div></div>`;
  }
  // 字的大小:三格 + 自訂(整數 px,11–22;打完就套,超出範圍不套、寫原因)
  function fzRow(L) {
    return `<div class="seg">${FZS.map((x) => `<button type="button" class="${L.fz === x[2] ? 'on' : ''}" aria-pressed="${L.fz === x[2]}" data-r40fzs="${x[0]}">${x[1]}</button>`).join('')}</div>` + fzOwn(L);
  }
  function fzOwn(L) {
    const own = !FZS.some((x) => x[2] === L.fz);
    return `<label class="lkfz${own ? ' on' : ''}"><span>自訂</span><input type="number" min="${FZMIN}" max="${FZMAX}" step="1" inputmode="numeric" data-r40fz value="${L.fz}" aria-label="自訂字的大小(px)"><span>px</span></label><p class="dim lkfzs" data-r40fzsay role="status">${FZSAY || ''}</p><div data-r40fzwarn>${fzWarn(L.fz)}</div>`;
  }
  let FZSAY = '';
  function body() {
    if (root.r40four) return root.r40four.theme(); // 新的畫面(r40-four.js);沒載到就照下面這樣畫
    const L = read();
    return `<h4>底色</h4>${row(L, 'g')}${ED && ED.k === 'g' ? editor(L) : ''}<h4>重點色</h4>${row(L, 'a')}${ED && ED.k === 'a' ? editor(L) : ''}<h4>字的大小</h4>${fzRow(L)}${SOON}`;
  }
  // 還沒做的(9ad07 預覽 7,Andy「佈景的完整版沒有完成」「字型也不見了」):虛線、不能按、不存值,做好的那一版再換成真的
  const SOON = '<div class="lksoon" role="group" aria-label="即將開放">' + ['雙色與方向', '律動'].map((t) => `<span class="lks" aria-disabled="true"><b>${t}</b><small>即將開放</small></span>`).join('') + '</div>';
  // 只重畫佈景這一塊
  // 哪一格開著(9ad07 12-17 r41 修):不能只比 aria-label,r40-i18n 換語系會把它換成 en / ja / ko,比不到就不重畫
  //   左下那格 #lbp 看 shell.js 的 LBC;整頁 .lbfull 沒有記哪一格,就收中文原字或四語表(r40i18n._T)裡它的譯字
  const lbIs = (p, k = 'theme', zh = '佈景') => { if (!p) return false; if (p.id === 'lbp' && typeof LBC !== 'undefined') return LBC === k; const l = p.getAttribute('aria-label'), TT = root.r40i18n && root.r40i18n._T && root.r40i18n._T[zh]; return l === zh || (Array.isArray(TT) && TT.includes(l)); }; // eslint-disable-line no-undef
  function paint() {
    for (const p of document.querySelectorAll('#lbp.up, .lbfull')) {
      if (!lbIs(p)) continue;
      const b = p.querySelector('.pb'), h = body();
      if (root.r40four && b) { root.r40four.swap(b, h); continue; }
      if (b && b.innerHTML !== h) b.innerHTML = h;
    }
  }
  // 換回剛才的:只記上一次;打開別頁或收起面板就忘掉
  let PREV = null;
  const reapply = (L) => { apply(L); if (ED && !ED.builtin) preview(); }; // 正在編自訂的顏色:換了別的設定，預覽照樣留著
  const now = () => { const p = read(); if (!p.ground) p.ground = T0 || (document.documentElement.dataset.theme === 'light' ? 'light' : 'dark'); return p; }; // 沒選過底色的，記下現在是深是淺，才換得回來
  function set(L) { PREV = now(); save(L); reapply(L); paint(); }
  const back = () => { const p = PREV; if (!p) return; PREV = null; save(p); apply(p); paint(); };
  const newId = () => 'my' + Date.now().toString(36) + Math.random().toString(36).slice(2, 6);
  function open(k, id) {
    const L = read(), base = k === 'g' ? BG : BA, my = k === 'g' ? L.myG : L.myA, b = base.find((x) => x[0] === id), m = my.find((x) => x[0] === id);
    if (b) ED = { k, id, hex: b[2], name: L.names[id] || T(b[1]), builtin: true };
    else if (m) ED = { k, id, hex: m[2], name: m[1], builtin: false };
    else { const cur = k === 'g' ? (findG(L, L.ground) || BG[0]) : findA(L, L.accent); ED = { k, id: '', hex: cur[2], name: T(k === 'g' ? '我的底色' : '我的重點色') + ' ' + (my.length + 1), builtin: false }; }
  }
  // 編輯中先套上去看(不存);取消 / 存起來再照存的套
  function preview() {
    if (!ED || ED.builtin) return; const L = read(), id = '_pv';
    if (ED.k === 'g') { L.myG = L.myG.concat([[id, 'x', ED.hex]]); L.ground = id; L.auto = false; } else { L.myA = L.myA.concat([[id, 'x', ED.hex]]); L.accent = id; }
    apply(L);
  }
  function onClick(e) {
    const t = e.target.closest && e.target.closest('[data-r40acc],[data-r40gnd],[data-r40lknew],[data-r40lksave],[data-r40lkcancel],[data-r40lkdel],[data-r40fzs]');
    if (!t) return;
    e.stopPropagation(); // shell.js 的 .lb9 .seg 只會切 .on,不會真的換
    const L = read(), d = t.dataset;
    if ('r40fzs' in d) { const v = Number(d.r40fzs); if (FZOK(v)) { L.fz = v; FZSAY = ''; set(L); } const f = document.querySelector('#lbp.up [data-r40fzs].on, .lbfull [data-r40fzs].on'); if (f) f.focus(); return; }
    if ('r40acc' in d || 'r40gnd' in d) {
      const k = 'r40gnd' in d ? 'g' : 'a', v = k === 'g' ? d.r40gnd : d.r40acc, cur = k === 'g' ? eff(L).ground || (document.documentElement.dataset.theme === 'light' ? 'light' : 'dark') : L.accent;
      if (v === cur && !ED && !(k === 'g' && L.auto)) { open(k, v); paint(); } // 已選中的再點一下 = 開編輯
      else { ED = null; if (k === 'g') { L.ground = findG(L, v) ? v : L.ground; L.auto = false; } else L.accent = findA(L, v)[0]; set(L); }
    } else if ('r40lknew' in d) { open(d.r40lknew === 'g' ? 'g' : 'a', ''); preview(); paint(); }
    else if ('r40lkcancel' in d) { ED = null; apply(L); paint(); }
    else if ('r40lkdel' in d && ED && !ED.builtin && ED.id) { const k = ED.k; if (k === 'g') { L.myG = L.myG.filter((x) => x[0] !== ED.id); if (L.ground === ED.id) L.ground = 'dark'; } else { L.myA = L.myA.filter((x) => x[0] !== ED.id); if (L.accent === ED.id) L.accent = 'gold'; } ED = null; set(L); }
    else if ('r40lksave' in d && ED) {
      const box = t.closest('[data-r40lked]'), n = nm(box && box.querySelector('[data-r40lkname]') ? box.querySelector('[data-r40lkname]').value : ED.name);
      if (!n) { ED.say = '先取一個名稱'; paint(); return; }
      if (ED.builtin) { const b = (ED.k === 'g' ? BG : BA).find((x) => x[0] === ED.id); if (b && n === T(b[1])) delete L.names[ED.id]; else L.names[ED.id] = n; }
      else { if (!OKC(ED.hex)) { ED.say = '色碼要像 #d9a3ac 這樣'; paint(); return; } const my = ED.k === 'g' ? L.myG : L.myA, id = ED.id || newId(), i = my.findIndex((x) => x[0] === id); if (i >= 0) my[i] = [id, n, ED.hex.toLowerCase()]; else my.push([id, n, ED.hex.toLowerCase()]); if (ED.k === 'g') { L.ground = id; L.auto = false; } else L.accent = id; }
      ED = null; set(L);
    }
    const p = document.querySelector('#lbp.up, .lbfull'), f = p && p.querySelector('[data-r40acc].on,[data-r40gnd].on'); if (f && !ED && !root.r40four) f.focus(); // r40-four 重畫時自己把焦點放回原本那顆
  }
  function onInput(e) {
    if (e.target && e.target.hasAttribute && e.target.hasAttribute('data-r40fz')) { fzInput(e.target); return; }
    const t = e.target; if (!ED || !t || !t.closest || !t.closest('[data-r40lked]')) return;
    if (t.hasAttribute('data-r40lkname')) { ED.name = t.value; return; }
    if (!t.hasAttribute('data-r40lkcolor') && !t.hasAttribute('data-r40lkhex')) return;
    const v = String(t.value || '').trim(); if (!OKC(v)) { ED.say = '色碼要像 #d9a3ac 這樣'; const s = t.closest('[data-r40lked]').querySelector('[data-r40lksay]'); if (s) s.textContent = T(ED.say); return; }
    ED.hex = v.toLowerCase(); const g = ED.k === 'g' ? ground(ED.hex) : null; ED.say = g && g.bg !== ED.hex ? '這個顏色直接當底,字會看不清楚,已調成接近的 ' + g.bg + '。' : '';
    preview(); const box = t.closest('[data-r40lked]'); for (const q of ['[data-r40lkcolor]', '[data-r40lkhex]']) { const x = box.querySelector(q); if (x && x !== t) x.value = ED.hex; } const s = box.querySelector('[data-r40lksay]'); if (s) s.textContent = T(ED.say || (ED.k === 'g' ? '選一個底色就好,卡片、線和字會自動配。' : '選一個顏色就好,其餘深淺自動配。'));
  }
  // 自訂字的大小:合法就存、就套(不重畫面板,游標留在框裡);不合法只寫原因、不存
  function fzInput(t, done) {
    const raw = String(t.value || '').trim(), v = Number(raw), say = t.closest && t.closest('.pb') && t.closest('.pb').querySelector('[data-r40fzsay]');
    if (!raw) return;
    if (!FZOK(v)) { if (!done) return; FZSAY = '字的大小要是 ' + FZMIN + ' 到 ' + FZMAX + ' 的整數'; if (say) say.textContent = T(FZSAY); return; }
    FZSAY = ''; if (say) say.textContent = ''; const L = read(); if (L.fz !== v) PREV = now(); L.fz = v; save(L); reapply(L);
    const p = t.closest && t.closest('.pb'); if (p) { p.__h = null; const w = p.querySelector('[data-r40fzwarn]'); if (w) w.innerHTML = fzWarn(v); for (const b of p.querySelectorAll('[data-r40fzs]')) { const on = Number(b.dataset.r40fzs) === v; b.classList.toggle('on', on); b.setAttribute('aria-pressed', String(on)); } const lb = t.closest('.lkfz'); if (lb) lb.classList.toggle('on', !FZS.some((x) => x[2] === v)); }
  }
  // 預覽中沒按取消就把佈景面板關掉(點外面 / Esc / 換格):照存的值套回去、收掉編輯(afb95 L2)。只在編輯中、點或按鍵之後看一次
  const edGone = () => { if (!ED) return; for (const p of document.querySelectorAll('#lbp.up, .lbfull')) if (lbIs(p)) return; ED = null; apply(read()); };
  const edWatch = () => { if (ED && typeof requestAnimationFrame === 'function') requestAnimationFrame(edGone); };
  apply(read());
  if (DK && DK.addEventListener) DK.addEventListener('change', () => { if (read().auto && !(ED && !ED.builtin)) { apply(read()); paint(); } });
  addEventListener('click', edWatch); addEventListener('keydown', edWatch);
  addEventListener('storage', (e) => { if (e.key === KEY) PREV = null; }); // 別的分頁換過:「換回剛才的」不再算數
  addEventListener('storage', (e) => { if (e.key === KEY) { apply(read()); paint(); } });
  addEventListener('storage', (e) => { if (e.key === KEY && ED && !ED.builtin) preview(); });
  addEventListener('click', onClick, true); // window 的 capture 比 shell.js 掛在 document 的 capture 先到
  addEventListener('input', onInput, true);
  addEventListener('change', (e) => { if (e.target && e.target.hasAttribute && e.target.hasAttribute('data-r40fz')) fzInput(e.target, true); }, true); // 打到一半(例如 18 的 1)不報錯,離開框才說
  root.r40look = { _lbIs: lbIs, _repaint: paint, body, _eff: eff, _set: set, _back: back, _prev: () => PREV, _forget: () => { PREV = null; }, _editor: editor, _soon: SOON, _read: read, _apply: apply, _plan: plan, _open: (k, id) => { open(k, id); }, _ed: () => ED, _click: onClick, _edGone: edGone, KEY, _theme: { derive, ground, GROUND, extras, cr, BG, BA, SC, nixie, NXK }, _fz: { FZ0, FZMIN, FZMAX, FZS, FZWARN, fzWarn, DOC, size, fzIn: fzInput, own: fzOwn } };
  if (root.__r40lookHook) root.__r40lookHook();
})(typeof window !== 'undefined' ? window : globalThis);
