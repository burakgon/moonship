import Foundation
import MoonshipBridge

/// A change as a step of a chat has it: its files, the places in each that are told, and their lines, each with
/// the number it has there and with what changed within it.
struct ChatChanged: Equatable {
    struct Line: Equatable {
        enum Kind { case added, removed, same }
        let kind: Kind
        /// Of one that was taken out the number it had, of any other the one it has now. None where only its
        /// words are known.
        var number: Int?
        /// As it is shown: four blanks for a tab, and by its name what is not seen or turns the text around.
        let text: String
        /// What came or went of it, by its bytes, where the line in its place before is much the same.
        var part: Range<Int>?
    }

    /// Lines that follow one another.
    struct Place: Equatable {
        /// What an agent called it that knows no numbers.
        var name = ""
        var lines = [Line]()
    }

    struct File: Equatable {
        /// Where it is; none where the change does not say.
        var path = ""
        /// Where it was before it moved.
        var was: String?
        var isGone = false
        var places = [Place]()
    }

    private(set) var files = [File]()
    /// How many lines it has, how many of them it shows, and how many of all came and went.
    private(set) var count = 0
    private(set) var added = 0, removed = 0

    /// Of which at most `most` lines are read.
    init(_ diff: String, most: Int = .max) {
        /// The numbers of the next line, before and now.
        var (old, new): (Int?, Int?) = (nil, nil)
        for line in ChatChange.lines(diff) {
            switch line.kind {
            case .file:
                let names = line.text.components(separatedBy: " → ")
                files.append(File(path: names.last ?? "", was: names.count == 2 ? names[0] : nil))
                (old, new) = (nil, nil)
            case .gone:
                files.append(File(path: line.text, isGone: true))
                (old, new) = (nil, nil)
            case .place:
                if files.isEmpty { files.append(File()) }
                let starts = Self.starts(line.text)
                (old, new) = (starts?.old, starts?.new)
                files[files.count - 1].places.append(Place(name: starts == nil ? Self.name(line.text) : ""))
            // That a file has no break at its end is no line of it.
            case .note: break
            case .added, .removed, .same:
                count += 1
                let kind: Line.Kind = line.kind == .added ? .added : line.kind == .removed ? .removed : .same
                if kind == .added { added += 1 } else if kind == .removed { removed += 1 }
                defer {
                    if kind != .added { old = old.map { $0 + 1 } }
                    if kind != .removed { new = new.map { $0 + 1 } }
                }
                guard count <= most else { continue }
                if files.isEmpty { files.append(File()) }
                if files[files.count - 1].places.isEmpty { files[files.count - 1].places.append(Place()) }
                let place = files[files.count - 1].places.count - 1
                files[files.count - 1].places[place].lines
                    .append(Line(kind: kind, number: kind == .removed ? old : new, text: Self.shown(line.text)))
            }
        }
        for file in files.indices {
            files[file].places.removeAll { $0.lines.isEmpty }
            for place in files[file].places.indices { Self.compare(&files[file].places[place].lines) }
        }
    }

    /// Lines of a file that nothing changed, as they were read: from the one with the number `first` on.
    init(read text: String, first: Int, of path: String) {
        var lines = text.split(separator: "\n", omittingEmptySubsequences: false)
        if lines.last?.isEmpty == true { lines.removeLast() }
        count = lines.count
        let shown = lines.enumerated().map { Line(kind: .same, number: first + $0, text: Self.shown(String($1))) }
        files = [File(path: path, places: shown.isEmpty ? [] : [Place(lines: shown)])]
    }

    /// The numbers that "@@ -38,12 +38,17 @@" begins with; none where it names a place in words.
    private static func starts(_ place: String) -> (old: Int, new: Int)? {
        let parts = place.split(separator: " ", maxSplits: 3)
        func start(_ part: Substring, _ side: Character) -> Int? {
            part.first == side ? part.dropFirst().split(separator: ",").first.flatMap { Int($0) } : nil
        }
        guard parts.count > 2, let old = start(parts[1], "-"), let new = start(parts[2], "+") else { return nil }
        return (old, new)
    }

    private static func name(_ place: String) -> String {
        var name = place.dropFirst(2)
        if name.hasSuffix("@@") { name = name.dropLast(2) }
        return ChatVisible.text(name.trimmingCharacters(in: .whitespaces))
    }

    private static func shown(_ line: String) -> String {
        if line.utf8.allSatisfy({ (0x20...0x7e).contains($0) }) { return line }
        // A file of Windows has half of a break at the end of each.
        let line = line.hasSuffix("\r") ? String(line.dropLast()) : line
        return ChatVisible.text(line.replacing("\t", with: "    "))
    }

    /// Marks what changed within lines that came in the place of others: each with the one at its own place
    /// among those that went.
    private static func compare(_ lines: inout [Line]) {
        var at = 0
        while at < lines.count {
            guard lines[at].kind == .removed else {
                at += 1
                continue
            }
            let went = lines[at...].prefix { $0.kind == .removed }.indices
            let came = lines[went.endIndex...].prefix { $0.kind == .added }.indices
            for (old, new) in zip(went, came) {
                (lines[old].part, lines[new].part) = difference(lines[old].text, lines[new].text)
            }
            at = max(came.endIndex, went.endIndex)
        }
    }

    /// The part that differs between two lines that have at least a third of their letters in common; none
    /// where that says nothing. The rule is the window's, `difference` in app/changes/rows.rs.
    static func difference(_ old: String, _ new: String) -> (old: Range<Int>?, new: Range<Int>?) {
        guard old.utf8.count + new.utf8.count <= 8192, old != new else { return (nil, nil) }
        let (a, b) = (Array(old), Array(new))
        let first = zip(a, b).prefix { $0 == $1 }.count
        let last = zip(a[first...].reversed(), b[first...].reversed()).prefix { $0 == $1 }.count
        func written(_ text: some Sequence<Character>) -> Int { text.reduce(0) { $0 + ($1.isWhitespace ? 0 : $1.unicodeScalars.count) } }
        guard (written(a[..<first]) + written(a[(a.count - last)...])) * 3 >= max(written(a), written(b)) else { return (nil, nil) }
        func bytes(_ text: some Sequence<Character>) -> Int { text.reduce(0) { $0 + $1.utf8.count } }
        let (start, end) = (bytes(a[..<first]), bytes(a[(a.count - last)...]))
        func part(_ text: String) -> Range<Int>? { start < text.utf8.count - end ? start..<(text.utf8.count - end) : nil }
        return (part(old), part(new))
    }

    // MARK: Its rows

    /// How a line stands in rows of so many letters of a fixed type, by its bytes: what it goes on with has two
    /// less, as it stands so much further in. A row ends after a blank once it is two thirds full, else where it is full.
    static func rows(_ text: String, letters: Int) -> [Range<Int>] {
        var (rows, from, blank) = ([Range<Int>](), 0, 0)
        var (at, used, room) = (0, 0, max(4, letters))
        for letter in text {
            let wide = letter.columns
            // A blank that has no room hangs over the end, and does not begin a row.
            if used + wide > room, at > from, letter != " " {
                let end = blank > from ? blank : at
                rows.append(from..<end)
                used = blank > from ? columns(text, end..<at) : 0
                (from, blank, room) = (end, 0, max(4, letters - 2))
            }
            (at, used) = (at + letter.utf8.count, used + wide)
            if letter == " ", used * 3 >= room * 2 { blank = at }
        }
        rows.append(from..<at)
        return rows
    }

    private static func columns(_ text: String, _ range: Range<Int>) -> Int {
        guard !range.isEmpty else { return 0 }
        let start = text.utf8.index(text.startIndex, offsetBy: range.lowerBound)
        return text[start..<text.utf8.index(start, offsetBy: range.count)].reduce(0) { $0 + $1.columns }
    }
}
