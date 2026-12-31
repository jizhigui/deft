import { invoke } from "@tauri-apps/api/core";
import "./tips";
import { listen } from "@tauri-apps/api/event";
import { createBoard } from "./board";
import { dockButton, sep } from "./dock";
import { el, isMac } from "./dom";
import type { Item } from "./menu";
import { tile, type IconName } from "./icons";

type Rect = [number, number, number, number];
interface Win { id: number; rect: Rect }
/** pick 选取；count 倒计时；frame 正在录，只剩边框，鼠标可以穿过 */
interface State { purpose: "record" | "shot" | "text"; stage: "pick" | "count" | "frame"; rect: Rect | null; last: Rect | null; windows: Win[]; countdown: boolean }

const $ = (id: string) => document.getElementById(id)!;
const base = $("base") as HTMLCanvasElement, top_ = $("top") as HTMLCanvasElement, tip = $("tip");
const box = $("box"), size = $("size"), ring = $("ring"), dock = $("dock"), root = document.body.classList;
const MIN = 24, GAP = 14, CLICK = 4; // 移动不到 CLICK 算点击
const USE: Record<State["purpose"], [IconName, string, string]> = {
  record: ["record", "rec", "拖出要录的区域，或点一个窗口"], shot: ["crop", "shot", "拖出要截的区域，或点一个窗口"], text: ["read", "read", "框选要识别的文字，或点一个窗口"],
};
const state = await invoke<State | null>("region_state");
let W = innerWidth, H = innerHeight, FULL: Rect = [0, 0, W, H];
let rect: Rect | null = state?.rect ?? null, over: Win | null = null, note = "", sent = false;
const isFull = (r: Rect) => r[0] <= 0 && r[1] <= 0 && r[2] >= W && r[3] >= H;
const record = state?.purpose === "record", shot = state?.purpose === "shot";

function finish(r: Rect | null) {
  if (sent) return;
  sent = true;
  invoke("region_done", { rect: r, keep: rect && !isFull(rect) ? rect : null }).catch(() => invoke("region_done", { rect: null, keep: null }));
}

// ---- 截图：在定格的画面上标注 ----
const photo = document.createElement("canvas");
const board = createBoard({
  base, top: top_, source: photo, host: document.body, changed: () => { shown = ""; if (state) draw(); mark(); },
  clip: () => { const k = base.width / W, [x, y, w, h] = (rect ?? FULL).map((v) => Math.round(v * k)); return [x, y, Math.min(w, base.width - x), Math.min(h, base.height - y)]; },
});
/** 有没有画过东西要告诉后端：这时按别的快捷键不能直接丢掉 */
let marked = false;
function mark() { if (marked !== !!board.count) { marked = !marked; void invoke("region_marked", { on: marked }); } }
void listen("region-ask", () => board.ask());
/** 取来定格的画面。失败时后端会收起选区并说明原因 */
async function freeze() {
  const data = await invoke<ArrayBuffer>("region_image"), [w, h] = new Uint32Array(data, 0, 2);
  photo.width = base.width = top_.width = w;
  photo.height = base.height = top_.height = h;
  photo.getContext("2d")!.putImageData(new ImageData(new Uint8ClampedArray(data, 8), w, h), 0, 0);
  $("photo").hidden = false;
  board.rebuild();
}
/** 用选好的画面：复制、贴到屏幕，或识别文字。失败时留在原处，画好的东西还在 */
async function use(how: "copy" | "float" | "text") {
  if (sent || !rect) return;
  sent = true;
  root.add("busy");
  try { await invoke("region_use", await board.png(), { headers: { how, at: rect.join(","), marked: String(!!board.count) } }); }
  catch (e) { sent = false; note = String(e); if (!shot) rect = null; shown = ""; draw(); }
  root.remove("busy");
}
const cancel = () => finish(null);
/** 截图选好的区域改成录屏，不用重新框 */
async function film() {
  if (sent || !rect || board.count) return;
  if (rect[2] < MIN || rect[3] < MIN) { note = "区域太小，录不了"; shown = ""; return draw(); }
  sent = true;
  try { await invoke("region_film", { rect }); } catch (e) { sent = false; note = String(e); shown = ""; draw(); }
}
/** 识别文字、录屏会收起截图，所以画过之后就不列了 */
const more = (): Item[] => [
  ...(board.count ? [] : [{ icon: "read", text: "识别文字", key: "O", run: () => void use("text") } as Item]),
  { icon: "float", text: "贴到屏幕", key: "P", run: () => void use("float") },
  ...(board.count ? [] : [{ icon: "record", text: "改为录屏", key: "V", run: () => void film() } as Item]),
];
/** 选好了：录屏等着按开始；识字直接识别；截图就地标注 */
function chosen() { chosenAt = performance.now(); if (state!.purpose === "text") void use("text"); else draw(); }

// ---- 画面 ----
const CORNER = "M3 24.5V6.5A3.5 3.5 0 0 1 6.5 3H24.5";
for (const side of ["n", "s", "w", "e", "nw", "ne", "sw", "se"]) {
  const grip = el("span", `grip ${side}`);
  grip.dataset.side = side;
  if (side.length === 2) grip.innerHTML = `<svg viewBox="0 0 26 26"><path class="edge" d="${CORNER}"/><path class="line" d="${CORNER}"/></svg>`;
  box.append(grip);
}
/** 工具条的位置：选区下方，放不下就上方，再不行放旁边，最后才放在里面的底部；不出屏幕。和 overlay.rs 的 hud_place 一致 */
function place(r: Rect) {
  const w = dock.offsetWidth, h = dock.offsetHeight;
  const below = r[1] + r[3] + GAP, above = r[1] - GAP - h;
  let x = Math.max(10, Math.min(r[0] + (r[2] - w) / 2, W - w - 10)), y = below;
  if (below + h + 10 > H) {
    const right = r[0] + r[2] + GAP, left = r[0] - GAP - w;
    if (above >= 34) y = above;
    else if (right + w + 10 <= W) [x, y] = [right, r[1] + (r[3] - h) / 2];
    else if (left >= 10) [x, y] = [left, r[1] + (r[3] - h) / 2];
    else y = r[1] + r[3] - h - (isFull(r) ? 96 : 18);
  }
  Object.assign(dock.style, { left: `${Math.round(x)}px`, top: `${Math.round(y)}px` });
  return y === above;
}
function draw(moving = false) {
  // 窗口是重复使用的，换到另一块屏幕时大小会变，所以每次都读
  if (W !== innerWidth || H !== innerHeight) {
    const full = rect && isFull(rect);
    [W, H] = [innerWidth, innerHeight];
    FULL = [0, 0, W, H];
    if (full) rect = FULL;
  }
  const show = rect ?? over?.rect ?? null;
  root.toggle("held", !!rect && state!.stage !== "frame");
  root.toggle("drawing", shot && !!board.tool);
  root.toggle("aim", !rect && !!over);
  if (rect) untip();
  box.hidden = !show;
  if (show) {
    Object.assign(box.style, { left: `${show[0]}px`, top: `${show[1]}px`, width: `${show[2]}px`, height: `${show[3]}px` });
    box.className = `${rect ? "" : "hover"} ${isFull(show) ? "full" : ""} ${Math.min(show[2], show[3]) < 72 ? "small" : ""} ${state!.stage === "pick" ? "" : "fixed"}`;
  }
  box.querySelectorAll<HTMLElement>(".grip").forEach((g) => { g.hidden = !rect; });
  dock.hidden = moving || state!.stage === "frame";
  let above = false;
  if (!dock.hidden) { if (state!.stage === "pick") drawDock(); above = rect ? place(rect) : (hint(), false); }
  if (state!.stage === "count") placeRing();
  size.hidden = !rect || state!.stage !== "pick" || isFull(rect);
  if (rect && !size.hidden) {
    size.replaceChildren(String(Math.round(rect[2])), el("i", "", "×"), String(Math.round(rect[3])));
    const outside = rect[1] >= 38 && !above;
    Object.assign(size.style, { left: `${Math.max(8, Math.min(rect[0] - (outside ? 4 : -10), W - size.offsetWidth - 8))}px`, top: `${outside ? rect[1] - 34 : rect[1] + 12}px` });
    // 选区太小时放在里面会盖住内容，放到旁边
    if (!outside && (rect[3] < 90 || rect[2] < 120)) {
      const right = rect[0] + rect[2] + 12, fits = right + size.offsetWidth + 8 <= W;
      Object.assign(size.style, { left: `${fits ? right : rect[0] - 12 - size.offsetWidth}px`, top: `${Math.min(rect[1], H - 32)}px` });
    }
  }
}
/** 还没框选时，屏幕下方的一条提示 */
function hint() { Object.assign(dock.style, { left: `${Math.round((W - dock.offsetWidth) / 2)}px`, top: `${H - 48 - 96}px` }); }
let shown = "";
function drawDock() {
  const mode = rect ? (isFull(rect) ? "full" : "area") : "hint", now = `${mode}${note}${state!.countdown}`;
  if (shown === now) return;
  shown = now;
  if (mode === "hint") {
    const [icon, tone, text] = USE[state!.purpose];
    return dock.replaceChildren(tile(icon, tone), el("span", "say", note || text), sep(), dockButton(null, "全屏", full, { key: "F" }), ...(state!.last ? [dockButton(null, "上次区域", last, { key: "R" })] : []), dockButton(null, "取消", cancel, { key: "Esc" }));
  }
  if (shot) return dock.replaceChildren(...(note ? [el("span", "say", note), sep()] : []), ...board.bar({ toggle: true, more: more(), close: cancel, done: () => void use("copy") }));
  const area = dockButton("area", "选区", () => { if (isFull(rect!)) { rect = state!.last && !isFull(state!.last) ? state!.last : null; draw(); } });
  const whole = dockButton("screen", "全屏", full);
  area.setAttribute("aria-pressed", String(mode === "area"));
  whole.setAttribute("aria-pressed", String(mode === "full"));
  const count = dockButton("timer", "倒数 3 秒", () => { state!.countdown = !state!.countdown; draw(); void invoke("settings_set", { name: "rec_countdown", value: state!.countdown, confirmed: false }); });
  count.setAttribute("aria-pressed", String(state!.countdown));
  dock.replaceChildren(el("div", "pair", "", area, whole), count, sep(), dockButton("close", "取消", cancel, { bare: true, key: "Esc" }), dockButton("record", "开始录制", start, { cls: "main", key: "⏎" }));
}
/** 切到全屏前记住当前选区，切回来时还在 */
function keep() { if (rect && !isFull(rect)) state!.last = rect; }
function take(r: Rect) { rect = r; over = null; void invoke("region_held"); chosen(); }
function full() { keep(); take(FULL); }
function last() { if (state!.last) take(state!.last); }

// ---- 头几次使用时，提示跟着鼠标走；之后只在屏幕下方 ----
const seen = () => { try { return Number(localStorage.getItem("tips") ?? 0); } catch { return 9; } };
let tipping = !!state && state.stage === "pick" && !state.rect && seen() < 5;
function placeTip(e: MouseEvent) {
  if (!tipping || rect) return;
  if (tip.hidden) { tip.textContent = USE[state!.purpose][2]; tip.hidden = false; root.add("tipped"); shown = ""; hint(); }
  const w = tip.offsetWidth, x = e.clientX + 18 + w > W ? e.clientX - w - 14 : e.clientX + 18, y = e.clientY + 52 > H ? e.clientY - 42 : e.clientY + 20;
  Object.assign(tip.style, { left: `${x}px`, top: `${y}px` });
}
function untip() {
  if (!tipping) return;
  tipping = false;
  tip.hidden = true;
  root.remove("tipped");
  try { localStorage.setItem("tips", String(seen() + 1)); } catch { /* 记不下来就每次都提示 */ }
}

// ---- 开始与倒计时 ----
let clock = 0;
function start() {
  if (!rect || state!.stage !== "pick") return;
  if (!state!.countdown) return finish(rect);
  state!.stage = "count";
  count();
}
/** 倒数时退一步：回到调整选区，不丢掉选好的区域 */
function back() {
  clearInterval(clock);
  state!.stage = "pick";
  ring.hidden = true;
  shown = "";
  draw();
}
function count() {
  let left = 3;
  const digit = el("b"), say = el("span", "say");
  const tick = () => {
    if (left === 0) { clearInterval(clock); return finish(rect); }
    say.textContent = `${left} 秒后开始录制`;
    const next = el("b", "", String(left));
    ring.lastElementChild!.replaceWith(next);
    left--;
  };
  ring.innerHTML = `<svg viewBox="0 0 34 34"><circle class="rail" cx="17" cy="17" r="15.9"/><circle class="run" cx="17" cy="17" r="15.9" pathLength="100"/></svg>`;
  ring.append(digit);
  tick();
  dock.replaceChildren(say, sep(), dockButton(null, "返回", back, { key: "Esc" }), dockButton("record", "现在开始", () => { clearInterval(clock); finish(rect); }, { cls: "main", key: "⏎" }));
  draw();
  clock = window.setInterval(tick, 1000);
}
function placeRing() {
  const [x, y, w, h] = rect!, room = h - (dock.offsetTop < y + h && dock.offsetTop > y ? 160 : 0);
  ring.hidden = w < 140 || room < 140; // 选区太小时只看工具条上的数字
  Object.assign(ring.style, { left: `${x + w / 2 - 54}px`, top: `${y + h / 2 - 54}px` });
}

// ---- 鼠标 ----
let drag: { side: string; x: number; y: number; from: Rect | null; moved: boolean } | null = null;
const under = (x: number, y: number) => state!.windows.find(({ rect: [a, b, w, h] }) => x >= a && x < a + w && y >= b && y < b + h) ?? null;
/** 最近两次按下时，选区是不是早就选好了。选窗口时习惯性的双击不能当成完成 */
let ready = [false, false], chosenAt = 0;
addEventListener("mousedown", (e) => {
  if ((e.target as HTMLElement).closest?.(".ink")) return; // 在正在输入的文字里点，是要移动光标
  ready = [ready[1], !!rect && performance.now() - chosenAt > 400];
  if (e.button !== 0 || !state || sent || state.stage !== "pick" || dock.contains(e.target as Node)) return;
  let side = "new";
  if (rect && (shot || !isFull(rect))) side = (e.target as HTMLElement).dataset?.side ?? (size.contains(e.target as Node) ? "move" : e.target === box ? "in" : "new");
  if (shot && rect) {
    e.preventDefault();
    note = "";
    if (side === "in" && board.down(e)) return; // 选区里面：拿着工具就是画
    board.finishText();
  }
  if (side === "in") side = isFull(rect!) ? "new" : "move";
  if (side === "new" && board.count) return; // 画过了，点外面不重选
  drag = { side, x: e.clientX, y: e.clientY, from: rect, moved: false };
  void invoke("region_held");
});
addEventListener("mousemove", (e) => {
  if (!state || state.stage !== "pick") return;
  if (board.drawing) return board.move(e);
  placeTip(e);
  if (!drag) {
    const next = rect || dock.contains(e.target as Node) ? null : under(e.clientX, e.clientY);
    if (next !== over) { over = next; draw(); }
    return;
  }
  const dx = e.clientX - drag.x, dy = e.clientY - drag.y;
  if (!drag.moved && Math.hypot(dx, dy) < CLICK) return;
  drag.moved = true;
  over = null;
  note = "";
  const { side, from } = drag, clamp = (v: number, a: number, b: number) => Math.max(a, Math.min(v, b));
  if (side === "new") {
    const x = clamp(e.clientX, 0, W), y = clamp(e.clientY, 0, H);
    rect = [Math.min(drag.x, x), Math.min(drag.y, y), Math.abs(x - drag.x), Math.abs(y - drag.y)];
  } else if (side === "move") rect = [clamp(from![0] + dx, 0, W - from![2]), clamp(from![1] + dy, 0, H - from![3]), from![2], from![3]];
  else {
    let [l, t, r, b] = [from![0], from![1], from![0] + from![2], from![1] + from![3]];
    if (side.includes("w")) l = clamp(l + dx, 0, r - MIN);
    if (side.includes("e")) r = clamp(r + dx, l + MIN, W);
    if (side.includes("n")) t = clamp(t + dy, 0, b - MIN);
    if (side.includes("s")) b = clamp(b + dy, t + MIN, H);
    rect = [l, t, r - l, b - t];
  }
  draw(true);
});
addEventListener("mouseup", (e) => {
  if (board.drawing) board.up();
  if (!drag) return;
  const { side, moved, from } = drag;
  drag = null;
  if (!moved) {
    if (side !== "new" || from) return draw(); // 已有选区时，点一下外面不做事，免得误丢
    const win = under(e.clientX, e.clientY);
    over = null;
    rect = win ? win.rect : FULL;
    return chosen();
  }
  if (record && (rect![2] < MIN || rect![3] < MIN)) { rect = from; note = "区域太小，请重新拖一次"; return draw(); }
  if (!record && side === "new") {
    if (rect![2] < 6 || rect![3] < 6) { rect = from; note = "区域太小，请重新拖一次"; } else return chosen(); // 手抖划出的一条线不截
  }
  draw();
});
addEventListener("dblclick", (e) => { if (e.target !== box || !rect) return; if (record) start(); else if (ready[0] && ready[1] && board.tool !== "text" && !(board.tool && board.count)) void use("copy"); });
addEventListener("contextmenu", (e) => { e.preventDefault(); if (state?.stage === "frame") return; if (board.count) board.ask(); else if (board.leave()) cancel(); }); // 右键容易误点，画过时只问，不当成确认
addEventListener("keydown", (e) => {
  if (!state || state.stage === "frame" || e.isComposing || e.keyCode === 229) return;
  const key = e.key.toLowerCase(), m = isMac ? e.metaKey : e.ctrlKey;
  if (shot && rect && !drag && (key !== "f" || board.count) && board.key(e)) return e.preventDefault(); // 菜单、工具、颜色、撤销
  if (key === "escape") {
    if (e.repeat) return e.preventDefault(); // 按住不放不能一路退到关闭
    // 每按一次退一步：正在拖的作废，倒数回到选区，选区关闭
    if (drag) { rect = drag.from; drag = null; draw(); } else if (state.stage === "count") back(); else if (board.leave()) cancel();
  }
  else if (key === "enter") { if (state.stage === "count") { clearInterval(clock); finish(rect); } else if (record) start(); else if (!e.repeat) void use("copy"); }
  else if (shot && rect && m && ["c", "s"].includes(key)) void use("copy"); // 习惯按 ⌘C、⌘S 的也能完成
  else if (state.stage !== "pick" || drag || m) { /* 屏蔽刷新等 */ }
  else if (shot && rect && key === "o" && !board.count) void use("text");
  else if (shot && rect && key === "p") void use("float");
  else if (shot && rect && key === "v" && !e.repeat) void film();
  else if (key === "f" && !board.count) full();
  else if (key === "r") last();
  else if (rect && !isFull(rect) && key.startsWith("arrow")) nudge(key, e.shiftKey ? 10 : 1, e.altKey);
  e.preventDefault();
});
/** 方向键微调：移动选区；按住 ⌥ 时改大小（动右下角） */
function nudge(key: string, by: number, resize: boolean) {
  const dx = key === "arrowleft" ? -by : key === "arrowright" ? by : 0, dy = key === "arrowup" ? -by : key === "arrowdown" ? by : 0;
  const [x, y, w, h] = rect!, clamp = (v: number, a: number, b: number) => Math.max(a, Math.min(v, b));
  rect = resize ? [x, y, clamp(w + dx, MIN, W - x), clamp(h + dy, MIN, H - y)] : [clamp(x + dx, 0, W - w), clamp(y + dy, 0, H - h), w, h];
  draw();
}

if (state && (record || await freeze().then(() => true, () => false))) {
  root.add(state.stage);
  if (state.stage === "count") count(); else draw();
  new ResizeObserver(() => draw()).observe(document.documentElement);
  await listen<boolean>("rec-paused", (e) => root.toggle("paused", e.payload));
  draw();
  await invoke("region_ready");
}
