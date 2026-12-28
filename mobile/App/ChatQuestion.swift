import MoonshipBridge
import SwiftUI

/// What an agent asks, its Markdown read: a first paragraph is the title of
/// its card, or the question that this begins with, and what comes after it
/// stands under that as in any message.
struct ChatAsked: Equatable {
    /// More letters than the card's first line holds.
    static let long = 110

    /// None where that line would not hold it, or it begins otherwise: then
    /// the line says who asks, and all of it stands over the choices.
    var title: [MarkdownSpan]?
    var rest: [MarkdownBlock]

    /// `room`: how wide its card is, 0 where that is not known yet. A table
    /// wider than that leaves it as it was written: nothing moves sideways there.
    @MainActor init(_ asked: String, room: CGFloat = 0, cell: CGFloat = 15) {
        let asked = ChatVisible.text(asked), lead = ChatQuestionLead(asked)
        rest = ChatMarkdown.blocks(lead?.rest ?? asked)
        if room > 0, Self.widest(rest, cell: cell) > room {
            rest = [.paragraph([MarkdownSpan(asked)])]
            return
        }
        if let lead {
            title = ChatMarkdown.inline(lead.asks)
            return
        }
        guard case .paragraph(let first) = rest.first, first.reduce(0, { $0 + $1.text.count }) <= Self.long else {
            return
        }
        title = first
        rest.removeFirst()
    }

    /// Its first line that has words, without their marks.
    static func begins(_ asked: String) -> String {
        let asked = ChatVisible.text(asked)
        if let lead = ChatQuestionLead(asked) { return lead.asks }
        return ChatPiece.of(ChatMarkdown.blocks(asked)).lazy.flatMap { ChatMarkdown.lines($0.words) }
            .first { !$0.allSatisfy(\.isWhitespace) } ?? ""
    }

    /// How wide the widest table among them is at the least.
    @MainActor private static func widest(_ blocks: [MarkdownBlock], cell: CGFloat) -> CGFloat {
        blocks.map { block -> CGFloat in
            switch block {
            case .table(_, let head, let rows): ChatTable.least(head: head, rows: rows, size: cell)
            case .quote(let inside): widest(inside, cell: cell) + 13
            case .callout(_, let inside): widest(inside, cell: cell) + 15.5
            case .folded(_, _, let inside): widest(inside, cell: cell) + 22
            case .notes(let notes): (notes.map { widest($0.blocks, cell: cell) }.max() ?? 0) + 24
            case .list(_, _, let items): (items.map { widest($0.blocks, cell: cell) }.max() ?? 0) + ChatType.mark + 8
            default: 0
            }
        }.max() ?? 0
    }
}

/// A choice's name and what the agent says about it, the marks within their
/// lines read: "1. Foo" is no list. Where its name ends in "(Recommended)",
/// that is a mark behind it, and the answer keeps the whole name.
struct ChatChoice: Equatable {
    let name, about: [MarkdownSpan]
    let recommended: Bool

    init(name: String, about: String?) {
        let (bare, recommended) = Self.recommended(ChatVisible.text(name))
        self.name = Self.words(bare)
        self.about = Self.words(ChatVisible.text(about ?? ""))
        self.recommended = recommended
    }

    static func recommended(_ name: String) -> (name: String, recommended: Bool) {
        func bare(_ words: Substring) -> Substring {
            words.prefix(upTo: words.lastIndex { !$0.isWhitespace }.map(words.index(after:)) ?? words.startIndex)
        }
        let whole = bare(name[...])
        guard whole.last == ")", let at = whole.lastIndex(of: "("),
            whole[whole.index(after: at)...].dropLast().trimmingCharacters(in: .whitespaces).lowercased()
                == "recommended",
            case let rest = bare(whole[..<at]), !rest.isEmpty
        else { return (name, false) }
        return (String(rest), true)
    }

    /// Its row is one button: where a link in it leads is written behind its words.
    static func words(_ text: String) -> [MarkdownSpan] {
        let spans = text.isEmpty ? [] : ChatMarkdown.inline(text)
        var all = [MarkdownSpan]()
        var linked = ""
        for (at, span) in spans.enumerated() {
            var plain = span
            plain.link = nil
            all.append(plain)
            guard let link = span.link, !link.isEmpty else { continue }
            linked += span.text
            // One of several styles is several pieces.
            if spans.indices.contains(at + 1), spans[at + 1].link == link { continue }
            if !link.hasSuffix(linked) { all.append(MarkdownSpan(" (\(link))")) }
            linked = ""
        }
        return all
    }
}

/// A question, on the plane above the field: one at a time, its choices as
/// rows, Skip and Answer, and the way back to the one before; of several their
/// short names stand over it, each with what was answered, and lead to it. What is written
/// in the field under it is the answer of one's own, or a note to the choice
/// that was made: Answer, or the field's send, takes it. What stood there
/// before it came, or was put there otherwise, is no part of the answer. Its
/// arrow folds it to a line, and the field is for a message then.
struct ChatQuestionCard: View {
    let item: ChatItem
    let feed: ChatFeed
    let typing: Bool
    /// The field is in use.
    var folded = false
    var unfold: (() -> Void)?
    /// How tall its choices may stand before they scroll: four or five of
    /// them at the standard size, and never more than a third of the chat;
    /// with more to read over them somewhat taller.
    @ScaledMetric(relativeTo: .body) private var fiveRows: CGFloat = 200
    @ScaledMetric(relativeTo: .body) private var text = ChatType.text
    @ScaledMetric(relativeTo: .body) private var cell: CGFloat = 15
    @ScaledMetric(relativeTo: .subheadline) private var heading: CGFloat = 15
    @ScaledMetric(relativeTo: .footnote) private var small: CGFloat = 13
    @Environment(\.hasKeys) private var hasKeys
    @Environment(\.chatHeight) private var chat
    @Environment(\.dynamicTypeSize) private var size
    @Environment(\.theme) private var theme
    /// The question in front has stood for the moment in which it takes nothing.
    private var ready: Bool { feed.stood == feed.stand(item) }
    /// It came into someone's typing, and shows that it waits.
    @State private var settles = false
    /// Its first question came: the next comes to someone who answers them.
    @State private var came = false
    @State private var rows = ScrollPosition(edge: .top)
    @State private var content: CGFloat = 0
    @State private var width: CGFloat = 0

    /// For the field's sake, or by its arrow.
    private var folds: Bool { folded || feed.foldedAsk == item.id }

    var body: some View {
        card
            // Kept from before the app closed, or as it was asked under another id.
            .onAppear { feed.showOwn(item) }
            .onChange(of: feed.questions.ask) { feed.showOwn(item) }
            .onChange(of: feed.given(item).index) { rows.scrollTo(edge: .top) }
    }

    private func fold(_ folds: Bool) {
        feed.fold(item, folds)
        if !folds { unfold?() }
    }

    /// The question in front, as the card shows it.
    private struct Front {
        let question: ChatValue
        let given: QuestionDraft
        let words: String
        let asked: ChatAsked
        var id: String { question["id"]?.string ?? "" }
        var many: Bool { question["many"]?.bool ?? false }
        var chosen: [String] { given.chosen[id] ?? [] }
        var choices: [ChatValue] { question["choices"]?.array ?? [] }
        /// What was chosen, by its names: said while the choices are folded away.
        var chosenNames: String? {
            let names = chosen.compactMap { id in choices.first { $0["id"]?.string == id }?["name"]?.string }
            guard !names.isEmpty else { return nil }
            let said = names.map { ChatChoice(name: $0, about: nil).name.map(\.text).joined() }
            return ChatAskSteps.short(said.joined(separator: ", "))
        }
    }

    private var front: Front {
        let question = feed.front(item)
        let words = question["title"]?.string ?? item["title"]?.string ?? ""
        return Front(
            question: question, given: feed.given(item), words: words, asked: ChatAsked(words, room: width, cell: cell))
    }

    private var card: some View {
        let front = front
        let isSeveral = (item["questions"]?.array?.count ?? 0) > 1
        let place = (isSeveral ? nil : ChatAsk.aside(item)) ?? feed.cards
        let beside = folds ? front.chosenNames ?? place : place
        return AskPlane(
            sign: .question, title: title(front), trailing: beside.map { Text(verbatim: $0) }, folded: folds,
            unfold: { fold(false) }, fold: { fold(true) }
        ) {
            ChatAskWhose(item: item, feed: feed)
            if isSeveral {
                ChatAskSteps(
                    steps: ChatAskSteps.of(item, front.given, field: (feed.instead, feed.filesForCard.count)),
                    at: front.given.index
                ) { place in
                    if ready { feed.go(to: place, of: item) }
                }
            }
            choices(front)
            if let said = feed.refused[item.id] {
                Text(verbatim: ChatWords.local(said)).font(.footnote).foregroundStyle(Ink.waitingText)
            }
            answers(front)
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
        // Out of the way, and back.
        .background {
            if hasKeys {
                Button("") { fold(!folds) }.keyboardShortcut(.cancelAction).opacity(0).accessibilityHidden(true)
            }
        }
        .disabled(settles || feed.answering.contains(item.id) || feed.isPressed(item))
        // Opened again it stands where only its first line was.
        .task(id: feed.stand(item) + (folds ? " folded" : "")) {
            (feed.stood, settles, came) = (nil, typing && !came, true)
            try? await Task.sleep(for: ChatAsk.settle(typing: settles))
            if Task.isCancelled { return }
            (feed.stood, settles) = (feed.stand(item), false)
        }
    }

    /// What is asked after its title, and what can be chosen, in a scroll of
    /// their own; in the largest type at their whole height, for the card
    /// itself scrolls there: a choice under the edge of a second scroll was
    /// one nobody saw.
    private func choices(_ front: Front) -> some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                if !front.asked.rest.isEmpty {
                    ChatMarkdownView(blocks: front.asked.rest).padding(.bottom, 8)
                        .environment(\.chatWidth, width + 2 * Measure.edge)
                }
                ForEach(Array(front.choices.enumerated()), id: \.offset) { number, choice in
                    if number > 0 { line }
                    row(choice, number, front)
                }
                // While something else is written in the field: they are given
                // with the rest, or go there.
                if let own = ChatChoice(own: front.given.own[front.id], files: front.given.files[front.id]?.count ?? 0) {
                    if !front.choices.isEmpty { line }
                    ChatAskRow(choice: own, on: true, many: front.many, text: text, small: small) {
                        if ready { feed.takeBack(item) }
                    }
                    .accessibilityIdentifier("ask-choice-own")
                }
            }
            .onGeometryChange(for: CGFloat.self) {
                $0.size.width
            } action: {
                width = $0
            }
        }
        .scrollPosition($rows)
        .scrollBounceBehavior(.basedOnSize)
        .scrollIndicatorsFlash(onAppear: true)
        .onScrollGeometryChange(for: CGFloat.self) {
            $0.contentSize.height
        } action: { _, height in
            content = height
        }
        .scrollDisabled(size.isAccessibilitySize)
        .frame(height: size.isAccessibilitySize ? max(content, 1) : min(room(front), max(content, 1)))
    }

    private func row(_ choice: ChatValue, _ number: Int, _ front: Front) -> some View {
        let id = choice["id"]?.string ?? ""
        // 1–9 choose while nothing is being written.
        let key =
            number > 8 || !hasKeys
            ? nil : KeyboardShortcut(KeyEquivalent(Character(String(number + 1))), modifiers: [])
        // The agent's own words: no table knows them.
        let words = ChatChoice(name: choice["name"]?.string ?? "", about: choice["about"]?.string)
        let preview = ChatPreview.of(choice)
        let choose = { if ready { feed.choose(id, of: item) } }
        return VStack(alignment: .leading, spacing: 0) {
            ChatAskRow(
                choice: words, on: front.chosen.contains(id), many: front.many, text: text, small: small, press: choose
            )
            .accessibilityIdentifier("ask-choice-" + id)
            .background {
                if let key {
                    Button("", action: choose).keyboardShortcut(key).opacity(0).accessibilityHidden(true)
                }
            }
            if let preview {
                ChatPreviewPicture(preview: preview) { feed.sheet = .choice(.init(ask: item.id, choice: id)) }
                    .padding(.leading, 34).padding(.top, 2).padding(.bottom, 8)
                    .accessibilityIdentifier("ask-look-" + id)
            }
        }
    }

    private func answers(_ front: Front) -> some View {
        let index = front.given.index, count = item["questions"]?.array?.count ?? 0, isLast = feed.isLast(item)
        // What is being said is an answer too. A file for it that is still read goes along: until it is
        // here nothing is sent.
        let none = !(feed.answers(item) || feed.talk.isBusy) || feed.reading > 0 && isLast
        // With nothing to go on to, passing it over stops the agent.
        let stops = item["skip"]?.string == "stop" && (count > 1 ? isLast : true)
        return AnswerPair(
            plain: stops ? Text("Stop") : Text(String(localized: "ask.skip", defaultValue: "Skip")),
            main: isLast ? Text("Answer") : Text("Next"), mainEnabled: !none,
            plainID: "ask-skip", mainID: "ask-answer", onBack: index > 0 ? { feed.back(item) } : nil,
            onPlain: { finish(skip: true) }, onMain: { finish() }
        )
        // Return goes on; ← and → go through the questions.
        .background {
            if hasKeys {
                Group {
                    Button("") { finish() }.keyboardShortcut(.defaultAction).disabled(none)
                    Button("") { feed.back(item) }.keyboardShortcut(.leftArrow, modifiers: []).disabled(index == 0)
                    Button("") { feed.forth(item) }.keyboardShortcut(.rightArrow, modifiers: [])
                        .disabled(index + 1 >= count)
                }
                .opacity(0).accessibilityHidden(true)
            }
        }
    }

    private var line: some View { Rectangle().fill(Plane.line).frame(height: 1).padding(.leading, 34) }

    private func room(_ front: Front) -> CGFloat {
        let isMore = !front.asked.rest.isEmpty || front.choices.contains { ChatPreview.of($0) != nil }
        return isMore ? min(fiveRows * 1.6, max(96, chat * 0.45)) : min(fiveRows, max(96, chat / 3))
    }

    /// Its first line: the question's own first paragraph, its marks read,
    /// or who asks; folded, how it begins.
    private func title(_ front: Front) -> Text {
        let begins = ChatAsked.begins(front.words)
        let said = Text("\(feed.agentName) asks: \(front.asked.title?.map(\.text).joined() ?? begins)")
        if folds { return Text(verbatim: begins).accessibilityLabel(said) }
        guard let title = front.asked.title else { return Text("\(feed.agentName) asks") }
        return Text(ChatSpans.attributed(title, theme: theme, size: heading, weight: .semibold)).accessibilityLabel(
            said)
    }

    private func finish(skip: Bool = false) {
        guard ready else { return }
        Tick.light()
        feed.finish(item, skip: skip)
    }
}

/// One choice: whether it is chosen, what it is called, and what the agent
/// says about it.
struct ChatAskRow: View {
    let choice: ChatChoice
    let on, many: Bool
    let text, small: CGFloat
    let press: () -> Void
    @Environment(\.theme) private var theme

    var body: some View {
        Button(action: press) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Image(systemName: sign).font(.title3).foregroundStyle(on ? Brand.blue : Color.secondary)
                    .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                    .frame(width: 24)
                VStack(alignment: .leading, spacing: 2) {
                    if choice.recommended {
                        // Behind the name, or under it where that has no room.
                        ViewThatFits(in: .horizontal) {
                            HStack(alignment: .firstTextBaseline, spacing: 8) {
                                name.fixedSize()
                                mark
                            }
                            VStack(alignment: .leading, spacing: 4) {
                                name
                                mark
                            }
                        }
                    } else {
                        name
                    }
                    if !choice.about.isEmpty {
                        Text(ChatSpans.attributed(choice.about, theme: theme, size: small)).foregroundStyle(
                            Ink.secondary)
                    }
                }
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            .padding(.vertical, 6).frame(minHeight: 40).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(on ? .isSelected : [])
    }

    private var sign: String {
        many ? (on ? "checkmark.square.fill" : "square") : (on ? "largecircle.fill.circle" : "circle")
    }

    private var name: Text { Text(ChatSpans.attributed(choice.name, theme: theme, size: text)) }

    private var mark: some View {
        Text("Recommended").font(.caption).foregroundStyle(Ink.secondary).lineLimit(1).fixedSize()
            .padding(.horizontal, 7).padding(.vertical, 2)
            .background(Color(uiColor: .tertiarySystemFill), in: .capsule)
    }
}

extension ChatChoice {
    /// Words of the person's own, in which no marks are read, and how many files go with them.
    init?(own: String?, files: Int = 0) {
        let said = [ChatAsk.words(own).map { "“\($0)”" }, files > 0 ? ChatAskSteps.count(files) : nil].compactMap(\.self)
        guard !said.isEmpty else { return nil }
        (name, about, recommended) = ([MarkdownSpan(said.joined(separator: " · "))], [], false)
    }
}
