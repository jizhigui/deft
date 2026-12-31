import { dockButton, sep } from "./dock";
import { el, isMac } from "./dom";
import { closeMenu, menuKey, openMenu, type Item } from "./menu";
import type { IconName } from "./icons";

/** 标注画布：截图时在原位画，历史里的图片在独立窗口画，用的是同一套。
 *  坐标和线宽都以图片像素为单位，导出时不受窗口缩放影响 */
type Tool = "rect" | "oval" | "arrow" | "pen" | "marker" | "text" | "number" | "mosaic";
interface Point { x: number; y: number }
interface Shape { tool: Tool; color: string; unit: number; points: Point[]; text?: string }
/** 左、上、宽、高 */
export type Area = [number, number, number, number];

const TOOLS: [Tool, string, string, IconName][] = [["rect", "矩形", "R", "rect"], ["oval", "圆圈", "E", "oval"], ["arrow", "箭头", "A", "arrow"], ["pen", "画笔", "D", "pen"], ["marker", "荧光笔", "H", "marker"], ["text", "文字", "T", "type"], ["number", "序号", "N", "number"], ["mosaic", "马赛克", "M", "mosaic"]];
const TIPS: Partial<Record<Tool, string>> = { marker: "荧光笔，划重点", number: "序号，点一下放一个", mosaic: "马赛克，遮住内容" };
const NAMES = ["红色", "黄色", "绿色", "蓝色", "黑色", "白色"];
const COLORS = ["#ff3b30", "#ffcc00", "#34c759", "#0a84ff", "#000000", "#ffffff"];
const LINE = 3, FONT = 20, MARKER = 18, BADGE = 13; // 屏幕上看到的大小

const area = (s: Shape) => {
  const [a, b] = [s.points[0], s.points[s.points.length - 1]];
  return { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), w: Math.abs(a.x - b.x), h: Math.abs(a.y - b.y) };
};

export interface Setup {
  /** 底图和画好的内容 */
  base: HTMLCanvasElement;
  /** 盖在上面，只画正在拖的这一笔 */
  top: HTMLCanvasElement;
  source: CanvasImageSource;
  /** 输入文字的框放在这里 */
  host: HTMLElement;
  /** 只能画在这个范围里，图片像素；不给就是整张图 */
  clip?: () => Area;
  /** 内容、工具或颜色变了，该重画工具条 */
  changed: () => void;
}

export interface Bar { toggle?: boolean; more: Item[]; close: () => void; done: () => void }

export function createBoard({ base, top, source, host, clip = () => [0, 0, base.width, base.height], changed }: Setup) {
  const under = base.getContext("2d")!, over = top.getContext("2d")!;
  let shapes: Shape[] = [], undone: Shape[] = [], current: Shape | null = null;
  let tool: Tool | null = "rect", color = COLORS[0], glow = COLORS[1]; // 荧光笔单独记颜色，默认黄色
  let finish = () => false;
  /** 正在挑颜色；正在问要不要放弃 */
  let choosing = false, leaving = false;

  function paint(c: CanvasRenderingContext2D, s: Shape) {
    c.save();
    c.strokeStyle = c.fillStyle = s.color;
    c.lineWidth = LINE * s.unit;
    c.lineCap = c.lineJoin = "round";
    const a = s.points[0], b = s.points[s.points.length - 1];
    if (s.tool === "rect") {
      const r = area(s);
      c.strokeRect(r.x, r.y, r.w, r.h);
    } else if (s.tool === "oval") {
      const r = area(s);
      c.beginPath();
      c.ellipse(r.x + r.w / 2, r.y + r.h / 2, r.w / 2, r.h / 2, 0, 0, Math.PI * 2);
      c.stroke();
    } else if (s.tool === "number") {
      const light = s.color === "#ffffff" || s.color === "#ffcc00", size = BADGE * s.unit;
      c.beginPath();
      c.arc(a.x, a.y, size, 0, Math.PI * 2);
      c.fill();
      c.fillStyle = light ? "#000" : "#fff";
      c.font = `700 ${size * (s.text!.length > 1 ? 1 : 1.2)}px -apple-system, "Segoe UI", sans-serif`;
      c.textAlign = "center";
      c.textBaseline = "alphabetic";
      const m = c.measureText(s.text!); // 按字形居中，不受字体行高影响
      c.fillText(s.text!, a.x, a.y + (m.actualBoundingBoxAscent - m.actualBoundingBoxDescent) / 2);
    } else if (s.tool === "pen" || s.tool === "marker") {
      if (s.tool === "marker") { c.globalAlpha = 0.4; c.lineWidth = MARKER * s.unit; c.lineCap = "butt"; } // 一笔画完再上色，自己交叉的地方不会变深
      c.beginPath();
      s.points.forEach((p) => c.lineTo(p.x, p.y));
      c.stroke();
    } else if (s.tool === "arrow") {
      const angle = Math.atan2(b.y - a.y, b.x - a.x), head = Math.min(16 * s.unit, Math.hypot(b.x - a.x, b.y - a.y));
      const side = (d: number) => [b.x - head * Math.cos(angle + d), b.y - head * Math.sin(angle + d)] as const;
      c.beginPath();
      c.moveTo(a.x, a.y);
      c.lineTo(b.x - head * 0.6 * Math.cos(angle), b.y - head * 0.6 * Math.sin(angle));
      c.stroke();
      c.beginPath();
      c.moveTo(b.x, b.y);
      c.lineTo(...side(0.45));
      c.lineTo(...side(-0.45));
      c.fill();
    } else if (s.tool === "text") {
      c.font = `600 ${FONT * s.unit}px -apple-system, "Segoe UI", "PingFang SC", sans-serif`;
      c.textBaseline = "top";
      c.fillText(s.text ?? "", a.x, a.y);
    } else mosaic(c, s);
    c.restore();
  }
  /** 每块取平均色。块要足够大，否则文字仍能辨认。 */
  function mosaic(c: CanvasRenderingContext2D, s: Shape) {
    const r = area(s), x0 = Math.max(0, Math.floor(r.x)), y0 = Math.max(0, Math.floor(r.y));
    const w = Math.min(base.width, Math.ceil(r.x + r.w)) - x0, h = Math.min(base.height, Math.ceil(r.y + r.h)) - y0;
    if (w < 1 || h < 1) return;
    const size = Math.max(8, Math.round(14 * s.unit)), data = under.getImageData(x0, y0, w, h).data;
    for (let y = 0; y < h; y += size) for (let x = 0; x < w; x += size) {
      let red = 0, green = 0, blue = 0, n = 0;
      for (let j = y; j < Math.min(h, y + size); j++) for (let i = x; i < Math.min(w, x + size); i++) {
        const k = (j * w + i) * 4;
        red += data[k]; green += data[k + 1]; blue += data[k + 2]; n++;
      }
      c.fillStyle = `rgb(${red / n | 0},${green / n | 0},${blue / n | 0})`;
      c.fillRect(x0 + x, y0 + y, Math.min(size, w - x), Math.min(size, h - y));
    }
  }
  const wipe = () => over.clearRect(0, 0, top.width, top.height);
  function rebuild() {
    wipe();
    under.clearRect(0, 0, base.width, base.height);
    under.drawImage(source, 0, 0);
    shapes.forEach((s) => paint(under, s));
    changed();
  }
  function commit(s: Shape) { shapes.push(s); undone = []; wipe(); paint(under, s); changed(); }

  const unit = () => base.width / base.getBoundingClientRect().width;
  function at(e: MouseEvent): Point {
    const r = base.getBoundingClientRect(), u = unit(), [x, y, w, h] = clip();
    const fit = (v: number, from: number, size: number) => Math.max(from, Math.min(v, from + size));
    return { x: fit((e.clientX - r.left) * u, x, w), y: fit((e.clientY - r.top) * u, y, h) };
  }
  function startText(e: MouseEvent) {
    const box = document.createElement("input"), p = at(e), u = unit(), ink = color, home = host.getBoundingClientRect();
    box.className = "ink";
    Object.assign(box.style, { left: `${e.clientX - home.left}px`, top: `${e.clientY - home.top}px`, color: ink });
    const end = (keep: boolean) => {
      finish = () => false;
      box.remove();
      if (keep && box.value.trim()) commit({ tool: "text", color: ink, unit: u, points: [p], text: box.value });
      return true;
    };
    finish = () => end(true);
    box.addEventListener("keydown", (k) => {
      k.stopPropagation();
      if (k.isComposing || k.keyCode === 229) return; // 输入法选词的回车
      if (k.key === "Enter") end(true); else if (k.key === "Escape") end(false);
    });
    host.append(box);
    box.focus();
  }

  const ink = () => tool === "marker" ? glow : color;
  const setColor = (i: number) => { if (tool === "marker") glow = COLORS[i]; else color = COLORS[i]; choosing = false; changed(); };

  const board = {
    get count() { return shapes.length; },
    get tool() { return tool; },
    get drawing() { return !!current; },
    rebuild,
    /** 结束正在输入的文字。返回之前是否在输入 */
    finishText: () => finish(),
    /** 不要正在画的这一笔 */
    drop() { current = null; wipe(); },
    /** 返回是否接手了这次按下 */
    down(e: MouseEvent) {
      board.stay();
      if (finish()) return true; // 正在输入文字时，点别处只是结束输入
      if (!tool) return false;
      if (tool === "text") { startText(e); return true; }
      const p = at(e);
      if (tool === "number") { commit({ tool, color, unit: unit(), points: [p], text: String(shapes.filter((s) => s.tool === "number").length + 1) }); return true; } // 点一下放一个，撤销后接着数
      current = { tool, color: ink(), unit: unit(), points: [p, p] };
      return true;
    },
    move(e: MouseEvent) {
      if (!current) return;
      if (current.tool === "pen" || current.tool === "marker") current.points.push(at(e)); else current.points[1] = at(e);
      wipe();
      paint(over, current);
    },
    up() {
      const s = current;
      current = null;
      if (!s) return;
      const r = area(s), tiny = 3 * s.unit;
      if (s.tool === "pen" || s.tool === "marker" ? s.points.length > 2 : r.w > tiny || r.h > tiny) commit(s); else wipe();
    },
    pick(next: Tool | null) { finish(); tool = next; choosing = false; changed(); },
    undo() { const s = shapes.pop(); if (s) { undone.push(s); rebuild(); } },
    redo() { const s = undone.pop(); if (s) { shapes.push(s); rebuild(); } },
    /** 工具、颜色、撤销的按键；返回是否处理了 */
    key(e: KeyboardEvent) {
      if (menuKey(e)) return true;
      const m = isMac ? e.metaKey : e.ctrlKey, key = e.key.toLowerCase(), chosen = TOOLS.find(([, , k]) => k.toLowerCase() === key);
      if (!["enter", "escape", "meta", "control", "shift", "alt"].includes(key)) board.stay(); // 按了别的键，说明还要继续
      if (m && key === "z") { if (e.shiftKey) board.redo(); else board.undo(); }
      else if (m || e.altKey || e.ctrlKey) return false;
      else if (chosen) board.pick(chosen[0]);
      else if (/^[1-6]$/.test(key)) setColor(Number(key) - 1);
      else return false;
      return true;
    },
    /** 整条工具条。只放当下用得到的：颜色收成一个点，不常用的进“更多” */
    bar({ toggle = false, more, close, done }: Bar) {
      if (leaving) return [el("span", "say", "放弃画好的标注？"), dockButton(null, "继续标注", board.stay), dockButton(null, "放弃", close, { cls: "stop", key: "Esc" }), dockButton("check", "复制", done, { cls: "main", key: "⏎" })];
      const tools = TOOLS.map(([t, name, key, icon]) => {
        const node = dockButton(icon, name, () => board.pick(toggle && t === tool ? null : t), { bare: true, key, tip: TIPS[t] ?? name }); // toggle：再点一次就放下
        node.setAttribute("aria-pressed", String(t === tool));
        return node;
      });
      const dot = (c: string, name: string, run: () => void, on = false, key = "") => {
        const node = dockButton(null, name, run, { bare: true, key, cls: on ? "dot on" : "dot" });
        node.style.setProperty("--ink", c);
        return node;
      };
      const colors = choosing ? COLORS.map((c, i) => dot(c, NAMES[i], () => setColor(i), c === ink(), String(i + 1))) : [dot(ink(), "换颜色", () => { choosing = true; changed(); })];
      const back = dockButton("undo", "撤销", board.undo, { bare: true, key: isMac ? "⌘Z" : "Ctrl+Z" });
      back.disabled = !shapes.length;
      const again = undone.length ? [dockButton("redo", "重做", board.redo, { bare: true, key: isMac ? "⇧⌘Z" : "Ctrl+Shift+Z" })] : [];
      const extra = more.length ? [dockButton("more", "更多", () => openMenu(more, extra[0]), { bare: true })] : [];
      return [...tools, ...colors, sep(), back, ...again, ...extra, sep(), dockButton("close", "取消", () => { if (board.leave()) close(); }, { bare: true, key: "Esc" }), dockButton("check", "复制", done, { cls: "main", key: "⏎" })];
    },
    /** 按一次退一步：没画完的一笔、正在输入的字。画过东西时先问一句。返回 true 表示可以关了 */
    leave() {
      if (current) { board.drop(); return false; }
      if (finish() && !shapes.length) return false;
      if (leaving || !shapes.length) return true;
      leaving = true;
      changed();
      return false;
    },
    /** 要做别的事了：画过东西就问一句，已经在问的不算数 */
    ask() { if (shapes.length && !leaving) { leaving = true; changed(); } },
    stay() { if (leaving) { leaving = false; changed(); } },
    /** 导出范围内的画面 */
    async png() {
      finish();
      closeMenu();
      const [x, y, w, h] = clip().map(Math.round), out = document.createElement("canvas");
      [out.width, out.height] = [w, h];
      out.getContext("2d")!.drawImage(base, x, y, w, h, 0, 0, w, h);
      const blob = await new Promise<Blob | null>((ok) => out.toBlob(ok, "image/png"));
      if (!blob) throw "图片导出失败";
      return new Uint8Array(await blob.arrayBuffer());
    },
  };
  return board;
}
