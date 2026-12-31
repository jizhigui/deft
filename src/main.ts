import { invoke } from "@tauri-apps/api/core";
import "./tips";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { el, isMac, tail } from "./dom";
import { dragOut } from "./dragout";
import type { Guide } from "./guide";
import { actButton, keycaps, svg, tile, type IconName } from "./icons";
import { closeMenu, menuKey, menuOpen, openMenu } from "./menu";

type Action = "open" | "reveal" | "copy_path" | "copy_file" | "copy_formula" | "quit" | "restart" | "paste" | "copy" | "pin" | "exclude" | "delete" | "float" | "annotate" | "ocr" | "run" | "edit" | "save_snippet" | "gif";
/** doc 是搜到的文件，file 是剪贴板里复制过的文件；shot、movie 是截图文件夹里的图片和录像 */
type Kind = "app" | "command" | "text" | "image" | "file" | "doc" | "calc" | "web" | "snippet" | "shot" | "movie";
type Mode = "all" | "clip" | "file" | "snip" | "shot";
interface Row { id: string; kind: Kind; title: string; hint: string; source: string; at: number; pinned: boolean; path: string; actions: Action[]; sub: string; running: boolean }
interface Outcome { message: string | null; hidden: boolean; confirm: boolean; mode: Mode | "guide" | null; fields: string[]; undo: boolean }
interface Preview { text: string | null; image: string | null; info: [string, string][] }

const ALT = isMac ? "⌥" : "Alt+", CMD = isMac ? "⌘" : "Ctrl+";
document.documentElement.classList.toggle("mac", isMac);
const TILE: Partial<Record<Kind, [IconName, string]>> = {
  text: ["text", ""], image: ["image", "image"], file: ["file", "folder"], doc: ["file", "folder"], calc: ["calc", "calc"], web: ["web", "web"], snippet: ["snippet", "snip"], shot: ["image", "image"], movie: ["record", "rec"],
};
/** 每个命令的图标、颜色和说明。编号由 commands.rs 定义 */
const COMMANDS: Record<string, [IconName, string, string]> = {
  clips: ["clipboard", "clip", "找回复制过的文本、图片和文件"],
  files: ["file", "folder", "按文件名查找桌面、文稿和下载里的文件。空搜索框里按空格也能进来"],
  files_on: ["file", "folder", "索引只有文件名，放在内存里，不会上传。范围可以在设置里增减"],
  snippets: ["snippet", "snip", "常用的话术、邮箱、地址，输入短码就能粘贴"],
  snippet_new: ["save", "snip", "保存一段常用文字，可以带上日期和要临时填写的内容"],
  shot: ["crop", "shot", isMac ? "拖出一块区域，或点一个窗口，可以直接在上面标注，按回车复制" : "拖出一块区域。截完可以直接标注"],
  shot_full: ["screen", "shot", "截下鼠标所在的整块屏幕，可以直接标注"],
  shot_text: ["read", "read", "框选屏幕上的文字，直接变成可粘贴的文本。只在本机识别"],
  rec_area: ["record", "rec", isMac ? "拖出一块区域，或点一个窗口，然后按回车开始。录制中可以暂停、重录，再按一次快捷键停止。不录声音" : "拖出一块区域开始录制"],
  rec_full: ["screen", "rec", "录制鼠标所在的整块屏幕，不录声音"],
  gif: ["film", "rec", "拖出一块区域录一段，停止后直接转成 GIF 并复制好。超过 30 秒的先留着录像，由你决定转不转"],
  rec_stop: ["stop", "rec", "停止后，录像会保存并复制好"],
  shots: ["image", "shot", "找回截过的图、录过的屏，可以直接粘贴或拖走"],
  shot_dir: ["folder", "folder", "“图片”里的“Deft”文件夹"],
  clip_on: ["play", "clip", "加密保存在本机，不会上传。以后随时可以暂停或清空"],
  clip_unlock: ["restart", "clip", "再试一次读取密钥"],
  clip_reset: ["trash", "rec", "旧历史打不开时使用，会永久删除旧记录"],
  clip_pause: ["pause", "clip", "暂停期间复制的内容不会留下记录"],
  clip_resume: ["play", "clip", "从现在起继续记录"],
  clip_clear: ["trash", "rec", "永久删除未置顶的记录"],
  guide: ["keyboard", "", "一分钟看完常用的几个快捷键"],
  settings: ["gear", "", "快捷键、剪贴板、短语、文件搜索和开机启动"],
  quit: ["quit", "rec", "完全退出，快捷键和剪贴板记录都会停止"],
};
const LABEL: Record<Action, string> = {
  open: "打开", quit: "退出应用", restart: "重启应用", reveal: "打开所在位置", copy_path: "复制路径", copy_file: "复制文件",
  paste: "粘贴", copy: "复制", pin: "置顶", exclude: "不记录此应用", delete: "删除", float: "贴到屏幕", annotate: "标注", ocr: "识别文字", run: "执行",
  copy_formula: "复制算式", edit: "编辑", save_snippet: "存为短语", gif: "转成 GIF",
};
const ACTION_ICON: Record<Action, IconName> = {
  open: "open", reveal: "folder", copy_path: "link", copy_file: "copy", quit: "quit", restart: "restart", paste: "paste", copy: "copy", pin: "top",
  exclude: "block", delete: "trash", float: "float", annotate: "pen", ocr: "read", run: "enter", copy_formula: "calc", edit: "pen", save_snippet: "snippet", gif: "film",
};
/** 动作栏里露出的几个，其余在“更多”里。总共不超过 4 个的全部露出 */
const MAIN: Partial<Record<Kind, Action[]>> = {
  app: ["open", "reveal"], text: ["paste", "copy", "pin"], image: ["paste", "copy", "annotate"], file: ["paste", "open", "reveal"],
  shot: ["paste", "reveal", "open", "annotate"], movie: ["paste", "reveal", "open", "gif"],
};
function shown(row: Row) {
  const all = row.actions.map((_, i) => i);
  if (all.length <= 4) return all;
  const main = row.kind === "text" && row.actions.includes("open") ? ["paste", "copy", "open"] : MAIN[row.kind] ?? [];
  return [...all.filter((i) => main.includes(row.actions[i])).sort((a, b) => main.indexOf(row.actions[a]) - main.indexOf(row.actions[b])), all.length]; // 最后一个编号是“更多”
}
/** 点错了麻烦的，在菜单里单独放在最后 */
const DANGER: Action[] = ["delete", "quit"];
function labelOf(row: Row, a: Action) {
  if (a === "pin" && row.pinned) return "取消置顶";
  if (row.kind === "calc" && (a === "copy" || a === "paste")) return a === "copy" ? "复制结果" : "粘贴结果";
  if (a === "open" && row.kind === "text") return "打开链接";
  if (a === "open" && row.kind === "web" && !row.title.startsWith("打开")) return "搜索";
  return LABEL[a];
}
const MODES: Record<Mode, { icon: IconName; name: string; hint: string; filters: [string, string][] }> = {
  all: { icon: "search", name: "", hint: "搜索应用、文件、剪贴板，或输入算式", filters: [] },
  clip: { icon: "clipboard", name: "剪贴板", hint: "搜索", filters: [["", "全部"], ["text", "文本"], ["image", "图片"], ["file", "文件"]] },
  file: { icon: "file", name: "文件", hint: "搜索文件名", filters: [["", "全部"], ["doc", "文档"], ["image", "图片"], ["folder", "文件夹"]] },
  snip: { icon: "snippet", name: "短语", hint: "搜索", filters: [] },
  shot: { icon: "image", name: "截图与录屏", hint: "搜索", filters: [["", "全部"], ["image", "截图"], ["video", "录屏"]] },
};

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const input = $<HTMLInputElement>("q"), list = $("list"), dock = $("dock"), tools = $("tools"), tabs = $("tabs"), preview = $("preview"), glass = $("glass");
let rows: Row[] = [], lines: HTMLElement[] = [], selected = 0, action = 0, mode: Mode = "all", filter = 0, pinned = false;
/** 等待二次确认的命令 */
let confirming = "";
/** 正在执行的动作，等它完成前不接受下一个 */
let busy = false, stillBusy = () => {};
/** 面板每打开一次加一：上次没做完的动作不再影响这一次 */
let turn = 0;
/** 刚删掉一条，⌘Z 可以放回 */
let undoable = false;
/** 提示里的主按钮，回车触发 */
let offer: (() => void) | null = null;
/** 正在逐项填写短语里的内容 */
let asking: { row: Row; action: number; names: string[]; values: string[]; query: string } | null = null;
const testKind = await invoke<string>("ui_ready_selftest");
/** 测速度时跳过图标和预览 */
const selfTest = testKind === "1";
let welcoming = await invoke<boolean>("first_run") && !testKind;

/** 等到本次改动真正画到屏幕上 */
const painted = () => new Promise<void>((done) =>
  requestAnimationFrame(() => { const c = new MessageChannel(); c.port1.onmessage = () => done(); c.port2.postMessage(0); }));

/** 和 platform.rs 的 when 一致 */
function when(t: Date) {
  const two = (n: number) => String(n).padStart(2, "0"), day = `${t.getMonth() + 1}月${t.getDate()}日`;
  return t.getFullYear() === new Date().getFullYear() ? `${day} ${two(t.getHours())}:${two(t.getMinutes())}` : `${t.getFullYear()}年${day}`;
}
function ago(at: number) {
  const m = Math.floor((Date.now() - at) / 60000);
  if (m < 1) return "刚刚";
  if (m < 60) return `${m} 分钟前`;
  if (at >= new Date().setHours(0, 0, 0, 0) || m < 360) return `${Math.floor(m / 60)} 小时前`;
  const days = Math.round((new Date().setHours(0, 0, 0, 0) - new Date(at).setHours(0, 0, 0, 0)) / 86400000); // 和“昨天”“更早”的分组用同一把尺子
  return days < 2 ? "昨天" : `${days} 天前`;
}

// ---- 图标：显示后再逐个取，不拖慢列表 ----
const icons = new Map<string, string>();
async function loadIcon(path: string, size: number) {
  const key = `${size}:${path}`;
  if (!icons.has(key)) icons.set(key, (await invoke<string | null>("icon", { path, size })) ?? "");
  return icons.get(key)!;
}
/** 还没取到图标，或系统不提供时的替代 */
function fallback(row: Row): HTMLElement {
  if (row.kind === "app") return el("span", "tile", [...row.title][0]?.toUpperCase() ?? "");
  if (row.kind === "text" && /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.test(row.title)) { // 颜色值直接显示颜色
    const node = el("span", "tile swatch");
    node.style.background = row.title;
    return node;
  }
  if (row.kind === "text" && row.actions.includes("open")) return tile("link", "web");
  if (row.kind === "web" && row.title.startsWith("打开")) return tile("link", "web");
  const [name, tone] = row.kind === "command" ? COMMANDS[row.id] ?? ["play", "clip"] : TILE[row.kind]!;
  return tile(name, tone);
}
/** 图标的颜色晕开成一小张图，每个图标只算一次。用 CSS 实时模糊会拖慢每次按键 */
const halos = new Map<string, HTMLCanvasElement>();
function halo(src: string) {
  const made = halos.get(src);
  if (made) return made;
  const N = 48, out = document.createElement("canvas"), img = new Image();
  out.className = "halo";
  out.width = out.height = N;
  halos.set(src, out);
  img.onload = () => {
    const x = out.getContext("2d")!;
    x.drawImage(img, 13, 13, N - 26, N - 26);
    const image = x.getImageData(0, 0, N, N), d = image.data;
    let from = new Float32Array(N * N * 4), to = new Float32Array(N * N * 4);
    for (let i = 0; i < d.length; i += 4) { // 越鲜艳的颜色越亮，白底和灰色几乎不发光
      const vivid = (Math.max(d[i], d[i + 1], d[i + 2]) - Math.min(d[i], d[i + 1], d[i + 2])) / 255, a = (d[i + 3] / 255) * (.12 + vivid);
      from.set([d[i] * a, d[i + 1] * a, d[i + 2] * a, a], i);
    }
    const R = 4;
    for (let pass = 0; pass < 6; pass++) { // 横竖各三遍的平均，看起来就是高斯模糊
      const step = pass % 2 ? N : 1;
      for (let p = 0; p < N * N; p++) for (let c = 0; c < 4; c++) {
        const at = pass % 2 ? Math.floor(p / N) : p % N;
        let sum = 0;
        for (let k = -R; k <= R; k++) if (at + k >= 0 && at + k < N) sum += from[(p + k * step) * 4 + c];
        to[p * 4 + c] = sum / (2 * R + 1);
      }
      [from, to] = [to, from];
    }
    for (let i = 0; i < d.length; i += 4) { const a = from[i + 3]; for (let c = 0; c < 3; c++) d[i + c] = a ? from[i + c] / a : 0; d[i + 3] = Math.min(255, a * 255); }
    x.putImageData(image, 0, 0);
  };
  img.src = src;
  return out;
}
function iconImage(src: string, cls: string) {
  const img = document.createElement("img");
  img.className = cls;
  img.src = src;
  return img;
}
const isGif = (row: Row) => row.kind === "movie" && /\.gif$/i.test(row.path);
/** 列表里的缩略图。录像和由它转成的 GIF 同名、画面也一样，角上标出来才分得清 */
function thumbOf(row: Row, src: string) {
  const img = iconImage(src, "thumb");
  return row.kind === "movie" ? el("span", "film", "", img, isGif(row) ? el("i", "chip", "GIF") : el("i", "play", "", svg("play"))) : img;
}
async function fillIcons(mine: number) {
  if (selfTest) return;
  if (icons.size > 800) icons.clear();
  for (const [i, row] of rows.entries()) {
    const own = row.kind === "shot" || row.kind === "movie", thumb = row.kind === "image" || own;
    if ((!row.path && !thumb) || !nearView(lines[i]) || !lines[i].querySelector(".tile")) continue;
    const key = iconKey(row);
    if (thumb && !icons.has(key)) icons.set(key, (await (own ? invoke<string | null>("shot_thumb", { path: row.path }) : invoke<string | null>("clip_thumb", { id: Number(row.id.slice(5)) }))) ?? "");
    const src = thumb ? icons.get(key)! : await loadIcon(row.path, 64);
    if (mine !== latest) return;
    if (src) lines[i]?.querySelector(".tile")?.replaceWith(thumb ? thumbOf(row, src) : iconImage(src, "icon"));
  }
}
/** 只处理看得见的几行：历史里图片多时，全部解码要好几秒 */
const nearView = (line: HTMLElement) => line.offsetTop < list.scrollTop + list.offsetTop + list.clientHeight + 200 && line.offsetTop + 200 > list.scrollTop + list.offsetTop;
let scrollTimer = 0;
list.addEventListener("scroll", () => { clearTimeout(scrollTimer); scrollTimer = setTimeout(() => void fillIcons(latest), 60); });
/** 滚动条平时不显示，鼠标在列表上或正在滚动时才出现 */
let restTimer = 0;
list.addEventListener("scroll", () => { list.classList.add("moving"); clearTimeout(restTimer); restTimer = setTimeout(() => list.classList.remove("moving"), 900); });
const pictured = (row: Row) => row.kind === "image" || row.kind === "shot" || row.kind === "movie";
const iconKey = (row: Row) => pictured(row) ? row.id : `64:${row.path}`;

// ---- 列表 ----
/** 分组标题。搜索时按种类分，浏览时按时间或常用程度分 */
const GROUP: Record<Kind, string> = { calc: "计算", app: "应用与工具", command: "应用与工具", snippet: "短语", doc: "文件", text: "剪贴板", image: "剪贴板", file: "剪贴板", web: "网页", shot: "", movie: "" };
function groupOf(row: Row, i: number) {
  const typed = input.value.trim();
  if (mode === "all" && typed) return GROUP[row.kind];
  if (row.kind === "command" && mode !== "all") return "";
  if (mode === "file") return typed ? "" : "最近修改";
  if (mode === "clip" || mode === "shot") {
    if (typed) return "";
    if (row.pinned) return "置顶";
    const day = new Date().setHours(0, 0, 0, 0);
    return row.at >= day ? "今天" : row.at >= day - 86400000 ? "昨天" : "更早";
  }
  if (mode === "snip") return "";
  if (row.kind === "command") return "工具";
  return i < rows.findIndex((r) => r.kind === "command") ? "" : "应用"; // 最上面几个是常用的，不用再写标题
}
function emptyNote(): [string, string] {
  if (input.value) return ["没有找到", "换个词试试，也可以输入拼音首字母"];
  if (mode === "clip") return filter ? [`没有${MODES.clip.filters[filter][1]}记录`, "按 Tab 切换类型"] : ["还没有记录", "复制一段文字、一张图片或一个文件，它就会出现在这里"];
  if (mode === "shot") return ["还没有截图或录屏", "截图和录屏会自动存在这里"];
  if (mode === "file") return ["没有文件", "可以在设置的“文件搜索”里调整范围"];
  return ["没有内容", ""];
}
function render() {
  const nodes: Node[] = [];
  let group = "";
  lines = rows.map((row, i) => {
    const now = groupOf(row, i);
    if (now && now !== group) nodes.push(el("h2", "", now));
    group = now;
    const src = icons.get(iconKey(row));
    const text = el("span", "text", "", el("span", "title", row.title));
    if (row.sub) text.append(el("span", "sub", row.kind === "doc" ? tail(row.sub, 52) : row.sub));
    const line = el("div", `row ${row.kind}${pictured(row) ? " image" : ""}`, "", src ? (pictured(row) ? thumbOf(row, src) : iconImage(src, "icon")) : fallback(row), text);
    if (row.running) { const dot = el("span", "running"); dot.dataset.tip = "正在运行"; line.append(dot); }
    if (row.pinned && now !== "置顶") { const mark = el("span", "mark", "", svg("top")); mark.dataset.tip = "已置顶"; line.append(mark); }
    if (row.at) line.append(el("span", "when", ago(row.at)));
    else if (row.hint) { const hot = row.kind === "snippet" ? el("span", "keys", "", el("kbd", "cap", row.hint)) : keycaps(row.hint); hot.classList.add("hot"); line.append(hot); }
    if (i < 9) { const nth = keycaps(CMD + (i + 1)); nth.classList.add("nth"); line.append(nth); }
    line.id = `row-${i}`;
    line.setAttribute("role", "option");
    line.onmousedown = (e) => e.preventDefault(); // 焦点始终留在搜索框
    // 单击就执行，和回车一样；右键列出全部动作
    line.onclick = (e) => { if (e.detail < 2) { select(i); void act(0, i); } }; // 习惯双击时也只执行一次
    line.oncontextmenu = (e) => { select(i); openActions({ x: e.clientX, y: e.clientY }); };
    line.onmousemove = (e) => hover(e, i);
    if (["image", "file", "doc", "shot", "movie"].includes(row.kind)) dragOut(line, row.id, (reason) => say(reason, false, true));
    nodes.push(line);
    return line;
  });
  if (!rows.length) { const [title, note] = emptyNote(); nodes.push(el("div", "empty", "", input.value ? tile("search") : tile(MODES[mode].icon, { all: "", clip: "clip", file: "folder", snip: "snip", shot: "shot" }[mode]), el("strong", "", title), el("span", "", note))); }
  list.replaceChildren(...nodes);
}

// ---- 剪贴板历史里，鼠标停在哪一行，右边就显示哪一行的全部内容 ----
let hoverTimer = 0, hoverAt = "", hoverTime = 0;
/** 要真的在动鼠标才算：列表从鼠标底下滚过、面板刚好出现在鼠标底下，都只来一次事件，不算。
 *  停 0.1 秒才换，所以划过几行去点动作栏时，选中的还是原来那一项 */
function hover(e: MouseEvent, i: number) {
  const at = `${e.screenX},${e.screenY}`, moving = at !== hoverAt && e.timeStamp - hoverTime < 300;
  if (at !== hoverAt) { hoverAt = at; hoverTime = e.timeStamp; }
  if (!moving) return;
  clearTimeout(hoverTimer);
  if (mode !== "clip" || i === selected) return;
  const id = rows[i]?.id;
  hoverTimer = setTimeout(() => { if (mode === "clip" && rows[i]?.id === id && !confirming && !asking && !offer && !busy && !menuOpen()) select(i, false); }, 100);
}
list.onmouseleave = () => clearTimeout(hoverTimer);

/** scroll：鼠标指着选中的不滚动，免得列表在手底下跳 */
function select(i: number, scroll = true) {
  confirming = "";
  offer = null;
  action = 0;
  if (rows.length) {
    lines[selected]?.classList.remove("on");
    lines[selected]?.removeAttribute("aria-selected");
    selected = Math.max(0, Math.min(i, rows.length - 1));
    lines[selected].classList.add("on");
    lines[selected].setAttribute("aria-selected", "true");
    input.setAttribute("aria-activedescendant", `row-${selected}`); // 读屏软件念出当前选中的一行
    if (scroll && selected) lines[selected].scrollIntoView({ block: "nearest" }); else if (scroll) list.scrollTop = 0; // 露出分组标题
  }
  renderDock();
  queuePreview();
}

/** 动作栏一出现，之前的提问和提示就作废：回车只能执行看得见的那个 */
function renderDock() {
  confirming = "";
  offer = null;
  const row = rows[selected];
  if (!row) return dock.replaceChildren();
  dock.replaceChildren(...shown(row).map((n) => {
    const a = row.actions[n], on = n === action;
    return a ? actButton(ACTION_ICON[a], labelOf(row, a), on ? "⏎" : ALT + (n + 1), on, () => void act(n)) : actButton("more", "更多", on ? "⏎" : `${CMD}K`, on, () => openActions());
  }));
  if (shown(row).at(-1) === row.actions.length) dock.lastElementChild!.classList.add("more");
}
/** 列出选中项的全部动作 */
function openActions(at?: { x: number; y: number }) {
  const row = rows[selected];
  if (!row || busy) return;
  if (confirming || offer) renderDock();
  // 菜单开着时列表可能刷新，按编号会落到别的行上，所以认准这一项
  const run = (n: number) => { const at = rows.findIndex((r) => r.id === row.id); if (at < 0) return; if (at !== selected) select(at); void act(n); };
  openMenu(row.actions.map((a, n) => ({ icon: ACTION_ICON[a], text: labelOf(row, a), key: n ? ALT + (n + 1) : "⏎", danger: DANGER.includes(a), run: () => run(n) })), at ?? (dock.lastElementChild as HTMLElement));
}

let sayTimer = 0;
/** 成功的提示过一会儿换回动作栏；错误和等待确认的一直留到用户有下一步 */
function say(text: string, sticky = false, error = false) {
  const box = el("div", error ? "say error" : sticky ? "say ask" : "say", "", svg(error ? "block" : sticky ? "alert" : "check"), el("span", "", text));
  const button = (cls: string, name: string, key: string, run: () => void) => { const b = el("button", cls, name, el("kbd", "cap", key)); b.onmousedown = (e) => e.preventDefault(); b.onclick = run; box.append(b); };
  offer = null;
  // 缺权限时直接带去开启，不用自己在系统设置里找
  const need = isMac && (text.includes("录屏与系统录音") ? "screen" : text.includes("辅助功能") ? "paste" : "");
  if (need) {
    sticky = true;
    offer = () => void invoke("settings_set", { name: "permission", value: need, confirmed: false }).then(() => invoke("hide"), (e) => say(String(e), false, true));
    button("yes", "去开启", "⏎", offer);
  } else if (sticky) {
    button("yes", "确认", "⏎", () => void act(action));
    button("", "取消", "Esc", cancel);
  } else if (undoable) button("", "撤销", isMac ? "⌘Z" : "Ctrl+Z", () => void undo());
  dock.replaceChildren(box);
  clearTimeout(sayTimer);
  const mine = dock.firstChild;
  if (!sticky && !error) sayTimer = setTimeout(() => { if (dock.firstChild === mine) renderDock(); }, Math.max(2500, text.length * 110));
}

/** 取消等待中的确认 */
function cancel() { confirming = ""; offer = null; action = 0; renderDock(); }
/** 放回刚删掉的那条 */
async function undo() {
  undoable = false;
  try { const out = await invoke<Outcome>("run", { id: "clip_undo", action: "run", confirmed: true }), near = selected; await search("", near); select(near); say(out.message ?? "已恢复"); }
  catch (e) { undoable = true; say(String(e), false, true); }
}

// ---- 预览：停留 80ms 再加载，快速翻动时不浪费 ----
let latest = 0, previewTimer = 0, previewFor = "", previewTurn = 0;
function queuePreview() {
  const row = rows[selected];
  if (row && row.id === previewFor) return;
  previewFor = "";
  clearTimeout(previewTimer);
  if (!row) { preview.replaceChildren(); return; }
  if (selfTest) return;
  previewTimer = setTimeout(() => void showPreview(row), 80);
}
/** 像代码的才用等宽字体：有一行以括号、分号收尾或带缩进，或者有代码里才有的符号 */
const isCode = (text: string) => /[;{}]\s*$|^(\t| {2,})\S|=>|<\/|^\s*[$#] \w|\w\(.*\)\s*[;{]?$/m.test(text.slice(0, 4000));
/** 一段文字的预览。只有一句话时放大居中，不缩在左上角 */
function words(text: string): HTMLElement {
  const short = text.trim();
  if (short && short.length <= 60 && !short.includes("\n") && !isCode(short)) return el("div", `body hero quote${short.length > 24 ? " long" : ""}`, "", el("strong", "", short));
  return el("div", "body card", "", el("pre", isCode(text) ? "" : "plain", text));
}
/** 剪贴板里的内容，按它是什么来画。第二项是补在下方表格里的 */
function clipBody(row: Row, text: string): [HTMLElement, [string, string][]] {
  const color = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(row.title);
  if (row.kind === "text" && color) {
    const hex = color[1].length === 3 ? [...color[1]].map((c) => c + c).join("") : color[1], swatch = el("span", "color");
    swatch.style.background = `#${hex}`;
    return [el("div", "body hero", "", swatch, el("strong", "", row.title)), [["RGB", [0, 2, 4].map((i) => parseInt(hex.slice(i, i + 2), 16)).join(", ")]]];
  }
  if (row.kind === "text" && row.actions.includes("open")) {
    const url = text.trim(), host = /^(?:https?:\/\/)?(?:www\.)?([^/?#\s]+)/i.exec(url)?.[1];
    if (host) return [el("div", "body hero link", "", fallback(row), el("strong", "", host), el("p", "", url)), []];
  }
  if (row.kind === "file") return [el("div", "body card names", "", ...text.split("\n").filter(Boolean).map((path) => {
    const at = Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\"));
    return el("div", "", "", el("b", "", path.slice(at + 1)), el("small", "", tail(path.slice(0, at).replace(/^\/Users\/[^/]+/, "~"), 44)));
  })), []];
  return [words(text), []];
}
async function showPreview(row: Row) {
  const mine = ++previewTurn, isCurrent = () => mine === previewTurn && rows[selected]?.id === row.id;
  const table = (info: [string, string][]) => el("dl", "", "", ...info.map(([k, v]) => el("div", "", "", el("dt", "", k), el("dd", "", k === "路径" || k === "位置" ? tail(v, 36) : v))));
  // 读得慢时先清空，不让上一条的内容留在这一条旁边
  setTimeout(() => { if (isCurrent() && previewFor !== row.id) preview.replaceChildren(); }, 250);
  let nodes: Node[];
  if (row.kind === "app") {
    const [src, info] = await Promise.all([loadIcon(row.path, 128), invoke<[string, string][]>("app_info", { id: row.id }).catch(() => [])]);
    nodes = [...(src ? [halo(src)] : []), el("div", "body hero", "", src ? iconImage(src, "") : fallback(row), el("strong", "", row.title)), table(info)];
  } else if (row.kind === "command") {
    const hero = el("div", "body hero", "", fallback(row), el("strong", "", row.title), el("p", "", COMMANDS[row.id]?.[2] ?? ""));
    if (row.hint) hero.append(keycaps(row.hint));
    nodes = [hero];
  } else if (row.kind === "calc") {
    // 数字越长字号越小，始终在一行里
    const size = Math.max(20, Math.min(52, Math.floor(480 / row.title.length))), value = el("strong", "", row.title);
    value.style.fontSize = `${size}px`;
    nodes = [el("div", "body hero result", "", el("p", "", row.sub), value)];
  } else if (row.kind === "web") {
    nodes = [el("div", "body hero", "", fallback(row), el("strong", "", row.title), el("p", "", "用默认浏览器打开。按回车前，输入的内容不会发出去"))];
  } else if (row.kind === "snippet") {
    const text = await invoke<string>("snippet_preview", { id: Number(row.id.slice(5)), values: filled() }).catch(String);
    nodes = [words(text)];
  } else if (row.kind === "doc" || row.kind === "shot" || row.kind === "movie") {
    const p = await invoke<Preview>("file_preview", { path: row.path }).catch((e) => ({ text: null, image: null, info: [["提示", String(e)]] }) as Preview);
    const src = p.text || p.image ? "" : await loadIcon(row.path, 256);
    const body = p.text ? el("div", "body card", "", el("pre", "", p.text)) : p.image ? el("div", "body image", "", row.kind === "movie" && !isGif(row) ? el("span", "film", "", iconImage(p.image, ""), el("i", "play", "", svg("play"))) : iconImage(p.image, ""))
      : el("div", "body hero", "", src ? iconImage(src, "") : fallback(row), el("strong", "", row.title));
    nodes = [body, table(p.info.filter(([k]) => k !== "位置" || tail(row.sub, 52) !== row.sub))]; // 列表里已经写着位置，写不下时这里才补全
  } else {
    try {
      const p = await invoke<Preview>("preview", { id: Number(row.id.slice(5)) });
      const [body, extra] = p.image ? [el("div", "body image", "", iconImage(p.image, "")), []] : clipBody(row, p.text ?? "");
      nodes = [body, table(extra.concat(p.info.filter(([k]) => k !== "字数" || body.matches(".card, .quote")), [["时间", when(new Date(row.at))]]))];
    } catch (e) {
      nodes = [el("div", "body card", String(e))];
    }
  }
  if (!isCurrent()) return;
  previewFor = row.id;
  preview.replaceChildren(...nodes);
}

// ---- 搜索：只采用最后一次查询的结果，先发后到的旧结果直接丢弃 ----
/** keep：刷新后仍选中这一项；它已不在时选中原来的位置 */
let stillTimer = 0;
async function search(keep = "", near = 0) {
  list.classList.remove("still");
  clearTimeout(stillTimer);
  stillTimer = setTimeout(() => list.classList.add("still"), 300);
  const mine = ++latest;
  const found = await invoke<Row[]>("search", { text: input.value, mode, kind: MODES[mode].filters[filter]?.[0] ?? "" });
  if (mine !== latest) return;
  rows = found;
  render();
  selected = 0;
  const at = keep ? rows.findIndex((r) => r.id === keep) : 0;
  select(at < 0 ? near : at);
  void painted().then(() => fillIcons(mine));
}

function setMode(next: Mode) {
  mode = next;
  filter = 0;
  void invoke("set_mode", { mode });
  drawHeader();
}
/** 切换到某个列表；已经在那里时返回主列表 */
function goMode(next: Mode) { setMode(mode === next ? "all" : next); void search(); } // 已输入的词留着，直接在新列表里搜
function setFilter(i: number) { filter = i; drawHeader(); void search(); }
function togglePin() { pinned = !pinned; void invoke("set_pinned", { on: pinned }); drawHeader(); }
const openSettings = () => void invoke("run", { id: "settings", action: "run", confirmed: false });
function drawHeader() {
  const { icon, hint, name, filters } = MODES[mode];
  input.placeholder = hint;
  // 在某个列表里时，这里写着它的名字，点一下（或在空搜索框里按退格）就回主面板
  if (mode === "all") glass.replaceChildren(svg(icon)); else glass.replaceChildren(svg("back"), el("span", "", name));
  glass.className = mode === "all" ? "" : "on";
  glass.dataset.tip = mode === "all" ? "" : "返回  退格";
  tabs.hidden = !filters.length;
  const button = (cls: string, title: string, run: () => void, ...children: (Node | string)[]) => {
    const node = document.createElement("button");
    node.className = cls;
    node.dataset.tip = title;
    node.setAttribute("aria-label", title.split("  ")[0]);
    node.tabIndex = -1;
    node.append(...children);
    node.onmousedown = (e) => e.preventDefault(); // 焦点始终留在搜索框
    node.onclick = run;
    return node;
  };
  tabs.replaceChildren(...filters.map(([, text], i) => { const node = button("", "切换  Tab", () => setFilter(i), text); node.setAttribute("aria-pressed", String(i === filter)); return node; }));
  tools.replaceChildren(
    // 剪贴板、文件、短语在列表的“工具”里就有；进到某个列表后只留和它有关的
    ...(mode === "all" ? [button("", `设置  ${CMD},`, openSettings, svg("gear"))] : []),
    button(pinned ? "on" : "", `${pinned ? "取消固定" : "固定面板，用完不收起"}  ${CMD}P`, togglePin, svg("pin")),
  );
}
glass.onmousedown = (e) => e.preventDefault();
glass.onclick = () => { if (mode !== "all" && !asking) goMode("all"); };
document.querySelector("header")!.addEventListener("mousedown", (e) => { if (e.target === e.currentTarget) { e.preventDefault(); void getCurrentWindow().startDragging(); } });

// ---- 填写短语里的内容：就用搜索框，一项一项来 ----
const filled = () => asking ? asking.names.slice(0, asking.values.length).map((n, i) => [n, asking!.values[i]]) : [];
function ask(row: Row, n: number, names: string[]) {
  asking = { row, action: n, names, values: [], query: input.value };
  input.value = "";
  drawAsk();
}
function drawAsk() {
  const { row, names, values } = asking!, now = values.length;
  tabs.hidden = true;
  input.placeholder = `输入${names[now]}，按回车${now + 1 < names.length ? "继续" : LABEL[row.actions[asking!.action]]}`;
  list.replaceChildren(el("h2", "", `填写“${row.title}”`), ...names.map((name, i) =>
    el("div", i === now ? "row field on" : "row field", "", el("span", "step", String(i + 1)), el("span", "name", name), el("span", "value", i < now ? values[i] : i === now ? input.value : ""))));
  dock.replaceChildren(actButton("check", now + 1 < names.length ? "下一项" : LABEL[row.actions[asking!.action]], "⏎", true, () => void answer()),
    actButton("close", "取消", "Esc", false, () => endAsk()));
  void showPreview(row);
}
async function answer() {
  const a = asking!;
  a.values.push(input.value);
  input.value = "";
  if (a.values.length < a.names.length) return drawAsk();
  const values = filled();
  asking = null;
  input.value = a.query;
  previewFor = "";
  drawHeader();
  await search(a.row.id); // 先恢复列表，执行失败时才有地方显示原因
  await act(a.action, selected, values);
}
function endAsk() {
  const { query, row } = asking!;
  asking = null;
  input.value = query;
  previewFor = "";
  drawHeader();
  void search(row.id);
}

// ---- 新手指引，见 guide.ts。用到才加载 ----
let guide: Guide | null = null;
async function showGuide() {
  if (guide) return;
  welcoming = false;
  const [{ openGuide }, keys, on] = await Promise.all([import("./guide"), invoke<{ name: string; label: string; active: boolean }[]>("hotkeys_list"), invoke<boolean>("clip_recording")]);
  guide = openGuide({ box: $("guide"), name: document.title, keys, recording: on, end: (record, done) => void endGuide(record, done) });
  document.body.classList.add("guiding");
}
function closeGuide() {
  guide = null;
  document.body.classList.remove("guiding");
  $("guide").replaceChildren();
}
async function endGuide(record: boolean, done: boolean) {
  closeGuide();
  await invoke("welcome_done").catch((e) => say(String(e), false, true));
  input.focus();
  if (record) {
    try { const out = await invoke<Outcome>("run", { id: "clip_on", action: "run", confirmed: true }); await search(); say(out.message ?? "已开始记录"); }
    catch (e) { say(String(e), false, true); }
  } else if (!done) say("以后想看，搜“新手指引”");
}

async function typed() {
  undoable = false;
  const t = performance.now();
  await search();
  await painted();
  void invoke("record", { name: "type", ms: performance.now() - t });
}

async function act(n: number, i = selected, values: string[][] | null = null) {
  const row = rows[i], what = row?.actions[n];
  if (row && n === row.actions.length && row.actions.length > 4) return openActions();
  if (!what || selfTest) return;
  if (busy) return stillBusy();
  const confirmed = confirming === row.id, before = i;
  if (i !== selected) select(i);
  busy = true;
  undoable = false;
  // 退出应用、识别文字要等一会儿：超过 0.2 秒就告诉用户正在做
  const mine = turn, query = input.value;
  stillBusy = () => { dock.replaceChildren(el("div", "say busy", "", el("i", "spin"), el("span", "", `正在${labelOf(row, what)}…`))); };
  const slow = setTimeout(stillBusy, 200);
  try {
    const out = await invoke<Outcome>("run", { id: row.id, action: what, confirmed, values });
    if (mine !== turn) return; // 面板已经收起又重新打开
    if (out.hidden) return;
    if (out.fields.length) return ask(row, n, out.fields);
    if (out.mode === "guide") return void await showGuide();
    if (out.mode) { input.value = ""; setMode(out.mode); await search(); if (out.message) say(out.message); return; }
    undoable = out.undo;
    if (query !== input.value) await search(rows[selected]?.id, selected); // 等的时候又输入了别的
    else if (!out.confirm) await search(row.id, before); else select(before);
    if (out.message) say(out.message, out.confirm);
    confirming = out.confirm ? row.id : "";
    if (out.confirm) action = n; // 确认的就是刚才那个动作，不一定是第一个
  } catch (e) {
    if (mine !== turn) return;
    confirming = "";
    say(String(e), false, true); // 失败时面板不收起
  } finally {
    clearTimeout(slow);
    if (mine === turn) busy = false;
    if (mine === turn && dock.querySelector(".busy")) renderDock();
  }
}

// ---- 键盘，参照 HapiGo ----
input.addEventListener("input", () => {
  if (asking) { const value = list.querySelector(".field.on .value"); if (value) value.textContent = input.value; return; }
  if (input.value === "/diag") return void invoke<string>("diag").then((s) => { rows = []; lines = []; list.replaceChildren(); preview.replaceChildren(); previewFor = ""; say(s); });
  const prefix = ({ "v ": "clip", ";": "snip", "；": "snip" } as Record<string, Mode>)[input.value];
  if (mode === "all" && prefix) { input.value = ""; setMode(prefix); }
  void typed();
});

window.addEventListener("keydown", (e) => {
  if (selfTest) { void invoke("record", { name: "real-key", ms: 0 }); return e.preventDefault(); }
  // 输入法组字时全部放行；旧版 WebKit 会先结束组字再发 keydown，所以还要看 229
  if (e.isComposing || e.keyCode === 229) return;
  if (testKind && testKind !== "keys" && e.isTrusted) return e.preventDefault(); // 自测时忽略真实按键，专测按键的除外
  if (menuOpen() && menuKey(e)) return e.preventDefault();
  const m = isMac ? e.metaKey : e.ctrlKey, key = e.key.toLowerCase(), plain = !m && !e.altKey && !e.shiftKey && !e.ctrlKey;
  if (guide) { guide.key(e); return e.preventDefault(); }
  if (asking) {
    if (key === "enter") { if (!e.repeat) void answer(); }
    else if (key === "escape") endAsk();
    else if (key === "backspace" && !input.value && asking.values.length) { input.value = asking.values.pop()!; drawAsk(); }
    else if (!["tab", "arrowup", "arrowdown", "f5"].includes(key) && !(m && ["r", "p", "f", ","].includes(key))) return;
    return e.preventDefault();
  }
  // 按住 ⌥ 时 e.key 会变成特殊符号，所以数字看物理键位
  const digit = Number(/^Digit([1-9])$/.exec(e.code)?.[1] ?? 0);
  const bar = rows[selected] ? shown(rows[selected]) : [], count = bar.length, last = rows.length - 1;
  const down = (key === "arrowdown" && plain) || (isMac && e.ctrlKey && key === "n"), up = (key === "arrowup" && plain) || (isMac && e.ctrlKey && key === "p");
  // 到头后再按一次回到另一头；按住不放时停在头上
  if (down) select(selected < last ? selected + 1 : e.repeat ? last : 0);
  else if (up) select(selected > 0 ? selected - 1 : e.repeat ? 0 : last);
  else if (key === "pagedown") select(selected + 8);
  else if (key === "pageup") select(selected - 8);
  else if (m && key === "arrowdown") select(last);
  else if (m && key === "arrowup") select(0);
  else if (key === "arrowright" && plain && count) { action = bar[(bar.indexOf(action) + 1) % count]; renderDock(); }
  else if (key === "arrowleft" && plain && count) { action = bar[(bar.indexOf(action) + count - 1) % count]; renderDock(); }
  else if (key === "enter") { if (e.repeat) { /* 按住不放不能连着确认 */ } else if (offer && !m) offer(); else void act(m && count > 1 ? 1 : action); } // ⌘⏎ 执行第二个动作
  else if (key === "escape") { if (confirming || offer) cancel(); else void invoke("hide"); } // 有问题等着回答时，先取消它
  else if (m && key === "z" && !e.shiftKey && undoable) void undo();
  else if (digit && m) void act(0, digit - 1);
  else if (digit && e.altKey) void act(digit - 1);
  else if (key === " " && plain && mode === "all" && !input.value) goMode("file");
  else if (key === "tab") {
    const n = MODES[mode].filters.length;
    if (n) setFilter((filter + (e.shiftKey ? n - 1 : 1)) % n); else goMode("clip");
  }
  else if (key === "backspace" && mode !== "all" && !input.value) goMode("all");
  else if (m && key === "c" && input.selectionStart === input.selectionEnd && !String(getSelection())) { const n = rows[selected]?.actions.indexOf("copy") ?? -1; if (n >= 0) void act(n); }
  else if (m && key === ",") openSettings();
  else if (m && key === "k") openActions();
  else if (m && key === "p") togglePin();
  // 除编辑键外，屏蔽网页控件自带的快捷键（刷新、查找等）
  else if (!((m && !["a", "c", "v", "x", "z", "arrowleft", "arrowright", "backspace"].includes(key)) || key === "f5")) return;
  e.preventDefault();
});
// 按住 ⌘ 时，行尾显示各行的编号
const holding = (on: boolean) => document.body.classList.toggle("holding", on);
for (const type of ["keydown", "keyup"] as const) window.addEventListener(type, (e) => holding(isMac ? e.metaKey : e.ctrlKey));
// 按住 ⌥ 时，动作栏显示各个动作的按键
const keying = (on: boolean) => document.body.classList.toggle("keying", on);
for (const type of ["keydown", "keyup"] as const) window.addEventListener(type, (e) => keying(e.altKey));
window.addEventListener("blur", () => { holding(false); keying(false); guide?.rest(); });
window.addEventListener("contextmenu", (e) => e.preventDefault());

await listen<[Mode, boolean]>("panel-shown", async ({ payload: [next, keep] }) => {
  // keep：刚才是点了别处才收起的，输入的内容、选中的那条和填到一半的短语都还在
  closeMenu();
  if (guide || (welcoming && next === "all")) { // 直接按剪贴板等快捷键的，是有事要做，先不拦着
    if (!guide) await showGuide();
    else if (!guide.shown(next)) { closeGuide(); welcoming = true; }
    if (guide) {
      await painted();
      return void invoke("shown", { ready: document.hasFocus() });
    }
  }
  const was = keep ? rows[selected]?.id : "", near = keep ? selected : 0;
  if (keep && asking) {
    busy = false;
    turn++;
    drawAsk();
    input.focus();
    await painted();
    return void invoke("shown", { ready: document.hasFocus() && document.activeElement === input });
  }
  if (!keep) { input.value = ""; asking = null; filter = 0; }
  mode = next;
  previewFor = "";
  undoable = busy = false;
  turn++;
  drawHeader();
  input.focus();
  if (keep) input.select(); // 直接打字就换成新的，不用先清空
  await search(was, near);
  await painted();
  await invoke("shown", { ready: document.hasFocus() && document.activeElement === input });
});
await listen<[string, boolean]>("panel-message", ({ payload: [text, error] }) => say(text, false, error));
// 后台有变化时刷新，但保持当前选中项不变
const refresh = () => { if (!confirming && !asking && !offer && !busy && !menuOpen() && !dock.querySelector(".error")) void search(rows[selected]?.id, selected); };
await listen("clips-changed", () => { if (mode === "clip") refresh(); });
await listen("running-changed", () => { if (mode === "all") refresh(); });
await listen("files-changed", () => { if (mode === "file") refresh(); });

/** 自测：逐字输入，测“按键到上屏” */
await listen("selftest-type", async () => {
  for (const word of ["report", "design", "mainctrl", "invoice", "budget", "photo12"]) {
    for (let i = 1; i <= word.length; i++) {
      input.value = word.slice(0, i);
      await typed();
    }
  }
  await invoke("selftest_done");
});

drawHeader();
if (welcoming && await getCurrentWindow().isVisible()) await showGuide(); // 登录时静默启动的，等面板第一次叫出来再说
await search();
await invoke("ui_ready");
