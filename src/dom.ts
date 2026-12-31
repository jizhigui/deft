export const isMac = navigator.userAgent.includes("Mac");

/** 路径太长时从开头省略整段文件夹，保留最有用的末尾。汉字按两个字符宽算 */
export function tail(path: string, max: number) {
  const width = (s: string) => [...s].reduce((n, c) => n + (c.charCodeAt(0) > 255 ? 2 : 1), 0);
  if (width(path) <= max) return path;
  const parts = path.split(/(?=[/\\])/);
  let out = parts.pop() ?? "";
  while (parts.length && width(parts[parts.length - 1] + out) < max) out = parts.pop() + out;
  return `…${out}`;
}

// 只用 textContent：剪贴板内容可能是网页代码，绝不能当成页面渲染
export function el(tag: string, cls = "", text = "", ...children: Node[]) {
  const node = document.createElement(tag);
  node.className = cls;
  if (text) node.textContent = text;
  node.append(...children);
  return node;
}
