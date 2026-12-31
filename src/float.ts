import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { dragOut } from "./dragout";
import { followMouse } from "./hover";
import { svg } from "./icons";

const close = () => void invoke("float_close");
const shut = document.getElementById("close")!;
shut.append(svg("close"));
shut.dataset.tip = "关闭";
shut.onclick = close;
const out = document.getElementById("out")!;
out.prepend(svg("open"));
dragOut(out, "pin", (reason) => { out.textContent = reason; });
// 移动后才开始拖，否则双击会被当成拖动
let down = false;
addEventListener("mousedown", (e) => { down = e.button === 0 && !shut.contains(e.target as Node) && !out.contains(e.target as Node); });
addEventListener("mouseup", () => { down = false; });
addEventListener("mousemove", () => { if (down) { down = false; void getCurrentWindow().startDragging(); } });
addEventListener("dblclick", (e) => { if (!out.contains(e.target as Node)) close(); });
addEventListener("keydown", (e) => { if (e.key === "Escape") close(); });
addEventListener("contextmenu", (e) => { e.preventDefault(); close(); });
addEventListener("wheel", (e) => void invoke("float_scale", { factor: Math.exp(-e.deltaY / 400) }), { passive: true });

void followMouse();
const src = await invoke<string | null>("window_image");
if (src) (document.getElementById("img") as HTMLImageElement).src = src;
