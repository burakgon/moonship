import MoonshipBridge
import SwiftUI

// What About has besides: the scheduled tasks that write into the chat, and what it changed in each repository (0.54).

/// The scheduled tasks that write here, each with what can be done with it.
struct ChatTaskRows: View {
    let host: Computer
    let feed: ChatFeed
    let tasks: [ChatTask]
    @State private var removes: ChatTask?
    @State private var refused: String?
    /// Those that something was asked of: the chat's state says what came of it.
    @State private var asked = Set<String>()
    @Environment(Fleet.self) private var fleet

    var body: some View {
        ForEach(tasks) { row($0) }
            .alert(
                Text("Remove “\(ReviewSource.visible(removes?.name ?? ""))”?"),
                isPresented: Binding(get: { removes != nil }, set: { if !$0 { removes = nil } }), presenting: removes
            ) { task in
                Button("Remove", role: .destructive) { act("remove", task) }
                Button("Cancel", role: .cancel) {}
            } message: { _ in
                Text("It does not write here any more. What it wrote stays.")
            }
        if let refused {
            Text(verbatim: refused).font(.footnote).foregroundStyle(Ink.failedText).accessibilityIdentifier("chat-task-refused")
        }
    }

    private func row(_ task: ChatTask) -> some View {
        let name = ReviewSource.visible(task.name)
        let says = Self.says(task, now: feed.clock().timeIntervalSince1970 * 1000)
        return HStack(spacing: 10) {
            Button { fleet.openTask(task.id, on: host) } label: {
                VStack(alignment: .leading, spacing: 2) {
                    Text(verbatim: name).lineLimit(2)
                    Text(verbatim: says).font(.footnote).foregroundStyle(Ink.secondary).lineLimit(2)
                    if let last = task.last, ["failed", "missed", "paused"].contains(last.end), !last.why.isEmpty {
                        Text(verbatim: ChatWords.sentences(last.why)).font(.footnote).foregroundStyle(Ink.waitingText).lineLimit(3)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading).contentShape(.rect)
            }
            .buttonStyle(.plain).accessibilityElement(children: .combine).accessibilityHint("Opens the task")
            if asked.contains(task.id) {
                ProgressView().frame(width: Measure.target, height: Measure.target)
            } else if feed.state?.can.contains("task") == true {
                Menu {
                    Button("Run Now", systemImage: "play") { act("run", task) }.disabled(task.runs)
                    if task.isPaused {
                        Button("Resume", systemImage: "play.circle") { act("resume", task) }
                    } else {
                        Button("Pause", systemImage: "pause.circle") { act("pause", task) }
                    }
                    Divider()
                    Button("Remove…", systemImage: "trash", role: .destructive) { removes = task }
                } label: {
                    Image(systemName: "ellipsis").foregroundStyle(Ink.secondary)
                        .frame(width: Measure.target, height: Measure.target).contentShape(.rect)
                }
                .buttonStyle(.plain).accessibilityLabel(Text("More About \(name)"))
                .accessibilityIdentifier("chat-task-more")
            }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("chat-about-task-" + task.id)
    }

    /// What stands under its name: how it is now, else when it runs, and when next.
    static func says(_ task: ChatTask, now: Double) -> String {
        if task.runs { return String(localized: "Runs now") }
        let when = ChatWords.local(task.when)
        if task.isPaused { return [String(localized: "Paused"), when].filter { !$0.isEmpty }.joined(separator: " · ") }
        let next = task.next.map { at in
            let date = Date(timeIntervalSince1970: at / 1000)
            return String(localized: "next \(ProfileWords.when(UInt64(max(0, date.timeIntervalSince1970)), now: UInt64(max(0, now / 1000))))")
        }
        let last = task.last.flatMap { ["failed", "missed", "stopped", "asking"].contains($0.end) ? TaskWords.end($0.end) : nil }
        return [when, next, last].compactMap(\.self).filter { !$0.isEmpty }.joined(separator: " · ")
    }

    private func act(_ act: String, _ task: ChatTask) {
        guard feed.acts() else { return refused = ChatFeed.notYet }
        refused = nil
        asked.insert(task.id)
        Task {
            defer { asked.remove(task.id) }
            do { try await feed.session.task(task.id, act) } catch ChatFailure.refused(let why) {
                refused = ChatWords.sentences(why)
            } catch {}
        }
    }
}

/// What the whole conversation changed, a line for each repository it works in.
struct ChatRepositoryRows: View {
    let host: Computer
    let terminal: Terminal
    let all: [ChatRepository]
    @Environment(Fleet.self) private var fleet

    var body: some View {
        ForEach(all) { row($0) }
    }

    private func row(_ one: ChatRepository) -> some View {
        HStack(spacing: 10) {
            Button { fleet.open(.changes, of: terminal.id, on: host, in: Self.identity(one, of: terminal, on: host)) } label: {
                VStack(alignment: .leading, spacing: 2) {
                    Text(verbatim: ReviewSource.visible(one.name)).lineLimit(2)
                    ViewThatFits(in: .horizontal) {
                        HStack(spacing: 8) {
                            if let branch = one.branch { Text(verbatim: ReviewSource.visible(branch)).lineLimit(1).fixedSize() }
                            counts(one)
                        }
                        VStack(alignment: .leading, spacing: 1) {
                            if let branch = one.branch { Text(verbatim: ReviewSource.visible(branch)).lineLimit(1).truncationMode(.middle) }
                            counts(one)
                        }
                    }
                    .font(.footnote).foregroundStyle(Ink.secondary)
                }
                .frame(maxWidth: .infinity, alignment: .leading).contentShape(.rect)
            }
            .buttonStyle(.plain).accessibilityElement(children: .combine).accessibilityHint("Opens Changes")
            if let pull = one.pull, let url = URL(string: pull.url) {
                Button { _ = fleet.press(url, on: host, in: terminal) } label: {
                    Label { Text(verbatim: "#\(pull.number)") } icon: { Image(systemName: "arrow.triangle.pull") }
                        .font(.footnote.monospacedDigit()).foregroundStyle(ink(pull.state))
                        .frame(minHeight: Measure.target).contentShape(.rect)
                }
                .buttonStyle(.plain).accessibilityLabel(Text("Pull request \(String(pull.number))"))
            }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("chat-about-repository-" + one.name)
    }

    private func counts(_ one: ChatRepository) -> some View {
        HStack(spacing: 6) {
            if let files = one.files {
                Text(files == 0 ? "nothing changed" : files == 1 ? "1 file" : "\(files) files")
            }
            if let added = one.added, added > 0 { Text(verbatim: "+\(added)").foregroundStyle(Ink.added) }
            if let removed = one.removed, removed > 0 { Text(verbatim: "−\(removed)").foregroundStyle(Ink.removed) }
        }
        .monospacedDigit().lineLimit(1).fixedSize()
    }

    private func ink(_ state: String) -> Color {
        switch state {
        case "open": Ink.done
        case "merged": .purple
        case "closed": Ink.failedText
        default: Ink.secondary
        }
    }

    /// Which of its project's repositories Changes opens at.
    @MainActor static func identity(_ one: ChatRepository, of terminal: Terminal, on host: Computer) -> Data? {
        host.repositories(of: terminal).first { SourceFile.same($0.folder, one.folder) }?.id.key
    }
}
