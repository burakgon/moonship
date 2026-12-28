import MoonshipBridge
import SwiftUI

// The pull requests of a conversation: over the field the one that a person can go on with, and all of them on About.

/// What is said and done with one from its chat.
@MainActor enum ChatPullWords {
    /// How it stands, what is in the way first.
    static func stand(_ pull: ChatPull) -> String {
        let checks = pull.checks
        return switch pull.state {
        case "merged", "closed": PullWords.state(pull.state)
        case "": pull.repository
        case _ where pull.conflict: String(localized: "Conflicts with \(pull.base)")
        case "draft": String(localized: "Draft")
        case _ where checks.failed > 0: String(localized: "\(checks.failed) of \(checks.of) checks failed")
        case _ where checks.running > 0:
            String(localized: "Checks run: \(checks.of - checks.running) of \(checks.of)")
        case _ where pull.next == "merge": String(localized: "Ready to merge")
        default: PullWords.state(pull.state)
        }
    }

    static func ink(_ pull: ChatPull) -> Color {
        switch pull.state {
        case "merged": Ink.merged
        case "closed", "", "draft": Ink.tertiary
        case _ where pull.conflict || pull.checks.failed > 0: Ink.failedText
        case _ where pull.checks.running > 0: Ink.waitingText
        default: Ink.added
        }
    }

    static func press(_ next: String) -> String {
        switch next {
        case "resolve": String(localized: "pull.resolve", defaultValue: "Resolve")
        case "ready": String(localized: "Ready")
        case "fix": String(localized: "Fix")
        default: String(localized: "Merge")
        }
    }
}

/// Those that a person put away, each until it stands another way: kept on this phone.
@MainActor @Observable final class ChatPullsAway {
    static let shared = ChatPullsAway()
    private static let key = "chat-pulls-away", most = 100
    private var away: [String: String]
    @ObservationIgnored private let store: UserDefaults

    init(_ store: UserDefaults = .standard) {
        self.store = store
        away = store.dictionary(forKey: Self.key) as? [String: String] ?? [:]
    }

    func has(_ pull: ChatPull) -> Bool { away[pull.url] == pull.stand }

    func put(_ pull: ChatPull) {
        // Nobody misses one of long ago.
        if away.count >= Self.most, away[pull.url] == nil { away = [:] }
        away[pull.url] = pull.stand
        store.set(away, forKey: Self.key)
    }
}

extension ChatFeed {
    /// The one its chat has a line for.
    var pullInSight: ChatPull? {
        guard !over, let state else { return nil }
        return ChatPull.first(of: state.pulls.filter { !ChatPullsAway.shared.has($0) })
    }

    /// Has its computer do `what` with one. What mends it is words for the field, to be read before they go.
    func act(_ what: String, on pull: ChatPull, how: String? = nil) async {
        guard acts() else { return }
        var line: [String: Any] = ["do": "pull", "of": pull.url, "what": what]
        if let how { (line["how"], line["head"]) = (how, pull.head) }
        problemWithSend = nil
        do {
            let answer = try await session.request(line, again: false)
            if let words = ChatAsk.words(answer["text"]?.string), add(words) { goesOn = true }
        } catch ChatFailure.refused(let why) {
            problemWithSend = why
        } catch {}
    }
}

/// The button that has the next step done with one: Resolve, Ready, Fix or Merge.
struct ChatPullPress: View {
    let pull: ChatPull
    let feed: ChatFeed
    @State private var asks = false
    @State private var works = false

    var body: some View {
        if let next = pull.next {
            Button {
                if next == "merge" { asks = true } else { act(next) }
            } label: {
                Text(verbatim: ChatPullWords.press(next)).opacity(works ? 0 : 1).overlay { if works { ProgressView().controlSize(.small) } }
                    .frame(minHeight: 32).contentShape(.rect)
            }
            .buttonStyle(.plain).font(.subheadline.weight(.semibold)).foregroundStyle(Brand.blue).fixedSize()
            .disabled(works || !feed.ready)
            .accessibilityIdentifier("chat-pull-act")
            .askBeside(Text("Merge \(pull.called) into \(pull.base)?"), isPresented: $asks) {
                ForEach(pull.methods.isEmpty ? ["merge"] : pull.methods, id: \.self) { way in
                    Button(PullWords.method(way)) { act("merge", way) }.identified("chat-pull-" + way)
                }
            }
        }
    }

    private func act(_ what: String, _ how: String? = nil) {
        guard !works else { return }
        works = true
        Task {
            await feed.act(what, on: pull, how: how)
            works = false
        }
    }
}

/// Over the field: "#3 Mend the parser", how it stands, and its next step.
struct ChatPullLine: View {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    let pull: ChatPull
    @Environment(Fleet.self) private var fleet

    static func shows(_ feed: ChatFeed) -> ChatPull? { feed.pullInSight }

    var body: some View {
        let more = (feed.state?.pulls.count ?? 1) - 1
        HStack(spacing: Measure.gap) {
            Button { fleet.open(pull, of: terminal, on: host) } label: {
                HStack(spacing: Measure.gap) {
                    Image(systemName: "arrow.triangle.pull").font(.footnote.weight(.semibold))
                        .foregroundStyle(ChatPullWords.ink(pull)).accessibilityHidden(true)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(verbatim: pull.called + " " + ReviewSource.visible(pull.title))
                            .font(.subheadline.weight(.medium)).lineLimit(1)
                        Text(verbatim: ChatPullWords.stand(pull)).font(.footnote).foregroundStyle(Ink.secondary)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .contentShape(.rect)
            }
            .buttonStyle(.plain).accessibilityElement(children: .combine).accessibilityIdentifier("chat-pull")
            if more > 0 {
                Button("and \(more) more") { fleet.open(.about(.pulls), of: terminal.id, on: host) }
                    .buttonStyle(.plain).font(.footnote).foregroundStyle(Ink.secondary).fixedSize()
                    .frame(minHeight: 32).contentShape(.rect).accessibilityIdentifier("chat-pulls-more")
            }
            ChatPullPress(pull: pull, feed: feed)
            ChatLineAway { ChatPullsAway.shared.put(pull) }.accessibilityIdentifier("chat-pull-away")
        }
        .modifier(ChatLineGround())
    }
}

/// The small X at the end of a line over the field.
struct ChatLineAway: View {
    let act: () -> Void

    var body: some View {
        Button(action: act) {
            Image(systemName: "xmark").font(.caption2.weight(.bold)).foregroundStyle(Ink.secondary)
                .frame(width: 32, height: 32).contentShape(.rect)
        }
        .buttonStyle(.plain).padding(.trailing, -8)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .accessibilityLabel(Text("Close"))
    }
}

/// What such a line stands on.
struct ChatLineGround: ViewModifier {
    func body(content: Content) -> some View {
        content.padding(.horizontal, Measure.inset).padding(.vertical, 6).frame(minHeight: Measure.line)
            .background(Plane.raised, in: .rect(cornerRadius: Measure.corner))
    }
}

/// All of a conversation's, as About lists them.
struct ChatPullRow: View {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    let pull: ChatPull
    @Environment(Fleet.self) private var fleet

    var body: some View {
        HStack(spacing: 10) {
            Button { fleet.open(pull, of: terminal, on: host) } label: {
                HStack(spacing: 10) {
                    Image(systemName: "arrow.triangle.pull").foregroundStyle(ChatPullWords.ink(pull))
                        .accessibilityHidden(true)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(verbatim: pull.title.isEmpty ? pull.called : pull.called + " " + ReviewSource.visible(pull.title))
                            .lineLimit(2)
                        Text(verbatim: ChatPullWords.stand(pull)).font(.footnote).foregroundStyle(Ink.secondary)
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            ChatPullPress(pull: pull, feed: feed)
        }
        .accessibilityIdentifier("chat-about-pull-\(pull.number)")
    }
}

extension Fleet {
    /// The page of one: Moonship's own where the workspace of the chat is on its branch, else that on GitHub.
    func open(_ pull: ChatPull, of terminal: Terminal, on host: Computer) {
        let row = host.projects.row(for: terminal.id)?.workspace
        let known = row.flatMap { host.projects.ships[$0.id.key]?.pr }
        if pull.own, known.map({ $0.number }) == pull.number || known?.url == pull.url {
            return open(.pull, of: terminal.id, on: host)
        }
        if let url = URL(string: pull.url) { _ = press(url, on: host, in: terminal) }
    }
}
