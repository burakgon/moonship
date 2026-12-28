import MoonshipBridge
import SwiftUI

/// A page of the work, pushed over the session it was opened from: what the
/// workspace changed, its branch's pull request, a folder of the computer, and
/// what each of them opens.
enum WorkPage: Hashable {
    /// What the workspace changed, and what comes next for it.
    case changes
    /// The branches to switch to.
    case branches
    /// The files of one commit.
    case commit(ReviewRevision)
    /// What one turn of a chat changed.
    case turn(TurnShown)
    /// One file's changes: as the folder is now, in a commit or in a turn.
    case diff(String, of: ReviewRevision?)
    /// The notes written on the changes, to send to the agent.
    case notes
    /// What a hook printed that refused a commit.
    case refusal
    /// The branch's pull request, and what its rows open.
    case pull
    case pullFiles
    case pullFile(String, line: Int?, old: Bool? = nil)
    case pullCommits
    case pullChecks
    case pullCheck(String)
    case pullThread(String)
    /// A folder's files, by the path it was asked for.
    case folder(String)
    /// A file open to read and to change (`FilesModel.opened`).
    case file(UUID)
    /// What a chat is and has used, at one of its parts.
    case about(ChatAboutPart?)
    /// The sub-agents of a chat: those at work, and their types.
    case agents
    /// What one of them was given, said and did.
    case helper(ChatWithin)
    /// A conversation in no project goes on in one.
    case project
    /// Those that were given the same task as the agent of this Terminal, beside each other.
    case abreast
    /// A page that an agent drew into its answer, large.
    case visual(DrawnPage)

    /// The tool of a wide screen's column that shows the same.
    var tool: InspectorTool? {
        switch self {
        case .visual: .about
        case .changes, .turn, .diff: .changes
        case .pull: .pull
        case .folder: .files
        case .about, .agents, .helper: .about
        default: nil
        }
    }
}

/// What was asked for of About where a wide screen's column shows it: one of
/// its parts, or a page over it. Asked for once more, it is shown once more.
struct AboutAsked: Hashable {
    var terminal: TerminalID?
    var page = WorkPage.about(nil)
    private let id = UUID()

    /// The part About opens at.
    func part(of terminal: TerminalID) -> ChatAboutPart? {
        if self.terminal == terminal, case .about(let part) = page { part } else { nil }
    }

    /// The page over it.
    func over(_ terminal: TerminalID) -> WorkPage? {
        if case .about = page { return nil }
        return self.terminal == terminal ? page : nil
    }
}

/// The changes of one file or of one turn that were asked for where a wide
/// screen's column shows Changes: they stand over those. Asked for once more,
/// they are shown once more.
struct DiffAsked: Hashable {
    /// Nothing where Changes themselves were asked for.
    var page: WorkRoute?
    private let id = UUID()

    init(_ page: WorkRoute? = nil) { self.page = page }

    func over(_ terminal: TerminalID) -> WorkRoute? { page?.terminal == terminal ? page : nil }
}

/// Of which repository the pull request was asked for where a wide screen's
/// column shows it: over that of the chosen one. Asked for once more, it is
/// shown once more.
struct PullAsked: Hashable {
    var terminal: TerminalID?
    var repository: Data?
    private let id = UUID()

    /// The one whose request stands over that of `shown`, which the column
    /// has by itself.
    func over(_ terminal: TerminalID, showing shown: Data?) -> Data? {
        self.terminal == terminal && repository != shown ? repository : nil
    }
}

/// A page and the Terminal it is about, so that it never turns to another's.
struct WorkRoute: Hashable {
    let computer: UUID
    let terminal: TerminalID
    let page: WorkPage
    /// Which of the workspace's Git repositories it is about, where that has
    /// several. A page that names none is about the one chosen in Changes.
    let repository: Data?

    @MainActor init(_ page: WorkPage, _ terminal: Terminal, on host: Computer, in repository: Data? = nil) {
        self.init(page, terminal.id, on: host, in: repository)
    }

    @MainActor init(_ page: WorkPage, _ terminal: TerminalID, on host: Computer, in repository: Data? = nil) {
        computer = host.id
        self.terminal = terminal
        self.page = page
        self.repository = repository
    }
}

extension Fleet {
    /// The pages open over the session in front; none of another session's.
    /// They stand in the window's state, so that folding the device or
    /// turning it leaves them open. While new work stands in the session's
    /// place they wait under it.
    var openPages: [WorkRoute] {
        get {
            guard !newWork, let first = pages.first, first.computer == focused, first.terminal == current?.selected
            else { return [] }
            return pages
        }
        set { if !newWork { pages = newValue } }
    }

    /// A page stands over the session in front: one of these, or a chat's About.
    var pageStands: Bool {
        if !openPages.isEmpty { return true }
        guard let terminal = currentTerminal, terminal.showsChatView else { return false }
        return terminal.chatFeed().sheet?.page == true
    }

    /// The person can read the session in front: the app is in front and
    /// open, and nothing lies over that session, be it the list, a page, a
    /// sheet or a question.
    var sessionInSight: Bool {
        guard acceptsNavigation, showsDetail, openPages.isEmpty, panel == nil, picker.source == nil, link == nil,
            losing == nil, formQuestion == nil, notice == nil, current?.notice == nil
        else { return false }
        guard let terminal = currentTerminal, let chat = terminal.openChat,
            chat.sheet != nil || chat.looking != nil || chat.rewinding != nil || chat.settingUp != nil
        else { return true }
        // What its chat has open lies there only while the chat does.
        return !terminal.showsChatView
    }

    /// Opens a page over its session, with that session in front. Where a
    /// wide screen's column can show it, it stands there instead.
    func open(_ page: WorkPage, of terminal: TerminalID, on host: Computer, in repository: Data? = nil) {
        if current !== host || host.selected != terminal || !showsDetail { select(host, terminal) }
        guard host.selected == terminal else { return }
        if pagesInColumn, let tool = page.tool {
            host.inspectorTool = tool
            if tool == .changes {
                let route = WorkRoute(page, terminal, on: host, in: repository)
                host.diffAsked = DiffAsked(page == .changes ? nil : route)
            }
            if tool == .about { host.aboutAsked = AboutAsked(terminal: terminal, page: page) }
            if tool == .pull { host.pullAsked = PullAsked(terminal: terminal, repository: repository) }
            Preferences.shared.column = true
        } else {
            pages = [WorkRoute(page, terminal, on: host, in: repository)]
        }
    }

    /// Puts the pages away: the session is in front again.
    func closePages() { if !pages.isEmpty { pages = [] } }
}

/// The pages open in the column of a wide screen, over what it shows.
@MainActor @Observable
final class ColumnPages {
    var pages: [WorkRoute]
    init(_ pages: [WorkRoute] = []) { self.pages = pages }
}

extension EnvironmentValues {
    /// The column a page stands in; none for one that stands over its session.
    @Entry var columnPages: ColumnPages?
}

/// The stack a page stands in: opens another over it, or puts them all away.
@MainActor @propertyWrapper
struct PageStack: DynamicProperty {
    @Environment(Fleet.self) private var fleet
    @Environment(\.columnPages) private var column

    nonisolated init() {}

    var wrappedValue: PageStack { self }

    func open(_ route: WorkRoute) {
        if let column { column.pages.append(route) } else { fleet.openPages.append(route) }
    }

    /// It stands beside its session, not over it.
    var beside: Bool { column != nil }

    /// Whether a page is the one in front.
    func shows(_ route: WorkRoute) -> Bool { (column?.pages ?? fleet.openPages).last == route }

    /// Leaves the page in front, once.
    func back(from route: WorkRoute) {
        if let column {
            if column.pages.last == route { column.pages.removeLast() }
        } else if fleet.openPages.last == route {
            fleet.pages.removeLast()
        }
    }

    /// Leads to another page like this one: back, where this one was opened
    /// from it.
    func go(to next: WorkRoute, from route: WorkRoute) {
        if (column?.pages ?? fleet.openPages).dropLast().last == next { back(from: route) } else { open(next) }
    }

    /// Puts another page in the place of the one in front.
    func replace(_ route: WorkRoute, with next: WorkRoute) {
        if let column {
            if column.pages.last == route { column.pages[column.pages.count - 1] = next }
        } else if fleet.openPages.last == route {
            fleet.pages[fleet.pages.count - 1] = next
        }
    }

    /// The session is in front again. The column stands beside it: there
    /// what is open stays.
    func close() {
        if column == nil { fleet.closePages() }
    }
}

/// What a route opens, or what to say where its session has gone.
struct WorkPageView: View {
    let route: WorkRoute
    @Environment(Fleet.self) private var fleet

    var body: some View {
        Group {
            if let host = fleet.computers.first(where: { $0.id == route.computer }),
                let terminal = host.terminals[route.terminal]
            {
                let one = route.repository
                switch route.page {
                case .changes: ChangesView(host: host, terminal: terminal)
                case .branches: BranchesPage(host: host, terminal: terminal, repository: one)
                case .commit(let commit): CommitPage(host: host, terminal: terminal, repository: one, commit: commit)
                case .turn(let turn): TurnPage(host: host, terminal: terminal, turn: turn)
                case .diff(let path, let commit):
                    PatchView(host: host, terminal: terminal, repository: one, path: path, version: commit)
                case .notes: ReviewNotes(host: host, terminal: terminal)
                case .refusal: HookRefusalPage(host: host, terminal: terminal, repository: one)
                case .pull: PullRequestPage(host: host, terminal: terminal, repository: one)
                case .pullFiles: PullFilesPage(host: host, terminal: terminal, repository: one)
                case .pullFile(let path, let line, let old):
                    PullFileView(host: host, terminal: terminal, repository: one, path: path, line: line, old: old)
                        .id(path)
                case .pullCommits: PullCommitsPage(host: host, terminal: terminal, repository: one)
                case .pullChecks: PullChecksPage(host: host, terminal: terminal, repository: one)
                case .pullCheck(let check):
                    PullCheckPage(host: host, terminal: terminal, repository: one, check: check)
                case .pullThread(let thread):
                    PullThreadPage(host: host, terminal: terminal, repository: one, thread: thread)
                case .folder(let path): FolderPage(host: host, terminal: terminal, asked: path)
                case .file(let id): FilePage(host: host, terminal: terminal, id: id)
                case .about(let part):
                    ChatAboutPage(host: host, terminal: terminal, feed: terminal.chatFeed(), at: part)
                case .agents: ChatAgentsPage(host: host, terminal: terminal, feed: terminal.chatFeed())
                case .helper(let place):
                    ChatHelperPage(host: host, terminal: terminal, chat: terminal.chatFeed(), place: place).id(place)
                case .project: TurnIntoProject(host: host, terminal: terminal)
                case .abreast: AbreastPage(host: host, terminal: terminal)
                case .visual(let page): ChatVisualPage(host: host, terminal: terminal, page: page)
                }
            } else {
                ContentUnavailableView("This session is no longer available", systemImage: "apple.terminal")
            }
        }
        .environment(\.onSystemGround, true)
        // A small screen gives a page the title's room as it is scrolled. On a
        // large one the title stays, also when the device opens meanwhile.
        .toolbarMinimizationBehavior(fleet.expanded ? .never : .automatic, for: .navigationBar)
        .hidesPlaces()
    }
}

extension View {
    /// The pages a stack can push over what it shows. `column`: those of the
    /// stack itself, not the session's. Said of the pages, too: on a narrow
    /// screen they stand in the list's stack, and hear nothing said of theirs.
    func opensWorkPages(in column: ColumnPages? = nil) -> some View {
        navigationDestination(for: WorkRoute.self) { route in
            WorkPageView(route: route).transformEnvironment(\.columnPages) { if let column { $0 = column } }
        }
    }
}
