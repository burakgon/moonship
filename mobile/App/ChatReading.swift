import MoonshipBridge
import SwiftUI

/// Counts of tokens as the window writes them: 412K, 1.8M.
enum ChatCount {
    static func tokens(_ count: Double) -> String {
        guard count.isFinite, count >= 0 else { return "0" }
        if count >= 999_500 {
            let tenths = (count / 100_000).rounded()
            return tenths.truncatingRemainder(dividingBy: 10) == 0
                ? "\(Int(tenths / 10))M" : (tenths / 10).formatted(.number.precision(.fractionLength(1))) + "M"
        }
        return count >= 1000 ? "\(Int((count / 1000).rounded()))K" : "\(Int(count))"
    }

    /// "1.8M in · 1.6M cached · 92K out".
    static func used(_ usage: ChatUsage) -> String {
        var parts = [String(localized: "\(tokens(usage.input)) in")]
        if usage.cached > 0 { parts.append(String(localized: "\(tokens(usage.cached)) cached")) }
        parts.append(String(localized: "\(tokens(usage.output)) out"))
        return parts.joined(separator: " · ")
    }

    static func cost(_ dollars: Double) -> String {
        dollars.formatted(.currency(code: "USD").precision(.fractionLength(2)))
    }
}

/// Where the conversation was compacted: a quiet break with the sizes it
/// went between, where the agent tells them.
struct ChatCompacted: View {
    let item: ChatItem

    private var words: String {
        if let before = item["before"]?.number, let after = item["after"]?.number, before > 0, after >= 0 {
            return String(
                localized: "Conversation compacted · \(ChatCount.tokens(before)) → \(ChatCount.tokens(after)) tokens")
        }
        return String(localized: "Conversation compacted")
    }

    var body: some View {
        HStack(spacing: 10) {
            Rectangle().fill(Ink.rule).frame(height: 1)
            Text(verbatim: words).chatFont(size: 13.5, digits: true).foregroundStyle(Ink.secondary)
                .lineLimit(2).multilineTextAlignment(.center).layoutPriority(1)
            Rectangle().fill(Ink.rule).frame(height: 1)
        }
        .frame(minHeight: 34)
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("chat-compacted")
    }
}

/// The last five lines of a command that runs, as they come, with how long
/// it has run.
struct ChatLiveTail: View {
    let out: String
    let since: Double?
    @Environment(\.theme) private var theme

    static func tail(_ out: String, lines: Int = 5) -> [String] {
        let all = out.split(separator: "\n", omittingEmptySubsequences: false).map(String.init)
        let trimmed = all.last?.isEmpty == true ? Array(all.dropLast()) : all
        return Array(trimmed.suffix(lines))
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            ForEach(Array(Self.tail(out).enumerated()), id: \.offset) { _, line in
                Text(verbatim: line.isEmpty ? " " : line).chatFont(size: 12, design: .monospaced)
                    .foregroundStyle(Ink.secondary).lineLimit(1).truncationMode(.tail)
            }
            if let since {
                TimelineView(.periodic(from: .now, by: 1)) { context in
                    let ms = context.date.timeIntervalSince1970 * 1000 - since
                    if ms >= 0, ms < 24 * 3600 * 1000, let time = ChatTime.duration(Int(ms)) {
                        Text("Running for \(time)").chatFont(size: 12, digits: true).foregroundStyle(Ink.tertiary)
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(10).background(Color(rgb: theme.foreground).opacity(0.05), in: .rect(cornerRadius: 10))
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("chat-live-output")
    }
}

/// Stops one step that goes on by itself, the conversation going on.
struct ChatStopStep: View {
    let item: ChatItem
    let feed: ChatFeed
    @State private var asked = false

    var body: some View {
        Button {
            asked = true
            Task {
                do {
                    try await feed.session.request(["do": "act", "id": item.id, "action": "stop"])
                } catch ChatFailure.refused(let words) {
                    feed.problemWithSend = words
                    asked = false
                } catch { asked = false }
            }
        } label: {
            Text("Stop").chatFont(size: 13.5, weight: .semibold)
                .padding(.horizontal, 12).frame(minHeight: 30)
                .background(Ink.failed.opacity(0.14), in: .capsule)
                .foregroundStyle(Ink.failed)
        }
        .buttonStyle(.plain)
        .disabled(asked)
        .accessibilityIdentifier("chat-stop-step-" + item.id)
    }
}

extension ChatFeed {
    /// The steps that go on by themselves: sub-agents and commands in the
    /// background, oldest first.
    var running: [ChatItem] {
        items.filter { $0.kind == "step" && $0.state == "doing" && $0["background"]?.bool == true }
    }

    /// A card that waits for a person inside one of them.
    var runningAsks: Bool {
        let inside = Set(running.map(\.id))
        return (state?.asks ?? []).contains { id in
            items.first { $0.id == id }.flatMap { $0["in"]?.string }.map(inside.contains) ?? false
        }
    }
}

/// One line above the field: what goes on by itself ("1 agent · 2 shells")
/// at its left, the plan's step on now at its right. Each opens its list.
/// Without either, nothing.
struct ChatWorkStrip: View {
    let feed: ChatFeed
    @Environment(\.theme) private var theme

    private var steps: [ChatValue] { feed.plan?["steps"]?.array ?? [] }

    private var summary: String {
        let agents = feed.running.filter { $0["verb"]?.string == "agent" }.count
        let shells = feed.running.count - agents
        var parts = [String]()
        if agents > 0 { parts.append(agents == 1 ? String(localized: "1 agent") : String(localized: "\(agents) agents")) }
        if shells > 0 { parts.append(shells == 1 ? String(localized: "1 shell") : String(localized: "\(shells) shells")) }
        return parts.joined(separator: ", ")
    }

    var body: some View {
        if !feed.running.isEmpty || !steps.isEmpty {
            // Two lines (0.31): what runs by itself, then the plan's step.
            VStack(alignment: .leading, spacing: 0) {
                if !feed.running.isEmpty {
                    Button {
                        feed.sheet = .running
                    } label: {
                        HStack(spacing: 8) {
                            ProgressView().controlSize(.mini)
                            Text(verbatim: summary).chatFont(size: 14).lineLimit(1)
                            if let oldest = feed.running.compactMap({ $0["began"]?.number }).min() {
                                TimelineView(.periodic(from: .now, by: 1)) { context in
                                    let ms = context.date.timeIntervalSince1970 * 1000 - oldest
                                    if ms >= 0, ms < 24 * 3600 * 1000, let time = ChatTime.duration(Int(ms)) {
                                        Text(verbatim: time).chatFont(size: 13, digits: true).foregroundStyle(Ink.tertiary)
                                    }
                                }
                            }
                            if feed.runningAsks {
                                Text("Asks you").chatFont(size: 13, weight: .semibold).foregroundStyle(Ink.waitingText)
                            }
                        }
                        .frame(minHeight: 40).contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    .accessibilityIdentifier("chat-strip-running")
                }
                if !steps.isEmpty { plan }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 14)
            .background(Color(rgb: theme.foreground).opacity(0.06), in: .rect(cornerRadius: 12))
            .padding(.horizontal, 12).padding(.bottom, 6)
        }
    }

    private var plan: some View {
        let current =
            steps.firstIndex { $0["state"]?.string == "doing" }
            ?? steps.firstIndex { $0["state"]?.string != "done" }
        let all = steps.allSatisfy { $0["state"]?.string == "done" }
        return Button {
            feed.sheet = .panel(.todos)
        } label: {
            HStack(spacing: 8) {
                Text(all ? String(localized: "All done") : String(localized: "Step \((current ?? 0) + 1) of \(steps.count)"))
                    .chatFont(size: 13, digits: true).foregroundStyle(Ink.secondary).fixedSize()
                if !all, let current, steps.indices.contains(current) {
                    Text(verbatim: "· " + (steps[current]["text"]?.string ?? "")).chatFont(size: 14).lineLimit(1)
                }
                Spacer(minLength: 0)
                Image(systemName: "chevron.up").chatFont(size: 11, weight: .semibold).foregroundStyle(Ink.secondary)
            }
            .frame(minHeight: 34).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text("Plan"))
        .accessibilityIdentifier("chat-strip-plan")
    }
}

/// What goes on by itself, each with its time and Stop where it stops
/// alone; a press on one opens it in the conversation.
struct ChatRunningSheet: View {
    let feed: ChatFeed
    @Environment(\.dismiss) private var dismiss
    @Environment(\.theme) private var theme

    var body: some View {
        NavigationStack {
            List {
                if feed.running.isEmpty {
                    Text("Nothing runs by itself now.").foregroundStyle(Ink.secondary)
                }
                ForEach(feed.running) { step in
                    HStack(spacing: 10) {
                        Button {
                            feed.opened.insert(step.id)
                            dismiss()
                        } label: {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(verbatim: ChatWords.local(step["title"]?.string ?? "")).font(.body.weight(.medium))
                                Text(verbatim: step["short"]?.string ?? step["what"]?.string ?? "")
                                    .font(.footnote.monospaced()).foregroundStyle(Ink.secondary).lineLimit(2)
                            }
                            .frame(maxWidth: .infinity, alignment: .leading).contentShape(.rect)
                        }
                        .buttonStyle(.plain)
                        if step["stop"]?.bool == true { ChatStopStep(item: step, feed: feed) }
                    }
                }
                let stoppable = feed.running.filter { $0["stop"]?.bool == true }
                if stoppable.count >= 2 {
                    Button("Stop All", role: .destructive) {
                        for step in stoppable {
                            Task { try? await feed.session.request(["do": "act", "id": step.id, "action": "stop"]) }
                        }
                    }
                    .accessibilityIdentifier("chat-stop-all")
                }
            }
            .sheetTitle("Running")
        }
        .fittedSheet()
        .sheetGround(theme.raisedSheet)
    }
}

/// The agent's to-do list for this conversation, the last it wrote: done
/// ones ticked, the one under way marked.
struct ChatTodos: View {
    let feed: ChatFeed
    @Environment(\.theme) private var theme

    private var steps: [ChatValue] { feed.items.last { $0.kind == "plan" }?["steps"]?.array ?? [] }

    var body: some View {
        NavigationStack {
            List {
                if steps.isEmpty {
                    Text("No to-dos in this conversation yet: they show here once the agent makes a list of what it does.")
                        .foregroundStyle(Ink.secondary)
                }
                ForEach(Array(steps.enumerated()), id: \.offset) { _, step in
                    HStack(spacing: 12) {
                        Group {
                            switch step["state"]?.string {
                            case "done": Image(systemName: "checkmark.circle.fill").foregroundStyle(Ink.done)
                            case "doing": ProgressView().controlSize(.small)
                            default: Image(systemName: "circle").foregroundStyle(Ink.tertiary)
                            }
                        }
                        .frame(width: 22)
                        Text(verbatim: step["text"]?.string ?? "")
                            .foregroundStyle(step["state"]?.string == "done" ? Ink.secondary : .primary)
                        Spacer(minLength: 0)
                        if step["state"]?.string == "doing" {
                            Text("Under way").font(.footnote).foregroundStyle(Ink.secondary)
                        }
                    }
                    .accessibilityElement(children: .combine)
                }
            }
            .sheetTitle(LocalizedStringKey(title))
        }
        .fittedSheet()
        .sheetGround(theme.raisedSheet)
        .accessibilityIdentifier("chat-todos")
    }

    private var title: String {
        let done = steps.filter { $0["state"]?.string == "done" }.count
        return steps.isEmpty ? String(localized: "To-dos") : String(localized: "To-dos · \(done) of \(steps.count) done")
    }
}

/// The card about the conversation: what the agent tells of it, as the
/// window's card under the chat's name.
struct ChatAbout: View {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    @Environment(\.theme) private var theme
    @Environment(\.dismiss) private var dismiss
    @Environment(Fleet.self) private var fleet

    private func shown(_ id: String) -> String? {
        ChatStart.option(feed.state, id).flatMap { $0["shown"]?.string ?? $0["value"]?.string }.map(ChatWords.local)
    }

    var body: some View {
        NavigationStack {
            List {
                Section {
                    row("Agent", value: feed.agentName + (profileTitle.map { " · " + $0 } ?? ""))
                    if let model = shown("model") {
                        row("Model", value: [model, shown("effort")].compactMap { $0 }.joined(separator: " · "))
                    }
                    if let folder = feed.hello?.folder, !folder.isEmpty {
                        row("Folder", value: (folder as NSString).lastPathComponent, mono: true)
                    }
                    if let plan = planWords { row("Plan", value: plan) }
                }
                if let context = feed.state?.context {
                    Section("Context") {
                        VStack(alignment: .leading, spacing: 8) {
                            Text(verbatim: ChatFullness.words(used: context.used, of: context.of)).monospacedDigit()
                            ProgressView(value: min(1, context.used / context.of))
                                .tint(context.used / context.of >= 0.8 ? Ink.waitingText : Ink.working)
                        }
                        .padding(.vertical, 4)
                        .accessibilityElement(children: .combine)
                    }
                }
                if let usage = feed.state?.usage {
                    Section("Tokens used") {
                        Text(verbatim: ChatCount.used(usage)).monospacedDigit()
                        if let cost = usage.cost {
                            row("Cost, as the agent counts it", value: ChatCount.cost(cost))
                        }
                    }
                }
                if !feed.running.isEmpty {
                    Section("Running") {
                        ForEach(feed.running) { step in
                            HStack {
                                Text(verbatim: step["short"]?.string ?? step["what"]?.string ?? "")
                                    .font(.callout.monospaced()).lineLimit(2)
                                Spacer(minLength: 6)
                                if step["stop"]?.bool == true { ChatStopStep(item: step, feed: feed) }
                            }
                        }
                    }
                }
                let files = turnsChanged
                if files > 0 {
                    Section {
                        Button {
                            dismiss()
                            fleet.panel = .changes(host.id, terminal.id)
                        } label: {
                            HStack {
                                Text(files == 1 ? "1 file changed" : "\(files) files changed")
                                Spacer()
                                Text("Review Changes").foregroundStyle(Ink.secondary)
                            }
                        }
                        .accessibilityIdentifier("chat-about-changes")
                    }
                }
            }
            .sheetTitle(LocalizedStringKey(terminal.facts.displayName))
        }
        .fittedSheet()
        .sheetGround(theme.raisedSheet)
        .accessibilityIdentifier("chat-about")
    }

    private var profileTitle: String? {
        guard let id = host.layout.profiles[terminal.id] else { return nil }
        return host.agentProfiles?.first { $0.id == id }?.name.nilIfEmpty
    }

    private var planWords: String? {
        guard let steps = feed.items.last(where: { $0.kind == "plan" })?["steps"]?.array, !steps.isEmpty else {
            return nil
        }
        let done = steps.filter { $0["state"]?.string == "done" }.count
        if done == steps.count { return String(localized: "All \(steps.count) done") }
        let now = steps.first { $0["state"]?.string == "doing" } ?? steps.first { $0["state"]?.string != "done" }
        return String(localized: "\(done) of \(steps.count) done") + (now?["text"]?.string.map { " · " + $0 } ?? "")
    }

    /// Files the turns of this conversation changed, as their cards count them.
    private var turnsChanged: Int {
        feed.items.filter { $0.kind == "turn" }.compactMap { $0["files"]?.int }.max() ?? 0
    }

    private func row(_ title: LocalizedStringKey, value: String, mono: Bool = false) -> some View {
        HStack(alignment: .firstTextBaseline) {
            Text(title).foregroundStyle(Ink.secondary)
            Spacer(minLength: 12)
            Text(verbatim: value).font(mono ? .callout.monospaced() : .body).multilineTextAlignment(.trailing)
                .textSelection(.enabled)
        }
        .accessibilityElement(children: .combine)
    }
}

extension String {
    var nilIfEmpty: String? { isEmpty ? nil : self }
}
