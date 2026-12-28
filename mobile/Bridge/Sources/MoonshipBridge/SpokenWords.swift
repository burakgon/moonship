import Foundation

/// What becomes of what a person said before it stands in a field: sounds made while thinking are
/// left out, a space comes where a word would touch a word, and a sentence begins with a capital.
/// The rules of the window (`app/voice/words.rs`), with its cases.
///
/// Ported in part from Orca (MIT): `src/shared/speech/dictation/` `dictation-filler-words.ts` and
/// `dictation-transcript-spacing.ts`; and from T3 Code (MIT):
/// `apps/server/src/speech/fillerWords.ts`.
public enum SpokenWords {
    /// A sound made while thinking, as the runs of letters it is made of: each letter, and how few
    /// of it there may be (0: none at all).
    private typealias Filler = [(letter: Character, least: Int)]

    /// Of every language: uh, uhm, umm, erm, hm, mmm.
    private static let any: [Filler] = [
        [("u", 1), ("h", 1), ("m", 0)], [("u", 1), ("m", 2)], [("e", 1), ("r", 1), ("m", 1)], [("h", 1), ("m", 1)],
        [("m", 3)],
    ]
    private static let own: [String: [Filler]] = [
        // um, er
        "en": [[("u", 1), ("m", 1)], [("e", 1), ("r", 1)]],
        // ıı, ııı, eee, ım, hım
        "tr": [[("ı", 2)], [("e", 3)], [("ı", 1), ("m", 1)], [("h", 1), ("ı", 1), ("m", 1)]],
        // äh, ähm
        "de": [[("ä", 1), ("h", 1), ("m", 0)]],
        // euh
        "fr": [[("e", 1), ("u", 1), ("h", 1)]],
    ]

    /// The language of a tag, without its country: "tr" of `tr-TR`.
    public static func language(_ tag: String) -> String {
        tag.prefix { $0 != "-" && $0 != "_" }.lowercased()
    }

    /// Whether a word without its punctuation is only a sound made while thinking, in the language
    /// of the tag `language`.
    static func isFiller(_ word: some StringProtocol, _ language: String) -> Bool {
        guard !word.isEmpty, word.allSatisfy(\.isLetter) else { return false }
        var runs: Filler = []
        for letter in String(word).lowercased(with: Locale(identifier: language)) {
            if runs.last?.letter == letter { runs[runs.count - 1].least += 1 } else { runs.append((letter, 1)) }
        }
        return (any + (own[Self.language(language)] ?? [])).contains { filler in
            var at = 0
            for (letter, least) in filler {
                if at < runs.count, runs[at].letter == letter, runs[at].least >= max(least, 1) {
                    at += 1
                } else if least > 0 {
                    return false
                }
            }
            return at == runs.count
        }
    }

    /// A word of what was said, with the punctuation before it and after it.
    private struct Token {
        let before: Substring
        let word: Substring
        let after: Substring
        var whole: String { String(before + word + after) }

        init(_ piece: Substring) {
            let start = piece.firstIndex { $0.isLetter || $0.isNumber } ?? piece.endIndex
            let end = piece.lastIndex { $0.isLetter || $0.isNumber }.map(piece.index(after:)) ?? start
            before = piece[..<start]
            word = piece[start..<end]
            after = piece[end...]
        }
    }

    /// On one line: what a recognizer breaks is no line of its person's.
    private static func tokens(_ text: String) -> [Token] {
        text.split { character in
            character.isWhitespace || character.unicodeScalars.allSatisfy { $0.properties.generalCategory == .control }
        }
        .map(Token.init)
    }

    /// What was said, without its fillers: each is left out with the comma after it, unless it asks
    /// or wonders ("hm?"); one in capitals was said on purpose. A sentence that began with one
    /// begins with a capital still.
    public static func withoutFillers(_ text: String, language: String) -> String {
        var out: [String] = []
        var capital = false
        for (at, token) in tokens(text).enumerated() {
            let asks = token.after.contains { "?!".contains($0) }
            let shouted = token.word.count > 1 && !token.word.contains(where: \.isLowercase)
            if token.before.isEmpty, !asks, !shouted, isFiller(token.word, language) {
                // The sentence's first word: the next begins it now.
                let first = at == 0 || out.last?.last.map { ".!?".contains($0) } == true
                capital = capital || first && token.word.first?.isUppercase == true
                // What ends a sentence stays with the word before.
                let ends = token.after.filter { ".…".contains($0) }
                if !ends.isEmpty, !out.isEmpty { out[out.count - 1] += ends }
                continue
            }
            out.append(capital ? capitalized(token.whole, language: language) : token.whole)
            capital = false
        }
        return out.joined(separator: " ")
    }

    /// `words` with a capital at their beginning, as their language writes it.
    static func capitalized(_ words: String, language: String) -> String {
        words.prefix(1).uppercased(with: Locale(identifier: language)) + words.dropFirst()
    }

    /// Written without spaces between words: Chinese, Japanese and Korean.
    private static func isSpaceless(_ character: Character) -> Bool {
        switch character.unicodeScalars.first?.value ?? 0 {
        case 0x3000...0x303f, 0x3040...0x30ff, 0x3400...0x4dbf, 0x4e00...0x9fff, 0xac00...0xd7af, 0xf900...0xfaff,
            0xff00...0xffef:
            true
        default: false
        }
    }

    private static let opens = "([{“‘«", closes = ",.;:!?%)]}”’»…"

    /// What goes before and after words said, where they land behind `before` and in front of
    /// `after`: a space where a word would touch a word, none by a space already there, before what
    /// closes or follows, after what opens, or in writing without spaces.
    static func spacing(_ before: Character?, _ said: String, _ after: Character?) -> (lead: String, trail: String) {
        guard let first = said.first, let last = said.last else { return ("", "") }
        var (lead, trail) = ("", "")
        if let before, !before.isWhitespace, !opens.contains(before), !"\"'/@#".contains(before), !isSpaceless(before),
            !isSpaceless(first), !closes.contains(first)
        {
            lead = " "
        }
        if let after, !after.isWhitespace, !closes.contains(after), !"\"'".contains(after), !isSpaceless(after),
            !isSpaceless(last), !opens.contains(last)
        {
            trail = " "
        }
        return (lead, trail)
    }

    /// Whether a sentence begins behind `before`.
    static func beginsSentence(_ before: some StringProtocol) -> Bool {
        guard let last = before.last(where: { !$0.isWhitespace || $0.isNewline }) else { return true }
        return last.isNewline || ".!?…".contains(last)
    }
}

/// A field's words and what is marked in it, counted in characters; nothing marked is its caret.
public struct SpokenField: Equatable, Sendable {
    public var text: String
    public var selection: Range<Int>

    public init(_ text: String, _ selection: Range<Int>? = nil) {
        self.text = text
        self.selection = selection ?? text.count..<text.count
    }
}

/// Where what is heard lands in a field while its person goes on writing there: at the caret as it
/// began, and from then on wherever those words are. What the person changed of them is theirs, and
/// only what comes after it is put there.
public struct SpokenLanding {
    private var at: Int
    /// What stands there of it, with the spaces around it.
    private var put: [Character] = []
    private var trail = 0
    /// The whole field as this left it.
    private var left: [Character]
    /// So many of the words that are heard are the person's already.
    private var taken = 0
    private var heard = 0
    /// Something of what was said stands in the field.
    public private(set) var any = false

    /// What is marked in the field stays as it is: the words come after it.
    public init(_ field: SpokenField) {
        left = Array(field.text)
        at = min(max(field.selection.upperBound, 0), left.count)
    }

    /// The field with all `words` that were heard so far, in the language of the tag `language`;
    /// nil where it has them already.
    public mutating func put(_ words: String, language: String, in field: SpokenField) -> SpokenField? {
        var text = Array(field.text)
        follow(text)
        let all = words.split(separator: " ")
        heard = all.count
        var said = all.dropFirst(taken).joined(separator: " ")
        if !language.isEmpty, SpokenWords.beginsSentence(String(text[..<at])) {
            said = SpokenWords.capitalized(said, language: language)
        }
        let to = at + put.count
        let (lead, behind) = SpokenWords.spacing(
            at > 0 ? text[at - 1] : nil, said, to < text.count ? text[to] : nil)
        let next = Array(lead + said + behind)
        guard next != put else { return nil }
        let caret = at + next.count - behind.count
        func moved(_ one: Int) -> Int {
            if one < at { return one }
            // The caret stands behind the words, unless the person took it elsewhere.
            if one >= to - trail, one <= to { return caret }
            return one > to ? one + next.count - put.count : min(one, caret)
        }
        let (start, end) = (moved(field.selection.lowerBound), moved(field.selection.upperBound))
        text.replaceSubrange(at..<to, with: next)
        put = next
        trail = behind.count
        left = text
        any = any || !said.isEmpty
        return SpokenField(String(text), end == caret ? caret..<caret : min(start, end)..<end)
    }

    /// What stands there is the person's: what is heard from here on comes after it.
    public mutating func settle(_ field: SpokenField) {
        follow(Array(field.text))
        at += put.count - trail
        (put, trail, taken, heard) = ([], 0, 0, 0)
    }

    /// The field without what was put there, and what that was; nil where nothing of it is left.
    public mutating func back(from field: SpokenField) -> (field: SpokenField, words: String)? {
        var text = Array(field.text)
        follow(text)
        guard !put.isEmpty else { return nil }
        let words = String(put).trimmingCharacters(in: .whitespaces)
        let to = at + put.count
        text.removeSubrange(at..<to)
        func moved(_ one: Int) -> Int { one <= at ? one : one >= to ? one - put.count : at }
        let selection = moved(field.selection.lowerBound)..<moved(field.selection.upperBound)
        (put, trail) = ([], 0)
        left = text
        return (SpokenField(String(text), selection), words)
    }

    /// Finds the words again after the person changed the field.
    private mutating func follow(_ now: [Character]) {
        guard now != left else { return }
        let most = min(now.count, left.count)
        var head = 0
        while head < most, now[head] == left[head] { head += 1 }
        var tail = 0
        while tail < most - head, now[now.count - 1 - tail] == left[left.count - 1 - tail] { tail += 1 }
        let to = left.count - tail
        let grown = now.count - left.count
        if to <= at {
            at += grown
        } else if head < at + put.count {
            at = min(max(max(at + put.count, to) + grown, 0), now.count)
            (put, trail, taken) = ([], 0, heard)
        }
        left = now
    }
}
