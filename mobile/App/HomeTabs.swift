import MoonshipBridge
import SwiftUI

/// The five places of the window (0.32), each said in a word: the agents'
/// list, the bell's list, scheduled tasks, issues, and the rest. The system
/// draws them: in a Duo's side column, along an iPhone's foot.
enum HomeTab: String, CaseIterable, Identifiable {
    case agents, inbox, tasks, issues, more
    var id: Self { self }

    var title: LocalizedStringKey {
        switch self {
        case .agents: "Agents"
        case .inbox: "Inbox"
        case .tasks: "Tasks"
        case .issues: "Issues"
        case .more: "More"
        }
    }

    var symbol: String {
        switch self {
        case .agents: "sparkle"
        case .inbox: "tray"
        case .tasks: "clock"
        case .issues: "smallcircle.filled.circle"
        case .more: "square.grid.2x2"
        }
    }

    /// The places whose rows open the work: it stands beside their list, or
    /// over it on a narrow screen.
    var holdsWork: Bool { self == .agents || self == .inbox }
}

extension EnvironmentValues {
    /// A page stands in one of the places, not in a sheet: no Close.
    @Entry var asTab = false
}

extension Fleet {
    /// What waits unread, for the Inbox's badge: the bell's own unread where
    /// it was read with the kinds named (0.31), else the Sidebar's count,
    /// which leaves the new kinds out.
    var inboxUnread: Int {
        computers.filter(\.keepsList).reduce(0) { $0 + Int($1.inboxUnread ?? $1.layout.list?.unread ?? 0) }
    }

    /// Each computer's list as it changes: its unread read anew.
    var inboxRevisions: [UInt64] {
        computers.filter { $0.keepsList && $0.online }.map { $0.layout.list?.revision ?? 0 }
    }
}

/// A place (0.32): its list, and what a row opens. Where the window is
/// regular the two stand side by side, the list about 340 points wide, or up
/// to the hinge of a book; where it is compact the list pushes what it opens.
struct PlaceSplit<List: View, Detail: View>: View {
    @Binding var visibility: NavigationSplitViewVisibility
    @Binding var column: NavigationSplitViewColumn
    /// The list's width in book posture: up to the hinge.
    var hinge: CGFloat?
    @ViewBuilder var list: List
    @ViewBuilder var detail: Detail

    var body: some View {
        NavigationSplitView(columnVisibility: $visibility, preferredCompactColumn: $column) {
            list.environment(\.asTab, true)
                .navigationSplitViewColumnWidth(min: hinge ?? 300, ideal: hinge ?? 340, max: hinge ?? 380)
        } detail: {
            // What a row opens keeps a phone's width at least: then the list
            // stays beside it on a screen held upright, as a Duo's inner
            // screen (669 points), where the system would lay the list over it.
            detail.navigationSplitViewColumnWidth(min: 320, ideal: 640)
        }
        .navigationSplitViewStyle(.balanced)
        .tint(.primary)
    }
}

/// A place whose rows open pages: tasks, issues, and the rest. Its list
/// keeps its own column; beside it, before a row is chosen, what to do.
struct PagePlace<List: View>: View {
    let place: HomeTab
    let empty: LocalizedStringKey
    var hinge: CGFloat?
    @ViewBuilder var list: List
    @State private var visibility = NavigationSplitViewVisibility.all
    @State private var column = NavigationSplitViewColumn.sidebar

    var body: some View {
        PlaceSplit(visibility: $visibility, column: $column, hinge: hinge) {
            list
        } detail: {
            ContentUnavailableView(empty, systemImage: place.symbol)
        }
    }
}

extension View {
    /// The session, or a page with its main action at its foot, stands alone
    /// on a narrow screen: the places go while it is in front (0.32). What
    /// a split view keeps behind its list says so with `inFront`.
    func hidesPlaces(inFront: Bool = true) -> some View { modifier(HidesPlaces(inFront: inFront)) }
}

private struct HidesPlaces: ViewModifier {
    let inFront: Bool
    @Environment(\.horizontalSizeClass) private var size
    func body(content: Content) -> some View {
        content.toolbarVisibility(inFront && size == .compact ? .hidden : .automatic, for: .tabBar)
    }
}

/// Inbox: the bell's list of the computer in front, a menu to choose
/// another where several keep one.
struct InboxPage: View {
    @Environment(Fleet.self) private var fleet
    @State private var chosen: UUID?

    private var hosts: [Computer] { fleet.computers.filter { $0.online && $0.keepsList } }
    private var host: Computer? {
        hosts.first { $0.id == chosen } ?? hosts.first { $0.id == fleet.current?.id } ?? hosts.first
    }

    var body: some View {
        Group {
            if let host {
                NoticesList(host: host).id(host.id)
            } else {
                List {
                    Text("Connect to a computer to see what finished, asked or failed there.")
                        .foregroundStyle(Ink.secondary)
                }
            }
        }
        .navigationTitle("Inbox").navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if hosts.count > 1, let host {
                ToolbarItem(placement: .topBarLeading) {
                    Menu {
                        Picker("Computer", selection: Binding(get: { host.id }, set: { chosen = $0 })) {
                            ForEach(hosts) { Text(verbatim: fleet.computerName($0)).tag($0.id) }
                        }
                    } label: {
                        Label { Text(verbatim: fleet.computerName(host)) } icon: { Image(systemName: "chevron.down") }
                            .labelStyle(.titleAndIcon)
                    }
                    .accessibilityIdentifier("inbox-computer")
                }
            }
        }
    }
}

/// More: the places of the window the tabs do not hold, the computers with
/// their versions, each account's usage by its name, and Settings.
struct MorePage: View {
    @Environment(Fleet.self) private var fleet
    @State private var pulls = [UUID: [String: PullNote]]()
    @State private var versions = [UUID: String]()
    @State private var removing: Computer?
    @State private var usageOf: Computer?

    private var hosts: [Computer] { fleet.computers.filter { $0.online && $0.profile.mode == .moonship } }

    /// The open pull requests of every connected computer's workspaces.
    private var open: [(Computer, PullNote)] {
        hosts.flatMap { host in
            (pulls[host.id] ?? [:]).values.filter { $0.state == "open" || $0.state == "draft" }
                .sorted { $0.number > $1.number }.map { (host, $0) }
        }
    }

    var body: some View {
        List {
            Section("Places") {
                NavigationLink {
                    PullsList(pulls: open)
                } label: {
                    LabeledContent {
                        let needs = open.filter { $0.1.checks == "failing" || $0.1.review == "changes" || $0.1.conflict }
                        Text(needs.isEmpty ? "\(open.count)" : "\(needs.count) needs you")
                            .foregroundStyle(needs.isEmpty ? Ink.secondary : Ink.waitingText)
                    } label: {
                        Label("Pull requests", systemImage: "arrow.triangle.pull")
                    }
                }
                .accessibilityIdentifier("more-pulls")
                NavigationLink {
                    ProjectsList()
                } label: {
                    LabeledContent {
                        Text("\(hosts.reduce(0) { $0 + $1.projects.groups.count })").foregroundStyle(Ink.secondary)
                    } label: {
                        Label("Projects", systemImage: "folder")
                    }
                }
                .accessibilityIdentifier("more-projects")
            }
            Section("Computers") {
                ForEach(fleet.computers) { host in
                    computer(host)
                    if !host.online && host.state != .dialing {
                        NavigationLink("Why can't I connect?") { WhyNotConnected(host: host) }
                    }
                }
                AddComputer()
            }
            let usage = hosts.flatMap { host in
                UsageList.shown(host.agentProfiles ?? [], plans: host.plans).map { (host, $0) }
            }
            if !usage.isEmpty {
                Section("Usage") {
                    // Each row opens its computer's Usage sheet: every window
                    // of every plan, how old the readings are, and Refresh.
                    ForEach(usage, id: \.1.id) { host, profile in
                        Button {
                            usageOf = host
                        } label: {
                            LabeledContent {
                                Text(verbatim: PlanWords.row(host.plans[profile.id])?.words ?? "")
                                    .foregroundStyle(Ink.secondary).monospacedDigit()
                            } label: {
                                Label {
                                    Text(verbatim: profile.account.isEmpty ? profile.title : profile.account)
                                } icon: {
                                    PlanRing(left: host.planLeft(profile), size: 16)
                                }
                            }
                        }
                        .accessibilityElement(children: .combine)
                        .accessibilityIdentifier("more-usage-" + profile.id)
                    }
                }
            }
            Section {
                NavigationLink {
                    PreferencesView()
                } label: {
                    Label("Settings", systemImage: "gearshape")
                }
                .accessibilityIdentifier("list-settings")
            }
        }
        .navigationTitle("More").navigationBarTitleDisplayMode(.inline)
        .tint(.primary)
        .task(id: hosts.map(\.id)) {
            for host in hosts {
                if host.readsPulls, case .success(let answer) = await host.projectAnswer(["pulls"]) {
                    pulls[host.id] = PullNote.list(answer)
                }
                if versions[host.id] == nil, let version = await host.coreVersion() { versions[host.id] = version }
            }
        }
        .sheet(item: $usageOf) { host in
            UsageSheet(host: host, name: fleet.computerName(host))
        }
        .confirmationDialog(
            removing.map { "Remove \($0.profile.name)?" } ?? "", isPresented: Binding(
                get: { removing != nil }, set: { if !$0 { removing = nil } }), titleVisibility: .visible
        ) {
            Button("Remove", role: .destructive) { if let removing { fleet.remove(removing) } }
            Button("Cancel", role: .cancel) {}
        }
    }

    /// A computer: its name, whether it is connected, its Moonship's
    /// version, and what can be done with it.
    private func computer(_ host: Computer) -> some View {
        HStack(spacing: 12) {
            Image(systemName: "desktopcomputer").foregroundStyle(Ink.secondary).frame(width: 24)
            VStack(alignment: .leading, spacing: 2) {
                HStack(spacing: 6) {
                    Text(verbatim: fleet.computerName(host)).font(.body.weight(.medium)).lineLimit(1)
                    Circle().fill(host.online ? Ink.done : Ink.tertiary).frame(width: 7, height: 7)
                }
                versionLine(host).font(.subheadline).foregroundStyle(Ink.secondary)
            }
            Spacer(minLength: 4)
            if !host.online && host.state != .dialing {
                Button(host.state == .login ? "Sign in" : "Connect") { fleet.connect(host) }
                    .buttonStyle(.bordered).font(.subheadline.weight(.semibold))
            }
            Menu {
                Button("Rename…", systemImage: "pencil") { fleet.panel = .computer(host.id) }
                Button("Address…", systemImage: "network") { fleet.panel = .computer(host.id) }
                if host.online || host.state == .dialing {
                    Button("Disconnect", systemImage: "bolt.horizontal.circle") { host.disconnect() }
                } else {
                    Button("Connect", systemImage: "bolt.horizontal") { fleet.connect(host) }
                }
                Button("Remove…", systemImage: "trash", role: .destructive) { removing = host }
            } label: {
                Image(systemName: "ellipsis").frame(width: 36, height: 36).contentShape(.rect)
            }
            .accessibilityLabel(Text("More for \(fleet.computerName(host))"))
        }
        .frame(minHeight: 48)
        .accessibilityIdentifier("computer-" + host.profile.name)
    }

    /// "Moonship 0.30.1 · up to date", "Moonship 0.29.0 · Update it there":
    /// its own version, as it tells it, beside this phone's.
    private func versionLine(_ host: Computer) -> Text {
        guard host.online else { return Text(host.statusLabel) }
        guard let version = versions[host.id] else {
            if host.profile.mode != .moonship { return Text(verbatim: host.profile.mode.rawValue) }
            return host.doesWork ? Text(verbatim: "Moonship") : Text("Moonship before 0.29 · Update it there")
        }
        let phone = Bundle.main.infoDictionary?["CFBundleShortVersionString"] as? String ?? ""
        return ComputerVersion.older(version, than: phone)
            ? Text("Moonship \(version) · Update it there") : Text("Moonship \(version) · up to date")
    }
}

/// Which of two versions, "0.29.0" and "0.30.1", is the older.
enum ComputerVersion {
    static func older(_ one: String, than other: String) -> Bool {
        func numbers(_ text: String) -> [Int]? {
            let parts = text.split(separator: ".").map { Int($0) }
            guard parts.count == 3, parts.allSatisfy({ $0 != nil }) else { return nil }
            return parts.compactMap { $0 }
        }
        guard let a = numbers(one), let b = numbers(other) else { return false }
        return a.lexicographicallyPrecedes(b)
    }
}

/// The pull requests of every connected computer's workspaces, each
/// opening its page.
private struct PullsList: View {
    let pulls: [(Computer, PullNote)]
    @Environment(Fleet.self) private var fleet

    var body: some View {
        List {
            if pulls.isEmpty {
                Text("No workspace has an open pull request. A workspace's Changes opens one.")
                    .foregroundStyle(Ink.secondary)
            }
            ForEach(pulls, id: \.1.workspace) { host, note in
                let row = host.projects.rows.first { $0.workspace?.id.word == note.workspace }
                Button {
                    if let row, let id = host.projects.preferred(in: row) {
                        fleet.select(host, id)
                        fleet.panel = .pull(host.id, id)
                    }
                } label: {
                    HStack(spacing: 12) {
                        PullMark(note: note, size: 16)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(verbatim: row?.workspace.map { host.projects.workspaceName($0) } ?? note.workspace)
                                .font(.body.weight(.medium)).lineLimit(1)
                            Text(verbatim: PullsWords.line(note)).font(.subheadline).foregroundStyle(Ink.secondary)
                        }
                    }
                    .frame(minHeight: 48).contentShape(.rect)
                }
                .buttonStyle(.plain)
                .disabled(row == nil)
            }
        }
        .navigationTitle("Pull requests").navigationBarTitleDisplayMode(.inline)
    }
}

/// A pull request's line in the list: its number and what holds it.
enum PullsWords {
    static func line(_ note: PullNote) -> String {
        var parts = ["#\(note.number)"]
        if note.state == "draft" { parts.append(String(localized: "Draft")) }
        if note.conflict { parts.append(String(localized: "Conflicts with its base")) }
        switch note.checks {
        case "failing": parts.append(String(localized: "Checks fail"))
        case "running": parts.append(String(localized: "Checks running"))
        case "passing": parts.append(String(localized: "Checks pass"))
        default: break
        }
        if note.review == "changes" { parts.append(String(localized: "Changes requested")) }
        if note.review == "approved" { parts.append(String(localized: "Approved")) }
        return parts.joined(separator: " · ")
    }
}

/// Every connected computer's projects, each opening New Workspace in it.
private struct ProjectsList: View {
    @Environment(Fleet.self) private var fleet

    var body: some View {
        List {
            ForEach(fleet.computers.filter { $0.online && $0.profile.mode == .moonship }) { host in
                Section(fleet.computers.count > 1 ? fleet.computerName(host) : "") {
                    ForEach(host.projects.groups) { group in
                        if let primary = group.primary {
                            Button {
                                fleet.panel = .newWorkspace(host.id, primary)
                            } label: {
                                LabeledContent {
                                    Text(primary.isGit ? "Git" : "Folder").foregroundStyle(Ink.secondary)
                                } label: {
                                    Text(verbatim: host.projects.projectName(group))
                                }
                            }
                            .buttonStyle(.plain)
                        }
                    }
                    Button("Open folder…", systemImage: "folder.badge.plus") { fleet.panel = .addProject(host.id) }
                }
            }
        }
        .navigationTitle("Projects").navigationBarTitleDisplayMode(.inline)
    }
}
