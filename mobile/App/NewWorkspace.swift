import MoonshipBridge
import SwiftUI

/// Where a new workspace starts: a new branch from the project's default
/// one, a new branch from another, or the project's own folder.
enum StartPlace: Hashable {
    case main
    case from(String)
    case folder
}

/// What a person is writing in New workspace. It stays while the sheet is
/// closed, and after the project or the computer changed.
@MainActor @Observable
final class StartDraft {
    var words = ""
    var computer: UUID?
    var source: ProjectWorkspace?
    /// The row it was opened from, for "from its branch".
    var row: ProjectWorkspace?
    /// nil: not chosen yet; "": Terminal.
    var agent: String?
    /// nil: as last time; true: the agent as a chat.
    var chat: Bool?
    /// The model and effort chosen for a profile's start; nil: its own.
    var model: ModelSelection?
    /// nil: not chosen yet, where the project was last started, else a new
    /// branch from its default one.
    var place: StartPlace?
    var problem: String?
    /// The words typed before an issue's came in (0.29): given back once
    /// this start is made or left.
    var kept: String?
    /// An issue's pictures, fetched by the phone as the window fetches
    /// them (0.30): they go with the words, and with them when left.
    var files = [Attachment]()

    /// The field with words to start from, the earlier ones kept aside.
    func put(_ words: String, files: [Attachment] = []) {
        if kept == nil { kept = self.words }
        self.words = words
        self.files = files
    }

    /// Back to the words typed before, where some were kept aside.
    func giveBack() {
        files = []
        guard let kept else { return }
        words = kept
        self.kept = nil
    }
}

/// One start, as it was asked for.
struct StartOrder {
    let computer: UUID
    let source: ProjectWorkspace
    let row: ProjectWorkspace?
    let words: String
    let agent: String
    /// The agent as a chat, where the computer can.
    var chat = false
    /// The profile `agent` names (0.25), and what its start says of the
    /// model and effort: `--model M --effort E`, and what is cleared first.
    var profile: AgentProfile?
    var choice = [String]()
    /// What was chosen, to be put back where the start failed.
    var selection: ModelSelection?
    let place: StartPlace
    /// The computer takes a first message for an agent.
    let tasks: Bool
    /// Pictures that go with the words: an issue's.
    var files = [Attachment]()
    var task: Bool {
        tasks && !agent.isEmpty && (!words.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || !files.isEmpty)
    }
    /// A chat gets the pictures with its first message, once it is there,
    /// as its composer sends them (the window's `by_line`).
    var byLine: Bool { task && !files.isEmpty && program.hasPrefix("chat:") }
    /// What the computer is told to start: `chat:claude` for a chat.
    var program: String { profile.map { AgentStarts.program($0, chat: chat) } ?? Self.program(agent, chat: chat) }
    static func program(_ agent: String, chat: Bool) -> String {
        chat && !agent.isEmpty ? "chat:" + AgentName.chatName(agent) : agent
    }

    /// What it is called before the computer says so: the same rule names
    /// it there.
    var name: String {
        words.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "Workspace" : WorkspaceTitle.firstLine(words)
    }
}

/// A workspace on its way, standing in the list until the list has it.
@MainActor @Observable
final class Starting: Identifiable {
    let id = UUID()
    let order: StartOrder
    var failure: String?
    var made: TerminalID?
    init(_ order: StartOrder) { self.order = order }
}

/// The host's rule for a workspace named after its task (`names.rs`).
enum WorkspaceTitle {
    private static let leading: Set<String> = [
        "a", "an", "the", "of", "for", "to", "in", "on", "at", "by", "and", "or", "with", "from", "into", "so", "that",
        "is", "as", "if", "ve", "ile", "için", "bir", "bu",
    ]

    private static func width(_ cluster: Character) -> Int {
        cluster.unicodeScalars.contains {
            $0.properties.isEmojiPresentation || (0x1100...0x115F).contains($0.value)
                || (0x2E80...0xA4CF).contains($0.value) || (0xAC00...0xD7A3).contains($0.value)
                || (0xF900...0xFAFF).contains($0.value) || (0xFF00...0xFF60).contains($0.value)
        } ? 2 : 1
    }

    static func firstLine(_ task: String) -> String {
        let line =
            // By scalar: "\r\n" is one Character, which no set of single ones holds.
            task.split(whereSeparator: {
                $0.unicodeScalars.contains { [0x0A, 0x0D, 0x2028, 0x2029].contains($0.value) }
            })
            .first { !$0.trimmingCharacters(in: .whitespaces).isEmpty } ?? ""
        let text = String(
            line.unicodeScalars.filter {
                $0.properties.isWhitespace
                    || $0.properties.generalCategory != .control && !(0x202A...0x202E).contains($0.value)
                        && !(0x2066...0x2069).contains($0.value)
            }.map(Character.init))
        var title = ""
        var columns = 0
        words: for word in text.split(whereSeparator: \.isWhitespace) {
            let before = title.utf8.count
            if before > 0 {
                title += " "
                columns += 1
            }
            for cluster in word {
                columns += width(cluster)
                if columns > 36 || title.utf8.count + String(cluster).utf8.count > 58 {
                    if before > 0 { title = String(decoding: title.utf8.prefix(before), as: UTF8.self) }
                    // A name cut after "for the" reads as if it went on.
                    while let space = title.lastIndex(of: " "), title[..<space].contains(" "),
                        leading.contains(title[title.index(after: space)...].lowercased())
                    {
                        title = String(title[..<space])
                    }
                    break words
                }
                title.append(cluster)
            }
        }
        return title.contains(where: { $0.isLetter || $0.isNumber }) ? title : "Task"
    }

    /// The names to try for a workspace the computer doesn't name itself.
    static func names(_ words: String, used: Set<String>) -> [String] {
        let empty = words.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        let base = empty ? "Workspace" : firstLine(words)
        let first = empty ? 1 : 0
        return (first..<first + 200).lazy.map { n in
            switch n {
            case 0: base
            case 1 where first == 0: base + " 2"
            case let n where first == 0: base + " \(n + 1)"
            case let n: base + " \(n)"
            }
        }.filter { !used.contains($0.lowercased()) }.prefix(20).map { $0 }
    }
}

extension Fleet {
    /// Whether an agent that can be talked with starts as a chat on a computer:
    /// on a phone it does, until a person chose its Terminal here.
    func startsChats(on host: Computer) -> Bool {
        UserDefaults.standard.object(forKey: "workspace-chat-" + host.id.uuidString) as? Bool ?? true
    }

    /// The agent New workspace opens with: the one chosen in it, else what
    /// the project or the computer was last started with, else the agent
    /// this phone last opened a workspace with there.
    func startAgent(on host: Computer, in folder: String?) -> String {
        startDraft.agent ?? host.lastStarted(in: folder).profile ?? lastAgent(on: host)
    }

    /// The agent a computer's last new workspace was opened with ("": Terminal).
    func lastAgent(on host: Computer) -> String {
        UserDefaults.standard.string(forKey: "workspace-agent-" + host.id.uuidString)
            ?? UserDefaults.standard.string(forKey: "workspace-program-" + host.id.uuidString) ?? ""
    }

    /// Start it: the sheet is closed, the row stands in the list, and the
    /// app goes into the workspace if nothing else was done meanwhile.
    func begin(_ order: StartOrder) {
        guard let host = computers.first(where: { $0.id == order.computer }), let bridge = host.bridge,
            host.canInteract
        else {
            notice = WorkspaceIssue.offline.localizedDescription
            return
        }
        UserDefaults.standard.set(order.agent, forKey: "workspace-agent-" + host.id.uuidString)
        let start = Starting(order)
        host.projects.starts.append(start)
        start.failure = nil
        let before = (focused, current?.selected, compactColumn)
        Task {
            do {
                let made = try await make(order, on: host, bridge: bridge)
                guard host.bridge === bridge else { throw WorkspaceIssue.check }
                start.made = made.terminal
                host.projects.refresh(on: host)
                if let warning = made.warning, !warning.isEmpty { notice = warning }
                // Into it only if the person did nothing else since.
                if acceptsNavigation, panel == nil, (focused, current?.selected, compactColumn) == before {
                    show(host)
                    host.selectOpened(made.terminal)
                }
                if order.byLine {
                    let (words, files, terminal) = (order.words, order.files, made.terminal)
                    Task {
                        do {
                            try await ChatFirstMessage.send(words, files: files, to: terminal, over: bridge)
                        } catch {
                            let why = (error as? LocalizedError)?.errorDescription ?? error.localizedDescription
                            notice = String(localized: "The first message did not reach the chat: \(why)")
                        }
                    }
                }
                try? await Task.sleep(for: .seconds(2))
                host.projects.starts.removeAll { $0 === start }
            } catch {
                host.projects.refresh(on: host)
                start.failure = (error as? LocalizedError)?.errorDescription ?? error.localizedDescription
            }
        }
    }

    private func make(_ order: StartOrder, on host: Computer, bridge: Bridge) async throws -> StartedWorkspace {
        // The road of before 0.16 only for a computer known to be that old:
        // a catalog still on its way is waited for, a few seconds at most.
        if host.projects.awaited {
            host.projects.readIfAwaited(on: host)
            for _ in 0..<50 where host.projects.awaited { try await Task.sleep(for: .milliseconds(100)) }
        }
        let named = !host.projects.older
        let task = try await firstTask(order, on: host)
        var key: Data?
        var listing: WorkspaceProject?
        if order.place != .folder && order.source.isGit {
            let project = try await bridge.workspaces(in: order.source, named: named)
            listing = project
            let base: WorkspaceBase? =
                switch order.place {
                case .main: project.bases.first(where: \.main) ?? project.bases.first
                case .from(let branch):
                    project.bases.first { $0.name == branch && !$0.remote } ?? project.bases.first { $0.name == branch }
                case .folder: nil
                }
            guard let base else {
                if project.bases.isEmpty && named {
                    key = nil
                    return try await share(order, task: task, on: host, bridge: bridge)
                }
                throw BridgeFailure.remote(String(localized: "That branch is gone. Choose another one to start from."))
            }
            key = base.id
            if !named {
                // A computer of before 0.16 knows only its own form.
                let program = AgentSetup.Program(rawValue: order.agent)
                let result = try await bridge.newWorkspace(
                    order.words.isEmpty ? "Workspace" : order.name, in: project, from: base, agent: program)
                guard case .opened(let id) = result else { throw WorkspaceIssue.check }
                return try JSONDecoder().decode(
                    StartedWorkspace.self, from: Data(#"{"version":1,"terminal":\#(id)}"#.utf8))
            }
        }
        _ = listing
        guard let key else { return try await share(order, task: task, on: host, bridge: bridge) }
        return try await attempt(order, on: host) { name in
            try await bridge.start(
                from: order.source, name: name, base: key, latest: order.tasks, agent: order.program,
                task: task, choice: order.choice)
        }
    }

    private func share(_ order: StartOrder, task: String?, on host: Computer, bridge: Bridge) async throws
        -> StartedWorkspace
    {
        try await attempt(order, on: host) { name in
            try await bridge.start(
                from: order.source, name: name, base: nil, latest: false, agent: order.program,
                task: task, choice: order.choice)
        }
    }

    /// The first message as the computer is told it: the words, and for an
    /// agent in a Terminal the paths its pictures got there behind them, as
    /// a drop writes them. Nothing is made if one does not get there. A
    /// chat gets them with its first message, once it is there.
    private func firstTask(_ order: StartOrder, on host: Computer) async throws -> String? {
        guard order.task, !order.byLine else { return nil }
        guard !order.files.isEmpty else { return order.words }
        guard let session = host.fileSession, host.canInteract else { throw BridgeFailure.disconnected }
        var paths = [String]()
        for file in order.files {
            do {
                paths.append(try Shell.pathForPaste(try await session.upload(file.bytes, name: file.name)))
            } catch {
                let why = (error as? LocalizedError)?.errorDescription ?? error.localizedDescription
                throw BridgeFailure.remote(String(localized: "\(why) Press Start to send it again."))
            }
        }
        var words = order.words
        while words.last?.isWhitespace == true { words.removeLast() }
        return ((words.isEmpty ? [] : [words]) + paths).joined(separator: " ")
    }

    /// Only a name that is taken is tried again: nothing was made then.
    /// The computer names one after its first message, where no pictures'
    /// paths stand in it.
    private func attempt(
        _ order: StartOrder, on host: Computer, _ call: (String) async throws -> StartedWorkspace
    ) async throws -> StartedWorkspace {
        if order.task && order.files.isEmpty { return try await call("") }
        let used = Set(
            (host.projects.catalog?.workspaces ?? []).filter { $0.root == order.source.root }.map {
                $0.name.lowercased()
            })
        var last: Error = WorkspaceIssue.conflict
        for name in WorkspaceTitle.names(order.words, used: used) {
            do { return try await call(name) } catch WorkspaceIssue.conflict { last = WorkspaceIssue.conflict }
        }
        throw last
    }

    /// Back to the sheet with everything as it was, and why it failed.
    func reopen(_ start: Starting, on host: Computer) {
        host.projects.starts.removeAll { $0 === start }
        let draft = startDraft
        draft.computer = start.order.computer
        draft.source = start.order.source
        draft.row = start.order.row
        draft.words = start.order.words
        draft.agent = start.order.agent
        draft.model = start.order.selection
        draft.place = start.order.place
        draft.files = start.order.files
        draft.problem = start.failure
        panel = .newWorkspace(host.id, start.order.source)
    }
}

/// New workspace: what the agent should do, one chip for who does it and
/// with what, then the project and the branch.
struct NewWorkspaceSheet: View {
    let host: Computer
    let workspace: ProjectWorkspace?
    @Environment(Fleet.self) private var fleet
    @Environment(\.dismiss) private var dismiss
    @Environment(\.colorScheme) private var scheme
    @FocusState private var focused: Bool
    @State private var listing: WorkspaceProject?
    @State private var listed: Data?
    @State private var reading = false
    @State private var unborn = false
    @State private var choosingBranch = false
    @State private var picking = false
    /// What the card holds, measured: its height, and the height it stands at.
    @State private var height: CGFloat = 0
    @State private var detent: PresentationDetent = .large
    /// The form's own height, without the conversations over it, and where
    /// the keyboard's top stands on the screen: the band between them and
    /// the screen's top holds the project's last conversations.
    @State private var formHeight: CGFloat = 0
    @State private var keyboardTop: CGFloat?
    /// Where the card's content begins on the screen.
    @State private var contentTop: CGFloat?
    @State private var refusal: String?

    private var draft: StartDraft { fleet.startDraft }
    private var computer: Computer {
        fleet.computers.first { $0.id == draft.computer && $0.canInteract } ?? host
    }
    private var source: ProjectWorkspace? { draft.source ?? workspace ?? computer.projects.start() }
    private var tasks: Bool { computer.projects.catalog?.workspaceTasks == true }
    private var chat: Bool { computer.canChat(program) && (draft.chat ?? fleet.startsChats(on: computer)) }

    /// The agent chosen: a profile's id where the computer has profiles.
    private var agent: String {
        let chosen = fleet.startAgent(on: computer, in: source?.root)
        if let profiles = computer.agentProfiles { return profiles.contains { $0.id == chosen } ? chosen : "" }
        return chosen.isEmpty || computer.installedAgents.contains(chosen) ? chosen : ""
    }
    private var profile: AgentProfile? { computer.agentProfiles?.first { $0.id == agent } }
    /// The agent's program: claude, codex…
    private var program: String { profile?.agent ?? agent }
    private var agentTitle: String { profile?.title ?? AgentName.title(agent) }
    /// The model and effort a profile starts with here: its own, until
    /// one is chosen.
    private var choice: ModelSelection {
        draft.model ?? profile.map { AgentStarts.own($0, models: true) } ?? ModelSelection()
    }
    /// Where it starts: as chosen here, else where the project's last new
    /// workspace did, else a new branch from the default one.
    private var place: StartPlace { draft.place ?? computer.lastStarted(in: source?.root).place ?? .main }
    private var git: Bool { source?.isGit == true && !unborn }
    private var defaultBranch: String? {
        listing?.bases.first(where: \.main).map { name in
            name.name.hasPrefix("origin/") ? String(name.name.dropFirst(7)) : name.name
        }
    }

    /// The last conversations of the project it starts in, newest first,
    /// as many as the band above the card holds while the keyboard is up.
    private var resumable: [Conversation] {
        guard focused, computer.resumes, let root = source?.root, let top = keyboardTop, formHeight > 0 else { return [] }
        let folders = Set(computer.projects.catalog?.workspaces.filter { $0.root == root }.map(\.folder) ?? []).union([root])
        let found = (computer.conversations.rows ?? []).filter { talk in
            folders.contains { talk.folder == $0 || talk.folder.hasPrefix($0.hasSuffix("/") ? $0 : $0 + "/") }
        }
        .sorted { $0.used > $1.used }
        // What stands between the card's top and the keyboard, less the
        // form, the card's margins, the heading and the line under the
        // band: rows of 50 points each.
        let band = top - (contentTop ?? 70) - 16 - formHeight - 12 - 28 - 13
        return Array(found.prefix(max(0, min(3, Int(band / 50)))))
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            let resumable = resumable
            if !resumable.isEmpty {
                ResumeBand(host: computer, talks: resumable) { talk in
                    fleet.resume(talk, on: computer) { refusal = $0 }
                }
            }
            form
        }
        .padding(.horizontal, 18).padding(.top, 16).padding(.bottom, 12)
        .onGeometryChange(for: CGFloat.self) { $0.frame(in: .global).minY } action: { contentTop = $0 }
        // As tall as what it holds, its words growing it line by line; the
        // card in the middle of a wide screen likewise.
        .fixedSize(horizontal: false, vertical: true)
        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: {
            let fitted = ceil($0)
            guard abs(fitted - height) >= 1 else { return }
            // Kept where the person pulled it; else it follows its words.
            let following = detent != .large || height == 0
            height = fitted
            if following { detent = .height(fitted + 16) }
        }
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillChangeFrameNotification)) { note in
            guard let end = note.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? CGRect else { return }
            let screen = (note.object as? UIScreen)?.bounds.height ?? end.maxY
            keyboardTop = end.minY < screen - 1 ? end.minY : nil
        }
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillHideNotification)) { _ in
            keyboardTop = nil
        }
        .task(id: computer.resumes && focused) {
            if computer.resumes, focused, computer.conversations.rows == nil { computer.conversations.read(on: computer) }
        }
        // Left without a start: the words typed before an issue's come back.
        .onDisappear { draft.giveBack() }
        .alert(
            "Resume a conversation", isPresented: Binding(get: { refusal != nil }, set: { if !$0 { refusal = nil } })
        ) {
            Button("OK") {}
        } message: {
            Text(verbatim: refusal ?? "")
        }
        .frame(maxHeight: .infinity, alignment: .top)
        .frame(idealHeight: height > 0 ? height + 16 : nil)
        .tint(.primary)
        .presentationDetents(height > 0 ? [.height(height + 16), .large] : [.large], selection: $detent)
        .presentationSizing(.form.fitted(horizontal: false, vertical: true))
        .presentationDragIndicator(.visible)
        .toolbar(.hidden, for: .navigationBar)
        .onAppear {
            if draft.computer != host.id || draft.source == nil
                || workspace != nil && draft.source?.id != workspace?.id
            {
                let moved = draft.source != nil
                draft.computer = host.id
                draft.source = workspace ?? host.projects.start()
                draft.row = workspace.flatMap { $0.folder.utf8.elementsEqual($0.root.utf8) ? nil : $0 }
                if moved { draft.place = nil }
            }
            focused = true
        }
        .task(id: BranchReading(source: source?.id.key, awaited: computer.projects.awaited)) { await readBranches() }
        .task(id: computer.projects.awaited) {
            computer.projects.readIfAwaited(on: computer)
        }
        .task(id: program) {
            guard computer.agentProfiles != nil else { return }
            async let plans: Void = computer.readPlans()
            if !program.isEmpty { await computer.readModels(program) }
            await plans
        }
        .sheet(isPresented: $picking, onDismiss: { focused = true }) {
            StartPicker(
                computer: computer,
                agent: Binding(get: { fleet.startAgent(on: computer, in: draft.source?.root) }, set: { draft.agent = $0 }),
                model: Binding(get: { draft.model }, set: { draft.model = $0 }))
        }
        .sheet(isPresented: $choosingBranch) {
            NavigationStack {
                BranchPicker(bases: listing?.bases ?? []) { name in
                    draft.place = .from(name)
                    choosingBranch = false
                }
            }
        }
    }


    private var form: some View {
        VStack(alignment: .leading, spacing: 0) {
            // Its name and Cancel (0.31), as every sheet of the app.
            HStack {
                Text("New Workspace").font(.headline).accessibilityAddTraits(.isHeader)
                Spacer()
                Button("Cancel") { fleet.panel = nil }.accessibilityIdentifier("new-workspace-cancel")
            }
            .padding(.horizontal, 4).padding(.bottom, 4)
            TextField(
                agent.isEmpty || !tasks
                    ? "Name" : "What should \(agentTitle) do?",
                text: Binding(get: { draft.words }, set: { draft.words = $0 }), axis: .vertical
            )
            .font(.title3).lineLimit(1...8).focused($focused)
            .padding(.horizontal, 4).padding(.top, 6).padding(.bottom, 16)
            .accessibilityIdentifier("new-workspace-task")
            if !draft.files.isEmpty { files }
            if let says = filesStay {
                Text(verbatim: says).font(.footnote).foregroundStyle(Ink.failed).padding(.bottom, 10)
                    .fixedSize(horizontal: false, vertical: true)
            } else if !tasks, computer.projects.catalog != nil {
                Text("Update Moonship on \(fleet.computerName(computer)) to start its agents with a task.")
                    .font(.footnote).foregroundStyle(Ink.secondary).padding(.bottom, 10)
            }
            if let problem = draft.problem {
                Text(verbatim: problem).font(.footnote).foregroundStyle(Ink.failed).padding(.bottom, 10)
                    .fixedSize(horizontal: false, vertical: true)
            }
            ChipFlow(spacing: 8) {
                // Who and with what first; on a computer of before profiles
                // as it was.
                if computer.agentProfiles != nil { agentChip }
                projectChip
                if computer.agentProfiles == nil { agentChip }
                branchChip
            }
            // Chat or Terminal, where the computer can talk with this agent; remembered.
            if computer.canChat(program) {
                Picker("Form", selection: Binding(get: { chat }, set: { draft.chat = $0 })) {
                    Text("Chat").tag(true)
                    Text("Terminal").tag(false)
                }
                .pickerStyle(.segmented).padding(.top, 12)
                .accessibilityIdentifier("new-workspace-form")
            }
            // Until the computer's catalog has come, the button says it waits.
            let waits = computer.projects.awaited
            Button(action: start) {
                HStack(spacing: 8) {
                    if waits { ProgressView().tint(Ink.buttonLabel) }
                    Text(waits ? "Waiting for the Computer…" : "Start")
                }
                .font(.headline).frame(maxWidth: .infinity, minHeight: 50)
                .foregroundStyle(Ink.buttonLabel).background(Ink.button, in: .rect(cornerRadius: 17))
            }
            .buttonStyle(.plain).padding(.top, 14)
            .disabled(source == nil || !computer.canInteract || waits || filesStay != nil)
            .keyboardShortcut(.return, modifiers: .command)
            .accessibilityIdentifier("start-workspace")
        }
        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { formHeight = ceil($0) }
    }

    /// The pictures that go with the words, each to be taken off.
    private var files: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) {
                ForEach(draft.files) { file in
                    HStack(spacing: 6) {
                        Image(systemName: "photo").font(.footnote)
                        Text(verbatim: file.name).font(.footnote).lineLimit(1)
                        Button("Remove", systemImage: "xmark") { draft.files.removeAll { $0.id == file.id } }
                            .labelStyle(.iconOnly).font(.caption2)
                    }
                    .padding(.horizontal, 10).frame(minHeight: 30)
                    .background(Ink.chip, in: .capsule)
                }
            }
        }
        .padding(.bottom, 12)
    }

    /// Why the pictures cannot go, as the window says it: an agent takes
    /// them, with its first message.
    private var filesStay: String? {
        guard !draft.files.isEmpty else { return nil }
        if agent.isEmpty { return String(localized: "Choose an agent for the files to go to.") }
        if !tasks { return String(localized: "Update Moonship on \(fleet.computerName(computer)) to start its agents with files.") }
        return nil
    }

    private func readBranches() async {
        listing = nil
        unborn = false
        // Read once the computer's catalog says which road it takes.
        guard let source, source.isGit, let bridge = computer.bridge, !computer.projects.awaited else { return }
        reading = true
        defer { reading = false }
        do {
            let project = try await bridge.workspaces(in: source, named: !computer.projects.older)
            guard self.source?.id == source.id else { return }
            listing = project
            unborn = project.bases.isEmpty
        } catch WorkspaceIssue.noHistory {
            unborn = true
        } catch {}
    }

    private func start() {
        guard let source, computer.canInteract else { return }
        var order = StartOrder(
            computer: computer.id, source: source, row: draft.row, words: draft.words, agent: agent,
            place: git ? place : .folder, tasks: tasks)
        order.files = draft.files
        if computer.canChat(program) {
            order.chat = chat
            if let chosen = draft.chat {
                UserDefaults.standard.set(chosen, forKey: "workspace-chat-" + computer.id.uuidString)
            }
        }
        // Through the profile: the model and effort only where they were
        // changed here, as the options of "+" say them.
        if let profile {
            order.profile = profile
            order.choice = AgentStarts.choice(
                profile, chosen: choice, models: computer.modelLists[program].map { !$0.isEmpty } ?? true)
            order.selection = draft.model
        }
        draft.words = ""
        draft.giveBack()
        draft.problem = nil
        draft.model = nil
        // Where the computer notes its starts, the next one opens with what
        // was last started, here or anywhere else.
        if computer.projects.catalog?.lastStart != nil {
            draft.agent = nil
            draft.place = nil
        }
        fleet.panel = nil
        fleet.begin(order)
    }

    // MARK: Chips

    private var projectChip: some View {
        Menu {
            ForEach(fleet.workspaceComputers) { other in
                Section(fleet.workspaceComputers.count > 1 ? fleet.computerName(other) : "") {
                    ForEach(other.projects.groups) { group in
                        if let primary = group.primary {
                            Button {
                                draft.computer = other.id
                                draft.source = primary
                                draft.row = nil
                                draft.place = nil
                            } label: {
                                // Each project with its tile, as the list shows it.
                                let tile = other.projects.tile(root: primary.root)
                                Label {
                                    Text(verbatim: other.projects.projectName(group))
                                } icon: {
                                    Image(
                                        uiImage: ProjectHue.picture(
                                            letters: tile?.letters ?? Computer.letters(group.name), hue: tile?.hue ?? 0,
                                            dark: scheme == .dark))
                                }
                            }
                        }
                    }
                }
            }
            Divider()
            Button("Open folder…", systemImage: "folder.badge.plus") { fleet.panel = .addProject(computer.id) }
        } label: {
            Chip {
                let name = source.map { computer.projects.projectName(for: $0) } ?? String(localized: "Project")
                let tile = source.flatMap { computer.projects.tile(root: $0.root) }
                ProjectTile(letters: tile?.letters ?? Computer.letters(name), hue: tile?.hue ?? 0, edge: 20)
                Text(verbatim: fleet.workspaceComputers.count > 1 ? name + " · " + fleet.computerName(computer) : name)
            }
        }
        .accessibilityIdentifier("new-workspace-project")
    }

    /// Who does it: on a computer with profiles one chip that opens the
    /// picker, with the profile's tile, model, effort and name and what its
    /// plan has left; on one of before, the menu of its agents as it was.
    @ViewBuilder private var agentChip: some View {
        if computer.agentProfiles != nil {
            Button {
                // The keyboard goes down under the picker, so that what the
                // profile chosen starts with and its plan are in sight; it
                // comes back to the words when the picker is done.
                focused = false
                picking = true
            } label: {
                Chip {
                    StartChipLabel(
                        words: StartChip.words(profile: profile, agent: agent, chosen: choice, models: computer.modelLists[program]),
                        agent: agent.isEmpty ? nil : program,
                        left: profile.map { computer.planLeft($0) } ?? .nothing)
                }
            }
            .buttonStyle(.plain)
            .accessibilityLabel(Text(verbatim: agent.isEmpty ? String(localized: "Terminal") : agentTitle))
            .accessibilityValue(Text(verbatim: StartChip.spoken(
                StartChip.words(profile: profile, agent: agent, chosen: choice, models: computer.modelLists[program]),
                left: profile.flatMap { PlanWords.row(computer.plans[$0.id])?.words })))
            .accessibilityIdentifier("new-workspace-agent")
        } else {
            Menu {
                ForEach(computer.installedAgents, id: \.self) { name in
                    Button(AgentName.title(name), systemImage: "sparkle") { draft.agent = name }
                }
                Button("Terminal", systemImage: "apple.terminal") { draft.agent = "" }
            } label: {
                Chip {
                    Image(systemName: agent.isEmpty ? "apple.terminal" : "sparkle").foregroundStyle(Ink.secondary)
                    Text(agent.isEmpty ? String(localized: "Terminal") : agentTitle)
                }
            }
            .accessibilityIdentifier("new-workspace-agent")
        }
    }

    @ViewBuilder private var branchChip: some View {
        if !git {
            Chip(menu: false) {
                Image(systemName: "folder").foregroundStyle(Ink.secondary)
                Text("In the project folder")
            }
            .accessibilityIdentifier("new-workspace-branch")
        } else {
            let main = defaultBranch ?? "main"
            Menu {
                Picker("Start", selection: Binding(get: { place }, set: { draft.place = $0 })) {
                    Text("New branch from \(main)").tag(StartPlace.main)
                    if let row = draft.row, !row.branch.isEmpty, row.branch != main {
                        Text("New branch from \(row.branch)").tag(StartPlace.from(row.branch))
                    }
                    if case .from(let branch) = place, branch != draft.row?.branch {
                        Text("New branch from \(branch)").tag(StartPlace.from(branch))
                    }
                }
                Button("Other branch…") { choosingBranch = true }.disabled(listing == nil)
                Divider()
                Button("Work in the project folder") { draft.place = .folder }
                    .disabled(computer.projects.catalog?.named != true)
            } label: {
                Chip {
                    Image(systemName: place == .folder ? "folder" : "arrow.triangle.branch")
                        .foregroundStyle(Ink.secondary)
                    switch place {
                    case .main: Text("New branch from \(main)")
                    case .from(let branch): Text("New branch from \(branch)")
                    case .folder: Text("In the project folder")
                    }
                }
            }
            .accessibilityIdentifier("new-workspace-branch")
        }
    }
}

/// A rounded choice under the field, with a small caret when it opens a menu.
private struct Chip<Content: View>: View {
    var menu = true
    @ViewBuilder let content: Content

    var body: some View {
        HStack(spacing: 7) {
            content
            if menu {
                Image(systemName: "chevron.down").font(.system(size: 10, weight: .semibold)).foregroundStyle(
                    Ink.tertiary)
            }
        }
        .font(.subheadline).foregroundStyle(.primary).lineLimit(1)
        .padding(.horizontal, 13).frame(minHeight: 38)
        .background(Ink.chip, in: .rect(cornerRadius: 13))
        .contentShape(.rect)
    }
}

/// Chips go on as long as there is room, then on the next line.
struct ChipFlow: Layout {
    var spacing: CGFloat = 8

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.width ?? .infinity
        var x: CGFloat = 0
        var y: CGFloat = 0
        var line: CGFloat = 0
        var widest: CGFloat = 0
        for view in subviews {
            let size = view.sizeThatFits(.init(width: width, height: nil))
            if x > 0 && x + size.width > width {
                y += line + spacing
                x = 0
                line = 0
            }
            widest = max(widest, x + size.width)
            x += size.width + spacing
            line = max(line, size.height)
        }
        return CGSize(width: min(widest, width), height: y + line)
    }

    /// In the lines it was measured in, by the same sums: against the width
    /// it was given, what just fits can come out a hair too wide, and its
    /// last piece would stand over what follows.
    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let width = proposal.width ?? .infinity
        var x: CGFloat = 0
        var y: CGFloat = 0
        var line: CGFloat = 0
        for view in subviews {
            let size = view.sizeThatFits(.init(width: width, height: nil))
            if x > 0 && x + size.width > width {
                y += line + spacing
                x = 0
                line = 0
            }
            view.place(at: CGPoint(x: bounds.minX + x, y: bounds.minY + y), proposal: .init(size))
            x += size.width + spacing
            line = max(line, size.height)
        }
    }
}

/// Other branch…: every branch of the project, local and remote, to search.
private struct BranchPicker: View {
    let bases: [WorkspaceBase]
    let choose: (String) -> Void
    @State private var query = ""
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let search = CommandSearch(query)
        List(bases.filter { search.isEmpty || search.score($0.name) != nil }) { base in
            Button {
                choose(base.name)
            } label: {
                HStack {
                    Image(systemName: base.remote ? "cloud" : "arrow.triangle.branch").foregroundStyle(Ink.secondary)
                    Text(verbatim: base.name).lineLimit(1).truncationMode(.middle)
                    Spacer()
                    Text(verbatim: base.short).font(.caption.monospaced()).foregroundStyle(Ink.tertiary)
                }
            }
            .foregroundStyle(.primary)
        }
        .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always))
        .navigationTitle("Other branch").navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) { Button("Cancel", systemImage: "xmark") { dismiss() } }
        }
    }
}

/// The project's last conversations over the New Workspace card while the
/// keyboard is up: one press goes on with one, as Resume a Conversation
/// does, where the band would stand empty.
private struct ResumeBand: View {
    let host: Computer
    let talks: [Conversation]
    let resume: (Conversation) -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Text("Or go on with a recent conversation").font(.footnote.weight(.semibold)).foregroundStyle(Ink.secondary)
                .frame(height: 28, alignment: .bottom).padding(.horizontal, 4)
            ForEach(talks, id: \.key) { talk in
                Button {
                    resume(talk)
                } label: {
                    HStack(spacing: 10) {
                        ListMark(program: talk.agent == "antigravity" ? "agy" : talk.agent, size: 18)
                            .foregroundStyle(Ink.secondary).frame(width: 22)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(verbatim: talk.title).font(.subheadline.weight(.medium)).lineLimit(1)
                            Text(verbatim: AgentName.title(talk.agent) + " · " + ConversationAge.words(used: talk.used))
                                .font(.caption).foregroundStyle(Ink.secondary).lineLimit(1)
                        }
                        Spacer(minLength: 0)
                        Image(systemName: "arrow.uturn.forward").font(.footnote).foregroundStyle(Ink.tertiary)
                    }
                    .frame(minHeight: 50).padding(.horizontal, 4).contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityHint(Text("Goes on with this conversation"))
                .accessibilityIdentifier("new-workspace-resume")
            }
            Divider().padding(.top, 4).padding(.bottom, 8)
        }
    }
}

/// What the branches are read anew for: another project, or the catalog
/// that came.
private struct BranchReading: Equatable {
    let source: Data?
    let awaited: Bool
}
