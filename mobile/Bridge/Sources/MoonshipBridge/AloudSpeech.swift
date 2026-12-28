import Foundation

/// A stretch of a text of an answer, in UTF-16: the text by its path, the number of its block, of an item in
/// that, of a cell.
public struct AloudPlace: Equatable, Sendable {
    public let path: [Int]
    public let from, to: Int

    public init(path: [Int], from: Int, to: Int) { (self.path, self.from, self.to) = (path, from, to) }
}

/// What is said of an answer that is read aloud, and where each word of it was written: its words as they are
/// shown, a file by its name and its line, an address by what it leads to, a table row by row, and of code how
/// long it is. A voice is given the sentences of `parts`, each with its language; the word it says is lit where
/// `written` finds it, and a press on a word reads on from where `said` finds that.
///
/// The rules, and the cases of the tests, are those of `crates/moonship/src/chat/aloud.rs`, most of them T3
/// Code's `readAloud.ts` under the MIT License: see LICENSE-T3CODE.
public struct AloudSpeech: Sendable {
    /// A heading, a paragraph, a row or a block of code: where it is said, and the texts it was written in.
    public struct Said: Equatable, Sendable {
        public let from, to: Int
        public let paths: [[Int]]
    }

    /// A sentence of what is said, for a voice of its language, as voices are asked for it, "tr"; none where
    /// nothing tells.
    public struct Part: Equatable, Sendable {
        public let from, to: Int
        public let language: String?
    }

    /// A stretch of what is said. `same`: letter for letter as it was written; else all of it stands for all of
    /// that, as a key's name does for its sign.
    fileprivate struct Run: Sendable {
        let at: Int
        var long: Int
        let path, from: Int
        var to: Int
        var same: Bool
    }

    /// A line for each heading, paragraph, item and row, which ends as a sentence does: a voice reads the end of
    /// a line as a blank.
    private let units: Units
    /// Where its letters were written, but those of the words that are only said, as the "line" before a
    /// number is; and the texts they were written in.
    private let runs: [Run]
    private let paths: [[Int]]
    public let blocks: [Said]
    /// The language of most of it.
    public let language: String?

    public var isEmpty: Bool { blocks.isEmpty }
    public var text: String { units.spelt }
    public func words(_ from: Int, _ to: Int) -> String { units.spelt(from..<to) }

    /// The most letters a voice is given at once.
    private static let part = 3500

    /// What is said of an answer that reads as these blocks, and is whole. `isOpen`: whether a part of it that folds
    /// is, by its way among the blocks, where its person opened or shut it.
    public init(_ all: [MarkdownBlock], isOpen: (_ path: [Int]) -> Bool? = { _ in nil }) {
        let blocks = Self.without(folded: all, [], isOpen)
        var prose = ""
        Self.prose(blocks, into: &prose)
        let language = AloudLanguages.of(prose)
        var telling = Telling(words: .of(language))
        telling.blocks(blocks, [])
        (units, runs, paths) = (telling.text, telling.runs, telling.paths)
        (self.blocks, self.language) = (telling.said, language)
    }

    /// The blocks without what is folded away, each where it was.
    private static func without(
        folded blocks: [MarkdownBlock], _ outer: [Int], _ isOpen: ([Int]) -> Bool?
    ) -> [MarkdownBlock] {
        blocks.enumerated().map { at, block in
            let path = outer + [at]
            switch block {
            case .quote(let inside): return .quote(without(folded: inside, path, isOpen))
            case .callout(let of, let inside): return .callout(of, without(folded: inside, path, isOpen))
            case .folded(let title, let open, let inside):
                let shown = isOpen(path) ?? open ? without(folded: inside, path + [1], isOpen) : []
                return .folded(title: title, open: open, blocks: shown)
            case .list(let ordered, let start, var items):
                for n in items.indices { items[n].blocks = without(folded: items[n].blocks, path + [n], isOpen) }
                return .list(ordered: ordered, start: start, items: items)
            case .notes(var notes):
                for n in notes.indices { notes[n].blocks = without(folded: notes[n].blocks, path + [n], isOpen) }
                return .notes(notes)
            default: return block
            }
        }
    }

    /// The words of an answer that tell its language: all but code.
    private static func prose(_ blocks: [MarkdownBlock], into out: inout String) {
        func add(_ spans: [MarkdownSpan]) {
            for span in spans where !span.code && !span.note && span.formula == nil { out += span.text }
            out += "\n"
        }
        for block in blocks {
            switch block {
            case .paragraph(let spans), .heading(_, let spans): add(spans)
            case .table(_, let head, let rows): for cell in head + rows.joined() { add(cell) }
            case .quote(let inside), .callout(_, let inside): prose(inside, into: &out)
            case .folded(let title, _, let inside):
                add(title)
                prose(inside, into: &out)
            case .notes(let notes): for note in notes { prose(note.blocks, into: &out) }
            case .list(_, _, let items): for item in items { prose(item.blocks, into: &out) }
            case .code, .formula, .rule, .page, .pictures: break
            }
        }
    }

    /// Where what is said there was written: nowhere for words that are only said.
    public func written(_ from: Int, _ to: Int) -> [AloudPlace] {
        var (low, high) = (0, runs.count)
        while low < high {
            let middle = (low + high) / 2
            if runs[middle].at + runs[middle].long <= from { low = middle + 1 } else { high = middle }
        }
        var all = [AloudPlace]()
        for run in runs[low...].prefix(while: { $0.at < to }) {
            let path = paths[run.path]
            var (first, last) = (run.from, run.to)
            if run.same {
                first += max(0, from - run.at)
                last -= max(0, run.at + run.long - to)
            }
            if let one = all.last, one.path == path {
                all[all.count - 1] = AloudPlace(path: path, from: min(one.from, first), to: max(one.to, last))
            } else {
                all.append(AloudPlace(path: path, from: first, to: last))
            }
        }
        return all
    }

    /// The block that is said there.
    public func block(at place: Int) -> Said? { blocks.first { $0.to > place }.flatMap { $0.from <= place ? $0 : nil } }

    /// Where what was written at a place of a text is said, or what comes next in its block: the word there, or
    /// all that is said of the block where none of its words was written there or after. Nothing where the text
    /// is none that is said.
    public func said(of path: [Int], at offset: Int) -> Int? {
        guard let block = blocks.first(where: { $0.paths.contains(path) }), let order = block.paths.firstIndex(of: path)
        else { return nil }
        let own = runs.filter { $0.at >= block.from && $0.at < block.to }
        let here = own.filter { paths[$0.path] == path && $0.to > offset }
            .min { max($0.from, offset) < max($1.from, offset) }
        let next = own.first { (block.paths.firstIndex(of: paths[$0.path]) ?? 0) > order }
        guard let run = here ?? next else { return block.from }
        let said = run.same && here != nil ? run.at + max(0, offset - run.from) : run.at
        return max(AloudSentences.word(units, at: said).lowerBound, block.from)
    }

    /// The sentences that are left to say from a place on, which may be within the first of them: each of one
    /// line and in one language, and in pieces where it is longer than a voice takes.
    public func parts(from: Int = 0) -> [Part] {
        var (parts, began) = ([Part](), 0)
        for line in units.split(omittingEmptySubsequences: false, whereSeparator: { $0.is("\n") }) {
            let line = Units(line)
            var last = 0
            for end in AloudSentences.ends(line) {
                // After "e.g." the sentence goes on.
                if end < line.count, line[end].isLow { continue }
                let sentence = Units(line[last..<end]).endTrimmed
                let (first, to) = (max(began + last, from), began + last + sentence.count)
                last = end
                guard first < to else { continue }
                let language = AloudLanguages.of(sentence: sentence.spelt, in: language)
                for piece in AloudSentences.split(Units(units[first..<to]), most: Self.part) {
                    parts.append(Part(from: first + piece.lowerBound, to: first + piece.upperBound, language: language))
                }
            }
            began += line.count + 1
        }
        return parts
    }
}

/// A letter that is said, and where it was written: nowhere where it ends as it begins.
private struct Letter {
    let sign: UInt16
    let path, from, to: Int

    var isOnlySaid: Bool { from == to }
    var blank: Letter { Letter(sign: 32, path: path, from: from, to: to) }
}

private struct Telling {
    /// What is said in place of something shown, in the answer's language.
    let words: AloudWords
    var text = Units()
    var runs = [AloudSpeech.Run]()
    var paths = [[Int]]()
    var said = [AloudSpeech.Said]()

    init(words: AloudWords) { self.words = words }

    /// A line of an answer this long was broken only because it was full.
    private static let full = 60
    /// The marks a voice rests at, before which no blank stands that was put in.
    private static let rests: Signs = ",.;:!?…"
    private static let plain: Signs = " =+-*/<>().,'"

    /// The number of a text.
    private mutating func number(_ path: [Int]) -> Int {
        paths.append(path)
        return paths.count - 1
    }

    mutating func blocks(_ all: [MarkdownBlock], _ outer: [Int]) {
        for (at, block) in all.enumerated() {
            let path = outer + [at]
            switch block {
            case .paragraph(let spans), .heading(_, let spans):
                var letters = spoken(spans, number(path), breaks: true)
                unwrap(&letters)
                tell(letters, [path])
            // What a remark is, as `[!NOTE]` says it, is not said, nor is the name of a note.
            case .quote(let inside), .callout(_, let inside): blocks(inside, path)
            case .folded(let title, _, let inside):
                var letters = spoken(title, number(path + [0]), breaks: true)
                unwrap(&letters)
                tell(letters, [path + [0]])
                blocks(inside, path + [1])
            case .notes(let notes): for (number, note) in notes.enumerated() { blocks(note.blocks, path + [number]) }
            case .list(_, _, let items):
                for (number, item) in items.enumerated() { blocks(item.blocks, path + [number]) }
            case .table(_, let head, let rows):
                for (number, cells) in ([head] + rows).enumerated() {
                    row(Array(cells.prefix(head.count)), path + [number])
                }
            case .code(let lang, let text, _, _): code(lang, text, path)
            case .formula(let tex, let written):
                var letters = [Letter]()
                formula(tex, number(path), 0, written.utf16.count, &letters)
                tell(letters, [path])
            case .rule, .page, .pictures: break
            }
        }
    }

    /// The cells of a row, one after the other.
    private mutating func row(_ cells: [[MarkdownSpan]], _ path: [Int]) {
        var letters = [Letter]()
        for (column, cell) in cells.enumerated() {
            let own = spoken(cell, number(path + [column]))
            guard let first = own.firstIndex(where: { !$0.sign.isGap }),
                let last = own.lastIndex(where: { !$0.sign.isGap })
            else { continue }
            if !letters.isEmpty { add(", ", &letters) }
            letters += own[first...last]
        }
        tell(letters, cells.indices.map { path + [$0] })
    }

    /// Code is not read out, letter by letter: only how much there is of it.
    private mutating func code(_ lang: String, _ text: String, _ path: [Int]) {
        let own = Units.of(text)
        let shown = own.endTrimmed
        guard !shown.isEmpty else { return }
        let count = shown.count { $0.is("\n") } + 1
        let said =
            lang == "mermaid"
            ? words.diagram
            : count == 1 ? words.lineOfCode : words.code.replacingOccurrences(of: "{a}", with: "\(count)")
        let number = number(path)
        tell(said.utf16.map { Letter(sign: $0, path: number, from: 0, to: own.count) }, [path])
    }

    private static func isPlain(_ span: MarkdownSpan) -> Bool {
        span.link == nil && !span.code && span.formula == nil && !span.picture
    }

    /// A line break that was meant, until the lines of a paragraph are told apart.
    private static let meant: UInt16 = 11

    private func spoken(_ spans: [MarkdownSpan], _ path: Int, breaks: Bool = false) -> [Letter] {
        var (out, at, from) = ([Letter](), 0, 0)
        // A picture is not said, nor the name of a note: the words around it go on as if it was not there.
        var all = [(span: MarkdownSpan, from: Int, words: Units)]()
        for span in spans {
            var words = Units.of(span.text)
            if breaks { for at in span.breaks where words.indices.contains(at) { words[at] = Self.meant } }
            if !span.picture, !span.badge, !span.note { all.append((span, from, words)) }
            from += words.count
        }
        while at < all.count {
            let first = all[at].span
            var end = at + 1
            // Those of one link, and plain words beside each other, are read as one.
            while end < all.count, first.formula == nil,
                first.link != nil
                    ? all[end].span.link == first.link : Self.isPlain(first) && Self.isPlain(all[end].span)
            {
                end += 1
            }
            var written = Units()
            var letters = [Letter]()
            for one in all[at..<end] {
                written += one.words
                letters += one.words.enumerated().map {
                    Letter(sign: $1, path: path, from: one.from + $0, to: one.from + $0 + 1)
                }
            }
            let begins = all[at].from
            let ends = begins + all[at].words.count
            at = end
            if let tex = first.formula {
                formula(tex, path, begins, ends, &out)
            } else if let link = first.link {
                self.link(link, letters, &out)
            } else if Self.isPlain(first) {
                prose(letters, written, &out)
            } else if let named = AloudNames.file(written.trimmed, code: true) {
                file(named, Array(letters.dropFirst(written.prefix(while: \.isGap).count)), &out)
            } else {
                keys(letters, &out)
            }
        }
        return out
    }

    /// A formula that is a few plain letters is read, any other named.
    private func formula(_ tex: String, _ path: Int, _ from: Int, _ to: Int, _ out: inout [Letter]) {
        let own = Units.of(tex)
        let isRead = own.count <= 12 && own.allSatisfy { $0.isAlpha || $0.isNumeral || Self.plain.has($0) }
        pad(isRead ? tex : words.formula, path, from, to, &out)
    }

    private func link(_ to: String, _ label: [Letter], _ out: inout [Letter]) {
        let said = withoutPictures(label)
        guard let first = said.first, let last = said.last else { return }
        let written = said.map(\.sign)
        func whole(_ words: String) -> [Letter] {
            words.utf16.map { Letter(sign: $0, path: first.path, from: first.from, to: last.to) }
        }
        if AloudNames.isBare(written.spelt, to: to) {
            pad(AloudNames.address(to, words), first.path, first.from, last.to, &out)
        } else if let named = AloudNames.linked(written, to: to) {
            file(whole(named.name), named.lines.map(whole), &out)
        } else {
            keys(said, &out)
        }
    }

    /// The words of a link without the pictures among them, which are shown there as they were written:
    /// `[![](log.svg) The log](…)`.
    private func withoutPictures(_ label: [Letter]) -> [Letter] {
        let written = label.map(\.sign)
        func find(_ words: String, _ from: Int) -> Int? {
            (from..<max(from, written.count)).first { written.has(words, at: $0) }
        }
        var (out, at) = ([Letter](), 0)
        while let begins = find("![", at), let middle = find("](", begins), let ends = find(")", middle) {
            out += label[at..<begins]
            at = ends + 1
        }
        return out + label[at...]
    }

    /// A file by its name and its lines, where its path has them.
    private func file(_ file: AloudNames.Named, _ written: [Letter], _ out: inout [Letter]) {
        self.file(Array(written[file.name]), file.lines.map { Array(written[$0]) }, &out)
    }

    private func file(_ name: [Letter], _ lines: [[Letter]], _ out: inout [Letter]) {
        out += name
        guard let first = lines.first, let last = lines.last else { return }
        add(" ", &out)
        var rest = Substring(lines.count == 1 ? words.line : words.lines)
        while let at = rest.firstIndex(of: "{") {
            add(rest[..<at], &out)
            out += rest[at...].hasPrefix("{a}") ? first : last
            rest = rest[at...].dropFirst(3)
        }
        add(rest, &out)
    }

    /// Plain words, without what only marks: a file by its name, keys by theirs.
    private func prose(_ letters: [Letter], _ written: Units, _ out: inout [Letter]) {
        var (said, at) = ([Letter](), 0)
        while at < written.count {
            let silent = AloudNames.silent(written, at)
            if silent > 0 {
                at += silent
                continue
            }
            if let entity = AloudNames.entity(written, at) {
                said.append(
                    Letter(
                        sign: entity.letter, path: letters[at].path, from: letters[at].from,
                        to: letters[at + entity.long - 1].to))
                at += entity.long
                continue
            }
            if at == 0 || AloudNames.beforeAPath(written[at - 1]), !AloudNames.beforeAPath(written[at]) {
                let word = AloudNames.path(in: written, from: at)
                if !word.isEmpty, let named = AloudNames.file(word, code: false) {
                    keys(said, &out)
                    said = []
                    file(named, Array(letters[at..<(at + word.count)]), &out)
                    at += word.count
                    continue
                }
            }
            said.append(letters[at])
            at += 1
        }
        keys(said, &out)
    }

    /// The lines of a paragraph are lines of their own, as they are shown; but a sentence that only had no more
    /// room on one goes on in the next.
    private func unwrap(_ letters: inout [Letter]) {
        var from = 0
        for at in letters.indices where letters[at].sign.is("\n") || letters[at].sign == Self.meant {
            if letters[at].sign == Self.meant {
                letters[at] = Letter(sign: 10, path: letters[at].path, from: letters[at].from, to: letters[at].to)
                from = at + 1
                continue
            }
            let line = letters[from..<at].map(\.sign).endTrimmed
            let isSmall = at + 1 < letters.count && letters[at + 1].sign.isLow
            if !line.isEmpty, isSmall || at - from >= Self.full, !AloudSentences.ended(line) {
                letters[at] = letters[at].blank
            }
            from = at + 1
        }
    }

    /// Words that are only said.
    private func add(_ words: some StringProtocol, _ out: inout [Letter]) {
        out += words.utf16.map { Letter(sign: $0, path: 0, from: 0, to: 0) }
    }

    /// Words that stand for all that was written there, apart from the others.
    private func pad(_ words: String, _ path: Int, _ from: Int, _ to: Int, _ out: inout [Letter]) {
        add(" ", &out)
        out += words.utf16.map { Letter(sign: $0, path: path, from: from, to: to) }
        add(" ", &out)
    }

    /// The same with the signs of keys by their names.
    private func keys(_ letters: [Letter], _ out: inout [Letter]) {
        let written = letters.map(\.sign)
        var at = 0
        while at < letters.count {
            let long = AloudNames.keys(written, at)
            if long == 0 {
                out.append(letters[at])
                at += 1
                continue
            }
            for key in letters[at..<(at + long)] {
                pad(AloudNames.key(key.sign, words), key.path, key.from, key.to, &out)
            }
            at += long
        }
    }

    /// Says the lines of a block that was written in the texts of these paths: one blank between two words, and
    /// an end where a line has none.
    private mutating func tell(_ letters: [Letter], _ paths: [[Int]]) {
        var began: Int?
        for line in letters.split(whereSeparator: { $0.sign.is("\n") }) {
            let said = spacedOnce(Array(line))
            guard !said.isEmpty else { continue }
            if !text.isEmpty { text.append(10) }
            let start = text.count
            began = began ?? start
            for letter in said { push(letter) }
            if !AloudSentences.ended(Units(text[start...])) { text.append(46) }
        }
        if let began { said.append(.init(from: began, to: text.count, paths: paths)) }
    }

    private func spacedOnce(_ line: [Letter]) -> [Letter] {
        var said = [Letter]()
        for (n, one) in line.enumerated() {
            let letter = one.sign.isGap ? one.blank : one
            let blank = said.last.flatMap { $0.sign == 32 ? $0 : nil }
            if let blank, letter.sign == 32 {
                // The one that was written there stays.
                if blank.isOnlySaid { said[said.count - 1] = letter }
                continue
            }
            if let blank, blank.isOnlySaid, Self.rests.has(letter.sign) {
                let isLast = n + 1 >= line.count || line[n + 1].sign.isGap
                let rested = said.count > 1 && Self.rests.has(said[said.count - 2].sign)
                if isLast, !rested { said.removeLast() }
            }
            said.append(letter)
        }
        if said.last?.sign == 32 { said.removeLast() }
        return Array(said.drop { $0.sign == 32 })
    }

    private mutating func push(_ letter: Letter) {
        let at = text.count
        text.append(letter.sign)
        guard !letter.isOnlySaid else { return }
        let same = letter.to - letter.from == 1
        if let run = runs.last, run.at + run.long == at, run.path == letter.path {
            if run.same, same, run.to == letter.from {
                runs[runs.count - 1].long += 1
                runs[runs.count - 1].to = letter.to
                return
            }
            if run.from == letter.from, run.to == letter.to {
                runs[runs.count - 1].long += 1
                runs[runs.count - 1].same = false
                return
            }
        }
        runs.append(.init(at: at, long: 1, path: letter.path, from: letter.from, to: letter.to, same: same))
    }
}
