import { svg, type IconName } from "./icons";

/** 浮动工具条上的按钮。只有图标时，text 用作提示和朗读。 */
export function dockButton(icon: IconName | null, text: string, run: () => void, { cls = "", key = "", bare = false, tip = text } = {}) {
  const node = document.createElement("button");
  node.className = `btn ${bare ? "icon" : ""} ${cls}`;
  node.tabIndex = -1;
  if (bare) node.dataset.tip = key ? `${tip}  ${key}` : tip;
  node.setAttribute("aria-label", text);
  if (icon) node.append(svg(icon));
  if (!bare) node.append(text);
  if (key && !bare) node.append(cap(key));
  node.onmousedown = (e) => e.preventDefault(); // 不抢焦点
  node.onclick = run;
  return node;
}
export function cap(key: string) {
  const node = document.createElement("kbd");
  node.className = "cap";
  node.textContent = key;
  return node;
}
export function sep() {
  const node = document.createElement("i");
  node.className = "sep";
  return node;
}
