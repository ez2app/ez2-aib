// r40 三層之間的 postMessage 收緊(afb95 REVIEW-r40b-postmessage-1de7ca67c4 M1 / M2;DESIGN-r40b-frame-csp「送一律指定 location.origin」)
// r40-split / r40-chat / r40-flow 搬 r40b 原稿時都過這一關:
//   PM2 送:postMessage(x,'*') ⇒ postMessage(x,location.origin)(往 parent、往子框都一樣)
//   PM1 收:addEventListener('message',e=>{ 開頭先 if(e.origin!==location.origin)return;
//          parentOnly(流程頁)再加 e.source!==parent
// 搬完還有 '*' 目標或沒核 origin 的收信處就停,不產半套
const HEAD_RE = /addEventListener\('message',\s*(\(e\)|e)\s*=>\s*\{/g;

// 從 i(指在 '(' 上)找到對應的 ')';跳過字串與樣板字串
function closeOf(s, i) {
  let d = 0;
  for (let j = i; j < s.length; j++) {
    const c = s[j];
    if (c === "'" || c === '"' || c === '`') {
      for (j++; j < s.length && s[j] !== c; j++) if (s[j] === '\\') j++;
      continue;
    }
    if (c === '(') d++;
    else if (c === ')' && --d === 0) return j;
  }
  return -1;
}

export function pmLock(s, name, die, opt = {}) {
  let out = '', at = 0, sends = 0;
  for (let i = s.indexOf('postMessage('); i >= 0; i = s.indexOf('postMessage(', i + 1)) {
    const o = i + 'postMessage'.length, c = closeOf(s, o);
    if (c < 0) die(name + ':postMessage 找不到收尾');
    const call = s.slice(o, c + 1);
    if (!/,\s*'\*'\)$/.test(call)) continue; // 已經指定目標的不動(核的時候還是要沒有 '*')
    out += s.slice(at, o) + call.replace(/,\s*'\*'\)$/, ',location.origin)');
    at = c + 1; sends++;
  }
  s = out + s.slice(at);
  let gets = 0;
  s = s.replace(HEAD_RE, (m, p) => {
    gets++;
    return `addEventListener('message',${p}=>{if(e.origin!==location.origin${opt.parentOnly ? '||e.source!==parent' : ''})return;`;
  });
  const left = (s.match(/postMessage\(/g) || []).length;
  if (/postMessage\([^;]*,\s*'\*'\)/.test(s)) die(name + ":還有 postMessage 用 '*'");
  const heads = (s.match(/addEventListener\('message'/g) || []).length;
  if (heads !== gets) die(name + `:有 ${heads - gets} 個收信處不是 e=>{ 開頭,沒法加 origin 核對`);
  return { s, sends, gets, left };
}
