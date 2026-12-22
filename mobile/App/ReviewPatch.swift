import Foundation
import MoonshipBridge

/// A diff as it came, read into the lines it shows: what is drawn, what is
/// quoted to an agent and what a note stands on are read from the same text.
struct ReviewPatch: Sendable {
    enum Kind: String, Codable, Sendable { case header, range, context, addition, deletion, note }
    struct Line: Identifiable, Sendable {
        let id: Int
        let text: String
        let kind: Kind
        let before: Int?
        let after: Int?
        var number: Int? { after ?? before }
    }

    let original: String
    private(set) var lines = [Line]()
    private(set) var ranges = [Int]()
    private(set) var additions = 0
    private(set) var deletions = 0
    private(set) var numberWidth = 1
    private(set) var firstChange: Int?
    /// What Git says of the file over its lines, where it is more than that
    /// some of them changed.
    enum About: Hashable, Sendable {
        case renamed(from: String)
        case copied(from: String)
        case new, deleted
        /// It can be run as a program now, or no longer.
        case runs(Bool)
        /// Not text: it has no lines to show.
        case binary
    }
    private(set) var about = [About]()

    init(_ text: String, untracked: Bool) throws {
        original = text
        var old = 0
        var new = 1
        var inside = untracked
        let bytes = text.utf8
        var start = bytes.startIndex
        while start < bytes.endIndex {
            if lines.count.isMultiple(of: 512) { try Task.checkCancellation() }
            // Large one-byte records could otherwise grow a tiny download
            // into millions of SwiftUI rows. Never silently truncate review.
            guard lines.count < 100_000 else { throw BridgeFailure.overflow }
            let end = bytes[start...].firstIndex(of: 10) ?? bytes.endIndex
            var contents = bytes[start..<end]
            if contents.last == 13 { contents = contents.dropLast() }
            let body = String(decoding: contents, as: UTF8.self)
            start = end == bytes.endIndex ? end : bytes.index(after: end)
            let id = lines.count
            var kind: Kind = .header
            var before: Int?
            var after: Int?
            if let pair = Self.header(body) {
                (old, new) = pair
                inside = true
                ranges.append(id)
                kind = .range
            } else if !inside {
                if let word = Self.about(body) { about.append(word) }
            } else {
                switch body.first {
                case "+":
                    kind = .addition
                    additions += 1
                    after = new
                    new += 1
                case "-":
                    kind = .deletion
                    deletions += 1
                    before = old
                    old += 1
                case " ":
                    kind = .context
                    before = old
                    after = new
                    old += 1
                    new += 1
                default:
                    kind = .note
                }
            }
            if firstChange == nil && (kind == .addition || kind == .deletion) { firstChange = id }
            lines.append(Line(id: id, text: body, kind: kind, before: before, after: after))
            numberWidth = max(numberWidth, String(after ?? before ?? 0).count)
        }
        if untracked && !lines.isEmpty { ranges = [0] }
    }

    private static func about(_ body: String) -> About? {
        func rest(_ word: String) -> String? {
            body.hasPrefix(word) ? ReviewSource.unquoted(String(body.dropFirst(word.count))) : nil
        }
        if let from = rest("rename from ") { return .renamed(from: from) }
        if let from = rest("copy from ") { return .copied(from: from) }
        if body.hasPrefix("new file mode ") { return .new }
        if body.hasPrefix("deleted file mode ") { return .deleted }
        if let mode = rest("new mode ") { return .runs(mode.hasSuffix("755")) }
        return body.hasPrefix("Binary files ") || body == "GIT binary patch" ? .binary : nil
    }

    private static func header(_ body: String) -> (Int, Int)? {
        guard body.hasPrefix("@@ ") else { return nil }
        let parts = body.split(separator: " ", maxSplits: 4)
        func offset(_ part: Substring, prefix: Character) -> Int? {
            guard part.first == prefix,
                let value = Int(part.dropFirst().prefix(while: { $0 != "," })),
                (0...Int(Int32.max)).contains(value)
            else { return nil }
            return value
        }
        guard parts.count >= 4, parts[3] == "@@",
            let before = offset(parts[1], prefix: "-"), let after = offset(parts[2], prefix: "+")
        else { return nil }
        return (before, after)
    }

    @concurrent func matches(in query: String) async throws -> [Int] {
        guard !query.isEmpty else { return [] }
        var hits = [Int]()
        for line in lines {
            if line.id.isMultiple(of: 256) { try Task.checkCancellation() }
            if line.text.range(of: query, options: [.caseInsensitive, .diacriticInsensitive]) != nil {
                hits.append(line.id)
            }
        }
        return hits
    }

    func selection(_ first: Int, through last: Int) throws -> ClosedRange<Int> {
        let span = min(first, last)...max(first, last)
        guard lines.indices.contains(first), lines.indices.contains(last), lines[first].number != nil,
            lines[last].number != nil
        else { throw BridgeFailure.malformed }
        guard !ranges.contains(where: { $0 > span.lowerBound && span.contains($0) }) else {
            throw BridgeFailure.remote(String(localized: "Select lines within one change."))
        }
        return span
    }

    func excerpt(
        at index: Int, file: String, staged: Bool, wholeChange: Bool, through last: Int? = nil,
        revision: String? = nil
    ) throws -> String {
        guard lines.indices.contains(index), let number = lines[index].number else { throw BridgeFailure.malformed }
        let line = lines[index]
        let span = try selection(index, through: last ?? index)
        let lower = wholeChange ? ranges.last(where: { $0 <= index }) ?? index : span.lowerBound
        let upper = wholeChange ? ranges.first(where: { $0 > index }) ?? lines.endIndex : span.upperBound + 1
        func label(_ row: Line) -> String {
            let value = String(row.number ?? number)
            return row.kind == .deletion
                ? String(localized: "Original line \(value)") : String(localized: "Line \(value)")
        }
        let location =
            wholeChange || span.lowerBound == span.upperBound
            ? label(line) : label(lines[lower]) + " → " + label(lines[upper - 1])
        let area = revision ?? (staged ? String(localized: "Staged") : String(localized: "Working tree"))
        var message = ReviewSource.visible(file) + " · " + ReviewSource.visible(area) + " · " + location + "\n"
        // Quote every source line, including Markdown fences and blank lines.
        for row in lines[lower..<upper] {
            guard message.utf8.count + row.text.utf8.count + 5 <= 16_384 else {
                throw BridgeFailure.remote(String(localized: "This change is too long. Choose a single line."))
            }
            message += "\n    " + row.text
        }
        return message
    }
}

/// The lines something was written about, as they read then, with what stood
/// around them: by these they are found again in a diff read later.
struct ReviewAnchor: Codable, Equatable, Sendable {
    struct Row: Codable, Equatable, Sendable {
        let text: String
        let kind: ReviewPatch.Kind
        let number: Int
    }
    let rows: [Row]
    /// The nearest lines that say something, up to three on each side.
    let above, below: [String]
    /// No other line of the diff read the same.
    let alone: Bool
}

extension ReviewPatch.Line {
    /// The line itself, without the sign that says what happened to it.
    var content: Substring {
        switch kind {
        case .addition, .deletion, .context: text.dropFirst()
        default: text[...]
        }
    }
}

extension ReviewPatch {
    private static let around = 3

    /// Blank lines and lone brackets stand anywhere: they place nothing.
    private static func says(_ text: Substring) -> Bool { text.contains { $0.isLetter || $0.isNumber } }

    /// The nearest telling lines from `start` on, up to three within eight.
    private func telling(from start: Int, by step: Int) -> [String] {
        var told = [String]()
        var at = start
        while lines.indices.contains(at), abs(at - start) < 8, told.count < Self.around, lines[at].number != nil {
            if Self.says(lines[at].content) { told.append(String(lines[at].content)) }
            at += step
        }
        return told
    }

    func anchor(_ range: ClosedRange<Int>) -> ReviewAnchor {
        let rows = lines[range].map {
            ReviewAnchor.Row(text: String($0.content), kind: $0.kind, number: $0.number ?? 0)
        }
        let first = rows.first?.text ?? ""
        return ReviewAnchor(
            rows: rows, above: telling(from: range.lowerBound - 1, by: -1),
            below: telling(from: range.upperBound + 1, by: 1),
            alone: lines.count { $0.number != nil && $0.content == first } == 1)
    }

    /// Where the lines of `anchor` stand in this diff: those that read the
    /// same among the same neighbours, the nearest where several do. Nil
    /// where they are gone, or where nothing tells them from another's.
    func place(of anchor: ReviewAnchor) -> ClosedRange<Int>? {
        guard let first = anchor.rows.first else { return nil }
        let around = anchor.above + anchor.below
        var best: (range: ClosedRange<Int>, near: Int, kinds: Int, far: Int)?
        var found = 0
        for start in lines.indices where lines[start].number != nil && lines[start].content == first.text {
            let end = start + anchor.rows.count - 1
            guard end < lines.endIndex else { break }
            let same = zip(lines[start...end], anchor.rows)
            guard same.allSatisfy({ $0.number != nil && $0.content == $1.text }) else { continue }
            found += 1
            let above = Set(telling(from: start - 1, by: -1))
            let below = Set(telling(from: end + 1, by: 1))
            let near = anchor.above.count(where: above.contains) + anchor.below.count(where: below.contains)
            let kinds = same.count { $0.kind == $1.kind }
            let far = abs((lines[start].number ?? 0) - first.number)
            if let best, (best.near, best.kinds, -best.far) >= (near, kinds, -far) { continue }
            best = (start...end, near, kinds, far)
        }
        guard let best else { return nil }
        // Its neighbours are still there, or it is the only line that reads so.
        let known = around.isEmpty ? found == 1 : best.near * 2 >= around.count
        return known || anchor.alone && found == 1 && Self.says(first.text[...]) ? best.range : nil
    }

    /// What stands at a line GitHub names by its number, with the row before
    /// it and the one after of the same change. The number is the file's
    /// before the change where it is `old`; a computer before 0.34 does not
    /// say, and where the change put one line in the other's place, both are
    /// shown.
    func rows(about number: Int, old: Bool?) -> ClosedRange<Int>? {
        let now = old == true ? nil : lines.firstIndex { $0.after == number }
        let was = old == false ? nil : lines.firstIndex { $0.kind == .deletion && $0.before == number }
        let kept = old == false ? nil : lines.firstIndex { $0.before == number }
        guard let at = now ?? was ?? kept else { return nil }
        var (first, last) = (at, at)
        if let now, let was, abs(now - was) <= Self.around, lines[min(now, was)...max(now, was)].allSatisfy({ $0.number != nil }) {
            (first, last) = (min(now, was), max(now, was))
        }
        if first > 0, lines[first - 1].number != nil { first -= 1 }
        if last + 1 < lines.count, lines[last + 1].number != nil { last += 1 }
        return first...last
    }
}

extension AgentDraft {
    func appendReview(_ excerpt: String) throws {
        guard !sending else {
            throw BridgeFailure.remote(String(localized: "Wait for your current message to finish."))
        }
        let separator = text.isEmpty ? "" : "\n\n"
        guard body.utf8.count + separator.utf8.count + excerpt.utf8.count <= 16_384 else {
            throw BridgeFailure.remote(
                String(localized: "There isn’t enough room in this draft. Shorten it or choose a single line."))
        }
        if body.isEmpty { editing = false }
        text += separator + excerpt
    }
}
