import MoonshipBridge
import SwiftUI

// The scripts that stand in a command itself: what a program reads between two words, `python3 - <<'PY'`, and what stands
// in quotes behind its option, `node -e '…'`. As on Android (`ScriptsWithin.kt`).

/// One in the letters of a command, counted in UTF-16, and what the files of its language end in.
struct ScriptWithin: Equatable {
    let at: Range<Int>
    let ending: String

    // MARK: Which there are

    private static func made(_ pattern: String, _ options: NSRegularExpression.Options = []) -> NSRegularExpression {
        // Each is written here.
        // swift-format-ignore
        try! NSRegularExpression(pattern: pattern, options: options)
    }
    private static let here = made(#"<<-?[ \t]*(['"]?)([A-Za-z_]\w*)\1[^\n]*\n"#)
    private static let inline = made(
        #"(?<![\w./-])(?:[\w./~-]*/)?(python[\d.]*|node|bun|deno|ruby|perl|osascript|psql|mysql|sqlite3|bash|zsh|sh)((?:[ \t]+(?!-(?:c|e|lc|pe)\b)[\w./:=@-]+)*?)[ \t]+(-c|-e|-lc|-pe|--eval|--command|eval)[ \t]+(['"])"#)
    private static let into = made(#"(?:>>?|\btee(?:[ \t]+-a)?)[ \t]*['"]?([^\s'"<>|;&]+)"#)
    private static let program = made(#"(?:^|[;|&(]|&&)[ \t]*(?:[A-Z_]+=\S*[ \t]+|sudo[ \t]+|env[ \t]+)*(\S+)"#)

    private static func ending(ofProgram word: String) -> String? {
        let name = word.split(separator: "/").last.map(String.init) ?? word
        if name.hasPrefix("python") { return "py" }
        return [
            "node": "js", "bun": "ts", "deno": "ts", "ruby": "rb", "perl": "pl", "psql": "sql", "mysql": "sql",
            "sqlite3": "sql", "duckdb": "sql", "sh": "sh", "bash": "sh", "zsh": "sh",
        ][name]
    }

    /// What the word that ends the lines names, as in `<<'SQL'`.
    private static func ending(ofWord word: String) -> String? {
        [
            "py": "py", "python": "py", "js": "js", "javascript": "js", "ts": "ts", "typescript": "ts", "sql": "sql",
            "json": "json", "yaml": "yaml", "yml": "yaml", "toml": "toml", "sh": "sh", "bash": "sh", "shell": "sh",
            "rb": "rb", "ruby": "rb", "html": "html", "css": "css", "xml": "xml", "md": "md", "markdown": "md",
        ][word.lowercased()]
    }

    /// All in a command, in their order and none within another.
    static func all(in command: String) -> [ScriptWithin] {
        guard command.contains("<<") || command.contains("'") || command.contains("\"") else { return [] }
        let text = command as NSString
        func rest(_ at: Int) -> NSRange { NSRange(location: at, length: text.length - at) }
        func part(_ match: NSTextCheckingResult, _ group: Int, of text: NSString) -> String? {
            let range = match.range(at: group)
            return range.location == NSNotFound ? nil : text.substring(with: range)
        }
        var found = [ScriptWithin]()
        var at = 0
        while at < text.length {
            let read = here.firstMatch(in: command, range: rest(at)), said = inline.firstMatch(in: command, range: rest(at))
            guard let next = [read, said].compactMap({ $0 }).min(by: { $0.range.location < $1.range.location }) else { break }
            let from = next.range.upperBound
            if next === read {
                let word = part(next, 2, of: text) ?? ""
                let end = made("^\\t*" + NSRegularExpression.escapedPattern(for: word) + "$", .anchorsMatchLines)
                    .firstMatch(in: command, range: rest(from))
                let to = end.map { $0.range.location - 1 } ?? text.length
                // The line it begins on: who reads it, or the file it goes into.
                let lines = text.range(of: "\n", options: .backwards, range: NSRange(location: 0, length: next.range.location))
                let start = lines.location == NSNotFound ? 0 : lines.upperBound
                let head = text.substring(with: NSRange(location: start, length: from - 1 - start))
                let before = (head.range(of: "<<").map { String(head[..<$0.lowerBound]) } ?? head) as NSString
                let whole = head.replacing("<<", with: "  ") as NSString
                let runs = program.matches(in: before as String, range: NSRange(location: 0, length: before.length)).last
                    .flatMap { part($0, 1, of: before) }.flatMap(ending(ofProgram:))
                let file = into.firstMatch(in: whole as String, range: NSRange(location: 0, length: whole.length))
                    .flatMap { part($0, 1, of: whole) }.map { ($0 as NSString).pathExtension.lowercased() }?.nilIfEmpty
                if let ending = runs ?? file ?? ending(ofWord: word), to > from {
                    found.append(ScriptWithin(at: from..<to, ending: ending))
                }
                at = end.map { $0.range.upperBound } ?? text.length
                if at < from { at = from }
            } else {
                let quote = text.character(at: from - 1)
                var to = from
                while to < text.length, text.character(at: to) != quote {
                    to += quote == 0x22 && text.character(at: to) == 0x5C ? 2 : 1
                }
                guard to < text.length else {
                    at = from
                    continue
                }
                if let ending = part(next, 1, of: text).flatMap(ending(ofProgram:)), to > from {
                    found.append(ScriptWithin(at: from..<to, ending: ending))
                }
                at = to + 1
            }
        }
        return found
    }
}

/// What a step ran, in its box: a few lines of it, and all of them at a press.
struct ChatRanCommand: View {
    let item: ChatItem
    let words: String
    let feed: ChatFeed
    /// So many letters fill a line.
    let letters: Int
    @Environment(\.chatLights) private var lights

    /// So many lines stand there at first.
    static let least = 4
    static func key(_ item: ChatItem) -> String { "command-" + item.id }

    /// How many lines the words fill.
    static func rows(_ words: String, letters: Int) -> Int {
        words.split(separator: "\n", omittingEmptySubsequences: false)
            .reduce(0) { $0 + max(1, ($1.count + letters - 1) / max(1, letters)) }
    }

    var body: some View {
        let open = feed.opened.contains(Self.key(item))
        let left = Self.rows(words, letters: letters) - Self.least
        VStack(alignment: .leading, spacing: 2) {
            HStack(alignment: .top, spacing: 0) {
                Text(CodeInk.command(words).lit(lights)).chatFont(size: ChatType.small, design: .monospaced)
                    .lineLimit(open || left <= 0 ? nil : Self.least)
                    .frame(maxWidth: .infinity, alignment: .leading).textSelection(.enabled)
                ChatCopyButton(name: "Copy Command", words: words)
                    .padding(.vertical, -14).padding(.trailing, -14)
                    .accessibilityIdentifier("chat-copy-command")
            }
            if left > 0 {
                Button {
                    feed.turn(Self.key(item))
                } label: {
                    HStack(spacing: 5) {
                        Text(verbatim: open ? String(localized: "Show Less") : ChatAsk.moreLines(left)).chatFont(size: 13, digits: true)
                        Image(systemName: "chevron.down").chatFont(size: 10, weight: .semibold).rotationEffect(.degrees(open ? 180 : 0))
                    }
                    .foregroundStyle(Ink.secondary)
                    .frame(minWidth: Measure.target, minHeight: Measure.target, alignment: .leading).contentShape(.rect)
                }
                .buttonStyle(.plain).padding(.vertical, -13)
                .accessibilityIdentifier("chat-whole-command-" + item.id)
            }
        }
    }
}

extension ChatFeed {
    /// Something of a row is opened by a press, or folded again: the row stays where the finger is.
    func turn(_ id: String) {
        stand.presses()
        if opened.remove(id) == nil { opened.insert(id) }
    }
}
