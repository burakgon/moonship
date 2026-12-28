import Foundation

/// What is said in place of something shown: `{a}` and `{b}` stand for what it names. The table is that of
/// `crates/moonship/tests/aloud/cases.json`.
struct AloudWords: Sendable {
    let code, lineOfCode, diagram, formula, line, lines: String
    /// Of an address: what it is of a repository, a file in one, and a repository at a site.
    let pull, merge, issue, commit, within, site: String
    /// The arrows of a keyboard: up, down, left, right.
    let arrows: [String]

    private static let english = AloudWords(
        code: "Code, {a} lines", lineOfCode: "Code, 1 line", diagram: "Diagram", formula: "formula", line: "line {a}",
        lines: "lines {a} to {b}", pull: "{a} pull request {b}", merge: "{a} merge request {b}", issue: "{a} issue {b}",
        commit: "{a} commit {b}", within: "{a} in {b}", site: "{a} on {b}", arrows: ["Up", "Down", "Left", "Right"])
    private static let turkish = AloudWords(
        code: "Kod, {a} satır", lineOfCode: "Kod, 1 satır", diagram: "Diyagram", formula: "formül", line: "satır {a}",
        lines: "satır {a} ile {b} arası", pull: "{a} pull request {b}", merge: "{a} merge request {b}",
        issue: "{a} issue {b}", commit: "{a} commit {b}", within: "{b} içindeki {a}", site: "{b}’daki {a}",
        arrows: ["Yukarı", "Aşağı", "Sol", "Sağ"])

    /// In the language of the answer: in English where it has none of its own here.
    static func of(_ language: String?) -> AloudWords { language == "tr" ? turkish : english }
}

/// Which language words are in, for the voice that reads them: by the script of their letters, or by the
/// small words of the languages of Latin letters that voices are most asked for.
enum AloudLanguages {
    /// The small words of a language; those that hardly another has first, which count twice.
    private struct Small: Sendable {
        let language: String
        let own, shared: Set<Substring>
        init(_ language: String, _ own: String, _ shared: String) {
            self.language = language
            self.own = Set(own.split(separator: " "))
            self.shared = Set(shared.split(separator: " "))
        }
    }

    private static let small = [
        Small(
            "en",
            "the and are this that with for it was were be not you now from have has will which when all their your should would",
            "is to of in on a an as by or at can no me do so"),
        Small(
            "tr",
            "ve bir bu için ile değil olarak gibi daha çok ama yok sonra şimdi kadar artık ise her şu bunu bunun olan oldu yeni içinde üzerinde",
            "de da mi ne ki var hem o en son iki"),
        Small(
            "de",
            "und der das ist nicht ein eine einen mit auf für werden wird wurde auch sich noch oder jetzt von dem zum zur",
            "die den des im zu so an in es"),
        Small(
            "fr", "les est et une dans qui pas sur avec sont cette du au aux ce mais ou nous vous",
            "le la un des que pour plus par en on ne se"),
        Small(
            "es", "el los las una está son pero como más ya también del al ahora hay",
            "la un que para por con es y se no en de lo"),
        Small(
            "it", "il che di è non sono della dei delle gli nel nella alla più anche questo questa ora",
            "per una un con del si la le e come i"),
        Small(
            "pt", "não os um uma são está também ao dos das em foi mais ou isso agora pelo pela",
            "o a as que para com do da no na e por se"),
        Small(
            "nl", "het een van niet voor met zijn wordt dat ook nog aan naar deze maar",
            "de en is op te in er om bij of was"),
    ]
    /// The letters of Turkish that English and its neighbours do not have.
    private static let turkish = Set("ığşİĞŞ".unicodeScalars)

    private static func scores(_ text: String) -> [Int] {
        var scores = small.map { _ in 0 }
        for word in text.unicodeScalars.split(whereSeparator: { !$0.properties.isAlphabetic }) {
            let own = word.contains(where: turkish.contains)
            let said = Substring(String(word).replacingOccurrences(of: "İ", with: "i").lowercased())
            for (n, one) in small.enumerated() {
                if one.own.contains(said) || own && one.language == "tr" {
                    scores[n] += 2
                } else if one.shared.contains(said) {
                    scores[n] += 1
                }
            }
        }
        return scores
    }

    private static func script(_ letter: Unicode.Scalar) -> Int? {
        switch letter.value {
        case 0x3040...0x30ff: 0
        case 0x1100...0x11ff, 0xac00...0xd7af: 1
        case 0x4e00...0x9fff, 0x3400...0x4dbf: 2
        case 0x0600...0x06ff, 0x0750...0x077f: 3
        case 0x0590...0x05ff: 4
        case 0x0400...0x04ff: 5
        case 0x0370...0x03ff, 0x1f00...0x1fff: 6
        case 0x0900...0x097f: 7
        case 0x0980...0x09ff: 8
        case 0x0e00...0x0e7f: 9
        default: nil
        }
    }

    /// The language that all of a text is written in by its letters: of those with a script of their own.
    private static func byScript(_ text: String) -> String? {
        var (latin, counts) = (0, [Int](repeating: 0, count: 10))
        for letter in text.unicodeScalars where letter.properties.isAlphabetic {
            if let script = script(letter) { counts[script] += 1 } else { latin += 1 }
        }
        // Japanese is known by its own letters among those it has of China.
        if counts[0] > 0 {
            counts[0] += counts[2]
            counts[2] = 0
        }
        // Names of programs in Latin letters are among the words of any.
        guard let most = counts.max(), most > 0, most * 2 >= latin else { return nil }
        func has(_ letters: String) -> Bool {
            let letters = Set(letters.unicodeScalars)
            return text.unicodeScalars.contains(where: letters.contains)
        }
        return switch counts.firstIndex(of: most) {
        case 0: "ja"
        case 1: "ko"
        case 2: "zh"
        case 3: has("ٹڈڑےں") ? "ur" : has("پچژگ") ? "fa" : "ar"
        case 4: "he"
        case 5: has("іїєґІЇЄҐ") ? "uk" : "ru"
        case 6: "el"
        case 7: "hi"
        case 8: "bn"
        default: "th"
        }
    }

    /// The first of those with the most.
    private static func best(_ scores: [Int], but own: Int? = nil) -> Int? {
        scores.indices.filter { $0 != own }.reduce(nil as Int?) { best, at in
            best.map { scores[at] > scores[$0] } == false ? best : at
        }
    }

    /// The language of a text, where enough in it tells.
    static func of(_ text: String) -> String? {
        if let own = byScript(text) { return own }
        let scores = scores(text)
        guard let first = best(scores), let second = best(scores, but: first), scores[first] >= 2,
            scores[first] > scores[second]
        else { return nil }
        return small[first].language
    }

    /// The language of one sentence of a text that is in `most`: another only where more speaks for that.
    static func of(sentence: String, in most: String?) -> String? {
        if let own = byScript(sentence) { return own }
        guard let own = small.firstIndex(where: { $0.language == most }) else { return of(sentence) ?? most }
        let scores = scores(sentence)
        guard let other = best(scores, but: own), scores[other] >= scores[own] + 2 else { return most }
        return small[other].language
    }
}

/// What is said by a name of its own: the file a path leads to, a page's address, the signs of keys; and what
/// is not said at all, as a tag of HTML is. The rules are those of
/// `crates/moonship/src/chat/aloud/names.rs`, most of them T3 Code's `readAloud.ts` under the MIT License: see
/// LICENSE-T3CODE.
enum AloudNames {
    /// A file as it is said: its name and the lines after it, each by where it stands in what was written.
    struct Named {
        let name: Range<Int>
        let lines: [Range<Int>]
    }

    private static func words(_ all: String) -> Set<String> { Set(all.split(separator: " ").map(String.init)) }
    /// Where files are on a computer of its own: a path from anywhere else, as `/api/users.json`, may be one
    /// of a server.
    private static let roots = words(
        "Users home tmp var etc opt mnt Volumes private root usr bin sbin lib lib64 srv dev proc sys run boot media workspace workspaces"
    )
    /// What the name of a computer ends with, not that of a file.
    private static let hosts = words(
        "com net org io dev app ai co edu gov mil info biz xyz me tv gg chat cloud site online tech store link")
    /// Files that never have an ending.
    private static let bareFiles = words(
        "Appfile Brewfile CODEOWNERS Caddyfile Containerfile Dockerfile Fastfile Gemfile Jenkinsfile Justfile LICENSE Makefile Podfile Procfile Rakefile Vagrantfile justfile"
    )
    private static let odd: Signs = "`<>|*?\"#"
    private static let oddAlone: Signs = ",;:=&!%'"

    /// Whether this is the name of a file: with an ending of one to eight letters and digits, a letter among
    /// them; one that begins with a dot; or one that never has an ending.
    static func isFile(_ name: Units) -> Bool {
        guard let dot = name.lastIndex(where: { $0.is(".") }) else { return bareFiles.contains(name.spelt) }
        let ending = name[(dot + 1)...]
        if dot == 0 {
            return ending.count > 1 && ending.allSatisfy { $0.isLatin || $0.isNumeral || $0.is("_") || $0.is("-") }
        }
        return (1...8).contains(ending.count) && ending.allSatisfy { $0.isLatin || $0.isNumeral }
            && ending.contains(where: \.isLatin)
    }

    /// What is written there, where it is the path of a file: whole, as in a pair of backticks where it is
    /// `code`, else in plain words, where only what cannot be anything else is one.
    static func file(_ written: Units, code: Bool) -> Named? {
        let (end, lines) = placed(written)
        let path = Units(written[..<end])
        let drive = path.count > 2 && path[0].isLatin && path[1].is(":") && (path[2].is("/") || path[2].is("\\"))
        func divides(_ unit: UInt16) -> Bool { unit.is("/") || drive && unit.is("\\") }
        let from = (path.lastIndex(where: divides) ?? -1) + 1
        let folders = path[..<max(0, from - 1)].split(omittingEmptySubsequences: false, whereSeparator: divides)
        let words = path.spelt
        let isAddress = words.hasPrefix("file://")
        let rooted = drive || isAddress || ["/", "~/", "./", "../"].contains(where: words.hasPrefix)
        guard isFile(Units(path[from...])), !path.contains(where: \.isGap) || code && isSpaced(words),
            !words.contains("://") || isAddress,
            !path.contains(where: { $0.isControl || odd.has($0) || !rooted && oddAlone.has($0) })
        else { return nil }
        let first = Units(path.prefix { !divides($0) })
        let dot = first.lastIndex { $0.is(".") } ?? 0
        let host = !rooted && dot > 0 && hosts.contains(Units(first[(dot + 1)...]).spelt.lowercased())
        let stands =
            if code {
                // A name alone is said as it is written in any case.
                !host && (from > 0 || !lines.isEmpty) && first.first?.is("$") != true
            } else if words.hasPrefix("/") {
                !lines.isEmpty || folders.count > 1 && roots.contains(Units(folders[1]).spelt)
            } else if rooted {
                true
            } else {
                // "Node.js/Bun.js", "1/2.5x" are two things and not a path.
                from > 0 && !host
                    && folders.allSatisfy { folder in
                        folder.contains(where: \.isAlpha) && !folder.drop { $0.is(".") }.contains { $0.is(".") }
                    }
            }
        return stands ? Named(name: from..<end, lines: lines) : nil
    }

    /// Whether a path with blanks in it is one, and no command with what it is given: below a person's
    /// folders, with no flag in it.
    private static func isSpaced(_ path: String) -> Bool {
        ["/Users/", "/home/", "/Volumes/", "~/"].contains(where: path.hasPrefix)
            && !path.split(separator: " ").contains { $0.hasPrefix("-") && $0.count > 1 }
            && !path.prefix { $0 != " " }.split(separator: "/").contains { $0 == "bin" || $0 == "sbin" }
    }

    /// Where the path in this ends, and the lines named after it: `:42`, `:42:7`, whose column is not said,
    /// `:10-20`, `#L42`, `#L4-L9`.
    private static func placed(_ written: Units) -> (end: Int, lines: [Range<Int>]) {
        let (count, none) = (written.count, (end: written.count, lines: [Range<Int>]()))
        if let mark = written.lastIndex(where: { $0.is("#") }), mark + 1 < count, isLine(written[mark + 1]) {
            guard let first = number(written, mark + 2) else { return none }
            if first.after == count { return (mark, [first.line]) }
            guard written[first.after].is("-") else { return none }
            let from = first.after + 1
            guard let last = number(written, from < count && isLine(written[from]) ? from + 1 : from),
                last.after == count
            else { return none }
            return (mark, [first.line, last.line])
        }
        func digits(_ end: Int) -> Int {
            var at = end
            while at > 0, written[at - 1].isNumeral { at -= 1 }
            return at
        }
        let last = digits(count)
        guard last < count, last > 0 else { return none }
        let before = digits(last - 1)
        let colon = before < last - 1 && before > 0 && written[before - 1].is(":")
        if written[last - 1].is(":") {
            return colon ? (before - 1, [before..<(last - 1)]) : (last - 1, [last..<count])
        }
        return colon && written[last - 1].is("-") ? (before - 1, [before..<(last - 1), last..<count]) : none
    }

    private static func isLine(_ unit: UInt16) -> Bool { unit.is("L") || unit.is("l") }

    /// The number of a line there, and where what is told of it ends, its column with it.
    private static func number(_ written: Units, _ from: Int) -> (line: Range<Int>, after: Int)? {
        var to = from
        while to < written.count, written[to].isNumeral { to += 1 }
        guard to > from else { return nil }
        var after = to
        if after < written.count, written[after].is("C") || written[after].is("c") {
            after += 1
            while after < written.count, written[after].isNumeral { after += 1 }
        }
        return (from..<to, after)
    }

    private static let before: Signs = "([\"'“”‘’‚‛«»„‟‹›,;"
    private static let quotes: Signs = "<>\"'“”‘’‚‛«»„‟‹›`"
    private static let rests: Signs = ".,;!?:…"

    /// Whether a path may begin after this one.
    static func beforeAPath(_ unit: UInt16) -> Bool { unit.isGap || before.has(unit) || isOfChina(unit) }

    /// The marks of Chinese, Japanese and Arabic, which part words without a blank.
    private static func isOfChina(_ unit: UInt16) -> Bool {
        switch unit {
        case 0x3001...0x3003, 0x3008...0x3011, 0xff01...0xff0f, 0xff1a...0xff20, 0x060c, 0x061b, 0x061f, 0x06d4: true
        default: false
        }
    }

    /// The longest path there is on a computer, about.
    private static let longest = 1024

    /// The word that a text has from a place on, as far as a path may go in it: without the marks of the
    /// sentence after it. Nothing where no path can be in it.
    static func path(in text: Units, from: Int) -> Units {
        var end = from
        while end < text.count, end - from <= longest, !text[end].isGap, !quotes.has(text[end]), !isOfChina(text[end]) {
            end += 1
        }
        guard end - from <= longest, text[from..<end].contains(where: { $0.is("/") || $0.is("\\") }) else { return [] }
        var word = Units(text[from..<end])
        func more(_ close: Unicode.Scalar, _ open: Unicode.Scalar) -> Bool {
            word.count { $0.is(close) } > word.count { $0.is(open) }
        }
        while let last = word.last,
            last.is(")") ? more(")", "(") : last.is("]") ? more("]", "[") : rests.has(last)
        { word.removeLast() }
        return word
    }

    /// The file that a link leads to, where its words name just that one: its name, and its lines.
    static func linked(_ words: Units, to: String) -> (name: String, lines: [String])? {
        let isFile = to.hasPrefix("file://")
        guard isFile || !to.contains("://") else { return nil }
        let bare = isFile ? String(to.dropFirst(7)) : to
        let target = Units.of(bare.removingPercentEncoding ?? bare)
        let (end, lines) = placed(target)
        let path = withoutHere(target.spelt(0..<end))
        let said = words.trimmed
        let (last, named) = placed(said)
        let label = withoutHere(said.spelt(0..<last))
        let name = path.split(separator: "/", omittingEmptySubsequences: false).last.map(String.init) ?? ""
        guard Self.isFile(.of(name)), !label.isEmpty, path == label || path.hasSuffix("/" + label),
            named.count <= lines.count, zip(named, lines).allSatisfy({ said[$0] == target[$1] })
        else { return nil }
        return (name, lines.map { target.spelt($0) })
    }

    private static func withoutHere(_ path: String) -> String {
        var path = path
        while path.hasPrefix("./") { path.removeFirst(2) }
        return path
    }

    /// Whether a link's words are the address it leads to.
    static func isBare(_ words: String, to: String) -> Bool {
        (to.hasPrefix("https://") || to.hasPrefix("http://"))
            && (words == to || words == to.range(of: "://").map { String(to[$0.upperBound...]) })
    }

    /// The most of an address with one short part after its computer's name.
    private static let short = 32

    /// What a page's address is said as: what it is of a repository, else the name of its computer, with the
    /// one short part after it.
    static func address(_ to: String, _ words: AloudWords) -> String {
        guard let start = to.range(of: "://")?.upperBound else { return to }
        let rest = to[start...]
        let place = rest.prefix { $0 != "?" && $0 != "#" }
        let slash = place.firstIndex(of: "/")
        var host = place[..<(slash ?? place.endIndex)]
        if let at = host.lastIndex(of: "@") { host = host[host.index(after: at)...] }
        // The port goes, but not a part of an address of numbers.
        if let colon = host.lastIndex(of: ":"),
            host[host.index(after: colon)...].allSatisfy({ $0.isASCII && $0.isNumber }),
            !host[..<colon].contains("[") || host[..<colon].hasSuffix("]")
        {
            host = host[..<colon]
        }
        var name = host.lowercased()
        if name.hasPrefix("www.") { name.removeFirst(4) }
        let parts = slash.map { place[$0...].split(separator: "/").map(String.init) } ?? []
        if let said = repository(name, parts, words) { return said }
        guard parts.count == 1, place.endIndex == rest.endIndex, name.count + 1 + parts[0].count <= short else {
            return name
        }
        return name + "/" + shown(parts[0])
    }

    /// What an address is of a repository on GitHub or GitLab.
    private static func repository(_ host: String, _ parts: [String], _ words: AloudWords) -> String? {
        guard let site = ["github.com": "GitHub", "gitlab.com": "GitLab"][host] else { return nil }
        // GitLab has groups in groups, and "-" between a project and its pages.
        let isLab = site == "GitLab"
        let dash = isLab ? parts.firstIndex(of: "-").flatMap { $0 > 0 ? $0 : nil } : nil
        let upTo = dash ?? (isLab ? parts.count : min(2, parts.count))
        guard let project = parts[..<upTo].last else { return nil }
        let pages = Array(parts[(dash.map { $0 + 1 } ?? upTo)...])
        guard pages.count > 1 else { return filled(words.site, project, site) }
        return switch pages[0] {
        case "pull": filled(words.pull, project, pages[1])
        case "merge_requests": filled(words.merge, project, pages[1])
        case "issues": filled(words.issue, project, pages[1])
        case "commit": filled(words.commit, project, String(pages[1].prefix(7)))
        case "blob" where pages.count > 2: filled(words.within, shown(pages[pages.count - 1]), project)
        default: filled(words.site, project, site)
        }
    }

    private static func filled(_ words: String, _ a: String, _ b: String) -> String {
        words.components(separatedBy: "{b}").map { $0.replacingOccurrences(of: "{a}", with: a) }.joined(separator: b)
    }

    private static func shown(_ part: String) -> String {
        (part.removingPercentEncoding ?? part).components(separatedBy: .controlCharacters).filter { !$0.isEmpty }
            .joined(separator: " ")
    }

    private static let held: Signs = "⌘⌥⇧⌃"
    private static let arrows: Signs = "↑↓←→"
    private static let alone: Signs = "⎋⏎↵↩⌤⌫⌦⇥⇪⇞⇟"

    /// How many signs of keys a text has from a place on: those of one key or more held, with the arrow after
    /// them, or one that is a key alone. An arrow alone is none: "A → B".
    static func keys(_ text: Units, _ from: Int) -> Int {
        var at = from
        while at < text.count, held.has(text[at]) { at += 1 }
        if at > from { return at - from + (at < text.count && arrows.has(text[at]) ? 1 : 0) }
        guard at < text.count, alone.has(text[at]) else { return 0 }
        // With this after it, it is a picture and no key.
        return text[at].is("↩") && at + 1 < text.count && text[at + 1] == 0xfe0f ? 0 : 1
    }

    /// What the sign of a key is called.
    static func key(_ sign: UInt16, _ words: AloudWords) -> String {
        switch Unicode.Scalar(sign) ?? " " {
        case "⌘": "Command"
        case "⌥": "Option"
        case "⇧": "Shift"
        case "⌃": "Control"
        case "⎋": "Escape"
        case "⏎", "↵", "↩": "Return"
        case "⌤": "Enter"
        case "⌫": "Delete"
        case "⌦": "Forward Delete"
        case "⇥": "Tab"
        case "⇪": "Caps Lock"
        case "⇞": "Page Up"
        case "⇟": "Page Down"
        case "↑": words.arrows[0]
        case "↓": words.arrows[1]
        case "←": words.arrows[2]
        default: words.arrows[3]
        }
    }

    /// The HTML that answers have in their words, which only marks: any other word in angle brackets is one
    /// of the answer's, as `Vec<String>` is.
    private static let tags = words(
        "a abbr blockquote br center details div em font h1 h2 h3 hr img ins li mark ol p picture small span strong sub summary sup table td u ul"
    )

    /// How much of a text is not said from a place on: a tag, the brackets of a secret's name.
    static func silent(_ text: Units, _ from: Int) -> Int {
        if text[from].is("⟦") || text[from].is("⟧") { return 1 }
        guard text[from].is("<") else { return 0 }
        let name = from + (from + 1 < text.count && text[from + 1].is("/") ? 2 : 1)
        var end = name
        while end < text.count, text[end].isLatin || text[end].isNumeral { end += 1 }
        guard tags.contains(text.spelt(name..<end).lowercased()) else { return 0 }
        while end < text.count, !text[end].is(">"), !text[end].is("<"), !text[end].is("\n") { end += 1 }
        return end < text.count && text[end].is(">") ? end + 1 - from : 0
    }

    private static let entities: [(name: String, letter: UInt16)] = [
        ("&nbsp;", 0xa0), ("&amp;", 38), ("&lt;", 60), ("&gt;", 62), ("&quot;", 34), ("&#39;", 39), ("&apos;", 39),
    ]

    /// The letter that an HTML name in a text stands for, and how long that is.
    static func entity(_ text: Units, _ from: Int) -> (letter: UInt16, long: Int)? {
        guard text[from].is("&") else { return nil }
        return entities.first { text.has($0.name, at: from) }.map { ($0.letter, $0.name.utf16.count) }
    }
}
