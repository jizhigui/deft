// 页面上的演示。不收集任何东西，也不连第三方；只向 GitHub 查一次最新版本的下载地址。
const $ = (id) => document.getElementById(id), win = /Windows/.test(navigator.userAgent), calm = matchMedia("(prefers-reduced-motion: reduce)");
const el = (tag, cls = "", ...kids) => { const n = document.createElement(tag); if (cls) n.className = cls; n.append(...kids); return n; };
const stage = $("stage");

// ---- 键盘 ----
const letters = (s) => [...s].map((c) => ["Key" + c, c]);
const shotKey = win ? "KeyE" : "KeyS";
const DEMO = { Space: ["search", "唤起"], KeyC: ["clips", "剪贴板"], [shotKey]: ["shot", "截图"], KeyR: ["record", "录屏"] };
const mods = win ? ["AltLeft"] : ["AltLeft", "ShiftLeft"];
const rows = [
  [["Tab", win ? "Tab" : "⇥", 1.5], ...letters("QWERTYUIOP"), ["BracketLeft", "["], ["BracketRight", "]"], ["Backslash", "\\", 1.5]],
  [["CapsLock", win ? "Caps" : "⇪", 1.9], ...letters("ASDFGHJKL"), ["Semicolon", ";"], ["Quote", "'"], ["Enter", "⏎", 2.1]],
  [["ShiftLeft", win ? "Shift" : "⇧", 2.5], ...letters("ZXCVBNM"), ["Comma", ","], ["Period", "."], ["Slash", "/"], ["ShiftRight", win ? "Shift" : "⇧", 2.5]],
  win ? [["ControlLeft", "Ctrl", 1.4], ["MetaLeft", "Win", 1.2], ["AltLeft", "Alt", 1.2], ["Space", "", 7.2], ["AltRight", "Alt", 1.2], ["ControlRight", "Ctrl", 1.4]]
    : [["Fn", "fn"], ["ControlLeft", "⌃"], ["AltLeft", "⌥", 1.2], ["MetaLeft", "⌘", 1.4], ["Space", "", 6.4], ["MetaRight", "⌘", 1.4], ["AltRight", "⌥", 1.2]],
];
const keys = {};
for (const row of rows) $("board").append(el("div", "row", ...row.map(([code, face, wide = 1]) => {
  const demo = DEMO[code], key = el(demo ? "button" : "span", "key");
  key.style.flexGrow = wide;
  if (demo) { key.classList.add("on"); if (demo[0] === "record") key.classList.add("rec"); if (face) key.append(el("b", "", face)); key.append(el("small", "", demo[1])); key.type = "button"; key.dataset.demo = demo[0]; key.onclick = () => show(demo[0]); }
  else { key.textContent = face; key.style.display = "grid"; key.style.placeItems = "center"; key.ariaHidden = "true"; if (mods.includes(code)) key.classList.add("mod"); if (innerWidth <= 820) key.style.display = ""; }
  return keys[code] = key;
})));
const typing = (e) => /INPUT|TEXTAREA/.test(e.target.tagName);
addEventListener("keydown", (e) => {
  keys[e.code]?.classList.add("down");
  const demo = DEMO[e.code];
  if (!demo || e.repeat || e.metaKey || typing(e)) return;
  const combo = e.altKey, bare = !e.altKey && !e.ctrlKey && !e.shiftKey;
  if (combo || (bare && e.code !== "Space")) { e.preventDefault(); show(demo[0]); } // 单按空格留给滚动页面和按钮
});
addEventListener("keyup", (e) => keys[e.code]?.classList.remove("down"));
addEventListener("blur", () => Object.values(keys).forEach((k) => k.classList.remove("down")));
if (win) $("tip").querySelectorAll("kbd")[1].textContent = "E";

// ---- 演示 ----
let run = 0;
const wait = (ms) => new Promise((ok) => setTimeout(ok, ms));
const toast = (...kids) => { stage.querySelector(".toast")?.remove(); const t = el("div", "toast", ...kids); t.setAttribute("role", "status"); stage.append(t); return t; };
const hit = (title, side, click) => { const b = el("button", "hit", el("b", "", title), el("span", "", side)); b.type = "button"; b.onclick = click; return b; };

const APPS = [["计算器", "jsq jisuanqi calculator"], ["日历", "rl rili calendar"], ["备忘录", "bwl beiwanglu notes"], ["Safari 浏览器", "safari llq liulanqi"], ["系统设置", "xtsz xitongshezhi settings"], ["截图", "jt jietu shot"], ["制作 GIF", "gif zhizuo dongtu 动图"], ["剪贴板历史", "jtb jiantieban lishi clipboard"]];
/** 四则运算、括号、乘方和百分号。自己解析，不执行输入的内容 */
function calc(text) {
  const t = text.replace(/[×x]/gi, "*").replace(/÷/g, "/").match(/\d+\.?\d*|\.\d+|[-+*/^()%]|\S/g) ?? [];
  if (t.length < 2) return null;
  let i = 0;
  const atom = () => { const c = t[i++]; let v; if (c === "(") { v = sum(); if (t[i++] !== ")") throw 0; } else if (c === "-") return -power(); else { if (!/^[\d.]+$/.test(c ?? "")) throw 0; v = +c; } while (t[i] === "%") { i++; v /= 100; } return v; };
  const power = () => { const a = atom(); return t[i] === "^" ? (i++, a ** power()) : a; };
  const times = () => { let a = power(); while (t[i] === "*" || t[i] === "/") a = t[i++] === "*" ? a * power() : a / power(); return a; };
  const sum = () => { let a = times(); while (t[i] === "+" || t[i] === "-") { const op = t[i++], from = i, b = times(), part = t[i - 1] === "%" && i - from === 2 ? a * b : b; a = op === "+" ? a + part : a - part; } return a; };
  try { const v = sum(); return i === t.length && Number.isFinite(v) ? (+v.toPrecision(12)).toLocaleString("en-US", { maximumFractionDigits: 10 }) : null; } catch { return null; }
}
const UNITS = { 公里: [1000, "m"], km: [1000, "m"], 米: [1, "m"], 英里: [1609.344, "m"], kg: [1, "g"], 公斤: [1, "g"], 斤: [.5, "g"], lb: [.45359237, "g"], 磅: [.45359237, "g"], 平方米: [1, "a"], 坪: [400 / 121, "a"], 亩: [2000 / 3, "a"] };
function convert(text) {
  const m = text.trim().match(/^([\d.]+)\s*(\S+?)\s+(?:to\s+)?(\S+)$/i), a = m && UNITS[m[2].toLowerCase()], b = m && UNITS[m[3].toLowerCase()];
  return a && b && a[1] === b[1] ? `${+(m[1] * a[0] / b[0]).toFixed(6)} ${m[3]}` : null;
}
function search(mine) {
  const input = el("input"), rows = el("div");
  input.placeholder = "搜应用，或输入算式"; input.ariaLabel = "试着搜索或计算"; input.autocomplete = "off"; input.spellcheck = false;
  const draw = () => {
    const q = input.value.trim().toLowerCase(), answer = calc(q) ?? convert(q), out = [];
    if (answer) out.push(hit(answer, "粘贴 ⏎", () => toast(`已粘贴 ${answer}`)));
    out.push(...APPS.filter(([n, a]) => !q || n.toLowerCase().includes(q) || a.split(" ").some((w) => w.startsWith(q))).slice(0, 4 - out.length).map(([n]) => hit(n, "打开 ⏎", () => toast(`这里只是演示，装好后会直接打开“${n}”`))));
    rows.replaceChildren(...(out.length ? out : [el("p", "none", "演示里只有几个应用，试试 jsq、1280.5*3 或 10公里 英里")]));
  };
  input.oninput = () => { stage.querySelector(".toast")?.remove(); draw(); };
  let used = false; // 访客一碰，自动演示就停
  input.onpointerdown = input.onkeydown = (e) => { if (!used && e.type === "pointerdown") { input.value = ""; draw(); } used = true; if (e.key === "Enter") rows.querySelector(".hit")?.click(); if (e.key === "Escape") input.blur(); };
  stage.replaceChildren(el("div", "panel", input, rows));
  draw();
  if (calm.matches) { input.value = "1280.5*3"; return draw(); }
  (async () => { for (const text of ["jsq", "1280.5*3", "10公里 英里"]) {
    await wait(900); if (used || mine !== run) return;
    input.value = "";
    for (const c of text) { if (used || mine !== run) return; input.value += c; draw(); await wait(95); }
    await wait(1500);
  } })();
}
function clips() {
  const text = el("p"), caret = el("i", "caret");
  text.append("会议改到", caret);
  const items = ["明天下午三点", "二楼会议室", "example.com/agenda", "带上上周的数据"];
  const list = el("div", "list", el("h3", "", "剪贴板历史，点一条试试"), ...items.map((t, i) => { const b = hit(t, ["刚刚", "2 分钟前", "14 分钟前", "昨天"][i], () => { text.querySelector("mark")?.replaceWith(text.querySelector("mark").textContent); caret.before(el("mark", "", t)); if (text.textContent.length > 70) { text.replaceChildren("会议改到", caret); } }); return b; }));
  stage.replaceChildren(el("div", "split", list, el("div", "note", el("h3", "", "正在写的消息"), text)));
}
/** 截图和录屏：真的可以划 */
function region(mine, record) {
  const area = el("div", "area", el("span")), desk = el("div", "desk", el("div", "sheet", el("h3", "", "季度数据"), el("div", "bars", ...[34, 52, 45, 70, 61, 92].map((h) => { const b = el("i"); b.style.height = h + "%"; return b; }))), area);
  area.hidden = true;
  stage.replaceChildren(desk);
  toast(record ? "按住拖一块区域，就开始录" : "按住拖一块区域来截图");
  let from = null, busy = false;
  const at = (e) => { const r = desk.getBoundingClientRect(); return [Math.max(0, Math.min(r.width, e.clientX - r.left)), Math.max(0, Math.min(r.height, e.clientY - r.top))]; };
  const put = (x, y, w, h) => { area.hidden = false; Object.assign(area.style, { left: x + "px", top: y + "px", width: w + "px", height: h + "px" }); area.firstChild.textContent = `${Math.round(w)} × ${Math.round(h)}`; };
  const done = async () => {
    if (!record) return void toast("截图已复制，直接粘贴就行");
    busy = true; desk.classList.add("recording");
    const time = el("span", "", "0:00"), stop = el("button", "", "停止"); stop.type = "button";
    const box = toast(time, stop); box.setAttribute("role", "group");
    let s = 0; const tick = setInterval(() => { if (mine !== run) return clearInterval(tick); time.textContent = `0:${String(++s).padStart(2, "0")}`; if (s >= 30) stop.click(); }, 1000);
    stop.onclick = async () => { clearInterval(tick); desk.classList.remove("recording"); toast("正在转成 GIF…"); await wait(900); if (mine !== run) return; toast(win ? "GIF 已复制（目前仅 macOS）" : "GIF 已复制，直接粘贴就行"); area.hidden = true; busy = false; };
  };
  desk.onpointerdown = (e) => { if (busy) return; from = at(e); desk.setPointerCapture(e.pointerId); put(...from, 0, 0); };
  desk.onpointermove = (e) => { if (!from) return; const p = at(e); put(Math.min(from[0], p[0]), Math.min(from[1], p[1]), Math.abs(p[0] - from[0]), Math.abs(p[1] - from[1])); };
  desk.onpointerup = () => { if (!from) return; from = null; if (area.offsetWidth < 24 || area.offsetHeight < 24) { area.hidden = true; return; } void done(); };
  desk.onpointercancel = () => { from = null; area.hidden = true; };
}
function show(name) {
  const mine = ++run;
  for (const [code, [demo]] of Object.entries(DEMO)) keys[code].setAttribute("aria-pressed", String(demo === name));
  if (name === "search") search(mine); else if (name === "clips") clips(); else region(mine, name === "record");
}
show("search");

// ---- 下载 ----
const links = () => { if (!win) return; const exe = document.querySelector("a.cap[data-ext='.exe']"); $("get").href = exe.href; $("get").textContent = "下载 Windows 试用版"; $("other").textContent = "macOS 版"; };
links();
fetch("https://api.github.com/repos/jizhigui/deft/releases/latest").then((r) => r.ok ? r.json() : null).then((r) => {
  for (const a of document.querySelectorAll("[data-ext]")) { const f = r?.assets?.find((x) => x.name.endsWith(a.dataset.ext)); if (f?.browser_download_url.startsWith("https://github.com/jizhigui/deft/")) a.href = f.browser_download_url; }
  if (!win) $("get").href = document.querySelector("[data-ext='.dmg']").href; links();
}).catch(() => {}); // 查不到就用页面里写好的地址
