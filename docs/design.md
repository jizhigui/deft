# 效率启动器设计文档

2026-12-29 · 状态：0.6.1 已完成第 1 阶段的大部分和第 2 阶段的短语、计算换算（macOS 自测通过，Windows 只做过交叉编译，未运行）。各项进度见 F 节“当前进度”

## 0. 已定的决定

目标是一款 macOS 和 Windows 都能用的启动器，各自打成安装包，分别安装、独立使用，两端不需要互相连接。

| # | 事项 | 决定 | 理由 | 放弃了什么 |
|---|---|---|---|---|
| 1 | 平台 | macOS 14+；Windows 10 22H2 和 Windows 11。不做 Linux | 使用者要求通用 | 只做 macOS 时更简单的实现 |
| 2 | 技术方案 | Tauri 2：一套 Rust 核心加一套网页界面；抢焦点、粘贴、预览等行为按平台写原生代码 | 界面和业务只写一遍，又不必像 Electron 那样自带 Chromium。比较见 D 节 | 纯原生更低的内存占用和更直接的窗口控制 |
| 3 | 安装包 | macOS 出一个通用 `.dmg`（Apple 芯片和 Intel 共用）；Windows 出 x64 的 `setup.exe` | 每个平台只有一个下载项，用户不用先弄清自己的芯片 | 首版不出 MSI、Windows ARM64 原生包，不上应用商店 |
| 4 | 翻译聚合 | 维持 P2 | 要联网和自备密钥；免费的系统翻译只有 macOS 有，两端体验不一致 | 首批版本里的多来源对比。P1 的命令可以先做到“带着输入文字打开翻译网页” |
| 5 | “窗口置顶” | 指本面板钉住：保持在最前，执行动作或失焦后不收起 | 需求写的是“保持窗口不被关闭” | 置顶其他应用的窗口。Windows 有现成接口，macOS 没查到公开接口，做了也无法两端一致 |
| 6 | “<50ms”的口径 | 从按键到首批本地结果上屏，P95 < 50ms，两端分别测 | 翻译、汇率等异步来源不算在内，后到后补 | — |
| 7 | 剪贴板保留 | 30 天或 1000 条，先到为准，可改 | 够日常回溯，全部条目可放内存搜索 | — |
| 8 | 默认热键 | macOS `⌥⇧Space`，Windows `Alt+Space`，可在设置里改 | 使用者同时在用 HapiGo，macOS 避开它的 `⌥Space`；避开聚焦搜索的 `⌘Space` 和常用于切换中文输入法的 `Ctrl+Space` | Windows 上 `Alt+Space` 原有的窗口菜单 |
| 9 | 现有 Swift 原型 | 保留作参照，不再加功能，不进安装包 | 见 H 节 | 直接在原型上继续开发 |
| 10 | 签名证书 | 不购买，应用只自用、不销售；macOS 用免费的自签名证书固定身份 | 使用者决定 | 安装时没有系统警告；钥匙串按每版程序的哈希放行，没有 Apple 团队编号就无法跨版本，所以 0.9.0 起 macOS 不再把密钥放在钥匙串（见“密钥保存”） |

## A. 产品定位与目标用户

**一句话定位**：按一次热键，不打断手头的事，就能找到东西并一步处理完的键盘面板，macOS 和 Windows 通用。

| 用户 | 每天重复的动作 | 用本产品后 |
|---|---|---|
| 开发者 | 切到终端敲同一条命令；找文件再复制路径 | 输入别名回车执行；搜到文件按一次 `⌘3` / `Ctrl+3` 复制路径 |
| 运营、客服、商务 | 在多个文档间搬运话术、邮箱、电话 | 输入短码粘贴，姓名和日期自动填好 |
| 同时用两种电脑的人 | 换一台电脑就换一套工具和按键 | 两端同样的前缀、动作编号和操作顺序 |

跨语言工作者要等第 3 阶段的翻译聚合，首批不以他们为主要用户。

**与系统和现有工具的关系**：macOS 26 起，聚焦搜索已有剪贴板历史和快捷键触发动作；Windows 也自带剪贴板历史，微软的 PowerToys Run 已有搜索、计算和命令。“有这些功能”不是卖点，要在三处做得明显更好：

1. 任何对象选中后，动作都在同一位置，用同一组数字键执行，两端一致。
2. 剪贴板支持置顶和长期保留；带变量的短语与它共用一个搜索框。
3. 命令、脚本、短语都能从这个入口走完，不必跳转。

**不做**：笔记、待办、AI 聊天、窗口布局管理、云同步账号体系。两台电脑之间也不同步数据。

## B. 功能优先级

- **P0**：少了它，产品不成立，进入第 1 阶段。
- **截屏录屏**：0.2.0 按使用者要求新增，范围见 C 节“截屏与录屏”。
- **P1**：让用户每天多用几次，进入第 2 阶段。
- **P2**：扩展生态或服务少数人，进入第 3 阶段。

除非注明，验收标准在 macOS 和 Windows 上都要通过。

| 优先级 | 模块 | 解决的高频痛点 | MVP 范围 | 验收标准 |
|---|---|---|---|---|
| P0 | 1 即时搜索与预览 | 记不全名字，要到处翻 | 应用、指定目录内的文件名、剪贴板、短语；子序列、拼音全拼与首字母；右侧预览文本、图片、PDF 首页 | 5 万条内存数据下，按键到上屏 P95 < 50ms；热键到面板可输入 P95 < 100ms；`vsc` 首位是 Visual Studio Code，`wx` 首位是微信 |
| P0 | 2 动作坞 | 找到文件后还要右键、找菜单 | 打开、在访达 / 资源管理器中显示、复制路径、移到废纸篓 / 回收站；数字键 1–9 | 每个动作从选中到完成只按一次键；删除须确认，且可恢复；无法放进回收站的位置（如部分网络盘）要提示，不能静默永久删除 |
| P0 | 3 剪贴板管理 | 复制了新内容，旧的就没了 | 文本、图片、文件；搜索、预览、置顶、暂停记录、一键清空 | 带敏感标记的内容不入库（两端标记见 D 节）；重启后历史仍在；置顶项不受过期清理影响 |
| P0 | 9 面板钉住 | 连续处理几项时要反复唤起 | `⌘P` / `Ctrl+P` 切换 | 钉住后连续执行 5 个动作，无需再次唤起；Esc 始终可收起 |
| P0 | 11a 全键盘 | 手在键盘和鼠标间来回移动 | ↑↓ 选择、回车执行、Esc 收起、改唤起热键 | 拔掉鼠标能走完 C 节所有流程；中文输入法组字时按回车只上屏文字，不执行动作 |
| P0 | 12a 跟随系统外观 | 深色环境下白色面板刺眼 | 跟随系统，或固定浅色、深色 | 切换系统外观后立即变化，无需重启 |
| P0 | 13 安装、更新、卸载 | 没有安装包就没法给别人用 | macOS `.dmg`，Windows `setup.exe`；自动更新 | 在干净系统上装好即用；Windows 安装不要管理员权限；从上一版更新后历史和设置都在；卸载时可选择是否删除数据 |
| P1 | 4 短语填充 | 反复输入邮箱、电话、话术 | 面板内输入短码展开；变量 `{date}` `{clipboard}` `{cursor}` `{input:姓名}` | 从唤起到粘贴进原应用不超过 3 步；不能自动粘贴时退化为复制并提示 |
| P1 | 5 计算与换算 | 为一个算式打开计算器 | 四则、括号、幂、百分比；长度、重量、温度、数据量；汇率 | `0.1+0.2` 得 `0.3`；可分别复制结果和完整公式；汇率旁显示数据日期，离线时用缓存 |
| P1 | 6 命令入口 | 为一条命令切到终端 | `>` 前缀执行；常用命令存别名；可选在系统终端中打开 | 输出实时显示，可中止（连同子进程），默认 60 秒超时；退出码非 0 有明确提示 |
| P1 | 7 系统命令与自动化 | 每天重复同一串操作 | 锁屏、睡眠、清空废纸篓 / 回收站；打开网址、应用、文件；顺序执行的多步工作流；运行快捷指令（仅 macOS） | 工作流某步失败即停，指明是第几步和原因；危险命令需确认 |
| P1 | 11b 拖拽 | 要先存文件再上传 | 结果拖出到其他应用；文件、文本拖入成为当前选中对象 | 文件能从面板拖进邮件附件；拖出过程中面板不收起 |
| P1 | 10 使用图表 | 不知道哪些操作值得做成快捷方式 | 近 30 天启动次数、动作排行 | 打开统计页 < 200ms；只存计数，不存搜索词 |
| P2 | 8 翻译聚合 | 在多个翻译网站间反复粘贴 | `tr` 前缀；1–2 个自带密钥的服务并列，两端相同 | 一个来源失败或超时不影响其他来源；按回车才发送文本 |
| P2 | 12b 自定义强调色 | 个性化 | 强调色、面板宽度、字号 | 所选颜色对比度不足时，自动调整文字颜色 |
| P2 | 4b 全局短码 | 不想先唤起面板 | 在任意应用输入 `;mail` 直接展开 | 默认关闭；密码输入框内不工作 |

**翻译什么时候提前**：试用者里有三成以上每天要翻译，就把它提到 P1。在此之前，用户可以把 `https://翻译网站/?q={input:原文}` 存成一条命令，一步打开网页。

## C. 信息架构与主交互

### 主面板

```
┌──────────────────────────────────────────────────────────┐
│ 🔍 report                                             📌 │  搜索框（焦点始终在这里）
├───────────────────────────┬──────────────────────────────┤
│ ▸ Q3-report.pdf      文件 │                              │
│   report-gen         命令 │     预览区                   │
│   “report 已更新…”  剪贴板 │     PDF 首页 / 文本 / 图片    │
│   日报模板           短语 │     路径、大小、来源应用     │
├───────────────────────────┴──────────────────────────────┤
│ ⏎ 打开  ⌘2 在访达中显示  ⌘3 复制路径  ⌘4 移到废纸篓       │  动作坞（随选中项变化）
└──────────────────────────────────────────────────────────┘
```

上图是 macOS 的文字。Windows 显示 `Ctrl+2 在资源管理器中显示`、`Ctrl+4 移到回收站`，编号和位置不变。

- **搜索框决定列表，选中项决定预览区和动作坞**，数据只沿这个方向流动。
- 混合搜索的结果按固定顺序分组：计算、应用与工具、短语、文件、剪贴板、网页搜索。短码完全对上的短语排在应用前面。
- 鼠标单击就执行，和回车一样。右键列出这一项的全部动作；删除、退出应用只在这里，单独排在最后。
- 动作栏最多露出三个常用动作，其余在“更多”（`⌘K`）里，和右键是同一个菜单。原来的 `⌥数字` 仍然有效。
- 预览区不抢焦点，可以用鼠标滚动和选文字。
- 动作栏每个动作的位置固定、左对齐，上下选择时按钮不会左右跳；“更多”总在最右边。平时只写回车和“更多”的按键，按住 `⌥` 或指着时才显示其他的。
- 没有输入时一屏看全：最常用的四个应用，加六个工具（剪贴板历史、搜索文件、短语、截图、录屏、最近截图与录屏）。其余命令搜得到，但不占位置；应用全部排在后面。
- 顶部只放列表里没有的：设置和固定。进入某个列表后，左上角是返回和它的名字，右边是类型和固定。
- 没开启剪贴板记录时，首页不单列“开始记录”；进入剪贴板历史，第一项就是它。
- 右侧信息最多三项，列表里写过的不重复写。应用只写版本和上次打开，装在别处的再写位置；文件写大小和修改时间；剪贴板写来源和时间，文本加字数。
- 设置页是独立窗口，包含通用、快捷键、剪贴板、短语、文件搜索。改完立即生效；只有短语需要点保存，因为要一起检查名称、短码和内容。会删除数据的改动先说明删多少条，再确认一次。
- 面板出现在鼠标所在的屏幕，中间偏上。

### 快捷键

| 操作 | macOS | Windows |
|---|---|---|
| 唤起 / 收起 | `⌥⇧Space` | `Alt+Space` |
| 选择、执行、返回或收起 | `↑` `↓`、`⏎`、`Esc` | 相同 |
| 剪贴板历史 | `⌥⇧C` | `Alt+C`（`Ctrl+Shift+C` 在终端里是复制） |
| 截图 | `⌥⇧S` | `Alt+E` |
| 选区录屏 / 停止 | `⌥⇧R` | `Ctrl+Alt+R` |
| 执行第 1–9 行 | `⌘1`–`⌘9` | `Ctrl+1`–`Ctrl+9` |
| 执行第 1–9 个动作 | `⌥1`–`⌥9` | `Alt+1`–`Alt+9` |
| 切换高亮的动作 | `←` `→` | 相同 |
| 切换到剪贴板 / 切换类型 | `Tab` | 相同 |
| 切换到文件 | 空搜索框按空格 | 相同 |
| 执行第二个动作 | `⌘⏎` | `Ctrl+Enter` |
| 首末行循环 | 在末行按 `↓` 回到首行，按住不放则停住 | 相同 |
| 钉住面板 | `⌘P` | `Ctrl+P` |
| 设置 | `⌘,` | `Ctrl+,` |

- 热键被占用时（例如开着默认使用 `Alt+Space` 的 PowerToys Run），用户在设置里改键。macOS 不会告诉我们是否冲突：实测 HapiGo 占着 `⌥Space` 时注册仍返回成功，所以设置页要提示用户自己试。
- `Ctrl+P`、`Ctrl+R` 在 Windows 的网页控件里默认是打印和刷新，必须关掉浏览器快捷键，否则按下会弹出打印窗口或重载面板。

以上交互参照 HapiGo 的官方文档。下文流程里“⌘ + 数字”执行动作的写法，以本表的 `⌥ + 数字` 为准。

### 界面

- 颜色、图标、键帽、动作按钮、浮动工具条都定义在 `src/base.css`、`src/icons.ts` 和 `src/dock.ts`，所有窗口共用。
- 一屏只有一个重点：实心墨色的按钮就是“回车会执行什么”，红色只用于录制（包括开始前的倒数）。其余靠留白分组：主面板没有分隔线和底色块，列表底部露出半行时淡出。滚动条在鼠标移上去或滚动时才出现。
- **键帽**（0.8.0）：这是键盘工具，所以功能图标、快捷键、应用图标都做成实体按键的样子，颜色只用墨色深浅。有颜色的只剩真正的应用图标、录制的红色、链接和焦点。主按钮是实心墨色，深色外观下反过来。图标源文件在 `docs/icon/`。
- 右边的预览是一块独立面板；选中应用时，图标自己的颜色在身后晕开一层。其余内容按它是什么来画（`src/main.ts` 的 `clipBody`、`words`）：一句话放大居中，颜色给大色块和 RGB，链接突出域名，文件分行列出名字和位置，计算结果按长度定字号；只有像代码的才用等宽字体。
- 设置里的开关是墨色；填写的地方凹下去、有描边，按钮是平的，两者一眼能分开。提示条占自己的位置，不盖住内容。
- 还没框选时，鼠标指着的窗口保持原样，其余压暗，和选好之后一致：看到的就是会截到、录到的。
- 选区、标注、录制控制条是同一条浮动工具条；选区四角的取景角标是截图和录屏共用的标记，白色是选取，红色是正在录，灰色是暂停。
- 圆角由外到内递减：窗口 14，内嵌区域 12，行和按钮 9 左右。文字对比度不低于 4.5，图标不低于 3。
- 动效只用于状态变化，不超过 0.2 秒，系统开启“减少动态效果”时关闭。
- macOS 主面板用系统毛玻璃（`tauri.macos.conf.json`），Windows 用纯色背景。

### 截屏与录屏

| | macOS | Windows |
|---|---|---|
| 截图 | 先用 ScreenCaptureKit 把整块屏幕定格，再在定格的画面上选区、标注 | 模拟 `Win+Shift+S`，由系统截图工具完成 |
| 录屏 | 同一个选区页，用 ScreenCaptureKit 录；不录声音 | 打开系统截图工具的录屏 |
| 结果 | 存到“图片/Deft”，同时复制并进入剪贴板历史 | 截图进入剪贴板历史；录屏由系统工具保存 |
| 贴图 | 历史中的图片可“贴到屏幕”：拖动、滚轮缩放、双击关闭 | 相同 |

**交互规则**（所有窗口一致，以操作简单为先）：
- 回车和单击的默认动作：内容（文本、图片、短语、计算结果）粘贴到刚才的地方，东西（应用、文件、网页）打开。`⌘C` 始终是复制。没有辅助功能权限时改为复制，并说明怎么开启。
- 每个界面只露出当下用得到的操作，其余收进“更多”。快捷键只是加速，每件事都能用鼠标完成。
- 能给出合适默认值的不做成设置：录屏画质和帧率已经从设置里拿掉。
- 常用的事不超过“一个快捷键 + 一次选择 + 一次确认”，步数见下表。
- `Esc` 每按一次退一步，从不直接丢掉做好的东西：倒数回到选区，画过的标注和没存的短语先问一句，等待确认的操作先取消。
- `⏎` 执行界面上实心墨色（危险操作为红色）的那个按钮；提示里的按钮都标着按键，鼠标也能点。
- 删除优先做成能撤销，而不是先问：剪贴板记录 `⌘Z` 放回，删掉的录像 6 秒内可以放回，过后才真的移到废纸篓。不能撤销的（清空历史、放弃录制）才先问。
- 识别文字、复制、删除之后，屏幕下方出现一句话，不抢键盘，2 秒后消失；0.2 秒以上的操作显示正在进行。
- 选区盖着整块屏幕，所以键盘被别的应用拿走时立刻拿回，打开面板或设置时自动让开，再按快捷键也能收起。

**录屏为什么不用 `screencapture`**：0.6.2 及以前用它录，有三个问题。它录区域时会把整个屏幕压暗，又盖住我们的提示，看上去像死机；它是另一个进程，本应用异常退出后会一直录；它不能暂停。0.6.3 起改为在自己进程里录（`src-tauri/src/record.rs`）：

- `SCStream` 取画面，`AVAssetWriter` 写 `.mov`，macOS 14 起可用。没有用更省事的 `SCRecordingOutput`，因为它要 macOS 15，也不能暂停。
- 画面不变时系统不送新帧，所以停止和继续时要补一帧，否则成片会比实际短。
- 每 4 秒把索引写进文件，程序被强制结束时，已录的部分仍能播放。
- 录制过滤掉本应用自己的窗口，贴图除外。
- 一般用 H.264，画面超过 4096×2304 时改用 HEVC。
- 边框和选区是同一个窗口，录制时设为鼠标可穿过、不接收键盘。任何一步出错或结束，都由 `capture.rs` 的 `clear` 统一收起窗口。

**多块屏幕**：鼠标在哪块屏幕一律用 `overlay::screen` 判断，不要用 Tauri 的 `cursor_position` 加 `monitor_from_point`：macOS 上前者按主屏幕的缩放放大过，后者按没放大的算，主屏幕是 Retina 时，外接屏上多半会找不到而退回主屏幕（0.6.4 及以前的问题）。选区一次只盖一块屏幕，开始选之前跟着鼠标换。改动后跑 `PROTOOL_SELFTEST=screens`。

**新手指引**（`src/guide.ts`、`src/guide.css`）：一块立体键盘贯穿始终，按真键盘时画面里的键跟着动，讲到哪个功能就点亮它的快捷键。
- 用到才加载，面板收起时停下所有动画，不影响打字的速度。固定深色，颜色仍只有墨色和录制的红色。
- 第一步让用户真的按一次快捷键：收起再叫回来，就进入第二步。
- 最后一步问是否记录剪贴板。连按回车翻页不会顺手同意：要在这一页停留 0.9 秒后再按才算。跳过等于不开启；已经开启的不再问。
- 指引收起后，从别处按剪贴板快捷键时直接给剪贴板，指引留到下次。

**窗口用完只隐藏不销毁**：选区、控制条、标注都由普通窗口转成不抢焦点的面板，销毁时系统会抛异常，应用直接崩溃，这是 0.6.2 及以前录屏失败的原因。

**图标的中文提示**（`src/tips.ts`）：只有图标的按钮都要写 `data-tip`，指上去约 0.1 秒显示中文名称和按键。不用系统的 `title`，因为不抢焦点的窗口里不一定出来。录制控制条直接把字写在按钮上。

标注在选区原位进行（`src/region.ts`），历史里的图片在单独的窗口标注（`src/edit.ts`），两边共用 `src/board.ts`。图形用整张画面的坐标，选区只是裁剪范围，所以画完还能调整选区。完成前不存文件、不动剪贴板，打码前的原图不会留下。工具只加常用的：0.7.0 参照 HapiGo 补了圆圈、荧光笔、序号和“改为录屏”；表情、对话气泡、GIF、长截图、翻译等没有加，避免工具条变成一排难认的图标。没有做放大镜：选区边角可以再拖，方向键可以逐点微调，多一个浮层反而挡视线。

| 要做的事 | 0.6.1 的步骤 | 现在 |
|---|---|---|
| 打开应用 | 快捷键、输入、回车（鼠标要双击） | 快捷键、输入、回车或单击 |
| 粘贴历史 | 快捷键、选中、回车 | 相同 |
| 截图并复制 | 快捷键、拖选、关掉弹出的标注窗口 | 快捷键、拖选、回车 |
| 截图标注 | 快捷键、拖选、在弹出的窗口里画、回车 | 快捷键、拖选、就地画、回车 |
| 录屏 | 快捷键、拖选、回车、快捷键停止 | 相同 |
| 找回截图 | 快捷键、按两次 Tab 切到图片、选中、回车；没开剪贴板记录就只能去访达找 | 快捷键、选“最近截图与录屏”、选中 |

**完成卡片**（`src-tauri/src/card.rs`、`src/hud.ts`）：截图和录屏共用，和控制条是同一个窗口。
- 窗口从不接收键盘，点过之后打字仍进原来的应用。代价是系统不保证送来鼠标悬停，所以由后端报告鼠标位置，网页自己补上悬停效果（`src/hover.ts`）。
- **按 `Esc` 收起**：用系统的全局监听旁听，不注册热键，所以 `Esc` 照样送到用户正在用的应用（例如在编辑器里按，编辑器也会收到），卡片同时收起。只在卡片开着时监听，只判断是不是 `Esc`，不记录任何按键。系统要求有“辅助功能”权限；没有时只能点关闭，提示里也不写 `Esc`。录制控制条和“放回”不响应，免得误丢。
- **转成 GIF**（`src-tauri/src/gif.rs`）：放在录完之后，不放在录之前，这样不用先选格式，视频和 GIF 都能要。以前的录像在“最近截图与录屏”里也能转，走同一段代码；那里录像的缩略图有播放标记，GIF 写着“GIF”，因为两者同名、画面也一样。只编码每帧变化的部分，静止时延长上一帧，所以文件小。
- 录屏的卡片只复制，没有“粘贴到 X”：录完不一定要发给谁，写上应用名会让人以为两者有关联。
- 截图粘贴的去向是截图前的应用，用户切换后跟着变；鼠标已经在卡片上时先不变，免得点下去的瞬间换了。粘贴前核对剪贴板有没有被改过，改过就重新写入；目标没有回到最前面就不发按键。
- 宽 288，画面高 112，主按钮用淡底色。常见的四个动作一排，其余在“更多”里原位换出。
- 位置默认右下角，盖住正在打字的输入框时换左下、右上。
- 每种失败都配一个能解决的按钮。录像写不下去时立刻停，已录的部分能播放就留下；剩余空间不到 300 MB 时不开始录。
- 画过标注又没完成时，任何快捷键都不能直接收掉截图，只会在原处问一句。

**拖出**（`src-tauri/src/dragout.rs`）：用系统的文件拖拽，对方收到真正的文件。历史和贴图里的图片没有文件，会临时写一份到系统临时文件夹，10 分钟后或退出时删除。放下后来源自动收起。文字识别用系统能力，不联网：macOS 为 Vision，Windows 为 `Windows.Media.Ocr`。

### 模式前缀

| 输入 | 效果 |
|---|---|
| 无前缀 | 混合搜索；像算式的输入会在首行直接显示结果 |
| `v ` 或 `Tab` | 只看剪贴板 |
| 空格 | 只看文件（参照 HapiGo 和 Alfred） |
| `;` | 只看短语 |
| `>` | 执行命令（未做） |
| `tr ` | 翻译（第 3 阶段） |

### 关键流程

按键以 macOS 为例（下文的 `⌥Space` 指唤起热键，默认是 `⌥⇧Space`），Windows 按上表替换。

**1. 找文件并复制路径**：⌥Space → 输入 `季度 pdf` → 首项已选中 → ⌥3 → 面板收起，继续在原应用里输入。

**2. 粘贴旧剪贴板内容**：⌥Space → `v 地址` → ↓ 选中 → 回车 → 面板收起并粘贴到原应用。不能自动粘贴时只复制，并提示“已复制，按 ⌘V 粘贴”。

**3. 带变量的短语**：⌥Space → `welcome` → 回车 → 搜索框变成“输入姓名” → 填写后回车 → 粘贴展开后的全文。填写就用搜索框，一次一项，右侧同时显示展开后的样子。

**4. 连续处理**：⌥Space → ⌘P 钉住 → 逐项选择并执行 → Esc 收起。

**5. 失败时**：面板不收起，动作坞显示原因和下一步，例如“文件已被移走或删除”。

### 两端做不到完全一样的地方

| 行为 | macOS | Windows |
|---|---|---|
| 唤起时的焦点 | 面板接收键盘，原应用仍是活动应用 | 要接收键盘就必须成为前台窗口，原窗口会短暂失去焦点；收起时由我们还回去 |
| 自动粘贴 | 需要用户授予“辅助功能”权限 | 不需要授权，但粘贴不进以管理员身份运行的窗口，系统也不会告诉我们失败 |
| 读取剪贴板 | 系统可能弹窗询问，用户可以拒绝 | 没查到同类授权要求 |
| 自动化 | 可运行“快捷指令” | 没有快捷指令，用 PowerShell 脚本代替 |

Windows 自动粘贴前总是先把内容放进剪贴板，万一没粘上，用户还能自己按 `Ctrl+V`。

### 三条不能破坏的规则

1. 异步结果到达时，**不改变当前选中项，也不在它上方插入内容**。否则用户按下回车会打开错误的对象。
2. 数字键 1 永远等于回车的默认动作；同一类对象的动作编号固定不变，两端也相同，用户才能形成肌肉记忆。
3. 删除类动作不能成为默认动作。

## D. 技术选型

### 桌面框架：Tauri 2

| 方案 | 优点 | 对本产品的问题 | 结论 |
|---|---|---|---|
| Tauri 2 | 用系统自带的网页控件，不打包 Chromium；核心是 Rust，搜索不经过 JavaScript；自带安装包和更新工具 | 不抢焦点、粘贴、预览仍要按平台写原生代码；WKWebView 和 WebView2 表现不同；内存高于纯原生 | **采用** |
| 两端各自原生（Swift/AppKit + C#/WPF），共享 Rust 核心 | 唤起、焦点、输入法最可控，内存最低 | 界面、设置页、键盘逻辑都要写两遍、测两遍；两套界面还需要两种平台的开发经验 | 不采用，作为退路 |
| Electron | 两端渲染一致，资料最多 | 每个应用自带一套 Chromium，与“轻量常驻”冲突最大；原生能力同样要另写模块 | 不采用 |

**同类产品的参考**：Raycast 从纯原生改做 macOS 和 Windows 两端时，也选了系统网页控件加原生外壳，理由之一是两套界面意味着双倍工作。但它明确排除了 Tauri，原因是原生侧控制较少、当时还太年轻，最后自建外壳。我们仍选 Tauri，因为功能少得多，也没有人力自建外壳；它指出的控制力不足是真实风险，所以把相关行为放在第 0 步先验证。

**代价要说清楚**：Raycast 公布的隐藏状态数据里，空网页控件约 50MB，它的网页部分约 120–200MB。早先按纯原生定的“空闲 < 120MB”在这个方案下不现实，改为：

- 目标：面板隐藏时，本应用所有进程（含网页控件进程）合计 < 200MB，空闲 CPU 接近 0。
- 超过 300MB 视为不通过，先减负；减不下来就走退路。

**什么时候换方案**：F 节第 0 步有任何一项达不到，且两周内修不好，就保留 Rust 核心，把界面换成两端原生。为此，搜索、存储、计算放在独立的 Rust 库里，不引用 Tauri。

### 平台能力对照

“已核实”指在官方文档或源码中查到该接口，不代表已在本产品里跑通。

| 能力 | macOS | Windows | 核实情况 |
|---|---|---|---|
| 面板 | `NSPanel` + `nonactivatingPanel`，经 `tauri-nspanel` 插件（社区维护） | 普通窗口设为最前、不进任务栏；`WS_EX_NOACTIVATE` 只管点击时不激活，不能让面板既不抢焦点又收键盘 | 已核实接口 |
| 全局热键 | 官方插件 `tauri-plugin-global-shortcut` | 同一插件；系统接口是 `RegisterHotKey`，组合键被占用时通常返回失败 | 已核实 |
| 唤起到前台 | 不需要 | 热键触发后有权调用 `SetForegroundWindow`；系统仍可能拒绝，要检查返回值 | 已核实文档 |
| 剪贴板监听 | 每 0.4 秒比较 `changeCount` | `AddClipboardFormatListener` 收通知；微软文档写明不要轮询序列号 | 已核实 |
| 敏感标记 | `org.nspasteboard.ConcealedType`、`TransientType`、`AutoGeneratedType`（社区约定） | `ExcludeClipboardContentFromMonitorProcessing`，以及 `CanIncludeInClipboardHistory` 值为 0（系统约定） | 已核实；各密码工具是否都会打标记未核实 |
| 自动粘贴 | 收起面板后模拟 ⌘V，需要辅助功能权限 | 还回焦点后用 `SendInput` 发 Ctrl+V；受 UIPI 限制，不能发给更高权限的窗口 | 已核实 Windows 限制；两端时序未实测 |
| 应用列表 | 扫描 `/Applications`、`/System/Applications`、`~/Applications` | 枚举系统的应用文件夹（`FOLDERID_AppsFolder`），预期同时覆盖桌面程序和商店应用 | 只核实了该文件夹存在；Windows 端覆盖范围和启动商店应用的写法未核实 |
| PDF 与图片预览 | `QLThumbnailGenerator` 生成首页图 | `Windows.Data.Pdf` 渲染首页；图片直接解码 | 已核实接口；后者在普通桌面程序中的表现未实测 |
| 拖出文件 | `tauri-plugin-drag`（社区维护） | 同一插件 | 已核实说明，未实测 |
| 移到废纸篓 / 回收站 | `FileManager.trashItem` | `IFileOperation` + `FOFX_RECYCLEONDELETE` + `FOF_WANTNUKEWARNING` | 已核实。不用 `trash` 库，它已宣布停止维护 |

### 其他选型

| 事项 | 选择 | 为什么不选别的 |
|---|---|---|
| 界面 | TypeScript + Vite，主面板不引入界面框架 | 主面板只有一个输入框和一个列表；设置页变复杂后再考虑 |
| 应用、短语、剪贴板搜索 | 在 Rust 内存里线性扫描，只把前 50 条交给界面 | 三个字母以上时，零散碰巧命中的不算，否则会把真正要找的文件挤下去 |
| 文件搜索 | 自建文件名索引（`crates/core/src/files.rs`），默认只含桌面、文稿、下载，可增减；上限 10 万条，一层一层扫，离根目录近的优先。`notify` 只用来标记“有变动”，下次唤起时才重新扫描 | 两端共用一份代码，结果也在内存里。Spotlight 和 Windows Search 要写两套查询，延迟不可控。代价是首版搜不到全盘 |
| 全盘文件搜索 | 首版不做，第 2 阶段后按反馈再定 | Windows 上快速扫全盘要直接读 NTFS 主文件表，实现和权限成本都高 |
| 拼音 | Rust `pinyin` 库，入库时算好 | 界面侧转换会增加每次按键的耗时；多音字先取默认读音 |
| 网页控件休眠 | macOS 设 `backgroundThrottling: disabled`（要求 macOS 14+）；Windows 不支持该设置，靠提前渲染再显示 | 隐藏后被系统降频，会导致唤起时先看到旧内容或空白 |
| 预览 | 选中停留 80ms 后加载，切换时取消；文本只读前 64KB | 每次方向键都立即加载会拖慢列表 |
| 存储 | SQLite（`rusqlite`，WAL 模式） | JSON 文件频繁整体重写 |
| 密钥保存 | macOS：数据目录里的 `history.key`，权限 0600（`src-tauri/src/keyfile.rs`）；Windows：凭据管理器（`keyring` 库） | 使用者 2026-12-31 决定：自签名应用每次更新，钥匙串都要输一次密码。代价是钥匙放在锁旁边，以同一账号运行的程序可能读到历史，不再有系统弹窗拦着 |
| 计算 | 自写小型表达式解析器 + `rust_decimal` | 用 JavaScript `eval` 有执行任意代码的风险，浮点数也会得出 `0.30000000000000004` |
| 单位 / 汇率 | 自带换算表 / 欧洲央行每日参考汇率 | 参考汇率一天一更，不是成交价，界面必须标日期 |
| 翻译 | 用户填自己的第三方密钥，两端相同 | 内置公共密钥会泄露，也会产生不可控费用。Apple 翻译只有 macOS 有，不需要界面的调用方式还要求 macOS 26，暂不接 |
| 执行命令 | macOS `/bin/zsh -lc`，Windows 自带的 `powershell.exe -NoProfile`；参数经环境变量传入 | 把用户输入拼进命令字符串会造成命令注入 |

### 安装包与分发

| | macOS | Windows |
|---|---|---|
| 格式 | `.dmg`，拖入“应用程序” | NSIS `setup.exe`，装到当前用户目录，不要管理员权限 |
| 架构 | 通用二进制：Apple 芯片 + Intel | x64。ARM 电脑先靠系统的 x64 模拟运行（未实测），有需求再出原生包 |
| 最低系统 | macOS 14。Intel Mac 最高只能到 macOS 26，仍在范围内 | Windows 10 22H2。该系统已于 2025-10 停止支持，但 WebView2 至少更新到 2028-10；主要在 Windows 11 上测试 |
| 运行依赖 | 无 | WebView2；Windows 10 1803 以后和 Windows 11 自带，缺少时安装程序联网下载 |
| 正式签名 | Developer ID 签名 + 公证，Apple 开发者计划 99 美元 / 年 | 代码签名证书（OV 即可）。EV 已不能免除 SmartScreen 警告，不必多花钱 |
| 自动更新 | Tauri 更新插件：启动时和每天检查一次，用户确认后安装，可关闭 | 相同；安装更新时应用会自动退出 |

**没有证书时，用户会遇到什么**

- **macOS**：首次打开会被拦下。用户要到“系统设置 → 隐私与安全性”点“仍要打开”。因为没有固定的签名身份，每次更新后系统都可能重新要求授权辅助功能等权限，0.9.0 之前钥匙串也会重新询问。所以在有 Developer ID 之前，macOS 只给少数试用者，不开自动更新。
- **Windows**：会出现“Windows 已保护你的电脑”，要点“更多信息 → 仍要运行”。公司策略可能不允许继续；开启了“智能应用控制”的 Windows 11 会直接阻止，且不能只放行一个应用。即使签了名，新程序在积累足够下载量前仍可能有警告，但会显示发布者名称。
- **Windows 签名的地区限制**：微软的 Artifact Signing（每月 9.99 美元起）最省事，但公开信任证书只面向美国、加拿大、欧盟、英国、日本、新加坡等地的组织；个人开发者仅限美国和加拿大。不在范围内就要向证书机构购买 OV 证书，价格未核实。

**更新用的签名是另一回事**：Tauri 要求每个更新包都用自己生成的密钥签名，免费，且不能关闭。私钥丢失后，已安装的用户就再也收不到更新，必须离线备份。更新文件放在任意 HTTPS 静态地址即可，检查更新时不附带用户数据。

**在哪里构建**

| 产物 | 本机（Apple M2，无 Xcode） | 结论 |
|---|---|---|
| macOS 通用包 | 可以。装好 Rust 和两个 macOS 编译目标即可，只做桌面端不需要完整 Xcode；公证工具 `notarytool`、`stapler` 本机的命令行工具里已经有 | 本机或云端构建 |
| Windows `setup.exe` | 可以交叉编译，但 Tauri 标为实验性；编出来也无法在本机运行验证 | 验证版已在本机用 `mingw-w64` 编出，**未在 Windows 上运行过**；正式版建议用 Windows 电脑或 GitHub Actions 构建 |
| Windows MSI | 不可以，工具只能在 Windows 上运行 | 首版不做 |

本机已装 Rust，两个包都由 `scripts/build-installers.sh` 构建。代码尚未上传 GitHub。GitHub Actions 对公开仓库免费，私有仓库会消耗套餐额度；代码需要先放到 GitHub。不论在哪里构建，每次发布前都要在一台真实的 Windows 11 电脑上走一遍 C 节的流程，云端构建机代替不了。

### 插件机制，分两层

1. **脚本命令（第 2 阶段）**：用户自己写的脚本，头部注释声明名称、参数和适用平台，输出显示在面板。它拥有用户的全部权限，界面要如实说明。
2. **第三方插件（第 3 阶段）**：运行在独立进程的 QuickJS 引擎中，两端相同。宿主不提供文件和网络接口，插件就用不了，因此 `manifest` 里的权限声明能真正被执行，而不只是提示。

## E. 数据结构

时间均为毫秒时间戳。两端表结构相同，数据各存各的。

| | macOS | Windows |
|---|---|---|
| 数据目录 | `~/Library/Application Support/<应用标识>/` | `%LOCALAPPDATA%\<应用标识>\`，不放会随域账号漫游的 `%APPDATA%` |
| 文件权限 | 目录 0700，文件 0600 | 沿用用户目录的访问控制，其他普通用户读不到 |
| 剪贴板历史的密钥 | 数据目录里的 `history.key` | 凭据管理器 |
| 翻译密钥 | 钥匙串 | 凭据管理器 |

```sql
CREATE TABLE clip (                    -- 已实现，见 crates/core/src/history.rs
  id           INTEGER PRIMARY KEY AUTOINCREMENT,
  kind         TEXT NOT NULL,          -- text | image | file
  body         BLOB,                   -- AES-GCM 密文；图片为 NULL，内容在 images/<content_hash>
  label        TEXT,                   -- 图片尺寸
  content_hash TEXT NOT NULL UNIQUE,   -- 带密钥的 HMAC；重复复制只更新时间
  byte_size    INTEGER NOT NULL,
  source_app   TEXT,                   -- “标识\t名称”；复制时的前台应用，可能不准
  pinned       INTEGER NOT NULL DEFAULT 0,
  used_at      INTEGER NOT NULL
);
-- 另有 meta 表存密钥校验值；图片总量超过 500MB 时清理最旧的

-- 以下各表还没有用到：短语存在 snippets.json（不加密），设置和使用次数存在 settings.json
CREATE TABLE snippet (
  id         TEXT PRIMARY KEY,
  trigger    TEXT NOT NULL UNIQUE,     -- 短码，如 mail
  title      TEXT NOT NULL,
  template   TEXT NOT NULL,            -- “{input:姓名} 您好，今天是 {date:yyyy-MM-dd}”
  updated_at INTEGER NOT NULL
);

CREATE TABLE command (
  id         TEXT PRIMARY KEY,
  kind       TEXT NOT NULL,            -- shell | shortcut(仅 macOS) | system | workflow
  title      TEXT NOT NULL,
  alias      TEXT UNIQUE,
  platform   TEXT NOT NULL,            -- macos | windows | any；不匹配的命令不显示
  payload    TEXT NOT NULL,            -- JSON，结构见下
  hotkey     TEXT,
  confirm    INTEGER NOT NULL DEFAULT 0,
  timeout_ms INTEGER NOT NULL DEFAULT 60000
);

CREATE TABLE usage_daily (             -- 图表用，只有计数
  day       TEXT NOT NULL,             -- 本地日期 2026-12-29
  event     TEXT NOT NULL,             -- launch | action
  action_id TEXT NOT NULL DEFAULT '',  -- open | copy_path …；launch 时为空
  count     INTEGER NOT NULL,
  PRIMARY KEY (day, event, action_id)
);

CREATE TABLE item_rank (               -- 排序用：常用的排前面
  item_id      TEXT PRIMARY KEY,       -- 应用标识、文件路径或命令 id；不含剪贴板
  use_count    INTEGER NOT NULL,
  last_used_at INTEGER NOT NULL
);

CREATE TABLE fx_rate (
  currency TEXT PRIMARY KEY,           -- 相对 EUR
  rate     TEXT NOT NULL,              -- 十进制字符串，避免浮点误差
  as_of    TEXT NOT NULL
);
```

`command.payload` 示例（`platform` 为 `macos`；Windows 的脚本写 `$env:REPO`，也没有 `shortcut` 步骤）：

```json
{ "steps": [
  { "type": "shell", "script": "git -C \"$REPO\" pull", "env": { "REPO": "{input:仓库路径}" } },
  { "type": "shortcut", "name": "开始专注" },
  { "type": "open", "target": "https://example.com" }
] }
```

- **加密**：正文和图片用 AES-GCM 加密，可防止数据库文件单独被拷走后直接读出。Windows 的密钥由系统保管；macOS 的密钥在同一个数据目录里，整个目录被一起拷走（包括备份）就防不住。两端都防不住以同一用户身份运行的恶意程序，对外说明时不能夸大。
- **macOS 从钥匙串搬密钥**：没有 `history.key` 而有旧数据时，才读一次钥匙串；先用它打开旧记录，再写文件。写不成就继续用，下次再搬。钥匙串里的旧条目不删，换回旧版本时还要用。文件长度不对时报错，不覆盖；用户确认清空重建后才换新的。
- **密钥读不到时**：保留旧数据并提示“无法解锁历史”，让用户重试或清空。不能悄悄生成新密钥，否则旧记录永远打不开。
- **搜索**：密文无法建全文索引，因此启动时把每条剪贴板的前 10KB 解密到内存搜索。这也是默认上限取 1000 条的原因。
- **不入库的内容**：搜索词、命令输出、翻译原文。文件名索引只放内存，每次启动重建。

## F. 分阶段计划

每个阶段以“可演示成果”作为完成标准。没有给日期，因为还不知道投入人数。

### 第 0 步：技术验证，决定 Tauri 能不能用

只做一个空面板和假数据，两端各打一个安装包，在真机上测：

1. macOS：在全屏应用上唤起，能输入中文，原应用不失去活动状态。
2. Windows：连续唤起 100 次都能直接输入；收起后光标回到原来的输入框，并能粘贴成功。
3. 两端：热键到可输入 P95 < 100ms，5 万条数据下按键到上屏 P95 < 50ms；隐藏半小时后再唤起，不闪白、不显示旧内容。
4. 两端：隐藏时所有进程合计内存低于 300MB。
5. 两端：中文输入法组字时按回车不会触发动作。

全部通过才进入第 1 阶段，否则按 D 节的退路处理。

**当前结果**（2026-12-29，Apple M2，macOS 27.0.1，验证版 0.1.0，8 轮自测，每轮 20 次唤起、40 次输入，5 万条假数据）：

| 项目 | 目标 | macOS | Windows |
|---|---|---|---|
| 唤起到可输入，各轮 P95 | < 100ms | 48–76ms，单次最大 139ms | 未测 |
| 按键到上屏，各轮 P95 | < 50ms | 17–48ms | 未测 |
| 唤起时原应用失去活动状态 | 0 | 0 / 160 | 不适用 |
| 隐藏时全部进程内存 | < 300MB | 约 200MB（RSS 合计） | 未测 |
| 真实按键唤起、全屏应用上唤起 | 可用 | 未测 | 未测 |
| 中文输入法组字时回车 | 不触发动作 | 未测 | 未测 |
| 自动粘贴、剪贴板系统授权 | 可用 | 未测 | 未测 |
| 隐藏半小时后唤起 | 不闪白 | 未测 | 未测 |

自测由程序触发唤起和输入，不经过真实键盘。加入热键计数之前的几轮中有两轮出现超时，数据显示期间有额外的唤起，推测是有人按了热键，未能直接证实；之后 8 轮没有再出现。

**0.6.0 复测**（2026-12-29，同一台机器，与 0.5.0 交替各跑 3 轮，负载 5–11）：

| 指标 | 0.5.0 | 0.6.0 |
|---|---|---|
| 唤起到可输入 P50 / P95 | 25–28 / 53–80 ms | 24–28 / 46–55 ms |
| 按键到上屏 P50 / P95 | 16–17 / 18–29 ms | 16–17 / 18–19 ms |

机器负载超过 40 时两版都会慢到几百毫秒，所以比较版本时要交替测。查询“哪些应用在运行”每次约 30ms，必须放在面板显示之后（`apps::refresh_running`）。

### 当前进度（0.6.1）

| 功能 | macOS | Windows |
|---|---|---|
| 应用搜索、动作、剪贴板、钉住、键盘操作、外观 | 完成 | 已编译，未运行 |
| 文件搜索（文件名、预览、打开、定位、复制路径、复制文件） | 完成；没有“移到废纸篓” | 已编译，未运行 |
| 短语、计算、单位换算 | 完成；没有汇率和 `{cursor}` | 已编译，未运行 |
| 截图标注、文字识别、录屏、贴图 | 完成 | 截图录屏交给系统工具 |
| 新手指引、设置页、登录时自动启动 | 完成 | 已编译，未运行 |
| 应用图标、文件缩略图 | 完成 | 已写，未运行 |
| 自动更新、命令与工作流、拖拽、统计、翻译 | 未做 | 未做 |

**0.6.0 参照了谁**：HapiGo（结果分组、空格搜文件、常驻动作栏、找不到时转网页搜索、忽略密码应用）、Raycast（`⌘⏎` 第二动作、短语占位符与填写项、改保留时长）、Alfred（空格搜文件、`⌃N` / `⌃P`）。

### 第 1 阶段：MVP（全部 P0）

两端同步推进，每完成一项都在两个系统上验收，不留到最后再适配 Windows。顺序按风险从高到低：

1. 热键、面板、焦点归还、自动粘贴。
2. 剪贴板监听、macOS 隐私授权流程（见 G 节第 1 项）、入库、加密、置顶。
3. 应用搜索、文件名索引、动作坞。
4. 预览、外观、设置页、首次启动引导。
5. 安装包、自动更新，从上一版升级测试。

**可演示**：在一台 Mac 和一台 Windows 电脑上分别用安装包装好，全程不碰鼠标，完成“搜文件 → 复制路径 → 找回一小时前复制的内容 → 粘贴”。同时展示两端各自测出的 P95 延迟。

### 第 2 阶段：增强（全部 P1）

顺序：短语 → 计算换算 → 命令 → 工作流 → 拖拽 → 统计。快捷指令只在 macOS 做，排在命令之后。

**可演示**：输入一个别名，依次拉取代码、打开项目、打开看板网页；再用一个短码生成带姓名和日期的邮件正文。

**进入第 3 阶段的条件**：试用者在第二周仍平均每天唤起 10 次以上，两端分开统计，由试用者自愿提供。达不到就先改进核心流程，不扩展生态。

### 第 3 阶段：生态对接（P2 与插件）

顺序：翻译聚合 → 自定义强调色 → QuickJS 插件与权限 → 全局短码。Windows ARM64 原生包和全盘文件搜索按用户反馈决定。

**可演示**：安装一个只声明了访问 `api.example.com` 的插件；它尝试读取本地文件或访问其他域名时被拒绝，用户能看到拒绝记录。

## G. 主要风险与规避

| 风险 | 具体表现 | 规避 |
|---|---|---|
| **1. macOS 剪贴板授权**（最高） | Apple 文档写明，通用剪贴板的默认行为是在程序读取时询问用户。后台监听可能触发弹窗，或被拒绝后什么也记不到 | 读取前检查 `accessBehavior`（macOS 15.4+）；引导用户在系统设置中选“允许”；被拒绝时在面板显示状态，不能静默失效。用签名后的安装包在各系统版本实测 |
| **2. Windows 焦点**（最高） | 唤起后打不进字，或收起后焦点没回到原窗口，内容粘错地方 | 记住唤起前的窗口；粘贴前确认它确实回到前台，否则只复制并提示；列为第 0 步的必过项 |
| 3. 依赖社区插件 | `tauri-nspanel`、`tauri-plugin-drag` 都不是 Tauri 官方维护，可能停更 | 锁定版本；只在一个文件里调用；面板所需的原生代码量不大，必要时自己接管 |
| 4. 网页控件差异 | 两端快捷键、输入法、渲染不同；隐藏后被降频 | 关闭浏览器快捷键；组字判断同时看 `isComposing` 和 `keyCode 229`；每次发版两端都跑一遍 C 节流程 |
| 5. 性能退化 | 数据变多或预览大文件时卡顿 | 界面线程不做磁盘和网络操作；丢弃过期的查询结果；用 5 万条数据做性能测试，P95 超过 50ms 则构建失败 |
| 6. 常驻资源 | 内存、耗电引起反感 | 指标见 D 节；设置窗口用完即销毁；图片只在内存中保留缩略图 |
| 7. 密码被记录 | 并非所有密码工具都会标记敏感内容 | 三层防护：识别两端的敏感标记、应用排除名单、一键暂停。读不到标记时按敏感处理。首次启动明确告知仍可能漏网 |
| 8. 剪贴板内容攻击面板 | 复制到的网页代码若被当成页面渲染，可能调用本机能力 | 一律按纯文本显示；内容安全策略禁止外部脚本；界面只能调用列入清单的命令 |
| 9. 权限过多吓退用户 | 一启动就要辅助功能、文件访问 | 首次只处理剪贴板；文件搜索由用户点“启用”后才扫描；自动粘贴用到时再申请，拒绝后有可用的退化方案 |
| 10. 误操作 | 误删文件，误执行危险命令 | 删除只进废纸篓 / 回收站；危险命令二次确认，核心层也要检查，不只靠界面；异步结果不挤动选中项 |
| 11. 安装被系统拦截 | 没有证书或下载量少，用户以为是病毒 | 已决定不买证书；安装说明放上实际会看到的提示和操作步骤；不建议用户关闭系统防护 |
| 12. 更新出错 | 更新私钥丢失或泄露；新版起不来 | 私钥离线备份两份，不进代码仓库；先发给试用者再公开；保留上一版安装包 |
| 13. 数据外发 | 翻译文本含敏感信息 | 默认不联网发送任何用户内容；联网的只有检查更新、汇率和用户主动触发的翻译；翻译按回车才发送，并列出接收方 |
| 14. 插件越权 | 插件窃取剪贴板 | 独立进程、只暴露已授权接口、按域名限制网络；剪贴板读取单独授权 |
| 15. 系统自带功能追赶 | 聚焦搜索、PowerToys 继续增强 | 把投入集中在 A 节的三处差异，不与它们比“能搜到什么” |

**首次启动的隐私告知文案**：

> 剪贴板历史只加密保存在这台电脑上，不会上传。密码管理器标记为敏感的内容不会记录，但并非所有应用都会做标记。你可以随时暂停记录、排除某个应用，或清空全部历史。
>
> [开始记录]　[暂不开启]

## H. 骨架代码与现有原型

### 验证情况

**验证版（Tauri 2）**：代码在 `crates/core/`、`src-tauri/`、`src/`，两端都已编译成安装包，安装和使用见根目录 `README.md`。

- 单元测试 55 项（`cargo test --workspace`）；真实剪贴板、录屏、贴图另有自动化自测（`PROTOOL_SELFTEST`，见 README）。
- 搜索 5 万条 P95 约 1.4ms（只含匹配与排序）。
- 运行结果见 F 节第 0 步。
- 0.2.0 含应用搜索、加密剪贴板历史、预览、动作坞、钉住、自动粘贴、截屏录屏、贴图。Windows 应用列表目前读开始菜单快捷方式，不含部分商店应用。

**旧原型（Swift）**：下面的结果只属于 `prototype/`，不能当作新方案的成绩。环境为 Apple M2，macOS 27.0.1，Swift 6.0.3。

| 项目 | 结果 |
|---|---|
| 自检 16 项（匹配、拼音、剪贴板过滤、动作、热键注册） | 全部通过，2026-12-29 复跑确认 |
| 搜索 1 万 / 5 万 / 20 万条，P95 | 约 1.3 / 8 / 28 ms（复跑结果，只含匹配与排序，不含上屏） |
| 常驻内存（空闲，未唤起过面板） | 约 73MB（沿用此前记录，未复测） |
| 未验证 | 实际按键唤起、焦点保持、中文输入法、真实剪贴板的授权弹窗、废纸篓动作 |

**原型的去留**：建议保留到第 1 阶段结束，不删、不再加功能，也不打包给用户。它有三个用处：把 16 项自检改写成 Rust 测试；作为 macOS 唤起速度和内存的对照；万一走退路，可作为原生界面的起点。第 1 阶段验收后归档即可。

### 工程结构

```
crates/core/              搜索、存储、加密、计算；不引用 Tauri，可单独测试
src-tauri/src/lib.rs      启动、注册热键、供界面调用的命令
src-tauri/src/panel.rs    面板显示与焦点，两端各一份实现
src-tauri/src/actions.rs  动作坞
src-tauri/src/clipboard.rs 剪贴板监听
src-tauri/src/files.rs    文件索引何时扫描、监听变化
src-tauri/src/settings.rs 设置页的读写、短语管理、首次引导
src-tauri/src/web.rs      打开网址与网页搜索
src/                      主面板与设置页
```

| 想看 | 位置 |
|---|---|
| 全局热键：默认值、修改、注册 | `src-tauri/src/hotkeys.rs` 的 `KEYS`、`set` |
| 模糊匹配与拼音 | `crates/core/src/search.rs` 的 `query` |
| 混合搜索的先后顺序 | `src-tauri/src/store.rs` 的 `search_all` |
| 动作与编号 | `src-tauri/src/actions.rs` 开头的常量 |
| 哪些剪贴板内容不记录 | `src-tauri/src/clipboard.rs` 的 `should_skip`、`always_excluded` |

## 参考资料

均于 2026-12-29 查阅。

**框架与同类产品**

- [Raycast 新版技术说明](https://www.raycast.com/blog/a-technical-deep-dive-into-the-new-raycast)：方案比较、网页控件降频、内存数据
- Tauri：[环境要求](https://v2.tauri.app/start/prerequisites/)、[窗口配置](https://v2.tauri.app/reference/config/)、[全局快捷键插件](https://v2.tauri.app/plugin/global-shortcut/)、[更新插件](https://v2.tauri.app/plugin/updater/)
- [tauri-nspanel](https://github.com/ahkohd/tauri-nspanel)、[tauri-plugin-drag](https://github.com/crabnebula-dev/drag-rs)、[clipboard-rs](https://github.com/ChurchTao/clipboard-rs)、[keyring](https://github.com/open-source-cooperative/keyring-rs)
- [WebKit 输入法事件顺序问题](https://bugs.webkit.org/show_bug.cgi?id=165004)：2026 年已修复，旧系统仍需兼容

**安装包与签名**

- Tauri：[Windows 安装包](https://v2.tauri.app/distribute/windows-installer/)、[macOS 签名](https://v2.tauri.app/distribute/sign/macos/)、[Windows 签名](https://v2.tauri.app/distribute/sign/windows/)
- Apple：[开发者计划](https://developer.apple.com/programs/whats-included/)、[打开未验证的应用](https://support.apple.com/en-us/102445)、[签名身份与授权的关系](https://developer.apple.com/documentation/technotes/tn3127-inside-code-signing-requirements)
- 微软：[SmartScreen 信誉](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation)、[智能应用控制](https://learn.microsoft.com/en-us/windows/apps/develop/smart-app-control/overview)、[Artifact Signing 地区限制](https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart)
- [GitHub 托管构建机](https://docs.github.com/en/actions/reference/runners/github-hosted-runners)
- 系统支持：[Windows 10 生命周期](https://learn.microsoft.com/en-us/lifecycle/products/windows-10-home-and-pro)、[Edge 与 WebView2 支持期限](https://learn.microsoft.com/en-us/deployedge/microsoft-edge-support-lifecycle)、[macOS 27 不再支持 Intel](https://www.engadget.com/2189939/reminder-macos-27-won-t-work-on-intel-macs/)

**macOS 接口**

- [nonactivatingPanel](https://developer.apple.com/documentation/appkit/nswindow/stylemask-swift.struct/nonactivatingpanel)、[NSPasteboard.AccessBehavior](https://developer.apple.com/documentation/appkit/nspasteboard/accessbehavior-swift.enum)、[QLThumbnailGenerator](https://developer.apple.com/documentation/quicklookthumbnailing/qlthumbnailgenerator)
- [剪贴板敏感标记约定](https://nspasteboard.org/)
- [TranslationSession](https://developer.apple.com/documentation/translation/translationsession)
- [macOS 26 聚焦搜索的剪贴板与动作](https://9to5mac.com/2025/06/10/macos-26-spotlight-gets-actions-clipboard-manager-custom-shortcuts/)

**Windows 接口**

- [RegisterHotKey](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey)、[热键与前台激活](https://devblogs.microsoft.com/oldnewthing/20090226-00/?p=19013)、[SetForegroundWindow](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setforegroundwindow)、[扩展窗口样式](https://learn.microsoft.com/en-us/windows/win32/winmsg/extended-window-styles)
- [剪贴板格式与敏感标记](https://learn.microsoft.com/en-us/windows/win32/dataxchg/clipboard-formats)、[AddClipboardFormatListener](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-addclipboardformatlistener)、[不要轮询序列号](https://learn.microsoft.com/en-us/windows/win32/dataxchg/using-the-clipboard)
- [SendInput](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput)、[IFileOperation 标志](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-ifileoperation-setoperationflags)、[PDF 渲染](https://learn.microsoft.com/en-us/uwp/api/windows.data.pdf.pdfpage.rendertostreamasync)
- [WebView2 浏览器快捷键开关](https://learn.microsoft.com/en-us/dotnet/api/microsoft.web.webview2.core.corewebview2settings.arebrowseracceleratorkeysenabled)
- [PowerToys Run](https://learn.microsoft.com/en-us/windows/powertoys/run)：默认热键也是 `Alt+Space`

**产品参考**

- HapiGo 官方文档：[热键](https://docs-cn.hapigo.com/baisc/hotkey.md)、[界面](https://docs-cn.hapigo.com/baisc/ui.md)、[剪贴板](https://docs-cn.hapigo.com/clipboard/clipboard.md)、[截图](https://docs-cn.hapigo.com/extention/screenshot.md)
- [Windows 截图工具的调用方式](https://learn.microsoft.com/en-us/windows/apps/develop/launch/launch-snipping-tool)
- HapiGo：[文档搜索](https://docs-cn.hapigo.com/baisc/searchdocs.md)、[短语](https://docs-cn.hapigo.com/clipboard/snippet.md)、[计算](https://docs-cn.hapigo.com/extention/calculation.md)、[网页直达](https://docs-cn.hapigo.com/extention/directlink.md)
- Raycast 手册：[剪贴板历史](https://manual.raycast.com/clipboard-history)、[动态占位符](https://manual.raycast.com/dynamic-placeholders)；Alfred：[文件搜索](https://www.alfredapp.com/help/features/file-search/)
- [HapiGo 介绍（少数派）](https://sspai.com/post/75346)：资料较早，未核对其当前版本功能
