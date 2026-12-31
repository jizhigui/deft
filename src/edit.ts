import { invoke } from "@tauri-apps/api/core";
import "./tips";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { createBoard } from "./board";
import { isMac } from "./dom";
import type { Item } from "./menu";

/** 给历史里的图片加标注。截图时的标注在选区页原位完成，见 region.ts */
const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const stage = $("stage"), sheet = $("sheet"), base = $<HTMLCanvasElement>("base"), top = $<HTMLCanvasElement>("canvas"), result = $("result"), bar = $("bar");
const image = new Image();
let busy = false;
const more: Item[] = [
  { icon: "read", text: "识别文字", key: "O", run: () => void send("edit_ocr") },
  { icon: "float", text: "贴到屏幕", key: "P", run: () => void send("edit_float") },
];
const board = createBoard({ base, top, source: image, host: stage, changed: () => bar.firstElementChild!.replaceChildren(...board.bar({ close, done: () => void send("edit_done"), more })) });

function fit() {
  const scale = Math.min((stage.clientWidth - 32) / base.width, (stage.clientHeight - 20) / base.height, 1 / devicePixelRatio);
  sheet.style.width = `${base.width * scale}px`;
  sheet.style.height = `${base.height * scale}px`;
}
top.addEventListener("mousedown", (e) => {
  if (e.button !== 0) return;
  e.preventDefault();
  board.down(e);
});
addEventListener("mousemove", board.move);
addEventListener("mouseup", board.up);

async function send(command: string) {
  board.finishText();
  if (busy) return;
  if (command === "edit_done" && !board.count) command = "edit_copy"; // 没画东西，不再存一份一样的
  busy = true;
  try {
    const png = await board.png();
    if (command === "edit_ocr") tell("正在识别…");
    const text = await invoke<string | null>(command, png);
    if (command === "edit_ocr") tell(text ? `已复制以下文字：\n\n${text}` : "没有识别到文字");
  } catch (e) {
    tell(String(e), true);
  } finally {
    busy = false;
  }
}
function tell(text: string, error = false) {
  result.hidden = false;
  result.textContent = text;
  result.classList.toggle("error", error);
  fit();
}
const close = () => void invoke("edit_close");
/** Esc 每按一次退一步：先收起识别结果，再问，最后才关 */
function leave() {
  if (!board.drawing && !result.hidden) { result.hidden = true; return fit(); }
  if (board.leave()) close();
}
bar.addEventListener("mousedown", (e) => { if (!(e.target as HTMLElement).closest("button")) void getCurrentWindow().startDragging(); });

const selfTest = await invoke<string>("ui_ready_selftest");
addEventListener("keydown", (e) => {
  if (selfTest && e.isTrusted) return e.preventDefault(); // 自测时忽略真实按键
  if (e.isComposing || e.keyCode === 229) return;
  const m = isMac ? e.metaKey : e.ctrlKey, key = e.key.toLowerCase();
  if (board.key(e)) { /* 菜单、工具、颜色、撤销 */ }
  else if (m && key === "c" && String(getSelection())) return; // 复制识别结果里选中的文字
  else if (m && ["c", "s"].includes(key)) { if (!e.repeat) void send("edit_done"); } // 习惯按 ⌘C、⌘S 的也能完成
  else if (m) { /* 屏蔽刷新、查找等 */ }
  else if (key === "o") void send("edit_ocr");
  else if (key === "p") void send("edit_float");
  else if (key === "enter") { if (!e.repeat) void send("edit_done"); }
  else if (key === "escape") { if (!e.repeat) leave(); }
  else return;
  e.preventDefault();
});
addEventListener("contextmenu", (e) => e.preventDefault());
addEventListener("resize", fit);

// 窗口用完后不关闭，留着下次用；此时没有图片，停在空白页
const src = await invoke<string | null>("window_image");
if (src) {
  image.src = src;
  await image.decode();
  base.width = top.width = image.naturalWidth;
  base.height = top.height = image.naturalHeight;
  fit();
  board.rebuild();
  await invoke("edit_ready");
}
