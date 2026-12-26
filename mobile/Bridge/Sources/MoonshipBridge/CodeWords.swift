/// What a piece of code is, for its colour.
public enum CodeTone: Sendable { case word, text, comment, number, type }

/// Reads code for its colours alone: the words of its language, what stands in quotes, comments,
/// numbers and the names of types, as the window tells them apart (`app/files/syntax.rs`). It
/// changes nothing of the code, and what it does not know stays as all other words are.
public struct CodeWords: Sendable {
    /// What of a text has one colour, in bytes of UTF-8.
    public typealias Run = (range: Range<Int>, tone: CodeTone)

    private var words: Set<String> = []
    /// Begins a comment that ends with its line.
    private var line: [String] = []
    private var block: (String, String)?
    /// Begins and ends a text on one line, and one that goes on over several.
    private var quotes = "\"'"
    private var long: [String] = []
    /// `'` stands around one letter, and else is part of a name: `'a`.
    private var letters = false
    /// Its comments begin only where a word would.
    private var apart = false
    private var types = false
    private var anyCase = false
    private var isMarkup = false
    private var isStyle = false

    /// The language as a fence names it, or the end of a file's name; nil for any other.
    public init?(_ name: String) {
        func curly(_ words: String, letters: Bool = true, long: [String] = []) {
            (line, block) = (["//"], ("/*", "*/"))
            (self.letters, self.long, types) = (letters, long, true)
            self.words = Self.set(words)
        }
        switch name.lowercased() {
        case "rust", "rs":
            curly(
                "as async await break const continue crate dyn else enum extern false fn for if impl in let loop match mod move mut pub ref return self static struct super trait true type union unsafe use where while"
            )
        case "swift":
            curly(
                "actor any as associatedtype async await break case catch class continue default defer deinit do else enum extension fallthrough false fileprivate final for func get guard if import in init inout internal is lazy let mutating nil nonisolated open operator override private protocol public repeat rethrows return self set some static struct subscript super switch throw throws true try typealias var weak where while",
                long: ["\"\"\""])
        case "kotlin", "kt", "kts", "java", "scala", "groovy", "gradle", "dart":
            curly(
                "abstract as boolean break by byte case catch char class companion const constructor continue data default do double else enum extends false final finally float for fun if implements import in init inline instanceof int interface internal is lateinit long new null object open operator override package private protected public record return sealed short static super suspend switch this throw throws true try typealias val var void when where while",
                long: ["\"\"\""])
        case "typescript", "ts", "tsx", "mts", "cts", "javascript", "js", "jsx", "mjs", "cjs", "vue", "svelte":
            curly(
                "abstract any as async await boolean break case catch class const continue debugger declare default delete do else enum export extends false finally for from function get if implements import in infer instanceof interface is keyof let namespace never new null number object of private protected public readonly return satisfies set static string super switch this throw true try type typeof undefined unknown var void while with yield",
                letters: false, long: ["`"])
        case "go", "golang":
            curly(
                "any bool break byte case chan const continue default defer else error fallthrough false float64 for func go goto if import int int64 interface iota map nil package range return rune select string struct switch true type uint var",
                long: ["`"])
        case "c", "h", "cpp", "c++", "cc", "cxx", "hpp", "hh", "m", "mm", "objc", "objective-c", "cs", "csharp", "c#", "zig", "php":
            curly(
                "abstract auto bool break case catch char class const constexpr continue default define delete do double echo else endif enum explicit extends extern false final finally float for foreach friend function if ifdef ifndef implements in include inline int interface internal long namespace new nil noexcept null nullptr operator override private protected public register return self short signed sizeof static string struct switch template this throw true try typedef typename union unsigned using var virtual void volatile while"
            )
        case "python", "py", "ruby", "rb":
            words = Self.set(
                "and as assert async await begin break case class continue def del do elif else elsif end ensure except false finally for from global if import in is lambda match module next nil none nonlocal not or pass raise require rescue return self super then true try unless until when while with yield False None True"
            )
            (line, long, types) = (["#"], ["\"\"\"", "'''"], true)
        case "sh", "bash", "zsh", "shell", "console", "fish", "dockerfile", "docker", "makefile", "make":
            words = Self.set(
                "case do done elif else esac exec exit export fi for function if in local return select set shift source then trap unset until while")
            (line, apart) = (["#"], true)
        case "yaml", "yml", "toml", "ini", "env", "properties":
            words = Self.set("true false null yes no on off")
            (line, long, apart) = (["#"], ["\"\"\"", "'''"], true)
        case "json", "jsonc", "json5", "jsonl":
            words = Self.set("true false null")
            (line, block, quotes) = (["//"], ("/*", "*/"), "\"")
        case "sql", "sqlite", "postgres", "postgresql", "psql", "mysql":
            words = Self.set(
                "add all alter and as asc begin between by case check commit constraint create cross default delete desc distinct drop else end exists foreign from full group having if in index inner insert into is join key left like limit not null offset on or order outer primary references returning right rollback select set table then transaction true false union unique update using values view when where with"
            )
            (line, block, anyCase) = (["--"], ("/*", "*/"), true)
        case "html", "xml", "svg", "xhtml", "plist": isMarkup = true
        case "css", "scss", "less":
            (block, isStyle) = (("/*", "*/"), true)
            if name.lowercased() != "css" { line = ["//"] }
        default: return nil
        }
    }

    private static func set(_ words: String) -> Set<String> { Set(words.split(separator: " ").map(String.init)) }

    /// The runs that have a colour, in order. A text that is no code any person reads has none.
    public func runs(_ text: String, most: Int = 60_000) -> [Run] {
        let bytes = Array(text.utf8)
        guard bytes.count <= most else { return [] }
        var reader = Reader(bytes: bytes)
        if isMarkup { markup(&reader) } else { read(&reader) }
        return reader.runs
    }

    private struct Reader {
        let bytes: [UInt8]
        var at = 0
        var runs: [Run] = []

        subscript(_ index: Int) -> UInt8 { index < bytes.count ? bytes[index] : 0 }

        /// From the place on, or from `from`.
        func has(_ words: String, from: Int? = nil) -> Bool {
            var index = from ?? at
            for byte in words.utf8 {
                guard self[index] == byte else { return false }
                index += 1
            }
            return !words.isEmpty
        }

        /// Up to the end of the words, or of all there is.
        func end(of words: String, from: Int) -> Int {
            var index = from
            while index < bytes.count {
                if has(words, from: index) { return index + words.utf8.count }
                index += 1
            }
            return bytes.count
        }

        func lineEnd(_ from: Int) -> Int { bytes[min(from, bytes.count)...].firstIndex(of: 10) ?? bytes.count }

        mutating func take(to end: Int, _ tone: CodeTone?) {
            if let tone {
                // Two of one colour are one, with the blanks between them.
                if let last = runs.last, last.tone == tone, bytes[last.range.upperBound..<at].allSatisfy(CodeWords.isBlank) {
                    runs[runs.count - 1].range = last.range.lowerBound..<end
                } else {
                    runs.append((at..<end, tone))
                }
            }
            at = max(end, at + 1)
        }

        /// The end of what a sign on this line begins and ends; the line's where it has no other.
        func quoted(_ from: Int) -> Int {
            var index = from + 1
            while index < bytes.count, bytes[index] != 10 {
                if bytes[index] == UInt8(ascii: "\\") {
                    index += 2
                } else if bytes[index] == bytes[from] {
                    return index + 1
                } else {
                    index += 1
                }
            }
            return min(index, bytes.count)
        }
    }

    private static func isBlank(_ byte: UInt8) -> Bool { byte == 32 || byte == 9 || byte == 10 || byte == 13 }
    private static func isDigit(_ byte: UInt8) -> Bool { (48...57).contains(byte) }
    /// A letter, of any script, a digit or "_".
    private static func isLetter(_ byte: UInt8) -> Bool {
        byte >= 128 || (65...90).contains(byte) || (97...122).contains(byte) || isDigit(byte) || byte == 95
    }

    private func read(_ reader: inout Reader) {
        var depth = 0
        while reader.at < reader.bytes.count {
            let (at, byte) = (reader.at, reader[reader.at])
            let before = at > 0 ? reader[at - 1] : 32
            if line.contains(where: { reader.has($0) }), !apart || Self.isBlank(before) {
                reader.take(to: reader.lineEnd(at), .comment)
            } else if let block, reader.has(block.0) {
                reader.take(to: reader.end(of: block.1, from: at + block.0.utf8.count), .comment)
            } else if let sign = long.first(where: { reader.has($0) }) {
                reader.take(to: reader.end(of: sign, from: at + sign.utf8.count), .text)
            } else if byte == UInt8(ascii: "'"), letters {
                // One letter, however many bytes it has, or one behind "\".
                let end = reader.quoted(at)
                let long = end - at > (reader[at + 1] == UInt8(ascii: "\\") ? 12 : 6)
                reader.take(to: long || reader[end - 1] != byte ? at + 1 : end, long || reader[end - 1] != byte ? nil : .text)
            } else if quotes.utf8.contains(byte), byte != UInt8(ascii: "'") || !Self.isLetter(before) || before < 128 && Self.isPrefix(reader, at) {
                reader.take(to: reader.quoted(at), .text)
            } else if isStyle, byte == UInt8(ascii: "@") || byte == UInt8(ascii: "#") {
                var end = at + 1
                while Self.isLetter(reader[end]) || reader[end] == 45 { end += 1 }
                let isColour = [3, 4, 6, 8].contains(end - at - 1) && depth > 0
                reader.take(to: end, byte == UInt8(ascii: "@") ? .word : isColour ? .number : nil)
            } else if Self.isDigit(byte) {
                var end = at + 1
                while Self.isLetter(reader[end]) || reader[end] == 46 && Self.isDigit(reader[end + 1]) { end += 1 }
                if isStyle, reader[end] == UInt8(ascii: "%") { end += 1 }
                reader.take(to: end, .number)
            } else if Self.isLetter(byte) {
                var end = at + 1
                while Self.isLetter(reader[end]) || isStyle && reader[end] == 45 { end += 1 }
                reader.take(to: end, tone(reader, end, depth: depth))
            } else {
                if byte == UInt8(ascii: "{") { depth += 1 } else if byte == UInt8(ascii: "}") { depth -= 1 }
                reader.at += 1
            }
        }
    }

    /// What begins a text in Python with a letter before its sign: r'…', f'…'.
    private static func isPrefix(_ reader: Reader, _ at: Int) -> Bool {
        var from = at
        while from > 0, isLetter(reader[from - 1]), at - from <= 2 { from -= 1 }
        return (1...2).contains(at - from) && reader.bytes[from..<at].allSatisfy { "rbfuRBFU".utf8.contains($0) }
    }

    private func tone(_ reader: Reader, _ end: Int, depth: Int) -> CodeTone? {
        if isStyle {
            // What is set in a rule: "color: red".
            return depth > 0 && reader[end] == UInt8(ascii: ":") && Self.isBlank(reader[end + 1]) ? .type : nil
        }
        guard end - reader.at <= 16 || types else { return nil }
        let word = String(decoding: reader.bytes[reader.at..<end], as: UTF8.self)
        if words.contains(anyCase ? word.lowercased() : word) { return .word }
        return types && (65...90).contains(reader[reader.at]) ? .type : nil
    }

    /// What stands in a tag, and nothing of the words between two.
    private func markup(_ reader: inout Reader) {
        while reader.at < reader.bytes.count {
            if reader.has("<!--") {
                reader.take(to: reader.end(of: "-->", from: reader.at + 4), .comment)
                continue
            }
            var at = reader.at + (reader.has("</") || reader.has("<?") || reader.has("<!") ? 2 : 1)
            guard reader[reader.at] == UInt8(ascii: "<"), Self.isLetter(reader[at]) else {
                reader.at += 1
                continue
            }
            reader.at = at
            var isName = true
            while reader.at < reader.bytes.count, reader[reader.at] != UInt8(ascii: ">") {
                let byte = reader[reader.at]
                if byte == UInt8(ascii: "\"") || byte == UInt8(ascii: "'") {
                    reader.take(to: reader.end(of: String(UnicodeScalar(byte)), from: reader.at + 1), .text)
                } else if Self.isLetter(byte) {
                    at = reader.at + 1
                    while Self.isLetter(reader[at]) || reader[at] == 45 || reader[at] == 58 { at += 1 }
                    reader.take(to: at, isName ? .word : .type)
                    isName = false
                } else {
                    reader.at += 1
                }
            }
        }
    }
}
