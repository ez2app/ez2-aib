/* 由 apps/web/tools/r40-widgets.mjs 從艦長室 page/index.html「真空管 HH:MM:SS」 照搬;要改請改來源或搬法,不要手改 */
window.__nixieMount = (box) => {
    if (box) {
      const tubes = [], mkT = sec => { const t = document.createElement('span'); t.className = 'nt' + (sec ? ' sec' : ''); t.innerHTML = '<span class="ghost"></span><span class="d"></span>'; t.setAttribute('aria-hidden', 'true'); box.appendChild(t); tubes.push(t); return t; };
      const mkC = (sec, blink) => { const c = document.createElement('span'); c.className = 'nc' + (sec ? ' sec' : '') + (blink ? ' blink' : ''); c.setAttribute('aria-hidden', 'true'); box.appendChild(c); };
      mkT(); mkT(); mkC(false, true); mkT(); mkT(); mkC(true); mkT(true); mkT(true);
      const tick = () => {
        const d = new Date(), str = [d.getHours(), d.getMinutes(), d.getSeconds()].map(v => String(v).padStart(2, '0')).join(''), still = matchMedia('(prefers-reduced-motion: reduce)').matches;
        box.classList.toggle('still', still);
        tubes.forEach((t, i) => { const dEl = t.lastChild, old = dEl.textContent; if (old === str[i]) return; dEl.textContent = str[i];
          if (old && !still) { t.firstChild.textContent = old; t.classList.remove('flip'); void t.offsetWidth; t.classList.add('flip'); } });
        const lbl = str.slice(0, 2) + ':' + str.slice(2, 4); if (box.getAttribute('aria-label') !== lbl) { box.setAttribute('aria-label', lbl); box.title = lbl + ':' + str.slice(4); }
      };
      let iv = 0; const st = setTimeout(() => { tick(); iv = setInterval(() => { if (!document.hidden) tick(); }, 1000); }, 1000 - Date.now() % 1000); tick();
      return () => { clearTimeout(st); clearInterval(iv); box.textContent = ''; };
    } };
