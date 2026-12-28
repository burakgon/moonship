import Foundation

/// A question that came in one piece with what explains it ("Which store should I use? SQLite is
/// there already, but …"), taken apart: what is asked, and what stands under it in plain words.
struct ChatQuestionLead: Equatable {
    let asks, rest: String

    /// As many letters as what is asked has at most; a longer one is no line to begin with.
    private static let most = 160
    /// Marks that reach from what is asked into what follows it: taken apart, neither half would
    /// read as it was meant.
    private static let marks = Set("`$[]*_<>|~")
    private static let closes = Set("?？!！」』”’）)")

    /// nil where it does not begin with a plain question, or has nothing after it but another one.
    init?(_ asked: String) {
        let text = asked.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let end = Self.end(of: text), case let asks = text[..<end], !asks.contains(where: Self.marks.contains),
            // A heading, a list, an open bracket, an address.
            asks.firstMatch(of: /^(?:#|[-+]\s|\d+[.)]\s)|[(（][^)）]*$|:\/\/\S*$/) == nil
        else { return nil }
        // What it goes on with keeps the blanks its own first line begins with, for those of code
        // say something.
        var rest = text[end...].drop { $0 == " " || $0 == "\t" }
        if rest.first?.isNewline == true {
            let blank = rest.prefix(while: \.isWhitespace)
            rest = rest[(blank.lastIndex(where: \.isNewline).map(blank.index(after:)) ?? rest.startIndex)...]
        }
        // The line under a title is no words, and a second question is asked with the first.
        let isSecond = !rest.contains(where: \.isNewline) && ["?", "？"].contains(rest.last)
        guard !isSecond, rest.firstMatch(of: /^\s*(?:=+|-+)\s*(?:\n|$)/) == nil else { return nil }
        (self.asks, self.rest) = (String(asks), String(rest))
    }

    /// Behind the first mark of a question that ends a word on the first line, where something
    /// follows it.
    private static func end(of text: String) -> String.Index? {
        var before: Character?
        for (count, at) in text.indices.enumerated() {
            let one = text[at]
            if count > most || one.isNewline { return nil }
            defer { before = one }
            guard one == "?" || one == "？", let before, !before.isWhitespace, before != "\\" else { continue }
            let next = text.index(after: at)
            guard next < text.endIndex else { return nil }
            // A wide mark has its own room behind it: the words go on right there.
            if text[next].isWhitespace || one == "？" && !closes.contains(text[next]) { return next }
        }
        return nil
    }
}
