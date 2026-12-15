/* r40「AI 在做什麼」自訂格子的色票與預設圖示(b58db 12-16;9ad07 DESIGN-r40-ai-slots-9ad07-1216 §4 §9,Andy 01:4x / 01:5x 同意)
   給 39ac5 的 chat-room40 用;這支只算顏色、產圖示,不畫格子、不存東西(存在 aibd page_prefs ai_slots,由 39ac5 那邊接)。
   - 十色:暗 / 亮主題各一份。底色 = 這個色的半透明(透明度固定 14–20%,不讓人調);格名的字色照算出來的,兩個主題、壓在最亮與最暗的底上都 ≥ 4.5:1;
     虛線框 ≥ 3:1(非文字對比)。不只靠顏色:格名與圖示一定要有。
   - 自訂色:check('#rrggbb') 回兩個主題的底色 / 字色 / 框色與對比;字色一律自動挑到 ≥ 4.5:1,
     這個顏色在某個主題下跟底分不出來(格子看起來跟沒上色一樣)或字色被拉到幾乎全白 / 全黑(看不出是這個色)⇒ warn 寫一句,請人換色。
   - 圖示:16 個,每個有靜止與會動兩份 SVG 字串(viewBox 24,線條,顏色 = 格名字色),各 ≤ 4 KB。
     動畫用 SVG 內 <style> 的 @keyframes,不用 SMIL:CSS 的 @media (prefers-reduced-motion: reduce) 停得了 @keyframes,停不了 <animate>;
     分頁藏起來 / 系統開減少動態時,外框照設計換成靜止那一份。
     畫法照設計 §9:一律 <img src="data:image/svg+xml,…">(用 url() 轉),不准 innerHTML 塞 SVG。
   - 圖示只用 svg g path circle rect line polyline style;屬性只用 viewBox xmlns fill stroke stroke-width stroke-linecap stroke-linejoin d cx cy r x y x1 y1 x2 y2 rx points class;
     <style> 只有 class 選擇器、@keyframes、@media (prefers-reduced-motion),沒有 url() / @import(18992 清洗白名單對過再定)。 */
(function () {
  'use strict';
  /* ---------- 顏色計算(WCAG 2.x 相對亮度) ---------- */
  const HEX = /^#[0-9a-f]{6}$/i;
  const rgb = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
  const hex = (c) => '#' + c.map((v) => Math.max(0, Math.min(255, Math.round(v))).toString(16).padStart(2, '0')).join('');
  const lin = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; };
  const lum = (c) => 0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2]);
  const ratio = (a, b) => { const x = lum(a), y = lum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
  const over = (fg, a, bg) => fg.map((v, i) => v * a + bg[i] * (1 - a)); // 半透明疊在底上
  const mix = (a, b, t) => a.map((v, i) => v + (b[i] - v) * t);
  // 格子壓的底:分隔室那一塊是 panel 35% 疊在頁底上;兩頭都算,取最差的
  const THEME = {
    dark: { under: ['#0c0d10', '#15171c'], alpha: 0.18, toward: [255, 255, 255] },
    light: { under: ['#f4f5f7', '#ffffff'], alpha: 0.16, toward: [0, 0, 0] },
  };
  const MIN_TEXT = 4.5, MIN_LINE = 3, AIM = 5; // 字色往上多留一點,實際螢幕不會剛好卡線

  // 一個顏色在一個主題下的樣子:底色(rgba 字串 + 兩頭疊出來的實色)、字色、框色、對比
  function look(h, theme) {
    const T = THEME[theme], c = rgb(h), unders = T.under.map(rgb);
    const tiles = unders.map((u) => over(c, T.alpha, u));
    const worst = (col) => Math.min(...tiles.map((t) => ratio(col, t)));
    // 字色:從這個色開始往白(暗主題)/ 往黑(亮主題)推,推到兩頭都 ≥ AIM
    let k = 0, text = c;
    while (worst(text) < AIM && k < 1) { k = Math.min(1, k + 0.02); text = mix(c, T.toward, k); }
    // 框色:這個色往同一邊推到 ≥ 3:1(對頁底)
    let j = 0, line = c; const lineWorst = (col) => Math.min(...unders.map((u) => ratio(col, u)));
    while (lineWorst(line) < MIN_LINE && j < 1) { j = Math.min(1, j + 0.02); line = mix(c, T.toward, j); }
    const tileVsUnder = Math.min(...tiles.map((t, i) => ratio(t, unders[i])));
    return { bg: `rgba(${c.join(',')},${T.alpha})`, alpha: T.alpha, text: hex(text), line: hex(line), ratio: +worst(text).toFixed(2), lineRatio: +lineWorst(line).toFixed(2), pushed: +k.toFixed(2), tileVsUnder: +tileVsUnder.toFixed(3) };
  }

  /* ---------- 十色(AIB 風格:金系為主,其他壓低彩度;亮主題用深一階的同色,淺底上才看得出來) ---------- */
  const PAL = [
    { id: 0, name: '金', dark: '#e8b93a', light: '#b7860f' },
    { id: 1, name: '琥珀', dark: '#f0a020', light: '#c2660a' },
    { id: 2, name: '桃', dark: '#f472b6', light: '#c0307a' },
    { id: 3, name: '珊瑚', dark: '#fb7185', light: '#d02c4a' },
    { id: 4, name: '紫', dark: '#a78bfa', light: '#7046d8' },
    { id: 5, name: '靛', dark: '#818cf8', light: '#4a4fd0' },
    { id: 6, name: '藍', dark: '#60a5fa', light: '#2463c9' },
    { id: 7, name: '青', dark: '#2dd4bf', light: '#0f8579' },
    { id: 8, name: '綠', dark: '#58c78b', light: '#1f8a4c' },
    { id: 9, name: '灰', dark: '#a3a3a3', light: '#6b7280' },
  ];
  const preset = (i, theme) => { const p = PAL[i]; return p ? Object.assign({ id: p.id, name: p.name, base: p[theme] }, look(p[theme], theme)) : null; };

  // 自訂色:同一個 #rrggbb 兩個主題都算;分不出來或被推到看不出原色 ⇒ warn
  function check(h) {
    if (typeof h !== 'string' || !HEX.test(h)) return { ok: false, warn: '要是 #rrggbb 的顏色' };
    h = h.toLowerCase();
    const d = look(h, 'dark'), l = look(h, 'light'), w = [];
    if (d.tileVsUnder < 1.08) w.push('暗色主題下這個顏色太深,格子看起來跟沒上色一樣');
    if (l.tileVsUnder < 1.08) w.push('亮色主題下這個顏色太淺,格子看起來跟沒上色一樣');
    if (d.pushed >= 0.85) w.push('暗色主題下格名只能用接近白色的字,看不出是這個顏色');
    if (l.pushed >= 0.85) w.push('亮色主題下格名只能用接近黑色的字,看不出是這個顏色');
    return { ok: !w.length, hex: h, dark: d, light: l, warn: w.length ? w.join(';') + ',建議換一個顏色' : '' };
  }

  /* ---------- 預設圖示(16 個;AIB 風格:1.8 線寬、圓角線頭,跟頁面的線條圖示同一套) ---------- */
  // 每個:name、靜止的形狀、會動的那一組(class a)與它的 @keyframes;中心點照各自的形狀
  const ICONS = [
    { id: 'chief', name: '總經理', s: '<path d="M8 3h8l-2 3h-4z"/><path class="a" d="M12 6l-2 9 2 3 2-3z"/><path d="M5 21c1-4 3-6 7-6s6 2 7 6"/>', k: 'a{0%,100%{transform:rotate(0)}50%{transform:rotate(6deg)}}', o: '12px 6px', t: '2.4s' },
    { id: 'compass', name: '軍師', s: '<circle cx="12" cy="12" r="9"/><path class="a" d="M12 6l2.5 6-2.5 6-2.5-6z"/>', k: 'a{to{transform:rotate(360deg)}}', o: '12px 12px', t: '6s linear' },
    { id: 'runner', name: '跑腿', s: '<g class="a"><path d="M4 12h9"/><path d="M10 8l4 4-4 4"/></g><path d="M16 6v12"/><path d="M19 9v6"/>', k: 'a{0%,100%{transform:translateX(0)}50%{transform:translateX(3px)}}', o: '12px 12px', t: '1.2s' },
    { id: 'code', name: '開發', s: '<path d="M8 7l-5 5 5 5"/><path d="M16 7l5 5-5 5"/><path class="a" d="M13 6l-2 12"/>', k: 'a{0%,49%{opacity:1}50%,100%{opacity:.25}}', o: '12px 12px', t: '1.1s step-end' },
    { id: 'review', name: '審查', s: '<g class="a"><circle cx="10.5" cy="10.5" r="6"/><path d="M15 15l5 5"/></g>', k: 'a{0%,100%{transform:translate(0,0)}25%{transform:translate(1.5px,-1px)}75%{transform:translate(-1.5px,1px)}}', o: '12px 12px', t: '2.6s' },
    { id: 'speaker', name: '廣播', s: '<path d="M4 10v4h3l6 4V6l-6 4z"/><path class="a" d="M16 9c1.5 1.6 1.5 4.4 0 6"/><path class="a b" d="M18.5 6.5c3 3 3 8 0 11"/>', k: 'a{0%,100%{opacity:.2}50%{opacity:1}}.b{animation-delay:.4s}', o: '12px 12px', t: '1.6s' },
    { id: 'shield', name: '守門', s: '<path d="M12 3l7 3v5c0 5-3 8-7 10-4-2-7-5-7-10V6z"/><path class="a" d="M8.5 12l2.5 2.5 4.5-5" stroke-dasharray="12"/>', k: 'a{0%{stroke-dashoffset:12}40%,100%{stroke-dashoffset:0}}', o: '12px 12px', t: '2.4s' },
    { id: 'rocket', name: '發版', s: '<g class="a"><path d="M12 3c3 2 4 6 3 10H9C8 9 9 5 12 3z"/><path d="M9 13l-2 3h3M15 13l2 3h-3"/><circle cx="12" cy="9" r="1.4"/></g><path class="b" d="M12 18v3"/>', k: 'a{0%,100%{transform:translateY(0)}50%{transform:translateY(-1.5px)}}.b{animation:f .4s infinite alternate}@keyframes f{to{opacity:.3}}', o: '12px 12px', t: '1.8s' },
    { id: 'idea', name: '點子', s: '<path d="M9 17h6M10 20h4"/><path d="M12 4a5 5 0 00-3 9c.6.6 1 1.4 1 2.2V15h4v.2c0-.8.4-1.6 1-2.2a5 5 0 00-3-9z"/><path class="a" d="M3 9h2M19 9h2M5.5 3.5l1.4 1.4M18.5 3.5l-1.4 1.4"/>', k: 'a{0%,100%{opacity:.15}50%{opacity:1}}', o: '12px 12px', t: '2s' },
    { id: 'docs', name: '文件', s: '<path d="M4 5c3-1 5-1 8 1v14c-3-2-5-2-8-1z"/><path class="a" d="M12 6c3-2 5-2 8-1v14c-3-1-5-1-8 1"/>', k: 'a{0%,100%{transform:scaleX(1)}50%{transform:scaleX(.6)}}', o: '12px 12px', t: '2.8s' },
    { id: 'ops', name: '維運', s: '<g class="a"><circle cx="12" cy="12" r="3"/><path d="M12 3v3M12 18v3M3 12h3M18 12h3M5.6 5.6l2.1 2.1M16.3 16.3l2.1 2.1M5.6 18.4l2.1-2.1M16.3 7.7l2.1-2.1"/></g>', k: 'a{to{transform:rotate(360deg)}}', o: '12px 12px', t: '8s linear' },
    { id: 'chart', name: '數據', s: '<path d="M4 20h16"/><path class="a" d="M7 17v-5"/><path class="a b" d="M12 17V7"/><path class="a c" d="M17 17v-8"/>', k: 'a{0%,100%{transform:scaleY(1)}50%{transform:scaleY(.55)}}.b{animation-delay:.3s}.c{animation-delay:.6s}', o: '12px 17px', t: '1.8s' },
    { id: 'chat', name: '溝通', s: '<path d="M4 6h16v10H9l-4 3v-3H4z"/><circle class="a" cx="9" cy="11" r=".9"/><circle class="a b" cx="12" cy="11" r=".9"/><circle class="a c" cx="15" cy="11" r=".9"/>', k: 'a{0%,100%{opacity:.25}50%{opacity:1}}.b{animation-delay:.2s}.c{animation-delay:.4s}', o: '12px 12px', t: '1.2s' },
    { id: 'clock', name: '排程', s: '<circle cx="12" cy="12" r="9"/><path class="a" d="M12 12V7"/><path d="M12 12l3 2"/>', k: 'a{to{transform:rotate(360deg)}}', o: '12px 12px', t: '4s linear' },
    { id: 'star', name: '重點', s: '<path class="a" d="M12 3l2.6 5.6 6 .7-4.5 4.1 1.2 6L12 16.4 6.7 19.4l1.2-6L3.4 9.3l6-.7z"/>', k: 'a{0%,100%{transform:scale(1)}50%{transform:scale(.82)}}', o: '12px 12px', t: '2.2s' },
    { id: 'flag', name: '里程碑', s: '<path d="M5 21V4"/><path class="a" d="M5 4c3-1.5 5 1.5 8 0s4-1 6 0v8c-2-1-3-1.5-6 0s-5-1.5-8 0"/>', k: 'a{0%,100%{transform:skewY(0)}50%{transform:skewY(-4deg)}}', o: '5px 8px', t: '2s' },
  ];
  const ICON_IDS = ICONS.map((x) => x.id);
  // 一個圖示的 SVG 字串;color = 線條色(用格名字色),moving = 會動那一份
  function svg(id, color, moving) {
    const I = ICONS.find((x) => x.id === id); if (!I) return '';
    const c = typeof color === 'string' && HEX.test(color) ? color : '#e9e6dc';
    const st = moving ? `<style>.a{transform-box:view-box;transform-origin:${I.o};animation:${I.k.split('{')[0]} ${I.t} infinite}@keyframes ${I.k}@media (prefers-reduced-motion:reduce){*{animation:none!important}}</style>` : '';
    return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="${c}" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">${st}${I.s}</svg>`;
  }
  // 畫法:<img src="…">。encodeURIComponent 一律轉,# 與引號不會斷掉
  const url = (s) => 'data:image/svg+xml,' + encodeURIComponent(s);

  window.r40slotpal = { PAL, preset, check, look, ratio: (a, b) => ratio(rgb(a), rgb(b)), ICONS: ICONS.map(({ id, name }) => ({ id, name })), ICON_IDS, svg, url, THEME, MIN_TEXT, MIN_LINE };
})();
