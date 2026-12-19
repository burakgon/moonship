import MoonshipBridge
import SwiftUI

/// A project's work from a phone (0.29): its actions, run and watched, and
/// a workspace's pull request with its checks, threads and merge. All of
/// it is asked of the computer, which alone talks with GitHub.
/// The computer's words where it did not do what was asked.
struct Refusal: Error {
    let words: String
    init(_ words: String) { self.words = words }
}

extension Computer {
    /// Asks `projects WORDS…`; the answer, or the computer's words.
    func projectAnswer(_ words: [String]) async -> Result<ChatValue, Refusal> {
        guard canInteract, let bridge else { return .failure(Refusal(String(localized: "Connect to the computer first."))) }
        do {
            return .success(try await bridge.projectAnswer(words))
        } catch BridgeFailure.remote(let words) {
            return .failure(Refusal(words))
        } catch {
            return .failure(Refusal(String(localized: "The computer did not answer. Try again.")))
        }
    }

    /// Whether this computer lists and runs a project's actions.
    var doesWork: Bool { projects.catalog?.actions == true }
    /// Whether this computer reads its workspaces' pull requests.
    var readsPulls: Bool { projects.catalog?.pullRequests == true }
}

/// What the actions of the workspace in front are, read when it shows.
@MainActor @Observable
final class WorkspaceWork {
    var actions: ProjectActions?
    /// The Terminal each action was last run in, by its name.
    var running: [String: TerminalID] = [:]
    var asking: ProjectAction?
    var problem: String?

    func read(_ host: Computer, folder: String) async {
        guard host.doesWork, !folder.isEmpty else { return }
        if case .success(let answer) = await host.projectAnswer(["actions", folder]) {
            actions = ProjectActions(answer)
        }
    }

    func run(_ host: Computer, folder: String, _ action: ProjectAction, fleet: Fleet) {
        Task {
            switch await host.projectAnswer(["actions", folder, "run", action.id]) {
            case .success(let answer):
                if let id = answer["terminal"]?.int, id > 0 {
                    running[action.id] = TerminalID(id)
                    fleet.select(host, TerminalID(id))
                }
            case .failure(let why): problem = why.words
            }
        }
    }

    /// Allows a repository's action as the question showed it: one its
    /// file changed since is refused, and shown again as it is now.
    func allow(_ host: Computer, folder: String, _ action: ProjectAction) {
        Task {
            let shown = action.hash.isEmpty ? [] : ["--shown", action.hash]
            switch await host.projectAnswer(["actions", folder, "allow", action.id] + shown) {
            case .success(let answer): actions = ProjectActions(answer) ?? actions
            case .failure(let why):
                problem = why.words
                await read(host, folder: folder)
            }
        }
    }

    /// The Terminal it runs in now, where it still runs.
    func runs(_ host: Computer, _ action: ProjectAction) -> TerminalID? {
        guard let id = running[action.id], let terminal = host.terminals[id], terminal.facts.exitStatus == nil else {
            return nil
        }
        return id
    }
}

/// The workspace menu's part of the project's work: its actions and its
/// pull request.
struct WorkMenuItems: View {
    let host: Computer
    let terminal: Terminal
    let work: WorkspaceWork
    @Environment(Fleet.self) private var fleet

    private var folder: String { terminal.workspaceFolder }
    private var pull: ShipStatus.PullRequest? {
        host.projects.row(for: terminal.id)?.workspace.flatMap { host.projects.ships[$0.id.key]?.pr }
    }

    var body: some View {
        if host.doesWork || host.readsPulls {
            if let actions = work.actions, !actions.actions.isEmpty {
                Menu("Actions", systemImage: "play.rectangle") {
                    ForEach(actions.actions) { action in
                        if let id = work.runs(host, action) {
                            Menu {
                                Button("Show Its Terminal", systemImage: "apple.terminal") { fleet.select(host, id) }
                                Button("Stop", systemImage: "stop.fill", role: .destructive) {
                                    // As a person stops it in its Terminal: Control-C.
                                    host.perform(.write(id, Data([3])))
                                }
                            } label: {
                                Label {
                                    Text(verbatim: action.name)
                                    Text("Running")
                                } icon: {
                                    Image(systemName: "circle.dotted")
                                }
                            }
                        } else if action.asks {
                            Button {
                                work.asking = action
                            } label: {
                                Label {
                                    Text(verbatim: action.name)
                                    Text("Asks to run by itself")
                                } icon: {
                                    Image(systemName: "hand.raised")
                                }
                            }
                        } else {
                            Button {
                                work.run(host, folder: folder, action, fleet: fleet)
                            } label: {
                                Label {
                                    Text(verbatim: action.name)
                                    Text(verbatim: action.command)
                                } icon: {
                                    Image(systemName: ActionIcon.symbol(action.icon))
                                }
                            }
                            .accessibilityIdentifier("action-" + action.id)
                        }
                    }
                }
                .accessibilityIdentifier("workspace-actions")
            }
            if let pull, host.readsPulls {
                Button {
                    fleet.panel = .pull(host.id, terminal.id)
                } label: {
                    Label {
                        Text("Pull Request #\(pull.number)")
                        Text(verbatim: PullWords.checks(pull.checks.rawValue))
                    } icon: {
                        Image(systemName: "arrow.triangle.pull")
                    }
                }
                .accessibilityIdentifier("workspace-pull")
            }
            if let root = host.projects.row(for: terminal.id)?.workspace?.root, host.doesWork {
                Button("Issues", systemImage: "smallcircle.filled.circle") { fleet.panel = .issues(host.id, root) }
                    .accessibilityIdentifier("workspace-issues")
            }
            Divider()
        }
    }
}

/// The question a repository's action asks before it runs by itself, in
/// its own words.
struct ActionQuestion: ViewModifier {
    let host: Computer
    let folder: String
    let work: WorkspaceWork

    func body(content: Content) -> some View {
        content
            .alert(
                Text("Let “\(work.asking?.name ?? "")” Run by Itself?"),
                isPresented: Binding(get: { work.asking != nil }, set: { if !$0 { work.asking = nil } }),
                presenting: work.asking
            ) { action in
                Button("Allow") { work.allow(host, folder: folder, action) }
                Button("Cancel", role: .cancel) {}
            } message: { action in
                Text(
                    verbatim: String(
                        localized:
                            "From the repository: it runs by itself only once you allow it. It runs \(action.command) in the workspace’s folder \(action.when == "made" ? String(localized: "in each new workspace") : String(localized: "before a workspace is deleted"))."
                    ))
            }
            .alert(
                Text("The action did not run"),
                isPresented: Binding(get: { work.problem != nil }, set: { if !$0 { work.problem = nil } })
            ) {
                Button("OK", role: .cancel) {}
            } message: {
                Text(verbatim: ChatWords.local(work.problem ?? ""))
            }
    }
}

/// An action's icon as the window names it.
enum ActionIcon {
    static func symbol(_ icon: String) -> String {
        switch icon {
        case "test": "checkmark.seal"
        case "lint": "sparkles"
        case "build": "hammer"
        case "configure": "gearshape"
        case "debug": "ant"
        default: "play"
        }
    }
}

enum PullWords {
    static func checks(_ state: String) -> String {
        switch state {
        case "failing": String(localized: "Checks failing")
        case "running": String(localized: "Checks running")
        case "passing": String(localized: "Checks passed")
        default: String(localized: "No checks")
        }
    }

    static func state(_ state: String) -> String {
        switch state {
        case "draft": String(localized: "Draft")
        case "merged": String(localized: "Merged")
        case "closed": String(localized: "Closed")
        default: String(localized: "Open")
        }
    }

    static func method(_ word: String) -> String {
        switch word {
        case "squash": String(localized: "Squash and Merge")
        case "rebase": String(localized: "Rebase and Merge")
        default: String(localized: "Create a Merge Commit")
        }
    }
}

/// A workspace's pull request: its checks with a failing one's log, the
/// review threads, Hand to the Agent, rerun, and merge with its question.
struct PullRequestPage: View {
    let host: Computer
    let terminal: Terminal
    @Environment(\.dismiss) private var dismiss
    @Environment(\.openURL) private var openURL
    @Environment(Fleet.self) private var fleet
    @State private var page: PullPage?
    @State private var problem: String?
    @State private var none = false
    @State private var busy = false
    @State private var merging: String?
    @State private var log: (check: PullPage.Check, text: String)?
    @State private var handed: String?
    /// The eye as it was just turned, until the page is read again.
    @State private var watching: Bool?

    private var id: String? { host.projects.row(for: terminal.id)?.workspace?.id.word }
    private var number: Int? {
        host.projects.row(for: terminal.id)?.workspace.flatMap { host.projects.ships[$0.id.key]?.pr?.number }
    }

    var body: some View {
        List {
            if let problem {
                Section {
                    Text(verbatim: ChatWords.local(problem)).foregroundStyle(Ink.failed)
                    Button("Try Again") { Task { await read() } }
                }
            }
            if let page {
                head(page)
                checks(page)
                threads(page)
                said(page)
                merge(page)
            } else if none {
                Text("This workspace has no open pull request.").foregroundStyle(Ink.secondary)
            } else if problem == nil {
                HStack(spacing: 10) {
                    ProgressView()
                    Text("Asking \(host.profile.name)…").foregroundStyle(Ink.secondary)
                }
            }
        }
        .sheetTitle(LocalizedStringKey(number.map { String(localized: "Pull Request #\($0)") } ?? String(localized: "Pull Request")))
        .toolbar {
            if let url = page?.page {
                ToolbarItem(placement: .primaryAction) {
                    Button("Open on the Web", systemImage: "safari") { openURL(url) }
                }
            }
        }
        .task { await read() }
        .refreshable { await read() }
        .alert(
            Text(merging.map(PullWords.method) ?? ""),
            isPresented: Binding(get: { merging != nil }, set: { if !$0 { merging = nil } }), presenting: merging
        ) { method in
            Button(PullWords.method(method), role: .destructive) { act(["merge", method, page?.head ?? ""]) }
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            if let page {
                Text(
                    "#\(page.number) goes into \(page.base) on \(page.host) as it stands now: \(page.files) files, +\(page.added) −\(page.removed). This cannot be undone from here."
                )
            }
        }
        .sheet(
            isPresented: Binding(get: { log != nil }, set: { if !$0 { log = nil } })
        ) {
            if let log {
                NavigationStack {
                    ScrollView([.vertical, .horizontal]) {
                        Text(verbatim: log.text).font(.caption.monospaced()).textSelection(.enabled).padding()
                    }
                    .defaultScrollAnchor(.bottom)
                    .sheetTitle(LocalizedStringKey(log.check.name))
                }
            }
        }
        .accessibilityIdentifier("pull-page")
    }

    private func read() async {
        guard let id else {
            problem = String(localized: "This tab is in no workspace of a project.")
            return
        }
        var words = ["pull-page", id]
        if let number { words.append(String(number)) }
        switch await host.projectAnswer(words) {
        case .success(let answer):
            page = PullPage(answer: answer)
            none = page == nil
            problem = nil
        case .failure(let why): problem = why.words
        }
    }

    private func act(_ words: [String]) {
        guard let id, let page else { return }
        busy = true
        Task {
            defer { busy = false }
            switch await host.projectAnswer(["pull-do", id, String(page.number)] + words) {
            case .success(let answer): self.page = PullPage(answer: answer) ?? self.page
            case .failure(let why): problem = why.words
            }
        }
    }

    /// Opens or closes the eye: the computer tells the workspace's agent of
    /// failed checks, new comments and a conflict by itself.
    private func watch(_ on: Bool) {
        guard let id else { return }
        watching = on
        Task {
            switch await host.projectAnswer(["pull-watch", id, on ? "on" : "off"]) {
            case .success:
                await read()
                watching = nil
            case .failure(let why):
                watching = nil
                problem = why.words
            }
        }
    }

    /// What the computer writes for the agent: into the field of the
    /// workspace's chat, to be read and sent; else copied.
    private func hand(_ what: [String]) {
        guard let id, let page else { return }
        Task {
            switch await host.projectAnswer(["pull-ask", id, String(page.number)] + what) {
            case .success(let answer):
                // A computer that puts it into the chat's field itself says
                // no text: the chat is opened to send it.
                let text = answer["text"]?.string ?? ""
                let chats = host.projects.row(for: terminal.id)?.terminals.compactMap { host.terminals[$0] }
                    .filter { $0.chatID != nil } ?? []
                if let chat = chats.first {
                    if !text.isEmpty {
                        let feed = chat.chatFeed()
                        feed.draft = feed.draft.isEmpty ? text : feed.draft + "\n\n" + text
                        feed.typed()
                    }
                    dismiss()
                    fleet.select(host, chat.id)
                } else if text.isEmpty {
                    handed = String(localized: "Handed to the agent.")
                } else {
                    UIPasteboard.general.string = text
                    handed = String(localized: "Copied: this workspace has no chat to put it in.")
                }
            case .failure(let why): problem = why.words
            }
        }
    }

    @ViewBuilder private func head(_ page: PullPage) -> some View {
        Section {
            VStack(alignment: .leading, spacing: 6) {
                Text(verbatim: page.title).font(.headline)
                Text(verbatim: "\(PullWords.state(page.state)) · \(page.branch) → \(page.base)")
                    .font(.subheadline).foregroundStyle(Ink.secondary)
                HStack(spacing: 8) {
                    Text(page.files == 1 ? "1 file" : "\(page.files) files")
                    Text(verbatim: "+\(page.added)").foregroundStyle(Ink.added)
                    Text(verbatim: "−\(page.removed)").foregroundStyle(Ink.removed)
                }
                .font(.subheadline).monospacedDigit()
            }
            .padding(.vertical, 4)
            .accessibilityElement(children: .combine)
            if page.state == "open" || page.state == "draft" {
                Toggle(isOn: Binding(get: { watching ?? page.watch }, set: watch)) {
                    VStack(alignment: .leading, spacing: 3) {
                        Label("Tell the Agent", systemImage: "eye")
                        Text(
                            "When a check fails or a comment comes, the agent hears of it without a press: once for each change, and never while it works or asks you something."
                        )
                        .font(.footnote).foregroundStyle(Ink.secondary)
                    }
                }
                .toggleStyle(GreenSwitch())
                .disabled(watching != nil)
                .accessibilityIdentifier("pull-watch")
            }
            if !page.untold.isEmpty || page.outside > 0 {
                VStack(alignment: .leading, spacing: 8) {
                    if !page.untold.isEmpty { Text(verbatim: page.untold).font(.subheadline) }
                    if page.outside > 0 {
                        Text(
                            page.outside == 1
                                ? "1 comment is from outside the repository: read it before your agent does."
                                : "\(page.outside) comments are from outside the repository: read them before your agent does."
                        )
                        .font(.subheadline).foregroundStyle(Ink.waitingText)
                    }
                    Button("Hand to the Agent") { hand(["news"]) }.fontWeight(.semibold)
                        .accessibilityIdentifier("pull-hand-news")
                }
            }
            if let handed { Text(verbatim: handed).font(.footnote).foregroundStyle(Ink.secondary) }
        }
    }

    @ViewBuilder private func checks(_ page: PullPage) -> some View {
        Section {
            if page.checks.isEmpty { Text("No checks ran.").foregroundStyle(Ink.secondary) }
            ForEach(page.checks) { check in
                Button {
                    guard check.failed, !check.job.isEmpty, let id else { return }
                    Task {
                        switch await host.projectAnswer(["pull-log", id, check.job]) {
                        case .success(let answer):
                            let step = answer["step"]?.string ?? ""
                            let text = answer["log"]?.string ?? ""
                            log = (check, (step.isEmpty ? "" : step + "\n\n") + String(text.suffix(200_000)))
                        case .failure(let why): problem = why.words
                        }
                    }
                } label: {
                    HStack(spacing: 10) {
                        Image(systemName: Self.symbol(check.state)).foregroundStyle(Self.ink(check.state)).frame(width: 20)
                        Text(verbatim: check.name).lineLimit(2)
                        Spacer(minLength: 6)
                        if check.required { Text("Required").font(.caption).foregroundStyle(Ink.tertiary) }
                        if check.failed && !check.job.isEmpty {
                            Image(systemName: "doc.text.magnifyingglass").foregroundStyle(Ink.secondary)
                        }
                    }
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityHint(check.failed ? Text("Shows its log") : Text(""))
            }
            if !page.failing.isEmpty {
                Button("Hand the Failing Checks to the Agent") { hand(["checks"]) }
                    .accessibilityIdentifier("pull-hand-checks")
                if page.write {
                    Button("Run the Failed Checks Again") { act(["rerun", "failed"]) }.disabled(busy)
                        .accessibilityIdentifier("pull-rerun")
                }
            }
        } header: {
            Text(verbatim: PullWords.checks(page.checksState))
        }
    }

    @ViewBuilder private func threads(_ page: PullPage) -> some View {
        let open = page.openThreads
        if !open.isEmpty {
            Section("Waiting for an Answer") {
                ForEach(open) { thread in
                    VStack(alignment: .leading, spacing: 6) {
                        Text(verbatim: thread.path + (thread.line > 0 ? ":\(thread.line)" : ""))
                            .font(.caption.monospaced()).foregroundStyle(Ink.secondary)
                        ForEach(thread.comments) { comment in
                            VStack(alignment: .leading, spacing: 2) {
                                Text(verbatim: comment.author).font(.subheadline.weight(.semibold))
                                Text(verbatim: comment.body).font(.subheadline).lineLimit(8)
                            }
                        }
                        HStack(spacing: 16) {
                            Button("Hand to the Agent") { hand(["thread", thread.id]) }
                            if page.write {
                                Button("Resolve") { act(["resolve", thread.id]) }.disabled(busy)
                            }
                        }
                        .buttonStyle(.borderless).font(.subheadline.weight(.medium))
                    }
                    .padding(.vertical, 4)
                }
            }
        }
    }

    /// What was said of the whole: each review and comment with who wrote
    /// it, as the window's page has them under "On the whole".
    @ViewBuilder private func said(_ page: PullPage) -> some View {
        let said = page.comments.filter { !$0.body.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || $0.kind != "comment" }
        if !said.isEmpty {
            Section("On the Whole") {
                ForEach(said.suffix(30)) { comment in
                    VStack(alignment: .leading, spacing: 4) {
                        HStack(spacing: 8) {
                            Text(
                                verbatim: comment.author == page.viewer && !page.viewer.isEmpty
                                    ? String(localized: "\(comment.author) (you)") : comment.author
                            )
                            .font(.subheadline.weight(.semibold))
                            if let (word, ink) = Self.kind(comment.kind) {
                                Text(word).font(.caption.weight(.medium)).foregroundStyle(ink)
                                    .padding(.horizontal, 6).padding(.vertical, 2)
                                    .background(ink.opacity(0.14), in: .rect(cornerRadius: 5))
                            }
                        }
                        if !comment.body.isEmpty {
                            Text(verbatim: comment.body).font(.subheadline).foregroundStyle(Ink.secondary).lineLimit(8)
                        }
                    }
                    .padding(.vertical, 2)
                    .accessibilityElement(children: .combine)
                }
            }
        }
    }

    static func kind(_ kind: String) -> (LocalizedStringKey, Color)? {
        switch kind {
        case "approved": ("Approved", Ink.done)
        case "changes": ("Asks for Changes", Ink.failed)
        case "dismissed": ("Dismissed", Ink.tertiary)
        default: nil
        }
    }

    @ViewBuilder private func merge(_ page: PullPage) -> some View {
        if page.write, page.state == "open" {
            Section {
                if page.mergeable == "no" {
                    Text("It conflicts with \(page.base).").foregroundStyle(Ink.failed)
                    Button("Hand the Conflicts to the Agent") { hand(["conflicts"]) }
                } else if !page.blocked.isEmpty {
                    Text(verbatim: page.blocked).foregroundStyle(Ink.secondary)
                }
                ForEach(page.methods, id: \.self) { method in
                    Button(PullWords.method(method)) { merging = method }
                        .disabled(busy || page.mergeable == "no")
                        .accessibilityIdentifier("pull-merge-" + method)
                }
            } header: {
                Text("Merge")
            }
        }
    }

    static func symbol(_ state: String) -> String {
        switch state {
        case "passing": "checkmark.circle.fill"
        case "failing": "xmark.circle.fill"
        case "running", "waiting": "circle.dotted"
        case "approval": "hand.raised.circle"
        default: "minus.circle"
        }
    }

    static func ink(_ state: String) -> Color {
        switch state {
        case "passing": Ink.done
        case "failing": Ink.failed
        case "running", "waiting", "approval": Ink.waitingText
        default: Ink.tertiary
        }
    }
}
