import { cap } from "./dock";
import { el } from "./dom";
import { svg, type IconName } from "./icons";

/** 右键菜单和“更多”共用。每一项都有文字，按键只是捷径 */
export interface Item { icon: IconName; text: string; key?: string; danger?: boolean; run: () => void }
let open: { cover: HTMLElement; items: Item[]; lines: HTMLElement[]; on: number } | null = null;

export const menuOpen = () => !!open;
export function closeMenu() { open?.cover.remove(); open = null; }
function pick(i: number) { const item = open?.items[i]; closeMenu(); item?.run(); }
function light(i: number) {
  if (!open) return;
  open.on = (i + open.items.length) % open.items.length;
  open.lines.forEach((n, k) => n.classList.toggle("on", k === open!.on));
}
/** at：从哪个按钮弹出，或鼠标的位置。会删东西的排在最后，和前面隔开 */
export function openMenu(all: Item[], at: HTMLElement | { x: number; y: number }) {
  closeMenu();
  const items = [...all.filter((i) => !i.danger), ...all.filter((i) => i.danger)], split = items.findIndex((i) => i.danger);
  const lines = items.map((item, i) => {
    const line = el("button", `item${item.danger ? " danger" : ""}${i && i === split ? " split" : ""}`, "", svg(item.icon), el("span", "", item.text));
    line.tabIndex = -1;
    line.setAttribute("role", "menuitem");
    if (item.key) line.append(cap(item.key));
    line.onmouseenter = () => light(i);
    line.onclick = () => pick(i);
    return line;
  });
  const box = el("div", "menu", "", ...lines), cover = el("div", "cover", "", box);
  box.setAttribute("role", "menu");
  // 点菜单外面只是收起菜单，不会顺带点到底下的东西
  cover.onmousedown = (e) => { e.preventDefault(); e.stopPropagation(); if (e.target === cover) closeMenu(); };
  cover.oncontextmenu = (e) => { e.preventDefault(); e.stopPropagation(); if (e.target === cover) closeMenu(); };
  document.body.append(cover);
  const w = box.offsetWidth, h = box.offsetHeight;
  let x: number, y: number;
  if (at instanceof HTMLElement) {
    const r = at.getBoundingClientRect();
    [x, y] = [r.left + r.width / 2 - w / 2, r.top - h - 8 >= 8 ? r.top - h - 8 : r.bottom + 8];
  } else [x, y] = [at.x + 2, at.y + h + 10 > innerHeight ? at.y - h : at.y + 2];
  Object.assign(box.style, { left: `${Math.max(8, Math.min(x, innerWidth - w - 8))}px`, top: `${Math.max(8, Math.min(y, innerHeight - h - 8))}px` });
  open = { cover, items, lines, on: 0 };
  light(0);
}
/** 菜单开着时先交给它。返回 false 表示这个键不归菜单管（菜单已收起，照常处理） */
export function menuKey(e: KeyboardEvent) {
  if (!open) return false;
  if (e.key === "ArrowDown" || e.key === "Tab") light(open.on + 1);
  else if (e.key === "ArrowUp") light(open.on - 1);
  else if (e.key === "Enter") { if (!e.repeat) pick(open.on); }
  else if (e.key === "Escape") closeMenu();
  else if (!["Meta", "Control", "Alt", "Shift"].includes(e.key)) { closeMenu(); return false; }
  return true;
}
