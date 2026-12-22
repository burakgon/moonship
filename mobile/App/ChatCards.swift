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

    /// The no of an approval that words can go with: what to do instead. The
    /// question of trust takes none, and what only the Terminal answers has none.
    static func no(_ card: ChatItem?) -> String? {
        guard let card, card["trust"]?.bool != true else { return nil }
        return (card["choices"]?.array ?? []).first { $0["no"]?.bool == true }?["id"]?.string
    }

    /// The approval that the field's words are for, once `words` are written
    /// where `before` stood: the one that stood over the empty field as they
    /// were begun, and no other after it. Words begun before a card came are
    /// a message of their own, and never its answer.
    static func card(for words: String, over before: String, written: String?, asked: ChatItem?) -> String? {
        if Self.words(words) == nil { return nil }
        if Self.words(before) == nil { return no(asked) == nil ? nil : asked?.id }
        return written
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

/// What the agent asks leave to do, on the plane above the field: what is
/// asked, in a scroll of its own; the two answers; the agent's standing
/// answers under them. Allow counts once the end of what is asked has been
/// in view. What is written in the field goes along with Don't Allow, as
/// "don't, do this instead". Whether to start on a plan is one press each
/// way, its first the blue one. While the keyboard is up it folds to its
/// first line.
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
    @Environment(\.chatHeight) private var chat
    private var room: CGFloat { min(sevenLines, max(96, chat / 3)) }
    @State private var position = ScrollPosition(idType: String.self)
    @State private var shown: Set<String> = []
    @State private var known = ChatAllowState()
    @State private var ready = false
    @State private var whole: ChatItem?
    /// The height of all of what is asked, laid out.
    @State private var content: CGFloat = 0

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

    /// Whether to start on a plan: its no keeps planning, as every agent
    /// names it.
    static func plan(_ item: ChatItem) -> Bool {
        item["of"]?.string == "allow"
            && (item["choices"]?.array ?? []).contains { $0["no"]?.bool == true && $0["name"]?.string == "Keep Planning" }
    }

    /// The steps of the plan it asks about, as numbered in its words.
    private var steps: Int {
        let planned =
            asked["step"]?.string.flatMap { step in feed.items.first { $0.id == "planned-" + step } }
            ?? feed.items.last { $0.id.hasPrefix("planned-") }
        return (planned?.text ?? "").split(separator: "\n").filter { line in
            let trimmed = line.drop { $0 == " " }
            let digits = trimmed.prefix { $0.isNumber }
            return !digits.isEmpty && [".", ")"].contains(trimmed.dropFirst(digits.count).first.map(String.init) ?? "")
        }.count
    }

    private var sending: Bool { feed.answering.contains(item.id) }

    private func send(_ choice: String, words: String? = nil) {
        guard ready else { return }
        Task { await feed.answer(item, choice, words: words) }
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
        !lines.isEmpty || !(asked["why"]?.string ?? "").isEmpty || !(asked["partial"]?.string ?? "").isEmpty
            || !(asked["what"]?.string ?? "").isEmpty
    }

    private func allow(_ choice: String) {
        switch ChatAsk.press(cut: item["cut"]?.bool == true, whole: known.whole, seenEnd: known.seenEnd || !hasBody) {
        case .fetch: fetch()
        case .show: showEnd()
        case .send: send(choice)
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
        guard let id = choice["id"]?.string else { return }
        // The no takes the words written for it along, and no others.
        if choice["no"]?.bool == true {
            send(id, words: feed.instead)
        } else {
            allow(id)
        }
    }

    private func name(_ choice: ChatValue) -> String { ChatVisible.text(ChatWords.local(choice["name"]?.string ?? "")) }

    /// A folder's last part, where the agent asks to be trusted there.
    private var trustedFolder: String? {
        guard asked["trust"]?.bool == true else { return nil }
        let folder = (asked["what"]?.string ?? "").split(separator: "/").last.map(String.init) ?? ""
        return folder.isEmpty ? nil : folder
    }
    private var trusts: Bool { trustedFolder != nil }

    private var title: String {
        // A folder's trust (0.31), as drawn: who asks, and where.
        if let folder = trustedFolder {
            return String(localized: "\(feed.agentName) asks whether it may work in \(folder).")
        }
        // An edit names its file.
        if asked["diff"] != nil, let what = asked["what"]?.string, !what.isEmpty {
            return String(localized: "Edit \(ChatVisible.text(what))?")
        }
        return ChatVisible.text(ChatWords.local(asked["title"]?.string ?? ""))
    }

    /// "+3 −1" of a change; "3 steps" of a plan.
    private var trailing: Text? {
        if Self.plan(asked) {
            let count = steps
            return count == 0 ? nil : Text(count == 1 ? "1 step" : "\(count) steps")
        }
        guard asked["diff"] != nil else { return nil }
        let added = lines.filter { $0.tone == 1 }.count
        let removed = lines.filter { $0.tone == 2 }.count
        return Text(verbatim: "+\(added) −\(removed)")
    }

    var body: some View {
        let main =
            choices.first { $0["main"]?.bool == true }
            ?? choices.first { $0["no"]?.bool != true && $0["standing"]?.bool != true }
        let no = choices.first { $0["no"]?.bool == true }
        let others = choices.filter { $0["id"] != main?["id"] && $0["id"] != no?["id"] }
        AskPlane(
            sign: .question,
            // Who asks, to VoiceOver: "Claude Code asks: Run this command?"; a
            // folder's trust says so in its own words.
            title: Text(verbatim: title).accessibilityLabel(
                trusts ? Text(verbatim: title) : Text("\(feed.agentName) asks: \(title)")),
            trailing: trailing, folded: folded, unfold: unfold
        ) {
            if Self.plan(asked) {
                // One press each way, the first the blue one, keeping planning last.
                VStack(spacing: Measure.gap) {
                    if let main { stacked(main, id: "ask-allow", main: true) }
                    ForEach(Array(others.enumerated()), id: \.offset) { _, choice in stacked(choice, id: nil, main: false) }
                    if let no { stacked(no, id: "ask-deny", main: false) }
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
                            .font(.footnote).foregroundStyle(.secondary)
                    }
                    .buttonStyle(.plain).accessibilityIdentifier("ask-more")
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
        .disabled(!ready || sending)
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

    /// Don't Allow and Allow, side by side; one alone where the agent
    /// offers one.
    @ViewBuilder private func answers(main: ChatValue?, no: ChatValue?) -> some View {
        if let main, let no {
            AnswerPair(
                plain: Text(verbatim: name(no)), main: Text(verbatim: name(main)), plainID: "ask-deny", mainID: "ask-allow",
                onPlain: { press(no) }, onMain: { press(main) }
            )
            .background {
                Button("") { press(main) }.keyboardShortcut(.return, modifiers: .command).opacity(0)
                    .accessibilityHidden(true)
            }
        } else if let main {
            stacked(main, id: "ask-allow", main: true).buttonBorderShape(.capsule).font(.subheadline.weight(.semibold))
                .keyboardShortcut(.return, modifiers: .command)
        } else if let no {
            stacked(no, id: "ask-deny", main: false).buttonBorderShape(.capsule).font(.subheadline.weight(.semibold))
        }
    }

    private func stacked(_ choice: ChatValue, id: String?, main: Bool) -> some View {
        Button {
            press(choice)
        } label: {
            Text(verbatim: name(choice)).multilineTextAlignment(.center).frame(maxWidth: .infinity, minHeight: 30)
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
            Text("The rest didn't come. Press again to fetch it.").font(.footnote)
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
        if let what = asked["what"]?.string, !what.isEmpty, asked["code"] != nil, asked["diff"] == nil {
            Text(verbatim: ChatVisible.text(what)).font(.footnote.monospaced()).foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true).padding(.bottom, 6).id("what")
        }
        ForEach(Array(lines.enumerated()), id: \.offset) { at, line in codeLine(at, line).id("line-\(at)") }
        ForEach(["why", "partial"].filter { !(asked[$0]?.string ?? "").isEmpty }, id: \.self) { member in
            Text(verbatim: ChatVisible.text(ChatWords.shared.lines(asked[member]?.string ?? ""))).font(.footnote)
                .foregroundStyle(member == "partial" ? Ink.waitingText : .secondary)
                .fixedSize(horizontal: false, vertical: true).padding(.top, 8)
                .id("after-" + member)
        }
        if lines.isEmpty, let what = asked["what"]?.string, !what.isEmpty, asked["code"] == nil {
            // A tool's arguments, where nothing else says what is asked.
            Text(verbatim: ChatVisible.text(what)).font(.footnote.monospaced())
                .fixedSize(horizontal: false, vertical: true).id("after-what")
        }
        // The end of what is asked: once it has been in view, Allow counts.
        Color.clear.frame(height: 1).id("after-end")
    }

    /// A line of the change, its sign in a column of its own, tinted as
    /// what it adds or takes away; a command's line as given.
    private func codeLine(_ at: Int, _ line: (text: String, tone: Int)) -> some View {
        let diff = asked["diff"] != nil
        let sign = !diff || line.tone == 3 ? "" : line.tone == 1 ? "+" : line.tone == 2 ? "−" : " "
        let words = diff && line.tone != 3 && !line.text.isEmpty ? String(line.text.dropFirst()) : line.text
        let ink: Color = line.tone == 1 ? Ink.added : line.tone == 2 ? Ink.removed : .clear
        return HStack(alignment: .firstTextBaseline, spacing: 0) {
            if diff {
                Text(verbatim: sign).foregroundStyle(line.tone == 0 ? Color.secondary : ink).frame(width: 18)
            }
            Text(verbatim: words.isEmpty ? " " : words)
                .foregroundStyle(line.tone == 3 ? Color.secondary : Color.primary)
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .font(.caption.monospaced())
        .padding(.vertical, 3).padding(.horizontal, diff ? 6 : 10)
        .background(diff ? ink.opacity(0.11) : Color.clear)
        .background(Plane.field)
        .clipShape(
            UnevenRoundedRectangle(
                topLeadingRadius: at == 0 ? 10 : 0, bottomLeadingRadius: at == lines.count - 1 ? 10 : 0,
                bottomTrailingRadius: at == lines.count - 1 ? 10 : 0, topTrailingRadius: at == 0 ? 10 : 0))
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

/// A question, on the plane above the field: one at a time, its choices as
/// rows, Skip and Answer. What is written in the field is the answer of
/// one's own: Answer, or the field's send, takes it.
struct ChatQuestionCard: View {
    let item: ChatItem
    let feed: ChatFeed
    let typing: Bool
    /// The agent asks it now; else it is in sight a moment after it went,
    /// and takes no answer (0.31).
    var live = true
    var folded = false
    var unfold: (() -> Void)?
    /// How tall its choices may stand before they scroll: four or five of
    /// them at the standard size, and never more than a third of the chat.
    @ScaledMetric(relativeTo: .body) private var fiveRows: CGFloat = 200
    @Environment(\.chatHeight) private var chat
    private var room: CGFloat { min(fiveRows, max(96, chat / 3)) }
    @State private var ready = false
    @State private var index = 0
    @State private var chosen: [String: [String]] = [:]
    @State private var own: [String: String] = [:]
    @State private var rows = ScrollPosition(edge: .top)
    @State private var sending = false
    @State private var taken = false
    @State private var content: CGFloat = 0

    private var questions: [ChatValue] { item["questions"]?.array ?? [] }

    private func toggle(_ question: String, _ choice: String, many: Bool) {
        var list = chosen[question] ?? []
        if many {
            if let at = list.firstIndex(of: choice) { list.remove(at: at) } else { list.append(choice) }
        } else {
            // One choice takes the place of words of one's own, the field's too.
            list = [choice]
            own[question] = nil
            if ChatAsk.words(feed.draft) != nil {
                feed.draft = ""
                feed.typed()
            }
        }
        chosen[question] = list
    }

    /// Skip passes over this question; Answer keeps its choice and what the
    /// field holds. The last sends them all, as Android does.
    private func finish(skip: Bool) {
        let question = questions.indices.contains(index) ? questions[index] : ChatValue.object([:])
        let id = question["id"]?.string ?? ""
        if skip {
            chosen[id] = nil
            own[id] = nil
        } else if let words = ChatAsk.words(feed.draft) {
            // The field's words: this question's answer of one's own.
            own[id] = words
            if question["many"]?.bool != true { chosen[id] = [] }
            feed.draft = ""
            feed.typed()
        }
        if index + 1 < questions.count {
            index += 1
            rows.scrollTo(edge: .top)
            return
        }
        guard live else {
            feed.refused[item.id] = String(
                localized: "The agent is not asking this right now. Answer once it asks again; what you chose and wrote stays.")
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
                // Answered: nothing of it is carried nor kept.
                feed.questions.answered(print: QuestionBook.print(item))
            } catch ChatFailure.refused(let words) {
                feed.refuse(item.id, words)
            } catch {}
        }
    }

    /// What was chosen and written for it, kept with the conversation.
    private var kept: QuestionDraft { QuestionDraft(index: index, chosen: chosen, own: own) }

    /// Its kept draft taken up once the book follows this card: before
    /// that, nothing here is written over it.
    private func takeUp(_ draft: QuestionDraft) {
        guard feed.questions.ask == item.id else { return }
        taken = true
        guard draft != kept else { return }
        index = min(max(draft.index, 0), max(questions.count - 1, 0))
        chosen = draft.chosen
        own = draft.own
    }

    var body: some View {
        card
            .onAppear { takeUp(feed.questions.draft) }
            .onChange(of: kept) { _, now in
                if taken, feed.questions.ask == item.id, feed.questions.draft != now { feed.questions.draft = now }
            }
            // Taken up again by its question, from another id or a restart.
            .onChange(of: feed.questions.draft) { _, draft in takeUp(draft) }
            .onChange(of: feed.questions.ask) { _, _ in takeUp(feed.questions.draft) }
            // The field sent its words while it stands: they answer it.
            .onReceive(NotificationCenter.default.publisher(for: .answerChatQuestion)) { note in
                if (note.object as? String) == item.id, ready, !sending { finish(skip: false) }
            }
    }

    @ViewBuilder private var card: some View {
        let question = questions.indices.contains(index) ? questions[index] : ChatValue.object([:])
        let id = question["id"]?.string ?? ""
        let many = question["many"]?.bool ?? false
        let none =
            (chosen[id] ?? []).isEmpty && ChatAsk.words(own[id]) == nil && ChatAsk.words(feed.draft) == nil
        let title = ChatVisible.text(question["title"]?.string ?? item["title"]?.string ?? "")
        let place = ChatAsk.place(item, index: index).map { Text("\($0.0) of \($0.1)") }
        AskPlane(
            sign: .question, title: Text(verbatim: title).accessibilityLabel(Text("\(feed.agentName) asks: \(title)")),
            trailing: place, folded: folded, unfold: unfold
        ) {
            ScrollView {
                VStack(spacing: 0) {
                    let options = question["choices"]?.array ?? []
                    ForEach(Array(options.enumerated()), id: \.offset) { number, choice in
                        let choiceID = choice["id"]?.string ?? ""
                        let on = chosen[id]?.contains(choiceID) ?? false
                        Button {
                            toggle(id, choiceID, many: many)
                        } label: {
                            HStack(alignment: .firstTextBaseline, spacing: 10) {
                                Image(
                                    systemName: many
                                        ? (on ? "checkmark.square.fill" : "square")
                                        : (on ? "largecircle.fill.circle" : "circle")
                                )
                                .font(.title3).foregroundStyle(on ? Brand.blue : Color.secondary)
                                .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                                .frame(width: 24)
                                VStack(alignment: .leading, spacing: 2) {
                                    // The agent's own words: no table knows them.
                                    Text(verbatim: ChatVisible.text(choice["name"]?.string ?? ""))
                                    if let about = choice["about"]?.string {
                                        Text(verbatim: ChatVisible.text(about)).font(.footnote).foregroundStyle(.secondary)
                                    }
                                }
                                .fixedSize(horizontal: false, vertical: true)
                                Spacer(minLength: 0)
                            }
                            .padding(.vertical, 6).frame(minHeight: 40).contentShape(.rect)
                        }
                        .buttonStyle(.plain)
                        // 1–9 choose while nothing is being written.
                        .keyboardShortcut(
                            folded || number > 8 ? nil : KeyboardShortcut(KeyEquivalent(Character(String(number + 1))), modifiers: [])
                        )
                        .accessibilityAddTraits(on ? .isSelected : [])
                        .accessibilityIdentifier("ask-choice-" + choiceID)
                        if number < options.count - 1 {
                            Rectangle().fill(Plane.line).frame(height: 1).padding(.leading, 34)
                        }
                    }
                }
            }
            .scrollPosition($rows)
            .scrollBounceBehavior(.basedOnSize)
            .onScrollGeometryChange(for: CGFloat.self) {
                $0.contentSize.height
            } action: { _, height in
                content = height
            }
            .frame(height: min(room, max(content, 1)))
            if let said = feed.refused[item.id] {
                Text(verbatim: ChatWords.local(said)).font(.footnote).foregroundStyle(Ink.waitingText)
            }
            AnswerPair(
                // With nothing to go on to, passing it over stops the agent.
                plain: item["skip"]?.string == "stop" ? Text("Stop") : Text(String(localized: "ask.skip", defaultValue: "Skip")),
                main: Text("Answer"), mainEnabled: !none, plainID: "ask-skip", mainID: "ask-answer",
                onPlain: { finish(skip: true) }, onMain: { finish(skip: false) }
            )
            .background {
                Button("") { finish(skip: false) }.keyboardShortcut(.defaultAction).disabled(none || folded).opacity(0)
                    .accessibilityHidden(true)
            }
            if item["action"]?["id"]?.string == "terminal" {
                Button {
                    feed.showTerminal()
                } label: {
                    Text("Show Terminal").frame(maxWidth: .infinity, minHeight: 30)
                }
                .buttonStyle(PlainAnswer()).font(.subheadline.weight(.semibold))
                .accessibilityIdentifier("ask-terminal")
            }
        }
        .disabled(!ready || sending)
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
        // The phone's own words since 0.31, as the drawing has them: it
        // stopped, nothing failed.
        ms.flatMap(ChatTime.duration).map { String(localized: "Stopped at its plan's limit after \($0)") }
            ?? String(localized: "Stopped at its plan's limit")
    }
}

/// The agent can't go on: it isn't signed in, or its plan is used up. On the
/// plane above the field, unless the agent's own note already says it with
/// its action.
struct ChatBlocked: View {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    var folded = false
    var unfold: (() -> Void)?

    /// What stops it, if anything does.
    enum Block: Equatable {
        case signIn
        /// Its plan stopped the last turn and nothing happened since (0.29).
        case going
        /// A chat of before 0.29: its limit, until when.
        case before(name: String, until: Double)
    }

    static func block(host: Computer, terminal: Terminal, feed: ChatFeed) -> Block? {
        func noted(_ action: String) -> Bool {
            feed.items.contains { $0.kind == "note" && $0["action"]?["id"]?.string == action }
        }
        // Its plan stopped it, and nothing runs or asks.
        let quiet =
            !["working", "asking", "compacting", "stopping", "starting"].contains(feed.state?.phase ?? "")
            && !terminal.followed
        let usedUp = feed.state?["usedUp"].flatMap { $0.object == nil ? nil : $0 }
        let limit = feed.state?["limit"].flatMap { $0 == .null ? nil : $0 }
        if feed.state?["signin"]?.bool == true, !noted("signin") { return .signIn }
        if quiet, usedUp != nil || feed.state?.goOn != nil { return .going }
        if feed.state?.can.contains("move") != true, let limit, let until = limit["until"]?.number,
            until > Date().timeIntervalSince1970 * 1000, !noted("continue-at-reset")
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
                .needsYou, text: Text("\(name) is not signed in on this computer."),
                actionTitle: Text("Sign In in Terminal"), actionID: "chat-blocked-action"
            ) {
                // Signing in happens in the agent's own program: the chat goes on as a Terminal for it.
                if feed.state?["follows"]?.bool == true { return feed.showTerminal() }
                Task { try? await feed.session.request(["do": "form", "form": "terminal"]) }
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
    /// anew, Go On Now; where it could not go on, why.
    @ViewBuilder private var goingOn: some View {
        let plan = profile.map { $0.name.isEmpty ? $0.agentTitle : $0.name }
        let stop = feed.state.flatMap { PlanStop(state: $0.fields) }
        // Times by its computer's clock, shown by this phone's.
        let now = host.clock() ?? UInt64(Date.now.timeIntervalSince1970)
        let until = stop?.until.flatMap { $0 > now ? $0 : nil }
        let can = feed.state?.can.contains("go-on") == true
        let clock = { (at: UInt64) in PlanStopWords.when(at, now: now) }
        // The card's own line and way on say the time as it is read: "12:58'de".
        let read = { (at: UInt64) in
            ResetWords.when(PlanStopWords.date(at, now: now), now: .now, zone: .current, locale: .current)
        }
        let whose = plan.map { String(localized: "\($0)'s plan") } ?? String(localized: "Its plan")
        let (long, presses) = stop.map { Self.going($0, whose: whose, now: now, can: can, clock: clock) } ?? ("", [.carry])
        let state = stop?.caseAt(now)
        let title: String =
            switch state {
            case .usedUp?, nil: String(localized: "Plan used up")
            case .goesOn?, .anew?: stop.map { PlanStopWords.line($0, now: now) } ?? long
            default: long
            }
        let carries = (presses.contains(.carry) || presses.contains(.at)) && feed.lastWholeTurn != nil
        AskPlane(
            sign: .limit, title: Text(verbatim: title),
            trailing: state == .usedUp ? until.map { Text("Renews at \(read($0))") } : nil,
            folded: folded, unfold: unfold
        ) {
            switch state {
            case .usedUp?:
                if let until, can {
                    // Goes on by itself once the plan renews.
                    pair(
                        carries: carries,
                        main: String(localized: "Go On at \(read(until))"),
                        id: "chat-going-at"
                    ) { feed.ask(["do": "go-on", "at": "reset"]) }
                } else {
                    pair(carries: carries, main: String(localized: "Go On Now"), id: "chat-going-now") { goOnNow() }
                }
            case .goesOn?:
                AnswerPair(
                    plain: Text("Don't Go On"), main: Text("Go On Now"), plainID: "chat-going-off", mainID: "chat-going-now",
                    onPlain: { feed.ask(["do": "go-on", "at": "off"]) }, onMain: { goOnNow() })
            default:
                if presses.contains(.now) {
                    pair(carries: carries, main: String(localized: "Go On Now"), id: "chat-going-now") { goOnNow() }
                } else if carries {
                    carry(main: true)
                }
            }
        }
    }

    private func goOnNow() {
        feed.ask(["do": "send", "text": "continue", "files": [String](), "when": "now"])
    }

    /// Continue With… beside the way on, where there is a turn to go on from.
    @ViewBuilder private func pair(carries: Bool, main: String, id: String, act: @escaping () -> Void) -> some View {
        if carries {
            AnswerPair(
                plain: Text(verbatim: carryWords), main: Text(verbatim: main), plainID: "chat-going-carry", mainID: id,
                onPlain: carryOn, onMain: act)
        } else {
            Button(action: act) { Text(verbatim: main).frame(maxWidth: .infinity, minHeight: 30) }
                .buttonStyle(.borderedProminent).tint(Brand.blue).buttonBorderShape(.capsule)
                .font(.subheadline.weight(.semibold))
                .accessibilityIdentifier(id)
        }
    }

    private func carry(main: Bool) -> some View {
        Button(action: carryOn) { Text(verbatim: carryWords).frame(maxWidth: .infinity, minHeight: 30) }
            .buttonStyle(ProminentWhen(main: main)).buttonBorderShape(.capsule).font(.subheadline.weight(.semibold))
            .accessibilityIdentifier("chat-going-carry")
    }

    /// The profile that goes on in its place, or one the person chooses.
    private var carryWords: String {
        guard let fallback else { return String(localized: "Continue With…") }
        return String(
            localized:
                "Continue with \(fallback.agent == profile?.agent ? (fallback.name.isEmpty ? fallback.title : fallback.name) : fallback.title)…"
        )
    }

    private func carryOn() {
        if let fallback {
            if let at = feed.lastWholeTurn,
                let words = feed.goOnWords(host: host, terminal: terminal, at: at, way: "continue", profile: fallback)
            {
                host.openAgent(words: words)
            }
        } else {
            feed.sheet = .continueWith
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
}
