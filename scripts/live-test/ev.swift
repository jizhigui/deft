import AppKit
import ApplicationServices
// 常驻驱动：逐行读命令，逐行回复 JSON。所有输入事件都从会话层发出，不影响系统统计的“真实键鼠空闲时间”
setvbuf(stdout, nil, _IOLBF, 0)
signal(SIGINT, SIG_IGN); signal(SIGTERM, SIG_IGN) // 做完手上的动作再退（输入关闭时结束），免得留下按住的鼠标
func reply(_ o: Any) { print(String(data: try! JSONSerialization.data(withJSONObject: ["r": o]), encoding: .utf8)!) }
func idle() -> Double {
  var it: io_iterator_t = 0; IOServiceGetMatchingServices(kIOMainPortDefault, IOServiceMatching("IOHIDSystem"), &it)
  let e = IOIteratorNext(it); defer { IOObjectRelease(e); IOObjectRelease(it) }
  let v = IORegistryEntryCreateCFProperty(e, "HIDIdleTime" as CFString, kCFAllocatorDefault, 0)?.takeRetainedValue() as? NSNumber
  return (v?.doubleValue ?? 0) / 1e9
}
func wins(_ pid: Int32?) -> [[String: Any]] {
  (CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]).filter { pid == nil || $0[kCGWindowOwnerPID as String] as? Int32 == pid }.map { w in
    let b = w[kCGWindowBounds as String] as! [String: Double]
    return ["id": w[kCGWindowNumber as String]!, "pid": w[kCGWindowOwnerPID as String]!, "app": w[kCGWindowOwnerName as String] ?? "", "layer": w[kCGWindowLayer as String]!, "x": b["X"]!, "y": b["Y"]!, "w": b["Width"]!, "h": b["Height"]!, "alpha": w[kCGWindowAlpha as String] ?? 1] }
}
func attr(_ e: AXUIElement, _ n: String) -> CFTypeRef? { var v: CFTypeRef?; return AXUIElementCopyAttributeValue(e, n as CFString, &v) == .success ? v : nil }
func rect(_ e: AXUIElement) -> CGRect {
  var p = CGPoint.zero, s = CGSize.zero
  if let v = attr(e, "AXPosition") { AXValueGetValue(v as! AXValue, .cgPoint, &p) }
  if let v = attr(e, "AXSize") { AXValueGetValue(v as! AXValue, .cgSize, &s) }
  return CGRect(origin: p, size: s)
}
func dump(_ e: AXUIElement, _ out: inout [[String: Any]], _ d: Int) {
  if out.count > 900 || d > 40 { return }
  let role = attr(e, "AXRole") as? String ?? ""
  var o: [String: Any] = ["role": role]
  for (k, n) in [("t", "AXTitle"), ("v", "AXValue"), ("d", "AXDescription")] { if let s = attr(e, n) { let t = (s as? String) ?? (s as? NSNumber)?.stringValue ?? ""; if !t.isEmpty { o[k] = t } } }
  if let b = attr(e, "AXSelected") as? Bool, b { o["sel"] = true }
  if o.count > 1 || role == "AXButton" || role == "AXWindow" { let r = rect(e); o["x"] = r.minX; o["y"] = r.minY; o["w"] = r.width; o["h"] = r.height; out.append(o) }
  for c in attr(e, "AXChildren") as? [AXUIElement] ?? [] { dump(c, &out, d + 1) }
}
var saved: [[(NSPasteboard.PasteboardType, Data)]] = []
let src = CGEventSource(stateID: .combinedSessionState)
func post(_ e: CGEvent?) { e?.post(tap: .cghidEventTap); usleep(12000) }
func mouse(_ t: CGEventType, _ p: CGPoint, _ n: Int64 = 1, _ b: CGMouseButton = .left) { let e = CGEvent(mouseEventSource: src, mouseType: t, mouseCursorPosition: p, mouseButton: b); e?.setIntegerValueField(.mouseEventClickState, value: n); post(e) }
while let line = readLine() {
  let a = line.components(separatedBy: "\t"); func n(_ i: Int) -> Double { Double(a[i])! }
  switch a[0] {
  case "idle": reply(idle())
  case "wins": reply(wins(a.count > 1 ? Int32(a[1]) : nil))
  case "top": // 某一点最上层的窗口（忽略光标等系统装饰）
    let p = CGPoint(x: n(1), y: n(2)); reply(wins(nil).first { ($0["app"] as! String) != "Window Server" && CGRect(x: $0["x"] as! Double, y: $0["y"] as! Double, width: $0["w"] as! Double, height: $0["h"] as! Double).contains(p) } ?? [:])
  case "focus": // 哪个进程的哪个窗口在接收键盘
    let sys = AXUIElementCreateSystemWide(); var pid: pid_t = 0
    var o: [String: Any] = ["front": NSWorkspace.shared.frontmostApplication?.processIdentifier ?? 0, "frontName": NSWorkspace.shared.frontmostApplication?.localizedName ?? ""]
    if let e = attr(sys, "AXFocusedUIElement") { let x = e as! AXUIElement; AXUIElementGetPid(x, &pid); o["pid"] = pid; o["role"] = attr(x, "AXRole") as? String ?? "" }
    if a.count > 1, let w = attr(AXUIElementCreateApplication(Int32(a[1])!), "AXFocusedWindow") { let r = rect(w as! AXUIElement); o["key"] = [r.minX, r.minY, r.width, r.height]; o["keyMain"] = attr(w as! AXUIElement, "AXFocused") as? Bool ?? false }
    reply(o)
  case "ax": let app = AXUIElementCreateApplication(Int32(a[1])!); AXUIElementSetAttributeValue(app, "AXManualAccessibility" as CFString, kCFBooleanTrue); var out: [[String: Any]] = []; for w in attr(app, "AXWindows") as? [AXUIElement] ?? [] { dump(w, &out, 0) }; reply(out)
  case "menu": var out: [[String: Any]] = []; if let m = attr(AXUIElementCreateApplication(Int32(a[1])!), "AXExtrasMenuBar") { dump(m as! AXUIElement, &out, 0) }; reply(out)
  case "press": // 按菜单栏图标或菜单项：press pid 文字
    var hit: AXUIElement?; func find(_ e: AXUIElement) { if hit != nil { return }; if (attr(e, "AXRole") as? String) == a[2], a[3].isEmpty || (attr(e, "AXTitle") as? String ?? "").contains(a[3]) { hit = e; return }; for c in attr(e, "AXChildren") as? [AXUIElement] ?? [] { find(c) } }
    if let m = attr(AXUIElementCreateApplication(Int32(a[1])!), "AXExtrasMenuBar") { find(m as! AXUIElement) }
    if let h = hit { AXUIElementSetMessagingTimeout(h, 0.5); reply(AXUIElementPerformAction(h, "AXPress" as CFString).rawValue) } else { reply("没找到") }
  case "key": var f: CGEventFlags = []; for c in a[2] { f.insert(c == "o" ? .maskAlternate : c == "s" ? .maskShift : c == "t" ? .maskControl : .maskCommand) }
    for d in [true, false] { let e = CGEvent(keyboardEventSource: src, virtualKey: CGKeyCode(a[1])!, keyDown: d); e?.flags = f; post(e) }; reply(1)
  case "flags": let e = CGEvent(keyboardEventSource: src, virtualKey: 55, keyDown: a[1] == "1"); e?.type = .flagsChanged; e?.flags = a[1] == "1" ? .maskCommand : []; post(e); reply(1)
  case "type": for ch in a[1] { let u = Array(String(ch).utf16); for d in [true, false] { let e = CGEvent(keyboardEventSource: src, virtualKey: 0, keyDown: d); e?.flags = []; e?.keyboardSetUnicodeString(stringLength: u.count, unicodeString: u); post(e) } }; reply(1)
  case "move": mouse(.mouseMoved, CGPoint(x: n(1), y: n(2))); reply(1)
  case "click": let p = CGPoint(x: n(1), y: n(2)), c = a.count > 3 ? Int64(a[3])! : 1; mouse(.mouseMoved, p); for i in 1...c { mouse(.leftMouseDown, p, i); usleep(30000); mouse(.leftMouseUp, p, i) }; reply(1)
  case "rclick": let p = CGPoint(x: n(1), y: n(2)); mouse(.mouseMoved, p); mouse(.rightMouseDown, p, 1, .right); usleep(30000); mouse(.rightMouseUp, p, 1, .right); reply(1)
  case "drag": let p = CGPoint(x: n(1), y: n(2)), q = CGPoint(x: n(3), y: n(4)); mouse(.mouseMoved, p); usleep(40000); mouse(.leftMouseDown, p); for i in 1...12 { let t = Double(i) / 12; mouse(.leftMouseDragged, CGPoint(x: p.x + (q.x - p.x) * t, y: p.y + (q.y - p.y) * t)) }; usleep(40000); mouse(.leftMouseUp, q); reply(1)
  // 拖文件：要等系统的拖拽开始，所以走得慢
  case "haul": let p = CGPoint(x: n(1), y: n(2)), q = CGPoint(x: n(3), y: n(4)); mouse(.mouseMoved, p); usleep(80000); mouse(.leftMouseDown, p); usleep(80000); for i in 1...40 { let t = Double(i) / 40; mouse(.leftMouseDragged, CGPoint(x: p.x + (q.x - p.x) * t, y: p.y + (q.y - p.y) * t)); usleep(i == 8 ? 500000 : 25000) }; usleep(300000); mouse(.leftMouseUp, q); reply(1)
  case "up": if CGEventSource.buttonState(.combinedSessionState, button: .left) && idle() > 1 { mouse(.leftMouseUp, CGEvent(source: nil)!.location) }; reply(1)
  case "wheel": post(CGEvent(scrollWheelEvent2Source: src, units: .pixel, wheelCount: 1, wheel1: Int32(a[1])!, wheel2: 0, wheel3: 0)); reply(1)
  case "cursor": let p = CGEvent(source: nil)!.location; reply([p.x, p.y])
  case "clip": let pb = NSPasteboard.general; reply(["text": pb.string(forType: .string) ?? "", "types": (pb.types ?? []).map { $0.rawValue }, "count": pb.changeCount, "files": (pb.readObjects(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) as? [URL] ?? []).map { $0.path }])
  case "save": let pb = NSPasteboard.general; saved = (pb.pasteboardItems ?? []).map { i in i.types.compactMap { t in i.data(forType: t).map { (t, $0) } } }; reply(saved.count)
  case "restore": let pb = NSPasteboard.general; pb.clearContents(); if !saved.isEmpty { pb.writeObjects(saved.map { s in let i = NSPasteboardItem(); s.forEach { i.setData($0.1, forType: $0.0) }; return i }) }; reply(pb.pasteboardItems?.count ?? 0)
  case "put": let pb = NSPasteboard.general; pb.clearContents()
    if a[1] == "text" { pb.setString(a[2], forType: .string) } else if a[1] == "files" { pb.writeObjects(a[2...].map { URL(fileURLWithPath: $0) as NSURL }) } else if a[1] == "image" { pb.setData(try! Data(contentsOf: URL(fileURLWithPath: a[2])), forType: .png) } else if a[1] == "secret" { pb.setString(a[2], forType: .string); pb.setString("", forType: .init("org.nspasteboard.ConcealedType")) }; reply(1)
  case "activate": reply(NSRunningApplication(processIdentifier: Int32(a[1])!)?.activate() ?? false)
  default: reply("未知命令")
  }
}
