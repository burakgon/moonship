import MoonshipBridge
import SwiftUI

/// What a workspace's row says about its agents, the one that asks most of
/// the person first. The same order as the desktop's.
enum WorkspaceState: Int, Comparable {
    case quiet, done, working, waiting, failed
    static func < (a: Self, b: Self) -> Bool { a.rawValue < b.rawValue }
}

/// One row of the list: a workspace as the computer sends it, with what its
/// agents do now. Built from the desktop's rules (`sidebar/list.rs`).
struct WorkspaceEntry: Identifiable {
    struct Helper: Identifiable {
        let id: TerminalID
        let name, line: String
        let state: WorkspaceState
    }
    let row: Projects.Row
    var id: Data { start.map { Data($0.id.uuidString.utf8) } ?? row.id }
    let letters: String
    let hue: Int
    let name, aside, line: String
    let state: WorkspaceState
    /// No tab is open: the workspace is saved on the computer.
    let closed: Bool
    let pinned: Bool
    let helpers: [Helper]
    /// One on its way, or one that failed to start.
    var start: Starting? = nil
}

extension Computer {
    private static let shells: Set<String> = [
        "sh", "bash", "zsh", "fish", "dash", "ksh", "mksh", "tcsh", "csh", "nu", "elvish", "xonsh", "pwsh",
    ]

    func state(of id: TerminalID) -> WorkspaceState {
        guard let facts = facts[id], facts.exitStatus == nil, !facts.status.isEmpty || facts.questions > 0 else {
            return .quiet
        }
        switch facts.attentionStatus {
        case "working": return .working
        case "blocked": return .waiting
        case "error": return .failed
        case "done" where layout.unseen.contains(id): return .done
        default: return .quiet
        }
    }

    /// The home folder of the account as `~`, where it can be told.
    func abbreviate(_ path: String) -> String {
        let user = profile.endpoint.user
        for home in ["/Users/" + user, "/home/" + user, user == "root" ? "/root" : nil].compactMap({ $0 })
        where path == home || path.hasPrefix(home + "/") {
            return "~" + path.dropFirst(home.count)
        }
        return path
    }

    /// One line of what a Terminal's program or agent says. `words`: the
    /// engine's, for a chat's line, which the engine writes.
    func says(_ id: TerminalID, words: ChatWords = .shared) -> String {
        guard let facts = facts[id] else { return "" }
        let folder = abbreviate(facts.folder)
        let agent = !facts.status.isEmpty || facts.questions > 0
        if !agent && !facts.conversation {
            let shell = facts.name.isEmpty && (facts.title.isEmpty || facts.title == facts.program)
            return shell && Self.shells.contains(facts.program) ? folder : facts.displayName
        }
        if facts.exitStatus != nil { return String(localized: "Ended") }
        let said =
            switch (facts.attentionKind, facts.questions) {
            case ("question", 1): String(localized: "There’s a question for you")
            case ("question", 2...): String(localized: "There are questions for you")
            // The computer's words for an agent that asks to trust its folder.
            case _ where facts.message == "Asks whether you trust this folder":
                String(localized: "Asks whether you trust this folder")
            default: facts.message
            }
        let message =
            said.split(whereSeparator: \.isNewline).lazy
            .map { $0.trimmingCharacters(in: .whitespaces) }.first { !$0.isEmpty } ?? ""
        if !message.isEmpty {
            // A chat's line is the engine's ("Run cargo bench?", "Asking a sub-agent: …"): in the
            // phone's language. A Terminal's is its agent's own, which no table knows.
            let local = layout.chats[id] != nil ? words.local(message) : message
            guard local == message else { return local }
            // What an agent asks is a sentence, however it writes it.
            guard state(of: id) == .waiting, let first = message.first else { return message }
            return first.uppercased() + message.dropFirst()
        }
        switch (facts.attentionStatus, facts.attentionKind) {
        // A bell says no more than that.
        case ("blocked", _) where facts.inferred: return String(localized: "Wants your attention")
        case ("blocked", "auth"): return String(localized: "Sign in to continue")
        case ("blocked", "permission"): return String(localized: "Needs your approval")
        case ("blocked", _): return String(localized: "Needs your answer")
        case ("error", _): return String(localized: "Stopped with an error")
        default: return facts.displayName.isEmpty ? folder : facts.displayName
        }
    }

    /// The first letters of a project's name: of its first two words, or the
    /// first two of its only one.
    static func letters(_ name: String) -> String {
        let last = name.split(separator: "/").last.map(String.init) ?? name
        let words = last.split { !$0.isLetter && !$0.isNumber }
        guard let first = words.first else { return "·" }
        if words.count > 1, let second = words[1].first {
            return String(first.first!).uppercased() + String(second).uppercased()
        }
        let one = first.first!
        // A wide character fills the tile alone.
        if one.unicodeScalars.contains(where: {
            $0.properties.isEmojiPresentation || $0.value >= 0x1100 && $0.value < 0xD7A4
                || $0.value >= 0x2E80 && $0.value < 0xFFEF
        }) {
            return String(one)
        }
        return String(one).uppercased() + first.dropFirst().prefix(1)
    }

    /// A colour for each project that stays with its name, the next free one
    /// where two would look the same.
    static func hues(_ projects: [(root: String, name: String)]) -> [String: Int] {
        var taken = [Int]()
        var found = [String: Int]()
        for (root, name) in projects where found[root] == nil {
            let hash = name.utf8.reduce(UInt32(2_166_136_261)) { ($0 ^ UInt32($1)) &* 16_777_619 }
            let first = Int(hash >> 8) % ProjectHue.count
            let uses = { (hue: Int) in taken.filter { $0 == hue }.count }
            let hue =
                (0..<ProjectHue.count).map { (first + $0) % ProjectHue.count }.min { uses($0) < uses($1) } ?? first
            taken.append(hue)
            found[root] = hue
        }
        return found
    }

    /// This computer's rows, in the order of its projects, with those that
    /// hold a pinned Terminal first.
    var entries: [WorkspaceEntry] {
        var rows: [Projects.Row]
        if profile.mode != .moonship {
            rows = [Projects.Row(workspace: nil, folder: profile.name, terminals: layout.ordered)]
        } else {
            rows = projects.rows
            if !projects.ungrouped.isEmpty && (projects.failure != nil || projects.catalog != nil) {
                rows.append(Projects.Row(workspace: nil, folder: profile.name, terminals: projects.ungrouped))
            }
        }
        rows = Self.grouped(rows, ordered: layout.ordered, pins: layout.pins)
        let root = { (row: Projects.Row) in row.workspace?.root ?? row.folder }
        let hues = Self.hues(rows.map { (root($0), $0.project) })
        var entries = rows.map { row in
            let e = entry(row)
            return WorkspaceEntry(
                row: row, letters: e.letters, hue: hues[root(row)] ?? 0, name: e.name, aside: e.aside, line: e.line,
                state: e.state, closed: e.closed, pinned: e.pinned, helpers: e.helpers)
        }
        // One on its way stands where it will be: last of its project.
        for start in projects.starts {
            let source = start.order.source
            let row = Projects.Row(workspace: nil, folder: source.root, terminals: [])
            let entry = WorkspaceEntry(
                row: row, letters: Self.letters(source.project), hue: hues[source.root] ?? 0,
                name: ReviewSource.visible(start.order.name), aside: projects.projectName(for: source),
                line: start.failure ?? String(localized: "Starting…"),
                state: start.failure == nil ? .working : .failed, closed: false, pinned: false, helpers: [],
                start: start)
            let last = entries.lastIndex { root($0.row) == source.root }
            entries.insert(entry, at: last.map { $0 + 1 } ?? entries.count)
        }
        return entries
    }

    /// The rows of one project stand together, where it first appears, in
    /// the computer's order; those holding a pinned Terminal come first, in
    /// the order of their pins.
    static func grouped(_ rows: [Projects.Row], ordered: [TerminalID], pins: Set<TerminalID>) -> [Projects.Row] {
        let root = { (row: Projects.Row) in row.workspace?.root ?? row.folder }
        var roots = [String]()
        var byRoot = [String: [Projects.Row]]()
        for row in rows {
            if byRoot[root(row)] == nil { roots.append(root(row)) }
            byRoot[root(row), default: []].append(row)
        }
        let together = roots.flatMap { byRoot[$0] ?? [] }
        let order = Dictionary(ordered.enumerated().map { ($1, $0) }, uniquingKeysWith: { a, _ in a })
        let pin = { (row: Projects.Row) in row.terminals.filter(pins.contains).compactMap { order[$0] }.min() ?? Int.max
        }
        return together.enumerated().sorted { (pin($0.element), $0.offset) < (pin($1.element), $1.offset) }
            .map(\.element)
    }

    private func entry(_ row: Projects.Row) -> WorkspaceEntry {
        let open = row.terminals.filter { terminals[$0] != nil || facts[$0] != nil }
        let helpers = open.filter { layout.parents[$0] != nil }
        let main = open.filter { layout.parents[$0] == nil }
        let last = projects.preferred(in: row).flatMap { main.contains($0) ? $0 : nil } ?? main.first
        let speaks = main.max { (state(of: $0), $0 == last ? 1 : 0) < (state(of: $1), $1 == last ? 1 : 0) }
        var status = speaks.map { state(of: $0) } ?? .quiet
        let shown = helpers.filter { id in
            state(of: id) != .quiet || selected == id || facts[id]?.status.isEmpty == true
        }
        // A helper that asks speaks for its workspace too.
        status = max(status, shown.map { self.state(of: $0) }.max() ?? .quiet)
        let item = row.workspace
        let isMain = item.map { $0.folder.utf8.elementsEqual($0.root.utf8) } ?? true
        let name: String
        let aside: String
        if profile.mode != .moonship {
            name = profile.mode.rawValue
            aside = profile.mode.multiplexer != nil ? profile.defaultSession : ""
        } else if let item {
            let named = !item.name.isEmpty && item.name != item.branch && item.name != item.project
            name = isMain && !named ? projects.projectName(row) : item.name
            aside = isMain && !named ? item.branch : projects.projectName(row)
        } else {
            name = row.name
            aside = ""
        }
        let speaker = status == .quiet ? last : speaks
        let line = speaker.map { says($0) }.flatMap { $0.isEmpty ? nil : $0 } ?? abbreviate(row.folder)
        return WorkspaceEntry(
            row: row, letters: Self.letters(row.project), hue: 0, name: ReviewSource.visible(name),
            aside: ReviewSource.visible(aside), line: ReviewSource.visible(line), state: status, closed: main.isEmpty,
            pinned: row.terminals.contains { layout.pins.contains($0) },
            helpers: shown.map { id in
                let facts = facts[id]
                let title = facts.map { $0.app.isEmpty ? $0.displayName : AgentName.title($0.app) } ?? "#\(id)"
                let line = says(id)
                return .init(
                    id: id, name: ReviewSource.visible(title),
                    line: line == title ? "" : ReviewSource.visible(line), state: state(of: id))
            })
    }
}

/// A project's colour, for the letters of its name and the tile under them.
/// The desktop's eight (`theme.rs`), so a project looks the same on both.
enum ProjectHue {
    static let count = 8
    private static let values: [(dark: UInt32, light: UInt32, base: UInt32)] = [
        (0x91b2ff, 0x2452d6, 0x4f7dff), (0xffb86b, 0x9d5600, 0xff9f0a), (0xd7a6ff, 0x764bb8, 0xbf5af2),
        (0x8fe0ff, 0x0b6f96, 0x4cbef0), (0xff9d95, 0xb4342b, 0xff453a), (0x8be3a4, 0x1c7539, 0x30d158),
        (0xff9ccf, 0xb22e6b, 0xff5fa8), (0xeed472, 0x785f00, 0xffcc00),
    ]
    static func ink(_ hue: Int, dark: Bool) -> Color {
        let value = values[hue % count]
        return Color(rgb: dark ? value.dark : value.light)
    }
    static func fill(_ hue: Int, dark: Bool) -> Color {
        Color(rgb: values[hue % count].base).opacity(dark ? 0x2b / 255.0 : 0x22 / 255.0)
    }
}

struct ProjectTile: View {
    let letters: String
    let hue: Int
    var closed = false
    var edge: CGFloat = 38
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        let dark = scheme == .dark
        Text(verbatim: letters)
            .font(.system(size: edge * 0.4, weight: .semibold)).minimumScaleFactor(0.6).lineLimit(1)
            .foregroundStyle(closed ? Ink.secondary : ProjectHue.ink(hue, dark: dark))
            .frame(width: edge, height: edge)
            .background(closed ? Ink.hover : ProjectHue.fill(hue, dark: dark), in: .rect(cornerRadius: edge * 0.29))
            .accessibilityHidden(true)
    }
}

/// The one status icon at the end of a row: a turning ring, a question, a
/// check, or a failure.
struct WorkspaceSignal: View {
    let state: WorkspaceState
    var size: CGFloat = 20
    @Environment(\.accessibilityReduceMotion) private var still

    var body: some View {
        switch state {
        case .working:
            ZStack {
                Circle().stroke(Ink.rule, lineWidth: size * 0.085)
                TimelineView(.animation(paused: still)) { time in
                    let turn = time.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 1.1) / 1.1
                    Circle().trim(from: 0, to: 0.25)
                        .stroke(Ink.working, style: .init(lineWidth: size * 0.085, lineCap: .round))
                        .rotationEffect(.degrees(still ? -90 : turn * 360 - 90))
                }
            }
            .frame(width: size * 0.7, height: size * 0.7).frame(width: size, height: size)
            .accessibilityLabel("Working")
        case .waiting:
            Image(systemName: "questionmark.circle.fill").symbolRenderingMode(.palette)
                .foregroundStyle(.black, Ink.waiting).font(.system(size: size * 0.9))
                .frame(width: size, height: size).accessibilityLabel("Waiting for you")
        case .done:
            Image(systemName: "checkmark.circle").foregroundStyle(Ink.done).font(.system(size: size * 0.9))
                .frame(width: size, height: size).accessibilityLabel("Done")
        case .failed:
            Image(systemName: "exclamationmark.circle").foregroundStyle(Ink.failed).font(.system(size: size * 0.9))
                .frame(width: size, height: size).accessibilityLabel("Failed")
        case .quiet: EmptyView()
        }
    }
}

struct WorkspaceList: View {
    var narrow = false
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var type
    @State private var query = ""
    @FocusState private var searching: Bool
    @State private var renaming: (Computer, ProjectWorkspace)?
    @State private var title = ""

    var body: some View {
        let search = CommandSearch(query)
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                ForEach(fleet.computers) { host in
                    let name = fleet.computerName(host)
                    let entries = host.entries.filter { search.isEmpty || matches($0, on: host, name, search) }
                    let talks = conversations(on: host, search)
                    if !entries.isEmpty || !talks.isEmpty || search.isEmpty || search.score(name) != nil {
                        heading(host, name: name)
                        ForEach(entries) { entry in
                            row(entry, on: host)
                            ForEach(entry.helpers) { helper(entry, $0, on: host) }
                        }
                        if host.online, host.profile.mode == .moonship, host.entries.isEmpty, search.isEmpty {
                            Button("Open folder…", systemImage: "folder.badge.plus") {
                                fleet.panel = .addProject(host.id)
                            }
                            .font(.subheadline).padding(.horizontal, narrow ? 12 : 20).frame(minHeight: 44)
                            // Whoever closed everything yesterday starts here.
                            if host.resumes {
                                Button("Resume a conversation…", systemImage: "clock.arrow.circlepath") {
                                    fleet.panel = .resume(host.id)
                                }
                                .font(.subheadline).padding(.horizontal, narrow ? 12 : 20).frame(minHeight: 44)
                            }
                        }
                        if !talks.isEmpty {
                            Text("Conversations").font(.footnote.weight(.semibold)).foregroundStyle(Ink.secondary)
                                .padding(.horizontal, narrow ? 12 : 20).padding(.top, 8).frame(minHeight: 28)
                                .accessibilityAddTraits(.isHeader)
                            ForEach(talks.all, id: \.key) { conversation($0, talks, on: host) }
                        }
                    }
                }
            }
            .padding(.bottom, 12)
        }
        .scrollDismissesKeyboard(.interactively)
        .background(theme.backdrop)
        .navigationTitle(fleet.expanded ? "" : String(localized: "Workspaces"))
        .navigationBarTitleDisplayMode(fleet.expanded ? .inline : .large)
        .toolbar {
            ToolbarItemGroup(placement: .topBarTrailing) {
                Button("Computers", systemImage: "macbook.and.iphone") { fleet.panel = .connections }
                    .tint(.primary)
                    .accessibilityIdentifier("list-computers")
                Button("Settings", systemImage: "slider.horizontal.3") { fleet.panel = .settings }
                    .tint(.primary).accessibilityIdentifier("list-settings")
            }
        }

        .safeAreaInset(edge: .bottom) { searchBar }
        .tint(.primary)
        .onChange(of: fleet.searchRequested) { searching = true }
        // The conversations of each computer are read when the search is
        // first used, and again when it is used anew after a minute.
        .onChange(of: searching) { _, now in
            if now { for host in fleet.computers where host.resumes { host.conversations.freshen(on: host) } }
        }
        .alert(
            "Rename workspace", isPresented: Binding(get: { renaming != nil }, set: { if !$0 { renaming = nil } })
        ) {
            TextField("Name", text: $title)
            Button("Rename") {
                guard let (host, item) = renaming else { return }
                let value = title.trimmingCharacters(in: .whitespacesAndNewlines)
                update(host) { try await $0.renameProject(item.id, name: value) }
            }
            .disabled(title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || title.utf8.count > 512)
            Button("Cancel", role: .cancel) {}
        }
    }

    private func matches(_ entry: WorkspaceEntry, on host: Computer, _ computer: String, _ search: CommandSearch)
        -> Bool
    {
        let row = entry.row
        if search.score(entry.name, "\(computer) \(entry.aside) \(row.project) \(row.branch) \(row.folder)") != nil {
            return true
        }
        return row.terminals.contains { id in
            guard let t = host.terminals[id] else { return search.score(host.facts[id]?.displayName ?? "") != nil }
            return search.score(t.facts.displayName, t.facts.message) != nil
                || t.projectDrafts.contains { $0.inTab && search.score($0.file.path) != nil }
        }
    }

    /// The conversations of a computer that what is typed finds, at most
    /// four: those of the project in front first. Read quietly: none until
    /// they came, and nothing said when they could not be read.
    private func conversations(on host: Computer, _ search: CommandSearch) -> ResumeRows {
        let all = !search.isEmpty && host.resumes ? host.conversations.rows ?? [] : []
        let found = ResumeRows(all, places: ConversationPlaces(host), query: query)
        let here = Array(found.here.prefix(4))
        return ResumeRows(here: here, others: Array(found.others.prefix(4 - here.count)))
    }

    private func conversation(_ talk: Conversation, _ found: ResumeRows, on host: Computer) -> some View {
        let agent = AgentName.title(talk.agent)
        let places = ConversationPlaces(host)
        let detail = found.here.contains { $0.key == talk.key } ? agent : agent + " · " + places.name(of: talk.folder)
        return Button {
            searching = false
            fleet.resume(talk, on: host) { fleet.notice = $0 }
        } label: {
            HStack(spacing: narrow ? 10 : 13) {
                Image(systemName: "clock.arrow.circlepath").font(.system(size: narrow ? 15 : 17))
                    .foregroundStyle(Ink.secondary).frame(width: narrow ? 30 : 38)
                VStack(alignment: .leading, spacing: 2) {
                    Text(verbatim: talk.title).font(.callout.weight(.semibold))
                        .foregroundStyle(talk.elsewhere ? Ink.secondary : .primary)
                    Text(verbatim: detail).font(.subheadline).foregroundStyle(Ink.secondary)
                }
                .lineLimit(type.isAccessibilitySize ? 2 : 1)
                .frame(maxWidth: .infinity, alignment: .leading)
                Group {
                    if talk.terminal != nil {
                        Text(String(localized: "conversation.open", defaultValue: "Open")).foregroundStyle(theme.interfaceTint)
                    } else if talk.running {
                        Text("Running").foregroundStyle(Ink.secondary)
                    } else {
                        Text(verbatim: ConversationAge.words(used: talk.used)).monospacedDigit()
                            .foregroundStyle(Ink.secondary)
                    }
                }
                .font(.footnote).fixedSize()
            }
            .padding(.horizontal, narrow ? 8 : 12).frame(minHeight: narrow ? 52 : 64).contentShape(.rect)
        }
        .buttonStyle(.plain).padding(.horizontal, 8)
        .disabled(host.workspaceOpening != nil || !host.canInteract)
        .accessibilityLabel(Text(verbatim: talk.title + ", " + detail))
        .accessibilityIdentifier("listed-conversation-" + talk.title)
    }

    private func update(_ host: Computer, action: @escaping (Bridge) async throws -> ProjectCatalog) {
        Task {
            do { try await host.projects.update(on: host, action) } catch { fleet.notice = error.localizedDescription }
        }
    }

    private var searchBar: some View {
        HStack(spacing: 12) {
            HStack(spacing: 9) {
                Image(systemName: "magnifyingglass").font(.system(size: 18)).foregroundStyle(Ink.secondary)
                TextField("Search", text: $query).focused($searching).autocorrectionDisabled()
                    .textInputAutocapitalization(.never).submitLabel(.search)
                    .accessibilityIdentifier("workspace-search")
                if !query.isEmpty {
                    Button("Clear", systemImage: "xmark.circle.fill") { query = "" }.labelStyle(.iconOnly)
                        .foregroundStyle(Ink.secondary)
                }
            }
            .font(.body).padding(.horizontal, 16).frame(minHeight: 48)
            .background(Ink.field, in: .capsule)
            Button {
                if fleet.canStartWorkspace { fleet.startWorkspace() } else { fleet.panel = .connections }
            } label: {
                Image(systemName: "plus").font(.system(size: 21, weight: .medium))
                    .foregroundStyle(Ink.buttonLabel).frame(width: 48, height: 48).background(Ink.button, in: .circle)
            }
            .accessibilityLabel("New workspace").accessibilityIdentifier("new-workspace")
            .keyboardShortcut("n", modifiers: .command)
        }
        .buttonStyle(.plain).padding(.horizontal, narrow ? 10 : 20).padding(.top, 8).padding(.bottom, 6)
        .background(theme.backdrop)
    }

    private func heading(_ host: Computer, name: String) -> some View {
        HStack(spacing: 8) {
            Text(verbatim: name).lineLimit(1).truncationMode(.middle)
            if host.online {
                Circle().fill(Ink.done).frame(width: 7, height: 7).accessibilityLabel("Connected")
                Spacer(minLength: 0)
            } else {
                Text(host.state == .dialing ? "Connecting" : "Offline").fontWeight(.regular)
                Spacer(minLength: 0)
                if host.state != .dialing {
                    Button("Connect") { fleet.connect(host) }.fontWeight(.semibold).foregroundStyle(theme.tint)
                        .frame(minHeight: 34)
                }
            }
        }
        .font(.subheadline.weight(.semibold)).foregroundStyle(Ink.secondary)
        .padding(.horizontal, narrow ? 12 : 20).frame(minHeight: 34).padding(.top, 10).contentShape(.rect)
        .accessibilityElement(children: .combine).accessibilityAddTraits(.isHeader)
        .contextMenu {
            if host.online, host.profile.mode == .moonship {
                Button("New workspace…", systemImage: "plus") {
                    fleet.panel = .newWorkspace(host.id, host.projects.start())
                }
                Button("Open folder…", systemImage: "folder.badge.plus") { fleet.panel = .addProject(host.id) }
                if host.resumes {
                    Button("Resume a conversation…", systemImage: "clock.arrow.circlepath") {
                        fleet.panel = .resume(host.id)
                    }
                }
            }
            if host.online {
                Button("Disconnect", systemImage: "bolt.horizontal.circle") { host.disconnect() }
            } else {
                Button("Connect", systemImage: "bolt.horizontal") { fleet.connect(host) }
            }
            Button("Computer settings…", systemImage: "gearshape") { fleet.panel = .computer(host.id) }
        }
    }

    private func row(_ entry: WorkspaceEntry, on host: Computer) -> some View {
        let selected =
            fleet.expanded && host === fleet.current && host.selected.map(entry.row.terminals.contains) == true
        let waiting = entry.state == .waiting
        return Button {
            if let start = entry.start {
                if start.failure != nil { fleet.reopen(start, on: host) }
            } else if !host.online {
                fleet.connect(host)
            } else if entry.row.terminals.isEmpty && entry.row.workspace == nil {
                fleet.show(host)
            } else {
                fleet.open(entry.row, on: host)
            }
        } label: {
            HStack(spacing: narrow ? 10 : 13) {
                ProjectTile(letters: entry.letters, hue: entry.hue, closed: entry.closed, edge: narrow ? 30 : 38)
                VStack(alignment: .leading, spacing: 2) {
                    ViewThatFits(in: .horizontal) {
                        HStack(alignment: .firstTextBaseline, spacing: 7) {
                            Text(verbatim: entry.name).font(.callout.weight(.semibold)).fixedSize()
                            Text(verbatim: entry.aside).font(.subheadline).foregroundStyle(Ink.tertiary).fixedSize()
                        }
                        Text(verbatim: entry.name).font(.callout.weight(.semibold))
                    }
                    .foregroundStyle(entry.closed ? Ink.secondary : .primary)
                    PathLine(text: entry.line).font(.subheadline)
                        .foregroundStyle(
                            waiting ? Ink.waitingText : entry.start?.failure != nil ? Ink.failed : Ink.secondary)
                }
                .lineLimit(type.isAccessibilitySize ? 2 : 1)
                .frame(maxWidth: .infinity, alignment: .leading)
                if host.online { WorkspaceSignal(state: entry.state) }
            }
            .padding(.horizontal, narrow ? 8 : 12).frame(minHeight: narrow ? 52 : 64)
            .background(selected ? Ink.focus : .clear, in: .rect(cornerRadius: narrow ? 11 : 18))
            .contentShape(.rect).opacity(host.online ? 1 : 0.6)
        }
        .buttonStyle(.plain).padding(.horizontal, 8)
        .accessibilityIdentifier("workspace-row-" + entry.name)
        .accessibilityValue(Text(verbatim: entry.line))
        .contextMenu {
            if let start = entry.start {
                if start.failure != nil {
                    Button("Try again…", systemImage: "arrow.counterclockwise") { fleet.reopen(start, on: host) }
                    Button("Dismiss", systemImage: "xmark", role: .destructive) {
                        host.projects.starts.removeAll { $0 === start }
                    }
                }
            } else if host.online {
                actions(entry, host)
            }
        }
    }

    private func helper(_ entry: WorkspaceEntry, _ helper: WorkspaceEntry.Helper, on host: Computer) -> some View {
        Button {
            fleet.select(host, helper.id)
        } label: {
            HStack(spacing: 9) {
                Image(systemName: "sparkle").font(.system(size: 12)).foregroundStyle(Ink.secondary)
                Text(verbatim: helper.name).fontWeight(.medium).foregroundStyle(.primary).fixedSize()
                Text(verbatim: helper.line).foregroundStyle(helper.state == .waiting ? Ink.waitingText : Ink.secondary)
                Spacer(minLength: 0)
            }
            .lineLimit(1).font(.subheadline).padding(.leading, narrow ? 14 : 22).padding(.trailing, narrow ? 12 : 20)
            .frame(minHeight: 34)
            .overlay(alignment: .leading) { Rectangle().fill(Ink.edge).frame(width: 1.5) }
            .contentShape(.rect)
        }
        .buttonStyle(.plain).padding(.leading, narrow ? 24 : 46)
        .accessibilityIdentifier("helper-\(helper.id)")
    }

    @ViewBuilder private func actions(_ entry: WorkspaceEntry, _ host: Computer) -> some View {
        let row = entry.row
        if let item = row.workspace {
            Button("New tab", systemImage: "plus") { fleet.openProject(item, on: host) }
            if host.projects.canStart(in: item) {
                Button("New workspace from here…", systemImage: "arrow.triangle.branch") {
                    fleet.panel = .newWorkspace(host.id, item)
                }
            }
            Divider()
            if host.projects.catalog?.workspaceTasks == true {
                Button("Rename…", systemImage: "pencil") {
                    title = item.name
                    renaming = (host, item)
                }
            }
            if let id = row.terminals.first(where: { host.terminals[$0] != nil }) {
                let pinned = entry.pinned
                Button(pinned ? "Unpin" : "Pin", systemImage: pinned ? "pin.slash" : "pin") {
                    for target in row.terminals where host.layout.pins.contains(target) || (!pinned && target == id) {
                        host.perform(.pin(target, !pinned))
                    }
                }
            }
            Divider()
            if item.canDelete {
                Button("Delete…", systemImage: "trash", role: .destructive) { fleet.panel = .delete(host.id, item) }
            } else {
                Button("Remove from list…", systemImage: "minus.circle", role: .destructive) {
                    fleet.panel = .delete(host.id, item)
                }
            }
        } else {
            Button("New tab", systemImage: "plus") { fleet.newTerminal(on: host) }
        }
    }
}

/// A line under a name. A path keeps its end, which is the part that tells:
/// it is cut at the front, the last folder always whole.
struct PathLine: View {
    let text: String

    var body: some View {
        if text.hasPrefix("/") || text.hasPrefix("~/") {
            let parts = text.split(separator: "/", omittingEmptySubsequences: false).map(String.init)
            ViewThatFits(in: .horizontal) {
                Text(verbatim: text).fixedSize()
                ForEach(Array(stride(from: min(parts.count - 1, 4), through: 1, by: -1)), id: \.self) { keep in
                    Text(verbatim: "…/" + parts.suffix(keep).joined(separator: "/")).fixedSize()
                }
                Text(verbatim: "…/" + (parts.last ?? text)).truncationMode(.head)
            }
        } else {
            Text(verbatim: text)
        }
    }
}
