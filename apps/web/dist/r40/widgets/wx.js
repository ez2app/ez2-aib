/* 由 apps/web/tools/r40-widgets.mjs 從艦長室 page/doll/wx.js 照搬;要改請改來源或搬法,不要手改 */
// SPDX-License-Identifier: Apache-2.0
// 萬年曆天氣:當地氣象單位官方預報(@570a9 10-19 22:2x,Andy「在行事歷上加上當地的氣像局天氣」)
//   只在伺服器端抓(金鑰不進瀏覽器;上萬人共用同一份快取,不會每個人各打一次氣象局)⇒ 頁面打自己的 /api/wx,再交給 CALENDAR.mount({ weather })
//   WX.PLACES[region]                          ⇒ [{ id, name: [zh-TW, en, ja, ko], tz }…](第一個 = 預設)
//   WX.SRC[region]                             ⇒ { name: [四語], url, key: 'CWA' | null }(key = 要授權碼的環境變數代號)
//   await WX.forecast(region, placeId, { fetch, keys, now })  ⇒ { region, place, src, url, at, unit: 'C' | 'F', days: { 'YYYY-MM-DD': { k, text, hi, lo, pop } } }
//       k = 'sun' | 'pcloud' | 'cloud' | 'rain' | 'storm' | 'snow' | 'fog';日期 = 當地日期;缺金鑰 ⇒ throw { code: 'key' };不支援 ⇒ { code: 'none' }
//   WX.cache(ttlMs = 30 分) ⇒ (region, placeId, opt) => Promise(同地點同時間只抓一次;失敗不快取)
//   WX.icon(k, px = 2)                        ⇒ 像素 SVG 字串(格子用)
//   來源:台灣 中央氣象署 F-D0047-091(縣市一週,要授權碼 EZ2_WX_CWA)、日本 気象庁 bosai JSON、美國 NWS api.weather.gov、加拿大 ECCC api.weather.gc.ca
//   要金鑰 / 不准用的地區(台灣沒授權碼、英國、韓國、澳洲)⇒ 挪威氣象局全球預報,approx: true;面板寫「大約」+ gov 政府官方連結
(function () {
  const P = (zh, en, ja, ko, extra) => Object.assign({ name: [zh, en, ja || zh, ko || en] }, extra);
  // 22:3x @74e8b(Andy「地點自動偵測、錯了可手選」):每個地點都要有座標,頁面用 geolocation 挑最近的
  const JPLL = {'130000':[35.6895,139.6917],'270000':[34.6937,135.5023],'140000':[35.4437,139.638],'230000':[35.1815,136.9066],'260000':[35.0116,135.7681],'016000':[43.0618,141.3545],'040000':[38.2682,140.8694],'340000':[34.3853,132.4553],'400000':[33.5904,130.4017],'471000':[26.2124,127.6809]}, CALL = {'on-143':[43.6532,-79.3832],'bc-74':[49.2827,-123.1207],'qc-147':[45.5017,-73.5673],'on-118':[45.4215,-75.6972],'ab-52':[51.0447,-114.0719],'ab-50':[53.5461,-113.4938],'mb-38':[49.8951,-97.1384],'ns-19':[44.6488,-63.5752]};
  const PLACES = {
    TW: [['臺北市', 63, 25.0375, 121.5637], ['新北市', 65, 25.012, 121.4657], ['基隆市', 10017, 25.1276, 121.7392], ['桃園市', 68, 24.9936, 121.301], ['新竹市', 10018, 24.8039, 120.9647], ['新竹縣', 10004, 24.8387, 121.0177],
      ['苗栗縣', 10005, 24.5602, 120.8214], ['臺中市', 66, 24.1477, 120.6736], ['彰化縣', 10007, 24.0809, 120.5385], ['南投縣', 10008, 23.9096, 120.6845], ['雲林縣', 10009, 23.7092, 120.541], ['嘉義市', 10020, 23.4801, 120.4491],
      ['嘉義縣', 10010, 23.4588, 120.2932], ['臺南市', 67, 22.9997, 120.227], ['高雄市', 64, 22.6273, 120.3014], ['屏東縣', 10013, 22.6727, 120.488], ['宜蘭縣', 10002, 24.757, 121.7533], ['花蓮縣', 10015, 23.991, 121.6114],
      ['臺東縣', 10014, 22.7583, 121.1444], ['澎湖縣', 10016, 23.5655, 119.5793], ['金門縣', '09020', 24.4321, 118.3171], ['連江縣', '09007', 26.1602, 119.9517]]
      .map(([n, cid, lat, lon]) => Object.assign(P(n, n), { id: n, lat, lon, tz: 'Asia/Taipei', gov: 'https://www.cwa.gov.tw/V8/C/W/County/County.html?CID=' + cid })),
    JP: [['130000', '東京', 'Tokyo', '도쿄'], ['270000', '大阪', 'Osaka', '오사카'], ['140000', '橫濱', 'Yokohama', '요코하마', '横浜'], ['230000', '名古屋', 'Nagoya', '나고야'], ['260000', '京都', 'Kyoto', '교토'],
      ['016000', '札幌', 'Sapporo', '삿포로'], ['040000', '仙台', 'Sendai', '센다이'], ['340000', '廣島', 'Hiroshima', '히로시마', '広島'], ['400000', '福岡', 'Fukuoka', '후쿠오카'], ['471000', '那霸', 'Naha', '나하', '那覇']]
      .map(([id, zh, en, ko, ja]) => Object.assign(P(zh, en, ja || zh, ko), { id, tz: 'Asia/Tokyo', lat: JPLL[id][0], lon: JPLL[id][1] })),
    US: [['nyc', '紐約', 'New York', 40.7128, -74.006, 'America/New_York'], ['la', '洛杉磯', 'Los Angeles', 34.0522, -118.2437, 'America/Los_Angeles'], ['chi', '芝加哥', 'Chicago', 41.8781, -87.6298, 'America/Chicago'],
      ['hou', '休士頓', 'Houston', 29.7604, -95.3698, 'America/Chicago'], ['sf', '舊金山', 'San Francisco', 37.7749, -122.4194, 'America/Los_Angeles'], ['sea', '西雅圖', 'Seattle', 47.6062, -122.3321, 'America/Los_Angeles'],
      ['mia', '邁阿密', 'Miami', 25.7617, -80.1918, 'America/New_York'], ['dc', '華盛頓', 'Washington, DC', 38.9072, -77.0369, 'America/New_York'], ['hnl', '檀香山', 'Honolulu', 21.3069, -157.8583, 'Pacific/Honolulu']]
      .map(([id, zh, en, lat, lon, tz]) => Object.assign(P(zh, en, en, en), { id, lat, lon, tz })),
    CA: [['on-143', '多倫多', 'Toronto', 'America/Toronto'], ['bc-74', '溫哥華', 'Vancouver', 'America/Vancouver'], ['qc-147', '蒙特婁', 'Montréal', 'America/Toronto'], ['on-118', '渥太華', 'Ottawa', 'America/Toronto'],
      ['ab-52', '卡加利', 'Calgary', 'America/Edmonton'], ['ab-50', '愛德蒙頓', 'Edmonton', 'America/Edmonton'], ['mb-38', '溫尼伯', 'Winnipeg', 'America/Winnipeg'], ['ns-19', '哈利法克斯', 'Halifax', 'America/Halifax']]
      .map(([id, zh, en, tz]) => Object.assign(P(zh, en, en, en), { id, tz, lat: CALL[id][0], lon: CALL[id][1] })),
    GB: [['2643743', '倫敦', 'London', 51.5074, -0.1278], ['2643123', '曼徹斯特', 'Manchester', 53.4808, -2.2426], ['2655603', '伯明罕', 'Birmingham', 52.4862, -1.8904], ['2644210', '利物浦', 'Liverpool', 53.4084, -2.9916],
      ['2650225', '愛丁堡', 'Edinburgh', 55.9533, -3.1883], ['2648579', '格拉斯哥', 'Glasgow', 55.8642, -4.2518], ['2653822', '卡地夫', 'Cardiff', 51.4816, -3.1791], ['2655984', '貝爾法斯特', 'Belfast', 54.5973, -5.9301]]
      .map(([id, zh, en, lat, lon]) => Object.assign(P(zh, en, en, en), { id, lat, lon, tz: 'Europe/London', gov: 'https://www.metoffice.gov.uk/weather/forecast/uk' })),
    KR: [['seoul', '首爾', 'Seoul', '서울', 37.5665, 126.978], ['busan', '釜山', 'Busan', '부산', 35.1796, 129.0756], ['incheon', '仁川', 'Incheon', '인천', 37.4563, 126.7052], ['daegu', '大邱', 'Daegu', '대구', 35.8714, 128.6014],
      ['daejeon', '大田', 'Daejeon', '대전', 36.3504, 127.3845], ['gwangju', '光州', 'Gwangju', '광주', 35.1595, 126.8526], ['ulsan', '蔚山', 'Ulsan', '울산', 35.5384, 129.3114], ['jeju', '濟州', 'Jeju', '제주', 33.4996, 126.5312]]
      .map(([id, zh, en, ko, lat, lon]) => Object.assign(P(zh, en, zh, ko), { id, lat, lon, tz: 'Asia/Seoul', gov: 'https://www.weather.go.kr/w/weather/forecast/short-term.do' })),
    AU: [['sydney', '雪梨', 'Sydney', 'nsw', -33.8688, 151.2093, 'Australia/Sydney'], ['melbourne', '墨爾本', 'Melbourne', 'vic', -37.8136, 144.9631, 'Australia/Melbourne'], ['brisbane', '布里斯本', 'Brisbane', 'qld', -27.4698, 153.0251, 'Australia/Brisbane'],
      ['perth', '伯斯', 'Perth', 'wa', -31.9505, 115.8605, 'Australia/Perth'], ['adelaide', '阿德雷德', 'Adelaide', 'sa', -34.9285, 138.6007, 'Australia/Adelaide'], ['canberra', '坎培拉', 'Canberra', 'nsw', -35.2809, 149.13, 'Australia/Sydney'],
      ['hobart', '荷巴特', 'Hobart', 'tas', -42.8821, 147.3272, 'Australia/Hobart'], ['darwin', '達爾文', 'Darwin', 'nt', -12.4634, 130.8456, 'Australia/Darwin']]
      .map(([id, zh, en, st, lat, lon, tz]) => Object.assign(P(zh, en, en, en), { id, lat, lon, tz, gov: 'https://www.bom.gov.au/' + st + '/forecasts/' + id + '.shtml' })) };
  // 22:2x Andy「寫大約，然後提醒真實現況請看政府官方超鏈結」:要金鑰(台灣沒設授權碼、英國、韓國)或官方 API 不准用(澳洲)的地區 ⇒ 挪威氣象局 MET Norway 全球預報(免金鑰、CC BY 4.0 可商用、要標出處),
  //   回傳 approx: true + gov(那個地點的政府氣象單位頁)⇒ 面板寫「大約」並請看政府官方。台灣設了氣象署授權碼就改官方資料
  const APPROX = { name: ['挪威氣象局 MET Norway', 'MET Norway', 'ノルウェー気象研究所 MET Norway', '노르웨이 기상연구소 MET Norway'], url: 'https://www.met.no/en', license: 'https://api.met.no/doc/License' };
  const SRC = {
    TW: { name: ['中央氣象署', 'Central Weather Administration (Taiwan)', '台湾中央気象署', '대만 중앙기상서'], url: 'https://www.cwa.gov.tw/V8/C/W/County/index.html', key: 'CWA' },
    JP: { name: ['日本氣象廳', 'Japan Meteorological Agency', '気象庁', '일본 기상청'], url: 'https://www.jma.go.jp/bosai/forecast/', key: null },
    US: { name: ['美國國家氣象局', 'National Weather Service', '米国立気象局', '미국 국립기상청'], url: 'https://www.weather.gov/', key: null },
    CA: { name: ['加拿大環境及氣候變遷部', 'Environment and Climate Change Canada', 'カナダ環境・気候変動省', '캐나다 환경기후변화부'], url: 'https://weather.gc.ca/', key: null },
    GB: { name: ['英國氣象局', 'Met Office', '英国気象庁', '영국 기상청'], url: 'https://www.metoffice.gov.uk/', key: 'METOFFICE' },
    KR: { name: ['韓國氣象廳', 'Korea Meteorological Administration', '韓国気象庁', '기상청'], url: 'https://www.weather.go.kr/', key: 'KMA' },
    AU: { name: ['澳洲氣象局', 'Bureau of Meteorology', 'オーストラリア気象局', '호주 기상청'], url: 'https://www.bom.gov.au/', key: null } };
  const UA = 'ez2-calendar/1.0 https://ez2.page';   /* MET Norway 要求 User-Agent 寫明是誰(不放個人 email) */
  const day = (iso) => String(iso).slice(0, 10);
  const localDay = (t, tz) => { try { return new Intl.DateTimeFormat('en-CA', { timeZone: tz, year: 'numeric', month: '2-digit', day: '2-digit' }).format(new Date(t)); } catch (e) { return new Date(t).toISOString().slice(0, 10); } };
  const addDay = (ds, k) => { const [y, m, d] = ds.split('-').map(Number), t = new Date(Date.UTC(y, m - 1, d + k)); return t.toISOString().slice(0, 10); };
  const num = v => { const n = parseFloat(v); return isFinite(n) ? n : null; };
  const slot = (D, ds) => D[ds] || (D[ds] = { k: null, text: '', hi: null, lo: null, pop: null });
  const hiLo = (o, v) => { if (v == null) return; o.hi = o.hi == null ? v : Math.max(o.hi, v); o.lo = o.lo == null ? v : Math.min(o.lo, v); };
  // ---- 天氣種類 ----
  function kCWA(code) { const c = parseInt(code, 10); if (c === 1) return 'sun'; if (c <= 3) return 'pcloud'; if (c <= 7) return 'cloud'; if ([15, 16, 17, 18, 21, 22, 33, 34, 35, 36, 41].includes(c)) return 'storm';
    if ([23, 37, 42].includes(c)) return 'snow'; if (c >= 24 && c <= 28) return 'fog'; return 'rain'; }   /* 氣象署天氣現象代碼:01 晴、02–03 晴時多雲、04–07 多雲 / 陰、08–14 等雨、15–18 雷雨、24–28 霧、42 雪 */
  function kJMA(code) { const c = parseInt(code, 10), h = Math.floor(c / 100); return h === 1 ? (c === 100 ? 'sun' : 'pcloud') : h === 2 ? ([201, 210, 211, 223].includes(c) ? 'pcloud' : 'cloud') : h === 3 ? 'rain' : h === 4 ? 'snow' : 'cloud'; }
  const JMAT = { 1: ['晴', 'Sunny', '晴れ', '맑음'], 2: ['多雲', 'Cloudy', 'くもり', '흐림'], 3: ['雨', 'Rain', '雨', '비'], 4: ['雪', 'Snow', '雪', '눈'] };
  function kNWS(icon) { const s = String(icon || ''); if (/tsra|tornado|hurricane|tropical/.test(s)) return 'storm'; if (/snow|sleet|fzra|blizzard|cold/.test(s)) return 'snow'; if (/rain|showers/.test(s)) return 'rain'; if (/fog|haze|smoke|dust/.test(s)) return 'fog';
    if (/ovc/.test(s)) return 'cloud'; if (/sct|bkn|wind_sct|wind_bkn/.test(s)) return 'pcloud'; return 'sun'; }
  function kECCC(i) { const c = +i; if ([0, 1, 30, 31].includes(c)) return 'sun'; if ([2, 3, 4, 5, 22, 32, 33, 34, 35].includes(c)) return 'pcloud'; if (c === 10 || c === 21) return 'cloud'; if ([19, 39].includes(c)) return 'storm';
    if ([8, 15, 16, 17, 18, 25, 26, 27, 38, 40].includes(c)) return 'snow'; if ([23, 24, 44, 45, 46, 47, 48].includes(c)) return 'fog'; return 'rain'; }
  // ---- 各國轉成同一種格式 ----
  async function getJSON(f, url) { const r = await f(url, { headers: { 'User-Agent': UA, Accept: 'application/json' } }); if (!r.ok) throw Object.assign(new Error('http ' + r.status), { code: r.status === 401 || r.status === 403 ? 'key' : 'http', status: r.status }); return r.json(); }
  // 台灣:F-D0047-091 縣市一週(06–18 / 18–06 兩段)。新版欄位(2025 起:Locations / WeatherElement / ElementValue[{ Weather, WeatherCode }])與舊版(locations / weatherElement / elementValue[{ value }])都吃
  function parseCWA(j, place) {
    const low = o => { if (Array.isArray(o)) return o.map(low); if (o && typeof o === 'object') { const r = {}; for (const [k, v] of Object.entries(o)) r[k.toLowerCase()] = low(v); return r; } return o; }, J = low(j);
    const locs = [].concat(...((J.records && J.records.locations) || []).map(x => x.location || [])), L = locs.find(x => x.locationname === place) || locs[0];
    if (!L) throw Object.assign(new Error('no location'), { code: 'data' });
    const D = {}, el = n => (L.weatherelement || []).find(e => n.includes(String(e.elementname).toLowerCase())) || { time: [] };
    const val = (t, keys) => { for (const ev of t.elementvalue || []) for (const k of keys) if (ev[k] != null && ev[k] !== '' && ev[k] !== ' ') return ev[k]; return null; };
    for (const t of el(['天氣現象', 'wx']).time) { const st = t.starttime || t.datatime, o = slot(D, day(st)), h = +String(st).slice(11, 13); if (o.k && h >= 18) continue; o.text = val(t, ['weather', 'value']) || o.text; const c = val(t, ['weathercode', 'measures']); if (c != null && /^\d+$/.test(c)) o.k = kCWA(c); else if (o.text) o.k = kCWA(/雷/.test(o.text) ? 15 : /雪/.test(o.text) ? 42 : /霧/.test(o.text) ? 24 : /雨/.test(o.text) ? 8 : /晴/.test(o.text) ? (/雲/.test(o.text) ? 2 : 1) : 4); }
    for (const t of el(['最高溫度', 'maxt']).time) hiLo(slot(D, day(t.starttime)), num(val(t, ['maxtemperature', 'value'])));
    for (const t of el(['最低溫度', 'mint']).time) { const o = slot(D, day(t.starttime)), v = num(val(t, ['mintemperature', 'value'])); if (v != null) o.lo = o.lo == null ? v : Math.min(o.lo, v); }
    for (const t of el(['12小時降雨機率', 'pop12h']).time) { const o = slot(D, day(t.starttime)), v = num(val(t, ['probabilityofprecipitation', 'value'])); if (v != null) o.pop = o.pop == null ? v : Math.max(o.pop, v); }
    // 23:0x @74e8b:at 要是氣象署發布時間，不是抓取時間 ⇒ 在回應裡找發布時間欄位(跳過 WeatherElement 裡的預報時間);找不到回 null,面板就不寫時間
    const PUB = ['issuetime', 'publishtime', 'updatetime', 'updatedtime', 'issuedtime', 'releasetime'];
    const findPub = (o, d = 0) => { if (!o || typeof o !== 'object' || d > 6) return null; for (const [k, v] of Object.entries(o)) { if (k === 'weatherelement') continue; if (PUB.includes(k) && typeof v === 'string' && !isNaN(Date.parse(v.replace(' ', 'T')))) return v; }
      for (const [k, v] of Object.entries(o)) { if (k === 'weatherelement') continue; const r = findPub(v, d + 1); if (r) return r; } return null; };
    const pub = findPub(J);
    return { days: D, unit: 'C', at: pub ? new Date(Date.parse(/[zZ]|[+-]\d\d:?\d\d$/.test(pub) ? pub.replace(' ', 'T') : pub.replace(' ', 'T') + '+08:00')).toISOString() : null };
  }
  function parseJMA(j) { const D = {}, [short, week] = j, sa = short.timeSeries[0], a0 = sa.areas[0];
    sa.timeDefines.forEach((t, i) => { const o = slot(D, day(t)); o.k = kJMA(a0.weatherCodes[i]); o.text = String((a0.weathers || [])[i] || '').replace(/\s+/g, ' ').trim(); });
    if (week) { const w = week.timeSeries[0], wa = w.areas[0], tt = week.timeSeries[1], ta = tt.areas[0];
      w.timeDefines.forEach((t, i) => { const o = slot(D, day(t)); if (!o.k) o.k = kJMA(wa.weatherCodes[i]); if (!o.text) o.text = (JMAT[Math.floor(+wa.weatherCodes[i] / 100)] || JMAT[2])[2]; const p = num(wa.pops[i]); if (p != null) o.pop = p; });
      tt.timeDefines.forEach((t, i) => { const o = slot(D, day(t)), hi = num(ta.tempsMax[i]), lo = num(ta.tempsMin[i]); if (hi != null) o.hi = hi; if (lo != null) o.lo = lo; }); }
    const pt = short.timeSeries.find(s => s.areas[0].pops); if (pt) pt.timeDefines.forEach((t, i) => { const o = D[day(t)], p = num(pt.areas[0].pops[i]); if (o && p != null) o.pop = Math.max(o.pop || 0, p); });
    const tm = short.timeSeries.find(s => s.areas[0].temps); if (tm) tm.timeDefines.forEach((t, i) => { const o = D[day(t)], v = num(tm.areas[0].temps[i]); if (!o || v == null) return; if (+t.slice(11, 13) < 9) { if (o.lo == null) o.lo = v; } else if (o.hi == null) o.hi = v; });   /* 短期:00 時 = 朝の最低、09 時 = 日中の最高 */
    return { days: D, unit: 'C', at: short.reportDatetime }; }
  function parseNWS(j) { const D = {}; for (const p of j.properties.periods) { const o = slot(D, day(p.startTime)), v = num(p.temperature);
      if (p.isDaytime) { o.hi = v; o.k = kNWS(p.icon); o.text = p.shortForecast; } else { o.lo = v; if (!o.k) { o.k = kNWS(p.icon); o.text = p.shortForecast; } }
      const pp = p.probabilityOfPrecipitation && num(p.probabilityOfPrecipitation.value); if (pp != null) o.pop = Math.max(o.pop || 0, pp); }
    return { days: D, unit: 'F', at: j.properties.updateTime || j.properties.generatedAt }; }
  function parseECCC(j, tz) { const p = j.properties, fg = p.forecastGroup, D = {}; let ds = localDay(Date.parse(fg.timestamp.en || fg.timestamp), tz);
    for (const f of fg.forecasts) { const nm = (f.period.textForecastName.en || '').toLowerCase(), night = /night/.test(nm), o = slot(D, ds), ab = f.abbreviatedForecast || {};
      for (const t of (f.temperatures && f.temperatures.temperature) || []) { const v = num(t.value.en); if (t.class.en === 'high') o.hi = v; else if (t.class.en === 'low') o.lo = v; }
      const k = ab.icon && kECCC(ab.icon.value), pop = ab.pop && num(ab.pop.value && ab.pop.value.en); if (!night || !o.k) { o.k = k || o.k; o.text = (ab.textSummary && ab.textSummary.en) || o.text; } if (pop != null) o.pop = Math.max(o.pop || 0, pop);
      if (night) ds = addDay(ds, 1); }
    return { days: D, unit: 'C', at: p.lastUpdated }; }
  // MET Norway locationforecast compact:每小時 / 每 6 小時一筆 ⇒ 依當地日期取高低溫;天氣取當地 12 時前後那筆的 next_6_hours(沒有就 next_1 / next_12)
  const METT = { sun: ['晴', 'Clear', '晴れ', '맑음'], pcloud: ['晴時多雲', 'Partly cloudy', '晴れ時々くもり', '구름 조금'], cloud: ['多雲', 'Cloudy', 'くもり', '흐림'], rain: ['雨', 'Rain', '雨', '비'], storm: ['雷雨', 'Thunderstorms', '雷雨', '뇌우'], snow: ['雪', 'Snow', '雪', '눈'], fog: ['霧', 'Fog', '霧', '안개'] };
  function kMET(sym) { const s = String(sym || ''); if (/thunder/.test(s)) return 'storm'; if (/snow|sleet/.test(s)) return 'snow'; if (/rain|showers/.test(s)) return 'rain'; if (/fog/.test(s)) return 'fog'; if (/^clearsky/.test(s)) return 'sun'; if (/^(fair|partlycloudy)/.test(s)) return 'pcloud'; return 'cloud'; }
  function parseMET(j, tz) { const D = {}, best = {};
    for (const e of j.properties.timeseries) { const t = Date.parse(e.time), ds = localDay(t, tz), o = slot(D, ds), v = num(e.data.instant.details.air_temperature); hiLo(o, v);
      const n = e.data.next_6_hours || e.data.next_1_hours || e.data.next_12_hours, sym = n && n.summary && n.summary.symbol_code; if (!sym) continue;
      const hr = +new Intl.DateTimeFormat('en-GB', { timeZone: tz, hour: '2-digit', hourCycle: 'h23' }).format(new Date(t)), score = Math.abs(hr - 10) + (e.data.next_6_hours ? 0 : 3);
      if (best[ds] == null || score < best[ds]) { best[ds] = score; o.k = kMET(sym); o.sym = sym; } }
    for (const o of Object.values(D)) if (o.hi === o.lo && o.k == null) o.hi = o.lo = null;
    return { days: D, unit: 'C', at: j.properties.meta && j.properties.meta.updated_at }; }
  async function forecast(region, placeId, opt = {}) { const f = opt.fetch || (typeof fetch !== 'undefined' && fetch), keys = opt.keys || {}, list = PLACES[region] || [], pl = list.find(x => x.id === placeId) || list[0], S = SRC[region];
    if (!pl || !S) throw Object.assign(new Error('region not supported'), { code: 'none' });
    if (['GB', 'KR', 'AU'].includes(region) || (region === 'TW' && !keys.CWA)) { const r = parseMET(await getJSON(f, 'https://api.met.no/weatherapi/locationforecast/2.0/compact?lat=' + pl.lat.toFixed(4) + '&lon=' + pl.lon.toFixed(4)), pl.tz), lang = Math.max(0, ['zh-TW', 'en', 'ja', 'ko'].indexOf(opt.lang));
      for (const [k, v] of Object.entries(r.days)) { if (v.k == null && v.hi == null) delete r.days[k]; else v.text = v.k ? METT[v.k][region === 'TW' ? 0 : region === 'KR' ? 3 : 1] : ''; }
      return { region, place: pl.id, src: 'MET', approx: true, url: APPROX.url, gov: { name: S.name, url: pl.gov || S.url }, at: r.at || new Date(opt.now != null ? opt.now : Date.now()).toISOString(), unit: 'C', days: r.days }; }   /* 大約 */
    let r, url = S.url;
    if (region === 'TW') {   /* 有授權碼才到這 */
      r = parseCWA(await getJSON(f, 'https://opendata.cwa.gov.tw/api/v1/rest/datastore/F-D0047-091?format=JSON&LocationName=' + encodeURIComponent(pl.id) + '&ElementName=' + ['天氣現象', '最高溫度', '最低溫度', '12小時降雨機率'].map(encodeURIComponent).join(',') + '&Authorization=' + encodeURIComponent(keys.CWA)), pl.id); }
    else if (region === 'JP') { r = parseJMA(await getJSON(f, 'https://www.jma.go.jp/bosai/forecast/data/forecast/' + pl.id + '.json')); url = 'https://www.jma.go.jp/bosai/forecast/#area_type=offices&area_code=' + pl.id; }
    else if (region === 'US') { const pt = await getJSON(f, 'https://api.weather.gov/points/' + pl.lat + ',' + pl.lon); r = parseNWS(await getJSON(f, pt.properties.forecast)); url = 'https://forecast.weather.gov/MapClick.php?lat=' + pl.lat + '&lon=' + pl.lon; }
    else if (region === 'CA') { r = parseECCC(await getJSON(f, 'https://api.weather.gc.ca/collections/citypageweather-realtime/items/' + pl.id + '?f=json&lang=en'), pl.tz); url = 'https://weather.gc.ca/en/location/index.html?coords=' + pl.id; }
    else throw Object.assign(new Error('region not supported'), { code: 'none' });
    for (const [k, v] of Object.entries(r.days)) if (!v.k && v.hi == null && v.lo == null) delete r.days[k];
    return { region, place: pl.id, src: region, approx: false, url, gov: { name: S.name, url: pl.gov || url }, at: r.at || null, fetched: new Date(opt.now != null ? opt.now : Date.now()).toISOString(),   /* at = 官方發布時間(沒有就 null,不拿抓取時間冒充)*/ unit: r.unit, days: r.days }; }
  function cache(ttl = 30 * 60 * 1000) { const M = new Map();
    return (region, placeId, opt = {}) => { const k = region + '|' + placeId, now = opt.now != null ? opt.now : Date.now(), c = M.get(k); if (c && now - c.t < ttl) return c.p;
      const p = forecast(region, placeId, opt); M.set(k, { t: now, p }); p.catch(() => { if (M.get(k) && M.get(k).p === p) M.delete(k); }); if (M.size > 500) M.delete(M.keys().next().value); return p; }; }
  // ---- 像素小圖示(7×7,一層一色)----
  const ICON = { sun: [['#f2b632', ['0001000', '0100010', '0011100', '1011101', '0011100', '0100010', '0001000']]],
    pcloud: [['#f2b632', ['0100000', '0011000', '1011000', '0110000', '0000000', '0000000', '0000000']], ['#a9b4c2', ['0000000', '0000110', '0011111', '0111111', '1111111', '0000000', '0000000']]],
    cloud: [['#8f9bab', ['0000000', '0011000', '0111110', '1111111', '1111111', '0000000', '0000000']]],
    rain: [['#8f9bab', ['0011000', '0111110', '1111111', '0000000', '0000000', '0000000', '0000000']], ['#3a7bd5', ['0000000', '0000000', '0000000', '0000000', '0100100', '1001001', '0010010']]],
    storm: [['#6b7686', ['0011000', '0111110', '1111111', '0000000', '0000000', '0000000', '0000000']], ['#f2b632', ['0000000', '0000000', '0000000', '0001100', '0011000', '0001100', '0011000']]],
    snow: [['#8f9bab', ['0011000', '0111110', '1111111', '0000000', '0000000', '0000000', '0000000']], ['#7fb3e6', ['0000000', '0000000', '0000000', '0000000', '1001001', '0100100', '1001001']]],
    fog: [['#9aa3ad', ['0000000', '1111110', '0000000', '0111111', '0000000', '1111110', '0000000']]] };
  function icon(k, px = 2) { const L = ICON[k]; if (!L) return ''; let r = ''; for (const [col, rows] of L) rows.forEach((row, y) => { for (let x = 0; x < 7; x++) if (row[x] === '1') r += '<rect x="' + x + '" y="' + y + '" width="1" height="1" fill="' + col + '"/>'; });
    return '<svg xmlns="http://www.w3.org/2000/svg" width="' + 7 * px + '" height="' + 7 * px + '" viewBox="0 0 7 7" shape-rendering="crispEdges" aria-hidden="true">' + r + '</svg>'; }
  const api = { PLACES, SRC, APPROX, METT, parseMET, forecast, cache, icon, parseCWA, parseJMA, parseNWS, parseECCC, KINDS: Object.keys(ICON), JMAT };
  if (typeof window !== 'undefined') window.WX = api; if (typeof module !== 'undefined') module.exports = api;
})();
