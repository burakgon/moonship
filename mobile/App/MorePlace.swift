import MoonshipBridge
import SwiftUI

/// The rows of More: what the window's other places do not hold.
enum MoreRow: String, CaseIterable, Identifiable {
    case pulls, projects, computers, usage, updates, mcp, settings
    var id: Self { self }

    var title: LocalizedStringKey {
        switch self {
        case .pulls: "Pull Requests"
        case .projects: "Projects"
        case .computers: "Computers"
        case .usage: "Usage"
        case .updates: "Updates"
        case .mcp: "MCP Servers"
        case .settings: "Settings"
        }
    }

    var symbol: String {
        switch self {
        case .pulls: "arrow.triangle.pull"
        case .projects: "folder"
        case .computers: "desktopcomputer"
        case .usage: "gauge.with.dots.needle.33percent"
        case .updates: "arrow.down.circle"
        case .mcp: "puzzlepiece.extension"
        case .settings: "gearshape"
        }
    }
}

/// A page that one of More's pages opens over itself.
enum MoreRoute: Hashable {
    case computer(UUID)
    case address(UUID)
    case signIn(UUID)
    case why(UUID)
    case direct(UUID)
    case history(UUID)
    /// The profiles of its browser, and one of them.
    case pageProfiles(UUID)
    case pageProfile(UUID, String)
    case tailscale
    /// The updates on every computer, with this one's in sight.
    case updates(UUID)
    case diagnostics
    case report
    case colours
    case keys
    case keyGroup(KeyGroup)
    /// Who hears a person who talks instead of typing.
    case talk
    case alerts
    case keptChats
    case news
    case notes
    case acknowledgements

    /// The computer it is about.
    var computer: UUID? {
        switch self {
        case .computer(let id), .address(let id), .signIn(let id), .why(let id), .direct(let id), .history(let id),
            .pageProfiles(let id), .pageProfile(let id, _), .updates(let id):
            id
        default: nil
        }
    }

    /// Whether its page has a main action at its foot now.
    @MainActor func acts(on host: Computer) -> Bool {
        switch self {
        case .computer, .direct: ComputerFoot.acts(on: host)
        case .why: ComputerFoot.acts(on: host, again: true)
        default: false
        }
    }
}

/// The pages open over the first one of a stack: in the place, or in the
/// sheet that shows one of them where the window has no places.
@MainActor @Observable
final class MorePages {
    var path = [MoreRoute]()
    /// What was written of a computer's name and address and is not saved:
    /// it stays while another row is looked at.
    @ObservationIgnored var draft: Draft?

    struct Draft: Equatable {
        let computer: UUID
        let profile: Profile
        let port: String
    }

    /// Opens a page over the one in front; one that stands under it already
    /// is gone back to.
    func open(_ route: MoreRoute) {
        if let under = path.lastIndex(of: route) { path.removeSubrange((under + 1)...) } else { path.append(route) }
    }

    /// A page has done what it was opened for.
    func close(_ route: MoreRoute) {
        if let at = path.lastIndex(of: route) { path.removeSubrange(at...) }
    }

    /// Leaves the pages of a computer that was removed, and what stood over them.
    func leave(_ computer: UUID) {
        if draft?.computer == computer { draft = nil }
        if let first = path.firstIndex(where: { $0.computer == computer }) { path.removeSubrange(first...) }
    }
}

extension EnvironmentValues {
    /// The stack a page of More stands in.
    @Entry var morePages: MorePages?
}

/// What the More place keeps while another is in front: the row that is
/// open, the pages over it, and what the computers last told.
@MainActor @Observable
final class MorePlace {
    var visibility = NavigationSplitViewVisibility.all
    var column = NavigationSplitViewColumn.sidebar
    private(set) var chosen: MoreRow?
    let pages = MorePages()
    /// A pull request's own pages, over the list of them.
    let pull = ColumnPages()
    /// What was just done, or why it was not, said at the page's foot.
    var said: Said?
    /// Each computer's pull requests by their workspaces, why they did not
    /// come where they did not, and its Moonship's version.
    private(set) var pulls = [UUID: [String: PullNote]]()
    private(set) var refused = [UUID: Refusal]()
    private(set) var versions = [UUID: String]()
    /// What of the computers is behind, and the updates on them.
    let updates = Updates()
    /// The MCP servers of the computers, and those on their way to another.
    let servers = McpServers()
    /// The computer that Updates was opened for, until its card is in sight.
    var sought: UUID?

    init() {
        updates.heard = { [weak self] host, version in
            if self?.versions[host] != version { self?.versions[host] = version }
        }
    }

    /// Opens a row on its first page, or on one of the pages under it: over
    /// the list, or beside it.
    func open(_ row: MoreRow, _ routes: [MoreRoute] = []) {
        if chosen != row { said = nil }
        chosen = row
        pages.path = routes
        pull.pages = []
        column = .detail
    }

    func say(_ words: String) { withAnimation(.snappy) { said = Said(words) } }

    /// Nothing here is about a computer that was removed.
    func leave(_ computer: UUID) {
        pages.leave(computer)
        if pull.pages.contains(where: { $0.computer == computer }) { pull.pages = [] }
        (pulls[computer], refused[computer], versions[computer]) = (nil, nil, nil)
        updates.leave(computer)
        servers.leave(computer)
    }

    /// The Terminal that a pull request's pages stand on is closed: they go on
    /// on another of its workspace. Where none is left the list is in front.
    func goOn(from closed: WorkRoute, on host: Computer) {
        guard pull.pages.first == closed, host.terminals[closed.terminal] == nil else { return }
        if let next = host.projects.neighbour(of: closed.terminal, on: host) {
            pull.pages = pull.pages.map { WorkRoute($0.page, next, on: host, in: $0.repository) }
        } else {
            pull.pages = []
        }
    }

    /// Reads what a computer's own notes say of its pull requests, never
    /// GitHub, and which Moonship it runs; and once which MCP servers it has.
    func read(_ host: Computer) async {
        guard host.canInteract else { return }
        if host.readsPulls {
            switch await host.projectAnswer(["pulls"]) {
            case .success(let answer):
                pulls[host.id] = PullNote.list(answer)
                refused[host.id] = nil
            case .failure(let why):
                // Asked while it went away: the row of the computer says that.
                if host.canInteract { refused[host.id] = why }
            }
        }
        if let version = await host.coreVersion() {
            versions[host.id] = version
            updates.runs(version, on: host)
        }
        await servers.readFirst(host)
    }

    /// The open pull requests of a computer's workspaces, the newest first;
    /// nil until they were read.
    func open(on host: Computer) -> [PullNote]? {
        pulls[host.id].map { notes in
            notes.values.filter { $0.state == "open" || $0.state == "draft" }.sorted {
                ($0.number, $0.workspace) > ($1.number, $1.workspace)
            }
        }
    }
}

extension Fleet {
    /// Opens one of More's rows, or a page under it, from anywhere.
    func openMore(_ row: MoreRow, _ routes: MoreRoute...) {
        morePlace.open(row, routes)
        panel = nil
        homeTab = .more
    }

    /// Opens Updates from a sentence that says a computer is to be updated.
    func openUpdates(of host: Computer?) {
        morePlace.sought = host?.id
        openMore(.updates)
    }

    /// The computers that run Moonship, whose work More lists.
    var moonships: [Computer] { computers.filter { $0.profile.mode == .moonship } }
}

/// More: its rows, and the page of the one chosen.
struct MorePage: View {
    var hinge: CGFloat?
    @Environment(Fleet.self) private var fleet
    @Environment(\.scenePhase) private var phase
    @Environment(\.horizontalSizeClass) private var size
    @State private var seen = false
    /// The list is in sight; and the system said it was, before it was.
    @State private var listed = false
    @State private var leaving = false

    private struct Reading: Equatable {
        let seen: Bool
        let hosts: [UUID]
    }
    /// Those whose projects have come: only then is it known what they tell.
    private var hosts: [Computer] {
        fleet.moonships.filter { $0.canInteract && $0.projects.catalog != nil }
    }
    /// The list or the page: which is in front on a narrow screen. As the
    /// last page over another is left, the system says that the list is, though
    /// it is the page under it: that is believed once the list is in sight.
    private var column: Binding<NavigationSplitViewColumn> {
        let place = fleet.morePlace
        return Binding(
            get: { place.column },
            set: { next in
                if next == .sidebar, fleet.expanded || !listed {
                    leaving = !fleet.expanded
                } else {
                    place.column = next
                }
            })
    }
    /// A pull request's page, or one with its main action at its foot, stands
    /// alone on a narrow screen: the places go while it is in front.
    private var alone: Bool {
        let place = fleet.morePlace
        guard size == .compact, place.column == .detail else { return false }
        guard place.chosen != .pulls else { return !place.pull.pages.isEmpty }
        guard let route = place.pages.path.last, let host = fleet.computers.first(where: { $0.id == route.computer })
        else { return false }
        return route.acts(on: host)
    }
    /// The first page of a pull request, once the Terminal it stands on is closed.
    private var closed: WorkRoute? {
        guard let route = fleet.morePlace.pull.pages.first,
            let host = fleet.computers.first(where: { $0.id == route.computer }), host.terminals[route.terminal] == nil
        else { return nil }
        return route
    }

    var body: some View {
        @Bindable var place = fleet.morePlace
        @Bindable var pull = place.pull
        PlaceSplit(visibility: $place.visibility, column: column, hinge: hinge) {
            MoreList()
                .onAppear {
                    listed = true
                    guard leaving else { return }
                    leaving = false
                    if !fleet.expanded { place.column = .sidebar }
                }
                .onDisappear { listed = false }
        } detail: {
            switch place.chosen {
            case nil:
                NavigationStack { ContentUnavailableView("Choose a row", systemImage: HomeTab.more.symbol) }
            case .pulls?:
                // What a pull request's rows open stays over it here.
                NavigationStack(path: $pull.pages) {
                    PullsPage().onAppear { leaving = false }.opensWorkPages(in: pull)
                }
            case let row?:
                MoreStack(pages: place.pages) { MoreFirstPage(row: row).onAppear { leaving = false } }.id(row)
            }
        }
        // Said of the whole place, which is heard before its pages: a Duo's
        // column does not hear one that stands over another. And said a turn
        // after the place came: said with it, it is lost at times.
        .toolbarVisibility(alone && seen ? .hidden : .automatic, for: .tabBar)
        .onAppear { Task { seen = true } }
        .onDisappear { Task { seen = false } }
        .onChange(of: closed) { _, route in
            guard let route, let host = fleet.computers.first(where: { $0.id == route.computer }) else { return }
            // Once the workspaces are arranged without it.
            Task { fleet.morePlace.goOn(from: route, on: host) }
        }
        // Read again while the place is seen: checks end by themselves.
        .task(id: Reading(seen: seen && phase == .active, hosts: hosts.map(\.id))) {
            guard seen && phase == .active else { return }
            let (place, hosts) = (fleet.morePlace, hosts)
            while !Task.isCancelled {
                await withDiscardingTaskGroup { group in
                    for host in hosts { group.addTask { await place.read(host) } }
                }
                try? await Task.sleep(for: .seconds(30))
            }
        }
    }
}

// MARK: - The list

private struct MoreList: View {
    @Environment(Fleet.self) private var fleet

    var body: some View {
        List {
            Section {
                row(.pulls, count(pulls))
                row(.projects, count(projects))
            }
            Section {
                row(.computers, computers)
                row(.usage)
                row(.updates, needs.map { Text($0, format: .number) }, below: goes)
                if fleet.morePlace.servers.known(fleet.moonships) { row(.mcp, count(servers)) }
            }
            Section { row(.settings) }
        }
        .accessibilityIdentifier("more-page")
        .navigationTitle("More").navigationBarTitleDisplayMode(.inline)
    }

    /// How many are open; nil while no computer told of any.
    private var pulls: Int? {
        let told = fleet.moonships.compactMap { fleet.morePlace.open(on: $0)?.count }
        return told.isEmpty ? nil : told.reduce(0, +)
    }

    private var projects: Int? {
        let told = fleet.moonships.compactMap { host in
            let known = host.projects.told.count { $0.primary != nil }
            return known > 0 || host.projects.catalog != nil ? known : nil
        }
        return told.isEmpty ? nil : told.reduce(0, +)
    }

    /// The one there is by its name, and how it stands where that asks for
    /// something; several by their number.
    private var computers: Text {
        guard let lone = fleet.computers.first, fleet.computers.count == 1 else {
            return Text(fleet.computers.count, format: .number)
        }
        return Text(verbatim: lone.online ? lone.profile.name : ComputerStand(lone).short)
    }

    /// How many things need the person on all of them; nil where none does.
    private var needs: Int? {
        let needs = fleet.morePlace.updates.needs(fleet.moonships)
        return needs > 0 ? needs : nil
    }

    private var servers: Int { fleet.morePlace.servers.names(fleet.moonships).count }

    /// That nobody has to look there.
    private var goes: Text? {
        fleet.morePlace.updates.goByThemselves(fleet.moonships) ? Text("Everything updates by itself") : nil
    }

    private func count(_ number: Int?) -> Text? { number.map { Text($0, format: .number) } }

    private func row(_ row: MoreRow, _ detail: Text? = nil, below: Text? = nil) -> some View {
        let place = fleet.morePlace
        let lit = fleet.expanded && place.chosen == row
        return Button {
            place.open(row)
        } label: {
            MoreRowFace(symbol: row.symbol, title: Text(row.title), detail: detail, below: below)
                .transformEnvironment(\.wordsGround) { if lit { $0 = .chosen } }
        }
        .buttonStyle(.plain)
        // On cards the row keeps the system's own ground, which also answers a touch.
        .listRowBackground(fleet.expanded ? RowFace(lit: lit, corner: 26, inset: 0) : nil)
        .accessibilityAddTraits(lit ? .isSelected : [])
        .accessibilityIdentifier(row == .settings ? "list-settings" : "more-" + row.rawValue)
    }
}

/// A sign, a name, and what it says at the end; at the largest sizes the
/// name has the whole row, in one line that gets smaller where a word would
/// break within itself, and what it says stands under it.
struct MoreRowFace: View {
    let symbol: String
    let title: Text
    var detail: Text?
    /// A sentence, which has no room beside the name.
    var below: Text?
    @Environment(\.dynamicTypeSize) private var type

    var body: some View {
        let layout =
            type.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 2)) : AnyLayout(HStackLayout(spacing: 12))
        layout {
            if !type.isAccessibilitySize {
                Image(systemName: symbol).foregroundStyle(Ink.secondary).frame(width: 26).accessibilityHidden(true)
            }
            // The name is whole before what it says has its room: in a narrow column "Computers" broke within itself.
            VStack(alignment: .leading, spacing: 2) {
                title.lineLimit(type.isAccessibilitySize ? 1 : nil)
                    .minimumScaleFactor(type.isAccessibilitySize ? 0.5 : 1)
                below?.font(.subheadline).foregroundStyle(Ink.secondary)
            }
            .layoutPriority(1)
            if !type.isAccessibilitySize { Spacer(minLength: 0) }
            detail?.foregroundStyle(Ink.secondary).monospacedDigit()
                .lineLimit(type.isAccessibilitySize ? 2 : 1).minimumScaleFactor(0.85)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .contentShape(.rect)
        .accessibilityElement(children: .combine)
    }
}

// MARK: - Its pages

/// A page of More with the pages it opens over itself.
struct MoreStack<First: View>: View {
    @Bindable var pages: MorePages
    @ViewBuilder let first: First

    var body: some View {
        NavigationStack(path: $pages.path) {
            // Said of each page: on a narrow screen those over the first stand
            // in the list's stack, and hear nothing said of this one.
            first.modifier(PageOfMore(pages: pages)).navigationDestination(for: MoreRoute.self) {
                MoreRoutePage(route: $0).modifier(PageOfMore(pages: pages))
            }
        }
    }
}

/// What each page is told: its stack, how its values are written, and the
/// ground it has where the stack stands in a sheet.
private struct PageOfMore: ViewModifier {
    let pages: MorePages

    func body(content: Content) -> some View {
        content.environment(\.morePages, pages).labeledContentStyle(ValueRow()).sheetPage()
    }
}

/// The page a row of More opens.
struct MoreFirstPage: View {
    let row: MoreRow

    var body: some View {
        switch row {
        case .pulls: PullsPage()
        case .projects: ProjectsPage()
        case .computers: ComputersPage()
        case .usage: UsagePage()
        case .updates: UpdatesPage()
        case .mcp: McpServersPage()
        case .settings: SettingsPage()
        }
    }
}

/// What a route opens.
private struct MoreRoutePage: View {
    let route: MoreRoute
    @Environment(\.morePages) private var pages

    var body: some View {
        page.environment(\.pushedPage, true)
    }

    @ViewBuilder private var page: some View {
        switch route {
        case .computer(let id): OfComputer(id: id) { ComputerPage(host: $0) }
        case .address(let id): OfComputer(id: id) { ComputerEditor($0, draft: pages?.draft) }
        case .signIn(let id): OfComputer(id: id) { SignIn(computer: $0) { pages?.close(route) } }
        case .why(let id): OfComputer(id: id) { WhyPage(host: $0) }
        case .direct(let id): OfComputer(id: id) { DirectSettings(host: $0) }
        case .history(let id): OfComputer(id: id) { ConnectionHistory(host: $0) }
        case .pageProfiles(let id): OfComputer(id: id) { PageProfilesPage(host: $0) }
        case .pageProfile(let id, let profile): OfComputer(id: id) { PageProfilePage(host: $0, id: profile) }
        case .tailscale: TailnetPage()
        case .updates(let id): UpdatesPage(sought: id)
        case .diagnostics: DiagnosticsPage()
        case .report: DiagnosticsReport()
        case .colours: ColoursPage()
        case .talk: HeardByPage().navigationTitle("Talk Instead of Typing").navigationBarTitleDisplayMode(.inline)
        case .alerts: AlertsPage()
        case .keptChats: KeptChatsPage()
        case .keys: KeyBarPage()
        case .keyGroup(let group): KeyGroupPage(group: group)
        case .news: NewsPage()
        case .notes: ReleaseNotesPage()
        case .acknowledgements: Acknowledgements()
        }
    }
}

/// A page about one computer. It leaves with its computer, also where that
/// was removed in another window; it keeps its words as it goes. In the place
/// of another computer's page it begins anew: a stack would hand on what that
/// one had read and written.
struct OfComputer<Page: View>: View {
    let id: UUID
    @ViewBuilder let page: (Computer) -> Page
    @Environment(Fleet.self) private var fleet
    @Environment(\.morePages) private var pages
    @State private var last: Computer?

    var body: some View {
        let host = fleet.computers.first { $0.id == id }
        Group {
            if let shown = host ?? last {
                page(shown).id(ObjectIdentifier(shown))
            } else {
                ContentUnavailableView("This computer was removed", systemImage: MoreRow.computers.symbol)
            }
        }
        .onChange(of: host.map(ObjectIdentifier.init), initial: true) { before, _ in
            if let host { last = host } else if before != nil { pages?.leave(id) }
        }
    }
}

/// One of More's pages as a sheet, with the pages it opens: where the window
/// has no places yet, or where a computer needs its person before it connects.
struct MoreSheet: View {
    enum First: Equatable {
        case row(MoreRow)
        case computer(UUID)
    }

    let first: First
    /// It was opened because the computer was not reached.
    @State private var waits = false
    @Environment(Fleet.self) private var fleet
    private var pages: MorePages { fleet.forms.pages }

    var body: some View {
        MoreStack(pages: pages) {
            Group {
                switch first {
                case .row(let row): MoreFirstPage(row: row)
                case .computer(let id): OfComputer(id: id) { ComputerPage(host: $0) }
                }
            }
            .closesSheet()
        }
        .overlay(alignment: .top) { NetworkNews(seen: true).padding(.horizontal, 10).padding(.top, 6) }
        .addsOver()
        .wholeSheet(!pages.path.isEmpty)
        .onAppear { waits = !reached }
        // What was asked here is answered once its computer is reached, or
        // gone: but not over what is being written.
        .onChange(of: reached) { _, reached in if reached && waits && !writing { fleet.panel = nil } }
    }

    private var writing: Bool {
        guard case .computer(let id) = first else { return false }
        return pages.draft != nil || fleet.forms[.direct(id)] != nil || fleet.adding.over
    }

    private var reached: Bool {
        guard case .computer(let id) = first else { return false }
        return fleet.computers.first { $0.id == id }?.online ?? true
    }
}
