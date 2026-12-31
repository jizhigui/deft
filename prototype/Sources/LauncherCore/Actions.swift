import AppKit

public struct Action {
    public let title: String
    public let destructive: Bool
    public let run: (Item) throws -> Void
}

/// 动作坞：返回顺序即 ⌘1…⌘9 的编号，第一项是回车的默认动作。
public struct ActionRegistry {
    let copy: (String) -> Void
    public init(copy: @escaping (String) -> Void) { self.copy = copy }

    public func actions(for item: Item) -> [Action] {
        let copy = self.copy
        if item.kind == .clip {
            return [Action(title: "复制", destructive: false) { copy($0.text ?? "") }]
        }
        var list = [
            Action(title: "打开", destructive: false) { item in
                guard let url = item.url, NSWorkspace.shared.open(url) else {
                    throw CocoaError(.fileNoSuchFile)
                }
            },
            Action(title: "在访达中显示", destructive: false) { item in
                if let url = item.url { NSWorkspace.shared.activateFileViewerSelecting([url]) }
            },
            Action(title: "复制路径", destructive: false) { copy($0.url?.path ?? "") },
        ]
        if item.kind == .file {
            // 只移到废纸篓，可恢复；界面层还要二次确认
            list.append(Action(title: "移到废纸篓", destructive: true) { item in
                if let url = item.url {
                    try FileManager.default.trashItem(at: url, resultingItemURL: nil)
                }
            })
        }
        return list
    }
}
