import AppKit
import Carbon.HIToolbox
import LauncherCore
var failures = 0
func check(_ n: String, _ ok: Bool) { print(ok ? "PASS" : "FAIL", n); if !ok { failures += 1 } }
func it(_ s: String) -> Item { Item(id: s, kind: .app, title: s) }
let idx = SearchIndex(["Visual Studio Code","Safari","微信","System Settings","备忘录","Slack"].map(it))
check("vsc", idx.query("vsc").first?.title == "Visual Studio Code")
check("wx", idx.query("wx").first?.title == "微信")
check("weixin", idx.query("weixin").first?.title == "微信")
check("bwl", idx.query("bwl").first?.title == "备忘录")
check("sett", idx.query("sett").first?.title == "System Settings")
check("none", idx.query("zzz").isEmpty)
// 单词开头优先不能导致漏匹配
check("fallback", SearchIndex([it("ab ba")]).query("abba").count == 1 && SearchIndex([it("xay a")]).query("ay").count == 1)
// usage
let u = SearchIndex([it("Safari"), it("Safe")]); u.usage["Safe"] = 10
check("usage", u.query("saf").first?.title == "Safe")
// clipboard with private pasteboard
let pb = NSPasteboard(name: .init("corecheck.\(UUID())")); var got: [String] = []
let m = ClipboardMonitor(pasteboard: pb) { got.append($0.text) }
pb.clearContents(); pb.setString("hello", forType: .string); m.poll(); m.poll()
check("clip once", got == ["hello"])
pb.clearContents(); pb.setString("secret", forType: .string); pb.setString("", forType: .init("org.nspasteboard.ConcealedType")); m.poll()
check("concealed skipped", got == ["hello"])
m.write("self"); m.poll(); check("self write skipped", got == ["hello"])
m.paused = true; pb.clearContents(); pb.setString("p", forType: .string); m.poll(); m.paused = false; m.poll()
check("paused", got == ["hello"]); pb.releaseGlobally()
// action
var copied = ""; let r = ActionRegistry { copied = $0 }
let f = Item(id: "f", kind: .file, title: "f", url: URL(fileURLWithPath: "/tmp/x y"))
try r.actions(for: f)[2].run(f); check("copy path", copied == "/tmp/x y")
check("file delete destructive", r.actions(for: f).last!.destructive)
let missing = Item(id: "m", kind: .app, title: "m", url: nil)
do { try r.actions(for: missing)[0].run(missing); check("open fail throws", false) } catch { check("open fail throws", true) }
_ = NSApplication.shared
check("hotkey registers", HotKey(keyCode: kVK_F19, modifiers: optionKey | cmdKey | controlKey) {} != nil)
// perf
let words = ["report","Design","budget","index","Main","controller","invoice","photo","readme","draft"]
for n in [10_000, 50_000, 200_000] {
    var g = SystemRandomNumberGenerator()
    let items = (0..<n).map { i in it("\(words.randomElement(using:&g)!)-\(words.randomElement(using:&g)!)_\(i).txt") }
    let big = SearchIndex(items); var ts: [Double] = []
    for q in ["r","re","des","dsgn","invoice","mainctrl","bud12","zzz"] { for _ in 0..<10 {
        let s = DispatchTime.now().uptimeNanoseconds; _ = big.query(q)
        ts.append(Double(DispatchTime.now().uptimeNanoseconds - s)/1e6) } }
    ts.sort(); print("perf n=\(n) p50=\(ts[ts.count/2]) p95=\(ts[ts.count*95/100]) max=\(ts.last!)")
}
exit(failures == 0 ? 0 : 1)
