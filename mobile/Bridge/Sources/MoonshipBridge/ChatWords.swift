import Foundation

/// The engine's own fixed sentences in the phone's language: whole ones,
/// and those with places (a command, a file, a name). What is not in the
/// table, the agent's own words among them, is shown as it came.
///
/// A key of one place says it `%@`; one of more names them in the order
/// the English says them, `%1$@`, `%2$@`, and its Turkish holds each once,
/// in any order. Each place takes as little as it can, the last the rest;
/// the whole sentence must match. A key whose places are not 1 to n in
/// order, or whose Turkish lacks one or has one twice, is not read
/// (`TURKISH-REVIEW.md`, "Rows of two places", as Android's reader).
public struct ChatWords: Sendable {
    /// A key with places: its words around them, and the phone's words.
    struct Pattern: Sendable {
        /// One more than its places: the words before the first, between
        /// each two, and after the last.
        let pieces: [String]
        /// With `%@` for its one place, `%1$@`… for more.
        let local: String
        let key: String

        /// How long its own words are, to try the longest first.
        var length: Int { pieces.reduce(0) { $0 + $1.count } }

        init?(key: String, local: String) {
            let (pieces, places) = Self.split(key)
            guard let places, !places.isEmpty else { return nil }
            if places == [0] {
                guard pieces.count == 2 else { return nil }
            } else {
                // %1$@ to %n$@, in the order the English says them, and the
                // Turkish holds each once, and no other.
                guard places == Array(1...places.count), let said = Self.split(local).places,
                    said.sorted() == places
                else { return nil }
            }
            self.pieces = pieces
            self.local = local
            self.key = key
        }

        /// The words around the places of `text`, and the places in order:
        /// 0 for `%@`, k for `%k$@`; nil places where both kinds stand.
        static func split(_ text: String) -> (pieces: [String], places: [Int]?) {
            var pieces = [String]()
            var places = [Int]()
            var piece = ""
            var at = text.startIndex
            var bare = false
            var numbered = false
            while at < text.endIndex {
                if text[at] == "%" {
                    let rest = text[text.index(after: at)...]
                    if rest.hasPrefix("@") {
                        pieces.append(piece)
                        piece = ""
                        places.append(0)
                        bare = true
                        at = text.index(at, offsetBy: 2)
                        continue
                    }
                    let digits = rest.prefix { $0.isASCII && $0.isNumber }
                    let after = rest[digits.endIndex...]
                    if !digits.isEmpty, digits.count <= 3, after.hasPrefix("$@"), let n = Int(digits), n > 0 {
                        pieces.append(piece)
                        piece = ""
                        places.append(n)
                        numbered = true
                        at = text.index(after.startIndex, offsetBy: 2)
                        continue
                    }
                }
                piece.append(text[at])
                at = text.index(after: at)
            }
            pieces.append(piece)
            return (pieces, bare && numbered || bare && places.count > 1 ? nil : places)
        }

        /// What each place of `text` holds, where it is this key's sentence:
        /// each but the last as little as it can, the last the rest.
        func places(in text: String) -> [Substring]? {
            guard let first = pieces.first, let last = pieces.last, text.hasPrefix(first), text.hasSuffix(last) else {
                return nil
            }
            let end = text.index(text.endIndex, offsetBy: -last.count)
            var found = [Substring](repeating: "", count: pieces.count - 1)
            func from(_ at: String.Index, place: Int) -> Bool {
                guard at < end else { return false }
                if place == pieces.count - 2 {
                    found[place] = text[at..<end]
                    return true
                }
                let next = pieces[place + 1]
                var stop = text.index(after: at)
                while stop < end {
                    if text[stop...].hasPrefix(next), from(text.index(stop, offsetBy: next.count), place: place + 1) {
                        found[place] = text[at..<stop]
                        return true
                    }
                    stop = text.index(after: stop)
                }
                return false
            }
            guard text.count > length, from(text.index(text.startIndex, offsetBy: first.count), place: 0) else { return nil }
            return found
        }

        /// The phone's words with the places filled, in one pass: what a
        /// place holds is never read as a place itself, only as `told` says
        /// it (a maker or a sender, in the table's words), told too whether
        /// the place begins a sentence or a line after a colon.
        func said(_ places: [Substring], told: (Substring, Bool) -> String = { place, _ in String(place) }) -> String {
            var said = ""
            var at = local.startIndex
            let begins = { said.isEmpty || said.hasSuffix(": ") || said.hasSuffix(". ") }
            while at < local.endIndex {
                if local[at] == "%" {
                    let rest = local[local.index(after: at)...]
                    if rest.hasPrefix("@"), places.count == 1 {
                        let part = told(places[0], begins())
                        said += part
                        at = local.index(at, offsetBy: 2)
                        continue
                    }
                    let digits = rest.prefix { $0.isASCII && $0.isNumber }
                    let after = rest[digits.endIndex...]
                    if !digits.isEmpty, after.hasPrefix("$@"), let n = Int(digits), (1...places.count).contains(n) {
                        let part = told(places[n - 1], begins())
                        said += part
                        at = local.index(after.startIndex, offsetBy: 2)
                        continue
                    }
                }
                said.append(local[at])
                at = local.index(after: at)
            }
            return said
        }
    }

    let whole: [String: String]
    /// The keys with places, the longest first.
    let patterns: [Pattern]

    /// The keys with places that are more than one sentence: "%@ was not
    /// started. Its folder is not trusted."
    let across: [Pattern]

    /// Who made a task or drafted an issue, in the computer's three forms
    /// (`tasks::caller`): said only where a maker stands, by `maker` or as
    /// a place of another key, never as a sentence of its own ("Codex in
    /// Terminal 3 is working." is no maker), as Android's `EngineWords`.
    public static let makerKeys = ["%1$@ in Terminal %2$@", "A program in Terminal %@", "A program in a Terminal"]
    let makers: [Pattern]
    let anyTerminal: String?

    public init(_ entries: [String: String]) {
        var whole = [String: String]()
        var patterns = [Pattern]()
        var makers = [Pattern]()
        for (key, local) in entries {
            let (_, places) = Pattern.split(key)
            if Self.makerKeys.contains(key) {
                // The third, of no place, is `anyTerminal`.
                if let pattern = Pattern(key: key, local: local) { makers.append(pattern) }
            } else if places?.isEmpty == true {
                whole[key] = local
            } else if let pattern = Pattern(key: key, local: local) {
                patterns.append(pattern)
            }
        }
        self.whole = whole
        self.anyTerminal = entries[Self.makerKeys[2]]
        self.makers = makers.sorted { $0.length > $1.length }
        // The most words of its own first, its places left out, as Android's
        // reader: "It did not start (%@)." before "%1$@ did not start (%2$@).";
        // of as many, by key, as each run the same.
        self.patterns = patterns.sorted { $0.length != $1.length ? $0.length > $1.length : $0.key < $1.key }
        // A place can begin the next one: "%1$@ was added. %2$@ has it from
        // the next message on."
        across = self.patterns.filter { Self.sentences(of: Pattern.split($0.key).0.joined(separator: "A")).count > 1 }
    }

    /// The table for the phone's language: tr.lproj/Engine.strings; none in English.
    public static let shared = ChatWords(
        Bundle.main.path(forResource: "Engine", ofType: "strings").flatMap {
            NSDictionary(contentsOfFile: $0) as? [String: String]
        }
            ?? [:])

    public func local(_ english: String) -> String {
        if let local = whole[english] { return local }
        return placed(english, in: patterns) ?? english
    }

    /// What the agent says a conversation stands at ("Recap: …"): its own words as they
    /// are, though one of them may be a sentence of the table, behind the table's word
    /// for that.
    public func recap(_ english: String) -> String {
        guard let key = patterns.first(where: { $0.key == "Recap: %@" }), let words = key.places(in: english) else {
            return english
        }
        return key.said(words)
    }

    /// What the agent does now, as its chat tells it in one line (0.48). Of a `step` the
    /// agent's own words for that stay as they are; else it is the step's title and what
    /// that is done to, as its row has them. How many more go on beside it comes last.
    public func now(_ english: String, step: ChatItem?) -> String {
        guard !whole.isEmpty else { return english }
        let own = (step?["about"]?.string ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        if own.hasPrefix(english) { return english }
        let others = patterns.first { $0.key == "%1$@ and %2$@ more" }
        let beside = others?.places(in: english)
        let words = beside?.first.map(String.init) ?? english
        let told: String
        if !own.isEmpty {
            told = words
        } else if let step, step.kind == "step" {
            let what = (step["short"]?.string ?? step["what"]?.string ?? "").prefix { !$0.isNewline }
            told = [local(step["title"]?.string ?? ""), String(what)].filter { !$0.isEmpty }.joined(separator: ": ")
        } else {
            // One that is not heard says what another press on Stop does, too.
            told = sentences(words)
        }
        guard let others, let beside else { return told }
        return others.said([Substring(told), beside[1]])
    }

    /// `english` as a key with places says it, the longest first; a maker
    /// or a sender in a place is said too ("Made by a program in Terminal
    /// 3", "Pull requests sent this."), small where the sentence goes on,
    /// and so is a reason that is a sentence of the table ("…, so it cannot
    /// be taken back: Git could not keep the files.").
    private func placed(_ english: String, in patterns: [Pattern]) -> String? {
        for pattern in patterns {
            if let places = pattern.places(in: english) {
                return pattern.said(places) { place, begins in
                    let place = String(place)
                    if place.hasSuffix("."), let reason = whole[place] { return reason }
                    let said = sender(place)
                    return begins ? said : Self.within(said, of: place)
                }
            }
        }
        return nil
    }

    /// Who sent a message the person did not write, as the computer names
    /// it (`chat::sender`: "Pull requests", "Scheduled task “Nightly”", "A
    /// program in a Terminal", "Terminal 2", "Moonship at the reset", a
    /// computer's name), in the table's words where it has them; a name of
    /// its own as it came.
    public func sender(_ name: String) -> String {
        if let maker = maker(name) { return maker }
        if Self.senderKeys.contains(name) { return whole[name] ?? name }
        if name.hasPrefix("Scheduled task “"), name.hasSuffix("”"), let said = placed(name, in: patterns) { return said }
        return name
    }

    /// The senders the table says whole, read only where a sender stands.
    static let senderKeys: Set<String> = ["Pull requests", "Moonship at the reset", "A program outside Moonship"]

    /// A name in the table's words where a sentence goes on: one whose row
    /// begins with "Bir " (a) has it small, as Android says it ("Bunu bir
    /// Terminal’deki bir program gönderdi."); any other as its row has it
    /// ("Bunu Pull request’ler gönderdi.", "Bunu Terminal 3 içindeki Codex
    /// gönderdi.").
    static func within(_ said: String, of english: String) -> String {
        guard said != english, said.hasPrefix("Bir ") else { return said }
        return "b" + said.dropFirst()
    }

    /// A maker as the computer names it ("A program in Terminal 24", "Codex
    /// in Terminal 3", "A program in a Terminal", its first letter small
    /// where "Made by" goes on), in the table's language; nil for anything
    /// else, and in English. Where `older`, a Terminal alone, as a computer
    /// of before named a task's maker, is a program in it.
    public func maker(_ by: String, older: Bool = false) -> String? {
        var named = by.prefix(1).uppercased() + by.dropFirst()
        if older && named.hasPrefix("Terminal ") { named = "A program in " + named }
        if named == Self.makerKeys[2] { return anyTerminal }
        for pattern in makers {
            guard let places = pattern.places(in: named), let number = places.last else { continue }
            let agent = places.count == 2 ? places[0] : "a"
            guard !number.isEmpty, number.allSatisfy({ $0.isASCII && $0.isNumber }), agent.count <= 40,
                !agent.contains(where: { $0 == "." || $0.isNewline || ($0.asciiValue ?? 32) < 32 })
            else { return nil }
            return pattern.said(places)
        }
        return nil
    }

    /// A note of the engine's, made of several sentences ("Went back to
    /// before “Fix it”. The files were taken back too."): as the table says
    /// it whole where it can, else each sentence on its own, where a key of
    /// one sentence never takes in the next, and what follows one as a whole
    /// again where the table has that. One of several lines ("Claude
    /// Code did not start (exit 1).", under it "Send Again to try once
    /// more.") is said line by line, or as one where no line of it is known
    /// by itself. What is said of one of several repositories begins with its
    /// name ("server: No space left on the disk. Nothing was made."). What
    /// the table does not know stays as it came. As Android's
    /// `EngineWords.sentences`.
    public func sentences(_ english: String) -> String {
        if let local = whole[english] { return local }
        if english.contains("\n") {
            let told = english.components(separatedBy: "\n").map(sentences).joined(separator: "\n")
            return told == english ? local(english) : told
        }
        let parts = Self.sentences(of: english)
        if parts.count > 1, let local = placed(english, in: across) { return local }
        // Where a row has the words before the colon they are no name:
        // "server could not be taken back: …"
        if local(String(parts[0])) == parts[0], let (name, why) = Self.named(english) {
            let said = sentences(why)
            if said != why { return name + said }
        }
        var told = ""
        for (at, part) in parts.enumerated() {
            let lead = part.prefix { $0 == " " }
            told += lead
            if at > 0, at < parts.count - 1 {
                let rest = String(english[lead.endIndex...])
                if let local = whole[rest] ?? placed(rest, in: across) { return told + local }
            }
            told += local(String(part[lead.endIndex...]))
        }
        return told
    }

    /// A name and what is said of it: "server: ", "No space left on the disk."
    static func named(_ text: String) -> (String, String)? {
        guard let colon = text.firstIndex(of: ":") else { return nil }
        let name = text[..<colon]
        let rest = text[text.index(after: colon)...]
        guard (1...100).contains(name.count), !name.contains("\n"), !name.contains(". "), rest.first == " ",
            let first = rest.dropFirst().first, first.isUppercase || first.isNumber || first == "“"
        else { return nil }
        return (name + ": ", String(rest.dropFirst()))
    }

    /// Where one sentence ends and the next begins: after its stop, before
    /// the spaces and a capital, a digit or a quote. Each part keeps the
    /// spaces it begins with.
    public static func sentences(of text: String) -> [Substring] {
        var parts = [Substring]()
        var start = text.startIndex
        var at = text.startIndex
        while at < text.endIndex {
            let next = text.index(after: at)
            if ".!?".contains(text[at]), next < text.endIndex, text[next] == " " {
                let word = text[next...].firstIndex { $0 != " " }
                if let word, text[word].isUppercase || text[word].isNumber || text[word] == "“" || text[word] == "\"" {
                    parts.append(text[start..<next])
                    start = next
                }
            }
            at = next
        }
        parts.append(text[start...])
        return parts
    }

    /// Words of more than one line, each said on its own: one of the
    /// engine's may stand under the agent's.
    public func lines(_ english: String) -> String {
        english.components(separatedBy: "\n").map(local).joined(separator: "\n")
    }

    public static func local(_ english: String) -> String { shared.local(english) }
    public static func sentences(_ english: String) -> String { shared.sentences(english) }
    public static func recap(_ english: String) -> String { shared.recap(english) }
}

/// Why a message was not sent, as the window shows it over "Not sent." and
/// `moonship chat read` in its "(not sent: …)": the computer's words with a
/// leading "It was not sent" taken off, its first letter large; none where
/// they say no more than that (`chat::refusal`).
public enum ChatRefusal {
    public static func why(_ why: String?) -> String? {
        let why = (why ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        var rest = Substring(why)
        if rest.hasPrefix("It was not sent") {
            rest = rest.dropFirst("It was not sent".count).drop(while: { $0 == ":" || $0 == "." })
            rest = Substring(rest.trimmingCharacters(in: .whitespacesAndNewlines))
        }
        guard let first = rest.first else { return nil }
        return first.uppercased() + rest.dropFirst()
    }
}
