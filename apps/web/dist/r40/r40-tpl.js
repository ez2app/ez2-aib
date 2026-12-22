// r40 自己的權限範本(uiux 4A;樣稿 Andy 12-22 21:56 定案):派工單「可以做到哪裡」三格下面一排「我的範本」。
//   和權限頁的「常用」是同一份(aibd perm_template_list / add / set / remove),不另存一份。
//   只給真的有用的開關:「更新第二大腦」是 aibd 自己擋的(brain_note 不收),每一台、每一家都關得掉;其他項目問 aibd(清單回答裡的 turn_off:這台、哪一家),
//   它沒說就畫灰、寫原因,不能按。「完全權限」整台電腦都能動,單獨關一項擋不住 ⇒ 沒有開關。
//   套用時只送 tpl_uid 和 rev,不送項目:aibd 自己讀範本展開。範本不在了、讀不到、這一版給不了 ⇒ 不開,請你重選,不換成比較大的權限。
//   要不要指紋由 aibd 決定(和原本那一種不一樣就要);這裡只先寫出來。改範本不影響已經開著的席位。
(function () {
  'use strict';
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
  const NM = { safe: '討論研究', work: '沙盒開發', dgrs: '完全權限' }, ORD = ['safe', 'work', 'dgrs'];
  // 跟 aibd perm_tpl.rs 的 ITEMS、gives_now、DROPPABLE_NOW、RESERVED 一樣(ws-static 對原始碼核)
  const ITEMS = ['chat', 'code', 'own', 'cmd', 'persona', 'brain', 'any', 'anycmd', 'net', 'push', 'host'], DROP = ['brain'], TAKEN = ['討論研究', '沙盒開發', '管理主機', '完全權限', 'safe', 'work', 'host', 'dgrs'];
  const GIVES = { safe: ['chat'], work: ['chat', 'code', 'own', 'cmd', 'brain'], dgrs: ['chat', 'code', 'own', 'cmd', 'brain', 'any', 'anycmd', 'net', 'push'] };
  const WORD = { chat: ['對話', '一定要開'], code: ['寫程式', '改程式碼，交到自己的分支'], own: ['讀寫自己的資料夾', '它自己那一份'], cmd: ['跑常用指令', '測試、格式檢查這類'], brain: ['更新第二大腦', '把筆記寫進它綁的大腦'], persona: ['學到的寫回人格', '先提案，你同意才寫'], net: ['自己上網', '查資料、下載'], any: ['讀寫其他資料夾', '整台電腦，包括別的專案'], anycmd: ['跑任何指令', '安裝、刪除都可以'], push: ['推送到 GitHub', '送出程式碼'], host: ['連主機', '只用已經指派給它的'] };
  const BIG = ['net', 'any', 'anycmd', 'push', 'host'];

  // ---------- 純函式(ws-static 直接跑) ----------
  const onOf = (it) => ITEMS.filter((k) => it && it[k] === true);
  /** aibd 回的一筆 → {uid, name, base, on, rev, no}。no = 這一版給不了的項目(aibd 說的;沒說就自己算),看不懂的整筆當給不了 */
  function read(t) {
    if (!t || typeof t.tpl_uid !== 'string' || !t.tpl_uid) return null; const G = GIVES[t.base], good = !!G && !!t.items && typeof t.items === 'object' && ITEMS.every((k) => typeof t.items[k] === 'boolean') && Number.isInteger(t.rev), on = onOf(t.items);
    const mine = good ? ITEMS.filter((k) => (on.includes(k) && !G.includes(k)) || (!on.includes(k) && G.includes(k) && !DROP.includes(k))) : ['?'];
    const br = t.brands && typeof t.brands === 'object' ? t.brands : null; // aibd 每一家都算好了 ⇒ 照它的,不自己再加
    return { br, uid: t.tpl_uid, name: String(t.name || ''), base: t.base, on, rev: t.rev, no: Array.isArray(t.not_enforceable) ? [...new Set([...t.not_enforceable.map(String), ...(br && good ? [] : mine)])] : mine };
  }
  /** 開的時候 aibd 會不會要指紋:和原本那一種不一樣、或底是完全權限 */
  const asks = (t) => t.base === 'dgrs' || GIVES[t.base].some((k) => !t.on.includes(k)) || t.on.some((k) => !GIVES[t.base].includes(k));
  const off = (t) => (GIVES[t.base] || []).filter((k) => !t.on.includes(k));
  /** 存的時候 aibd 會不會要指紋:新的 = 從完全權限開始;改的 = 底變大、或多打開一項 */
  const saveAsks = (e, old) => (old ? ORD.indexOf(e.base) > ORD.indexOf(old.base) || e.on.some((k) => !old.on.includes(k)) : e.base === 'dgrs');
  const items = (on) => Object.fromEntries(ITEMS.map((k) => [k, on.includes(k)]));
  /** aibd 清單回答的 turn_off → {項目: {can: [哪幾家關得掉], with: [要一起關的], why}};沒有這一欄(舊 aibd)= null */
  function offs(r) {
    const W = r && r.turn_off && r.turn_off.work; if (!W || typeof W !== 'object') return null; const O = {};
    for (const b of Object.keys(W)) for (const x of Array.isArray(W[b]) ? W[b] : []) { if (!x || !ITEMS.includes(x.item)) continue; const o = O[x.item] || (O[x.item] = { can: [], with: [], why: '', all: 0 }); o.all++; if (x.can === true) o.can.push(b); else o.why = o.why || String(x.why || ''); for (const w of Array.isArray(x.off_with) ? x.off_with : []) if (ITEMS.includes(w) && !o.with.includes(w)) o.with.push(w); }
    return O;
  }
  const NOT = { not_measured: '這台電腦上還關不掉，這一版還沒有', always_given: '這一種一定會給，關不掉' };
  /** 這一項在這一種底下:'' = 能開關,字 = 為什麼不能。O = 上面那張表 */
  const canOff = (k, base, O) => base === 'work' && GIVES.work.includes(k) && (O ? !!(O[k] && O[k].can.length && O[k].with.every((w) => O[w] && O[w].can.length)) : DROP.includes(k)); // aibd 有說就照它,沒說才用寫死的那一條
  const lock = (k, base, O) => (k === 'chat' ? '一定要開' : GIVES[base].includes(k) ? (canOff(k, base, O) ? '' : base === 'dgrs' ? '整台電腦都能動，關了也擋不住' : (O && O[k] && NOT[O[k].why]) || '這一版還不能單獨關') : base === 'safe' && GIVES.work.includes(k) ? '選「沙盒開發」才有' : base !== 'dgrs' && GIVES.dgrs.includes(k) ? '選「完全權限」才有' : '這一版還沒有');
  /** 按一下:關掉的時候把一定要一起關的也關掉;打開的時候,靠它關著的也跟著打開 */
  function flip(on, k, O) { const S0 = new Set(on); if (S0.has(k)) { S0.delete(k); for (const w of (O && O[k] && O[k].with) || []) S0.delete(w); } else { S0.add(k); for (const x of Object.keys(O || {})) if (O[x].with.includes(k)) S0.add(x); } return ITEMS.filter((x) => S0.has(x)); }
  function nameBad(n, L, uid) { const s = String(n || '').trim(); return !s ? '先取個名字' : [...s].length > 20 ? '名字最多 20 個字' : TAKEN.some((x) => x.toLowerCase() === s.toLowerCase()) ? '這是原本就有的名字，換一個' : L.some((t) => t.uid !== uid && t.name === s) ? '已經有同名的範本，換一個' : ''; }
  const WHY = { template_name: '這個名字不能用，換一個', template_name_taken: '已經有同名的範本，換一個', template_changed: '這個範本剛被改過，請再看一次', template_unknown: '這個範本已經不在了', template: '這個範本已經不在了，或不能這樣用', template_more_than_given: '這個範本關掉的項目，這一版還關不掉，所以沒有開', page_only: '這一頁要重新配對，才能改範本' };
  /** aibd 這幾個動作把代碼放在 error.code(perm_tpl.rs refuse);別的動作在最外層 */
  const codeOf = (e) => { const x = e && e.body && e.body.error; return String((x && typeof x === 'object' && x.code) || (e && e.code) || ''); };
  const api = { codeOf, offs, flip, canOff, read, asks, off, saveAsks, items, lock, nameBad, ITEMS, GIVES, DROP, TAKEN, WHY };
  if (typeof module === 'object' && module.exports) { module.exports = api; return; }

  // ---------- 清單 ----------
  const D = { act: null, ver: () => null }; let L = null, OF = null, bad = '', nth = 0, ED = null, say = null, busy = false, gone = false; // L:null = 還沒讀到;say:{t, w 復原用的那一筆};gone = 派工單被你收起來了,存完不要又跳出來
  const locked = () => typeof S === 'object' && !!S && !!S.locked; // eslint-disable-line no-undef
  const has = (t) => { const C = (D.ver() || {}).capabilities; return !!(C && Array.isArray(C.acts) && C.acts.includes(t)); };
  const again = (k) => { const P = window.r40dispatch; if (P && !gone) P.draw(k); };
  async function load() {
    if (!D.act || !has('perm_template_list')) return; const me = ++nth; let r = null, c = ''; try { r = await D.act({ type: 'perm_template_list' }); } catch (e) { c = codeOf(e); }
    if (me !== nth) return; if (r && Array.isArray(r.templates)) { L = r.templates.map(read).filter(Boolean); OF = offs(r); bad = ''; } else bad = c === 'page_only' ? 'pair' : 'no';
  }
  const of = (uid) => (L || []).find((t) => t.uid === uid) || null;
  const usable = (t) => !!t && !bad && !t.no.length;
  const has2 = (b) => ITEMS.some((k) => canOff(k, b, OF)); // 這一種有沒有真的關得掉的
  const parts = (t) => [NM[t.base]].concat(t.base === 'dgrs' && off(t).length ? ['關掉的項目擋不住'] : off(t).map((k) => `不要${WORD[k][0]}`));
  const sum = (t) => (t.no.length ? '這一版給不了它寫的全部，先不能用' : parts(t).map(esc).join('<i>，</i>'));
  /** 這一家在這台能不能用這個範本:'' = 能(aibd 說 ok,或舊的 aibd 整欄都沒有 ⇒ 送出後由它擋);'no' = 它說不行;'unk' = 有這一欄卻沒說這一家 ⇒ 也不能選 */
  const noBrand = (t, brand) => { if (!t || !t.br) return ''; const x = Object.prototype.hasOwnProperty.call(t.br, brand) ? t.br[brand] : null; return x && x.ok === true ? '' : x && x.ok === false ? 'no' : 'unk'; };

  // ---------- 畫:三格下面那一排 ----------
  /** pick = 現在大家選的是哪一個範本('' = 沒有或不一樣);no(t) = 這幾位不能用這個範本的原因;any = 有沒有要新開的 */
  function row(pick, no, any) {
    gone = false;
    if (!has('perm_template_list')) return '';
    const b = (dt, t, c, more) => `<button type="button" class="${c}" data-tpa="${dt}"${more || ''}>${t}</button>`;
    const one = (t) => { const w = t.no.length ? '' : no(t); return `<span class="r40t1${pick === t.uid ? ' on' : ''}"><button type="button" data-dpp="t:${esc(t.uid)}" data-rev="${Number(t.rev) || ''}" data-k="p-t:${esc(t.uid)}" aria-pressed="${pick === t.uid}"${t.no.length || w || !any ? ' aria-disabled="true"' : ''}><b data-no-t>${esc(t.name)}</b><small>${w ? esc(w) : sum(t)}</small></button>${has('perm_template_set') ? b('edit', '改', 'r40te', ` data-uid="${esc(t.uid)}" data-k="te-${esc(t.uid)}"`) : ''}</span>`; };
    return `<div class="r40tp"><span>我的範本</span>${bad === 'pair' ? '<em>這一頁要重新配對，才看得到你的範本</em><button type="button" class="s" data-dp="pair" data-k="tr">重新配對</button>' : bad ? '<em>現在讀不到你的範本</em>' : L ? L.map(one).join('') : '<em>讀取中…</em>'}${L && !bad && has('perm_template_add') ? b('new', '＋ 存一組自己的', 'r40tn', ' data-k="tn"') : ''}</div>`
      + (say ? `<p class="hint r40ts" role="status">${say.n ? `<b data-no-t>${esc(say.n)}</b> ` : ''}<em>${esc(say.t)}</em>${say.w ? b('undo', '復原', 'link', ' data-k="tu"') : ''}</p>` : '');
  }

  // ---------- 存一組自己的、改、刪 ----------
  const tx = (s) => (window.r40i18n && typeof window.r40i18n.t === 'function' ? window.r40i18n.t(s) : s); // 指紋窗不會自己換語言,標題要先換好
  const pop = () => document.getElementById('pop');
  function edit(t, base) {
    const b = t ? t.base : base; if (!GIVES[b]) return; say = null; // 這一版給不了的先拿掉,改完存的就是真的
    if (t && !has2(b)) { ED = { uid: t.uid, rev: t.rev, n: t.name, base: b, on: [...t.on], err: '', cut: false, up: [], sure: false }; return draw('n'); } // 沒有開關的那兩種:只改名字,項目原樣
    ED = { uid: t ? t.uid : '', rev: t ? t.rev : 0, n: t ? t.name : '', base: b, on: t ? GIVES[b].filter((k) => t.on.includes(k) || !canOff(k, b, OF)) : [...GIVES[b]], err: '', cut: !!(t && t.no.length), up: [], sure: false }; if (t) ED.up = ED.on.filter((k) => !t.on.includes(k)); draw('n');
  }
  function draw(foc) {
    const p = pop(); if (!p || !ED) return; if (locked()) { ED = null; return; }
    const e = ED, old = e.uid ? of(e.uid) : null, ae = document.activeElement, k = foc || (ae && p.contains(ae) && ae.dataset ? ae.dataset.k : ''), pos = (p.querySelector('.r40ed') || {}).scrollTop || 0;
    const sw = (x) => { const w = lock(x, e.base, OF), on = e.on.includes(x), o = OF && OF[x], half = !w && x === 'code' && on && !e.on.includes('cmd') ? '可以改檔，但不能提交' : !w && o && o.can.length < o.all ? (o.can.length === 1 && o.can[0] === 'claude' ? '這台只有 Claude 關得掉' : '這台不是每一家都關得掉') : ''; return `<button type="button" role="switch" data-tpi="${x}" data-k="i-${x}" aria-checked="${on}"${w ? ' aria-disabled="true"' : ''}><i aria-hidden="true"></i><span><b>${WORD[x][0]}</b><small>${w || half || (x === 'own' && !e.on.includes('code') && e.base === 'work' ? '只能讀，不能寫' : WORD[x][1])}</small></span></button>`; };
    const b = (dt, t, c, more) => `<button type="button" class="s${c || ''}" data-tpa="${dt}" data-k="${dt}"${more || ''}>${t}</button>`, none = !has2(e.base);
    p.innerHTML = `<div class="shade" data-tpa="no"></div><div class="pop r40ed" role="dialog" aria-modal="true" aria-labelledby="r40et"><h3 id="r40et">${e.uid ? '改這個範本' : '存一組自己的權限'}</h3>`
      + `<input class="field" id="r40tname" data-k="n" maxlength="40" autocomplete="off" aria-label="範本名稱" placeholder="取個名字，例：不寫進大腦" value="${esc(e.n)}">${e.err ? `<p class="hint r40tb" role="alert">${esc(e.err)}</p>` : ''}${e.cut && old && old.on.some((x) => !GIVES[e.base].includes(x)) ? '<p class="hint">有幾項這一版給不了，已經先拿掉。看過再存。</p>' : ''}${e.up.length ? `<p class="hint"><span>這幾項這一版還不能單獨關，已經先打開：</span>${e.up.map((x) => `<span>${WORD[x][0]}</span>`).join('<i>、</i>')}</p>` : ''}`
      + `<h4>從哪一種開始</h4><div class="r40tg" role="group" aria-label="從哪一種開始">${ORD.map((x) => `<button type="button" class="s" data-tpb="${x}" data-k="b-${x}" aria-pressed="${e.base === x}">${NM[x]}</button>`).join('')}</div>`
      + `<p class="hint">${none ? (e.base === 'dgrs' ? '「完全權限」整台電腦都能動，單獨關一項擋不住。' : '') + '</p><p class="hint">' + (e.uid ? '這一種沒有可以開關的，只能改名字。' : '這一種沒有可以改的，換一種開始。') : OF && ITEMS.some((x) => !DROP.includes(x) && canOff(x, e.base, OF)) ? '灰色的是固定的。' : '這一版只有「更新第二大腦」能單獨關。灰色的是固定的。'}</p>`
      + `<h4>一般</h4><div class="r40ti">${ITEMS.filter((x) => !BIG.includes(x)).map(sw).join('')}</div><h4>影響比較大</h4><div class="r40ti">${BIG.map(sw).join('')}</div>`
      + `<p class="hint">${e.uid ? '<span>只影響之後開的，開著的不變。</span> ' : ''}${none ? '' : saveAsks(e, old) ? '<span>存的時候要按一次指紋。</span> ' : ''}${none || !asks(e) ? '' : '<span>用它開 AI 時，每位要按一次指紋。</span>'}</p>`
      + `<div class="acts">${e.uid && has('perm_template_remove') ? (e.sure ? b('del', '真的刪除', ' red') : b('ask', '刪除', ' r40td')) : ''}${b('no', '取消')}${b('save', '存起來', ' g', none && !e.uid ? ' disabled' : '')}</div></div>`;
    const n = p.querySelector('.r40ed'); n.scrollTop = pos; const f = k && [...n.querySelectorAll('[data-k]')].find((x) => x.dataset.k === k); if (f && !f.disabled) f.focus({ preventScroll: true });
  }
  function shut(k) { ED = null; const p = pop(); if (p && p.querySelector('.r40ed')) p.innerHTML = ''; if (k !== false) again(k); }
  const why = (e) => WHY[codeOf(e)] || (window.r40owner && window.r40owner.said ? window.r40owner.said(e) : '') || (codeOf(e) || (e && e.status) ? `AIB 沒有收，沒有改(${codeOf(e) || e.status})` : '連不上 AIB，沒有改');
  /** 送一個會改範本的動作。編輯窗先收起來(不能蓋住指紋窗),沒成才放回來;指紋窗會蓋掉派工單:做完(成不成都一樣)把派工單畫回來 */
  async function send(type, body, what) { busy = true; const p = pop(); if (p) p.innerHTML = ''; try { return await window.r40owner.act(type, body, tx(what)); } finally { busy = false; } }
  async function save() {
    const e = ED; if (!e || busy || (!has2(e.base) && !e.uid) || !window.r40owner) return; const n = e.n.trim(); e.err = nameBad(n, L || [], e.uid); if (e.err) return draw('n');
    const was = new Set((L || []).map((t) => t.uid)); let r; const p = send(e.uid ? 'perm_template_set' : 'perm_template_add', Object.assign(e.uid ? { tpl_uid: e.uid, rev: e.rev } : {}, { name: n, base: e.base, items: items(e.on) }), e.uid ? `改權限範本「${n}」` : `存成權限範本「${n}」`);
    try { r = await p; } catch (x) { e.err = why(x); if (/^template_(changed|unknown)$/.test(codeOf(x))) { await load(); const t = of(e.uid); if (gone) { ED = null; return undefined; } if (t) { again(); edit(t); ED.err = e.err; return draw('n'); } say = { t: e.err }; return shut('tn'); } if (ED !== e || gone) { ED = null; return undefined; } again(); return draw('save'); }
    await load(); const uid = String((r && r.tpl_uid) || '') || e.uid || ((L || []).find((t) => !was.has(t.uid) && t.name === n) || {}).uid || ''; say = gone ? null : { n, t: e.uid ? '改好了，之後開的才照新的' : '存好了' }; const D0 = window.r40dispatch; if (!e.uid && uid && D0 && D0.useTpl) D0.useTpl(uid); if (e.uid && D0 && D0.tplSaved) D0.tplSaved(e.uid, e.rev, Number.isInteger(r && r.rev) ? r.rev : e.rev + 1); return shut('p-t:' + uid);
  }
  async function drop() {
    const e = ED, t = e && of(e.uid); if (!t || busy) return; const p = send('perm_template_remove', { tpl_uid: t.uid, rev: e.rev }, `刪除權限範本「${t.name}」`);
    try { await p; } catch (x) { e.err = why(x); e.sure = false; if (/^template_(changed|unknown)$/.test(codeOf(x))) { await load(); const n = of(e.uid); if (gone) { ED = null; return; } if (n) { again(); edit(n); ED.err = e.err; draw('ask'); return; } say = { t: e.err }; shut('tn'); return; } if (ED !== e || gone) { ED = null; return; } again(); draw('ask'); return; }
    await load(); say = gone ? null : { n: t.name, t: '刪掉了，開著的 AI 不受影響', w: usable(t) ? t : null }; shut('tu');
  }
  async function undo() {
    const t = say && say.w; if (!t || busy) return; say = { n: t.name, t: '正在放回去…' }; const p = send('perm_template_add', { name: t.name, base: t.base, items: items(t.on) }, `放回權限範本「${t.name}」`); again();
    try { await p; say = gone ? null : { n: t.name, t: '放回來了' }; } catch (x) { say = gone ? null : { n: t.name, t: why(x), w: t }; } await load(); again('tn');
  }
  if (document.addEventListener) {
    document.addEventListener('click', (ev) => {
      const t = ev.target && ev.target.closest ? ev.target.closest('[data-tpa],[data-tpi],[data-tpb]') : null; if (!t) return; ev.preventDefault(); ev.stopImmediatePropagation(); if (t.disabled || busy || locked()) return; const d = t.dataset;
      if (d.tpi) { if (!ED || lock(d.tpi, ED.base, OF)) return; ED.on = flip(ED.on, d.tpi, OF); return draw(); }
      if (d.tpb) { if (!ED) return; if (ED.base === d.tpb) return; ED.off = ED.base === 'work' ? GIVES.work.filter((k) => !ED.on.includes(k)) : ED.off || []; ED.base = d.tpb; ED.on = GIVES[d.tpb].filter((k) => !(d.tpb === 'work' && ED.off.includes(k) && canOff(k, 'work', OF))); ED.cut = false; ED.up = []; return draw(); }
      if (d.tpa === 'new') { const P = window.r40dispatch, m = P && P.baseNow ? P.baseNow() : ''; return edit(null, m && has2(m) ? m : 'work'); }
      if (d.tpa === 'edit') { const x = of(d.uid); return x ? edit(x) : undefined; }
      if (d.tpa === 'no') return shut(ED && ED.uid ? 'te-' + ED.uid : 'tn');
      if (d.tpa === 'ask') { ED.sure = true; return draw('del'); }
      if (d.tpa === 'save') return save(); if (d.tpa === 'del') return drop(); if (d.tpa === 'undo') return undo();
    }, true);
    document.addEventListener('input', (ev) => { if (ED && ev.target && ev.target.id === 'r40tname') { ED.n = ev.target.value; ED.sure = false; } });
    document.addEventListener('keydown', (ev) => { if (!ED || ev.isComposing || ev.keyCode === 229 || busy || locked()) return; if (!pop() || !pop().querySelector('.r40ed')) { ED = null; return; } // 上鎖、別的地方把它收掉了
      if (document.querySelector('#over [data-r40v]')) return; if (ev.key === 'Escape') { ev.preventDefault(); ev.stopImmediatePropagation(); shut(ED.uid ? 'te-' + ED.uid : 'tn'); } else if (ev.key === 'Enter' && ev.target && ev.target.id === 'r40tname') { ev.preventDefault(); save(); } }, true);
  }
  window.r40tpl = { load, of, usable, asks, row, code: codeOf, why: (c) => WHY[c] || '', name: (uid) => (of(uid) || {}).name || '', list: () => (bad ? [] : L || []), noBrand, line: (t) => parts(t).map(tx).join(' · '), editing: () => !!ED, forget() { say = null; gone = true; if (!busy) shut(false); }, init(o) { Object.assign(D, o); }, _t: api, _ed: () => ED, _save: save, _drop: drop, _undo: undo, _edit: edit };
  if (window.__r40tplHook) window.__r40tplHook();
})();
