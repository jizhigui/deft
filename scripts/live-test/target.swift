import AppKit
let app = NSApplication.shared; app.setActivationPolicy(.regular)
let w = NSWindow(contentRect: NSRect(x: 60, y: 60, width: 420, height: 260), styleMask: [.titled], backing: .buffered, defer: false)
// 第二个参数“x,y,宽,高”：铺一块不接收键盘的舞台盖住桌面，录到的只有它，不会录到使用者的东西
if CommandLine.arguments.count > 2 {
  let n = CommandLine.arguments[2].split(separator: ",").map { Double($0)! }, top = NSScreen.screens[0].frame.height; app.setActivationPolicy(.accessory)
  let s = NSWindow(contentRect: NSRect(x: n[0], y: top - n[1] - n[3], width: n[2], height: n[3]), styleMask: [.borderless], backing: .buffered, defer: false)
  s.level = .init(2); s.backgroundColor = NSColor(calibratedRed: 0.86, green: 0.91, blue: 0.96, alpha: 1); s.setFrame(NSRect(x: n[0], y: top - n[1] - n[3], width: n[2], height: n[3]), display: true)
  let t = NSTextField(labelWithString: ""); t.font = .monospacedDigitSystemFont(ofSize: 44, weight: .medium); t.frame = NSRect(x: 0, y: n[3] - 480, width: 900, height: 120); t.frame.origin.x = 330; s.contentView!.addSubview(t); s.orderFrontRegardless()
  let from = Date(); Timer.scheduledTimer(withTimeInterval: 0.05, repeats: true) { _ in t.stringValue = String(format: "ProTool 测试 %.1f", Date().timeIntervalSince(from)) }
  app.run()
}
w.title = "ProTool 测试目标"; w.level = .floating
// 旁边有 .count 文件时只数粘贴了几次，不把使用者剪贴板里的内容贴进来
var pastes = 0
class Pad: NSTextView { override func paste(_ sender: Any?) { pastes += 1; if !FileManager.default.fileExists(atPath: CommandLine.arguments[1] + ".count") { super.paste(sender) } } }
let v = Pad(frame: w.contentView!.bounds); v.isRichText = true; v.importsGraphics = true; v.font = .systemFont(ofSize: 26); v.autoresizingMask = [.width, .height]
w.contentView!.addSubview(v); w.makeFirstResponder(v); w.makeKeyAndOrderFront(nil)
let m = NSMenu(), e = NSMenuItem(), sub = NSMenu(title: "Edit"); e.submenu = sub
for (t, s, k) in [("Paste", #selector(NSText.paste(_:)), "v"), ("All", #selector(NSText.selectAll(_:)), "a")] { sub.addItem(withTitle: t, action: s, keyEquivalent: k) }
m.addItem(NSMenuItem()); m.addItem(e); app.mainMenu = m
Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { _ in // 把内容写到文件，供测试脚本核对
  var att = 0, names: [String] = []; v.textStorage!.enumerateAttribute(.attachment, in: NSRange(location: 0, length: v.textStorage!.length)) { a, _, _ in if let a = a as? NSTextAttachment { att += 1; names.append(a.fileWrapper?.preferredFilename ?? "?") } }
  try? JSONSerialization.data(withJSONObject: ["text": v.string, "att": att, "names": names, "pastes": pastes, "key": w.isKeyWindow, "active": app.isActive]).write(to: URL(fileURLWithPath: CommandLine.arguments[1]))
  if let s = try? String(contentsOfFile: CommandLine.arguments[1] + ".set", encoding: .utf8) { v.string = s; try? FileManager.default.removeItem(atPath: CommandLine.arguments[1] + ".set") }
}
app.run()
