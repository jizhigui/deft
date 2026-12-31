import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { dockButton, sep } from "./dock";
import { el } from "./dom";
import { dragOut } from "./dragout";
import { followMouse } from "./hover";
import { actButton, svg } from "./icons";

/** 录制中的 elapsed 是已录的毫秒数，不含暂停；card 的 seconds 是成片长度 */
type Hud = { state: "recording"; elapsed: number; paused: boolean; hotkey: string } | Card | { state: "note"; text: string; detail: string; busy: boolean; undo: boolean; warn: boolean };
interface Front { pid: number; name: string }
/** 见 card.rs 的 View */
type Card = { state: "card"; title: string; detail: string; size: string; bad: boolean; fix: string | null; movie: boolean; gif: boolean; seconds: number; thumb: string | null; saved: boolean; annotate: boolean; to: Front | null; locked: boolean; count: number; esc?: boolean };
let failed = (_: string) => {};
const act = (action: string, to: Front | null = null) => invoke("hud_act", { action, to }).then(() => true, (e) => { failed(String(e)); return false; });
const clock = (s: number) => {
  const two = (n: number) => String(n).padStart(2, "0"), m = Math.floor(s / 60);
  return m < 60 ? `${m}:${two(Math.floor(s % 60))}` : `${Math.floor(m / 60)}:${two(m % 60)}:${two(Math.floor(s % 60))}`;
};
/** 过几秒自己收起；鼠标停在上面时不收 */
function expire(node: HTMLElement, seconds: number) {
  let left = seconds, over = false;
  node.addEventListener("mouseenter", () => { over = true; });
  node.addEventListener("mouseleave", () => { over = false; });
  setInterval(() => { if (!over && --left <= 0) void act("close"); }, 1000);
  return () => { left = Math.max(left, seconds); };
}
const id = <T extends HTMLElement>(name: string, node: T) => { node.id = name; return node; };

let timer = 0, say = (_: string) => {};
function bar(hud: Extract<Hud, { state: "recording" }>) {
  clearInterval(timer);
  const since = Date.now() - hud.elapsed, time = id("time", el("span")), dock = el("div", "dock");
  const tick = () => { time.textContent = said || clock((hud.paused ? hud.elapsed : Date.now() - since) / 1000); };
  let said = ""; // 录制途中要说的话
  tick();
  if (!hud.paused) timer = window.setInterval(tick, 200);
  document.body.classList.toggle("paused", hud.paused);
  dock.setAttribute("role", "status");
  // 重录和放弃会丢掉已录的内容，先问一句；问的时候照常在录
  const ask = () => {
    dock.style.minWidth = `${dock.offsetWidth}px`; // 不让控制条忽宽忽窄
    dock.replaceChildren(id("dot", el("span")), el("span", "say", "不要这段了？"), dockButton(null, "继续录", controls), dockButton(null, "重录", () => void act("restart")), dockButton(null, "放弃", () => void act("discard"), { cls: "stop yes" }));
  };
  const controls = () => dock.replaceChildren(id("dot", el("span")), time, sep(),
    hud.paused ? dockButton("play", "继续", () => void act("resume")) : dockButton("pause", "暂停", () => void act("pause")),
    dockButton("trash", "不要了", ask),
    dockButton("stop", "停止", () => void act("stop"), { cls: "stop", key: hud.hotkey }));
  controls();
  say = (text) => { said = text; tick(); clearTimeout(quiet); quiet = window.setTimeout(() => { said = ""; tick(); }, 2000); };
  let quiet = 0;
  dock.onmousedown = (e) => { if (!(e.target as HTMLElement).closest("button")) void getCurrentWindow().startDragging(); };
  document.body.replaceChildren(dock);
}

/** 完成卡片：先说结果，截图再给一键粘贴。截图和录屏共用，没做成时也是它 */
function card(hud: Card) {
  const card = id("card", el("div")), thing = hud.movie ? "录像" : "截图";
  const close = id("close", el("button", "shut", "", svg("close")));
  close.setAttribute("aria-label", "关闭");
  close.dataset.tip = hud.esc ? "关闭  Esc" : "关闭";
  close.onclick = () => void act("close");
  const title = el("b", "", hud.title), detail = el("small", "", hud.detail), what = id("what", el("div", hud.bad ? "error" : "", "", svg(hud.bad ? "alert" : "check"), el("div", "", "", title, detail)));
  if (hud.thumb) {
    const shot = id("shot", el("button")) as HTMLButtonElement, img = document.createElement("img");
    shot.setAttribute("aria-label", `打开${thing}`);
    shot.dataset.tip = hud.saved ? "点一下打开，按住可以拖走" : "按住可以拖走";
    dragOut(shot, "hud", (reason) => failed(reason));
    if (hud.saved) shot.onclick = () => void act("open");
    img.src = hud.thumb;
    img.alt = "";
    // 接近屏幕比例的铺满；特别扁或特别长的完整显示
    img.onload = () => { const r = img.naturalWidth / img.naturalHeight; if (r > 1.25 && r < 2.8) img.style.objectFit = "cover"; };
    shot.append(img);
    if (hud.movie) shot.append(el("span", "play", "", svg("play")), el("span", "chip long", clock(hud.seconds)));
    card.append(shot);
  } else card.classList.add("plain");
  if (hud.count > 1) { // 连着截了几张：只留最新一张的卡片，其余从这里找
    const all = id("all", el("button", "", `最近 ${hud.count} 张`));
    all.onclick = () => void act("recent");
    what.append(all);
  }
  card.append(close, what);

  const main = id("main", el("div"));
  const button = (cls: string, text: string, run: () => void, icon?: "paste") => { const b = el("button", `big ${cls}`, "", ...(icon ? [svg(icon)] : []), el("span", "", text)); b.onclick = run; return b; };
  let to = hud.to, over = false;
  const draw = () => {
    main.replaceChildren(
      ...(hud.fix ? [button("fix", hud.fix, () => void act("fix"))] : []),
      ...(to ? [button(hud.fix ? "" : "fix", `粘贴到${/^[\x20-\x7e]/.test(to.name) ? " " : ""}${to.name}`, () => void act("paste", to), "paste")] : []));
    main.hidden = !main.childElementCount;
    if (!hud.detail) detail.textContent = `${to ? "可以直接粘贴" : `${hud.movie ? "已复制，" : ""}按 ⌘V 粘贴`}，也能拖走${hud.size && ` · ${hud.size}`}`;
  };
  draw();
  card.append(main);
  if (hud.thumb) {
    // “更多”就地换一排按钮，不弹菜单：卡片小，弹出来会盖住结果和主按钮
    const row = id("acts", el("div")), copy = () => void act("copy").then((ok) => { if (ok) { title.textContent = "已复制"; what.className = ""; what.firstElementChild!.replaceWith(svg("check")); stay(); first(); } });
    let sure = hud.seconds <= 30;
    const gif = () => {
      if (sure) return void act("gif");
      sure = true;
      title.textContent = `录像有 ${clock(hud.seconds)}，GIF 会比较大`;
      detail.textContent = "再点一次“转成 GIF”就开始";
      stay();
    };
    const first = () => row.replaceChildren(
      ...(hud.saved ? [actButton("folder", "打开所在位置", "", false, () => void act("reveal")), actButton("open", "打开", "", false, () => void act("open"))] : []),
      ...(hud.gif ? [actButton("film", "转成 GIF", "", false, gif)] : []), ...(hud.annotate ? [actButton("pen", "标注", "", false, () => void act("annotate"))] : []), actButton("more", "更多", "", false, more));
    const more = () => {
      row.replaceChildren(actButton("copy", "复制", "", false, copy), ...(hud.movie ? [] : [actButton("read", "识别文字", "", false, () => void act("ocr")), actButton("float", "贴到屏幕", "", false, () => void act("float"))]),
        ...(hud.saved ? [actButton("trash", "删除", "", false, () => void act("delete"))] : []),
        actButton("back", "返回", "", false, first)); // 放在“更多”原来的位置：连点两下只是又回来，不会碰到删除
      if (hud.saved) row.children[row.children.length - 2].classList.add("danger");
      if (hud.locked) row.append(button("", "开启一键粘贴", () => void act("allow_paste"), "paste"));
    };
    first();
    card.append(row);
  }
  document.body.classList.add("corner");
  document.body.replaceChildren(id("wrap", el("div", "", "", card)));
  const stay = expire(card, hud.bad ? 20 : 8);
  failed = (reason) => { title.textContent = reason; title.title = reason; what.className = "error"; what.firstElementChild!.replaceWith(svg("alert")); stay(); };
  // 用户切到别的应用，粘贴的去向跟着变；鼠标已经在卡片上时先不变，免得点下去的瞬间换了
  let next: { to: Front | null } | null = null;
  const change = () => { if (next && !over) { to = next.to; next = null; draw(); } };
  card.addEventListener("mouseenter", () => { over = true; });
  card.addEventListener("mouseleave", () => { over = false; change(); });
  if (!hud.movie) void listen<Front | null>("hud-to", (e) => { next = { to: e.payload }; change(); });
}

/** 一句话：识别、复制、删除之后的结果。不抢键盘 */
function note(hud: Extract<Hud, { state: "note" }>) {
  const words = el("span", "say", hud.text), dock = el("div", "dock note", "", hud.busy ? id("dot", el("span")) : svg(hud.warn ? "alert" : "check"), words);
  if (hud.busy) say = (text) => { words.textContent = text; }; // 进度
  if (hud.detail) dock.append(el("small", "", hud.detail));
  if (hud.undo) dock.append(sep(), dockButton("undo", "放回", () => void act("undo")));
  if (hud.warn) dock.classList.add("error");
  document.body.replaceChildren(dock);
  if (hud.busy) return;
  const stay = expire(dock, hud.undo ? 6 : hud.warn ? 4 : 2);
  failed = (reason) => { dock.replaceChildren(svg("alert"), el("span", "say", reason)); dock.classList.add("error"); stay(); };
}

const hud = await invoke<Hud | null>("hud_state");
if (hud?.state === "recording") bar(hud); else if (hud?.state === "note") note(hud); else if (hud) card(hud);
await followMouse();
await listen<string>("hud-say", (e) => say(e.payload));
await listen<Hud>("hud", (e) => { if (e.payload.state === "recording") bar(e.payload); });
if (hud) { await document.querySelector("img")?.decode().catch(() => {}); await invoke("hud_ready"); }
