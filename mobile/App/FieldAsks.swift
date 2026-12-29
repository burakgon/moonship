import SwiftUI

// What is being named where one writes, wherever in the words that is: a command after a "/", and a file, or
// what else a message can name, after an "@". A name goes on past its blanks for as long as something is called
// so. The window asks alike (`app/talk/composer.rs`, `named_on.rs`).
//
// When a name goes on past a blank and when it ends are as in T3 Code's `triggerContinuation.ts`, with cases of
// its test, under the MIT License: see LICENSE-T3CODE.

struct FieldAsk: Hashable {
    enum Sort {
        /// After an "@" that begins a word.
        case name
        /// After the "/" that begins the words.
        case command
        /// After a "/" that begins a word further on: what the agent can be told of within a message.
        case within
        /// After a ":" that begins a word: a skill, whose own words go there.
        case skill
    }

    let sort: Sort
    /// Where its sign is, in UTF-16.
    let at: Int
    /// What was written after the sign, up to the caret.
    let typed: String

    var caret: Int { at + 1 + typed.utf16.count }
    /// The name goes on past a blank, or is written in quotes.
    var isLong: Bool { typed.contains(where: \.isWhitespace) }
    /// What is looked for: a name with a blank may have been begun in quotes.
    var wanted: String { sort == .name && typed.hasPrefix("\"") ? String(typed.dropFirst()) : typed }

    /// `chosen` in the place of what was written for it, with a blank to write on behind; with nothing, what was
    /// written goes, and one of the two blanks around it. What stands behind the caret in the same word is of
    /// the name where the chosen one has it there.
    func put(_ chosen: String, in text: String) -> FieldEdit {
        let all = Array(text.utf16)
        var end = min(caret, all.count)
        let next = all[end...].firstIndex { $0.isBlank } ?? all.count
        var word = end..<next
        while !word.isEmpty, Self.ends.contains(all[word.upperBound - 1]) { word = word.dropLast() }
        let whole = FieldAsk.folded(wanted + all.words(word))
        if !word.isEmpty, chosen.isEmpty || FieldAsk.folded(chosen).contains(whole) { end = word.upperBound }
        if typed.hasPrefix("\""), end < all.count, all[end] == .quote { end += 1 }
        // The blank that stands behind it already is the one to write on.
        let hasBlank = end < all.count && all[end] == .space
        guard !chosen.isEmpty else {
            let isBegin = at == 0 || all[at - 1].isBlank
            return FieldEdit(cut: at..<(hasBlank && isBegin ? end + 1 : end), words: "", caret: at)
        }
        let isEnd = end < all.count && Self.ends.contains(all[end])
        let words = chosen + (hasBlank || isEnd ? "" : " ")
        return FieldEdit(cut: at..<end, words: words, caret: at + words.utf16.count + (hasBlank ? 1 : 0))
    }

    /// The same sign with the same words behind it, where it is by now: others may have been written before it.
    func found(in text: String) -> FieldAsk? {
        let all = Array(text.utf16)
        func stands(_ place: Int) -> Bool {
            let end = place + caret - at
            guard end <= all.count, all.words(place + 1..<end) == typed, all[place] == sign else { return false }
            return (place == 0 || all[place - 1].isBlank) && (end == all.count || !all[end].isWord)
        }
        return stands(at) ? self : all.indices.first(where: stands).map { FieldAsk(sort: sort, at: $0, typed: typed) }
    }

    private var sign: UInt16 {
        switch sort {
        case .name: .at
        case .command, .within: .slash
        case .skill: .colon
        }
    }

    private static func folded(_ words: String) -> String { CommandSearch.normalize(words) }

    /// What stands before a sign that begins a name, but for a blank, and what ends one.
    fileprivate static let opens = Set("([{\"'“‘«".utf16)
    fileprivate static let ends = Set(",.;:!?)]}\"'”’»…".utf16)
}

/// The same from one letter to the next: what is asked for now, and what of it was closed.
struct FieldAsking {
    private(set) var now: FieldAsk?
    /// What is looked for after an "@", its list in sight or not: where that is, and the words as they were then,
    /// with where the caret was, which is its end.
    private var search: (at: Int, end: Int, text: [UInt16])?
    private var shut: ShutWord?

    /// Another letter was written, or the caret went elsewhere; `caret` is nil where something is marked. Nothing
    /// is asked for in a block of code, nor where the name is whole, as those of `names` are, nor for a command in
    /// a line to run. `goesOn`: whether something has these words in its name.
    mutating func follow(
        _ text: String, at caret: Int?, isLine: Bool = false, names: FieldNames, goesOn: (String) -> Bool
    ) {
        shut = shut?.moved(to: text)
        let all = Array(text.utf16)
        var ask = caret.flatMap { $0 <= all.count ? direct(all, $0) ?? further(all, $0, goesOn) : nil }
        if let one = ask {
            let isAway = isLine && one.sort != .name || FieldLists.inCode(text, at: one.caret)
            if isAway || isWhole(one, in: text, all, names) { ask = nil }
        }
        search = ask.flatMap { $0.sort == .name ? (at: $0.at, end: $0.caret, text: all) : nil }
        now = ask.flatMap { shut?.at == $0.at ? nil : $0 }
    }

    /// Its list is closed, and none opens again for that sign, however much more of it is written.
    mutating func close(in text: String) {
        guard let now else { return }
        shut = ShutWord(at: now.at, words: text)
        self.now = nil
    }

    /// The word that ends at the caret, where it begins with a sign.
    private func direct(_ all: [UInt16], _ caret: Int) -> FieldAsk? {
        let start = all[..<caret].lastIndex { $0.isBlank }.map { $0 + 1 } ?? 0
        func first(_ sign: UInt16) -> Int? {
            (start..<caret).first { all[$0] == sign && ($0 == start || FieldAsk.opens.contains(all[$0 - 1])) }
        }
        guard let at = first(.at) ?? first(.slash) else { return skill(all, start..<caret) }
        let typed = all[(at + 1)..<caret]
        func ask(_ sort: FieldAsk.Sort) -> FieldAsk { FieldAsk(sort: sort, at: at, typed: all.words(at + 1..<caret)) }
        if all[at] == .at { return ask(.name) }
        if at == 0 { return ask(.command) }
        // A path is no name of a command, and neither is what goes on behind the caret.
        let isName = typed.allSatisfy { $0.isWord || FieldNames.joins.contains($0) }
        return isName && (caret == all.count || all[caret].isBlank || FieldAsk.ends.contains(all[caret]))
            ? ask(.within) : nil
    }

    /// The word at the caret where a ":" begins it and a letter of a name follows: a face, a time and what goes on
    /// behind the caret are none.
    private func skill(_ all: [UInt16], _ word: Range<Int>) -> FieldAsk? {
        guard word.count > 1, all[word.lowerBound] == .colon, all[word.lowerBound + 1].isWord,
            word.upperBound == all.count || all[word.upperBound].isBlank
        else { return nil }
        let typed = word.lowerBound + 1..<word.upperBound
        guard all[typed].allSatisfy({ $0.isWord || FieldNames.joins.contains($0) }) else { return nil }
        return FieldAsk(sort: .skill, at: word.lowerBound, typed: all.words(typed))
    }

    /// The name that was looked for before, past a blank. It is no longer that where the caret went elsewhere, or
    /// where the words are prose.
    private func further(_ all: [UInt16], _ caret: Int, _ goesOn: (String) -> Bool) -> FieldAsk? {
        guard let search, caret > search.at, all.count > search.at, caret == search.end || all != search.text,
            all[...search.at] == search.text[...search.at]
        else { return nil }
        let typed = all.words(search.at + 1..<caret)
        guard let first = typed.first, !first.isWhitespace,
            !typed.contains(where: { $0.isNewline || $0 == "\t" || $0 == "@" }), !Self.isOfLines(typed)
        else { return nil }
        // The bracket it began in is closed.
        if search.at > 0, all[search.at - 1] == UInt16(of: "("),
            typed.count(where: { $0 == ")" }) > typed.count(where: { $0 == "(" })
        {
            return nil
        }
        let ask = FieldAsk(sort: .name, at: search.at, typed: typed)
        return goesOn(Self.finished(ask.wanted)) ? ask : nil
    }

    /// Whether a name ends in lines of its file, as "feed.rs:12" and "feed.rs:12-30" do: it is whole then, and
    /// what follows is no part of it.
    static func isOfLines(_ typed: String) -> Bool {
        let of = /[^:]:[0-9]+(-[0-9]+)?[^\p{L}\p{N}_\/\\]*$/
        return typed.contains(of)
    }

    /// What of a name has its last blank behind it: of these words something must have all for it to go on.
    static func finished(_ typed: String) -> String {
        typed.lastIndex(where: \.isWhitespace).map { String(typed[...$0]) } ?? ""
    }

    private func isWhole(_ ask: FieldAsk, in text: String, _ all: [UInt16], _ names: FieldNames) -> Bool {
        names.pieces(in: text).contains { piece in
            guard piece.at.lowerBound == ask.at else { return false }
            // One that is only just written is not over yet: another may begin so.
            return piece.at.upperBound > ask.caret || ask.isLong || ask.caret < all.count
        }
    }
}

/// A "/" or "@" whose list was closed: where it is, and the words as they stood then, in UTF-16. Nothing is
/// offered for it again until it is written anew.
struct ShutWord: Equatable {
    let at: Int
    let words: String

    /// The same one in the words as they stand `now`: what was written before it moves it. None once it is gone
    /// itself.
    func moved(to now: String) -> ShutWord? {
        if now == words { return self }
        let (before, after) = (Array(words.utf16), Array(now.utf16))
        let head = zip(before, after).prefix { $0 == $1 }.count
        var place = at
        if at >= head {
            let tail = zip(before[head...].reversed(), after[head...].reversed()).prefix { $0 == $1 }.count
            guard at >= before.count - tail else { return nil }
            place += after.count - before.count
        }
        return place < after.count && after[place] == before[at] ? ShutWord(at: place, words: now) : nil
    }
}

/// The words of a field and where one writes in them: both change with a letter, one after the other.
struct FieldPlace: Equatable {
    let words: String
    let caret: TextSelection?

    init(_ words: String, _ caret: TextSelection?) { (self.words, self.caret) = (words, caret) }

    /// What is marked, or the caret, in UTF-16: at the end of the words where that is not known, or was that of
    /// other words.
    var marked: Range<Int> {
        let all = words.utf16
        guard case .selection(let range)? = caret?.indices, range.lowerBound >= all.startIndex,
            range.upperBound <= all.endIndex
        else { return all.count..<all.count }
        let start = all.distance(from: all.startIndex, to: range.lowerBound)
        return start..<start + all.distance(from: range.lowerBound, to: range.upperBound)
    }
}

extension TextSelection {
    /// The caret before that letter of `words`, in UTF-16.
    init(caret: Int, in words: String) {
        self.init(insertionPoint: String.Index(utf16Offset: min(max(caret, 0), words.utf16.count), in: words))
    }
}
