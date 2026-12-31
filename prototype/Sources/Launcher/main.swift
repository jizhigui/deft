import AppKit
import Carbon.HIToolbox
import LauncherCore

final class LauncherPanel: NSPanel {
    var onDigit: ((Int) -> Void)?
    var onPin: (() -> Void)?
    override var canBecomeKey: Bool { true } // 无边框面板默认拿不到键盘焦点

    override func performKeyEquivalent(with event: NSEvent) -> Bool {
        if event.modifierFlags.intersection(.deviceIndependentFlagsMask) == .command,
           let c = event.charactersIgnoringModifiers {
            if let n = Int(c), (1...9).contains(n) { onDigit?(n); return true }
            if c == "p" { onPin?(); return true }
        }
        return super.performKeyEquivalent(with: event)
    }
}

final class AppDelegate: NSObject, NSApplicationDelegate, NSWindowDelegate,
                         NSTextFieldDelegate, NSTableViewDataSource, NSTableViewDelegate {
    private let index = SearchIndex(AppDelegate.scanApps())
    private var results: [Item] = []
    private var hotKey: HotKey?
    private var monitor: ClipboardMonitor!
    private var registry: ActionRegistry!
    private var pinned = false { didSet { updateDock() } }

    private let panel = LauncherPanel(
        contentRect: NSRect(x: 0, y: 0, width: 680, height: 420),
        styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
    private let field = NSTextField()
    private let table = NSTableView()
    private let dock = NSTextField(labelWithString: "")

    func applicationDidFinishLaunching(_ note: Notification) {
        monitor = ClipboardMonitor { [weak self] clip in
            let title = String(clip.text.prefix(80)).replacingOccurrences(of: "\n", with: " ")
            self?.index.add(Item(id: UUID().uuidString, kind: .clip, title: title, text: clip.text))
        }
        registry = ActionRegistry { [weak self] in self?.monitor.write($0) }
        buildUI() // 启动时就建好窗口，唤起时只做显示
        monitor.start()
        hotKey = HotKey(keyCode: kVK_Space, modifiers: optionKey) { [weak self] in self?.toggle() }
        if hotKey == nil { NSLog("热键 ⌥Space 被占用，请在设置中更换") }
    }

    static func scanApps() -> [Item] {
        let fm = FileManager.default
        let dirs = ["/Applications", "/System/Applications", "/System/Applications/Utilities",
                    NSHomeDirectory() + "/Applications"]
        return dirs.flatMap { dir in
            ((try? fm.contentsOfDirectory(atPath: dir)) ?? []).filter { $0.hasSuffix(".app") }.map {
                let path = dir + "/" + $0
                let name = fm.displayName(atPath: path).replacingOccurrences(of: ".app", with: "")
                return Item(id: path, kind: .app, title: name, url: URL(fileURLWithPath: path))
            }
        }
    }

    // MARK: 唤起与收起

    private func toggle() { panel.isVisible ? hide() : show() }

    private func show() {
        field.stringValue = ""
        refresh()
        panel.center()
        panel.makeKeyAndOrderFront(nil)
        panel.makeFirstResponder(field)
    }

    private func hide() { panel.orderOut(nil) }

    func windowDidResignKey(_ n: Notification) { if !pinned { hide() } }

    // MARK: 搜索与键盘

    func controlTextDidChange(_ n: Notification) { refresh() }

    private func refresh() {
        results = index.query(field.stringValue)
        table.reloadData()
        if !results.isEmpty { select(0) }
        updateDock()
    }

    private func select(_ row: Int) {
        table.selectRowIndexes([row], byExtendingSelection: false)
        table.scrollRowToVisible(row)
    }

    private var selected: Item? {
        results.indices.contains(table.selectedRow) ? results[table.selectedRow] : nil
    }

    /// 输入法组字期间的回车、方向键由输入法消费，不会走到这里
    func control(_ c: NSControl, textView: NSTextView, doCommandBy sel: Selector) -> Bool {
        switch sel {
        case #selector(NSResponder.moveDown(_:)):
            if table.selectedRow + 1 < results.count { select(table.selectedRow + 1) }
        case #selector(NSResponder.moveUp(_:)):
            if table.selectedRow > 0 { select(table.selectedRow - 1) }
        case #selector(NSResponder.insertNewline(_:)): perform(1)
        case #selector(NSResponder.cancelOperation(_:)): hide()
        default: return false
        }
        return true
    }

    // MARK: 动作坞

    private func perform(_ number: Int) {
        guard let item = selected else { return }
        let actions = registry.actions(for: item)
        guard actions.indices.contains(number - 1) else { return }
        let action = actions[number - 1]
        if action.destructive {
            let alert = NSAlert()
            alert.messageText = "\(action.title)：\(item.title)？"
            alert.addButton(withTitle: "确定")
            alert.addButton(withTitle: "取消")
            guard alert.runModal() == .alertFirstButtonReturn else { return }
        }
        do {
            try action.run(item)
            index.usage[item.id, default: 0] += 1
            if !pinned { hide() }
        } catch {
            dock.stringValue = "失败：\(error.localizedDescription)" // 失败时不收起面板
        }
    }

    private func updateDock() {
        let names = selected.map { registry.actions(for: $0) } ?? []
        let text = names.enumerated().map { "⌘\($0.offset + 1) \($0.element.title)" }
        dock.stringValue = ((pinned ? ["📌"] : []) + text).joined(separator: "   ")
    }

    // MARK: 界面

    private func buildUI() {
        panel.level = .floating
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        panel.delegate = self
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.onDigit = { [weak self] in self?.perform($0) }
        panel.onPin = { [weak self] in self?.pinned.toggle() }

        field.font = .systemFont(ofSize: 22)
        field.placeholderString = "搜索应用、剪贴板…"
        field.isBordered = false
        field.focusRingType = .none
        field.drawsBackground = false
        field.delegate = self

        table.addTableColumn(NSTableColumn(identifier: .init("title")))
        table.headerView = nil
        table.rowHeight = 32
        table.backgroundColor = .clear
        table.dataSource = self
        table.delegate = self
        let scroll = NSScrollView()
        scroll.documentView = table
        scroll.drawsBackground = false

        let stack = NSStackView(views: [field, scroll, dock])
        stack.orientation = .vertical
        stack.alignment = .leading
        stack.distribution = .fill
        stack.edgeInsets = NSEdgeInsets(top: 16, left: 16, bottom: 12, right: 16)
        for v in [field, scroll] {
            v.widthAnchor.constraint(equalTo: stack.widthAnchor, constant: -32).isActive = true
        }
        // 多余高度全部给结果列表
        field.setContentHuggingPriority(.required, for: .vertical)
        dock.setContentHuggingPriority(.required, for: .vertical)
        scroll.setContentHuggingPriority(.init(1), for: .vertical)
        let background = NSVisualEffectView()
        background.material = .popover // 自动跟随系统浅色/深色
        background.state = .active
        background.wantsLayer = true
        background.layer?.cornerRadius = 12
        stack.translatesAutoresizingMaskIntoConstraints = false
        background.addSubview(stack)
        NSLayoutConstraint.activate([
            stack.topAnchor.constraint(equalTo: background.topAnchor),
            stack.bottomAnchor.constraint(equalTo: background.bottomAnchor),
            stack.leadingAnchor.constraint(equalTo: background.leadingAnchor),
            stack.trailingAnchor.constraint(equalTo: background.trailingAnchor),
        ])
        panel.contentView = background
    }

    func numberOfRows(in t: NSTableView) -> Int { results.count }

    func tableView(_ t: NSTableView, viewFor c: NSTableColumn?, row: Int) -> NSView? {
        let id = NSUserInterfaceItemIdentifier("cell")
        let cell = t.makeView(withIdentifier: id, owner: nil) as? NSTextField
            ?? NSTextField(labelWithString: "")
        cell.identifier = id
        cell.lineBreakMode = .byTruncatingTail
        cell.stringValue = (results[row].kind == .clip ? "📋 " : "") + results[row].title
        return cell
    }

    func tableViewSelectionDidChange(_ n: Notification) { updateDock() }
}

let app = NSApplication.shared
app.setActivationPolicy(.accessory) // 不占 Dock

// 没有主菜单时输入框里的 ⌘C/⌘V/⌘A 不生效，必须补一个“编辑”菜单
let edit = NSMenu(title: "编辑")
edit.addItem(withTitle: "拷贝", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
edit.addItem(withTitle: "粘贴", action: #selector(NSText.paste(_:)), keyEquivalent: "v")
edit.addItem(withTitle: "全选", action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")
let mainMenu = NSMenu()
mainMenu.addItem(NSMenuItem()) // 第一项固定是应用菜单
let editItem = NSMenuItem()
editItem.submenu = edit
mainMenu.addItem(editItem)
app.mainMenu = mainMenu

let delegate = AppDelegate()
app.delegate = delegate
app.run()
