import MoonshipBridge
import SwiftUI

/// What a card asks, shown whole: control characters and bidirectional or
/// invisible marks as what they are, never hidden. `breaks` shows a line
/// break as ␊ too, for what a program is given.
enum ChatVisible {
    static func text(_ text: String, breaks: Bool = false) -> String {
        var shown = ""
        for scalar in text.unicodeScalars {
            switch scalar.value {
            case 0x0A: shown += breaks ? "␊\n" : "\n"
            case 0x0D: shown += "␍"
            case 0x00..<0x20: shown.unicodeScalars.append(Unicode.Scalar(0x2400 + scalar.value)!)
            case 0x7F: shown += "␡"
            case 0x80...0x9F, 0xAD, 0x061C, 0x180E, 0x200B...0x200F, 0x2028, 0x2029, 0x202A...0x202E, 0x2060...0x2069,
                0xFEFF:
                shown += String(format: "‹U+%04X›", scalar.value)
            default: shown.unicodeScalars.append(scalar)
            }
        }
        return shown
    }
}

/// A change as its lines, also where it is made to several places and files,
/// each after the one before. A hunk says how many lines it has, and all of
/// them are the file's: what is taken out as "-- so" and put in as "++ so"
/// looks like the head of a file, and is none. No line of a file is left out.
enum ChatChange {
    /// `file` names the one whose lines follow, `gone` one that is taken away
    /// whole; `place` is where in it they stand, `note` said of the line before.
    enum Kind { case file, gone, place, added, removed, same, note }

    struct Line: Equatable {
        let kind: Kind
        /// Without the sign of what it is.
        let text: String

        /// The line as it stands in a change, without the half of a break that
        /// a file of Windows has at its end.
        var words: String {
            let sign = kind == .added ? "+" : kind == .removed ? "-" : kind == .same ? " " : ""
            return sign + (text.hasSuffix("\r") ? text.dropLast() : text[...])
        }
        /// Not of a file, but of where the lines that follow stand.
        var heads: Bool { kind == .file || kind == .gone || kind == .place }
    }

    static func lines(_ diff: String) -> [Line] {
        // By scalars: with a mark that joins it, a sign is another character.
        var all = diff.unicodeScalars.split(separator: "\n", omittingEmptySubsequences: false).map { String($0) }
        // It ends with its last line's break: no line after that.
        if all.last == "" { all.removeLast() }
        var lines = [Line]()
        /// How many a hunk still has, of the file as it was and as it will be.
        var (old, new) = (0, 0)
        /// Whether a file can be named here: at the start, once a hunk that
        /// says how many lines it has has them all, and in what Git says of one
        /// before its hunks (`git`).
        var (names, git) = (true, false)
        var at = 0
        while at < all.count {
            let line = all[at]
            let next = at + 1 < all.count ? all[at + 1] : ""
            let outside = old <= 0 && new <= 0
            at += 1
            if outside {
                if names, begins(line, "--- "), begins(next, "+++ ") {
                    at += 1
                    lines.append(name(line, next))
                    (names, git) = (false, false)
                    continue
                }
                if begins(line, "diff --git ") {
                    (names, git) = (true, true)
                    continue
                }
                if git, begins(line, "index ") { continue }
                if begins(line, "@@") {
                    lines.append(Line(kind: .place, text: line))
                    let has = hunk(line)
                    (old, new) = has ?? (0, 0)
                    (names, git) = (has != nil, false)
                    continue
                }
            }
            let kind: Kind =
                switch line.unicodeScalars.first {
                case "+": .added
                case "-": .removed
                case "\\": .note
                default: .same
                }
            let signed = kind == .added || kind == .removed || begins(line, " ")
            lines.append(Line(kind: kind, text: signed ? String(line.unicodeScalars.dropFirst()) : line))
            // Of a file, and no hunk has it: what follows may be the file's too.
            if outside, signed || kind == .same && !git { names = false }
            if kind == .removed || kind == .same { old -= 1 }
            if kind == .added || kind == .same { new -= 1 }
        }
        return lines
    }

    private static func begins(_ line: String, _ words: String) -> Bool { line.utf8.starts(with: words.utf8) }

    /// The file that two lines at its head name, one that is moved by both its names.
    private static func name(_ before: String, _ after: String) -> Line {
        func name(_ line: String, _ side: String) -> String {
            let name = String(line.unicodeScalars.dropFirst(4))
            return begins(name, side) ? String(name.unicodeScalars.dropFirst(2)) : name
        }
        let (old, new) = (name(before, "a/"), name(after, "b/"))
        if new == "/dev/null" { return Line(kind: .gone, text: old) }
        return Line(kind: .file, text: old == "/dev/null" || old == new ? new : old + " → " + new)
    }

    /// How many lines "@@ -1,3 +1,4 @@" says it has; nil where it does not,
    /// as in an edit whose place an agent named in words.
    private static func hunk(_ line: String) -> (Int, Int)? {
        let parts = line.split(separator: " ", maxSplits: 4)
        func count(_ part: Substring, _ side: Character) -> Int? {
            let numbers = part.dropFirst().split(separator: ",", omittingEmptySubsequences: false).map { Int($0) }
            guard part.first == side, (1...2).contains(numbers.count), !numbers.contains(nil) else { return nil }
            return numbers.count == 1 ? 1 : numbers[1]
        }
        guard parts.count >= 4, parts[0] == "@@", parts[3].hasPrefix("@@"), let old = count(parts[1], "-"),
            let new = count(parts[2], "+"), old >= 0, new >= 0
        else { return nil }
        return (old, new)
    }
}

/// A chat's mode in its short word, for where its whole words do not fit
/// beside the agent's mark: "Asks" for "Ask before edits". None where the
/// mode is the agent's own or short already.
enum ChatModeWord {
    static func short(_ english: String, bundle: Bundle = .main) -> String? {
        switch english {
        case "Ask before edits":
            String(localized: "Asks", bundle: bundle, comment: "What an agent does before it edits, in one word")
        case "Edit automatically", "Edit without asking", "Accept edits":
            String(localized: "Edits", bundle: bundle, comment: "What an agent does without asking, in one word")
        case "Plan first", "Plan mode": String(localized: "Plan", bundle: bundle, comment: "A chat's mode in one word")
        case "Auto mode": String(localized: "Auto", bundle: bundle, comment: "A chat's mode in one word")
        case "Bypass permissions", "Full access":
            String(localized: "Full", bundle: bundle, comment: "A chat's mode in one word: Full Access")
        default: nil
        }
    }
}

/// What a press on Allow does.
enum ChatAllowPress: Equatable { case fetch, show, send }

/// What a card knows of what it asks: whether all of it is here, whether
/// its end has been in view, whether fetching the rest failed.
struct ChatAllowState: Equatable {
    var whole = false
    var seenEnd = false
    var failed = false

    /// The whole arrived: its end is a new one, not yet seen.
    mutating func fetched() {
        whole = true
        seenEnd = false
        failed = false
    }
}

/// The rules of a card, apart from how it is drawn.
enum ChatAsk {
    /// Allow counts once the whole of what is asked is here and its end has
    /// been in view; until then a press fetches it or brings the end in.
    static func press(cut: Bool, whole: Bool, seenEnd: Bool) -> ChatAllowPress {
        if cut && !whole { return .fetch }
        return seenEnd ? .send : .show
    }

    /// "1 more line", "3 more lines": what is below what is in view.
    static func moreLines(_ count: Int, bundle: Bundle = .main) -> String {
        count == 1
            ? String(localized: "1 more line", bundle: bundle)
            : String(localized: "\(count) more lines", bundle: bundle)
    }

    /// Words of one's own as they answer a question: blank ones are none, and
    /// an answer without any would pass the question over.
    static func words(_ own: String?) -> String? {
        let words = (own ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        return words.isEmpty ? nil : words
    }

    /// The no of an approval that words can go with: what to do instead. The
    /// question of trust and a sign-in take none, and what only the Terminal answers has none.
    static func no(_ card: ChatItem?) -> String? {
        guard let card, card["trust"]?.bool != true, card["signs"] == nil else { return nil }
        return (card["choices"]?.array ?? []).first { $0["no"]?.bool == true }?["id"]?.string
    }

    /// What tells a card that takes the field's words from every other; nil
    /// where it takes none. An approval with a no that words can go with is
    /// told by its id. A question that takes words of one's own is by what
    /// it asks, and which of its card's it is (`question`): asked again under
    /// another id, it is the same one.
    static func takes(_ card: ChatItem?, question: Int = 0) -> String? {
        guard let card, card["of"]?.string == "choose" else { return no(card) == nil ? nil : card?.id }
        let questions = card["questions"]?.array ?? []
        guard questions.indices.contains(question), questions[question]["own"]?.bool == true,
            let print = QuestionBook.print(card)
        else { return nil }
        return print + " \(question)"
    }

    /// The card that the field's words are for (`takes`), once `words` are
    /// written where `before` stood: the one that stood over the empty field
    /// as they were begun, and no other after it. Words begun before a card
    /// came are a message of their own, and never its answer.
    static func card(for words: String, over before: String, written: String?, front: String?) -> String? {
        if Self.words(words) == nil { return nil }
        return Self.words(before) == nil ? front : written
    }

    /// Whether a card of one question is the last of those that come one card at a time.
    static func last(_ item: ChatItem) -> Bool {
        guard let number = item["number"]?.int, let count = item["count"]?.int else { return true }
        return number >= count
    }

    /// How long a choice is seen before the next question comes.
    static let seen = Duration.milliseconds(200)

    /// How long a card takes nothing once it came. While someone types that
    /// is longer, and shows. Else it is the moment in which a press was meant
    /// for what stood in its place: the card before it, answered twice.
    static func settle(typing: Bool) -> Duration { .milliseconds(typing ? 1500 : 400) }

    /// Lines of the command, not of the screen, that start below what is in
    /// view. `shown` holds "line-N" and, past the command, "after-…".
    static func hidden(lines: Int, shown: Set<String>) -> Int {
        if shown.contains(where: { $0.hasPrefix("after-") }) { return 0 }
        let seen = shown.compactMap { $0.hasPrefix("line-") ? Int($0.dropFirst(5)) : nil }
        guard let last = seen.max() else { return lines }
        return max(0, lines - 1 - last)
    }

    /// The sign of that line: a no has no tick.
    static func sign(_ item: ChatItem) -> String {
        if item.state == "gone" { return "minus.circle" }
        if item["of"]?.string == "secret" { return ChatSecret.isDeclined(item) ? "xmark.circle" : "checkmark.circle" }
        if isServers(item) { return declined(item) ? "xmark.circle" : "checkmark.circle" }
        let named = (item["choices"]?.array ?? []).first { $0["id"]?.string == item["answer"]?["choice"]?.string }
        return named?["no"]?.bool == true ? "xmark.circle" : "checkmark.circle"
    }

    /// A server that the agent works with asks it (`ChatServerCard`).
    static func isServers(_ item: ChatItem) -> Bool { ["form", "link"].contains(item["of"]?.string ?? "") }

    /// What a server asked was not given.
    private static func declined(_ item: ChatItem) -> Bool { item["answer"]?["choice"]?.string == "decline" }

    /// How what a server asked was answered.
    private static func answered(_ item: ChatItem) -> String {
        if declined(item) { return String(localized: "Declined") }
        if item["of"]?.string == "link" { return String(localized: "Opened") }
        return item["fields"]?.array?.isEmpty == false
            ? String(localized: "Filled in") : String(localized: "Accepted")
    }

    /// The folders the question of trust is about, whole: where they are
    /// several each by itself (`folders`), else what it is about. None of any
    /// other card.
    static func folders(_ item: ChatItem) -> [String] {
        guard item["trust"]?.bool == true else { return [] }
        let several = (item["folders"]?.strings ?? []).filter { !$0.isEmpty }
        return several.count > 1 ? several : [item["what"]?.string ?? ""].filter { !$0.isEmpty }
    }

    /// The last part of each, as a sentence names them: "orbit", "web and server".
    static func called(_ folders: [String]) -> String {
        let names = folders.map { $0.split(separator: "/").last.map(String.init) ?? "" }
        return names.count > 1 ? ProjectRemoval.listed(names, of: names.count) : names.first ?? ""
    }

    /// The line an answered card leaves, as the desktop words it: "Allowed
    /// cargo check · MacBook", "Not allowed: rm -rf build · you, on the iPhone".
    static func line(_ item: ChatItem, said: String?, me: String, device: String) -> String {
        let answer = item["answer"]
        var words: String
        if item["of"]?.string == "secret" {
            words = ChatSecret.line(item)
        } else if item.state == "gone" {
            let title = ChatWords.local(item["title"]?.string ?? "")
            words =
                (item["of"]?.string == "choose" ? ChatMarkdown.line(title) : title) + " "
                + String(localized: "(withdrawn)")
        } else if isServers(item) {
            // "Filled in: Where should the report go?", "Declined: Sign in to orbit".
            let title = item["title"]?.string ?? ""
            let asked = ChatAsk.words(title) ?? item["server"]?.string ?? ""
            words = asked.isEmpty ? answered(item) : "\(answered(item)): \(asked)"
        } else if item["trust"]?.bool == true {
            // "Trusted orbit", "Not trusted: web and server".
            let named = (item["choices"]?.array ?? []).first { $0["id"]?.string == answer?["choice"]?.string }
            let folders = folders(item)
            let called = called(folders)
            if named?["no"]?.bool == true {
                words = String(localized: "Not trusted: \(called)")
            } else {
                words =
                    folders.count > 1
                    ? String(localized: "trusted.folders %@", defaultValue: "Trusted \(called)")
                    : String(localized: "Trusted \(called)")
            }
        } else if item["of"]?.string == "allow" {
            let named = (item["choices"]?.array ?? []).first { $0["id"]?.string == answer?["choice"]?.string }
            let yes = named?["no"]?.bool != true
            let name = named?["name"]?.string
            if let name, yes, name.hasPrefix("Allow"), !name.contains(" ") {
                words = String(localized: "Allowed")
            } else if let name, !yes, name.hasPrefix("Don’t Allow") {
                // Also where the agent was stopped with it: it says so itself.
                words = String(localized: "Not allowed")
            } else if let name {
                words = ChatWords.local(name)
            } else {
                words = String(localized: "Answered")
            }
            // An edit says its file, not the first line of its change.
            let first =
                item["diff"] != nil
                ? (item["what"]?.string ?? "")
                : (item["short"]?.string ?? item["code"]?.string ?? item["what"]?.string ?? "")
                    .split(separator: "\n", omittingEmptySubsequences: true).first.map(String.init) ?? ""
            if !first.isEmpty && named?["standing"]?.bool != true { words += (yes ? " " : ": ") + first }
        } else {
            let each = given(item, said: said, me: me, device: device).map { ($0.asked + [MarkdownSpan(" ")] + $0.answer) }
            words = each.map { $0.map(\.text).joined() }.joined(separator: "; ")
        }
        if item.state == "gone" { return ChatVisible.text(words) }
        return ChatVisible.text(words) + (who(item, said: said, me: me, device: device).map { " · " + $0 } ?? "")
    }

    private static func who(_ item: ChatItem, said: String?, me: String, device: String) -> String? {
        said ?? item["answer"]?["by"]?.string.map { signed($0, me: me, device: device) }
    }

    /// Who answered, by the name their device gave with it.
    static func signed(_ by: String, me: String, device: String, bundle: Bundle = .main) -> String {
        guard by == me else { return by }
        return device == "iPad"
            ? String(localized: "you, on the iPad", bundle: bundle)
            : String(localized: "you, on the iPhone", bundle: bundle)
    }

    /// A question that was answered, as it was asked, its answer, and, at the
    /// last of a card, by whom.
    struct Given: Equatable {
        /// A choice by its name, whose marks are read, or words as they stand.
        struct Answer: Equatable {
            let words: String
            var marked = false
        }

        let question: String
        let answers: [Answer]
        /// What went beside them: a note, and the names of files.
        var more: [String] = []
        var who: String?

        /// What was asked, as it is read: a list or code in it line by line.
        var asked: [MarkdownSpan] {
            let blocks = ChatMarkdown.blocks(question)
            if blocks.count == 1, case .paragraph(let spans) = blocks[0] { return spans }
            return [MarkdownSpan(ChatPiece.of(blocks).map(\.words).joined(separator: "\n"))]
        }
        /// What was answered, as it is read.
        var answer: [MarkdownSpan] {
            let given = answers.enumerated().flatMap { at, one in
                (at > 0 ? [MarkdownSpan(", ")] : []) + (one.marked ? ChatMarkdown.inline(one.words) : [MarkdownSpan(one.words)])
            }
            guard !more.isEmpty else { return given }
            return given + [MarkdownSpan((given.isEmpty ? "" : " · ") + more.joined(separator: " · "))]
        }
    }

    static func given(_ item: ChatItem, said: String?, me: String, device: String) -> [Given] {
        let answers = item["answer"]?["answers"], notes = item["answer"]?["notes"], files = item["answer"]?["files"]
        var all = (item["questions"]?.array ?? []).map { question in
            let id = question["id"]?.string ?? ""
            let names = (files?[id]?.array ?? []).compactMap { ($0["name"] ?? $0).string }.map { ChatVisible.text($0) }
            let more = [words(notes?[id]?.string).map { "“\(ChatVisible.text($0))”" }].compactMap(\.self) + names
            let given = (answers?[id]?.strings ?? []).map { value in
                let name = (question["choices"]?.array ?? []).first { $0["id"]?.string == value }?["name"]?.string
                return Given.Answer(words: ChatVisible.text(name ?? value), marked: name != nil)
            }
            // Answered in the Terminal: what, is told once all it asks is answered.
            let none = answers == nil ? String(localized: "Answered") : String(localized: "Skipped")
            return Given(
                question: ChatVisible.text(question["title"]?.string ?? ""),
                answers: given.isEmpty && more.isEmpty ? [.init(words: none)] : given, more: more)
        }
        if !all.isEmpty { all[all.count - 1].who = who(item, said: said, me: me, device: device) }
        return all
    }

    /// Questions the person answered: what they decided stays in sight.
    static func decided(_ item: ChatItem) -> Bool {
        item.kind == "ask" && item["of"]?.string == "choose" && item.state == "answered"
            && item["answer"]?["answers"] != nil
    }

    /// An approval that the person gave: of what the agent did, and in its line.
    static func allowed(_ item: ChatItem) -> Bool {
        guard item.kind == "ask", item["of"]?.string == "allow", item.state == "answered" else { return false }
        let chosen = item["answer"]?["choice"]?.string
        return item["choices"]?.array?.contains { $0["id"]?.string == chosen && $0["no"]?.bool == true } != true
    }

    /// Which it is of those that come one card at a time, beside its title and after what it is
    /// about, in the agent's word or two: "Layout · 2 of 3". A longer one would take the title its
    /// room. Those of one card have their names over it.
    static func aside(_ item: ChatItem) -> String? {
        guard let number = item["number"]?.int, let count = item["count"]?.int, count > 1 else { return nil }
        let about = item["questions"]?.array?.first?["header"]?.string.map { ChatVisible.text($0) }
            .flatMap { words($0) }.flatMap { $0.count <= 16 ? $0 : nil }
        return [about, String(localized: "\(number) of \(count)")].compactMap { $0 }.joined(separator: " · ")
    }
}

/// What the agent asks leave to do, on the plane above the field: what is
/// asked, in a scroll of its own; the two answers; the agent's standing
/// answers under them. Allow counts once the end of what is asked has been
/// in view. What is written in the field goes along with Don't Allow, as
/// "don't, do this instead". Whether to start on a plan is one press each
/// way, its first the blue one; the notes on its lines go with either. While
/// the keyboard is up it folds to its first line.
struct ChatApprovalCard: View {
    let item: ChatItem
    let feed: ChatFeed
    /// Someone was writing when it came: no press counts for 1.5 seconds.
    let typing: Bool
    var folded = false
    var unfold: (() -> Void)?
    /// How tall what is asked may stand before it scrolls: some seven lines
    /// of the change at the standard size, and never more than a third of the
    /// chat, for its answers stand under it.
    @ScaledMetric(relativeTo: .caption) private var sevenLines: CGFloat = 132
    @Environment(\.hasKeys) private var hasKeys
    @Environment(\.chatHeight) private var chat
    @Environment(\.dynamicTypeSize) private var size
    @Environment(Fleet.self) private var fleet
    private var room: CGFloat { min(sevenLines + (reason.over.isEmpty ? 0 : 54), max(96, chat / 3)) }
    /// When what was in the field went, or the last of what was said for it.
    @State private var emptied: ContinuousClock.Instant?
    @State private var position = ScrollPosition(idType: String.self)
    @State private var shown: Set<String> = []
    @State private var known = ChatAllowState()
    /// It has stood for the moment in which it takes nothing.
    private var ready: Bool { feed.stood == feed.stand(item) }
    /// It came into someone's typing, and shows that it waits.
    @State private var settles = false
    @State private var whole: ChatItem?
    /// The height of all of what is asked, laid out.
    @State private var content: CGFloat = 0

    /// The item as far as it is here: whole once fetched.
    private var asked: ChatItem { whole ?? item }
    private var choices: [ChatValue] { asked["choices"]?.array ?? [] }
    /// An edit shows its change; a command or a tool's arguments, as given.
    private var lines: [(text: String, tone: Int)] {
        if let diff = asked["diff"]?.string, !diff.isEmpty {
            return Self.change(diff, titled: asked["what"]?.string)
        }
        guard let code = asked["code"]?.string, !code.isEmpty else { return [] }
        return Self.lines(code, drawn: asked["drawn"]?.bool == true).map { ($0, 0) }
    }

    /// What is read before that, and what under it.
    private var reason: (over: String, under: String) { ChatAsk.reason(asked, over: !lines.isEmpty) }

    /// What the card of a change to `what` asks. One that takes just that
    /// away, whole, is no edit.
    static func asks(_ diff: String, _ what: String) -> String {
        let files = ChatChange.lines(diff).filter { $0.kind == .file || $0.kind == .gone }
        let gone = files.allSatisfy { $0.kind == .gone } && files.map(\.text).joined(separator: ", ") == what
        let what = ChatVisible.text(what)
        return gone ? String(localized: "Delete \(what)?") : String(localized: "Edit \(what)?")
    }

    /// A change's lines, the name of each file over its own, but where the
    /// card's title is just that name: the title is the agent's to choose, and
    /// what it calls its change need not say what that is made to.
    static func change(_ diff: String, titled what: String?) -> [(text: String, tone: Int)] {
        let lines = ChatChange.lines(diff)
        let told = lines.allSatisfy { $0.kind == .file ? $0.text == what : $0.kind != .gone }
        return lines.filter { !told || $0.kind != .file }.map { line in
            let tone =
                switch line.kind {
                case .same: 0
                case .added: 1
                case .removed: 2
                case .file, .gone, .place, .note: 3
                }
            return (ChatVisible.text(line.text), tone)
        }
    }

    /// A command's lines, each break it holds shown as ␊; not where the
    /// breaks are only the screen's that drew it (`drawn`).
    static func lines(_ code: String, drawn: Bool) -> [String] {
        let parts = code.split(separator: "\n", omittingEmptySubsequences: false)
        return parts.enumerated().map { at, part in
            ChatVisible.text(String(part)) + (!drawn && at < parts.count - 1 ? "␊" : "")
        }
    }

    /// Whether to start on a plan: it names the text it asks about. That of an
    /// older program does not, and is told by its no, which keeps planning.
    static func plan(_ item: ChatItem) -> Bool {
        item["of"]?.string == "allow"
            && (item["plan"]?.string != nil
                || (item["choices"]?.array ?? []).contains {
                    $0["no"]?.bool == true && $0["name"]?.string == "Keep Planning"
                })
    }

    /// The notes on its plan that wait: they go with any answer.
    private var noted: Int { asked["plan"]?.string.map { feed.writing.plans.waiting(on: $0).count } ?? 0 }

    /// The steps of the plan it asks about, as numbered in its words.
    private var steps: Int {
        let planned =
            asked["plan"]?.string.flatMap { plan in feed.items.first { $0.id == plan } }
            ?? asked["step"]?.string.flatMap { step in feed.items.first { $0.id == "planned-" + step } }
            ?? feed.items.last { $0.id.hasPrefix("planned-") }
        return (planned?.text ?? "").split(separator: "\n").filter { line in
            let trimmed = line.drop { $0 == " " }
            let digits = trimmed.prefix { $0.isNumber }
            return !digits.isEmpty && [".", ")"].contains(trimmed.dropFirst(digits.count).first.map(String.init) ?? "")
        }.count
    }

    private var sending: Bool { feed.answering.contains(item.id) || feed.isPressed(item) }

    private func send(_ choice: String, words: String? = nil, copy: [String] = []) {
        guard ready else { return }
        Task { await feed.answer(item, choice, words: words, copy: copy) }
    }

    private func fetch() {
        Task {
            if let reply = try? await feed.session.request(["do": "item", "id": item.id]),
                case .object(let fields)? = reply["item"], let full = ChatItem(ChatValue.object(fields))
            {
                whole = full
                known.fetched()
            } else {
                known.failed = true
            }
        }
    }

    /// What is asked has more than its title to read.
    private var hasBody: Bool {
        !lines.isEmpty || !ChatAsk.why(asked).isEmpty || !(asked["partial"]?.string ?? "").isEmpty
            || !(asked["what"]?.string ?? "").isEmpty
    }

    private func allow(_ choice: String) {
        switch ChatAsk.press(cut: item["cut"]?.bool == true, whole: known.whole, seenEnd: known.seenEnd || !hasBody) {
        case .fetch: fetch()
        case .show: showEnd()
        case .send: send(choice, copy: feed.bringing.chosen(item))
        }
    }

    /// Brings the end of what is asked into view; there, it has been seen.
    private func showEnd() {
        if folded { unfold?() }
        withAnimation {
            position.scrollTo(id: "after-end", anchor: .bottom)
        } completion: {
            known.seenEnd = true
        }
    }

    private func press(_ choice: ChatValue) {
        guard ready, let id = choice["id"]?.string else { return }
        // The no takes the words written for it along, and no others: also those still being said.
        if choice["no"]?.bool == true {
            if feed.waitsForTalk(item, then: { press(choice) }) { return }
            send(id, words: feed.instead)
        } else {
            allow(id)
        }
    }

    private func name(_ choice: ChatValue) -> String { ChatVisible.text(ChatWords.local(choice["name"]?.string ?? "")) }

    /// Several folders it asks about at once: each stands on a line of its own.
    private var folders: [String] {
        let folders = ChatAsk.folders(asked)
        return folders.count > 1 ? folders : []
    }

    private var title: String {
        // An edit names its file.
        if let diff = asked["diff"], let what = asked["what"]?.string, !what.isEmpty {
            return Self.asks(diff.string ?? "", what)
        }
        return ChatVisible.text(ChatWords.local(asked["title"]?.string ?? ""))
    }

    /// "+3 −1" of a change; "3 steps" of a plan; and which of several cards it is.
    private var trailing: Text? {
        let said = [amount, feed.cards].compactMap { $0 }
        return said.isEmpty ? nil : Text(verbatim: said.joined(separator: " · "))
    }

    private var amount: String? {
        if Self.plan(asked) {
            let count = steps
            return count == 0 ? nil : count == 1 ? String(localized: "1 step") : String(localized: "\(count) steps")
        }
        guard asked["diff"] != nil else { return nil }
        let (added, removed) = (lines.count { $0.tone == 1 }, lines.count { $0.tone == 2 })
        let sides = [added > 0 ? "+\(added)" : "", removed > 0 ? "−\(removed)" : ""].filter { !$0.isEmpty }
        return sides.isEmpty ? nil : sides.joined(separator: " ")
    }

    var body: some View {
        let main =
            choices.first { $0["main"]?.bool == true }
            ?? choices.first { $0["no"]?.bool != true && $0["standing"]?.bool != true }
        let no = choices.first { $0["no"]?.bool == true }
        let others = choices.filter { $0["id"] != main?["id"] && $0["id"] != no?["id"] }
        AskPlane(
            sign: .question,
            // Who asks, to VoiceOver: "Claude Code asks: Run this command?"
            title: Text(verbatim: title).accessibilityLabel(Text("\(feed.agentName) asks: \(title)")),
            trailing: trailing, folded: folded, unfold: unfold
        ) {
            ChatAskWhose(item: asked, feed: feed)
            if Self.plan(asked) {
                let count = no == nil ? 0 : noted
                if count > 0 {
                    Label(
                        count == 1 ? "1 note goes with your answer" : "\(count) notes go with your answer",
                        systemImage: "text.bubble"
                    )
                    .font(.subheadline).foregroundStyle(Ink.secondary).accessibilityIdentifier("ask-notes")
                }
                // One press each way, the first the blue one, keeping planning
                // last. What notes are for is another plan: with any, that is
                // the first.
                VStack(spacing: Measure.gap) {
                    if count > 0, let no {
                        let name: LocalizedStringKey =
                            count == 1 ? "Keep Planning with 1 Note" : "Keep Planning with \(count) Notes"
                        stacked(no, id: "ask-deny", main: true, name: Text(name))
                    }
                    if let main { stacked(main, id: "ask-allow", main: count == 0) }
                    ForEach(Array(others.enumerated()), id: \.offset) { _, choice in stacked(choice, id: nil, main: false) }
                    if count == 0, let no { stacked(no, id: "ask-deny", main: false) }
                }
                .buttonBorderShape(.capsule).font(.subheadline.weight(.semibold))
            } else {
                if hasBody { asking }
                let hidden = ChatAsk.hidden(lines: lines.count, shown: shown)
                if hidden > 0 && hasBody {
                    Button {
                        showEnd()
                    } label: {
                        Label(ChatAsk.moreLines(hidden), systemImage: "chevron.down").labelStyle(.titleAndIcon)
                            .font(.footnote).foregroundStyle(Ink.secondary)
                    }
                    .buttonStyle(.plain).accessibilityIdentifier("ask-more")
                }
                if let trust = asked.trust {
                    ChatTrustTicks(trust: trust, ask: item.id, bringing: feed.bringing)
                }
                answers(main: main, no: no)
                // The agent's standing answers: words under the two.
                ForEach(Array(others.enumerated()), id: \.offset) { _, choice in
                    Button(name(choice)) { press(choice) }
                        .buttonStyle(.plain).font(.footnote).multilineTextAlignment(.center)
                        .frame(maxWidth: .infinity, minHeight: 24)
                }
            }
            notes(choices: choices.isEmpty)
        }
        .disabled(settles || sending)
        .task(id: item.id) {
            if item["cut"]?.bool == true { fetch() }
            (feed.stood, settles) = (nil, typing)
            try? await Task.sleep(for: ChatAsk.settle(typing: typing))
            if Task.isCancelled { return }
            (feed.stood, settles) = (feed.stand(item), false)
            #if DEBUG
                // Pictures: -MoonshipTestCardEnd shows the command's last line.
                if ProcessInfo.processInfo.arguments.contains("-MoonshipTestCardEnd") {
                    try? await Task.sleep(for: .seconds(1))
                    position.scrollTo(id: "line-\(max(0, lines.count - 1))", anchor: .bottom)
                }
            #endif
        }
    }

    /// Don't Allow and Allow, side by side; one alone where the agent
    /// offers one.
    @ViewBuilder private func answers(main: ChatValue?, no: ChatValue?) -> some View {
        if let main, let no {
            AnswerPair(
                plain: Text(verbatim: name(no)), main: Text(verbatim: name(main)), plainID: "ask-deny", mainID: "ask-allow",
                onPlain: { press(no) }, onMain: { press(main) }
            )
            .background { keyed(main) }
        } else if let main {
            stacked(main, id: "ask-allow", main: true).buttonBorderShape(.capsule).font(.subheadline.weight(.semibold))
                .background { keyed(main) }
        } else if let no {
            stacked(no, id: "ask-deny", main: false).buttonBorderShape(.capsule).font(.subheadline.weight(.semibold))
        }
    }

    /// With words in the field, or while some are said for it, ⌘Return sends
    /// those, and allows nothing.
    private var sends: Bool { feed.writing.holdsWords || feed.talk.isBusy }

    /// What allows from a keyboard, there only while the keys are its own. A
    /// second press right after what was in the field went was meant for that,
    /// and so was one in the moment in which the card had not given them up yet.
    private func keyed(_ main: ChatValue) -> some View {
        ZStack {
            if hasKeys && !sends {
                Button("") {
                    if !sends, emptied.map({ .now - $0 > .seconds(1) }) ?? true { press(main) }
                }
                .keyboardShortcut(.return, modifiers: .command)
            }
        }
        .opacity(0).accessibilityHidden(true)
        .onChange(of: sends) { if !$1 { emptied = .now } }
    }

    private func stacked(_ choice: ChatValue, id: String?, main: Bool, name: Text? = nil) -> some View {
        Button {
            press(choice)
        } label: {
            (name ?? Text(verbatim: self.name(choice))).multilineTextAlignment(.center)
                .frame(maxWidth: .infinity, minHeight: 30)
        }
        .buttonStyle(ProminentWhen(main: main))
        .identified(id)
    }

    /// Why an answer did not go, the way to the Terminal, what is missing.
    @ViewBuilder private func notes(choices none: Bool) -> some View {
        if let said = feed.refused[item.id] {
            Text(verbatim: ChatWords.local(said)).font(.footnote).foregroundStyle(Ink.waitingText)
                .accessibilityIdentifier("ask-said")
        }
        // A followed conversation's card without choices is answered in its
        // Terminal; once an answer did not go, the way to where it can.
        if asked["action"]?["id"]?.string == "terminal", none || feed.refused[item.id] != nil {
            Button {
                feed.showTerminal()
            } label: {
                Text("Show Terminal").frame(maxWidth: .infinity, minHeight: 30)
            }
            .buttonStyle(ProminentWhen(main: none)).buttonBorderShape(.capsule).font(.subheadline.weight(.semibold))
            .accessibilityIdentifier("ask-terminal")
        }
        if whole?["cut"]?.bool == true {
            // Even the whole is cut, past 4 MB: said, as the program says it.
            Text("Only the first 4 MB are shown.").font(.footnote).foregroundStyle(Ink.waitingText)
        }
        if known.failed {
            Text("The rest didn’t come. Press again to fetch it.").font(.footnote)
                .foregroundStyle(Ink.waitingText).accessibilityIdentifier("ask-fetch-failed")
        }
    }

    /// What is asked, whole, in a scroll as tall as it is up to `room`.
    private var asking: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) { rows }
                .frame(maxWidth: .infinity, alignment: .leading).scrollTargetLayout()
        }
        .scrollPosition($position)
        .scrollBounceBehavior(.basedOnSize)
        .onScrollTargetVisibilityChange(idType: String.self, threshold: 0.01) { ids in
            shown = Set(ids)
            if shown.contains("after-end") { known.seenEnd = true }
        }
        .onScrollGeometryChange(for: CGFloat.self) {
            $0.contentSize.height
        } action: { _, height in
            content = height
        }
        .frame(height: min(room, max(content, 1)))
    }

    @ViewBuilder private var rows: some View {
        let lines = lines
        if let what = asked["what"]?.string, !what.isEmpty, asked["code"] != nil, asked["diff"] == nil {
            Text(verbatim: ChatVisible.text(what)).font(.footnote.monospaced()).foregroundStyle(Ink.secondary)
                .fixedSize(horizontal: false, vertical: true).padding(.bottom, 6).id("what")
        }
        let reason = reason
        if !reason.over.isEmpty {
            Text(verbatim: ChatVisible.text(ChatWords.shared.lines(reason.over))).font(.footnote)
                .foregroundStyle(Ink.secondary).fixedSize(horizontal: false, vertical: true).padding(.bottom, 8)
                .accessibilityIdentifier("ask-reason").id("reason")
        }
        ForEach(Array(lines.enumerated()), id: \.offset) { at, line in
            codeLine(line, first: at == 0, last: at == lines.count - 1).id("line-\(at)")
        }
        let folders = folders
        let trust = asked.trust
        if let trust {
            ChatTrustPlace(trust: trust, home: feed.home).id("place")
        } else if !folders.isEmpty, let host = fleet.computers.first(where: { $0.id == feed.home }) {
            Text(verbatim: fleet.computerName(host)).font(.footnote).padding(.bottom, 6)
                .accessibilityIdentifier("ask-place").id("place")
        }
        ForEach(Array(folders.enumerated()), id: \.offset) { at, folder in
            // Its end says which it is: a long one is cut in its middle, and
            // read out whole. Large words have no such line, and are whole.
            Text(verbatim: ChatVisible.text(folder)).font(.footnote.monospaced())
                .lineLimit(size.isAccessibilitySize ? nil : 1).truncationMode(.middle)
                .fixedSize(horizontal: false, vertical: true).padding(.top, at == 0 ? 0 : 6)
                .accessibilityIdentifier("ask-folder-\(at)").id("folder-\(at)")
        }
        let said = ["why": reason.under, "partial": asked["partial"]?.string ?? ""]
        ForEach(["why", "partial"].filter { said[$0]?.isEmpty == false }, id: \.self) { member in
            Text(verbatim: ChatVisible.text(ChatWords.shared.lines(said[member] ?? ""))).font(.footnote)
                .foregroundStyle(member == "partial" ? Ink.waitingText : Ink.secondary)
                .fixedSize(horizontal: false, vertical: true).padding(.top, 8)
                .id("after-" + member)
        }
        if lines.isEmpty, trust == nil, folders.isEmpty, let what = asked["what"]?.string, !what.isEmpty,
            asked["code"] == nil
        {
            // A tool's arguments, where nothing else says what is asked.
            Text(verbatim: ChatVisible.text(what)).font(.footnote.monospaced())
                .fixedSize(horizontal: false, vertical: true).id("after-what")
        }
        // The end of what is asked: once it has been in view, Allow counts.
        Color.clear.frame(height: 1).id("after-end")
    }

    /// A line of the change, its sign in a column of its own, tinted as
    /// what it adds or takes away; a command's line as given.
    private func codeLine(_ line: (text: String, tone: Int), first: Bool, last: Bool) -> some View {
        let diff = asked["diff"] != nil
        let sign = !diff || line.tone == 3 ? "" : line.tone == 1 ? "+" : line.tone == 2 ? "−" : " "
        let ink: Color = line.tone == 1 ? Ink.added : line.tone == 2 ? Ink.removed : .clear
        return HStack(alignment: .firstTextBaseline, spacing: 0) {
            if diff {
                Text(verbatim: sign).foregroundStyle(line.tone == 0 ? Ink.secondary : ink).frame(width: 18)
            }
            Text(verbatim: line.text.isEmpty ? " " : line.text)
                .foregroundStyle(line.tone == 3 ? Ink.secondary : Color.primary)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .font(.caption.monospaced())
        .padding(.vertical, 3).padding(.horizontal, diff ? 6 : 10)
        .background(diff ? ink.opacity(0.11) : Color.clear)
        .background(Plane.field)
        .clipShape(
            UnevenRoundedRectangle(
                topLeadingRadius: first ? 10 : 0, bottomLeadingRadius: last ? 10 : 0,
                bottomTrailingRadius: last ? 10 : 0, topTrailingRadius: first ? 10 : 0))
    }
}

/// A button of the plane, the blue one where it leads.
struct ProminentWhen: PrimitiveButtonStyle {
    let main: Bool

    func makeBody(configuration: Configuration) -> some View {
        if main {
            Button(role: configuration.role, action: configuration.trigger) { configuration.label }
                .buttonStyle(.borderedProminent).tint(Brand.blue)
        } else {
            Button(role: configuration.role, action: configuration.trigger) { configuration.label }
                .buttonStyle(PlainAnswer())
        }
    }
}

/// The words of a plan's stop, as every place of the window says them
/// (`plan_stop.rs`): a row's line, the line over a chat's field, the fold of
/// its turn and the bell's title. Never a failure's.
enum PlanStopWords {
    /// A time of the computer whose clock says `now`, as this phone's clock
    /// reads it: "09:24" today, "Fri 09:24" within the week, "22 Dec" later.
    static func when(_ at: UInt64, now: UInt64, phone: Date = .now) -> String {
        let date = date(at, now: now, phone: phone)
        let calendar = Calendar.current
        let days = calendar.dateComponents([.day], from: calendar.startOfDay(for: phone), to: calendar.startOfDay(for: date)).day ?? 0
        switch days {
        case ...0: return Clock.time(date, zone: calendar.timeZone)
        case 1...6: return date.formatted(.dateTime.weekday(.abbreviated)) + " " + Clock.time(date, zone: calendar.timeZone)
        default: return date.formatted(.dateTime.day().month(.abbreviated))
        }
    }

    /// A time of its computer's clock on this phone's.
    static func date(_ at: UInt64, now: UInt64, phone: Date = .now) -> Date {
        // How far its clock is ahead of this one, in whole seconds as both count.
        let ahead = Int64(clamping: now) - Int64(phone.timeIntervalSince1970.rounded(.down))
        return Date(timeIntervalSince1970: Double(Int64(clamping: at) - ahead))
    }

    /// The button that has it go on then: "Go On at 12:54".
    static func goOn(at: UInt64, now: UInt64) -> String { String(localized: "Go On at \(read(at, now: now))") }

    /// A time as it is read in a sentence: "12:58'de".
    static func read(_ at: UInt64, now: UInt64) -> String {
        ResetWords.when(date(at, now: now), now: .now, zone: .current, locale: .current)
    }

    /// A row's line: "Goes on at 12:54", "Plan used up", "Plan started anew
    /// at 09:34".
    static func line(_ stop: PlanStop, now: UInt64, phone: Date = .now, words: ChatWords = .shared) -> String {
        line(stop, now: now, clock: { when($0, now: now, phone: phone) }, words: words)
    }

    /// The Core's words (`PlanStop::line`), which the bell's entries say
    /// too: in the phone's language by the engine's table.
    static func line(_ stop: PlanStop, now: UInt64, clock: (UInt64) -> String, words: ChatWords = .shared) -> String {
        let english =
            switch (stop.caseAt(now), stop.until) {
            case (.goesOn, let at?): "Goes on at \(clock(at))"
            case (.goesOn, nil): "Goes on at the reset"
            case (.usedUp, let until?): "Plan used up until \(clock(until))"
            case (.usedUp, nil): "Plan used up"
            case (.anew, let until?): "Plan started anew at \(clock(until))"
            case (.anew, nil): "Plan started anew"
            case (.passed, _): "Its reset time passed"
            case (.willNotTerminal, let until?), (.willNotConversation, let until?):
                until <= now ? "Did not go on at \(clock(until))" : "Will not go on at \(clock(until))"
            case (.willNotTerminal, nil), (.willNotConversation, nil): "Will not go on at the reset"
            }
        return words.local(english)
    }

    /// The long words, over a chat's field: `whose` plan it is, "Work's
    /// plan" or "Its plan".
    static func long(_ stop: PlanStop, whose: String, now: UInt64, clock: (UInt64) -> String) -> String {
        switch (stop.caseAt(now), stop.until) {
        case (.willNotTerminal, _), (.willNotConversation, _):
            let then =
                switch stop.until {
                case let until? where until <= now: String(localized: "Did not go on at the reset")
                case let until?: String(localized: "Will not go on at \(clock(until))")
                case nil: String(localized: "Will not go on at the reset")
                }
            let why =
                stop.case == .willNotTerminal
                ? String(localized: "Moonship could not read the Terminal")
                : String(localized: "Moonship could not tell which conversation the chat holds")
            return "\(then): \(why)."
        case (.passed, _):
            return String(
                localized: "\(whose) stopped this turn. The reset time it gave has passed: send a message to go on.")
        case (.goesOn, let at?): return String(localized: "Goes on at \(clock(at)) unless you write first.")
        case (.anew, let until?): return String(localized: "\(whose) started anew at \(clock(until)).")
        case (.usedUp, let until?): return String(localized: "\(whose) is used up until \(clock(until)).")
        case (.goesOn, nil), (.anew, nil), (.usedUp, nil): return String(localized: "\(whose) is used up.")
        }
    }

    /// What a notice of it is called: "Claude Code reached its 5-hour
    /// limit", the Core's words (`PlanStop::title`), as the bell's entry
    /// says them.
    static func title(_ limit: String, agent: String, words: ChatWords = .shared) -> String {
        words.local("\(agent) reached its \(limit)")
    }

    /// The fold of a turn its plan stopped: for how long it worked, where
    /// that can be told (`plan_stop::fold`).
    static func fold(_ ms: Int?, words: ChatWords = .shared) -> String {
        // The phone's own words since 0.31, as the drawing has them: it
        // stopped, nothing failed.
        ms.flatMap(ChatTime.duration).map { String(localized: "Stopped at its plan’s limit after \($0)") }
            ?? String(localized: "Stopped at its plan’s limit")
    }
}

/// The agent can't go on: it isn't signed in, or its plan is used up. On the
/// plane above the field, unless a note of it already offers what helps.
struct ChatBlocked: View {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    var folded = false
    var unfold: (() -> Void)?
    /// The words went: a second tap sends no second one.
    @State private var sent = false
    @Environment(Fleet.self) private var fleet

    /// What is sent to have it go on. After a bare "continue" Claude Code goes on with the
    /// smaller model that it had fallen back to.
    static let words =
        "Continue where you left off. Retry with the same models you were using, including for subagents."

    /// What stops it, if anything does.
    enum Block: Equatable {
        case signIn
        /// Its plan stopped the last turn and nothing happened since (0.29).
        case going
        /// A chat of before 0.29: its limit, until when.
        case before(name: String, until: Double)
    }

    static func block(host: Computer, terminal: Terminal, feed: ChatFeed) -> Block? {
        func noted(_ helps: String...) -> Bool {
            feed.items.contains { $0.kind == "note" && ChatNote.actions($0).contains { helps.contains($0.id) } }
        }
        let limit = feed.state?["limit"].flatMap { $0 == .null ? nil : $0 }
        if feed.state?["signin"]?.bool == true, !noted("signin", "sign-in", "sign-in-here") { return .signIn }
        if feed.planStands { return .going }
        if feed.state?.can.contains("move") != true, let limit, let until = limit["until"]?.number,
            until > Date().timeIntervalSince1970 * 1000, !noted("continue-at-reset", "go-on")
        {
            return .before(name: ChatWords.local(limit["name"]?.string ?? ""), until: until)
        }
        return nil
    }

    /// The profile the chat runs in, and the one that would go on in its place.
    private var profile: AgentProfile? {
        host.layout.profiles[terminal.id].flatMap { id in host.agentProfiles?.first { $0.id == id } }
    }
    private var fallback: AgentProfile? {
        guard let profile, let to = host.fallback(for: profile.id) else { return nil }
        return host.agentProfiles?.first { $0.id == to }
    }

    var body: some View {
        let name = feed.hello.map(\.name).flatMap { $0.isEmpty ? nil : $0 } ?? String(localized: "The agent")
        switch Self.block(host: host, terminal: terminal, feed: feed) {
        case .signIn:
            NetLine(
                .needsYou,
                text: feed.signsSay(of: nil).map { Text(verbatim: $0) } ?? Text("\(name) is not signed in on this computer."),
                actionTitle: feed.signsHere ? Text("Sign In") : Text("Sign In in Terminal"), actionID: "chat-blocked-action"
            ) {
                feed.signIn()
            }
        case .going: goingOn
        case .before(let limit, let until):
            let time = Clock.time(Date(timeIntervalSince1970: until / 1000))
            AskPlane(sign: .limit, title: Text("Your \(limit) is used up until \(time)."), folded: folded, unfold: unfold) {
                EmptyView()
            }
        case nil: EmptyView()
        }
    }

    /// While its plan is used up (0.29), on one line: that it is, when it
    /// renews, and two ways on: going on at the reset, and Continue With
    /// another profile. Once set to go on, Don't Go On; once it started
    /// anew, Go On Now; where it could not go on, why. Until it renews there
    /// is nothing to do here: its row can leave the list for so long.
    @ViewBuilder private var goingOn: some View {
        let plan = profile.map { $0.name.isEmpty ? $0.agentTitle : $0.name }
        let stop = feed.state.flatMap { PlanStop(state: $0.fields) }
        // Times by its computer's clock, shown by this phone's.
        let now = host.clock() ?? UInt64(Date.now.timeIntervalSince1970)
        let until = stop?.until.flatMap { $0 > now ? $0 : nil }
        let can = feed.state?.can.contains("go-on") == true
        let clock = { (at: UInt64) in PlanStopWords.when(at, now: now) }
        let whose = plan.map { String(localized: "\($0)'s plan") } ?? String(localized: "Its plan")
        let (long, presses) = stop.map { Self.going($0, whose: whose, now: now, can: can, clock: clock) } ?? ("", [.carry])
        let state = stop?.caseAt(now)
        let title: String =
            switch state {
            case .usedUp?, nil: String(localized: "Plan used up")
            case .goesOn? where feed.state?.goOnTry != nil && until != nil: Self.again(feed.state?.goOnTry, at: until, now: now)
            case .goesOn?, .anew?: stop.map { PlanStopWords.line($0, now: now) } ?? long
            default: long
            }
        let waits = state == .usedUp || state == .goesOn
        // Which of its limits that is, and whose: each account has a plan of its own.
        let limit = stop.flatMap { $0.limit == PlanStop.unnamed ? nil : ChatWords.local($0.limit) }
        let which = waits ? [plan, limit].compactMap(\.self).joined(separator: " · ") : ""
        let carries =
            (presses.contains(.carry) || presses.contains(.at)) && feed.lastWholeTurn != nil
            && (fallback != nil || !feed.others(on: host, in: terminal).isEmpty)
        // One way on takes another's place as it is pressed.
        let stand = Self.stand(state)
        let taken = { (way: @escaping () -> Void) -> () -> Void in { if feed.stood == stand { way() } } }
        let goOn = taken(goOnNow)
        let carry = taken(carryOn)
        AskPlane(
            sign: .limit, title: Text(verbatim: title),
            trailing: state != .usedUp
                ? nil
                : until.map { Text("Renews at \(PlanStopWords.read($0, now: now))") } ?? Text("Reset time unknown"),
            folded: folded, unfold: unfold
        ) {
            if !which.isEmpty {
                Text(verbatim: which).font(.footnote).foregroundStyle(Ink.secondary)
                    .accessibilityIdentifier("chat-going-which")
            }
            switch state {
            case .usedUp?:
                if let until, can {
                    // Goes on by itself once the plan renews.
                    pair(
                        carry: carries ? carry : nil,
                        main: PlanStopWords.goOn(at: until, now: now),
                        id: "chat-going-at", act: taken { feed.ask(["do": "go-on", "at": "reset"]) })
                } else {
                    pair(
                        carry: carries ? carry : nil,
                        main: String(localized: "Go On Now"), id: "chat-going-now", act: goOn)
                }
            case .goesOn?:
                AnswerPair(
                    plain: Text("Don’t Go On"), main: Text("Go On Now"), plainID: "chat-going-off",
                    mainID: "chat-going-now",
                    onPlain: taken { feed.ask(["do": "go-on", "at": "off"]) }, onMain: goOn)
            default:
                if presses.contains(.now) {
                    pair(
                        carry: carries ? carry : nil,
                        main: String(localized: "Go On Now"), id: "chat-going-now", act: goOn)
                } else if carries {
                    Button(action: carry) { Text(verbatim: carryWords).frame(maxWidth: .infinity, minHeight: 30) }
                        .buttonStyle(ProminentWhen(main: true)).buttonBorderShape(.capsule)
                        .font(.subheadline.weight(.semibold))
                        .accessibilityIdentifier("chat-going-carry")
                }
            }
            if waits, let until, let row = host.row(of: terminal.id), host.putAway(row) == nil {
                let time = PlanStopWords.when(until, now: now)
                Button("Snooze Until \(time)") {
                    taken { fleet.snooze(row, on: host, for: Int(until - now), until: time, in: terminal) }()
                }
                .buttonStyle(.plain).font(.footnote).multilineTextAlignment(.center)
                .frame(maxWidth: .infinity, minHeight: 24)
                .accessibilityIdentifier("chat-going-snooze")
            }
        }
        .task(id: stand) {
            (feed.stood, sent) = (nil, false)
            try? await Task.sleep(for: ChatAsk.settle(typing: false))
            if !Task.isCancelled { feed.stood = stand }
        }
    }

    /// What of it is in front, as the feed's `stood` names it.
    static func stand(_ state: PlanStop.Case?) -> String { "plan/" + (state?.rawValue ?? "") }

    private func goOnNow() {
        guard !sent else { return }
        sent = true
        let asked = feed.ask(
            feed.session.seen(["do": "send", "text": Self.words, "files": [String](), "when": "now"]))
        Task { if await !asked.value { sent = false } }
    }

    /// Continue With… beside the way on, where there is a turn to go on from.
    @ViewBuilder private func pair(
        carry: (() -> Void)?, main: String, id: String, act: @escaping () -> Void
    ) -> some View {
        if let carry {
            AnswerPair(
                plain: Text(verbatim: carryWords), main: Text(verbatim: main), plainID: "chat-going-carry", mainID: id,
                onPlain: carry, onMain: act)
        } else {
            Button(action: act) { Text(verbatim: main).frame(maxWidth: .infinity, minHeight: 30) }
                .buttonStyle(.borderedProminent).tint(Brand.blue).buttonBorderShape(.capsule)
                .font(.subheadline.weight(.semibold))
                .accessibilityIdentifier(id)
        }
    }

    /// The profile that goes on in its place, or one the person chooses.
    private var carryWords: String {
        guard let fallback else { return String(localized: "Continue With…") }
        if goesWhole(fallback) { return String(localized: "Continue as \(fallback.name.nilIfEmpty ?? fallback.title)…") }
        return String(
            localized:
                "Continue with \(fallback.agent == profile?.agent ? (fallback.name.isEmpty ? fallback.title : fallback.name) : fallback.title)…"
        )
    }

    /// All of it can go on there, not a summary of it.
    private func goesWhole(_ other: AgentProfile) -> Bool {
        feed.accounts(on: host, in: terminal).contains { $0.id == other.id }
    }

    private func carryOn() {
        if let fallback, goesWhole(fallback) {
            feed.sheet = .carry(.account(fallback.id, limit: true))
        } else if let fallback {
            if let at = feed.lastWholeTurn,
                let words = feed.goOnWords(host: host, terminal: terminal, at: at, way: "continue", profile: fallback)
            {
                host.openAgent(words: words)
            }
        } else {
            feed.sheet = .elsewhere
        }
    }

    enum Press: Hashable { case off, now, at, carry }

    /// Its plan was used up still as it went on: when it tries again.
    static func again(_ one: (at: Int, of: Int)?, at: UInt64?, now: UInt64) -> String {
        guard let one, let at else { return "" }
        return String(localized: "Still used up. Tries again at \(PlanStopWords.read(at, now: now)) (\(one.at) of \(one.of)).")
    }

    /// What the line says and what it offers, case by case as the window's
    /// (`talk/going_on.rs`), in the words of its plan's stop.
    nonisolated static func going(
        _ stop: PlanStop, whose: String, now: UInt64, can: Bool, clock: (UInt64) -> String
    ) -> (String, [Press]) {
        let long = PlanStopWords.long(stop, whose: whose, now: now, clock: clock)
        switch stop.caseAt(now) {
        // Where it cannot be known, it did not go on, and says why.
        case .willNotTerminal, .willNotConversation:
            return (long, stop.until.map { $0 <= now } == true ? [.now, .carry] : [.carry])
        case .passed: return (long, [.carry])
        case .goesOn: return (long, [.off, .carry])
        case .anew: return (long, [.now])
        case .usedUp: return (long, stop.until != nil && can ? [.at, .carry] : [.carry])
        }
    }
}
