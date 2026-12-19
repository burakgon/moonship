import MoonshipBridge
import SwiftUI

/// The five places at the foot of the list (0.31), each said in a word:
/// the agents' list, the bell's list, scheduled tasks, issues, and the rest.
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
        case .more: "ellipsis"
        }
    }
}

extension EnvironmentValues {
    /// A page stands in one of the tabs, not in a sheet: no Close.
    @Entry var asTab = false
}

/// The list's column: the tab in front, the bar of tabs under it. On a
/// phone it is the first page; beside the work, the column at the left.
struct HomeColumn: View {
    var beside = false
    @Environment(Fleet.self) private var fleet

    var body: some View {
        // Under the page, never over it: a page's own field at its foot
        // stands above the bar.
        VStack(spacing: 0) {
            content.environment(\.asTab, true).frame(maxHeight: .infinity)
            HomeTabBar()
        }
    }

    @ViewBuilder private var content: some View {
        switch fleet.homeTab {
        case .agents: WorkspaceList(beside: beside)
        case .inbox: InboxPage()
        case .tasks: ScheduledTasksPage()
        case .issues: IssuesPage(computer: fleet.current?.id, root: nil).id(fleet.current?.id)
        case .more: MorePage()
        }
    }
}

/// The bar of tabs: a symbol and its word each, Inbox with what is unread.
struct HomeTabBar: View {
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var type

    /// The bell's own unread where it was read with the kinds named (0.31),
    /// else the Sidebar's count, which leaves the new kinds out.
    private var unread: Int {
        fleet.computers.filter(\.keepsList).reduce(0) { $0 + Int($1.inboxUnread ?? $1.layout.list?.unread ?? 0) }
    }

    /// Each computer's list as it changes: its unread read anew.
    private var revisions: [UInt64] {
        fleet.computers.filter { $0.keepsList && $0.online }.map { $0.layout.list?.revision ?? 0 }
    }

    var body: some View {
        HStack(spacing: 0) {
            ForEach(HomeTab.allCases) { tab in
                let chosen = fleet.homeTab == tab
                Button {
                    fleet.homeTab = tab
                } label: {
                    VStack(spacing: 3) {
                        HStack(spacing: 4) {
                            Image(systemName: tab.symbol).font(.system(size: 18, weight: chosen ? .semibold : .regular))
                            if tab == .inbox, unread > 0 {
                                Text(verbatim: unread > 99 ? "99+" : "\(unread)").font(.caption2.weight(.bold))
                                    .monospacedDigit().foregroundStyle(.white).padding(.horizontal, 5)
                                    .frame(minHeight: 16).background(Ink.failed, in: .capsule)
                            }
                        }
                        .frame(height: 22)
                        Text(tab.title).font(.caption.weight(chosen ? .semibold : .regular))
                            .lineLimit(1).minimumScaleFactor(type.isAccessibilitySize ? 0.6 : 0.85)
                    }
                    .foregroundStyle(chosen ? Color.primary : Ink.secondary)
                    .frame(maxWidth: .infinity, minHeight: 50).contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(Text(tab.title))
                .accessibilityValue(tab == .inbox && unread > 0 ? Text("\(unread) unread") : Text(""))
                .accessibilityAddTraits(chosen ? .isSelected : [])
                .accessibilityIdentifier("home-tab-" + tab.rawValue)
            }
        }
        .padding(.horizontal, 4).padding(.top, 4)
        .background(theme.backdrop)
        .task(id: revisions) {
            for host in fleet.computers where host.keepsList && host.online { _ = await host.notices() }
        }
        .overlay(alignment: .top) { Rectangle().fill(Ink.rule).frame(height: 1 / 3) }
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
                    ForEach(usage, id: \.1.id) { host, profile in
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
                        .accessibilityElement(children: .combine)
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
