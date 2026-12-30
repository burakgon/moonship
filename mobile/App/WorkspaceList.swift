import MoonshipBridge
import SwiftUI
import UIKit

extension Computer {
    /// What the list is made from: this computer's workspaces, Terminals and
    /// Sidebar, and what this phone remembers of them.
    var listing: ListComputer {
        let rows = projects.rows
        var names = [String: String]()
        for row in rows { names[row.workspace?.root ?? row.folder] = projects.projectName(row) }
        var last = [Data: TerminalID]()
        for row in rows + projects.loose {
            // What is in front was used last, also when the app has just begun.
            let front = selected.flatMap { tabs(in: row).contains($0) ? $0 : nil }
            last[row.id] = front ?? projects.preferred(in: row)
        }
        var titles = [TerminalID: String]()
        for id in layout.profiles.keys { titles[id] = profileTitle(of: id) }
        let colours = projects.known.compactMap { one in ProjectHue.index(one.colour).map { (one.id, $0) } }
        return ListComputer(
            rows: rows, loose: projects.loose, coming: projects.coming, arrived: projects.arrived, facts: facts,
            layout: layout,
            selected: selected, marked: markedUnread, starts: projects.starts, names: names, last: last, user: profile.endpoint.user,
            profiles: titles, colours: Dictionary(colours, uniquingKeysWith: { first, _ in first }),
            usual: projects.usual, now: clock(), ahead: clockOffset ?? 0)
    }

    /// The Terminals of a workspace that are tabs of it, in their order: a
    /// Helper, which one of them opened, has a row of its own.
    func tabs(in row: Projects.Row) -> [TerminalID] {
        row.terminals.filter { layout.parents[$0].map(row.terminals.contains) != true }
    }

    /// The conversations among them.
    private func talks(in row: Projects.Row) -> [TerminalID] {
        tabs(in: row).filter { facts[$0].map(OneName.isAgent) == true }
    }

    /// What a workspace is called where it is given another name: a branch
    /// that has a row beside its conversations' as that row is.
    func called(_ row: Projects.Row) -> String {
        row.workspace.map { $0.spreads(talks(in: row).count) ? $0.ofBranch : $0.name } ?? ""
    }

    /// The one name of what is in a Terminal: in the list, on its tab and
    /// over its chat. `given` off: what it is called without the name that a
    /// person gave it.
    func called(_ id: TerminalID, given: Bool = true) -> String {
        var facts = facts[id] ?? Facts(id: id)
        if !given { facts.name = "" }
        let row = projects.rows.first { $0.terminals.contains(id) }
        let place: ListEntry.Place = row == nil ? .loose : .task
        let its = row ?? projects.loose(for: id)
        let talks = its.map(talks(in:)) ?? []
        let first = talks.first == id ? its?.workspace?.named(in: place, talks: talks.count) : nil
        return ReviewSource.visible(OneName.of(facts, first: first, profile: profileTitle(of: id)))
    }

    /// This computer's clock at `date`, where it told how far it is from
    /// this phone's.
    func clock(at date: Date = .now) -> UInt64? {
        clockOffset.map { UInt64(max(0, date.timeIntervalSince1970 + $0)) }
    }

    /// This computer's workspaces, as the list shows them.
    var entries: [ListEntry] { listing.entries(now: clock()) }

    func state(of id: TerminalID) -> WorkspaceState {
        let plan = facts[id].flatMap { $0.attentionStatus == "error" ? layout.list?.plans[id] : nil }
        return ListUnread.sign(
            ListComputer.state(facts[id], unseen: layout.unseen, plan: plan, now: clock()), markedUnread.contains(id))
    }

    /// Whether a Terminal's conversation waits for its plan: its Status is
    /// the error a reader of before shows, which is no failure.
    func waitsForPlan(_ id: TerminalID) -> Bool { [.plan, .planNeedsYou].contains(state(of: id)) }

    /// How a Terminal goes, as a tab and a menu say it.
    func subtitle(of id: TerminalID) -> String {
        waitsForPlan(id) ? says(id) : (facts[id] ?? Facts(id: id)).subtitle
    }

    /// The home folder of the account as `~`, where it can be told.
    func abbreviate(_ path: String) -> String {
        ListComputer(rows: [], facts: [:], layout: Sidebar(), user: profile.endpoint.user).abbreviate(path)
    }

    /// One line of what a Terminal's program or agent says. `words`: the
    /// engine's, for a chat's line, which the engine writes.
    func says(_ id: TerminalID, words: ChatWords = .shared) -> String {
        var listing = ListComputer(
            rows: [], facts: facts, layout: layout, selected: selected, user: profile.endpoint.user, now: clock())
        listing.words = words
        return listing.says(id)
    }

    /// The first letters of a project's name: of its first two words, or the
    /// first two of its only one.
    nonisolated static func letters(_ name: String) -> String {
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
    nonisolated static func hues(_ projects: [(root: String, name: String)]) -> [String: Int] {
        var uses = [Int](repeating: 0, count: ProjectHue.count)
        var found = [String: Int]()
        for (root, name) in projects where found[root] == nil {
            let hash = name.utf8.reduce(UInt32(2_166_136_261)) { ($0 ^ UInt32($1)) &* 16_777_619 }
            let first = Int(hash >> 8) % ProjectHue.count
            let hue =
                (0..<ProjectHue.count).map { (first + $0) % ProjectHue.count }.min { uses[$0] < uses[$1] } ?? first
            uses[hue] += 1
            found[root] = hue
        }
        return found
    }

    /// Those of the projects a computer lists, given in the order in which
    /// they were added there, which is not always that of its list.
    nonisolated static func hues(of rows: [Projects.Row]) -> [String: Int] {
        let added = rows.enumerated().sorted {
            ($0.element.workspace?.place ?? $0.offset, $0.offset) < (
                $1.element.workspace?.place ?? $1.offset, $1.offset
            )
        }
        return hues(added.map { ($0.element.workspace?.root ?? $0.element.folder, $0.element.project) })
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
    /// The hue of a colour a project chose (0.29): the same eight, in the
    /// same order, as a profile's.
    nonisolated static func index(_ colour: String) -> Int? { AgentProfile.colours.firstIndex(of: colour) }

    /// A project's tile as a picture, for a menu's line, which draws no
    /// view of its own: in its colours, as the list draws it.
    @MainActor static func picture(letters: String, hue: Int, dark: Bool, edge: CGFloat = 22) -> UIImage {
        let tile = ProjectTile(letters: letters, hue: hue, edge: edge)
            .environment(\.colorScheme, dark ? .dark : .light)
        let renderer = ImageRenderer(content: tile)
        renderer.scale = UITraitCollection.current.displayScale
        return (renderer.uiImage ?? UIImage()).withRenderingMode(.alwaysOriginal)
    }
}

struct ProjectTile: View {
    let letters: String
    let hue: Int
    var edge: CGFloat = 38
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        let dark = scheme == .dark
        Text(verbatim: letters)
            .font(.system(size: edge * 0.4, weight: .semibold)).minimumScaleFactor(0.6).lineLimit(1)
            .foregroundStyle(ProjectHue.ink(hue, dark: dark))
            .frame(width: edge, height: edge)
            .background(ProjectHue.fill(hue, dark: dark), in: .rect(cornerRadius: edge * 0.29))
            .accessibilityHidden(true)
    }
}

extension WorkspaceState {
    /// What its sign says to VoiceOver; nothing for one at rest.
    var spoken: String? {
        switch self {
        case .working: String(localized: "Working")
        case .waiting: String(localized: "Waiting for you")
        case .done: String(localized: "Done")
        case .failed: String(localized: "Failed")
        case .plan: String(localized: "Waiting for its plan")
        case .planNeedsYou: String(localized: "Its plan stopped it")
        case .asleep: String(localized: "Asleep")
        case .waking: String(localized: "Waking…")
        case .quiet: nil
        }
    }
}

/// What the filter shows, by name: the rows it keeps, as a group.
extension ListShows {
    fileprivate var named: String {
        switch self {
        // "Working" alone says a row's state.
        case .working: String(localized: "list.shows.working", defaultValue: "Working")
        default: String(localized: title)
        }
    }
}

/// The one list of all computers: their projects by when the person last wrote
/// in each, open or shut, and what is in them.
struct WorkspaceList: View {
    /// In the column beside the work, not the phone's page.
    var beside = false
    @Environment(Fleet.self) var fleet
    @Environment(\.dynamicTypeSize) private var type
    @Environment(\.scenePhase) private var phase
    @ScaledMetric(relativeTo: .body) private var scale: CGFloat = 1
    @State private var query = ""
    /// The search is in use: the system shows it over the list.
    @State private var searching = false
    /// Its field has the keyboard.
    @FocusState private var typing: Bool
    @State private var seen = false
    /// What the list shows, kept; Done rows hidden or shown at each project's foot.
    @AppStorage("list-filter") private var filterWord = ListShows.all.rawValue
    @AppStorage("list-hide-done") private var hideDone = false
    /// The Done, Snoozed and Archived lines opened on this phone.
    @State private var openedAway: Set<String> = []
    @State var marking = ListMarking()
    private var filter: ListShows { ListShows(rawValue: filterWord) ?? .all }
    /// Ages go on once a minute while the list is seen.
    @State private var minute = Date.now
    @State private var width: CGFloat = 0
    /// The row asked, beside it, until when it is snoozed.
    @State var snoozing: RowAsk?
    /// The workspace asked, beside its row, whether it is deleted.
    @State var deleting: RowAsk?
    /// The multiplexer whose sessions each SSH computer shows.
    @State private var tools: [UUID: Multiplexer] = [:]
    /// What each SSH computer's multiplexer was last read to hold.
    @State private var sessions: [UUID: ShellSessions] = [:]
    /// Asks the multiplexers anew.
    @State private var sessionsAsked = UUID()

    private var size: ListMetrics { ListMetrics(scale: scale, width: width) }
    /// The computers whose plans can be asked now.
    private var plannable: Set<UUID> {
        Set(fleet.computers.filter { $0.canInteract && $0.agentProfiles != nil }.map(\.id))
    }

    /// Run by the UI tests: the arrows that open and shut are elements of
    /// their own there, and only actions of their headings for VoiceOver.
    private static let testing = ProcessInfo.processInfo.arguments.contains("-MoonshipTestHost")

    /// What it says of the computers, at its top. It comes in there, and goes,
    /// while nobody has a hand on the list: all that stands under it moves then.
    @State private var line: NetworkLine?
    @State private var lineTall: CGFloat = 0

    /// The computers the list is of. Those that were just added come into it
    /// all at once, as the line about them goes.
    private var computers: [Computer] {
        let coming = [fleet.arrival, line?.arrival].compactMap { $0 }
        guard !coming.isEmpty else { return fleet.listed }
        return fleet.listed.filter { host in !coming.contains { $0.has(host) } }
    }

    /// The one computer the list is of, where it holds one: its name is the
    /// list's title.
    private var lone: Computer? { computers.count == 1 ? computers.first : nil }

    var body: some View {
        let search = CommandSearch(query)
        let _ = minute
        let hosts = computers
        let page = page(of: hosts, search)
        let renewals = fleet.list.renewals
        let lit = focus.flatMap(page.lit)
        let talks = hosts.flatMap { host in conversations(on: host, search).map { Found(talk: $0, host: host) } }
        let away = search.isEmpty && filter == .all && hosts.count > 1 ? page.unheard(of: hosts).away : []
        let says = search.isEmpty ? line : nil
        List {
            if let says {
                NetworkRow(line: says) { withAnimation(.snappy) { line = NetworkLine(fleet) } }
                    .padding(.horizontal, size.outside + size.inside).padding(.vertical, Measure.gap)
                    .onGeometryChange(for: CGFloat.self) {
                        $0.size.height
                    } action: {
                        lineTall = $0
                    }
                    .listLine()
            }
            ForEach(page.rows) { row in
                if let host = hosts.first(where: { $0.id == page.drawers[row.drawer].host }) {
                    listed(row, of: page, on: host, lit: row.id == lit, search)
                        .background { if row.id == page.rows.first?.id { ListProbe(hand: fleet.hand) } }
                        .listLine()
                }
            }
            // Nothing of them is known to be shown in their places.
            ForEach(away) { host in AwayLine(host: host).planeRow() }
            if !talks.isEmpty {
                HeadingWords("Conversations")
                    .padding(.horizontal, size.outside + size.inside).padding(.top, 12).frame(minHeight: 28)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .listLine()
                ForEach(talks) { conversation($0.talk, on: $0.host, named: hosts.count > 1).listLine() }
            }
        }
        .listStyle(.plain)
        .environment(\.defaultMinListRowHeight, 1)
        .overlay {
            if page.rows.isEmpty, away.isEmpty, talks.isEmpty {
                emptiness(hosts, search).padding(.top, says == nil ? 0 : lineTall)
            }
        }
        .onGeometryChange(for: CGFloat.self) {
            $0.size.width
        } action: {
            width = $0
        }
        .onAppear {
            seen = true
            line = NetworkLine(fleet)
        }
        .onDisappear { seen = false }
        .onChange(of: renewals) { fleet.hand.toTop() }
        .task(id: NetworkLine(fleet)) { await say(NetworkLine(fleet)) }
        // Nothing runs while the list is not seen.
        .task(id: seen && phase == .active) {
            guard seen && phase == .active else { return }
            while !Task.isCancelled {
                minute = .now
                let rest = 60 - Date.now.timeIntervalSince1970.truncatingRemainder(dividingBy: 60)
                try? await Task.sleep(for: .seconds(rest))
            }
        }
        // What each connected computer's plans have left: when the list comes
        // into sight, when the app comes to the front, when a computer
        // connects, and every five minutes while it is seen; never behind.
        .task(id: PlanAsking(seen: seen && phase == .active, computers: plannable)) {
            guard seen && phase == .active else { return }
            while !Task.isCancelled {
                await withDiscardingTaskGroup { group in
                    for host in fleet.computers where host.canInteract && host.agentProfiles != nil {
                        group.addTask { await host.readPlans() }
                    }
                }
                for host in fleet.computers where host.canInteract && host.readsPulls {
                    await marking.readPulls(host)
                }
                try? await Task.sleep(for: .seconds(300))
            }
        }
        // The page of a pull request beside it knows better.
        .onChange(of: fleet.computers.map(\.projects.pullNews)) {
            guard seen else { return }
            for host in fleet.computers where host.canInteract && host.readsPulls {
                Task { await marking.readPulls(host) }
            }
        }
        // Each SSH computer's sessions: when the list comes into sight, when
        // another multiplexer is chosen, when another session comes to the
        // front, and when asked again.
        .task(id: SessionsAsking(seen: seen && phase == .active, asked: sessionsAsked, computers: shellKeys)) {
            guard seen && phase == .active else { return }
            for host in fleet.computers where host.profile.mode != .moonship && host.canInteract {
                let tool = tool(of: host)
                if sessions[host.id]?.tool != tool { sessions[host.id] = ShellSessions(tool: tool) }
                sessions[host.id]?.loading = true
                let read = await ShellSessions.read(host, tool: tool)
                guard !Task.isCancelled else { return }
                if let read { sessions[host.id] = read } else { sessions[host.id]?.loading = false }
            }
        }
        .scrollDismissesKeyboard(.interactively)
        .pageFoot { foot }
        .clearTop()
        // The title is the computer's name, a menu of the computers; of
        // several, the place's name: each is named beside its projects.
        .navigationTitle(Text(verbatim: lone.map { fleet.computerName($0) } ?? String(localized: "Agents")))
        .barSubtitle(subtitle, beside: 2)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItemGroup(placement: .topBarTrailing) {
                if fleet.computers.contains(where: \.keepsList) { filterMenu }
                newButton
            }
        }
        .searchable(
            text: $query, isPresented: $searching, placement: .navigationBarDrawer(displayMode: .always),
            prompt: Text("Search")
        )
        .searchFocused($typing)
        .background {
            SearchFieldName(id: "workspace-search").frame(width: 0, height: 0)
            // The one computer's name is the menu of the computers; the title
            // of a list of several is plain.
            if lone != nil { Color.clear.frame(width: 0, height: 0).toolbarTitleMenu { computerMenu } }
        }
        .onChange(of: fleet.searchRequested) {
            searching = true
            typing = true
        }
        // The conversations of each computer are read when the search is
        // first used, and again when it is used anew after a minute; a
        // computer that comes while it is used is read as it comes.
        .onChange(of: searching ? fleet.computers.filter(\.resumes).map(\.id) : []) { _, ids in
            for host in fleet.computers where ids.contains(host.id) { host.conversations.freshen(on: host) }
        }
    }

    /// Shows what there is to say of the computers now. In the place of
    /// something else it stands at once.
    private func say(_ next: NetworkLine?) async {
        if (line == nil) != (next == nil), await !fleet.hand.rests(coming: next != nil) { return }
        if line != next { withAnimation(.snappy) { line = next } }
    }

    // MARK: What it holds

    /// The rows of these computers, as what is typed and the filter leave them.
    private func page(of hosts: [Computer], _ search: CommandSearch) -> ListPage {
        var drawers = fleet.drawers(of: hosts)
        let _ = fleet.list.changes
        let order = fleet.list.take(drawers, waits: hosts.contains(where: \.bringsList))
        if !search.isEmpty {
            // Of a computer reached over SSH alone only what is found is here.
            drawers.removeAll { drawer in
                guard drawer.kind == .shells, let host = hosts.first(where: { $0.id == drawer.host }) else {
                    return false
                }
                let found = shells(of: host, search)
                return search.score(drawer.name) == nil && found.shells.isEmpty && found.sessions.isEmpty
            }
        }
        return ListPage(
            drawers, order, search: search,
            found: { id, terminal in hosts.first { $0.id == id }.map { found($0, terminal, search) } == true },
            opened: openedAway, filter: hosts.contains(where: \.keepsList) ? filter : .all, hideDone: hideDone,
            untitled: hosts.count == 1 && hosts[0].profile.mode != .moonship)
    }

    /// What the work beside the list shows; on the phone's page nothing is
    /// beside it.
    private var focus: ListFocus? {
        guard beside, fleet.expanded else { return nil }
        guard fleet.newWork else {
            return fleet.current.flatMap { host in host.selected.map { .tab(host.id, $0) } }
        }
        let draft = fleet.startDraft
        guard let host = draft.computer else { return nil }
        if let start = draft.sent ?? draft.again { return .start(host, start) }
        return draft.source.map { .page(host, root: $0.root, work: draft.place == .row ? draft.row?.id : nil) }
    }

    /// The shells of an SSH computer that stand in no row of a session, and
    /// its multiplexer's sessions; those what is typed finds.
    private func shells(of host: Computer, _ search: CommandSearch) -> (shells: [TerminalID], sessions: [String]) {
        // Its name finds all of it.
        let whole = search.isEmpty || search.score(fleet.computerName(host)) != nil
        let tool = tool(of: host)
        let names = sessions[host.id].flatMap { $0.tool == tool ? $0.names : nil } ?? []
        let shells = host.layout.ordered.filter { id in
            guard let target = host.shells.targets[id] else { return false }
            // A session listed is open in its own row.
            if target.program == tool, names.contains(target.session) { return false }
            return whole || found(host, id, search)
        }
        return (shells, host.online ? names.filter { whole || search.score($0) != nil } : [])
    }

    /// Whether what is typed finds a Terminal by its own words, or a file
    /// open in its tab.
    private func found(_ host: Computer, _ id: TerminalID, _ search: CommandSearch) -> Bool {
        guard let t = host.terminals[id] else { return host.facts[id] != nil && search.score(host.called(id)) != nil }
        return search.score(t.called, t.facts.displayName + " " + t.facts.message) != nil
            || t.projectDrafts.contains { search.score($0.file.path) != nil }
    }

    /// A conversation what is typed finds, on its computer.
    private struct Found: Identifiable {
        let talk: Conversation
        let host: Computer
        var id: String { host.id.uuidString + talk.key }
    }

    /// The newest conversations of a computer that what is typed finds, at
    /// most four. Read quietly: none until they came, and nothing said when
    /// they could not be read.
    private func conversations(on host: Computer, _ search: CommandSearch) -> [Conversation] {
        guard !search.isEmpty, host.resumes, let all = host.conversations.rows else { return [] }
        return Array(ResumeRows.found(all, places: ConversationPlaces(host), query: query).prefix(4))
    }

    /// What stands where the list has no row: what to do on an empty
    /// computer, that the search found nothing, or that the filter did.
    @ViewBuilder private func emptiness(_ hosts: [Computer], _ search: CommandSearch) -> some View {
        if !search.isEmpty {
            ContentUnavailableView.search(text: query)
        } else if hosts.isEmpty, !fleet.computers.isEmpty, fleet.arrival == nil {
            // Every one was disconnected by its person.
            ContentUnavailableView {
                Label("Not connected", systemImage: "display")
            } actions: {
                Button("Computers") { fleet.openMore(.computers) }.mainWay()
                    .accessibilityIdentifier("list-computers")
            }
        } else if filter != .all, hosts.contains(where: \.keepsList) {
            ContentUnavailableView {
                Label("Nothing to show", systemImage: "line.3.horizontal.decrease.circle")
            } description: {
                Text(verbatim: filter.named).foregroundStyle(Ink.secondary)
            } actions: {
                Button("Show All") { filterWord = ListShows.all.rawValue }.quietWay()
                    .accessibilityIdentifier("list-filter-all")
            }
        } else if hosts.contains(where: \.hasTold) {
            // No work yet: the ways to begin.
            ContentUnavailableView {
                Label("No work yet", systemImage: "sparkle")
            } actions: {
                if let host = lone {
                    Button("Open Folder…") { fleet.openFolder(on: host) }
                        .mainWay().accessibilityIdentifier("list-open-folder")
                    // Whoever closed everything yesterday starts here.
                    if host.resumes {
                        Button("Resume a Conversation…") { fleet.panel = .resume(host.id) }.quietWay()
                            .accessibilityIdentifier("list-resume")
                    }
                } else {
                    Button("New Work") { fleet.startWorkspace() }.mainWay()
                        .accessibilityIdentifier("list-new-work")
                }
            }
        }
    }

    /// Under the title: where the one computer is not reached, the filter
    /// that holds, or how an SSH computer is reached.
    private var subtitle: String? {
        if let host = lone {
            if let stands = PlaceFoot.subtitle(host) { return stands }
            if host.profile.mode != .moonship { return host.profile.mode.rawValue }
        }
        return filter != .all && fleet.computers.contains(where: \.keepsList) ? filter.named : nil
    }

    /// The list's foot: a computer that was sent to this phone; what was done
    /// last, with Undo; where the one computer is not reached, the way to
    /// reach it, but where its work beside the list has that already.
    private var foot: some View {
        VStack(spacing: 0) {
            DeliveredLine().padding(.horizontal, Measure.margin).padding(.bottom, Measure.gap)
            ListSaid(marking: marking).padding(.horizontal, Measure.margin).padding(.bottom, Measure.gap)
            if let host = lone, !host.online, !fleet.workConnects(host) {
                // Nothing else here says why.
                if host.forgot {
                    Text("\(host.profile.name) no longer knows this phone").font(.subheadline)
                        .foregroundStyle(Ink.waitingText).multilineTextAlignment(.center)
                        .fixedSize(horizontal: false, vertical: true)
                        .padding(.horizontal, Measure.margin).padding(.bottom, Measure.gap)
                        .accessibilityIdentifier("list-forgotten")
                }
                MainAction(host.forgot ? "Connect Again" : "Connect", busy: host.returns) {
                    fleet.connect(host)
                }
                .accessibilityIdentifier("list-connect")
            }
        }
        .animation(.snappy, value: marking.said?.id)
    }

    // MARK: Its bar

    /// New: a workspace, as the field of a new one asks it; on the one
    /// computer reached by SSH, a shell or a session.
    @ViewBuilder private var newButton: some View {
        if let host = lone, host.profile.mode != .moonship {
            Menu {
                shellItems(host)
            } label: {
                Label("New", systemImage: "plus")
            }
            .disabled(!host.canInteract)
            .accessibilityIdentifier("new-workspace")
        } else {
            Button {
                fleet.startWorkspace()
            } label: {
                Label("New Work", systemImage: "plus")
            }
            .accessibilityIdentifier("new-workspace")
            .keyboardShortcut("n", modifiers: .command)
        }
    }

    /// What can be opened on an SSH computer: a shell, a session by its
    /// name, and a tab in the session in front.
    @ViewBuilder func shellItems(_ host: Computer) -> some View {
        Button("New Shell", systemImage: "apple.terminal") {
            host.newShell(.init(program: nil, session: ""), create: true)
        }
        // Gone to where it is on the computer, made where it is not.
        Button("New Session…", systemImage: "rectangle.stack") {
            fleet.panel = .name(.session(host.id, tool(of: host)))
        }
        if let front = ShellSessions.front(host) {
            Section(front.session) {
                Button("New Tab", systemImage: "plus") {
                    Task {
                        do {
                            try await ShellSessions.select(nil, in: front, on: host)
                            sessionsAsked = UUID()
                        } catch {
                            fleet.notice = error.localizedDescription
                        }
                    }
                }
            }
        }
    }

    /// The multiplexer whose sessions a computer's list shows: the one
    /// chosen there, else the one it is reached with.
    private func tool(of host: Computer) -> Multiplexer {
        tools[host.id] ?? host.profile.mode.multiplexer ?? .tmux
    }

    /// When each SSH computer's sessions are read anew.
    private var shellKeys: [SessionsAsking.Key] {
        fleet.computers.filter { $0.profile.mode != .moonship }.map { host in
            SessionsAsking.Key(
                id: host.id, tool: tool(of: host), online: host.canInteract,
                front: ShellSessions.front(host)?.session, open: host.shells.targets.count)
        }
    }

    /// What the list shows: All, Needs You, Working, Archived, and Hide Done.
    /// Its sign is filled while any of it holds.
    private var filterMenu: some View {
        let on = filter != .all || hideDone
        return Menu {
            Picker("Show", selection: $filterWord) {
                ForEach(ListShows.allCases) { choice in Text(verbatim: choice.named).tag(choice.rawValue) }
            }
            .pickerStyle(.inline)
            Toggle("Hide Done", isOn: $hideDone)
        } label: {
            Label("Filter", systemImage: on ? "line.3.horizontal.decrease.circle.fill" : "line.3.horizontal.decrease")
        }
        .tint(on ? Brand.blue : nil)
        .accessibilityLabel(Text("Filter"))
        .accessibilityValue(Text(verbatim: filter.named))
        .accessibilityIdentifier("list-filter")
    }

    /// The computers to choose from, and adding one: the title's menu where
    /// the list is of one computer.
    @ViewBuilder private var computerMenu: some View {
        if let front = lone {
            Picker(
                "Computer",
                selection: Binding(
                    get: { front.id },
                    set: { id in if let host = fleet.computers.first(where: { $0.id == id }) { fleet.show(host) } })
            ) {
                ForEach(fleet.computers) { host in Text(verbatim: fleet.computerName(host)).tag(host.id) }
            }
            Divider()
            QuietSleepItem(host: front, say: marking.say)
            AddComputer()
        }
    }

    // MARK: Its rows

    /// A row where it stands in the list. How anything goes on a computer that
    /// does not answer nobody knows: it stands there fainter.
    @ViewBuilder private func listed(
        _ row: ListRow, of page: ListPage, on host: Computer, lit: Bool, _ search: CommandSearch
    ) -> some View {
        let drawer = page.drawers[row.drawer]
        Group {
            switch row.kind {
            case .project: heading(row, of: page, on: host, lit: lit)
            case .sessions: shellRows(host, search, deep: row.deep)
            case .older(let count): older(count, row, of: page)
            case .away(let kind, let count): awayLine(kind, count, row, lit: lit)
            case .task, .agent, .helper, .folder: work(row, of: page, on: host, lit: lit)
            }
        }
        .opacity(strength(row, drawer))
        .background {
            if let project = page.arriving(row) { ArrivingWatch(project: project, host: host) }
        }
    }

    private func strength(_ row: ListRow, _ drawer: ListDrawer) -> Double {
        // The line of the archived projects is of the whole list.
        if case .away(.archived, _) = row.kind { return 1 }
        return drawer.lost ? 0.6 : drawer.archived || row.away != nil ? 0.7 : 1
    }

    /// The heading of a drawer: its tile, which opens and shuts it, and the
    /// rest of the row, which leads to its work. Shut it says how much is in it
    /// and what asks most of the person, or how long ago they wrote there; open
    /// that alone, and only where none of its rows does.
    private func heading(_ row: ListRow, of page: ListPage, on host: Computer, lit: Bool) -> some View {
        let drawer = page.drawers[row.drawer]
        let told = page.heading(row)
        // One on its way is there as an open one is, whatever is under it.
        let (open, bright) = (told.open, told.open || drawer.coming != nil)
        let pull = page.pulls(row).flatMap { marking.pull(of: $0, on: host.id) }
        let large = type.isAccessibilitySize
        let fold = row.door == .open ? String(localized: "Fold") : String(localized: "Show")
        let turn = { fleet.follow(page.lead(.arrow, row), of: drawer) }
        let ends = HStack(spacing: 10) {
            if told.count > 0 { DrawerCount(count: told.count, size: size) }
            if let age = told.age { ListAge(seconds: age, size: size) }
            if let arrived = told.arrived { ListEnd(words: ComingProject.percent(arrived), size: size) }
            if let pull { PullNumber(note: pull, size: size) }
            if !told.state.rests, told.wants == nil { StatusGlyph(state: .init(told.state), size: size.sign) }
        }
        let ended =
            told.count > 0 || told.age != nil || told.arrived != nil || pull != nil
            || !told.state.rests && told.wants == nil
        // The tile and the signs stand beside the name's first line, whatever
        // is under that.
        let line = 1.2 * (bright ? size.project : size.name)
        let height = open ? size.heading : size.shut
        let over = large ? max(8, (size.tile - line) / 2 + 2) : (height - line) / 2
        let tile = DrawerTile(drawer: drawer, size: size).opacity(bright ? 1 : 0.8)
            .padding(.top, over + (line - size.tile) / 2).frame(maxHeight: .infinity, alignment: .top)
            .frame(width: size.column).padding(.leading, size.outside + size.inside).padding(.trailing, size.gap)
        // A finger needs more than an open heading is high.
        let reach = open ? max(0, Measure.target - size.heading) : 0
        return HStack(spacing: 0) {
            if row.door != .none {
                Button(action: turn) {
                    tile.padding(.top, reach).frame(maxHeight: .infinity).contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(Text(verbatim: fold))
                .accessibilityIdentifier("fold-" + drawer.name)
                // For VoiceOver it is an action of the heading.
                .accessibilityHidden(!Self.testing)
            }
            Button {
                fleet.follow(page.lead(.name, row), of: drawer, opens: row.door == .shut)
            } label: {
                HStack(spacing: 0) {
                    if row.door == .none { tile }
                    VStack(alignment: .leading, spacing: large ? 4 : 0) {
                        HStack(spacing: 0) {
                            DrawerName(drawer: drawer, open: bright, size: size)
                                .frame(maxWidth: .infinity, alignment: .leading)
                            if !large, ended { ends.padding(.leading, 10) }
                        }
                        .frame(minHeight: large ? 0 : height)
                        if !told.line.isEmpty {
                            Text(verbatim: told.line).font(.system(size: size.line))
                                .foregroundStyle(drawer.coming?.stopped == true ? Ink.secondary : Ink.failedText)
                                .lineLimit(large ? 4 : 2).padding(.top, large ? 0 : -6).padding(.bottom, large ? 0 : 8)
                        }
                        if large { ends }
                    }
                    .padding(.vertical, large ? over : 0)
                }
                .padding(.trailing, size.outside + size.inside).padding(.top, reach)
                .frame(minHeight: height + reach, alignment: .top).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(Text(verbatim: drawer.spoken))
            .accessibilityValue(spoken(told, row.door, drawer, pull))
            .accessibilityAddTraits(.isHeader)
            .accessibilityIdentifier("workspace-row-" + drawer.name)
            .accessibilityActions {
                if row.door != .none { Button(action: turn) { Text(verbatim: fold) } }
                headingMenu(row, of: page, on: host, flat: true)
            }
            if let wants = told.wants {
                sign(told.state, wants, of: drawer) { fleet.follow(page.lead(.sign, row), of: drawer) }
            }
        }
        .fixedSize(horizontal: false, vertical: true)
        .background {
            if lit {
                RoundedRectangle(cornerRadius: Measure.corner).fill(Color.primary.opacity(0.12))
                    .padding(.top, reach).padding(.horizontal, size.outside)
            }
        }
        .transformEnvironment(\.wordsGround) { if lit { $0 = .chosen } }
        .rowMenu { headingMenu(row, of: page, on: host) }
        // More room above a project that is open, and under one.
        .padding(.top, row.id == page.rows.first?.id || !(open || row.follows) ? 0 : size.between - reach)
        .modifier(DeletionQuestion(host: host, item: drawer.own, asked: asked(host, drawer.own)))
    }

    /// What VoiceOver says of a heading after its name.
    private func spoken(_ told: ListHeading, _ door: ListRow.Door, _ drawer: ListDrawer, _ pull: PullNote?) -> Text {
        var words = [String]()
        if door != .none {
            words.append(
                door == .shut ? String(localized: "Folded") : String(localized: "fold.open", defaultValue: "Open"))
        }
        if told.count > 0 { words.append(String(localized: "\(told.count) inside")) }
        words += [drawer.coming?.line(told.arrived) ?? told.state.spoken ?? "", pull.map(PullMark.spoken) ?? ""]
        if let age = told.age { words.append(ListAge.spoken(age)) }
        return Text(verbatim: words.filter { !$0.isEmpty }.joined(separator: ", "))
    }

    /// The sign of a drawer that is shut and has one in it that wants the
    /// person: a button of its own to that one. What of it can be pressed is
    /// wider than the sign, which stands where a sign stands that is none.
    private func sign(
        _ state: WorkspaceState, _ wants: ListSum.Wants, of drawer: ListDrawer, go: @escaping () -> Void
    ) -> some View {
        let name =
            switch wants {
            case .tab(let agent): agent.name
            case .start(let start): ReviewSource.visible(start.name)
            }
        let edge = size.outside + size.inside
        return Button(action: go) {
            StatusGlyph(state: .init(state), size: size.sign).padding(.trailing, edge)
                .frame(minWidth: Measure.target, maxHeight: .infinity, alignment: .trailing).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .padding(.leading, 10 + min(0, size.sign + edge - Measure.target) - edge)
        .accessibilityLabel("Go to \(name)")
        .accessibilityValue(Text(verbatim: state.spoken ?? ""))
        .accessibilityIdentifier("sign-" + drawer.name)
    }

    /// A piece of work, an agent in it or in its project's own folder, one that
    /// helps it, or a folder in no project.
    private func work(_ row: ListRow, of page: ListPage, on host: Computer, lit: Bool) -> some View {
        let drawer = page.drawers[row.drawer]
        let entry = drawer.entries[row.entry]
        let mark = host.marked(row, entry)
        var look = page.look(row)
        look.lit = lit
        look.draft = row.agent(of: entry).map { host.hasDraft($0) } ?? false
        look.pull = page.pulls(row).flatMap { marking.pull(of: $0, on: host.id) }
        if row.away == .snoozed, let until = until(host, mark) {
            // It says until when, and no sign.
            (look.state, look.line, look.age) = (.quiet, until, nil)
        }
        return Button {
            fleet.follow(page.lead(.name, row), of: drawer)
        } label: {
            WorkRow(look: look, size: size).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: look.spoken))
        .accessibilityValue(told(look))
        .accessibilityIdentifier(identifier(row, entry))
        .accessibilityActions { menu(row, entry, on: host, flat: true) }
        .rowMenu { menu(row, entry, on: host) }
        .modifier(rowMarks(host, mark))
        .modifier(
            DeletionQuestion(
                host: host, item: row.kind == .task ? entry.row.workspace : nil,
                asked: asked(host, row.kind == .task ? entry.row.workspace : nil)))
    }

    private func identifier(_ row: ListRow, _ entry: ListEntry) -> String {
        switch row.kind {
        case .agent(let n): "agent-row-\(entry.agents[n].id)"
        case .helper(let n): "helper-\(entry.helpers[n].id)"
        default: "workspace-row-" + entry.name
        }
    }

    /// What VoiceOver says of a row after its name: how it goes, what it says
    /// to the person, and since when, or how long ago they wrote there. A line
    /// that begins with how it goes does not say that twice.
    private func told(_ look: RowLook) -> Text {
        let goes = look.state.spoken.flatMap { look.line.hasPrefix($0) ? nil : $0 }
        let all = [goes, look.line, look.age.map(ListAge.spoken)].compactMap { $0 }
        return Text(verbatim: all.filter { !$0.isEmpty }.joined(separator: ", "))
    }

    /// Until when a snoozed row is put away, in its line's place.
    private func until(_ host: Computer, _ row: MarkedRow?) -> String? {
        guard let row, case .snoozed(let until)? = host.mark(row)?.put else { return nil }
        return String(localized: "Snoozed until \(ProfileWords.when(until, now: host.clockNow))")
    }

    /// The line of what was not written in for long, at a project's foot.
    private func older(_ count: Int, _ row: ListRow, of page: ListPage) -> some View {
        Button {
            fleet.follow(page.lead(.name, row), of: page.drawers[row.drawer])
        } label: {
            quiet(Text("\(count) more"), "chevron.right", deep: row.deep)
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("older-" + page.drawers[row.drawer].name)
    }

    /// A project's Done or Snoozed rows, or the archived projects, folded into
    /// one line with a count: lit while what is in front is under it.
    private func awayLine(_ kind: PutAway, _ count: Int, _ row: ListRow, lit: Bool) -> some View {
        let open = openedAway.contains(row.id)
        let (words, id) =
            switch kind {
            // Those done: "Done" alone says a row's state.
            case .done: (String(localized: "list.away.done", defaultValue: "Done"), "list-done-line")
            case .snoozed: (String(localized: "Snoozed"), "list-snoozed-line")
            case .archived: (String(localized: "Archived"), "list-archived-line")
            }
        return Button {
            withAnimation(.snappy) {
                if open { openedAway.remove(row.id) } else { openedAway.insert(row.id) }
            }
        } label: {
            quiet(
                Text(verbatim: "\(words) \(count)"), open ? "chevron.down" : "chevron.right", deep: row.deep, lit: lit
            )
            .overlay(alignment: .leading) {
                // Of the whole list, it has a sign where the projects have theirs.
                if kind == .archived, !type.isAccessibilitySize {
                    Image(systemName: "archivebox").font(.system(size: 15 * size.signs))
                        .foregroundStyle(Ink.tertiary).frame(width: size.column)
                        .padding(.leading, size.outside + size.inside)
                }
            }
        }
        .buttonStyle(.plain)
        .padding(.top, kind == .archived ? size.between / 2 : 0)
        .accessibilityValue(open ? Text(String(localized: "fold.open", defaultValue: "Open")) : Text("Folded"))
        .accessibilityIdentifier(id)
    }

    /// A line under the rows, that more of them stand behind.
    private func quiet(_ words: Text, _ sign: String, deep: Int, lit: Bool = false) -> some View {
        HStack(spacing: 7) {
            words.font(.system(size: size.line)).monospacedDigit()
            Image(systemName: sign).font(.system(size: 11 * size.signs, weight: .semibold))
            Spacer(minLength: 0)
        }
        .foregroundStyle(lit ? Ink.bright : Ink.tertiary)
        .padding(.leading, size.words(deep)).padding(.trailing, size.outside + size.inside)
        .frame(minHeight: size.more)
        .background { if lit { LitFace(size: size, deep: deep) } }
        .contentShape(.rect)
    }

    // MARK: Computers reached over SSH

    /// The shells and the sessions of a computer reached over SSH alone, under
    /// its name where the list has more than that one.
    @ViewBuilder private func shellRows(_ host: Computer, _ search: CommandSearch, deep: Int) -> some View {
        let its = shells(of: host, search)
        if !its.shells.isEmpty {
            HeadingWords("Shells")
                .padding(.leading, size.start(deep)).padding(.trailing, size.outside + size.inside)
                .padding(.top, 12).padding(.bottom, 5).frame(minHeight: 28)
                .frame(maxWidth: .infinity, alignment: .leading)
            ForEach(its.shells, id: \.self) { shell($0, on: host, deep: deep) }
        }
        if host.online {
            SessionRows(
                host: host, read: sessions[host.id], names: its.sessions,
                tool: Binding(get: { tool(of: host) }, set: { tools[host.id] = $0 }), searching: !search.isEmpty,
                size: size, deep: deep, apart: !its.shells.isEmpty
            ) {
                sessionsAsked = UUID()
            }
        }
    }

    /// A shell of an SSH computer, by the name of its tab.
    private func shell(_ id: TerminalID, on host: Computer, deep: Int) -> some View {
        let terminal = host.terminals[id]
        let name = terminal.map { $0.menuName.isEmpty ? $0.facts.displayName : $0.menuName } ?? "SSH"
        let state = host.state(of: id)
        let lit = beside && fleet.expanded && host === fleet.current && host.selected == id && !fleet.newWork
        return Button {
            fleet.show(id, on: host)
        } label: {
            HStack(spacing: 0) {
                Image(systemName: "apple.terminal").font(.system(size: size.mark * 0.85)).foregroundStyle(Ink.secondary)
                    .frame(width: size.column(deep), alignment: deep > 0 ? .leading : .center)
                Text(verbatim: name).font(.system(size: size.name)).lineLimit(type.isAccessibilitySize ? 2 : 1)
                    .padding(.leading, size.gap)
                Spacer(minLength: 8)
                if host.online { StatusGlyph(state: .init(state), size: size.sign) }
            }
            .padding(.leading, size.start(deep)).padding(.trailing, size.outside + size.inside)
            .frame(minHeight: size.single)
            .background { if lit { LitFace(size: size, deep: deep) } }
            .transformEnvironment(\.wordsGround) { if lit { $0 = .chosen } }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: name))
        .accessibilityValue(Text(verbatim: state.spoken ?? ""))
        .accessibilityIdentifier("shell-row-\(id)")
        .accessibilityActions { tabMenu(host, id, mark: nil, flat: true) }
        .rowMenu { tabMenu(host, id, mark: nil) }
    }

    // MARK: Conversations

    /// With no heading of a project over it, each says its own.
    private func conversation(_ talk: Conversation, on host: Computer, named: Bool) -> some View {
        let place = ConversationPlaces(host).name(of: talk.folder)
        let detail = [AgentName.title(talk.agent), place, named ? fleet.computerName(host) : ""]
            .filter { !$0.isEmpty }.joined(separator: " · ")
        return Button {
            // The search stays as it was typed; only its keyboard goes.
            typing = false
            fleet.resume(talk, on: host) { fleet.notice = $0 }
        } label: {
            let mark = ListMark(program: talk.agent, size: size.mark).foregroundStyle(Ink.secondary)
            let words = VStack(alignment: .leading, spacing: 1) {
                Text(verbatim: talk.title).font(.system(size: size.name, weight: .medium))
                    .foregroundStyle(talk.elsewhere ? Ink.secondary : .primary)
                Text(verbatim: detail).font(.system(size: size.line)).foregroundStyle(Ink.secondary)
            }
            .lineLimit(type.isAccessibilitySize ? 2 : 1)
            let stands = Group {
                if talk.terminal != nil {
                    Text(String(localized: "conversation.open", defaultValue: "Open"))
                } else if talk.running {
                    Text("Running")
                } else {
                    Text(verbatim: ConversationAge.words(used: talk.used)).monospacedDigit()
                }
            }
            .font(.system(size: size.line)).foregroundStyle(Ink.secondary)
            Group {
                if type.isAccessibilitySize {
                    // As the rows over it: the words over what stands at their end.
                    VStack(alignment: .leading, spacing: 4) {
                        words
                        HStack(spacing: size.gap) {
                            mark
                            stands
                        }
                    }
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading).padding(.vertical, 8)
                } else {
                    HStack(spacing: 0) {
                        mark.frame(width: size.column)
                        words.padding(.leading, size.gap).frame(maxWidth: .infinity, alignment: .leading)
                        stands.fixedSize()
                    }
                }
            }
            .padding(.horizontal, size.inside).frame(minHeight: size.tall).contentShape(.rect)
        }
        .buttonStyle(.plain).padding(.horizontal, size.outside)
        .disabled(host.workspaceOpening != nil || !host.canInteract)
        .accessibilityLabel(Text(verbatim: talk.title + ", " + detail))
        .accessibilityIdentifier("listed-conversation-" + talk.title)
    }

    // MARK: Marks


    /// Asks beside a row until when it is snoozed.
    func ask(_ host: Computer, _ row: MarkedRow) { snoozing = RowAsk(host: host.id, row: row) }

    /// Whether a workspace's row is asked whether it is deleted.
    private func asked(_ host: Computer, _ item: ProjectWorkspace?) -> Binding<Bool> {
        let ask = item.map { RowAsk(host: host.id, row: .workspace($0.id.word)) }
        return Binding(
            get: { ask != nil && deleting == ask },
            set: { if $0 { deleting = ask } else if deleting == ask { deleting = nil } })
    }

    /// A row's swipes and its question of when to snooze it.
    private func rowMarks(_ host: Computer, _ row: MarkedRow?) -> RowSwipes {
        RowSwipes(
            host: host, row: row, marking: marking,
            snoozing: Binding(
                get: { row.flatMap { snoozing == RowAsk(host: host.id, row: $0) ? $0 : nil } },
                set: { if $0 == nil, let row, snoozing == RowAsk(host: host.id, row: row) { snoozing = nil } }),
            ask: { ask(host, $0) })
    }
}

/// A question asked beside one row of the list: of which computer's row.
struct RowAsk: Hashable {
    let host: UUID
    let row: MarkedRow
}

/// A row's swipes: Done on its leading side, the whole way across too;
/// Snooze, and for a workspace Archive, on its trailing one. Nothing asks
/// but Snooze, beside the row, until when.
private struct RowSwipes: ViewModifier {
    let host: Computer
    let row: MarkedRow?
    let marking: ListMarking
    @Binding var snoozing: MarkedRow?
    let ask: (MarkedRow) -> Void

    private var swipes: MarkedRow? {
        guard let row, host.keepsList, host.online, host.putAway(row) == nil else { return nil }
        return row
    }

    func body(content: Content) -> some View {
        content
            .swipeActions(edge: .leading, allowsFullSwipe: true) {
                if let row = swipes {
                    Button {
                        marking.done(host, row)
                    } label: {
                        Label("Done", systemImage: "checkmark")
                    }
                    .tint(Ink.done)
                    .accessibilityIdentifier("swipe-done")
                }
            }
            .swipeActions(edge: .trailing, allowsFullSwipe: false) {
                if let row = swipes {
                    if row.isWorkspace {
                        Button {
                            marking.archive(host, row)
                        } label: {
                            Label("Archive", systemImage: "archivebox")
                        }
                        .tint(Color(white: 0.42))
                        .accessibilityIdentifier("swipe-archive")
                    }
                    Button {
                        ask(row)
                    } label: {
                        Label("Snooze", systemImage: "clock")
                    }
                    .tint(.indigo)
                    .accessibilityIdentifier("swipe-snooze")
                }
            }
            .askBeside(Text("Snooze until"), item: $snoozing) { row in
                ForEach(SnoozeChoice.allCases) { choice in
                    if choice.until() != nil {
                        Button(choice.title) { marking.snooze(host, row, choice) }
                    }
                }
            }
    }
}

/// When the list asks what plans have left: anew each time it comes into
/// sight or a computer can be asked.
private struct PlanAsking: Equatable {
    let seen: Bool
    let computers: Set<UUID>
}

/// When the list reads the SSH computers' sessions anew.
private struct SessionsAsking: Equatable {
    struct Key: Equatable {
        let id: UUID
        let tool: Multiplexer
        let online: Bool
        /// The session in front, whose tabs are shown.
        let front: String?
        /// How many tabs are open on this phone: one more may be a new session.
        let open: Int
    }
    let seen: Bool
    let asked: UUID
    let computers: [Key]
}

/// Names the search field in the bar over a list, so the tests can find
/// it by name as they find every other control.
struct SearchFieldName: UIViewRepresentable {
    let id: String

    func makeUIView(context: Context) -> Probe { Probe(id: id) }
    func updateUIView(_ probe: Probe, context: Context) { probe.name() }

    final class Probe: UIView {
        let id: String

        init(id: String) {
            self.id = id
            super.init(frame: .zero)
            isHidden = true
            isUserInteractionEnabled = false
        }

        required init?(coder: NSCoder) { nil }

        override func didMoveToWindow() {
            super.didMoveToWindow()
            guard window != nil else { return }
            name()
            // The bar takes its field once it is laid out.
            Task { @MainActor [weak self] in
                try? await Task.sleep(for: .milliseconds(400))
                self?.name()
            }
        }

        func name() {
            var next: UIResponder? = self
            while let responder = next {
                if let controller = responder as? UIViewController {
                    let items = [controller.navigationItem, controller.parent?.navigationItem]
                    if let field = items.lazy.compactMap({ $0?.searchController?.searchBar.searchTextField }).first {
                        if field.accessibilityIdentifier != id { field.accessibilityIdentifier = id }
                        return
                    }
                }
                next = responder.next
            }
        }
    }
}
