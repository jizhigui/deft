import { invoke } from "@tauri-apps/api/core";

/** 按住往外拖，就把这一项当成文件拖到别的应用。之后的过程由系统接管，网页收不到松手 */
export function dragOut(node: HTMLElement, id: string, failed: (reason: string) => void) {
  node.addEventListener("mousedown", (e) => {
    if (e.button !== 0) return;
    const move = (m: MouseEvent) => {
      if (!(m.buttons & 1)) return stop();
      if (Math.hypot(m.clientX - e.clientX, m.clientY - e.clientY) < 6) return;
      stop();
      // 万一没拖成，松手时也不能当成单击
      const block = (c: Event) => { c.stopPropagation(); c.preventDefault(); };
      node.addEventListener("click", block, { capture: true, once: true });
      addEventListener("mousedown", () => node.removeEventListener("click", block, true), { capture: true, once: true });
      invoke("drag_out", { id }).catch((r) => failed(String(r)));
    };
    const stop = () => { removeEventListener("mousemove", move); removeEventListener("mouseup", stop); };
    addEventListener("mousemove", move);
    addEventListener("mouseup", stop);
  });
}
