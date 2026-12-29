import MoonshipBridge
import SwiftUI

/// How full the conversation is. An agent that tells what fills it is asked
/// each time this opens; of one that tells its total alone, the page is drawn
/// from what the chat says all the time, and says that the rest is not told.
struct ChatContextLook: View {
    let feed: ChatFeed
    /// What the agent told when it was asked.
    @State private var told: ChatValue?
    /// Why it told nothing the last time.
    @State private var problem: String?
    @Environment(\.dynamicTypeSize) private var size

    /// What fills the conversation, as the agent names it.
    private var kinds: [ChatValue]? {
        guard feed.tellsKinds, let kinds = told?["kinds"]?.array, (told?["of"]?.number ?? 0) > 0 else { return nil }
        return kinds.prefix(40).filter {
            ($0["tokens"]?.number ?? 0) > 0 && $0["name"]?.string?.lowercased() != "free space"
        }
    }

    /// The total alone: what the chat says now, else what was answered.
    private var total: (used: Double, of: Double)? {
        if let now = feed.state?.context, now.of > 0 { return (now.used, now.of) }
        guard let used = told?["used"]?.number, let of = told?["of"]?.number, used >= 0, of > 0 else { return nil }
        return (used, of)
    }

    var body: some View {
        List {
            // Over the figures, in sight where they were pulled down.
            if let problem {
                Section {
                    Text(verbatim: problem).foregroundStyle(Ink.failedText)
                        .accessibilityIdentifier("chat-context-problem")
                    Button("Try Again") { Task { await read() } }
                }
            }
            if let told, let kinds {
                filled(told, kinds)
            } else if feed.tellsKinds, told == nil, problem == nil {
                HStack(spacing: 10) {
                    ProgressView()
                    Text("Asking \(feed.agentName)").foregroundStyle(Ink.secondary)
                }
            } else if let total {
                full(total.used, total.of)
            } else if !feed.ready {
                Text("Reading the conversation…").foregroundStyle(Ink.secondary)
            } else if problem == nil {
                Text("\(feed.agentName) has not said how much this conversation holds yet: send a message first.")
                    .foregroundStyle(Ink.secondary)
            }
        }
        .refreshable { await read() }
        // The word for it may come once the chat is open, and go again.
        .task(id: feed.tellsKinds ? feed.hello?.chat ?? "" : nil) { if feed.tellsKinds { await read() } }
        .accessibilityIdentifier("chat-panel-context")
    }

    /// Asked over the connection that is there: with none, what was told
    /// last stays, and it is said that nothing new came.
    private func read() async {
        let chat = feed.hello?.chat
        problem = nil
        do {
            let answer = try await feed.session.request(["do": "look", "at": "context"], again: false)
            if feed.hello?.chat == chat { told = .object(answer) }
        } catch ChatFailure.refused(let words) {
            if feed.hello?.chat == chat { problem = ChatWords.sentences(words) }
        } catch {
            problem = String(localized: "\(feed.agentName) did not answer. Try again.")
        }
    }

    // MARK: What fills it

    @ViewBuilder private func filled(_ told: ChatValue, _ kinds: [ChatValue]) -> some View {
        let used = told["used"]?.number ?? 0
        let of = told["of"]?.number ?? 0
        Section {
            bar(used, of, parts: kinds.filter { $0["later"]?.bool != true }.map { ($0["tokens"]?.number ?? 0) / of }) {
                if let at = told["compacts"]?.number {
                    Text("Compacts by itself at \(ChatCount.tokens(at))").font(.footnote).foregroundStyle(Ink.secondary)
                }
            }
            ForEach(Array(kinds.enumerated()), id: \.offset) { n, kind in
                let later = kind["later"]?.bool == true
                part(later ? Ink.tertiary : ChatMeter.ink(n), kind["tokens"]?.number ?? 0, of) {
                    VStack(alignment: .leading, spacing: 1) {
                        Text(verbatim: kind["name"]?.string ?? "")
                        if later {
                            Text("Loaded when it is used").font(.footnote).foregroundStyle(Ink.secondary)
                        }
                    }
                }
            }
            part(nil, max(0, of - used), of) { Text("Free") }
        }
        let files = (told["files"]?.array ?? []).prefix(60)
        if !files.isEmpty {
            Section {
                ForEach(Array(files.enumerated()), id: \.offset) { _, file in
                    let name = file["shown"]?.string ?? file["path"]?.string ?? ""
                    FactRow(value: ChatCount.tokens(file["tokens"]?.number ?? 0)) {
                        Text(verbatim: name).font(.callout.monospaced())
                            .lineLimit(size.isAccessibilitySize ? 3 : 1).truncationMode(.middle)
                    }
                }
            } header: {
                CardTitle("Memory files in it")
            }
        }
        compact
    }

    // MARK: How full it is

    /// The total alone: no row says what is in it.
    @ViewBuilder private func full(_ used: Double, _ of: Double) -> some View {
        Section {
            bar(used, of, parts: [used / of]) {
                if let at = feed.state?.compacts {
                    Text("Compacts by itself at \(ChatCount.tokens(at))").font(.footnote).foregroundStyle(Ink.secondary)
                }
            }
            part(ChatMeter.ink(0), used, of) { Text("Used", comment: "The part of a conversation’s room that is used") }
            part(Ink.tertiary, max(0, of - used), of) { Text("Free") }
        } footer: {
            Text(verbatim: unsaid).foregroundStyle(Ink.secondary).accessibilityIdentifier("chat-context-unsaid")
        }
        let usage = feed.state?.usage
        let tokens = usage.flatMap(ChatCount.used)
        if tokens != nil || usage?.cost != nil {
            Section {
                if let tokens { FactRow(value: tokens, lines: 2) { Text("Tokens used") } }
                if let cost = usage?.cost {
                    FactRow(value: ChatCount.cost(cost)) { Text("Cost, as the agent counts it") }
                }
            } header: {
                CardTitle("The whole conversation")
            }
        }
        compact
    }

    /// That the agent tells no more, or what would have it tell more.
    private var unsaid: String {
        if feed.hello?.agent == "claude", feed.state?["follows"]?.bool == true {
            return String(localized: "Without Moonship’s mod Claude Code says how full it is here, not what fills it.")
        }
        return String(localized: "\(feed.agentName) says how full it is, not what fills it.")
    }

    // MARK: Parts of both

    private func bar(_ used: Double, _ of: Double, parts: [Double], @ViewBuilder under: () -> some View) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(verbatim: ChatCount.fullness(used: used, of: of)).monospacedDigit()
            ChatMeter(parts: parts)
            under()
        }
        .padding(.vertical, 4)
    }

    private func part(_ ink: Color?, _ count: Double, _ of: Double, @ViewBuilder name: () -> some View) -> some View {
        HStack(spacing: 10) {
            if let ink { Circle().fill(ink).frame(width: 9, height: 9) }
            FactRow(value: ChatCount.share(count, of: of)) { name() }.monospacedDigit()
        }
    }

    @ViewBuilder private var compact: some View {
        if feed.state?.can.contains("compact") == true {
            Section {
                Button("Compact") { feed.ask(["do": "compact"]) }
            } footer: {
                Text("Compact sums the conversation up, to free its room for what comes.")
                    .foregroundStyle(Ink.secondary)
            }
        }
    }
}

/// A bar of what fills the conversation, a colour by kind.
struct ChatMeter: View {
    let parts: [Double]

    static func ink(_ n: Int) -> Color {
        [Ink.working, Color.purple, Color.teal, Ink.waiting, Color.pink, Ink.done][n % 6]
    }

    var body: some View {
        GeometryReader { geometry in
            HStack(spacing: 1) {
                ForEach(Array(parts.enumerated()), id: \.offset) { n, part in
                    Self.ink(n).frame(width: max(2, geometry.size.width * min(1, max(0, part))))
                }
                Spacer(minLength: 0)
            }
            .background(Ink.tertiary.opacity(0.25))
            .clipShape(.capsule)
        }
        .frame(height: 8)
        .accessibilityHidden(true)
    }
}
