// node -r 預載(b58db,9ad07 C9 (f)):把真時鐘往後撥。AIB_SHIFT_DAYS = 天數(可小數),或 AIB_SHIFT_TO = 目標時刻(ISO)。
// Date.now()、不帶參數的 new Date()、Date() 都跟著撥;帶參數的 new Date(x) 不動。vm 新開的環境(createContext / runInNewContext)沒自己給 Date 的也換成撥過的。
const R = Date;
const off = process.env.AIB_SHIFT_TO ? R.parse(process.env.AIB_SHIFT_TO) - R.now() : Math.round(Number(process.env.AIB_SHIFT_DAYS || 0) * 86400000);
if (off) {
  class D extends R {
    constructor(...a) { if (a.length === 0) super(R.now() + off); else super(...a); }
    static now() { return R.now() + off; }
  }
  const wrap = (C) => new Proxy(C, { apply: () => new C().toString() });
  globalThis.Date = wrap(D);
  // 每個 vm 環境各給一份(子類別):測試在環境裡寫 Date.now = … 只改那一份,不漏回主程式
  const vm = require('vm'), put = (o) => { if (o && typeof o === 'object' && !Object.prototype.hasOwnProperty.call(o, 'Date')) o.Date = wrap(class extends D {}); return o; };
  const cc = vm.createContext, rn = vm.runInNewContext;
  vm.createContext = (o, ...r) => cc.call(vm, put(o || {}), ...r);
  vm.runInNewContext = (code, o, ...r) => rn.call(vm, code, put(o || {}), ...r);
  process.stderr.write('shift.cjs: 時鐘撥到 ' + new D().toString() + '\n');
}
