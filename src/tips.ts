/** 指着图标时显示中文名称。所有窗口共用这一个：给元素写上 data-tip 就行。
 *  不用系统自带的 title：我们的窗口多半不抢焦点，系统的提示不一定出来 */
const node = document.createElement("div");
node.className = "chip tips";
node.setAttribute("aria-hidden", "true"); // 名称已经在 aria-label 里，不重复朗读
let on: HTMLElement | null = null, timer = 0, muted: HTMLElement | null = null;

function show(target: HTMLElement) {
  if (!target.isConnected) return hide();
  node.textContent = target.dataset.tip!;
  document.body.append(node);
  const r = target.getBoundingClientRect(), w = node.offsetWidth, h = node.offsetHeight, gap = 8;
  // 浮动工具条整条让开，不压住旁边的按钮；大块的内容（缩略图）放在它里面的上方
  const bar = (target.closest(".dock") ?? target).getBoundingClientRect();
  const above = bar.top - gap - h, below = bar.bottom + gap;
  const top = r.height > 60 ? r.top + 8 : above >= 4 && target.closest(".dock") || below + h + 4 > innerHeight ? above : below;
  node.style.left = `${Math.round(Math.max(6, Math.min(r.left + (r.width - w) / 2, innerWidth - w - 6)))}px`;
  node.style.top = `${Math.round(Math.max(4, top))}px`;
  node.classList.add("on");
}
function hide() { clearTimeout(timer); node.classList.remove("on"); node.remove(); on = null; }
/** 鼠标现在指着谁。按下之后先不提示，移到别处再说 */
export function pointAt(at: Element | null) {
  const next = at?.closest<HTMLElement>("[data-tip]:not([data-tip=''])") ?? null;
  if (next !== muted) muted = null;
  if (next === on || (next && next === muted)) return;
  const quick = !!on; // 从一个图标移到下一个时立刻换
  hide();
  if (!next) return;
  on = next;
  if (quick) show(next); else timer = window.setTimeout(() => show(next), 120);
}
addEventListener("mousemove", (e) => pointAt(e.buttons ? null : document.elementFromPoint(e.clientX, e.clientY)), true);
addEventListener("mousedown", () => { muted = on; hide(); }, true);
addEventListener("keydown", hide, true);
addEventListener("blur", hide);
document.documentElement.addEventListener("mouseleave", hide);
