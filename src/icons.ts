/** 自己画的一套线性图标，24×24。内容都是这里写死的常量，不含外部数据。 */
const PATHS = {
  open: "M14 4h6v6M20 4l-9 9M18 14v4a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h4",
  folder: "M3 7.5A2.5 2.5 0 0 1 5.5 5H9l2.2 2.5H18.5A2.5 2.5 0 0 1 21 10v6.5a2.5 2.5 0 0 1-2.5 2.5h-13A2.5 2.5 0 0 1 3 16.5z",
  link: "M10 14a4 4 0 0 0 5.7 0l3.1-3.1a4 4 0 0 0-5.7-5.7L12 6.3M14 10a4 4 0 0 0-5.7 0l-3.1 3.1a4 4 0 0 0 5.7 5.7l1.1-1.1",
  quit: "M12 3.5v8M7 6.3a8 8 0 1 0 10 0",
  restart: "M20 12a8 8 0 1 1-2.5-5.8M20 3.5V8h-4.5",
  paste: "M9 4.5H7A2 2 0 0 0 5 6.5V19a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V6.5a2 2 0 0 0-2-2h-2M9 3h6v3.5H9zM12 10.5v6M9.5 14.2l2.5 2.5 2.5-2.5",
  clipboard: "M9 4.5H7A2 2 0 0 0 5 6.5V19a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V6.5a2 2 0 0 0-2-2h-2M9 3h6v3.5H9zM9 11.5h6M9 15.5h4",
  copy: "M10.5 8.5h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-8a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2zM5.5 15.5a2 2 0 0 1-2-2v-8a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2",
  top: "M5 4h14M12 20V8.5M7 13l5-5 5 5",
  block: "M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17zM6 6l12 12",
  trash: "M4 6.5h16M9 6.5V4h6v2.5M6 6.5l1 13.5h10l1-13.5M10 10.5v5.5M14 10.5v5.5",
  float: "M3.5 5h12v9h-12zM19 9.5h1.5V19H9v-1.5",
  pen: "M4 20l1-4.5L16.5 4l3.5 3.5L8.5 19zM14 6.5l3.5 3.5",
  read: "M4 8V5.5A1.5 1.5 0 0 1 5.5 4H8M16 4h2.5A1.5 1.5 0 0 1 20 5.5V8M20 16v2.5a1.5 1.5 0 0 1-1.5 1.5H16M8 20H5.5A1.5 1.5 0 0 1 4 18.5V16M8.5 9h7M12 9v6.5",
  enter: "M8 5.5v13l10.5-6.5z",
  crop: "M7 2.5V17h14.5M2.5 7H17v14.5",
  screen: "M3.5 4.5h17v12h-17zM9 20.5h6M12 16.5v4",
  record: "M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17zM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
  film: "M5.5 5h13A1.5 1.5 0 0 1 20 6.5v11a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 4 17.5v-11A1.5 1.5 0 0 1 5.5 5zM8 5v14M16 5v14M4 9.7h4M4 14.3h4M16 9.7h4M16 14.3h4",
  stop: "M8.5 7h7A1.5 1.5 0 0 1 17 8.5v7a1.5 1.5 0 0 1-1.5 1.5h-7A1.5 1.5 0 0 1 7 15.5v-7A1.5 1.5 0 0 1 8.5 7z",
  timer: "M12 5.5a7.5 7.5 0 1 0 0 15 7.5 7.5 0 0 0 0-15zM12 9.5V13l2.3 1.6M9.5 2.8h5",
  area: "M4 8.5V5.5A1.5 1.5 0 0 1 5.5 4h3M15.5 4h3A1.5 1.5 0 0 1 20 5.5v3M20 15.5v3a1.5 1.5 0 0 1-1.5 1.5h-3M8.5 20h-3A1.5 1.5 0 0 1 4 18.5v-3",
  pause: "M9 6v12M15 6v12",
  play: "M8 5.5v13l10.5-6.5z",
  gear: "M4 7h9M18 7h2M4 17h2M11 17h9M15.5 4.7a2.3 2.3 0 1 0 0 4.6 2.3 2.3 0 0 0 0-4.6zM8.5 14.7a2.3 2.3 0 1 0 0 4.6 2.3 2.3 0 0 0 0-4.6z",
  pin: "M8.5 3.5h7l-1 6.5 3 3.5h-11l3-3.5zM12 13.5V21",
  text: "M5 6.5h14M5 12h14M5 17.5h8",
  image: "M5.5 4h13A1.5 1.5 0 0 1 20 5.5v13a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 4 18.5v-13A1.5 1.5 0 0 1 5.5 4zM4.5 17l5-5 4 4 2.5-2.5 4 4M15 8.5h.01",
  file: "M13.5 3.5H7A1.5 1.5 0 0 0 5.5 5v14A1.5 1.5 0 0 0 7 20.5h10a1.5 1.5 0 0 0 1.5-1.5V8.5zM13.5 3.5v5h5",
  search: "M11 4a7 7 0 1 0 0 14 7 7 0 0 0 0-14zM16.2 16.2L20.5 20.5",
  rect: "M4 6h16v12H4z",
  arrow: "M5 19L19 5M10 5h9v9",
  oval: "M12 5c5 0 9 3.1 9 7s-4 7-9 7-9-3.1-9-7 4-7 9-7z",
  marker: "M9 14.5L16.5 4 21 7.5 13 17.5l-4.5.5zM9 14.5l4 3M3 21h11",
  number: "M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17zM10 9.5l2.3-1.5v8",
  type: "M5 7V5h14v2M12 5v14M9 19h6",
  mosaic: "M4 4h16v16H4zM4 12h16M12 4v16M4 4h8v8H4zM12 12h8v8h-8z",
  undo: "M8.5 5L4 9.5 8.5 14M4 9.5h10a5.5 5.5 0 0 1 0 11h-3",
  redo: "M15.5 5L20 9.5 15.5 14M20 9.5H10a5.5 5.5 0 0 0 0 11h3",
  close: "M6 6l12 12M18 6L6 18",
  calc: "M6.5 3.5h11A1.5 1.5 0 0 1 19 5v14a1.5 1.5 0 0 1-1.5 1.5h-11A1.5 1.5 0 0 1 5 19V5a1.5 1.5 0 0 1 1.5-1.5zM8.5 7.5h7M8.5 12h.01M12 12h.01M15.5 12h.01M8.5 16h.01M12 16h.01M15.5 16h.01",
  web: "M12 3.5a8.5 8.5 0 1 0 0 17 8.5 8.5 0 0 0 0-17zM3.5 12h17M12 3.5c2.6 2.4 3.7 5.2 3.7 8.5s-1.1 6.1-3.7 8.5c-2.6-2.4-3.7-5.2-3.7-8.5s1.1-6.1 3.7-8.5z",
  snippet: "M5 5.5h14A1.5 1.5 0 0 1 20.5 7v8a1.5 1.5 0 0 1-1.5 1.5h-7L7.5 20v-3.5H5A1.5 1.5 0 0 1 3.5 15V7A1.5 1.5 0 0 1 5 5.5zM8 9.5h8M8 12.8h5",
  save: "M12 5v14M5 12h14",
  back: "M14.5 5.5L8 12l6.5 6.5",
  keyboard: "M4.5 6.5h15A1.5 1.5 0 0 1 21 8v8a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 16V8a1.5 1.5 0 0 1 1.5-1.5zM7 10.2h.01M10.3 10.2h.01M13.7 10.2h.01M17 10.2h.01M8.5 14h7",
  alert: "M12 4.5l8.5 15h-17zM12 10v4.2M12 16.9h.01",
  more: "M6 11.6a.4.4 0 1 0 0 .8.4.4 0 0 0 0-.8zM12 11.6a.4.4 0 1 0 0 .8.4.4 0 0 0 0-.8zM18 11.6a.4.4 0 1 0 0 .8.4.4 0 0 0 0-.8z",
  check: "M5 12.5l4.5 4.5L19 7.5",
} as const;
export type IconName = keyof typeof PATHS;

const NS = "http://www.w3.org/2000/svg";
export function svg(name: IconName) {
  const node = document.createElementNS(NS, "svg"), path = document.createElementNS(NS, "path");
  node.setAttribute("viewBox", "0 0 24 24");
  node.setAttribute("aria-hidden", "true");
  path.setAttribute("d", PATHS[name]);
  node.append(path);
  return node;
}

/** 彩色图标块；tone 决定颜色，见 base.css */
export function tile(name: IconName, tone = "") {
  const node = document.createElement("span");
  node.className = `tile ${tone}`;
  node.append(svg(name));
  return node;
}

/** 上图标、下文字、右上角按键 */
export function actButton(name: IconName, text: string, key: string, on: boolean, run: () => void) {
  const node = document.createElement("button"), label = document.createElement("span"), hint = document.createElement("span");
  node.className = on ? "act on" : "act";
  node.tabIndex = -1;
  node.title = text;
  label.className = "name";
  label.textContent = text;
  hint.className = "key";
  hint.textContent = key;
  node.append(svg(name), label, hint);
  node.onmousedown = (e) => e.preventDefault(); // 不抢输入框的焦点
  node.onclick = run;
  return node;
}

/** "⌥⇧C" → 三个键帽；"Alt+C" → 两个 */
export function keycaps(label: string) {
  const node = document.createElement("span");
  node.className = "keys";
  const parts = label.includes("+") && label.length > 1 ? label.split("+") : /^([⌃⌥⇧⌘]*)(.*)$/.exec(label)!.slice(1).flatMap((p, i) => (i ? [p] : [...p]));
  for (const part of parts.filter(Boolean)) {
    const cap = document.createElement("kbd");
    cap.className = "cap";
    cap.textContent = part === "Space" ? "空格" : part;
    node.append(cap);
  }
  return node;
}
