'use strict';
// FLOW 2.3 圖與格子(做法 r3 §4–§8;aeb5c r1–r3、18992 r1):流程規章圖和(之後的)AI 排程共用的一個元件。
// 規矩:
//   1. 只畫、只收手勢:格子座標、線的每一個點、能不能接、每格的顏色和時間都是 AIB 算好給的(GET …/graph、…/can-connect、
//      items/{id}/graph);這裡不算位置、不判斷規則(做法 §0)。
//   2. 字只走 textContent / createTextNode,不把字當網頁碼放進去;格子名稱用 AIB 給的四語詞(data.words),元件自己的字在 W_ALL(R22)。
//   3. 不計時:不用任何計時器(R2)。粒子用 requestAnimationFrame,用它的時間戳跳格(最多 FPS_MAX 格一秒);
//      一輪結束、沒有亮的線、分頁藏起來、節能(電池 / 低電量)、系統要少動畫、縮放小於 ZOOM_MIN,這一格就不再要下一格(aeb5c r3 L6)。
//   4. 電源只在兩個時刻問一次(做法 §6,ADR 0005 §4):開始畫粒子時、回到看得見而且有一輪在跑時;AIB 那邊快取 5 秒。
//   5. 拖出口:按下那一刻問一次 can-connect(aeb5c r1 L1、18992 r1 L3),拖的過程不發請求,照表亮金框或灰、說原因;放開在空白 = 取消。
(() => {
  const NS = 'http://www.w3.org/2000/svg';
  const FPS_MAX = 30; // 粒子最多一秒 30 格
  const LINES_MAX = 24; // 同時亮的線只畫前 24 條(照線的順序)
  const ZOOM_MIN = 0.5; // 縮放小於一半:節能
  const DOT = 5; // 出口小圓點的半徑
  // 粒子(3.3.5 r2a,Andy 12-12「太搶眼、太快、太銳利」):每秒 28px、每 180px 一顆、一條線最多 3 顆;頭尾 12% 淡入淡出,最亮 0.6,10px 柔邊
  const SPEED = 28, GAP = 180, EACH_MAX = 3, FADE = 0.12, GLOW = 0.6, SOFT = 5;
  let made = 0; // 每張圖自己的柔邊,id 不重複
  const W_ALL = {
    'zh-TW': {
      graph: '流程圖', fail: '失敗', retry: '重試 {n} 次', stop: '這一格失敗就停掉這一輪', fail_dot: '失敗時通知你',
      exit_ok: '成功之後接到哪一格(按住拖)', exit_fail: '失敗之後接到哪一格(按住拖)',
      drag: '拖到能接的格子放開;放在空白或按 Esc 取消', cant: '不能接:{why}',
      why_self: '不能接回自己', why_start: '不能接進開始的那一格', why_range: '規章不准接到這個位置',
      why_branch: '流程規章不分岔:成功只接下一格', why_review: '審查沒過只能退回到前面的格子', why_other: '不能接在這裡',
      st_done: '做完了', st_running: '正在做', st_waiting: '等你', st_failed: '沒過、退回', st_skipped: '跳過',
      spent: '花了 {t}', not_yet: '還沒走到',
    },
    en: {
      graph: 'Flow graph', fail: 'Failed', retry: 'Retry {n} time(s)', stop: 'If this cell fails, the round stops', fail_dot: 'You are told if it fails',
      exit_ok: 'Where it goes when done (press and drag)', exit_fail: 'Where it goes when it fails (press and drag)',
      drag: 'Drop on a cell it may connect to; drop on empty space or press Esc to cancel', cant: 'Cannot connect: {why}',
      why_self: 'It cannot connect back to itself', why_start: 'It cannot connect into the starting cell', why_range: 'The rules do not allow this place',
      why_branch: 'Flow rules do not branch: done goes to the next cell only', why_review: 'A failed review can only go back to an earlier cell', why_other: 'It cannot connect here',
      st_done: 'Done', st_running: 'Working', st_waiting: 'Waiting for you', st_failed: 'Failed, sent back', st_skipped: 'Skipped',
      spent: 'Took {t}', not_yet: 'Not reached yet',
    },
    ja: {
      graph: 'フロー図', fail: '失敗', retry: '{n} 回やり直す', stop: 'このマスが失敗したらこの回を止める', fail_dot: '失敗したらあなたに知らせる',
      exit_ok: '成功したらどのマスへ(押したままドラッグ)', exit_fail: '失敗したらどのマスへ(押したままドラッグ)',
      drag: 'つなげるマスの上で放してください。空いている所で放すか Esc で取り消し', cant: 'つなげません:{why}',
      why_self: '自分自身にはつなげません', why_start: '最初のマスにはつなげません', why_range: '規則でこの位置にはつなげません',
      why_branch: 'フロー規則は分岐しません。成功は次のマスだけです', why_review: 'レビュー不合格は前のマスに戻すだけです', why_other: 'ここにはつなげません',
      st_done: '完了', st_running: '作業中', st_waiting: 'あなた待ち', st_failed: '不合格、差し戻し', st_skipped: '飛ばした',
      spent: '{t} かかった', not_yet: 'まだ来ていない',
    },
    ko: {
      graph: '흐름도', fail: '실패', retry: '{n}번 다시 하기', stop: '이 칸이 실패하면 이번 회차를 멈춤', fail_dot: '실패하면 당신에게 알림',
      exit_ok: '성공하면 어느 칸으로(눌러서 끌기)', exit_fail: '실패하면 어느 칸으로(눌러서 끌기)',
      drag: '이을 수 있는 칸 위에 놓으세요. 빈 곳에 놓거나 Esc로 취소', cant: '이을 수 없음: {why}',
      why_self: '자기 자신으로는 이을 수 없습니다', why_start: '시작 칸으로는 이을 수 없습니다', why_range: '규칙상 이 위치로는 이을 수 없습니다',
      why_branch: '흐름 규칙은 갈라지지 않습니다. 성공은 다음 칸으로만', why_review: '검토 불합격은 앞 칸으로 되돌리기만 됩니다', why_other: '여기에는 이을 수 없습니다',
      st_done: '완료', st_running: '작업 중', st_waiting: '당신을 기다림', st_failed: '불합격, 되돌림', st_skipped: '건너뜀',
      spent: '{t} 걸림', not_yet: '아직 오지 않음',
    },
  };
  // AIB 的原因代碼 → 四語的字(不認得的說「不能接在這裡」,不把代碼放上畫面,R23)
  const WHY = { exit_to_self: 'why_self', exit_to_start: 'why_start', exit_out_of_range: 'why_range', no_branch_in_rulebook: 'why_branch', review_fail_is_return: 'why_review' };
  const STATE = { done: 'st_done', running: 'st_running', waiting: 'st_waiting', failed: 'st_failed', skipped: 'st_skipped' };
  const fill = (t, o) => String(t).replace(/\{(\w+)\}/g, (m, k) => (k in o ? String(o[k]) : m));
  const reduced = () => typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
  function node(tag, cls, attrs) {
    const n = document.createElementNS(NS, tag);
    if (cls) n.setAttribute('class', cls);
    for (const k of Object.keys(attrs || {})) n.setAttribute(k, String(attrs[k]));
    return n;
  }
  function label(parent, x, y, text, cls) {
    const t = node('text', cls, { x, y });
    t.textContent = String(text);
    parent.appendChild(t);
    return t;
  }
  // 滑過去說明用 <title>(瀏覽器自己的提示,也給讀屏)
  function tip(parent, text) { const t = node('title'); t.textContent = String(text); parent.appendChild(t); }
  const lengthOf = (pts) => pts.reduce((d, p, i) => (i ? d + Math.abs(p[0] - pts[i - 1][0]) + Math.abs(p[1] - pts[i - 1][1]) : 0), 0);
  // 一條折線上走到 f(0–1)的那一點
  function along(pts, f) {
    let total = 0;
    const seg = [];
    for (let i = 1; i < pts.length; i++) { const d = Math.abs(pts[i][0] - pts[i - 1][0]) + Math.abs(pts[i][1] - pts[i - 1][1]); seg.push(d); total += d; }
    let left = total * f;
    for (let i = 0; i < seg.length; i++) {
      if (left <= seg[i] || i === seg.length - 1) { const r = seg[i] ? Math.min(1, left / seg[i]) : 0; return [pts[i][0] + (pts[i + 1][0] - pts[i][0]) * r, pts[i][1] + (pts[i + 1][1] - pts[i][1]) * r]; }
      left -= seg[i];
    }
    return pts[0] || [0, 0];
  }
  function dur(ms) { const m = Math.floor((Number(ms) || 0) / 60000); return m < 60 ? m + 'm' : Math.floor(m / 60) + 'h ' + (m % 60) + 'm'; }

  // host:放圖的元素。o:{ lang, editable, canConnect(from, exit) → Promise<{cells}>, onConnect(from, exit, to), onPick(key), onSay(text), power() → Promise<{saving}> }
  function create(host, o) {
    o = o || {};
    const W = W_ALL[o.lang] || W_ALL['zh-TW'];
    const S = { data: null, running: false, zoom: 1, saving: false, raf: 0, last: 0, started: false, drag: null, dots: [], under: null };
    const soft = 'aibg-soft-' + (++made);
    const root = node('svg', 'aibg', { role: 'group', 'aria-label': W.graph });
    host.appendChild(root);
    const lit = () => (S.data && S.data.layout && Array.isArray(S.data.layout.edges) ? S.data.layout.edges.filter((e) => e && e.lit === true).slice(0, LINES_MAX) : []);
    const canRun = () => S.running && lit().length > 0 && !document.hidden && !S.saving && !reduced() && S.zoom >= ZOOM_MIN;
    const word = (k) => { const w = S.data && S.data.words && S.data.words[k]; return w && typeof w[o.lang] === 'string' ? w[o.lang] : ''; };
    const nameOf = (c) => (typeof c.name === 'string' && c.name) || word(String(c.name_key || '')) || W.graph;
    function clearDots() { for (const d of S.dots) if (d.parentNode) d.parentNode.removeChild(d); S.dots = []; }
    function stop() { if (S.raf) cancelAnimationFrame(S.raf); S.raf = 0; clearDots(); }
    // 粒子:這一格能跑才要下一格;不能跑就停在這裡,不再 requestAnimationFrame
    function frame(t) {
      S.raf = 0;
      if (!canRun()) { clearDots(); return; }
      if (t - S.last >= 1000 / FPS_MAX) { S.last = t; paintDots(t); }
      S.raf = requestAnimationFrame(frame);
    }
    function kick() { if (!S.raf && canRun()) S.raf = requestAnimationFrame(frame); }
    function paintDots(t) {
      const at = [];
      lit().forEach((e, i) => {
        const pts = Array.isArray(e.points) ? e.points : [], len = lengthOf(pts);
        if (pts.length < 2 || !len || !S.under) return;
        const n = Math.max(1, Math.min(EACH_MAX, Math.floor(len / GAP)));
        for (let k = 0; k < n; k++) at.push([pts, (t * SPEED / 1000 / len + i * 0.37 + k / n) % 1]);
      });
      while (S.dots.length < at.length) { const c = node('circle', 'aibg-dot', { r: SOFT, fill: 'url(#' + soft + ')' }); S.under.appendChild(c); S.dots.push(c); }
      while (S.dots.length > at.length) { const c = S.dots.pop(); if (c.parentNode) c.parentNode.removeChild(c); }
      at.forEach(([pts, f], i) => {
        const [x, y] = along(pts, f);
        S.dots[i].setAttribute('cx', String(x)); S.dots[i].setAttribute('cy', String(y));
        S.dots[i].setAttribute('opacity', (GLOW * Math.min(1, f / FADE, (1 - f) / FADE)).toFixed(3));
      });
    }
    // 開始畫粒子:這一刻問一次電源(AIB 快取 5 秒),問完才跑
    async function startParticles() {
      if (!S.running || !lit().length) return;
      if (typeof o.power === 'function') {
        try { const p = await o.power(); S.saving = !!(p && p.saving === true); } catch (e) { S.saving = false; } // 讀不到:當成不節能(R25 不猜成節能)
      }
      kick();
    }
    function onVis() {
      if (document.hidden) { stop(); return; } // 藏起來:整個停
      if (S.running && lit().length) startParticles(); // 回到看得見、有一輪在跑:再問一次電源
    }
    document.addEventListener('visibilitychange', onVis);

    function keyAt(n) { for (let x = n; x && x !== root; x = x.parentNode) if (x.getAttribute && x.getAttribute('data-key')) return x.getAttribute('data-key'); return ''; }
    function mark(key) {
      const D = S.drag;
      for (const g of root.querySelectorAll('[data-key]')) {
        const row = D && D.table ? D.table.find((r) => r.key === g.getAttribute('data-key')) : null;
        g.setAttribute('class', 'aibg-cell' + (g.getAttribute('data-fixed') === '1' ? ' fixed' : '') + (row ? (row.ok === true ? ' can' : ' cannot') : '') + (row && g.getAttribute('data-key') === key ? ' over' : ''));
      }
      if (D && D.table && key && o.onSay) { const row = D.table.find((r) => r.key === key); if (row && row.ok !== true) o.onSay(fill(W.cant, { why: W[WHY[row.code] || 'why_other'] })); }
    }
    // 按下出口點:只在這一刻問一次能不能接(整張表)
    async function dragStart(from, exit, ev) {
      if (!o.editable || typeof o.canConnect !== 'function') return;
      if (ev && ev.preventDefault) ev.preventDefault();
      S.drag = { from, exit, table: null };
      if (o.onSay) o.onSay(W.drag);
      const t = await o.canConnect(from, exit);
      if (S.drag && S.drag.from === from && S.drag.exit === exit) { S.drag.table = t && Array.isArray(t.cells) ? t.cells : []; mark(''); }
    }
    // 拖的過程:不發請求,照表亮
    function dragMove(ev) {
      if (S.drag && ev.buttons === 0) { dragDrop(); return; } // 在視窗外放開了:沒有按著就不算拖
      if (S.drag && S.drag.table) mark(keyAt(ev.target));
    }
    // 不接了:圖外放開、被系統打斷、Esc(aeb5c 2.3 M1:以前留著,之後點一格就存成新的一版)
    function dragDrop() { if (!S.drag) return; S.drag = null; mark(''); if (o.onSay) o.onSay(''); }
    function dragEnd(ev) {
      const D = S.drag;
      S.drag = null;
      mark('');
      if (!D || !D.table) return;
      const key = keyAt(ev.target), row = D.table.find((r) => r.key === key);
      if (row && row.ok === true && typeof o.onConnect === 'function') o.onConnect(D.from, D.exit, key);
      else if (o.onSay) o.onSay(row ? fill(W.cant, { why: W[WHY[row.code] || 'why_other'] }) : '');
    }
    root.addEventListener('pointermove', dragMove);
    root.addEventListener('pointerup', dragEnd);
    // 圖裡放開先走 root 的 dragEnd;走到這裡還在拖 = 放開的地方不在圖裡
    document.addEventListener('pointerup', dragDrop);
    document.addEventListener('pointercancel', dragDrop);
    document.addEventListener('keydown', onEsc);
    function onEsc(ev) { if (ev.key === 'Escape') dragDrop(); }

    function drawEdge(e) {
      const pts = Array.isArray(e.points) ? e.points.filter((p) => Array.isArray(p) && p.length === 2) : [];
      if (pts.length < 2) return;
      const kind = e.kind === 'result' || e.kind === 'fail' ? e.kind : 'ok';
      root.appendChild(node('polyline', 'aibg-edge ' + kind + (e.dashed ? ' dash' : '') + (e.lit ? ' lit' : ''), { points: pts.map((p) => p.join(',')).join(' ') }));
      const mid = pts[Math.floor(pts.length / 2)];
      let text = '';
      if (kind === 'result' && e.label) text = typeof e.label.text === 'string' ? e.label.text : word(String(e.label.key || ''));
      else if (kind === 'fail') text = e.retry ? fill(W.retry, { n: e.retry }) : W.fail;
      if (text) label(root, mid[0] + 4, mid[1] - 4, text, 'aibg-lab ' + kind);
    }
    function drawCell(c, p, cell, painted) {
      const g = node('g', 'aibg-cell' + (c.fixed ? ' fixed' : ''), { 'data-key': c.key, 'data-fixed': c.fixed ? '1' : '0', tabindex: 0, role: 'button' });
      const st = painted && painted.state && STATE[painted.state] ? painted.state : '';
      g.appendChild(node('rect', 'aibg-box' + (st ? ' st-' + st : ''), { x: p.x, y: p.y, width: cell.w, height: cell.h, rx: 8 }));
      label(g, p.x + 10, p.y + 22, nameOf(c), 'aibg-name');
      const sub = painted ? (st ? W[STATE[st]] : W.not_yet) + (painted.ms ? ' · ' + fill(W.spent, { t: dur(painted.ms) }) : '') : '';
      if (sub) label(g, p.x + 10, p.y + 42, sub, 'aibg-sub');
      g.setAttribute('aria-label', nameOf(c) + (sub ? ' · ' + sub : ''));
      if (typeof o.onPick === 'function') {
        g.addEventListener('click', () => o.onPick(c.key));
        g.addEventListener('keydown', (ev) => { if (ev.key === 'Enter') o.onPick(c.key); });
      }
      if (o.editable) {
        const ok = node('circle', 'aibg-exit ok', { cx: p.x + cell.w, cy: p.y + cell.h / 2, r: DOT });
        tip(ok, W.exit_ok);
        ok.addEventListener('pointerdown', (ev) => dragStart(c.key, 'ok', ev));
        const dots = [ok];
        if (c.exit_joined !== false) { // AIB 說這一格寫下的失敗流程還不照走:不畫失敗的出口點
          const bad = node('circle', 'aibg-exit fail', { cx: p.x + cell.w - 12, cy: p.y + cell.h, r: DOT });
          tip(bad, W.exit_fail);
          bad.addEventListener('pointerdown', (ev) => dragStart(c.key, 'fail', ev));
          dots.push(bad);
        }
        for (const x of dots) { x.addEventListener('click', (ev) => ev.stopPropagation()); g.appendChild(x); } // 按出口不是打開卡片
      }
      root.appendChild(g);
    }
    function draw() {
      stop();
      root.textContent = ''; S.under = null;
      const d = S.data;
      if (!d || !d.layout || !Array.isArray(d.cells)) return;
      const L = d.layout, cell = L.cell || { w: 160, h: 56 };
      const min = L.box && Array.isArray(L.box.min) ? L.box.min : [0, 0], max = L.box && Array.isArray(L.box.max) ? L.box.max : [0, 0];
      root.setAttribute('viewBox', [min[0], min[1], max[0] - min[0], max[1] - min[1]].join(' '));
      root.setAttribute('width', String((max[0] - min[0]) * S.zoom));
      root.setAttribute('height', String((max[1] - min[1]) * S.zoom));
      for (const e of Array.isArray(L.edges) ? L.edges : []) if (e && typeof e === 'object') drawEdge(e);
      // 疊的順序:線 → 粒子 → 格子
      const g = node('radialGradient', '', { id: soft });
      for (const [offset, light] of [[0, 1], [0.35, 0.6], [1, 0]]) g.appendChild(node('stop', 'aibg-soft', { offset, 'stop-opacity': light }));
      S.under = node('g', ''); S.under.appendChild(g); root.appendChild(S.under);
      const paint = Array.isArray(d.paint) ? d.paint : null;
      const at = {};
      for (const p of Array.isArray(L.positions) ? L.positions : []) if (p && typeof p.key === 'string') at[p.key] = p;
      for (const c of d.cells) {
        if (!c || !at[c.key]) continue;
        drawCell(c, at[c.key], cell, paint ? paint.find((x) => x && x.key === c.key) || { state: null } : null);
      }
      for (const k of Array.isArray(L.fail_dots) ? L.fail_dots : []) if (at[k]) { const dot = node('circle', 'aibg-faildot', { cx: at[k].x + cell.w - 6, cy: at[k].y + cell.h - 6, r: 3 }); tip(dot, W.fail_dot); root.appendChild(dot); }
      for (const k of Array.isArray(L.stops) ? L.stops : []) if (at[k]) { const m = node('rect', 'aibg-stop', { x: at[k].x + cell.w - 10, y: at[k].y + 4, width: 6, height: 6 }); tip(m, W.stop); root.appendChild(m); }
    }
    return {
      // data:GET …/graph 或 items/{id}/graph 的回應;running:這一輪還在跑(粒子只在跑的時候動)
      show(data, running) {
        S.data = data && typeof data === 'object' ? data : null;
        S.running = running === true;
        draw();
        if (!S.running) return;
        if (!S.started) { S.started = true; startParticles(); } else kick();
      },
      zoom(z) { S.zoom = Number(z) > 0 ? Number(z) : 1; draw(); kick(); },
      kick,
      destroy() { stop(); S.drag = null; document.removeEventListener('visibilitychange', onVis); document.removeEventListener('pointerup', dragDrop); document.removeEventListener('pointercancel', dragDrop); document.removeEventListener('keydown', onEsc); if (root.parentNode) root.parentNode.removeChild(root); },
    };
  }
  globalThis.AibGraph = { create, FPS_MAX, LINES_MAX, ZOOM_MIN, W_ALL };
})();
