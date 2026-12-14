import CryptoKit
import Foundation
import MoonshipBridge

/// Keep the exact reviewed bytes for the second check before changing
/// the index. Display and draft excerpts are projections of the same text.
struct ReviewPatch: Sendable {
    enum Kind: Sendable { case header, range, context, addition, deletion, note }
    struct Line: Identifiable, Sendable {
        let id: Int
        let text: String
        let kind: Kind
        let before: Int?
        let after: Int?
        var number: Int? { after ?? before }
    }

    let original: String
    let fingerprint: Data
    private(set) var lines = [Line]()
    private(set) var ranges = [Int]()
    private(set) var additions = 0
    private(set) var deletions = 0
    private(set) var numberWidth = 1
    private(set) var firstChange: Int?
    // Keep mode changes, renames and other meaningful metadata visible.
    // Only the mechanical preamble of a text hunk can be collapsed.
    var collapsibleHeader: Int {
        guard let first = ranges.first, (1...4).contains(first) else { return 0 }
        let prefixes = ["diff --git ", "index ", "--- ", "+++ "]
        guard
            lines.prefix(first).allSatisfy({ row in
                row.kind == .header && prefixes.contains(where: row.text.hasPrefix)
            })
        else { return 0 }
        return first
    }

    init(_ text: String, untracked: Bool) throws {
        original = text
        fingerprint = Data(SHA256.hash(data: Data(text.utf8)))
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
            } else if inside {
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

    func matches(_ candidate: String) -> Bool {
        original.utf8.elementsEqual(candidate.utf8)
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
            let value = row.number ?? number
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
