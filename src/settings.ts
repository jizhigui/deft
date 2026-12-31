import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { el, isMac } from "./dom";
import { keycaps, tile, type IconName } from "./icons";

interface App { id: string; name: string }
interface Snippet { id: number; keyword: string; title: string; body: string }
interface View {
  autostart: boolean; theme: string; engine: string; permissions: [boolean, boolean] | null; version: string; data_dir: string;
  clip_on: boolean; clip_error: string | null; clip_count: number; keep_days: number; keep_count: number; excluded: App[]; candidates: App[];
  files_on: boolean; dirs: [string, string, boolean][]; file_count: number; files_full: boolean; scanning: boolean; snippets: Snippet[];
  /** 倒数、录下鼠标、帧数、原始清晰度；Windows 没有这些选项 */
  record: boolean | null; capture_dir: string;
}
interface Hotkey { name: string; title: string; label: string; default_label: string; active: boolean }

const PAGES: [string, string, IconName, string][] = [
  ["general", "通用", "gear", ""], ["keys", "快捷键", "keyboard", "shot"], ["clip", "剪贴板", "clipboard", "clip"], ["record", "截图与录屏", "record", "rec"], ["snippets", "短语", "snippet", "snip"], ["files", "文件搜索", "file", "folder"],
];
const HOTKEY_ICONS: Record<string, [IconName, string]> = {
  panel: ["search", ""], clips: ["clipboard", "clip"], shot: ["crop", "shot"], record: ["record", "rec"], text: ["read", "read"], files: ["file", "folder"],
};
const $ = (id: string) => document.getElementById(id)!;
const pageBox = $("page"), nav = $("nav"), message = $("message");
let view: View, keys: Hotkey[] = [], page = "general", recording = "", editing: Snippet | null = null;

// ---- 小控件 ----
let timer = 0;
function tell(text: string, error = false, ...extra: Node[]) {
  clearTimeout(timer);
  message.hidden = !text;
  message.className = error ? "error" : "";
  message.replaceChildren(el("span", "", text), ...extra);
  if (text && !error && !extra.length) timer = setTimeout(() => { message.hidden = true; }, 2500);
}
function button(text: string, run: () => void, cls = "") {
  const node = el("button", `btn ${cls}`, text) as HTMLButtonElement;
  node.onclick = run;
  return node;
}
/** 第一次点变成“再点一次确认”，第二次才执行 */
function twice(text: string, run: () => void) {
  const node = button(text, () => {
    if (node.dataset.sure) return run();
    node.dataset.sure = "1";
    node.textContent = "再点一次确认";
    setTimeout(() => { delete node.dataset.sure; node.textContent = text; }, 3000);
  }, "bad");
  return node;
}
function toggle(name: string, label: string, on: boolean, change: (on: boolean) => void) {
  const node = el("button", "switch");
  node.id = `set-${name}`;
  node.setAttribute("role", "switch");
  node.setAttribute("aria-checked", String(on));
  node.setAttribute("aria-label", label);
  node.onclick = () => change(!on);
  return node;
}
function choose(name: string, label: string, options: [string, string][], value: string, change: (value: string) => void) {
  const node = document.createElement("select");
  node.id = `set-${name}`;
  node.setAttribute("aria-label", label);
  for (const [v, text] of options) node.add(new Option(text, v, false, v === value));
  node.onchange = () => change(node.value);
  return node;
}
function line(title: string, note: string, ...controls: Node[]) {
  const what = el("div", "what", "", el("span", "", title));
  if (note) what.append(el("small", "", note));
  return el("div", "line", "", what, ...controls);
}
const group = (...lines: Node[]) => el("div", "group", "", ...lines);

async function reload() { [view, keys] = await Promise.all([invoke<View>("settings_get"), invoke<Hotkey[]>("hotkeys_list")]); draw(); }
async function set(name: string, value: unknown, done = "") {
  try {
    const question = await invoke<string | null>("settings_set", { name, value, confirmed: false });
    if (question) {
      tell(question, false, button("取消", () => { tell(""); void reload(); }), button("删除", async () => {
        try { await invoke("settings_set", { name, value, confirmed: true }); tell("已保存"); } catch (e) { tell(String(e), true); }
        void reload();
      }, "bad"));
    } else tell(done);
  } catch (e) {
    tell(String(e), true);
  }
  await reload();
}

// ---- 各页 ----
function general() {
  const nodes: Node[] = [el("h1", "", "通用"), group(
    line("登录时自动启动", "在后台等待快捷键，不弹出面板", toggle("autostart", "登录时自动启动", view.autostart, (on) => void set("autostart", on))),
    line("外观", "", choose("theme", "外观", [["auto", "跟随系统"], ["light", "浅色"], ["dark", "深色"]], view.theme, (v) => void set("theme", v))),
    line("网页搜索", "搜索结果的最后一行，按回车才会打开浏览器", choose("engine", "网页搜索", [["bing", "必应"], ["baidu", "百度"], ["google", "Google"]], view.engine, (v) => void set("engine", v))),
  )];
  if (view.permissions) {
    const state = (ok: boolean, name: string) => ok ? el("span", "state ok", "已允许") : button("去开启", () => void set("permission", name));
    nodes.push(el("h2", "", "系统权限"), group(
      line("辅助功能", "用来自动粘贴；没有时只复制，需要自己按 ⌘V", state(view.permissions[0], "paste")),
      line("录屏与系统录音", "用来截图、录屏和识别屏幕文字；开启后要重新打开 Deft", state(view.permissions[1], "screen")),
    ), el("p", "note", "更新 Deft 后，系统可能要求重新授权。如果开关已经打开却不起作用，请在系统设置里先移除 Deft，再重新添加。"));
  }
  nodes.push(el("h2", "", "关于"), group(
    line("版本", "", el("span", "state", view.version)),
    line("数据位置", view.data_dir, button("打开", () => void set("data_dir", ""))),
  ), el("p", "note", "所有数据只存在这台电脑上。Deft 自己不联网。"));
  return nodes;
}

function hotkeys() {
  return [el("h1", "", "快捷键"), group(...keys.map((k) => {
    const on = recording === k.name, key = el("button", `key${on ? " on" : ""}${k.label && !k.active && !recording ? " bad" : ""}`);
    if (!on && k.label) key.append(keycaps(k.label)); else key.textContent = on ? "请按下组合键" : "未设置";
    key.setAttribute("aria-label", `${k.title}的快捷键`);
    key.onclick = () => void (on ? stop() : start(k.name));
    const row = line(k.title, "");
    row.prepend(tile(...HOTKEY_ICONS[k.name]));
    if (k.label !== k.default_label) row.append(button(k.default_label ? "恢复默认" : "清除", () => void saveKey(k.name, null), "plain"));
    row.append(key);
    return row;
  })), el("p", "note", "点右侧的按键，再按下新的组合键。Esc 取消，退格停用。如果按了没反应，或弹出了别的应用，说明按键被占用，请换一个。")];
}

function clip() {
  const people = view.candidates.map((a): [string, string] => [a.id, a.name]);
  const nodes: Node[] = [el("h1", "", "剪贴板"), group(
    line("记录剪贴板", isMac ? "加密保存在本机，只有你的账号能读，不会上传" : "加密保存在本机，密钥由系统保管，不会上传", toggle("clip", "记录剪贴板", view.clip_on, (on) => void set("clip", on))),
    line("保留时间", "置顶的不会过期", choose("keep_days", "保留时间", [["7", "7 天"], ["30", "30 天"], ["90", "90 天"], ["365", "1 年"], ["0", "不限"]], String(view.keep_days), (v) => void set("keep_days", v, "已保存"))),
    line("最多保留", "图片合计超过 500 MB 时先清理最旧的", choose("keep_count", "最多保留", [["200", "200 条"], ["500", "500 条"], ["1000", "1000 条"], ["3000", "3000 条"]], String(view.keep_count), (v) => void set("keep_count", v, "已保存"))),
    line(`现有 ${view.clip_count} 条记录`, "", twice("清空未置顶的", async () => {
      try { await invoke("run", { id: "clip_clear", action: "run", confirmed: true }); tell("已清空"); } catch (e) { tell(String(e), true); }
      void reload();
    })),
  )];
  if (view.clip_error) nodes.push(el("p", "note", `剪贴板历史打不开：${view.clip_error}。旧记录没有删除，可以再次打开上面的开关重试。`));
  nodes.push(el("h2", "", "不记录这些应用"));
  const rows: Node[] = view.excluded.map((a) => line(a.name, "", button("移除", () => void set("include", a.id), "plain")));
  if (people.length) rows.push(line("添加应用", "", choose("exclude", "添加应用", [["", "选择…"], ...people], "", (id) => {
    const app = view.candidates.find((a) => a.id === id);
    if (app) void set("exclude", app, `不再记录来自 ${app.name} 的内容`);
  })));
  if (rows.length) nodes.push(group(...rows));
  nodes.push(el("p", "note", "密码、钥匙串访问、1Password、Bitwarden 和 KeePass 始终不记录。其他应用标记为敏感的内容也会跳过，但并非所有应用都会标记。"));
  return nodes;
}

function capture() {
  const nodes: Node[] = [el("h1", "", "截图与录屏")];
  if (view.record !== null) {
    nodes.push(group(
      line("录下鼠标", "", toggle("rec_cursor", "录下鼠标", view.record, (on) => void set("rec_cursor", on))),
    ), el("p", "note", "录屏不含声音。录制时屏幕不会休眠，Deft 自己的边框和控制条不会录进去。"));
    nodes.push(el("h2", "", "保存位置"));
  }
  nodes.push(group(line(view.capture_dir, "截图和录屏都存在这里，同时复制好，可以直接粘贴", button("更改", () => void set("capture_pick", "")), button("打开", () => void set("capture_dir", "")))));
  return nodes;
}

const EXAMPLES: Snippet[] = [
  { id: 0, keyword: "mail", title: "我的邮箱", body: "name@example.com" },
  { id: 0, keyword: "hello", title: "客户问候", body: "{input:姓名} 您好，今天是 {date:MM月dd日}，……" },
];
function snippets() {
  if (editing) return snippetForm(editing);
  const add = button("新建短语", () => edit({ id: 0, keyword: "", title: "", body: "" }), "main");
  const nodes: Node[] = [el("div", "head", "", el("h1", "", "短语"), add)];
  if (!view.snippets.length) {
    nodes.push(el("div", "group empty", "", el("strong", "", "把常用的话存起来，输入短码就能粘贴"), el("span", "", "可以从一个例子开始"),
      el("div", "chips", "", ...EXAMPLES.map((s) => button(s.title, () => edit({ ...s }))))));
    (nodes[1].lastChild as HTMLElement).style.justifyContent = "center";
  } else nodes.push(group(...view.snippets.map((s) => {
    const row = line(s.title, s.body.replace(/\s+/g, " ").slice(0, 60));
    row.classList.add("pick");
    row.tabIndex = 0;
    row.onclick = () => edit({ ...s });
    row.onkeydown = (e) => { if (e.key === "Enter") edit({ ...s }); };
    if (s.keyword) row.append(el("span", "keys", "", el("kbd", "cap", s.keyword)));
    return row;
  })));
  nodes.push(el("p", "note", `在面板里输入短码后回车即可粘贴；输入 ; 只看短语。短语保存在本机，不加密，请不要存密码。`));
  return nodes;
}
let original = "";
const same = (s: Snippet) => JSON.stringify([s.keyword, s.title, s.body]);
/** 离开正在写的短语。改过没保存时先问，不直接丢掉 */
function leave(then: () => void) {
  if (!editing || same(editing) === original) return then();
  const s = editing;
  tell("这条短语还没保存", false,
    button("继续写", () => tell("")), button("不保存", () => { editing = null; then(); }, "bad"), button("保存", () => void saveSnippet(s).then((ok) => { if (ok) then(); }), "main"));
}
async function saveSnippet(s: Snippet) {
  try { await invoke("snippet_save", { snippet: s }); editing = null; await reload(); tell("已保存"); return true; } catch (e) { tell(String(e), true); return false; }
}
function edit(s: Snippet | null) { editing = s; original = s ? same(s) : ""; tell(""); draw(); (document.getElementById(s?.body ? "f-keyword" : "f-body") as HTMLElement | null)?.focus(); }
function snippetForm(s: Snippet) {
  const field = (id: "title" | "keyword", label: string, hint: string) => {
    const box = document.createElement("input");
    Object.assign(box, { type: "text", id: `f-${id}`, value: s[id], placeholder: hint, spellcheck: false, autocomplete: "off" });
    box.oninput = () => { s[id] = box.value; };
    return el("label", "", "", document.createTextNode(label), box);
  };
  const body = document.createElement("textarea");
  Object.assign(body, { id: "f-body", value: s.body, spellcheck: false });
  body.oninput = () => { s.body = body.value; };
  const insert = (text: string, from = text.length, to = from) => {
    const at = body.selectionStart;
    body.setRangeText(text, at, body.selectionEnd, "end");
    s.body = body.value;
    body.focus();
    body.setSelectionRange(at + from, at + to);
  };
  const save = () => saveSnippet(s);
  const remove = async () => {
    try { await invoke("snippet_delete", { id: s.id }); editing = null; tell("已删除"); await reload(); } catch (e) { tell(String(e), true); }
  };
  const form = el("div", "form", "", field("title", "名称", "不填就用内容开头"), field("keyword", "短码", "可不填，例如 mail"),
    el("label", "wide", "", document.createTextNode("内容"), body));
  form.onkeydown = (e) => {
    if (e.isComposing || e.keyCode === 229) return;
    if (e.key === "Enter" && (isMac ? e.metaKey : e.ctrlKey)) { e.preventDefault(); void save(); }
    else if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); leave(() => edit(null)); }
  };
  return [el("div", "head", "", el("h1", "", s.id ? "编辑短语" : "新建短语")), form,
    el("div", "chips", "", button("插入日期", () => insert("{date}")), button("插入时间", () => insert("{time}")), button("插入剪贴板内容", () => insert("{clipboard}")),
      button("插入要填写的内容", () => insert("{input:名称}", 7, 9))),
    el("p", "note", "花括号里的内容会在粘贴时替换。日期可以写成 {date:yyyy年MM月dd日}；{input:姓名} 会在粘贴前让你填写。"),
    el("div", "bar", "", button(`保存 ${isMac ? "⌘⏎" : "Ctrl+Enter"}`, () => void save(), "main"), button("取消", () => leave(() => edit(null))), el("i"), ...(s.id ? [twice("删除", () => void remove())] : []))];
}

function files() {
  const nodes: Node[] = [el("h1", "", "文件搜索"), group(
    line("搜索文件", "索引只有文件名，放在内存里。选中某个文件时才读取它来预览", toggle("files", "搜索文件", view.files_on, (on) => void set("files", on))),
  )];
  if (!view.files_on) return [...nodes, el("p", "note", "打开后默认搜索桌面、文稿和下载。系统会分别询问是否允许访问，请选“允许”。")];
  nodes.push(el("h2", "", "搜索范围"), group(
    ...view.dirs.map(([path, short, ok]) => line(short, ok ? "" : "读取不了，可能没有授权或已被移走", ...(ok || !isMac ? [] : [button("去开启", () => void set("permission", "files"))]), button("移除", () => void set("dir_remove", path), "plain"))),
    line("添加文件夹", "", button("选择…", () => void set("dir_add", ""))),
  ), el("p", "note", view.scanning ? "正在建立索引…" : `已收录 ${view.file_count.toLocaleString()} 个文件和文件夹${view.files_full ? "，已达到上限，更深的没有收录，请缩小范围" : ""}。隐藏文件和 node_modules 等不收录。`));
  return nodes;
}

const DRAW: Record<string, () => Node[]> = { general, keys: hotkeys, clip, record: capture, snippets, files };
let drawn = "";
function draw() {
  nav.replaceChildren(...PAGES.map(([id, name, icon, tone]) => {
    const node = el("button", id === page ? "on" : "", "", tile(icon, tone), el("span", "", name));
    node.onclick = () => go(id);
    return node;
  }));
  const top = pageBox.scrollTop, focus = document.activeElement?.id, now = page + (editing ? "+" : "");
  pageBox.replaceChildren(...DRAW[page]());
  pageBox.scrollTop = drawn === now ? top : 0; // 刷新时保持原来的位置
  if (focus && drawn === now) document.getElementById(focus)?.focus();
  drawn = now;
}
function go(next: string) { leave(() => { if (recording) void stop(); page = next; editing = null; tell(""); draw(); }); }

// ---- 录入快捷键 ----
async function start(name: string) {
  recording = name;
  tell("");
  await invoke("hotkeys_pause", { on: true }); // 否则按下旧键会触发动作
  draw();
}
async function stop() {
  recording = "";
  await invoke("hotkeys_pause", { on: false });
  await reload();
}
async function saveKey(name: string, value: string | null) {
  recording = "";
  try {
    await invoke("hotkeys_set", { name, keys: value });
    tell(value === "" ? "已停用" : "已保存，现在就能用");
  } catch (e) {
    tell(String(e), true);
  }
  await reload();
}
addEventListener("keydown", (e) => {
  if (!recording) {
    // 屏蔽刷新、查找等；⌘W 和 Esc 关闭窗口
    const m = isMac ? e.metaKey : e.ctrlKey, key = e.key.toLowerCase();
    if ((m && key === "w") || (key === "escape" && !e.isComposing && e.keyCode !== 229)) { e.preventDefault(); leave(() => void invoke("settings_close")); }
    else if (key === "f5" || (m && ["r", "p", "f", "g"].includes(key))) e.preventDefault();
    return;
  }
  e.preventDefault();
  if (["Shift", "Control", "Alt", "Meta"].includes(e.key)) return; // 还在按修饰键
  const mods = [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.metaKey && "Super"].filter(Boolean);
  if (!mods.length && e.code === "Escape") return void stop();
  if (!mods.length && e.code === "Backspace") return void saveKey(recording, "");
  void saveKey(recording, [...mods, e.code].join("+"));
});
addEventListener("blur", () => { if (recording) void stop(); });
addEventListener("focus", () => { if (!recording && !editing) void reload(); }); // 从系统设置授权回来后更新状态
addEventListener("contextmenu", (e) => { if (!(e.target instanceof HTMLTextAreaElement || e.target instanceof HTMLInputElement)) e.preventDefault(); });

/** 从面板打开时指定要看哪一页，或要编辑哪条短语 */
async function jump() {
  const target = await invoke<{ page: string; snippet: number | null; body: string | null } | null>("settings_target");
  if (!target?.page) return;
  leave(() => {
    page = target.page;
    editing = null;
    if (target.snippet === null) return draw();
    edit({ ...(view.snippets.find((s) => s.id === target.snippet) ?? { id: 0, keyword: "", title: "", body: target.body ?? "" }) });
    if (target.body) original = ""; // 从剪贴板带过来的内容，还没存过
  });
}
await reload();
await jump();
// 点窗口左上角的关闭也一样，先问没保存的短语
await getCurrentWindow().onCloseRequested((e) => { if (editing && same(editing) !== original) { e.preventDefault(); leave(() => void invoke("settings_close")); } });
await listen("settings-target", async () => { await reload(); await jump(); });
for (const name of ["files-changed", "settings-changed", "clips-changed"]) await listen(name, () => { if (!editing && !recording) void reload(); });
