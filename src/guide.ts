/** 新手指引：第一次使用，或搜“新手指引”时出现。用到才加载，和主面板打字那条路互不影响。
 *  一块立体键盘贯穿始终：按真键盘，画面里的键跟着动；讲到哪个功能，就点亮它的快捷键。 */
import "./guide.css";
import { invoke } from "@tauri-apps/api/core";
import { el, isMac } from "./dom";
import { keycaps, svg, tile } from "./icons";

export interface Guide {
  key(e: KeyboardEvent): void;
  /** 面板又被叫出来了；clip 表示按的是剪贴板快捷键。返回 false 时这次先不看指引 */
  shown(mode: string): boolean;
  /** 面板收起了：停下所有动画 */
  rest(): void;
}
/** record：用户选了开始记录剪贴板。done：看到了最后，不是中途跳过 */
interface Options { box: HTMLElement; name: string; keys: { name: string; label: string; active: boolean }[]; recording: boolean; end(record: boolean, done: boolean): void }

const calm = matchMedia("(prefers-reduced-motion: reduce)");

// ---- 键盘 ----
/** 键的编号用 KeyboardEvent.code。[编号, 键面, 宽度] */
type Cap = [string, string, number?];
const letters = (s: string): Cap[] => [...s].map((c) => [`Key${c}`, c]);
const ROWS: Cap[][] = [
  [["Backquote", "`"], ...[..."1234567890"].map((c): Cap => [`Digit${c}`, c]), ["Minus", "-"], ["Equal", "="], ["Backspace", isMac ? "⌫" : "←", 1.6]],
  [["Tab", isMac ? "⇥" : "Tab", 1.6], ...letters("QWERTYUIOP"), ["BracketLeft", "["], ["BracketRight", "]"], ["Backslash", "\\"]],
  [["CapsLock", isMac ? "⇪" : "Caps", 1.85], ...letters("ASDFGHJKL"), ["Semicolon", ";"], ["Quote", "'"], ["Enter", "⏎", 1.85]],
  [["ShiftLeft", isMac ? "⇧" : "Shift", 2.4], ...letters("ZXCVBNM"), ["Comma", ","], ["Period", "."], ["Slash", "/"], ["ShiftRight", isMac ? "⇧" : "Shift", 2.4]],
  isMac ? [["Fn", "fn"], ["ControlLeft", "⌃"], ["AltLeft", "⌥"], ["MetaLeft", "⌘", 1.3], ["Space", "", 6.1], ["MetaRight", "⌘", 1.3], ["AltRight", "⌥"], ["ArrowLeft", "←"], ["ArrowDown", "↓"], ["ArrowRight", "→"]]
    : [["ControlLeft", "Ctrl", 1.3], ["MetaLeft", "Win", 1.1], ["AltLeft", "Alt", 1.1], ["Space", "", 6.6], ["AltRight", "Alt", 1.1], ["ControlRight", "Ctrl", 1.3], ["ArrowLeft", "←"], ["ArrowDown", "↓"], ["ArrowRight", "→"]],
];
const MODS: Record<string, string> = { "⌃": "ControlLeft", Ctrl: "ControlLeft", "⌥": "AltLeft", Alt: "AltLeft", "⇧": "ShiftLeft", Shift: "ShiftLeft", "⌘": "MetaLeft", Win: "MetaLeft" };
const PUNCT: Record<string, string> = { "`": "Backquote", "-": "Minus", "=": "Equal", "[": "BracketLeft", "]": "BracketRight", "\\": "Backslash", ";": "Semicolon", "'": "Quote", ",": "Comma", ".": "Period", "/": "Slash" };
/** “⌥⇧C”“Alt+C” → 键盘上的几个键 */
function codes(label: string) {
  const parts = [...keycaps(label).children].map((c) => c.textContent!);
  return parts.map((p) => MODS[p] ?? PUNCT[p] ?? (p === "空格" ? "Space" : /^[A-Z]$/.test(p) ? `Key${p}` : /^\d$/.test(p) ? `Digit${p}` : p));
}

function keyboard() {
  const caps = new Map<string, { node: HTMLElement; light: HTMLElement; x: number; y: number }>();
  const board = el("div", "g-board", "", ...ROWS.map((row, y) => {
    let x = 0;
    return el("div", "g-row", "", ...row.map(([code, face, wide = 1]) => {
      const light = el("i"), node = el("span", "g-key", "", el("b", "", face), light);
      node.style.flexGrow = String(wide);
      caps.set(code, { node, light, x: x + wide / 2, y });
      x += wide;
      return node;
    }));
  }));
  /** 从一个键向四周荡开的光 */
  const wave = (code: string, power = 1) => {
    const from = caps.get(code);
    if (!from || calm.matches) return;
    for (const { node, light, x, y } of caps.values()) {
      const far = Math.hypot(x - from.x, (y - from.y) * 1.25), strong = power * Math.max(0, 1 - far / 13);
      if (strong < .04) continue;
      const time = { delay: far * 42, duration: 620, easing: "ease-out" };
      light.animate([{ opacity: 0 }, { opacity: strong, offset: .22 }, { opacity: 0 }], time);
      node.animate([{ translate: "0 0" }, { translate: `0 ${-5 * strong}px`, offset: .22 }, { translate: "0 0" }], time);
    }
  };
  const press = (code: string, down: boolean) => {
    const cap = caps.get(code);
    if (!cap || cap.node.classList.contains("down") === down) return;
    cap.node.classList.toggle("down", down);
    if (down) wave(code);
  };
  return {
    board, wave, press,
    release: () => caps.forEach((c) => c.node.classList.remove("down")),
    /** 点亮一组快捷键，其余的暗下去 */
    lit: (label: string, red = false) => {
      const on = label ? codes(label) : [];
      board.classList.toggle("red", red);
      caps.forEach((c, code) => c.node.classList.toggle("lit", on.includes(code)));
      const last = on[on.length - 1];
      if (last) wave(last, .8);
    },
  };
}

// ---- 演示 ----
/** 换页或收起后，上一段演示从下一个停顿处中止 */
class Gone extends Error {}
type Wait = (ms: number) => Promise<void>;
interface Page { title: string; text: string; keys: string; play?: (stage: HTMLElement, wait: Wait) => Promise<void> }

async function type(into: HTMLElement, text: string, wait: Wait) {
  into.textContent = "";
  for (const c of text) { into.textContent += c; await wait(85); }
}
const CALCULATOR = "/System/Applications/Calculator.app";
/** 搜应用、算数、换算：都在同一个输入框里 */
async function playSearch(stage: HTMLElement, wait: Wait) {
  const text = el("span", "g-typed"), row = el("div", "g-hit");
  stage.replaceChildren(el("div", "g-panel", "", el("div", "g-input", "", svg("search"), text, el("i", "g-caret")), row));
  const src = isMac ? await invoke<string | null>("icon", { path: CALCULATOR, size: 64 }).catch(() => null) : null;
  let app: HTMLElement = tile("calc");
  if (src) { const img = document.createElement("img"); img.src = src; img.className = "icon"; app = img; }
  const demos: [string, Node, string, string, string][] = [
    ["jsq", app, "计算器", "拼音首字母也能找到", "打开"],
    ["1280.5*3", tile("calc"), "3,841.5", "直接输入算式", "粘贴"],
    ["10公里 英里", tile("calc"), "6.213712 英里", "单位换算", "粘贴"],
  ];
  for (;;) for (const [typed, icon, title, sub, what] of demos) {
    row.className = "g-hit";
    await wait(260);
    await type(text, typed, wait);
    row.replaceChildren(icon, el("div", "", "", el("strong", "", title), el("small", "", sub)), el("span", "g-do", "", document.createTextNode(what), el("kbd", "cap", "⏎")));
    row.className = "g-hit on";
    await wait(1900);
  }
}
/** 点一下历史里的内容，它飞到光标的位置 */
async function playClips(stage: HTMLElement, wait: Wait) {
  const items: [Parameters<typeof tile>[0], string][] = [["text", "明天下午三点，二楼会议室"], ["link", "example.com/guide"], ["image", "图片 1200×800"]];
  const cards = items.map(([icon, text]) => el("div", "g-clip", "", tile(icon), el("span", "", text)));
  const typed = el("span", "g-typed"), chat = el("div", "g-chat", "", el("small", "", "正在写的消息"), el("p", "", "", document.createTextNode("开会改到"), typed, el("i", "g-caret"))), mouse = el("i", "g-mouse");
  stage.replaceChildren(el("div", "g-clips", "", ...cards), chat, mouse);
  for (;;) {
    typed.textContent = "";
    for (const c of cards) c.className = "g-clip";
    mouse.className = "g-mouse";
    await wait(350);
    for (const c of [...cards].reverse()) { c.classList.add("in"); await wait(170); }
    await wait(500);
    mouse.classList.add("go");
    await wait(750);
    mouse.classList.add("tap");
    cards[0].classList.add("on");
    await wait(220);
    const from = cards[0].getBoundingClientRect(), to = typed.getBoundingClientRect(), ghost = cards[0].cloneNode(true) as HTMLElement;
    if (!calm.matches) {
      ghost.classList.add("ghost");
      const home = stage.getBoundingClientRect();
      Object.assign(ghost.style, { left: `${from.left - home.left}px`, top: `${from.top - home.top}px`, width: `${from.width}px` });
      stage.append(ghost);
      ghost.animate([{ transform: "none", opacity: 1 }, { transform: `translate(${(to.left - from.left) * .55}px, ${(to.top - from.top) * .55 - 34}px) scale(.8)`, opacity: 1, offset: .55 }, { transform: `translate(${to.left - from.left - 40}px, ${to.top - from.top - 10}px) scale(.45)`, opacity: 0 }], { duration: 520, easing: "ease-in-out", fill: "forwards" });
      try { await wait(500); } finally { ghost.remove(); }
    }
    typed.textContent = items[0][1];
    chat.classList.add("got");
    await wait(2300);
    chat.classList.remove("got");
  }
}
/** 划一块区域截图；再划一块录屏 */
function playCapture(shot: string, record: string, lit: (label: string, red?: boolean) => void) {
  return async (stage: HTMLElement, wait: Wait) => {
    const size = el("span", "chip"), area = el("div", "g-area", "", size), said = el("div", "g-said chip");
    const line = document.createElementNS("http://www.w3.org/2000/svg", "svg"), path = document.createElementNS("http://www.w3.org/2000/svg", "path");
    line.setAttribute("viewBox", "0 0 120 60");
    path.setAttribute("d", "M10 50L104 14M82 10l24 3-13 21");
    line.append(path);
    area.append(line);
    const bars = [38, 62, 46, 78, 56, 90].map((h) => { const b = el("i"); b.style.height = `${h}%`; return b; });
    const desk = el("div", "g-desk", "", el("div", "g-win", "", el("div", "g-dots", "", el("i"), el("i"), el("i")), el("div", "g-bars", "", ...bars)), area, said);
    stage.replaceChildren(desk);
    const grow = async (w: number, h: number) => {
      const steps = calm.matches ? 1 : 26;
      for (let i = 1; i <= steps; i++) {
        const k = 1 - (1 - i / steps) ** 3, [a, b] = [Math.round(w * k), Math.round(h * k)];
        Object.assign(area.style, { width: `${a}px`, height: `${b}px` });
        size.textContent = `${a * 4} × ${b * 4}`;
        await wait(16);
      }
    };
    for (;;) {
      desk.className = "g-desk";
      Object.assign(area.style, { width: "0", height: "0" });
      lit(shot);
      await wait(600);
      desk.classList.add("pick");
      await grow(236, 104);
      await wait(250);
      if (isMac) { desk.classList.add("draw"); await wait(900); }
      desk.classList.add("flash");
      said.textContent = "已复制，直接粘贴";
      desk.classList.add("say");
      await wait(1700);
      desk.className = "g-desk";
      Object.assign(area.style, { width: "0", height: "0" });
      lit(record, true);
      await wait(600);
      desk.classList.add("pick");
      await grow(236, 104);
      desk.classList.add("rec", "say");
      for (let s = 0; s < 4; s++) { said.textContent = `0:0${s}`; await wait(700); }
    }
  };
}

// ---- 流程 ----
export function openGuide({ box, name, keys, recording, end }: Options): Guide {
  const label = (n: string) => keys.find((k) => k.name === n && k.active)?.label ?? "";
  const [panel, clips, shot, record] = ["panel", "clips", "shot", "record"].map(label);
  const board = keyboard();
  const pages: Page[] = [
    { title: name, text: panel ? "从任何地方叫出来。现在就试：按一次收起，再按一次回来" : "双击应用图标就能叫出来，也可以在设置里加一个快捷键", keys: panel },
    { title: "想找什么，直接打字", text: "应用、文件、算式、单位换算，都在这一个输入框里", keys: "", play: playSearch },
    { title: "点一下，就填到光标那里", text: "复制过的文字、图片和文件都能找回来", keys: clips, play: playClips },
    { title: "划一块，截图或录屏", text: isMac ? "鼠标在哪块屏幕，就在哪块屏幕上划。截图能标注，录屏能转成 GIF" : "截图会自动进入剪贴板历史，随时能找回", keys: shot, play: playCapture(shot, record, board.lit) },
    recording ? { title: "准备好了", text: "以后想再看一遍，搜“新手指引”", keys: panel }
      : { title: "要记住你复制过的内容吗？", text: "只加密保存在这台电脑上，不会上传。标记为敏感的内容不记录，但并非所有应用都会标记，所以可能漏掉个别密码。随时可以暂停、排除应用或清空", keys: clips },
  ];
  const last = pages.length - 1;
  let at = -1, run = 0, cameAt = 0, asleep = false, over = false;

  const title = el("h1"), caps = el("div", "g-caps"), text = el("p"), stage = el("div", "g-stage"), dots = el("div", "g-dots-nav"), buttons = el("div", "g-buttons");
  const head = el("div", "g-head", "", title, text, caps);
  head.setAttribute("aria-live", "polite");
  stage.setAttribute("aria-hidden", "true");
  const scene = el("div", "g-scene", "", el("div", "g-tilt", "", board.board));
  scene.setAttribute("aria-hidden", "true");
  box.replaceChildren(scene, head, stage, el("footer", "", "", dots, buttons));

  const button = (cls: string, words: string, key: string, click: () => void) => {
    const b = el("button", cls, "", document.createTextNode(words), el("kbd", "", key));
    b.tabIndex = -1;
    b.onmousedown = (e) => e.preventDefault();
    b.onclick = click;
    return b;
  };
  const finish = (yes: boolean, done: boolean) => {
    if (over) return;
    over = true;
    run++;
    removeEventListener("keyup", up);
    end(yes, done);
  };
  /** 演示从头播放。每次重播都让上一段作废 */
  const play = () => {
    const mine = ++run, page = pages[at];
    const wait: Wait = (ms) => new Promise((ok, no) => setTimeout(() => mine === run ? ok() : no(new Gone()), ms));
    if (page.play) page.play(stage, wait).catch((e) => { if (!(e instanceof Gone)) console.error(e); });
    else if (at === 0) void (async () => { await wait(1300); for (;;) { board.wave(codes(panel).at(-1) ?? "Space"); await wait(3600); } })().catch(() => {});
  };
  const go = (to: number) => {
    if (over || to < 0 || to > last || to === at) return;
    at = to;
    cameAt = performance.now();
    const page = pages[at];
    box.dataset.page = at === 0 ? "first" : at === last ? "last" : "demo";
    title.textContent = page.title;
    text.textContent = page.text;
    // 截图那一页有两组快捷键，其余的只有一组
    const groups: [string, string][] = at === 3 ? [["截图", shot], ["录屏", record]] : page.keys && at !== last ? [["", page.keys]] : [];
    caps.replaceChildren(...groups.filter((g) => g[1]).map(([word, k]) => el("span", "", word, keycaps(k))));
    stage.replaceChildren();
    for (const n of [title, text, caps, stage]) { n.classList.remove("enter"); void n.offsetWidth; n.classList.add("enter"); }
    dots.replaceChildren(...pages.map((_, i) => { const d = el("button", i === at ? "on" : ""); d.tabIndex = -1; d.setAttribute("aria-label", `第 ${i + 1} 步`); d.onmousedown = (e) => e.preventDefault(); d.onclick = () => go(i); return d; }));
    buttons.replaceChildren(...(at < last ? [button("", "跳过", "Esc", () => finish(false, false)), button("main", "下一步", "⏎", () => go(at + 1))]
      : recording ? [button("main", "开始使用", "⏎", () => finish(false, true))]
      : [button("", "暂不开启", "Esc", () => finish(false, true)), button("main", "开始记录", "⏎", () => finish(true, true))]));
    board.lit(page.keys);
    play();
  };
  const up = (e: KeyboardEvent) => board.press(e.code, false);
  addEventListener("keyup", up);
  go(0);
  return {
    key(e) {
      if (!e.repeat) board.press(e.code, true);
      if (e.metaKey || e.ctrlKey || e.altKey) return;
      if (e.key === "Escape") { if (!e.repeat) finish(false, at === last); }
      else if (e.key === "ArrowLeft") go(at - 1);
      else if (e.key === "ArrowRight") go(at + 1); // 到最后一页就停，不会替用户同意
      else if (e.key === "Enter" && !e.repeat) {
        if (at < last) go(at + 1);
        else if (recording || performance.now() - cameAt > 900) finish(!recording, true); // 连按回车翻页时，不能顺手就同意了
      }
    },
    shown(mode) {
      const back = asleep;
      asleep = false;
      if (mode !== "all") { // 正看着指引时按的，是在试快捷键；从别处按的，是真的要用
        if (back) { over = true; removeEventListener("keyup", up); return false; }
        if (mode === "clip") { go(2); board.lit(clips); }
        return true;
      }
      if (!back) return true;
      if (at === 0) go(1); else play(); // 第一步要学的就是这个：收起，再叫回来
      return true;
    },
    rest() { asleep = true; run++; board.release(); },
  };
}
