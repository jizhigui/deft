import Foundation

public struct Item {
    public enum Kind { case app, file, clip }
    public let id: String
    public let kind: Kind
    public let title: String
    public let url: URL?      // app / file
    public let text: String?  // clip
    fileprivate let keys: [Key]

    public init(id: String, kind: Kind, title: String, url: URL? = nil, text: String? = nil) {
        self.id = id; self.kind = kind; self.title = title; self.url = url; self.text = text
        self.keys = Key.make(title)
    }
}

/// 入库时预计算的匹配键，查询时不再做大小写或拼音转换。
struct Key {
    let chars: [UInt16]
    let boundary: [Bool]  // 该位置是否是单词开头（空格、符号后，或驼峰）

    init(_ s: String) {
        var chars: [UInt16] = [], boundary: [Bool] = []
        var prev: Character = " "
        for c in s {
            let start = !(prev.isLetter || prev.isNumber) || (c.isUppercase && prev.isLowercase)
            for (i, u) in c.lowercased().utf16.enumerated() {
                chars.append(u); boundary.append(i == 0 && start)
            }
            prev = c
        }
        self.chars = chars; self.boundary = boundary
    }

    static func make(_ title: String) -> [Key] {
        var keys = [Key(title)]
        // 含汉字时追加全拼与首字母：“微信” → "wei xin" / "wx"
        if title.unicodeScalars.contains(where: { (0x4E00...0x9FFF).contains($0.value) }) {
            let latin = title.applyingTransform(.mandarinToLatin, reverse: false)?
                .applyingTransform(.stripDiacritics, reverse: false) ?? title
            let words = latin.split(separator: " ")
            keys.append(Key(words.map { $0.prefix(1).uppercased() + $0.dropFirst() }.joined()))
            keys.append(Key(words.map { String($0.prefix(1)) }.joined()))
        }
        return keys
    }
}

public final class SearchIndex {
    private var items: [Item] = []
    /// id → 使用次数，参与排序
    public var usage: [String: Int] = [:]

    public init(_ items: [Item] = []) { self.items = items }
    public func add(_ item: Item) { items.insert(item, at: 0) }

    public func query(_ raw: String, limit: Int = 50) -> [Item] {
        let q = Array(raw.lowercased().utf16.filter { $0 != 32 })
        guard !q.isEmpty else { return Array(items.prefix(limit)) }
        var hits: [(score: Int, index: Int)] = []
        for (i, item) in items.enumerated() {
            var best: Int?
            for key in item.keys {
                if let s = Self.score(q, key) { best = max(best ?? .min, s) }
            }
            if let best {
                let frequency = min(usage[item.id] ?? 0, 20) * 3
                hits.append((best + frequency, i))
            }
        }
        hits.sort { $0.score != $1.score ? $0.score > $1.score : $0.index < $1.index }
        return hits.prefix(limit).map { items[$0.index] }
    }

    /// 子序列匹配：优先跳到单词开头，奖励连续命中，惩罚过长目标。
    static func score(_ q: [UInt16], _ key: Key) -> Int? {
        let t = key.chars
        guard q.count <= t.count else { return nil }
        // 先试“单词开头优先”，走不通再退回普通贪心，避免漏匹配
        return walk(q, key, preferBoundary: true) ?? walk(q, key, preferBoundary: false)
    }

    private static func walk(_ q: [UInt16], _ key: Key, preferBoundary: Bool) -> Int? {
        let t = key.chars
        var pos = 0, score = 0, last = -2
        for c in q {
            var found = -1
            if pos < t.count, t[pos] == c, last == pos - 1 {
                found = pos
            } else {
                var j = pos
                while j < t.count {
                    if t[j] == c {
                        if found < 0 { found = j }
                        if !preferBoundary { break }
                        if key.boundary[j] { found = j; break }
                    }
                    j += 1
                }
            }
            guard found >= 0 else { return nil }
            score += 10
            if found == last + 1 { score += 15 }
            if key.boundary[found] { score += 20 }
            if found == 0 { score += 15 }
            last = found; pos = found + 1
        }
        return score - min(t.count - q.count, 30)
    }
}
