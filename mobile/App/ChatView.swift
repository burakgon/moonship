import MoonshipBridge
import SwiftUI

/// A Terminal whose program is a chat, drawn by the app: the conversation on
/// the terminal's own ground, and the composer at its foot. No key bar.
struct ChatView: View {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    @Environment(\.theme) private var theme
    @State private var atEnd = true
    @State private var position = ScrollPosition(edge: .bottom)
    @FocusState private var composing: Bool

    var body: some View {
        VStack(spacing: 0) {
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 14) {
                    if feed.more && feed.ready {
                        ProgressView().frame(maxWidth: .infinity).onAppear { feed.loadOlder() }
                    }
                    ForEach(feed.rows) { row in
                        ChatRowView(host: host, terminal: terminal, feed: feed, row: row)
                    }
                }
                .padding(.horizontal, 18).padding(.top, 12).padding(.bottom, 8)
                .frame(maxWidth: 720)
                .frame(maxWidth: .infinity)
            }
            .scrollPosition($position)
            // Reading puts the keyboard away: a scroll or a tap in the feed.
            .scrollDismissesKeyboard(.interactively)
            .simultaneousGesture(TapGesture().onEnded { composing = false })
            .defaultScrollAnchor(.bottom)
            .defaultScrollAnchor(.bottom, for: .sizeChanges)
            .onScrollGeometryChange(for: Bool.self) { geometry in
                geometry.contentSize.height - geometry.visibleRect.maxY < 48
            } action: { _, end in
                atEnd = end
            }
            .overlay(alignment: .bottom) {
                if !atEnd {
                    Button {
                        withAnimation { position.scrollTo(edge: .bottom) }
                    } label: {
                        Image(systemName: "arrow.down").font(.system(size: 15, weight: .semibold))
                            .frame(width: 40, height: 40)
                    }
                    .buttonStyle(.plain).glassEffect(in: .circle).padding(.bottom, 10)
                    .accessibilityLabel("Go to the end")
                }
            }
            .overlay {
                if let problem = feed.problem {
                    ContentUnavailableView(problem, systemImage: "bubble.left.and.exclamationmark.bubble.right")
                } else if !feed.ready && feed.items.isEmpty {
                    ProgressView()
                }
            }
            ChatQueue(feed: feed)
            ChatComposer(host: host, terminal: terminal, feed: feed, focused: $composing)
        }
        .background(Color(rgb: theme.background))
        .onAppear { feed.attach(host.bridge) }
        .onChange(of: host.bridge.map(ObjectIdentifier.init)) { feed.attach(host.bridge) }
    }
}

struct ChatRowView: View {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    let row: ChatFeed.Row
    @Environment(\.theme) private var theme
    @Environment(Fleet.self) private var fleet

    var body: some View {
        switch row {
        case .user(let item):
            ChatBubble(item: item)
        case .turn(let item, let open):
            if let ms = item["ms"]?.int, item["end"] != nil {
                Button {
                    toggle(item.id)
                } label: {
                    HStack(spacing: 4) {
                        Text(ChatTime.worked(ms, end: item["end"]?.string))
                        Image(systemName: "chevron.forward").font(.system(size: 11, weight: .semibold))
                            .rotationEffect(.degrees(open ? 90 : 0))
                    }
                    .font(.system(size: 14.5)).foregroundStyle(Ink.secondary)
                    .frame(minHeight: 34)
                }
                .buttonStyle(.plain)
                .accessibilityValue(open ? Text("Open") : Text("Folded"))
            }
        case .text(let item):
            ChatMarkdownView(blocks: ChatMarkdown.blocks(item.text, open: item.open))
        case .thought(let item):
            ChatThought(item: item, open: feed.opened.contains(item.id)) { toggle(item.id) }
        case .steps(let id, let folded, let shown):
            VStack(alignment: .leading, spacing: 0) {
                if !folded.isEmpty {
                    Button {
                        toggle("fold-" + id)
                    } label: {
                        HStack(spacing: 4) {
                            Text(ChatTime.summary(folded))
                            Image(systemName: "chevron.forward").font(.system(size: 11, weight: .semibold))
                        }
                        .font(.system(size: 14.5)).foregroundStyle(Ink.secondary).frame(minHeight: 34)
                    }
                    .buttonStyle(.plain)
                }
                ForEach(shown) { item in
                    ChatStep(item: item, open: feed.opened.contains(item.id), host: host, terminal: terminal) {
                        toggle(item.id)
                    }
                }
            }
        case .plan(let item):
            ChatPlan(item: item)
        case .note(let item):
            ChatNote(item: item, feed: feed)
        case .ask(let item):
            ChatAskLine(item: item)
        case .files(let turn):
            Button {
                fleet.panel = .changes(host.id, terminal.id)
            } label: {
                HStack(spacing: 8) {
                    Image(systemName: "arrow.triangle.branch").font(.system(size: 13))
                    Text("\(turn["files"]?.int ?? 0) files")
                    if let add = turn["add"]?.int, add > 0 {
                        Text(verbatim: "+\(add)").foregroundStyle(Ink.added)
                    }
                    if let del = turn["del"]?.int, del > 0 {
                        Text(verbatim: "−\(del)").foregroundStyle(Ink.removed)
                    }
                }
                .font(.system(size: 14.5).monospacedDigit())
                .padding(.horizontal, 12).frame(height: 36)
                .background(Color(rgb: theme.foreground).opacity(0.08), in: .rect(cornerRadius: 10))
            }
            .buttonStyle(.plain)
            .accessibilityHint("Opens Changes")
        }
    }

    private func toggle(_ id: String) {
        if feed.opened.contains(id) { feed.opened.remove(id) } else { feed.opened.insert(id) }
    }
}

/// What a person said: on the right, at most 84 % wide.
struct ChatBubble: View {
    let item: ChatItem
    @Environment(\.theme) private var theme

    var body: some View {
        VStack(alignment: .trailing, spacing: 4) {
            Text(verbatim: item.text).font(.system(size: ChatType.text)).lineSpacing(ChatType.leading - 2)
                .textSelection(.enabled)
                .padding(.horizontal, 14).padding(.vertical, 10)
                .background(Color(rgb: theme.foreground).opacity(0.08), in: .rect(cornerRadius: 20))
                .containerRelativeFrame(.horizontal, alignment: .trailing) { width, _ in width * 0.84 }
            switch item.state {
            case "sending": Text("Sending…").font(.caption).foregroundStyle(Ink.secondary)
            case "unsure": Text("It may have arrived.").font(.caption).foregroundStyle(Ink.waitingText)
            case "failed":
                Text(item["why"]?.string ?? String(localized: "Not sent.")).font(.caption)
                    .foregroundStyle(Ink.failed)
            default: EmptyView()
            }
            if let by = item["by"]?.string, by != UIDevice.current.name {
                Text(verbatim: by).font(.caption).foregroundStyle(Ink.tertiary)
            }
        }
        .frame(maxWidth: .infinity, alignment: .trailing)
    }
}

enum ChatTime {
    static func duration(_ ms: Int) -> String {
        let seconds = max(0, ms / 1000)
        if seconds < 60 { return "\(max(1, seconds)) s" }
        let minutes = seconds / 60
        if minutes < 60 { return seconds % 60 == 0 ? "\(minutes) m" : "\(minutes) m \(seconds % 60) s" }
        return "\(minutes / 60) h \(minutes % 60) m"
    }

    static func worked(_ ms: Int, end: String?) -> String {
        switch end {
        case "stopped": String(localized: "Stopped after \(duration(ms))")
        case "failed": String(localized: "Failed after \(duration(ms))")
        case "unknown": String(localized: "Ended")
        default: String(localized: "Worked for \(duration(ms))")
        }
    }

    /// "Read 3 files, ran 2 commands".
    static func summary(_ steps: [ChatItem]) -> String {
        var counts = [String: Int]()
        for step in steps { counts[step["verb"]?.string ?? "tool", default: 0] += 1 }
        let parts: [(String, (Int) -> String)] = [
            ("read", { $0 == 1 ? String(localized: "read 1 file") : String(localized: "read \($0) files") }),
            ("edit", { $0 == 1 ? String(localized: "edited 1 file") : String(localized: "edited \($0) files") }),
            ("run", { $0 == 1 ? String(localized: "ran 1 command") : String(localized: "ran \($0) commands") }),
            ("search", { $0 == 1 ? String(localized: "searched once") : String(localized: "searched \($0) times") }),
            ("fetch", { $0 == 1 ? String(localized: "fetched 1 page") : String(localized: "fetched \($0) pages") }),
            ("agent", { $0 == 1 ? String(localized: "ran 1 agent") : String(localized: "ran \($0) agents") }),
            ("tool", { $0 == 1 ? String(localized: "used 1 tool") : String(localized: "used \($0) tools") }),
        ]
        let text = parts.compactMap { verb, words in counts[verb].map(words) }.joined(separator: ", ")
        return text.prefix(1).uppercased() + text.dropFirst()
    }
}

/// A step: what the agent did, opening to its diff, output or list.
struct ChatStep: View {
    let item: ChatItem
    let open: Bool
    let host: Computer
    let terminal: Terminal
    let toggle: () -> Void
    @Environment(\.theme) private var theme
    @Environment(Fleet.self) private var fleet

    private var icon: String {
        switch item["verb"]?.string {
        case "read": "doc.text"
        case "search": "magnifyingglass"
        case "edit": "pencil"
        case "run": "apple.terminal"
        case "fetch": "globe"
        case "agent": "sparkle"
        case "ask": "questionmark.circle"
        default: "wrench.and.screwdriver"
        }
    }

    private var running: Bool { item.state == "doing" }

    /// A running step shows its time only from a start that is believable.
    private var time: String? {
        if let ms = item["ms"]?.int, !running { return ChatTime.duration(ms) }
        guard running, let began = item["began"]?.number else { return nil }
        let elapsed = Date().timeIntervalSince1970 * 1000 - began
        guard elapsed >= 0, elapsed < 24 * 3600 * 1000 else { return nil }
        return ChatTime.duration(Int(elapsed))
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Button(action: toggle) {
                HStack(spacing: 10) {
                    Group {
                        if running {
                            ProgressView().controlSize(.mini)
                        } else if item["verb"]?.string == "run" {
                            Text(verbatim: "›_").font(.system(size: 13, weight: .medium, design: .monospaced))
                                .foregroundStyle(item.state == "failed" ? Ink.failed : Ink.secondary)
                        } else {
                            Image(systemName: icon).font(.system(size: 13))
                                .foregroundStyle(item.state == "failed" ? Ink.failed : Ink.secondary)
                        }
                    }
                    .frame(width: 18)
                    Text(verbatim: item["title"]?.string ?? "").font(.system(size: 14.5, weight: .medium))
                    Text(verbatim: item["what"]?.string ?? "").font(.system(size: 13.5, design: .monospaced))
                        .foregroundStyle(Ink.secondary).lineLimit(1).truncationMode(.middle)
                    Spacer(minLength: 6)
                    if let add = item["add"]?.int, add > 0 {
                        Text(verbatim: "+\(add)").foregroundStyle(Ink.added)
                    }
                    if let del = item["del"]?.int, del > 0 {
                        Text(verbatim: "−\(del)").foregroundStyle(Ink.removed)
                    }
                    if let time { Text(verbatim: time).foregroundStyle(Ink.tertiary) }
                }
                .font(.system(size: 13.5).monospacedDigit())
                .frame(minHeight: 34).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityElement(children: .combine)
            .accessibilityValue(running ? Text("Working") : item.state == "failed" ? Text("Failed") : Text(""))
            if open { detail }
        }
    }

    @ViewBuilder private var detail: some View {
        if let diff = item["diff"]?.string, !diff.isEmpty {
            let lines = diff.split(separator: "\n", omittingEmptySubsequences: false)
                .filter { !$0.hasPrefix("---") && !$0.hasPrefix("+++") && !$0.hasPrefix("@@") }
            VStack(alignment: .leading, spacing: 0) {
                ForEach(Array(lines.prefix(12).enumerated()), id: \.offset) { _, line in
                    Text(verbatim: String(line)).font(.system(size: 12.5, design: .monospaced))
                        .foregroundStyle(line.hasPrefix("+") ? Ink.added : line.hasPrefix("-") ? Ink.removed : .primary)
                        .lineLimit(1).fixedSize()
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .background(
                            line.hasPrefix("+")
                                ? Ink.added.opacity(0.12) : line.hasPrefix("-") ? Ink.removed.opacity(0.12) : .clear)
                }
                if lines.count > 12 {
                    Button("\(lines.count - 12) more lines") { fleet.panel = .changes(host.id, terminal.id) }
                        .font(.system(size: 13)).padding(.top, 6)
                }
            }
            .padding(10).background(Color(rgb: theme.foreground).opacity(0.05), in: .rect(cornerRadius: 10))
        } else if let out = item["out"]?.string, !out.isEmpty {
            ScrollView {
                Text(verbatim: out).font(.system(size: 12.5, design: .monospaced))
                    .frame(maxWidth: .infinity, alignment: .leading).textSelection(.enabled)
            }
            .defaultScrollAnchor(.bottom)
            .frame(maxHeight: 240).fixedSize(horizontal: false, vertical: true)
            .padding(10).background(Color(rgb: theme.foreground).opacity(0.05), in: .rect(cornerRadius: 10))
        }
    }
}

/// A thought: a line with the brain, opening to its words.
struct ChatThought: View {
    let item: ChatItem
    let open: Bool
    let toggle: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Button(action: toggle) {
                HStack(spacing: 10) {
                    Image(systemName: "brain").font(.system(size: 13)).frame(width: 18)
                    Text(item.open ? "Thinking" : "Thought").font(.system(size: 14.5, weight: .medium))
                    Spacer(minLength: 6)
                    if let ms = item["ms"]?.int {
                        Text("for \(ChatTime.duration(ms))").font(.system(size: 13.5)).foregroundStyle(Ink.tertiary)
                    }
                }
                .foregroundStyle(Ink.secondary).frame(minHeight: 34).contentShape(.rect)
            }
            .buttonStyle(.plain)
            if open || item.open {
                Text(verbatim: item.text).font(.system(size: 14.5)).foregroundStyle(Ink.secondary)
                    .textSelection(.enabled).padding(.leading, 28)
            }
        }
    }
}

struct ChatPlan: View {
    let item: ChatItem

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            ForEach(Array((item["steps"]?.array ?? []).enumerated()), id: \.offset) { _, step in
                HStack(alignment: .firstTextBaseline, spacing: 10) {
                    Image(
                        systemName: step["state"]?.string == "done"
                            ? "checkmark.circle.fill" : step["state"]?.string == "doing" ? "circle.dotted" : "circle"
                    )
                    .font(.system(size: 13)).foregroundStyle(Ink.secondary).frame(width: 18)
                    Text(verbatim: step["text"]?.string ?? "").font(.system(size: 14.5))
                        .strikethrough(step["state"]?.string == "done", color: Ink.tertiary)
                        .foregroundStyle(step["state"]?.string == "done" ? Ink.secondary : .primary)
                }
            }
        }
    }
}

struct ChatNote: View {
    let item: ChatItem
    let feed: ChatFeed

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(verbatim: item.text).font(.system(size: 15))
                .foregroundStyle(
                    item["tone"]?.string == "bad"
                        ? Ink.failed : item["tone"]?.string == "warn" ? Ink.waitingText : .primary)
            if let action = item["action"]?.object, let id = action["id"]?.string, let name = action["name"]?.string {
                Button(name) {
                    Task { try? await feed.session.request(["do": "act", "id": item.id, "action": id]) }
                }
                .buttonStyle(.bordered).font(.system(size: 14.5, weight: .medium))
            }
        }
    }
}

/// An answered card stays as a line: "Allowed cargo bench · you, on the iPhone".
struct ChatAskLine: View {
    let item: ChatItem

    var body: some View {
        if item.state != "open" {
            let by = item["answer"]?["by"]?.string
            HStack(spacing: 10) {
                Image(systemName: "checkmark.circle").font(.system(size: 13)).frame(width: 18)
                Text(verbatim: item["title"]?.string ?? "").font(.system(size: 14.5))
                if let by {
                    Text(verbatim: "· " + (by == UIDevice.current.name ? String(localized: "you, on the iPhone") : by))
                        .font(.system(size: 13.5))
                }
            }
            .foregroundStyle(Ink.secondary).frame(minHeight: 34)
        }
    }
}

/// Messages waiting in the queue, above the composer.
struct ChatQueue: View {
    let feed: ChatFeed
    @Environment(\.theme) private var theme

    var body: some View {
        ForEach(feed.queued) { item in
            HStack(spacing: 8) {
                Text(verbatim: item.text).font(.system(size: 14.5)).lineLimit(2)
                Spacer(minLength: 6)
                Text("Waits").font(.system(size: 13)).foregroundStyle(Ink.secondary)
                Button("Drop", systemImage: "xmark") {
                    Task { try? await feed.session.request(["do": "drop", "id": item.id]) }
                }
                .labelStyle(.iconOnly).font(.system(size: 13)).foregroundStyle(Ink.secondary)
            }
            .padding(.horizontal, 14).frame(minHeight: 40)
            .background(Color(rgb: theme.foreground).opacity(0.06), in: .rect(cornerRadius: 12))
            .padding(.horizontal, 12).padding(.bottom, 6)
        }
    }
}
