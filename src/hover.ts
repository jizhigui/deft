import { getCurrentWindow } from "@tauri-apps/api/window";
import { pointAt } from "./tips";

/** 不接收键盘的窗口，系统不保证把悬停送给网页。后端把鼠标位置报过来（null 为移出），这里补上悬停的样子和事件。 */
let path: Element[] = [];
let ready = false;
/** 每条 :hover 样式都多配一个 .hot。第一次用到时才做，那时样式一定加载好了 */
function prepare() {
  ready = true;
  for (const sheet of document.styleSheets) {
    const rules = [...sheet.cssRules].filter((r): r is CSSStyleRule => r instanceof CSSStyleRule && r.selectorText.includes(":hover"));
    for (const r of rules) sheet.insertRule(r.cssText.replace(r.selectorText, r.selectorText.replaceAll(":hover", ".hot")), sheet.cssRules.length);
  }
}
export async function followMouse() {
  await getCurrentWindow().listen<[number, number] | null>("mouse", ({ payload }) => {
    if (!ready) prepare();
    const at = payload && document.elementFromPoint(...payload), now: Element[] = [];
    for (let n: Element | null = at; n; n = n.parentElement) now.push(n);
    for (const n of path) if (!now.includes(n)) { n.classList.remove("hot"); n.dispatchEvent(new MouseEvent("mouseleave")); }
    for (const n of now) if (!path.includes(n)) { n.classList.add("hot"); n.dispatchEvent(new MouseEvent("mouseenter")); }
    path = now;
    pointAt(at);
  });
}
