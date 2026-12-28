import Foundation

/// Letters as a voice counts them, in UTF-16.
typealias Units = [UInt16]

/// Some letters, each a unit of UTF-16 by itself.
struct Signs: ExpressibleByStringLiteral, Sendable {
    private let all: Set<UInt16>
    init(stringLiteral letters: String) { all = Set(letters.utf16) }
    func has(_ unit: UInt16) -> Bool { all.contains(unit) }
}

extension UInt16 {
    /// The half of a sign that is made of two is none of these.
    private var letter: Unicode.Scalar? { Unicode.Scalar(self) }
    var isGap: Bool { letter?.properties.isWhitespace == true }
    var isAlpha: Bool { letter?.properties.isAlphabetic == true }
    var isLow: Bool { letter?.properties.isLowercase == true }
    var isControl: Bool { letter?.properties.generalCategory == .control }
    var isNumeral: Bool { (48...57).contains(self) }
    var isLatin: Bool { (65...90).contains(self) || (97...122).contains(self) }
    func `is`(_ sign: Unicode.Scalar) -> Bool { UInt32(self) == sign.value }
}

extension [UInt16] {
    static func of(_ words: String) -> Units { Units(words.utf16) }
    var spelt: String { String(decoding: self, as: UTF16.self) }
    func spelt(_ part: Range<Int>) -> String { String(decoding: self[part], as: UTF16.self) }

    /// Whether these stand there.
    func has(_ words: String, at place: Int) -> Bool {
        let words = words.utf16
        return place >= 0 && place + words.count <= count && self[place..<(place + words.count)].elementsEqual(words)
    }

    /// Without the blanks at its end, and at both.
    var endTrimmed: Units { Units(self[..<((lastIndex { !$0.isGap } ?? -1) + 1)]) }
    var trimmed: Units { Units(endTrimmed.drop { $0.isGap }) }
}

/// Where sentences end, and words, in the scripts that voices read. The rules, and the cases of the tests,
/// are those of `crates/moonship/src/chat/aloud/sentences.rs`, most of them T3 Code's `readAloud.ts` under
/// the MIT License: see LICENSE-T3CODE.
enum AloudSentences {
    /// The marks a line may end with as a sentence does.
    private static let last: Signs = ".!?؟۔।॥…:;。！？：；"
    /// Those that end a sentence where a blank comes after.
    private static let spaced: Signs = ".!?۔।॥"
    /// Those of Chinese and Japanese, after which none comes.
    private static let close: Signs = "。！？"
    /// The question mark of Arabic, after which one may be left out.
    private static let arabic: Unicode.Scalar = "؟"
    /// What closes after them: quotes and brackets.
    private static let closers: Signs = "\"'”’“)]）」』"
    private static let narrow: Signs = " \u{a0}\u{202f}"
    private static let afterFrench: Signs = "\"'”’)]"
    private static let anyOfChina: Signs = "\"'”’）」』"
    private static let onlyOfChina: Signs = "”’）」』"
    private static let onlyOfArabic: Signs = "”’)]"
    private static let anyOfWord: Signs = "\"'”’)]）」』"
    private static let onlyOfWord: Signs = "”’)]）」』"
    private static let none: Signs = ""

    private static func has(_ text: Units, _ at: Int, _ signs: Signs) -> Bool { at < text.count && signs.has(text[at]) }

    private static func closed(_ text: Units, _ from: Int) -> Int {
        var at = from
        while has(text, at, closers) { at += 1 }
        return french(text, at)
    }

    /// The closing quote of French, with a blank before it or without, and what closes after that.
    private static func french(_ text: Units, _ at: Int) -> Int {
        var after = at
        while has(text, after, narrow) { after += 1 }
        guard after < text.count, text[after].is("»") else { return at }
        after += 1
        while has(text, after, afterFrench) { after += 1 }
        return after
    }

    /// One mark that closes, of `any` kind, then `only` those that cannot open: a second straight quote may
    /// open the next sentence.
    private static func closedOnce(_ text: Units, _ from: Int, any: Signs, only: Signs) -> Int {
        guard has(text, from, any) else { return from }
        var at = from + 1
        while has(text, at, only) { at += 1 }
        return at
    }

    private static func blanks(_ text: Units, _ from: Int) -> Int {
        var at = from
        while at < text.count, text[at].isGap { at += 1 }
        return at
    }

    /// Where the sentence ends that the mark there may end, with what closes after it; `now` where the next
    /// one may begin right there, without a blank.
    private static func end(_ text: Units, _ at: Int) -> (at: Int, now: Bool)? {
        let sign = text[at]
        if close.has(sign) { return (closedOnce(text, at + 1, any: anyOfChina, only: onlyOfChina), true) }
        if sign.is(arabic) {
            return (french(text, closedOnce(text, at + 1, any: afterFrench, only: onlyOfArabic)), true)
        }
        return spaced.has(sign) ? (closed(text, at + 1), false) : nil
    }

    /// Whether a line ends as a sentence does.
    static func ended(_ line: Units) -> Bool {
        (max(0, line.count - 16)..<line.count).contains { last.has(line[$0]) && closed(line, $0 + 1) == line.count }
    }

    /// Where each sentence of a text ends, after the blanks that follow it; the last is where the text does.
    static func ends(_ text: Units) -> [Int] {
        var (all, at, last) = ([Int](), 0, 0)
        while at < text.count {
            var next: Int?
            if text[at].is("\n") {
                next = at + 1
            } else if let mark = end(text, at), mark.now || mark.at < text.count && text[mark.at].isGap {
                next = blanks(text, mark.at)
            }
            guard let next else {
                at += 1
                continue
            }
            if next < text.count, text[last..<next].contains(where: { !$0.isGap }) {
                all.append(next)
                last = next
            }
            at = next
        }
        return all + [text.count]
    }

    /// A text in pieces of at most `most` letters, each up to the end of a sentence, or of a word where one is
    /// longer.
    static func split(_ text: Units, most: Int) -> [Range<Int>] {
        let to = text.endTrimmed.count
        var pieces = [Range<Int>]()
        var from = min(blanks(text, 0), to)
        while to - from > most {
            var (cut, at) = (from, from)
            while at < from + most {
                guard let mark = end(text, at), case let blank = mark.at >= text.count || text[mark.at].isGap,
                    blank || mark.now && !text[at].is(arabic)
                else {
                    at += 1
                    continue
                }
                if mark.at <= from + most { cut = mark.at }
                at = mark.at
            }
            if cut == from {
                cut = ((from + 1)..<(from + most)).last { text[$0].is(" ") } ?? (from + most)
            }
            // Not between the two halves of one sign.
            if cut < to, cut > from + 1, UTF16.isTrailSurrogate(text[cut]) { cut -= 1 }
            var stop = cut
            while stop > from, text[stop - 1].isGap { stop -= 1 }
            pieces.append(from..<stop)
            from = min(blanks(text, cut), to)
        }
        if from < to { pieces.append(from..<to) }
        return pieces
    }

    /// The word at a place of a text, or the next: from blank to blank, and in Chinese, Japanese and Arabic
    /// also to where a sentence ends.
    static func word(_ text: Units, at place: Int) -> Range<Int> {
        let at = blanks(text, min(max(0, place), text.count))
        var (from, to) = (at, at)
        while from > 0, !text[from - 1].isGap { from -= 1 }
        while to < text.count, !text[to].isGap { to += 1 }
        let word = Units(text[from..<to])
        func ends(_ sign: UInt16) -> Bool { close.has(sign) || sign.is(arabic) }
        var first = 0
        while first < word.count {
            var last = first
            while last < word.count, !ends(word[last]) { last += 1 }
            while last < word.count, ends(word[last]) { last += 1 }
            let any = last > first && ends(word[last - 1]) ? anyOfWord : none
            last = closedOnce(word, last, any: any, only: onlyOfWord)
            if from + last > at { return (from + first)..<(from + last) }
            first = last
        }
        return from..<to
    }
}
