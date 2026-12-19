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
struct ChatWords: Sendable {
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
        /// place holds is never read as a place itself.
        func said(_ places: [Substring]) -> String {
            var said = ""
            var at = local.startIndex
            while at < local.endIndex {
                if local[at] == "%" {
                    let rest = local[local.index(after: at)...]
                    if rest.hasPrefix("@"), places.count == 1 {
                        said += places[0]
                        at = local.index(at, offsetBy: 2)
                        continue
                    }
                    let digits = rest.prefix { $0.isASCII && $0.isNumber }
                    let after = rest[digits.endIndex...]
                    if !digits.isEmpty, after.hasPrefix("$@"), let n = Int(digits), (1...places.count).contains(n) {
                        said += places[n - 1]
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

    init(_ entries: [String: String]) {
        var whole = [String: String]()
        var patterns = [Pattern]()
        for (key, local) in entries {
            let (_, places) = Pattern.split(key)
            if places?.isEmpty == true {
                whole[key] = local
            } else if let pattern = Pattern(key: key, local: local) {
                patterns.append(pattern)
            }
        }
        self.whole = whole
        // The most words of its own first, its places left out, as Android's
        // reader: "It did not start (%@)." before "%1$@ did not start (%2$@).";
        // of as many, by key, as each run the same.
        self.patterns = patterns.sorted { $0.length != $1.length ? $0.length > $1.length : $0.key < $1.key }
        across = self.patterns.filter { Self.sentences(of: $0.key).count > 1 }
    }

    /// The table for the phone's language: tr.lproj/Engine.strings; none in English.
    static let shared = ChatWords(
        Bundle.main.path(forResource: "Engine", ofType: "strings").flatMap {
            NSDictionary(contentsOfFile: $0) as? [String: String]
        }
            ?? [:])

    func local(_ english: String) -> String {
        if let local = whole[english] { return local }
        return Self.placed(english, in: patterns) ?? english
    }

    /// `english` as a key with places says it, the longest first.
    private static func placed(_ english: String, in patterns: [Pattern]) -> String? {
        for pattern in patterns {
            if let places = pattern.places(in: english) { return pattern.said(places) }
        }
        return nil
    }

    /// A note of the engine's, made of several sentences ("Went back to
    /// before “Fix it”. The files were taken back too."): as the table says
    /// it whole where it can, else each sentence on its own, where a key of
    /// one sentence never takes in the next. What the table does not know
    /// stays as it came. As Android's `EngineWords.sentences`.
    func sentences(_ english: String) -> String {
        if let local = whole[english] { return local }
        let parts = Self.sentences(of: english)
        guard parts.count > 1 else { return local(english) }
        if let local = Self.placed(english, in: across) { return local }
        return parts.map { part in
            let lead = part.prefix { $0 == " " }
            return String(lead) + local(String(part.dropFirst(lead.count)))
        }.joined()
    }

    /// Where one sentence ends and the next begins: after its stop, before
    /// the spaces and a capital, a digit or a quote. Each part keeps the
    /// spaces it begins with.
    static func sentences(of text: String) -> [Substring] {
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
    func lines(_ english: String) -> String {
        english.components(separatedBy: "\n").map(local).joined(separator: "\n")
    }

    static func local(_ english: String) -> String { shared.local(english) }
    static func sentences(_ english: String) -> String { shared.sentences(english) }
}

/// A chat's mode in its short word, for where its whole words do not fit
/// beside the model's chip: "Ask" for "Ask before edits", as the drawing
/// has it. None where the mode is the agent's own or short already.
enum ChatModeWord {
    static func short(_ english: String, bundle: Bundle = .main) -> String? {
        switch english {
        case "Ask before edits": String(localized: "Ask", bundle: bundle, comment: "A chat's mode in one word")
        case "Edit automatically", "Edit without asking", "Accept edits":
            String(localized: "Edit", bundle: bundle, comment: "A chat's mode in one word")
        case "Plan first", "Plan mode": String(localized: "Plan", bundle: bundle, comment: "A chat's mode in one word")
        case "Auto mode": String(localized: "Auto", bundle: bundle, comment: "A chat's mode in one word")
        case "Bypass permissions": String(localized: "Bypass", bundle: bundle, comment: "A chat's mode in one word")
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

    /// A card that comes while someone types takes nothing for a moment.
    static func settle(typing: Bool) -> Duration { typing ? .milliseconds(1500) : .zero }

    /// Lines of the command, not of the screen, that start below what is in
    /// view. `shown` holds "line-N" and, past the command, "after-…".
    static func hidden(lines: Int, shown: Set<String>) -> Int {
        if shown.contains(where: { $0.hasPrefix("after-") }) { return 0 }
        let seen = shown.compactMap { $0.hasPrefix("line-") ? Int($0.dropFirst(5)) : nil }
        guard let last = seen.max() else { return lines }
        return max(0, lines - 1 - last)
    }

    /// The line an answered card leaves, as the desktop words it: "Allowed
    /// cargo check · MacBook", "Don't Allow: rm -rf build · you, on the iPhone".
    static func line(_ item: ChatItem, said: String?, me: String, device: String) -> String {
        let answer = item["answer"]
        var words: String
        if item.state == "gone" {
            words = (item["title"]?.string ?? "") + " " + String(localized: "(withdrawn)")
        } else if item["trust"]?.bool == true {
            // "Trusted orbit", "Not trusted: orbit": the folder's last part.
            let named = (item["choices"]?.array ?? []).first { $0["id"]?.string == answer?["choice"]?.string }
            let folder = (item["what"]?.string ?? "").split(separator: "/").last.map(String.init) ?? ""
            words =
                named?["no"]?.bool == true
                ? String(localized: "Not trusted: \(folder)") : String(localized: "Trusted \(folder)")
        } else if item["of"]?.string == "allow" {
            let named = (item["choices"]?.array ?? []).first { $0["id"]?.string == answer?["choice"]?.string }
            let yes = named?["no"]?.bool != true
            let name = named?["name"]?.string
            if let name, yes, name.hasPrefix("Allow"), !name.contains(" ") {
                words = String(localized: "Allowed")
            } else if let name {
                words = ChatWords.local(name) + (yes ? "" : ":")
            } else {
                words = String(localized: "Answered")
            }
            // An edit says its file, not the first line of its change.
            let first =
                item["diff"] != nil
                ? (item["what"]?.string ?? "")
                : (item["short"]?.string ?? item["code"]?.string ?? item["what"]?.string ?? "")
                    .split(separator: "\n", omittingEmptySubsequences: true).first.map(String.init) ?? ""
            if !first.isEmpty && named?["standing"]?.bool != true { words += " " + first }
        } else {
            let each = given(item, said: said, me: me, device: device).map { $0.question + " " + $0.answer }
            words = each.joined(separator: "; ")
        }
        if item.state == "gone" { return ChatVisible.text(words) }
        return ChatVisible.text(words) + (who(item, said: said, me: me, device: device).map { " · " + $0 } ?? "")
    }

    private static func who(_ item: ChatItem, said: String?, me: String, device: String) -> String? {
        let you = device == "iPad" ? String(localized: "you, on the iPad") : String(localized: "you, on the iPhone")
        return said ?? item["answer"]?["by"]?.string.map { $0 == me ? you : $0 }
    }

    /// A question that was answered, its answer, and, at the last of a card,
    /// by whom.
    struct Given: Equatable {
        let question: String
        let answer: String
        var who: String?
    }

    static func given(_ item: ChatItem, said: String?, me: String, device: String) -> [Given] {
        let answers = item["answer"]?["answers"]
        var all = (item["questions"]?.array ?? []).map { question in
            let names = (answers?[question["id"]?.string ?? ""]?.strings ?? []).map { value in
                (question["choices"]?.array ?? []).first { $0["id"]?.string == value }?["name"]?.string ?? value
            }
            // Answered in the Terminal: what, is told once all it asks is answered.
            let none = answers == nil ? String(localized: "Answered") : String(localized: "Skipped")
            return Given(
                question: ChatVisible.text(question["title"]?.string ?? ""),
                answer: names.isEmpty ? none : ChatVisible.text(names.joined(separator: ", ")))
        }
        if !all.isEmpty { all[all.count - 1].who = who(item, said: said, me: me, device: device) }
        return all
    }

    /// Questions the person answered: what they decided stays in sight.
    static func decided(_ item: ChatItem) -> Bool {
        item.kind == "ask" && item["of"]?.string == "choose" && item.state == "answered"
            && item["answer"]?["answers"] != nil
    }

    /// Which of several questions a card shows: of its own, or of those
    /// asked one card at a time.
    static func place(_ item: ChatItem, index: Int) -> (Int, Int)? {
        let questions = item["questions"]?.array?.count ?? 0
        if questions == 1, let number = item["number"]?.int, let count = item["count"]?.int {
            return count > 1 ? (number, count) : nil
        }
        return questions > 1 ? (index + 1, questions) : nil
    }
}

/// An approval, over the composer: what is asked whole, Allow, the agent's
/// standing answers, Don't Allow. What is written in the composer goes
/// along as "don't, do this instead".
struct ChatApprovalCard: View {
    let item: ChatItem
    let feed: ChatFeed
    /// The room above the composer, the feed's included: the feed keeps 120
    /// points of it only while what is asked still shows whole (three rows or
    /// fewer) or at least its first three rows; else the card takes it.
    let room: CGFloat
    /// Someone was writing when it came: no press counts for 1.5 seconds.
    let typing: Bool
    @Environment(\.theme) private var theme
    @State private var position = ScrollPosition(idType: String.self)
    @State private var shown: Set<String> = []
    @State private var known = ChatAllowState()
    @State private var standingHeight: CGFloat = 0
    @State private var ready = false
    @State private var sending = false
    @State private var whole: ChatItem?
    @State private var rowHeight: CGFloat = 60
    /// The card's whole height and its scroll's: the rest is buttons, lines
    /// and padding, whatever the text size.
    @State private var total: CGFloat = 0
    @State private var scrolled: CGFloat = 0
    /// The height of all of what is asked, laid out.
    @State private var content: CGFloat = 0
    /// The standing answers stand under Allow, not after the end.
    @State private var pinned = false
    /// From the top of what is asked to the end of its third row, or of all
    /// of it where it has three rows or fewer.
    @State private var need: CGFloat = 0

    /// The item as far as it is here: whole once fetched.
    private var asked: ChatItem { whole ?? item }
    private var choices: [ChatValue] { asked["choices"]?.array ?? [] }
    /// An edit shows its change; a command or a tool's arguments, as given.
    private var lines: [(text: String, tone: Int)] {
        if let diff = asked["diff"]?.string, !diff.isEmpty {
            // A change ends with its last line's break: no empty line after it.
            return (diff.hasSuffix("\n") ? diff.dropLast() : Substring(diff))
                .split(separator: "\n", omittingEmptySubsequences: false)
                .filter { !$0.hasPrefix("---") && !$0.hasPrefix("+++") }
                .map {
                    (
                        ChatVisible.text(String($0)),
                        $0.hasPrefix("+") ? 1 : $0.hasPrefix("-") ? 2 : $0.hasPrefix("@@") ? 3 : 0
                    )
                }
        }
        guard let code = asked["code"]?.string, !code.isEmpty else { return [] }
        return Self.lines(code, drawn: asked["drawn"]?.bool == true).map { ($0, 0) }
    }

    /// A command's lines, each break it holds shown as ␊; not where the
    /// breaks are only the screen's that drew it (`drawn`).
    static func lines(_ code: String, drawn: Bool) -> [String] {
        let parts = code.split(separator: "\n", omittingEmptySubsequences: false)
        return parts.enumerated().map { at, part in
            ChatVisible.text(String(part)) + (!drawn && at < parts.count - 1 ? "␊" : "")
        }
    }

    private func send(_ choice: String, words: Bool) {
        guard ready, !sending else { return }
        sending = true
        feed.refused[item.id] = nil
        var line: [String: Any] = ["do": "answer", "ask": item.id, "choice": choice]
        let draft = feed.draft.trimmingCharacters(in: .whitespacesAndNewlines)
        if words, !draft.isEmpty { line["words"] = draft }
        Task {
            defer { sending = false }
            do {
                try await feed.session.request(line)
                // What was typed on since is the next message.
                if words, feed.draft.trimmingCharacters(in: .whitespacesAndNewlines) == draft { feed.draft = "" }
            } catch ChatFailure.refused(let words) {
                feed.refuse(item.id, words)
            } catch {}
        }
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

    private func allow(_ choice: String) {
        switch ChatAsk.press(cut: item["cut"]?.bool == true, whole: known.whole, seenEnd: known.seenEnd) {
        case .fetch: fetch()
        case .show: showEnd()
        case .send: send(choice, words: false)
        }
    }

    /// Brings the end of what is asked into view; there, it has been seen.
    private func showEnd() {
        withAnimation {
            position.scrollTo(id: "after-end", anchor: .bottom)
        } completion: {
            known.seenEnd = true
        }
    }

    private var standing: [ChatValue] { choices.filter { $0["standing"]?.bool == true } }
    /// The standing answers stay in sight under Allow while the room leaves
    /// what is asked at least 100 points; else they follow its end.
    /// What is not what is asked: buttons, lines and padding, as last laid
    /// out; a guess until then.
    private var extra: CGFloat { total > 0 ? total - scrolled : rowHeight + 64 }

    /// What the feed keeps of the room while what is asked has enough.
    static let feedKeeps: CGFloat = 120

    /// The height what is asked scrolls in: what the feed leaves, but never
    /// less than three rows of it, or all of it, while the room has them.
    private var askedHeight: CGFloat {
        max(44, min(room - extra, max(need, room - ChatApprovalCard.feedKeeps - extra)))
    }

    /// The standing answers stay in sight under Allow while that leaves what
    /// is asked at least 100 points and what must show; else they follow its end.
    private func placeStanding() {
        guard !standing.isEmpty else { return }
        // Pinning asks for a line's room more than staying pinned does, so the
        // "more lines" row they may bring can't swing them back and forth.
        let with = pinned ? extra : extra + standingHeight + 10
        let margin: CGFloat = pinned ? 0 : 48
        pinned = room - ChatApprovalCard.feedKeeps - with >= 100 + margin && room - with >= need + margin
    }

    private var standingButtons: some View {
        VStack(spacing: 10) {
            ForEach(Array(standing.enumerated()), id: \.offset) { _, choice in button(choice, main: false) }
        }
        .fixedSize(horizontal: false, vertical: true)
    }

    /// A button's words wrap; they never end in an ellipsis.
    private func label(_ words: String, height: CGFloat) -> some View {
        Text(verbatim: words).multilineTextAlignment(.center).lineLimit(nil)
            .frame(maxWidth: .infinity).padding(.vertical, 8).frame(minHeight: height)
    }

    private func button(_ choice: ChatValue, main: Bool) -> some View {
        Button {
            guard let id = choice["id"]?.string else { return }
            // A trust question takes no words: what is written waits in the queue.
            if choice["no"]?.bool == true {
                send(id, words: asked["trust"]?.bool != true)
            } else {
                allow(id)
            }
        } label: {
            label(ChatVisible.text(ChatWords.local(choice["name"]?.string ?? "")), height: 48)
        }
        .buttonStyle(.plain).chatFont(size: 16, weight: main ? .semibold : .medium)
        .foregroundStyle(main ? Color(rgb: theme.background) : .primary)
        .background(main ? Color.primary : Color(rgb: theme.foreground).opacity(0.08), in: .rect(cornerRadius: 14))
        .fixedSize(horizontal: false, vertical: true)
    }

    @ViewBuilder private var titleRow: some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            Image(systemName: "questionmark.circle.fill").foregroundStyle(Ink.waiting)
            let title = ChatVisible.text(ChatWords.local(asked["title"]?.string ?? ""))
            Text(verbatim: title)
                .chatFont(size: 16, weight: .semibold).fixedSize(horizontal: false, vertical: true)
                // Who asks, to VoiceOver: "Claude Code asks: Run this command?"
                .accessibilityLabel(Text("\(feed.agentName) asks: \(title)"))
        }
        .padding(.bottom, 6)
    }

    @ViewBuilder private var whatRow: some View {
        if let what = asked["what"]?.string, !what.isEmpty, asked["code"] != nil || asked["diff"] != nil {
            Text(verbatim: ChatVisible.text(what)).chatFont(size: 14.5, design: .monospaced)
                .foregroundStyle(Ink.secondary).fixedSize(horizontal: false, vertical: true)
                .padding(.bottom, 8)
        }
    }

    /// Why it asks, and what of it is missing.
    @ViewBuilder private func after(_ member: String) -> some View {
        if let words = asked[member]?.string, !words.isEmpty {
            Text(verbatim: ChatVisible.text(ChatWords.shared.lines(words))).chatFont(size: 14.5)
                .foregroundStyle(member == "partial" ? Ink.waitingText : Ink.secondary)
                .fixedSize(horizontal: false, vertical: true).padding(.top, 8)
        }
    }

    /// A tool's arguments, where nothing else says what is asked.
    @ViewBuilder private var afterWhat: some View {
        if lines.isEmpty, let what = asked["what"]?.string, !what.isEmpty, asked["code"] == nil {
            Text(verbatim: ChatVisible.text(what)).chatFont(size: 14.5, design: .monospaced)
                .fixedSize(horizontal: false, vertical: true).padding(.top, 4)
        }
    }

    /// What shows whatever the room: all of what is asked where it has three
    /// rows or fewer, else its head and first three rows.
    private var mustShow: some View {
        VStack(alignment: .leading, spacing: 0) {
            titleRow
            whatRow
            ForEach(Array(lines.prefix(3).enumerated()), id: \.offset) { at, line in codeText(at, line) }
            if lines.count <= 3 {
                after("why")
                after("partial")
                afterWhat
            }
        }
    }

    /// All of what is asked, from its title to its end.
    @ViewBuilder private var rows: some View {
        titleRow.id("title")
        whatRow.id("what")
        ForEach(Array(lines.enumerated()), id: \.offset) { at, line in codeLine(at, line) }
        ForEach(["why", "partial"].filter { !(asked[$0]?.string ?? "").isEmpty }, id: \.self) {
            after($0).id("after-" + $0)
        }
        if lines.isEmpty, !(asked["what"]?.string ?? "").isEmpty, asked["code"] == nil {
            afterWhat.id("after-what")
        }
        // The end of what is asked: once it has been in view, Allow counts.
        Color.clear.frame(height: 1).id("after-end")
        // Where the room is short, the standing answers follow the end.
        if !pinned && !standing.isEmpty { standingButtons.padding(.top, 10).id("after-standing") }
    }

    private func codeLine(_ at: Int, _ line: (text: String, tone: Int)) -> some View {
        codeText(at, line).id("line-\(at)")
    }

    private func codeText(_ at: Int, _ line: (text: String, tone: Int)) -> some View {
        let first = at == 0
        let last = at == lines.count - 1
        return Text(verbatim: line.text.isEmpty ? " " : line.text).chatFont(size: 14, design: .monospaced)
            .foregroundStyle(
                line.tone == 1 ? Ink.added : line.tone == 2 ? Ink.removed : line.tone == 3 ? Ink.secondary : .primary
            )
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 12)
            .background(line.tone == 1 ? Ink.added.opacity(0.12) : line.tone == 2 ? Ink.removed.opacity(0.12) : .clear)
            .padding(.top, first ? 10 : 0).padding(.bottom, last ? 10 : 0)
            .background(
                Color(rgb: theme.foreground).opacity(0.06),
                in: UnevenRoundedRectangle(
                    topLeadingRadius: first ? 10 : 0, bottomLeadingRadius: last ? 10 : 0,
                    bottomTrailingRadius: last ? 10 : 0, topTrailingRadius: first ? 10 : 0)
            )
    }

    var body: some View {
        let main =
            choices.first { $0["main"]?.bool == true }
            ?? choices.first { $0["no"]?.bool != true && $0["standing"]?.bool != true }
        let no = choices.first { $0["no"]?.bool == true }
        let hidden = ChatAsk.hidden(lines: lines.count, shown: shown)
        VStack(alignment: .leading, spacing: 10) {
            ScrollView {
                // A lazy stack guesses the height of what it has not laid out, and
                // keeps room for it: only for more rows than any screen has.
                if lines.count > 60 {
                    LazyVStack(alignment: .leading, spacing: 0) { rows }.scrollTargetLayout()
                } else {
                    VStack(alignment: .leading, spacing: 0) { rows }
                        .frame(maxWidth: .infinity, alignment: .leading).scrollTargetLayout()
                }
            }
            .scrollPosition($position)
            // What must show is measured laid out whole: the lazy stack lays out
            // only what is in sight.
            .background(alignment: .top) {
                mustShow.fixedSize(horizontal: false, vertical: true).hidden()
                    .onGeometryChange(for: CGFloat.self) {
                        $0.size.height
                    } action: {
                        need = $0
                    }
                // So are the standing answers, wherever they stand.
                standingButtons.hidden()
                    .onGeometryChange(for: CGFloat.self) {
                        $0.size.height
                    } action: {
                        standingHeight = $0
                    }
            }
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
            // As tall as what is asked, at most its share; where the screen is
            // shorter still, it gives way rather than push the composer off.
            .frame(maxHeight: min(askedHeight, content > 0 ? content : 44))
            .onGeometryChange(for: CGFloat.self) {
                $0.size.height
            } action: {
                scrolled = $0
            }
            if hidden > 0 {
                Button {
                    showEnd()
                } label: {
                    Label(ChatAsk.moreLines(hidden), systemImage: "chevron.down").labelStyle(
                        .titleAndIcon
                    )
                    .chatFont(size: 13.5).foregroundStyle(Ink.secondary)
                }
                .buttonStyle(.plain).accessibilityIdentifier("ask-more")
            }
            if let said = feed.refused[item.id] {
                Text(verbatim: ChatWords.local(said)).chatFont(size: 14).foregroundStyle(Ink.waitingText)
                    .accessibilityIdentifier(
                        "ask-said")
            }
            // Always in sight, one row: Don't Allow works at once, Allow once the end was seen.
            HStack(spacing: 10) {
                if let no { button(no, main: false).accessibilityIdentifier("ask-deny") }
                if let main {
                    button(main, main: true)
                        .keyboardShortcut(.return, modifiers: .command)
                        .accessibilityIdentifier("ask-allow")
                }
                // A followed conversation's card without choices is answered in its Terminal.
                if choices.isEmpty, asked["action"]?["id"]?.string == "terminal" {
                    Button {
                        feed.showTerminal()
                    } label: {
                        label(String(localized: "Show Terminal"), height: 48)
                    }
                    .buttonStyle(.plain).chatFont(size: 16, weight: .semibold)
                    .foregroundStyle(Color(rgb: theme.background))
                    .background(Color.primary, in: .rect(cornerRadius: 14))
                    .accessibilityIdentifier("ask-terminal")
                }
            }
            .dynamicTypeSize(...DynamicTypeSize.accessibility2)
            .onGeometryChange(for: CGFloat.self) {
                $0.size.height
            } action: {
                rowHeight = $0
            }
            if pinned && !standing.isEmpty { standingButtons }
            // Once an answer did not go: the way to where it can.
            if !choices.isEmpty, feed.refused[item.id] != nil, asked["action"]?["id"]?.string == "terminal" {
                Button {
                    feed.showTerminal()
                } label: {
                    label(String(localized: "Show Terminal"), height: 48)
                }
                .buttonStyle(.plain).chatFont(size: 16, weight: .medium)
                .background(Color(rgb: theme.foreground).opacity(0.08), in: .rect(cornerRadius: 14))
                .accessibilityIdentifier("ask-terminal")
            }
            if whole?["cut"]?.bool == true {
                // Even the whole is cut, past 4 MB: said, as the program says it.
                Text("Only the first 4 MB are shown.").chatFont(size: 14).foregroundStyle(Ink.waitingText)
            }
            if known.failed {
                Text("The rest didn't come. Press again to fetch it.").chatFont(size: 14)
                    .foregroundStyle(Ink.waitingText).accessibilityIdentifier("ask-fetch-failed")
            }
        }
        .disabled(!ready || sending)
        .padding(14)
        .background(Color(rgb: theme.foreground).opacity(0.05), in: .rect(cornerRadius: 22))
        .overlay { RoundedRectangle(cornerRadius: 22).strokeBorder(Ink.rule) }
        .padding(.horizontal, 10).padding(.bottom, 8)
        .onGeometryChange(for: CGFloat.self) {
            $0.size.height
        } action: {
            total = $0
        }
        .onChange(of: [room, total, scrolled, need, standingHeight], initial: true) { placeStanding() }
        .task(id: item.id) {
            if item["cut"]?.bool == true { fetch() }
            try? await Task.sleep(for: ChatAsk.settle(typing: typing))
            ready = true
            #if DEBUG
                // Pictures: -MoonshipTestCardEnd shows the command's last line.
                if ProcessInfo.processInfo.arguments.contains("-MoonshipTestCardEnd") {
                    try? await Task.sleep(for: .seconds(1))
                    position.scrollTo(id: "line-\(max(0, lines.count - 1))", anchor: .bottom)
                }
            #endif
        }
    }
}

/// A question, in the composer's place: one at a time, choices, "Something
/// else…", Skip and Answer.
struct ChatQuestionCard: View {
    let item: ChatItem
    let feed: ChatFeed
    let room: CGFloat
    let typing: Bool
    @Environment(\.theme) private var theme
    @State private var ready = false
    @State private var chrome: CGFloat = 160
    @State private var shown: CGFloat = 0
    @State private var index = 0
    @State private var chosen: [String: [String]] = [:]
    @State private var own: [String: String] = [:]
    @State private var rows = ScrollPosition(edge: .top)
    @State private var sending = false
    @FocusState private var writing: Bool

    private var questions: [ChatValue] { item["questions"]?.array ?? [] }

    private func toggle(_ question: String, _ choice: String, many: Bool) {
        var list = chosen[question] ?? []
        if many {
            if let at = list.firstIndex(of: choice) { list.remove(at: at) } else { list.append(choice) }
        } else {
            list = [choice]
            own[question] = nil
        }
        chosen[question] = list
    }

    /// Skip passes over this question; Answer keeps its choice. The last
    /// sends them all, as Android does.
    private func finish(skip: Bool) {
        let id = questions.indices.contains(index) ? questions[index]["id"]?.string ?? "" : ""
        if skip {
            chosen[id] = nil
            own[id] = nil
        }
        if index + 1 < questions.count {
            index += 1
            writing = false
            rows.scrollTo(edge: .top)
            return
        }
        sending = true
        feed.refused[item.id] = nil
        var answers = [String: [String]]()
        for question in questions {
            guard let id = question["id"]?.string else { continue }
            var list = chosen[id] ?? []
            if let words = ChatAsk.words(own[id]) { list.append(words) }
            answers[id] = list
        }
        Task {
            defer { sending = false }
            do {
                try await feed.session.request(["do": "answer", "ask": item.id, "answers": answers])
            } catch ChatFailure.refused(let words) {
                feed.refuse(item.id, words)
            } catch {}
        }
    }

    var body: some View {
        let question = questions.indices.contains(index) ? questions[index] : ChatValue.object([:])
        let id = question["id"]?.string ?? ""
        let many = question["many"]?.bool ?? false
        let none = (chosen[id] ?? []).isEmpty && ChatAsk.words(own[id]) == nil
        VStack(alignment: .leading, spacing: 12) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Image(systemName: "questionmark.circle.fill").foregroundStyle(Ink.waiting)
                let title = ChatVisible.text(question["title"]?.string ?? item["title"]?.string ?? "")
                Text(verbatim: title)
                    .chatFont(size: 16, weight: .semibold).fixedSize(horizontal: false, vertical: true)
                    .accessibilityLabel(Text("\(feed.agentName) asks: \(title)"))
                Spacer(minLength: 4)
                if let (number, count) = ChatAsk.place(item, index: index) {
                    Text("\(number) of \(count)").chatFont(size: 13.5, digits: true)
                        .foregroundStyle(Ink.secondary).accessibilityIdentifier("ask-place")
                }
            }
            ScrollView {
                VStack(alignment: .leading, spacing: 4) {
                    ForEach(Array((question["choices"]?.array ?? []).enumerated()), id: \.offset) { number, choice in
                        let choiceID = choice["id"]?.string ?? ""
                        let on = chosen[id]?.contains(choiceID) ?? false
                        Button {
                            toggle(id, choiceID, many: many)
                        } label: {
                            HStack(alignment: .top, spacing: 12) {
                                Image(
                                    systemName: many
                                        ? (on ? "checkmark.square.fill" : "square")
                                        : (on ? "largecircle.fill.circle" : "circle")
                                )
                                .chatFont(size: 20).foregroundStyle(on ? Color.primary : Ink.tertiary)
                                VStack(alignment: .leading, spacing: 2) {
                                    // The agent's own words: no table knows them.
                                    Text(verbatim: ChatVisible.text(choice["name"]?.string ?? "")).chatFont(size: 16)
                                    if let about = choice["about"]?.string {
                                        Text(verbatim: ChatVisible.text(about)).chatFont(size: 13.5)
                                            .foregroundStyle(
                                                Ink.secondary)
                                    }
                                }
                                .fixedSize(horizontal: false, vertical: true)
                                Spacer(minLength: 0)
                            }
                            .padding(12).contentShape(.rect)
                            .background(
                                on ? Color(rgb: theme.foreground).opacity(0.08) : .clear, in: .rect(cornerRadius: 14))
                        }
                        .buttonStyle(.plain)
                        // 1–9 choose, unless something else is being written.
                        .keyboardShortcut(
                            writing || number > 8
                                ? nil : KeyboardShortcut(KeyEquivalent(Character(String(number + 1))), modifiers: [])
                        )
                        .accessibilityAddTraits(on ? .isSelected : [])
                        .accessibilityIdentifier("ask-choice-" + choiceID)
                    }
                    if question["own"]?.bool == true {
                        HStack(alignment: .top, spacing: 12) {
                            let on = ChatAsk.words(own[id]) != nil
                            Image(
                                systemName: many
                                    ? (on ? "checkmark.square.fill" : "square")
                                    : (on ? "largecircle.fill.circle" : "circle")
                            )
                            .chatFont(size: 20).foregroundStyle(on ? Color.primary : Ink.tertiary)
                            TextField(
                                "Something else…", text: Binding(get: { own[id] ?? "" }, set: { own[id] = $0 }),
                                axis: .vertical
                            )
                            .chatFont(size: 16).lineLimit(1...5).focused($writing)
                            .accessibilityIdentifier("ask-own")
                            .onChange(of: own[id] ?? "") {
                                if !many && ChatAsk.words(own[id]) != nil { chosen[id] = [] }
                            }
                        }
                        .padding(12)
                    }
                }
            }
            .scrollBounceBehavior(.basedOnSize)
            // What is being written, at the end, stays in sight: as the keyboard comes, and as it grows.
            .scrollPosition($rows)
            .onChange(of: [writing ? 1 : 0, room, CGFloat((own[id] ?? "").count)]) {
                if writing { rows.scrollTo(edge: .bottom) }
            }
            .frame(maxHeight: max(72, room - chrome))
            .fixedSize(horizontal: false, vertical: true)
            .onGeometryChange(for: CGFloat.self) {
                $0.size.height
            } action: {
                shown = $0
            }
            if let said = feed.refused[item.id] {
                Text(verbatim: ChatWords.local(said)).chatFont(size: 14).foregroundStyle(Ink.waitingText)
            }
            HStack(spacing: 10) {
                Button {
                    finish(skip: true)
                } label: {
                    // With nothing to go on to, passing it over stops the agent.
                    Text(item["skip"]?.string == "stop" ? "Stop" : "Skip").frame(maxWidth: .infinity, minHeight: 48)
                }
                .buttonStyle(.plain).chatFont(size: 16, weight: .medium)
                .background(Color(rgb: theme.foreground).opacity(0.08), in: .rect(cornerRadius: 14))
                .accessibilityIdentifier("ask-skip")
                Button {
                    finish(skip: false)
                } label: {
                    Text("Answer").frame(maxWidth: .infinity, minHeight: 48)
                }
                .buttonStyle(.plain).chatFont(size: 16, weight: .semibold)
                .foregroundStyle(Color(rgb: theme.background))
                // Nothing chosen yet: it looks as unready as it is.
                .background(Color.primary.opacity(none ? 0.3 : 1), in: .rect(cornerRadius: 14))
                // Return is a new line in words of one's own.
                .keyboardShortcut(
                    writing ? KeyboardShortcut(.return, modifiers: .command) : .defaultAction
                )
                .disabled(none)
                .accessibilityIdentifier("ask-answer")
            }
            // Once an answer did not go: the way to where it can.
            if item["action"]?["id"]?.string == "terminal" {
                Button {
                    feed.showTerminal()
                } label: {
                    Text("Show Terminal").frame(maxWidth: .infinity, minHeight: 48).contentShape(.rect)
                }
                .buttonStyle(.plain).chatFont(size: 16, weight: .medium)
                .background(Color(rgb: theme.foreground).opacity(0.08), in: .rect(cornerRadius: 14))
                .accessibilityIdentifier("ask-terminal")
            }
        }
        .disabled(!ready || sending)
        .padding(14)
        .background(Color(rgb: theme.foreground).opacity(0.05), in: .rect(cornerRadius: 22))
        .overlay { RoundedRectangle(cornerRadius: 22).strokeBorder(Ink.rule) }
        .padding(.horizontal, 10).padding(.bottom, 8)
        // What isn't the choices: its title, the buttons and the edges.
        .onGeometryChange(for: CGFloat.self) {
            $0.size.height
        } action: {
            chrome = max(0, $0 - shown)
        }
        .task(id: item.id) {
            try? await Task.sleep(for: ChatAsk.settle(typing: typing))
            ready = true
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
        // How far its clock is ahead of this one, in whole seconds as both count.
        let ahead = Int64(clamping: now) - Int64(phone.timeIntervalSince1970.rounded(.down))
        let date = Date(timeIntervalSince1970: Double(Int64(clamping: at) - ahead))
        let calendar = Calendar.current
        let days = calendar.dateComponents([.day], from: calendar.startOfDay(for: phone), to: calendar.startOfDay(for: date)).day ?? 0
        switch days {
        case ...0: return date.formatted(date: .omitted, time: .shortened)
        case 1...6: return date.formatted(.dateTime.weekday(.abbreviated).hour().minute())
        default: return date.formatted(.dateTime.day().month(.abbreviated))
        }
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
    /// limit".
    /// limit", the Core's words (`PlanStop::title`), as the bell's entry
    /// says them.
    static func title(_ limit: String, agent: String, words: ChatWords = .shared) -> String {
        words.local("\(agent) reached its \(limit)")
    }

    /// The fold of a turn its plan stopped: for how long it worked, where
    /// that can be told (`plan_stop::fold`).
    static func fold(_ ms: Int?, words: ChatWords = .shared) -> String {
        words.local(ms.flatMap(ChatTime.duration).map { "Plan ran out after \($0)" } ?? "Plan ran out")
    }
}

/// The agent can't go on: its limit, or it isn't signed in. Over the
/// composer, unless the agent's own note already says it with its action.
struct ChatBlocked: View {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    @Environment(\.theme) private var theme

    private func noted(_ action: String) -> Bool {
        feed.items.contains { $0.kind == "note" && $0["action"]?["id"]?.string == action }
    }

    /// The profile the chat runs in, and the one that would go on in its place.
    private var profile: AgentProfile? {
        host.layout.profiles[terminal.id].flatMap { id in host.agentProfiles?.first { $0.id == id } }
    }
    private var fallback: AgentProfile? {
        guard let profile, let to = host.fallback(for: profile.id) else { return nil }
        return host.agentProfiles?.first { $0.id == to }
    }

    /// Its plan stopped it, and nothing runs or asks.
    private var quiet: Bool {
        !["working", "asking", "compacting", "stopping", "starting"].contains(feed.state?.phase ?? "")
            && !terminal.followed
    }

    var body: some View {
        let name = feed.hello.map(\.name).flatMap { $0.isEmpty ? nil : $0 } ?? String(localized: "The agent")
        let limit = feed.state?["limit"].flatMap { $0 == .null ? nil : $0 }
        // Its plan stopped the last turn and nothing happened since (0.29).
        let usedUp = feed.state?["usedUp"].flatMap { $0.object == nil ? nil : $0 }
        if feed.state?["signin"]?.bool == true, !noted("signin") {
            line(
                String(localized: "\(name) is not signed in on this computer."),
                action: String(localized: "Sign In in Terminal")
            ) {
                // Signing in happens in the agent's own program: the chat goes on as a Terminal for it.
                if feed.state?["follows"]?.bool == true { return feed.showTerminal() }
                Task { try? await feed.session.request(["do": "form", "form": "terminal"]) }
            }
        } else if quiet, usedUp != nil || feed.state?.goOn != nil {
            goingOn(usedUp)
        } else if feed.state?.can.contains("move") != true, let limit, let until = limit["until"]?.number,
            until > Date().timeIntervalSince1970 * 1000, !noted("continue-at-reset")
        {
            // A chat of before 0.29: what it says, as it was.
            let time = Date(timeIntervalSince1970: until / 1000).formatted(date: .omitted, time: .shortened)
            let name = ChatWords.local(limit["name"]?.string ?? "")
            line(String(localized: "Your \(name) is used up until \(time)."), action: nil) {}
        }
    }

    /// The line while its plan is used up (0.29), as the window's: Go On at
    /// the reset, Don't Go On, Go On Now once it started anew, and Continue
    /// with the profile that goes on in its place; where it could not go on,
    /// or its reset had passed already, why.
    @ViewBuilder private func goingOn(_ usedUp: ChatValue?) -> some View {
        let plan = profile.map { $0.name.isEmpty ? $0.agentTitle : $0.name }
        let stop = feed.state.flatMap { PlanStop(state: $0.fields) }
        // Times by its computer's clock, shown by this phone's.
        let now = host.clock() ?? UInt64(Date.now.timeIntervalSince1970)
        let until = stop?.until
        let can = feed.state?.can.contains("go-on") == true
        let clock = { (at: UInt64) in PlanStopWords.when(at, now: now) }
        let whose = plan.map { String(localized: "\($0)'s plan") } ?? String(localized: "Its plan")
        let (words, presses) = stop.map { Self.going($0, whose: whose, now: now, can: can, clock: clock) } ?? ("", [.carry])
        VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 10) {
                PlanRing(left: .share(0, .failed), size: 15)
                Text(verbatim: words).chatFont(size: 14.5).fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("chat-going-on")
            }
            HStack(spacing: 8) {
                ForEach(presses, id: \.self) { press in
                    switch press {
                    case .off:
                        button(String(localized: "Don't Go On"), id: "off") { feed.ask(["do": "go-on", "at": "off"]) }
                    case .now:
                        button(String(localized: "Go On Now"), id: "now", main: true) {
                            feed.ask(["do": "send", "text": "continue", "files": [String](), "when": "now"])
                        }
                    case .at:
                        button(String(localized: "Go On at \(until.map(clock) ?? "")"), id: "at", main: true) {
                            feed.ask(["do": "go-on", "at": "reset"])
                        }
                    case .carry:
                        if feed.lastWholeTurn != nil { carry }
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 14).padding(.vertical, 10)
        .background(Ink.waiting.opacity(theme.isDark ? 0.12 : 0.09), in: .rect(cornerRadius: 12))
        .padding(.horizontal, 12).padding(.bottom, 6)
    }

    /// Continue with the profile that goes on in its place, or with one
    /// the person chooses.
    @ViewBuilder private var carry: some View {
        if let fallback {
            button(
                String(
                    localized:
                        "Continue with \(fallback.agent == profile?.agent ? (fallback.name.isEmpty ? fallback.title : fallback.name) : fallback.title)"
                ), id: "carry"
            ) {
                if let at = feed.lastWholeTurn,
                    let words = feed.goOnWords(host: host, terminal: terminal, at: at, way: "continue", profile: fallback)
                {
                    host.openAgent(words: words)
                }
            }
        } else {
            button(String(localized: "Continue With…"), id: "carry") { feed.sheet = .continueWith }
        }
    }

    enum Press: Hashable { case off, now, at, carry }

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

    private func button(_ words: String, id: String, main: Bool = false, act: @escaping () -> Void) -> some View {
        Button(action: act) {
            Text(verbatim: words).chatFont(size: 14, weight: main ? .semibold : .medium).lineLimit(1)
                .padding(.horizontal, 12).frame(minHeight: 34)
                .background(Color(rgb: theme.foreground).opacity(main ? 0.14 : 0.08), in: .rect(cornerRadius: 9))
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("chat-going-" + id)
    }

    private func line(_ words: String, action: String?, act: @escaping () -> Void) -> some View {
        HStack(spacing: 10) {
            Image(systemName: "exclamationmark.circle").foregroundStyle(Ink.waitingText)
            Text(verbatim: words).chatFont(size: 14.5).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 6)
            if let action {
                Button(action, action: act).buttonStyle(.plain).chatFont(size: 14.5, weight: .semibold)
                    .accessibilityIdentifier("chat-blocked-action")
            }
        }
        .padding(.horizontal, 14).padding(.vertical, 10)
        .background(Color(rgb: theme.foreground).opacity(0.06), in: .rect(cornerRadius: 12))
        .padding(.horizontal, 12).padding(.bottom, 6)
    }
}
