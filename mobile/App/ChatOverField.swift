import MoonshipBridge
import SwiftUI

/// The list of what the agent does, as its program says that one stands (0.49).
struct ChatTodoList: Equatable {
    enum State: Equatable { case next, doing, done }
    struct Step: Equatable {
        /// In the words for how it stands.
        let words: String
        let state: State
    }

    let id: String
    let steps: [Step]
    let done, of: Int
    /// The place of the step it is at, and its words; none once all are done.
    let at: Int?
    let words: String?

    /// The one that stands now. A program of before tells none: then it is that of the turn
    /// that runs.
    init?(_ items: [ChatItem], _ state: ChatState?) {
        if let told = state?.todos {
            steps = items.last { $0.id == told.item }?.planned ?? []
            (id, done, of, at, words) = (told.item, told.done, told.of, told.at, told.text)
        } else {
            guard let turn = items.last(where: { $0.kind == "turn" && $0["end"] == nil }),
                let plan = items.last(where: { $0.kind == "plan" && $0.turn == turn.id }), !plan.planned.isEmpty
            else { return nil }
            (id, steps) = (plan.id, plan.planned)
            (done, of) = (steps.count { $0.state == .done }, steps.count)
            at = steps.firstIndex { $0.state == .doing } ?? steps.firstIndex { $0.state != .done }
            words = at.map { [steps] in steps[$0].words }
        }
    }

    /// Whether the step it is at is under way.
    var goesOn: Bool { at.map { !steps.indices.contains($0) || steps[$0].state == .doing } ?? false }
}

extension ChatItem {
    /// The steps of a list of what the agent does.
    var planned: [ChatTodoList.Step] {
        (self["steps"]?.array ?? []).map { step in
            let state: ChatTodoList.State =
                switch step["state"]?.string {
                case "done": .done
                case "doing": .doing
                default: .next
                }
            let words = (state == .doing ? step["does"]?.string : nil) ?? step["text"]?.string ?? ""
            return .init(words: words.trimmingCharacters(in: .whitespacesAndNewlines), state: state)
        }
    }
}

/// What works by itself beside a chat: sub-agents, and commands in the background.
struct ChatByItself: Equatable {
    var helpers = 0, commands = 0
    /// What the only one goes by, where that is a command.
    var name: String?
    /// Since when that runs, or the agent waits for its sub-agents.
    var since: Double?

    var count: Int { helpers + commands }

    /// "2 sub-agents, 1 command".
    var words: String {
        var parts = [String]()
        if helpers > 0 { parts.append(helpers == 1 ? String(localized: "1 sub-agent") : String(localized: "\(helpers) sub-agents")) }
        if commands > 0 { parts.append(commands == 1 ? String(localized: "1 command") : String(localized: "\(commands) commands")) }
        return parts.joined(separator: ", ")
    }
}

extension ChatByItself {
    @MainActor init(_ running: [ChatItem], of feed: ChatFeed) {
        helpers = running.count(where: \.helper)
        commands = running.count - helpers
        if helpers > 0 {
            if let now = feed.state?.now, now.agents > 0 { since = now.since }
        } else if running.count == 1 {
            let name = running[0].about ?? running[0]["short"]?.string ?? running[0]["what"]?.string
            self.name = name.map { String($0.prefix { !$0.isNewline }) }
            since = feed.since(running[0])
        }
    }
}

/// Whether the lists of what agents do stand open over the field: one choice, for every chat on
/// this phone.
@MainActor @Observable final class ChatTodosOpen {
    static let shared = ChatTodosOpen()
    private static let key = "chat-todos-open"
    var on = UserDefaults.standard.bool(forKey: key) {
        didSet { if on != oldValue { UserDefaults.standard.set(on, forKey: Self.key) } }
    }
}

/// Right over a chat's field, for as long as there is anything of it: the list of what the
/// agent does, in one row, and beside it what works by itself. Each opens itself and nothing
/// else: the list grows over that row, which stays where it is, as wide as the field.
struct ChatOverField: View {
    let feed: ChatFeed
    /// The agent works; else nothing here is under way but what works by itself.
    let working: Bool
    /// The keyboard is up: the list is its row alone, whatever was chosen. A press on that
    /// puts it down.
    let typing: Bool
    let rest: () -> Void
    /// How wide what works by itself is, with the gap before it.
    @State private var beside: CGFloat = 0
    @Environment(\.displayScale) private var screen
    @Environment(\.accessibilityReduceMotion) private var still

    static func shows(_ feed: ChatFeed) -> Bool { !feed.over && (feed.todos != nil || works(feed).count > 0) }

    /// What works by itself, but where all of it is in sight in the chat: it says how it stands there.
    private static func works(_ feed: ChatFeed) -> ChatByItself { feed.seesByItself ? ChatByItself() : feed.byItself }

    var body: some View {
        let list = feed.todos
        let works = Self.works(feed)
        let opens = ChatTodosOpen.shared
        let open = opens.on && !typing && list?.steps.isEmpty == false
        VStack(spacing: 0) {
            if open, let list {
                VStack(spacing: 0) {
                    ChatTodoSteps(list: list, works: working).id(list.id)
                    Rectangle().fill(Plane.line).frame(height: 1 / max(1, screen)).padding(.horizontal, Measure.inset)
                }
                .transition(.opacity)
            }
            HStack(spacing: Measure.gap) {
                if let list {
                    ChatTodosRow(
                        list: list, works: working, began: works.count == 0 && working ? feed.workingSince : nil,
                        open: open, feed: feed
                    ) {
                        withAnimation(still ? nil : .snappy(duration: 0.25)) {
                            // Under the keyboard it is folded: the press is for its steps.
                            opens.on = typing || !opens.on
                            if typing { rest() }
                        }
                    }
                }
                if works.count > 0 {
                    ChatByItselfPlane(works: works, short: list != nil, ground: open ? .field : .raised, feed: feed)
                        .onGeometryChange(for: CGFloat.self) {
                            $0.size.width + Measure.gap
                        } action: {
                            beside = $0
                        }
                }
            }
            // A bar: its words are to be read in it, not two letters of them. Held, it says them
            // as large as they are meant to be.
            .dynamicTypeSize(...DynamicTypeSize.accessibility1)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .background {
            if list != nil {
                RoundedRectangle(cornerRadius: Measure.corner).fill(Plane.raised)
                    .padding(.trailing, open || works.count == 0 ? 0 : beside)
            }
        }
        .clipShape(.rect(cornerRadius: Measure.corner))
    }
}

/// The list in one row: the step it is at and how much is done.
private struct ChatTodosRow: View {
    let list: ChatTodoList
    let works: Bool
    /// Since when the turn runs, where that is to be said.
    let began: Double?
    let open: Bool
    let feed: ChatFeed
    let press: () -> Void
    @Environment(\.dynamicTypeSize) private var size
    @ScaledMetric(relativeTo: .subheadline) private var scale: CGFloat = 1

    private var words: String { list.at == nil ? String(localized: "All done") : list.words ?? "" }
    private var spoken: String {
        [String(localized: "To-dos: \(list.done) of \(list.of) done"), list.at == nil ? nil : list.words]
            .compactMap(\.self).joined(separator: ". ")
    }

    var body: some View {
        Button(action: press) { row }.buttonStyle(.plain).disabled(list.steps.isEmpty)
            .accessibilityLabel(Text(verbatim: spoken))
            .accessibilityHint(open ? Text("Folds the list") : Text("Opens the list"))
            .accessibilityIdentifier("chat-todos")
            .accessibilityShowsLargeContentViewer {
                Label { Text(verbatim: "\(words) · \(list.done)/\(list.of)") } icon: { Image(systemName: "checklist") }
            }
    }

    private var row: some View {
        HStack(spacing: Measure.gap) {
            // The sign grows with the words, but leaves them their room.
            ChatTodoSign(state: list.at == nil ? .done : list.goesOn ? .doing : .next, works: works)
                .frame(width: 20 * min(scale, 1.4))
            Text(verbatim: words).font(.subheadline.weight(.medium)).lineLimit(size.isAccessibilitySize ? 2 : 1)
                .foregroundStyle(list.at == nil ? Ink.secondary : .primary)
                .multilineTextAlignment(.leading)
                .frame(maxWidth: .infinity, alignment: .leading)
            Group {
                if let began, !size.isAccessibilitySize { ChatClock(since: began, feed: feed) }
                Text(verbatim: "\(list.done)/\(list.of)")
            }
            .font(.footnote).foregroundStyle(Ink.secondary).monospacedDigit().fixedSize()
            if !list.steps.isEmpty {
                Image(systemName: "chevron.up").font(.caption.weight(.semibold)).foregroundStyle(Ink.secondary)
                    .rotationEffect(.degrees(open ? 180 : 0))
            }
        }
        .padding(.horizontal, Measure.inset).frame(minHeight: Measure.line)
        .contentShape(.rect.inset(by: -2))
    }
}

/// How a step stands. Nothing is under way while the agent rests.
struct ChatTodoSign: View {
    let state: ChatTodoList.State
    let works: Bool
    @ScaledMetric(relativeTo: .subheadline) private var scale: CGFloat = 1

    var body: some View {
        let side = 18 * min(scale, 1.4)
        Group {
            switch state {
            case .doing where works: StatusGlyph(state: .working, size: side)
            case .done:
                Image(systemName: "checkmark.circle").resizable().scaledToFit().foregroundStyle(Ink.secondary)
                    .frame(width: side - 2, height: side - 2)
            case .doing, .next:
                Image(systemName: "circle").resizable().scaledToFit()
                    .foregroundStyle(state == .doing ? Ink.secondary : Ink.tertiary)
                    .frame(width: side - 2, height: side - 2)
            }
        }
        .accessibilityHidden(true)
    }
}

/// A step of a list: done it is struck through, under way it is strong.
struct ChatTodoRow: View {
    let step: ChatTodoList.Step
    let works: Bool
    @Environment(\.chatLights) private var lights
    @ScaledMetric(relativeTo: .subheadline) private var scale: CGFloat = 1

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: Measure.gap) {
            Text(verbatim: "X").font(.subheadline).hidden().frame(width: 20 * min(scale, 1.4))
                .overlay { ChatTodoSign(state: step.state, works: works) }
            Text(AttributedString(step.words).lit(lights))
                .font(.subheadline.weight(step.state == .doing ? .semibold : .regular))
                .strikethrough(step.state == .done, color: Ink.tertiary)
                .foregroundStyle(step.state == .done ? Ink.secondary : .primary)
                .lineLimit(2).multilineTextAlignment(.leading)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.vertical, 6).frame(minHeight: ChatType.row)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: step.words))
        .accessibilityValue(spoken)
    }

    private var spoken: Text {
        switch step.state {
        case .done: Text("Done")
        case .doing where works: Text("Working")
        case .doing, .next: Text(verbatim: "")
        }
    }
}

/// All steps in their order, at the one it is at and along with that until the person scrolls
/// them: five and a half in sight at most, which says that there are more, and never more than
/// two fifths of the chat.
private struct ChatTodoSteps: View {
    let list: ChatTodoList
    let works: Bool
    @State private var place = ScrollPosition(idType: Int.self)
    @Environment(\.chatHeight) private var height
    @Environment(\.accessibilityReduceMotion) private var still
    @ScaledMetric(relativeTo: .subheadline) private var scale: CGFloat = 1

    var body: some View {
        AtMost(height: max(ChatType.row, min(5.5 * ChatType.row * scale, height * 0.4))) {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(Array(list.steps.enumerated()), id: \.offset) { ChatTodoRow(step: $1, works: works) }
                }
                .scrollTargetLayout()
                .padding(.horizontal, Measure.inset).padding(.top, 4)
            }
            .scrollPosition($place, anchor: .center)
            .scrollBounceBehavior(.basedOnSize)
        }
        .onAppear { if let at = list.at ?? list.steps.indices.last { place.scrollTo(id: at, anchor: .center) } }
        .onChange(of: list.at) { _, at in
            guard !place.isPositionedByUser, let at = at ?? list.steps.indices.last else { return }
            withAnimation(still ? nil : .snappy(duration: 0.25)) { place.scrollTo(id: at, anchor: .center) }
        }
        .accessibilityIdentifier("chat-todo-steps")
    }
}

/// What works by itself: how many of what, or the one command by its own name. A ring says that
/// an agent works, so a command has none. A press opens them, each with its stop.
private struct ChatByItselfPlane: View {
    let works: ChatByItself
    /// Beside a list, how many alone.
    let short: Bool
    let ground: Plane
    let feed: ChatFeed
    @ScaledMetric(relativeTo: .subheadline) private var scale: CGFloat = 1

    private var name: String? { works.name?.nilIfEmpty }

    var body: some View {
        Button {
            feed.sheet = .running
        } label: {
            HStack(spacing: Measure.gap) {
                Group {
                    if works.helpers > 0 {
                        StatusGlyph(state: .working, size: 18 * min(scale, 1.4))
                    } else {
                        Image(systemName: "apple.terminal").font(.footnote.weight(.medium)).foregroundStyle(Ink.secondary)
                            .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                    }
                }
                .frame(width: 20 * min(scale, 1.4)).accessibilityHidden(true)
                if short {
                    Text(verbatim: "\(works.count)").font(.subheadline.weight(.medium)).monospacedDigit().fixedSize()
                } else {
                    Text(verbatim: name ?? works.words).lineLimit(1)
                        .font(name == nil ? .subheadline.weight(.medium) : .footnote.monospaced().weight(.medium))
                    if let since = works.since {
                        ChatClock(since: since, feed: feed).font(.footnote).foregroundStyle(Ink.secondary)
                            .monospacedDigit().fixedSize()
                    }
                }
            }
            .padding(.horizontal, Measure.inset).frame(minHeight: Measure.line)
            .background(ground, in: .rect(cornerRadius: Measure.corner))
            .contentShape(.rect.inset(by: -2))
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: name ?? works.words))
        .accessibilityHint("Opens the list")
        .accessibilityIdentifier("chat-by-itself")
        .accessibilityShowsLargeContentViewer {
            Label { Text(verbatim: name ?? works.words) } icon: { Image(systemName: "apple.terminal") }
        }
    }
}

/// What works by itself, over half of the chat: each with what it does, for how long, and its
/// stop. It goes once nothing does any more.
struct ChatWorkingSheet: View {
    let feed: ChatFeed
    @State private var width: CGFloat = 0
    @Environment(\.theme) private var theme

    var body: some View {
        NavigationStack {
            List {
                Section { ChatRunningRows(steps: feed.running, beside: false, printed: true, feed: feed) }
                    .listSectionSeparator(.hidden).listRowBackground(Color.clear)
            }
            .listStyle(.plain).scrollContentBackground(.hidden)
            .environment(\.chatWidth, width)
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
            .safeAreaInset(edge: .bottom) {
                if feed.stoppable.count > 1 {
                    Button("Stop All", systemImage: "stop.fill", role: .destructive) { feed.stopAll() }
                        .buttonStyle(PlainAnswer()).font(.subheadline.weight(.semibold))
                        .padding(.vertical, Measure.gap)
                        // The rows go by under it, and are not read through it.
                        .frame(maxWidth: .infinity).background(theme.raisedSheet)
                        .accessibilityIdentifier("chat-stop-all")
                }
            }
            .sheetTitle("Working Now")
        }
        .presentationDetents([.medium, .large])
        .sheetGround(theme.raisedSheet)
        .onChange(of: feed.byItself.count == 0, initial: true) {
            if $1, feed.sheet == .running { feed.sheet = nil }
        }
        .accessibilityIdentifier("chat-working")
    }
}
