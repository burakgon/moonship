/// What a message quotes, as the field sends what was put beside its words: a block of lines each
/// begun with ">", the first of them saying in bold where the rest is from (`ChatDraftExtras`).
public struct ChatQuote: Equatable, Sendable {
    /// Who said it, or where it is from: "Claude Code", "src/render.rs:12-30".
    public let from: String
    /// Its words without the marks of a quote.
    public let text: String
    /// The language of what is code, "" where none is told; nil for words.
    public let code: String?
    /// What its sender says to it, in a line of its own between it and the next quote (0.53). What stands under the last
    /// is how the message begins.
    public let remark: String?

    /// Its first line that says something, as it reads: an answer's without the marks of its
    /// Markdown.
    public var line: String {
        let first = text.split(whereSeparator: \.isNewline).lazy
            .map { $0.trimmingPrefix(while: \.isWhitespace) }.first { !$0.isEmpty } ?? ""
        guard code == nil else { return String(first) }
        return String(first.trimmingPrefix(while: { "#>".contains($0) }).trimmingPrefix(while: \.isWhitespace))
            .replacing("**", with: "").replacing("__", with: "").replacing("`", with: "")
    }

    /// The quotes a message begins with, and its own words behind them. Nil where it has no such
    /// quotes, or nothing beside them. As the window's `quoted` (`talk/chips.rs`).
    public static func parts(of message: String) -> (quotes: [ChatQuote], words: String)? {
        guard message.hasPrefix(">") else { return nil }
        var (found, quoting) = ([(from: String, lines: [Substring], remark: String?)](), false)
        var rest = message[...]
        while !rest.isEmpty {
            let line = rest.prefix { !$0.isNewline }
            if line.hasPrefix(">") {
                let said = line.dropFirst().trimmingPrefix(" ")
                if quoting {
                    found[found.count - 1].lines.append(said)
                } else {
                    guard said.count >= 4, said.hasPrefix("**"), said.hasSuffix("**") else { return nil }
                    found.append((String(said.dropFirst(2).dropLast(2)), [], nil))
                    quoting = true
                }
            } else if line.allSatisfy(\.isWhitespace) {
                quoting = false
            } else if !quoting, let last = found.last, last.remark == nil, another(after: rest[line.endIndex...]) {
                found[found.count - 1].remark = String(line)
            } else {
                break
            }
            rest = rest[line.endIndex...].dropFirst()
        }
        return rest.isEmpty ? nil : (found.map(Self.init), String(rest))
    }

    /// A blank line, and then one more quote.
    private static func another(after rest: Substring) -> Bool {
        let next = rest.dropFirst()
        guard let line = next.split(omittingEmptySubsequences: false, whereSeparator: \.isNewline).first,
            line.allSatisfy(\.isWhitespace)
        else { return false }
        return next.trimmingPrefix(while: \.isWhitespace).hasPrefix("> **")
    }

    private init(from: String, lines: [Substring], remark: String?) {
        self.from = from
        self.remark = remark
        var lines = lines[...]
        while lines.first?.isEmpty == true { lines.removeFirst() }
        while lines.last?.isEmpty == true { lines.removeLast() }
        if lines.count > 1, let fence = lines.first, fence.hasPrefix("```"), lines.last?.hasPrefix("```") == true {
            code = String(fence.trimmingPrefix(while: { $0 == "`" }))
            lines = lines.dropFirst().dropLast()
        } else {
            code = nil
        }
        text = lines.joined(separator: "\n")
    }
}
