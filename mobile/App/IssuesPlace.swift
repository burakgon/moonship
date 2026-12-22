import MoonshipBridge
import SwiftUI

/// What the Issues place keeps while another is in front: whose issues it
/// shows and which of them, the one that is open, and what is being written.
@MainActor @Observable
final class IssuesPlace {
    var visibility = NavigationSplitViewVisibility.all
    var column = NavigationSplitViewColumn.sidebar
    var filter = IssueFilter()
    var chosen: IssueAt?
    let writing: IssueWriting
    private(set) var project: IssueProject?
    /// The person chose the project: no other is taken in its stead. The
    /// phone keeps it.
    private(set) var picked = false
    /// Those their computers found on no GitHub.
    private var off = Set<IssueProject>()
    fileprivate var said: Said?
    fileprivate var about: IssueAt?
    @ObservationIgnored private var books = [IssueProject: IssueBook]()
    @ObservationIgnored private let store: UserDefaults
    private static let key = "issues-project"

    init(store: UserDefaults = .standard) {
        self.store = store
        writing = IssueWriting(store: store)
        project = store.data(forKey: Self.key).flatMap { try? JSONDecoder().decode(IssueProject.self, from: $0) }
        picked = project != nil
    }

    func book(_ project: IssueProject) -> IssueBook {
        if let book = books[project] { return book }
        let book = IssueBook(root: project.root)
        books[project] = book
        return book
    }

    /// The issues of a project the person chose.
    func show(_ project: IssueProject) {
        turn(to: project)
        picked = true
        store.set(try? JSONEncoder().encode(project), forKey: Self.key)
    }

    private func turn(to project: IssueProject?) {
        guard self.project != project else { return }
        self.project = project
        // Labels are a project's own, and so is the issue that is open.
        filter.label = nil
        if chosen?.project != project { chosen = nil }
    }

    /// Where no project was chosen, the one of the workspace in front, else
    /// the first; one that is not on GitHub is passed over. `told`: the
    /// projects of a computer are known, or it is no longer there.
    func settle(among all: [IssueProject], front: IssueProject?, told: (UUID) -> Bool) {
        if let project, picked || !off.contains(project), all.contains(project) || !told(project.computer) { return }
        picked = false
        let offered = [front].compactMap { $0 }.filter(all.contains) + all
        turn(to: offered.first { !off.contains($0) } ?? offered.first)
    }

    /// Its computer found it on no GitHub.
    func leave(_ project: IssueProject) { off.insert(project) }
    func offGitHub(_ project: IssueProject) -> Bool { off.contains(project) }

    /// Says what was done to an issue, or why it was not: on its page where
    /// that is in sight, else at the list's foot.
    func say(_ words: String, about issue: IssueAt?) {
        withAnimation(.snappy) {
            about = issue
            said = Said(words)
        }
    }
}

extension Fleet {
    /// Every project in Git of the computers that list their issues.
    var issueProjects: [IssueProject] {
        computers.filter { $0.profile.mode == .moonship }.flatMap { host in
            host.projects.groups.compactMap { group in
                guard let item = group.primary, item.isGit else { return nil }
                return IssueProject(computer: host.id, root: item.root)
            }
        }
    }

    /// Its name, with its computer's where there are several.
    func issueProjectName(_ project: IssueProject, alone: Bool = false) -> String {
        let host = computers.first { $0.id == project.computer }
        let group = host?.projects.groups.first { $0.primary?.root == project.root }
        let name = ReviewSource.visible(
            group.flatMap { host?.projects.projectName($0) } ?? (project.root as NSString).lastPathComponent)
        guard !alone, let host, computers.count(where: { $0.profile.mode == .moonship }) > 1 else { return name }
        return name + " · " + computerName(host)
    }

    /// The issues of the project at `root`, in their place.
    func openIssues(of root: String, on host: Computer) {
        issuesPlace.show(IssueProject(computer: host.id, root: root))
        issuesPlace.column = .sidebar
        panel = nil
        homeTab = .issues
    }

    /// An issue's page, over its place's list or beside it.
    func openIssue(_ at: IssueAt) {
        issuesPlace.show(at.project)
        issuesPlace.chosen = at
        issuesPlace.column = .detail
        panel = nil
        homeTab = .issues
    }

    fileprivate func settleIssues() {
        let front = current.flatMap { host in
            host.projects.row(for: host.selected)?.workspace.map { IssueProject(computer: host.id, root: $0.root) }
        }
        issuesPlace.settle(among: issueProjects, front: front) { id in
            guard let host = computers.first(where: { $0.id == id }) else { return true }
            return host.projects.catalog != nil
        }
    }

    /// Reads the list that shows, and what programs drafted for it.
    fileprivate func readIssues(whole: Bool = false) async {
        let place = issuesPlace
        guard let project = place.project, let host = computers.first(where: { $0.id == project.computer }),
            host.canInteract
        else { return }
        let book = place.book(project)
        let ask = host.projectAnswer
        async let drafts: Void = {
            await place.writing.sweep(project.computer, ask)
            await book.readDrafts(ask)
        }()
        await book.read(place.filter, whole: whole, ask)
        if book.refusal?.words == IssueWords.noRepository {
            place.leave(project)
            settleIssues()
        }
        await drafts
    }

    /// New Workspace with an issue's words in its field, and its pictures,
    /// which the phone fetches as the window does: the title names the
    /// workspace and its branch, the last line closes the issue. Nothing
    /// opens where the person went on to something else meanwhile.
    fileprivate func startWorkspace(with issue: Issue, in project: IssueProject) async {
        let files = await IssuePictures.fetch(issue.pictureAddresses)
        guard !Task.isCancelled, homeTab == .issues, panel == nil, issuesPlace.writing.sheet == nil,
            let host = computers.first(where: { $0.id == project.computer }),
            let item = host.projects.groups.first(where: { $0.primary?.root == project.root })?.primary
        else { return }
        startWork(on: host, in: item, with: issue.firstWords, files: files)
    }
}

/// Issues: a project's issues on GitHub, and the page of the one chosen.
struct IssuesPage: View {
    var hinge: CGFloat?
    @Environment(Fleet.self) private var fleet
    @Environment(\.scenePhase) private var phase
    @State private var seen = false

    private struct Asking: Equatable {
        let project: IssueProject?
        let filter: IssueFilter
        let seen, reached: Bool
    }

    var body: some View {
        @Bindable var place = fleet.issuesPlace
        @Bindable var writing = place.writing
        let host = fleet.computers.first { $0.id == place.project?.computer }
        PlaceSplit(visibility: $place.visibility, column: $place.column, hinge: hinge) {
            IssuesList()
        } detail: {
            NavigationStack {
                if let at = place.chosen, let host = fleet.computers.first(where: { $0.id == at.project.computer }) {
                    IssuePage(host: host, at: at).id(at).hidesPlaces(inFront: place.column == .detail)
                } else {
                    ContentUnavailableView("Choose an issue", systemImage: HomeTab.issues.symbol)
                }
            }
        }
        // Kept by the fleet, as the task's form is; another place that comes
        // in front puts it away, with its words kept.
        .sheet(item: $writing.sheet) { sheet in
            switch sheet {
            case .issue: IssueFormSheet()
            case .comment(let at): IssueCommentSheet(at: at)
            }
        }
        .onChange(of: fleet.homeTab) { _, tab in if tab != .issues { writing.sheet = nil } }
        .onAppear { seen = true }
        .onDisappear { seen = false }
        .onChange(of: Told(projects: fleet.issueProjects, seen: seen), initial: true) {
            if seen { fleet.settleIssues() }
        }
        .task(
            id: Asking(
                project: place.project, filter: place.filter, seen: seen && phase == .active,
                reached: host?.canInteract == true)
        ) {
            guard seen && phase == .active else { return }
            await fleet.readIssues()
        }
    }

    private struct Told: Equatable {
        let projects: [IssueProject]
        let seen: Bool
    }
}

// MARK: - The list

private struct IssuesList: View {
    @Environment(Fleet.self) private var fleet
    @State private var typed = ""
    /// The issue given to an agent from its row, while its words and its
    /// pictures are on their way.
    @State private var giving: Int?

    private var place: IssuesPlace { fleet.issuesPlace }
    private var hosts: [Computer] { fleet.computers.filter { $0.profile.mode == .moonship } }
    private var host: Computer? {
        place.project.flatMap { project in hosts.first { $0.id == project.computer } }
            ?? (hosts.count == 1 ? hosts.first : nil)
    }
    private var book: IssueBook? { place.project.map { place.book($0) } }
    /// Those of programs show with the open issues, while nothing narrows them.
    private var drafts: [IssueDraft] {
        guard let book, place.filter.state != "closed", !place.filter.narrow else { return [] }
        return book.drafts.filter { !place.writing.dropped($0) }
    }

    var body: some View {
        let issues = book?.listing?.issues ?? []
        let bare = issues.isEmpty && drafts.isEmpty
        let work = place.project.flatMap { host?.issueWork(in: $0.root) } ?? [:]
        // Until the filter chosen now is answered, the rows are of another.
        let late = book.map { $0.filter != place.filter } ?? false
        List {
            if let host, host.online, let why = book?.refusal, !bare {
                NetLine(
                    .failed, text: Text(verbatim: IssueWords.refusal(why.words)), actionTitle: Text("Try Again"),
                    actionID: "issues-again", action: again
                )
                .planeRow()
            }
            ForEach(drafts) { draft in
                Button {
                    if let project = place.project { place.writing.open(draft, in: project) }
                } label: {
                    IssueLine(draft: draft)
                }
                .buttonStyle(.plain).issueRow()
                .accessibilityIdentifier("issue-draft")
            }
            // The drafts are here before GitHub's first answer: they are not all.
            if !bare, host?.online == true, let book, book.listing == nil, book.refusal == nil {
                Text("Reading…").font(.subheadline).foregroundStyle(Ink.secondary).planeRow()
            }
            ForEach(issues) { row($0, work[$0.number]).opacity(late || host?.online == false ? 0.5 : 1) }
            if let book, let listing = book.listing, listing.cursor != nil, !issues.isEmpty { more(book, listing) }
            if place.project == nil, hosts.count > 1 {
                ForEach(hosts.filter { !$0.online }) { AwayLine(host: $0).planeRow() }
            }
        }
        .listStyle(.plain)
        .environment(\.defaultMinListRowHeight, 30)
        .overlay { if bare { emptiness } }
        .accessibilityIdentifier("issues-page")
        .pageFoot { PlaceFoot(lone: host, said: said) }
        .clearTop()
        .navigationTitle("Issues").navigationBarTitleDisplayMode(.inline)
        .navigationSubtitle(Text(verbatim: subtitle))
        .searchable(text: $typed, placement: .navigationBarDrawer(displayMode: .always), prompt: Text("Search"))
        .onSubmit(of: .search) { find() }
        .background { SearchFieldName(id: "issues-search").frame(width: 0, height: 0) }
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) { filters }
            ToolbarItem(placement: .topBarTrailing) {
                Button("New Issue", systemImage: "plus") {
                    if let project = place.project { place.writing.begin(in: project) }
                }
                .disabled(place.project == nil).accessibilityIdentifier("issue-new")
            }
        }
        .refreshable { await fleet.readIssues(whole: true) }
        // GitHub is asked once the person stops typing for a moment.
        .task(id: typed) {
            guard typed.trimmingCharacters(in: .whitespaces) != place.filter.search else { return }
            if !typed.isEmpty { try? await Task.sleep(for: .milliseconds(700)) }
            if !Task.isCancelled { find() }
        }
        .task(id: giving) {
            guard let number = giving, let project = place.project, let host, let book else { return }
            defer { if giving == number { giving = nil } }
            if let view = await book.look(number, host.projectAnswer) {
                await fleet.startWorkspace(with: view.issue, in: project)
            } else if !Task.isCancelled, let why = book.refusals[number] {
                place.say(IssueWords.refusal(why.words), about: IssueAt(project: project, number: number))
            }
        }
        .onAppear { typed = place.filter.search }
    }

    private func find() { place.filter.search = typed.trimmingCharacters(in: .whitespaces) }
    private func again() { Task { await fleet.readIssues() } }

    /// "orbit · Open": whose issues, and which of them.
    private var subtitle: String {
        guard let project = place.project else {
            return host.map { $0.online ? "" : String(localized: $0.state == .dialing ? "Connecting" : "Offline") }
                ?? ""
        }
        let filter = place.filter
        let shows =
            host?.online == false
            ? [String(localized: host?.state == .dialing ? "Connecting" : "Offline")]
            : [Self.state(filter.state), filter.who == "all" ? "" : Self.whose(filter.who), filter.label ?? ""]
        return ([fleet.issueProjectName(project, alone: true)] + shows).filter { !$0.isEmpty }.joined(separator: " · ")
    }

    private static func state(_ state: String) -> String {
        switch state {
        case "closed": String(localized: "Closed")
        case "all": String(localized: "Open and Closed")
        default: String(localized: "issue.open", defaultValue: "Open")
        }
    }

    private static func whose(_ who: String) -> String {
        switch who {
        case "mine": String(localized: "Opened by Me")
        case "assigned": String(localized: "Assigned to Me")
        default: String(localized: "Everyone’s")
        }
    }

    // MARK: The filter

    /// Four rows, each with what it shows now; a row opens its choices. Its
    /// sign is filled while it leaves something out, as the agents' list's.
    private var filters: some View {
        @Bindable var place = place
        let labels = book?.listing?.labels.map(\.name) ?? []
        let on = place.filter.chosen
        return Menu {
            if fleet.issueProjects.count > 1, let project = place.project {
                Menu {
                    projects
                } label: {
                    Text("Project")
                    Text(verbatim: fleet.issueProjectName(project))
                }
            }
            Menu {
                Picker(String(localized: "issues.show", defaultValue: "Show"), selection: $place.filter.state) {
                    ForEach(["open", "closed", "all"], id: \.self) { Text(verbatim: Self.state($0)).tag($0) }
                }
            } label: {
                Text(String(localized: "issues.show", defaultValue: "Show"))
                Text(verbatim: Self.state(place.filter.state))
            }
            Menu {
                Picker("Whose", selection: $place.filter.who) {
                    ForEach(["all", "mine", "assigned"], id: \.self) { Text(verbatim: Self.whose($0)).tag($0) }
                }
            } label: {
                Text("Whose")
                Text(verbatim: Self.whose(place.filter.who))
            }
            if !labels.isEmpty || place.filter.label != nil {
                Menu {
                    Picker("Label", selection: $place.filter.label) {
                        Text("Any Label").tag(String?.none)
                        if let label = place.filter.label, !labels.contains(label) {
                            Text(verbatim: label).tag(String?.some(label))
                        }
                        ForEach(labels, id: \.self) { Text(verbatim: $0).tag(String?.some($0)) }
                    }
                } label: {
                    Text("Label")
                    place.filter.label.map { Text(verbatim: $0) } ?? Text("Any Label")
                }
            }
        } label: {
            Label("Filter", systemImage: on ? "line.3.horizontal.decrease.circle.fill" : "line.3.horizontal.decrease")
        }
        .tint(on ? Brand.blue : nil)
        .disabled(place.project == nil)
        .accessibilityIdentifier("issues-filter")
    }

    private var projects: some View {
        Picker(
            "Project", selection: Binding(get: { place.project }, set: { if let project = $0 { place.show(project) } })
        ) {
            ForEach(fleet.issueProjects, id: \.self) { project in
                Text(verbatim: fleet.issueProjectName(project)).tag(IssueProject?.some(project))
            }
        }
    }

    // MARK: Rows

    private func row(_ issue: Issue, _ work: IssueWork?) -> some View {
        let at = place.project.map { IssueAt(project: $0, number: issue.number) }
        let lit = fleet.expanded && at != nil && place.chosen == at
        return Button {
            place.chosen = at
            place.column = .detail
        } label: {
            IssueLine(issue: issue, work: work, busy: giving == issue.number)
        }
        .buttonStyle(.plain)
        .issueRow(lit: lit)
        .swipeActions(edge: .trailing) {
            if let host, host.canInteract {
                if let work {
                    Button("Open Its Workspace", systemImage: "arrow.right.circle") { fleet.open(work.row, on: host) }
                        .tint(Brand.blue).accessibilityIdentifier("issue-open-workspace")
                } else {
                    Button("Give to an Agent", systemImage: "sparkle") { giving = issue.number }
                        .tint(Brand.blue).disabled(giving != nil).accessibilityIdentifier("issue-give")
                }
            }
        }
        .accessibilityAddTraits(lit ? .isSelected : [])
        .accessibilityIdentifier("issue-\(issue.number)")
    }

    private func more(_ book: IssueBook, _ listing: IssueListing) -> some View {
        Button {
            guard let host else { return }
            Task {
                if let why = await book.more(host.projectAnswer) {
                    place.say(IssueWords.refusal(why.words), about: nil)
                }
            }
        } label: {
            HStack {
                Text("Show More").fontWeight(.medium).foregroundStyle(Brand.blue)
                Spacer(minLength: 8)
                if book.turning {
                    ProgressView().controlSize(.small)
                } else {
                    Text("\(listing.issues.count) of \(listing.count)").foregroundStyle(Ink.secondary).monospacedDigit()
                }
            }
            .font(.subheadline).frame(minHeight: 28).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .disabled(book.turning || host?.canInteract != true || book.filter != place.filter)
        .issueRow()
        .accessibilityIdentifier("issues-more")
    }

    private var said: Binding<Said?> {
        let place = place
        let onPage = place.about != nil && place.about == place.chosen && (fleet.expanded || place.column == .detail)
        return Binding(get: { onPage ? nil : place.said }, set: { place.said = $0 })
    }

    // MARK: Nothing to list

    @ViewBuilder private var emptiness: some View {
        if let host, !host.online {
            // The way to reach it is at the foot.
            if host.state != .dialing {
                ContentUnavailableView("\(fleet.computerName(host)) is offline", systemImage: "wifi.slash")
            }
        } else if let host, let project = place.project, let book {
            if let why = book.refusal {
                refused(why, project, on: host)
            } else if book.listing == nil {
                ProgressView()
            } else if place.filter.narrow {
                ContentUnavailableView {
                    Label("No issue fits these filters", systemImage: "line.3.horizontal.decrease.circle")
                } actions: {
                    // What is searched for is emptied in its own field.
                    if place.filter.who != "all" || place.filter.label != nil {
                        Button("Show All") {
                            place.filter.who = "all"
                            place.filter.label = nil
                        }
                        .accessibilityIdentifier("issues-filter-all")
                    }
                }
            } else {
                ContentUnavailableView {
                    Label(
                        place.filter.state == "open" ? "No open issues" : "No issues here",
                        systemImage: HomeTab.issues.symbol)
                } actions: {
                    if place.filter.state == "open" {
                        Button("New Issue") { place.writing.begin(in: project) }
                            .buttonStyle(.borderedProminent).buttonBorderShape(.capsule).tint(Brand.blue)
                            .accessibilityIdentifier("issue-first")
                    }
                }
            }
        } else if hosts.isEmpty {
            ContentUnavailableView(
                "No open issues", systemImage: HomeTab.issues.symbol,
                description: Text("These come from computers that run Moonship.").foregroundStyle(Ink.secondary))
        } else if hosts.contains(where: { $0.online && $0.projects.catalog == nil && $0.projects.failure == nil }) {
            ProgressView()
        } else if hosts.contains(where: \.online) {
            noProject
        }
        // Else none is reached: each is listed, with the way to it.
    }

    private var noProject: some View {
        ContentUnavailableView(
            "No project on GitHub", systemImage: HomeTab.issues.symbol,
            description: Text("Open a folder of a project on GitHub first: its issues show here.")
                .foregroundStyle(Ink.secondary))
    }

    @ViewBuilder private func refused(_ why: Refusal, _ project: IssueProject, on host: Computer) -> some View {
        if why.words == IssueWords.noRepository {
            if place.picked {
                ContentUnavailableView {
                    Label(
                        "\(fleet.issueProjectName(project, alone: true)) is not on GitHub",
                        systemImage: HomeTab.issues.symbol)
                } description: {
                    Text(verbatim: IssueWords.refusal(why.words)).foregroundStyle(Ink.secondary)
                } actions: {
                    if fleet.issueProjects.count > 1 {
                        Menu("Choose a Project") { projects }.buttonStyle(PlainAnswer())
                            .accessibilityIdentifier("issues-choose-project")
                    }
                }
            } else {
                noProject
            }
        } else {
            // "This computer", in its words, is the one it names.
            ContentUnavailableView {
                Label {
                    why.unanswered
                        ? Text("\(fleet.computerName(host)) did not answer") : Text(verbatim: fleet.computerName(host))
                } icon: {
                    Image(systemName: HomeTab.issues.symbol)
                }
            } description: {
                if !why.unanswered { Text(verbatim: IssueWords.refusal(why.words)).foregroundStyle(Ink.secondary) }
            } actions: {
                Button("Try Again", action: again).accessibilityIdentifier("issues-again")
            }
        }
    }
}

extension View {
    fileprivate func issueRow(lit: Bool = false) -> some View {
        listRowInsets(EdgeInsets(top: 9, leading: Measure.margin, bottom: 9, trailing: Measure.margin))
            .listRowSeparator(.hidden)
            .listRowBackground(RowFace(lit: lit))
    }
}

/// An issue as a row: its title, then its number, whose it is, since when,
/// and its label; or who is at work on it. A program's draft says that it
/// waits to be sent.
private struct IssueLine: View {
    var issue: Issue?
    var draft: IssueDraft?
    var work: IssueWork?
    var busy = false
    @ScaledMetric(relativeTo: .body) private var scale: CGFloat = 1
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        let signs = min(scale, 1.5)
        // Words this large have the row's whole width, under its sign, which
        // stands nearer to them than to the row above.
        let row =
            size.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4))
            : AnyLayout(HStackLayout(alignment: .top, spacing: 12))
        row {
            Group {
                if busy {
                    ProgressView().controlSize(.small)
                } else if let state = work?.state {
                    StatusGlyph(state: state, size: 18 * signs)
                } else {
                    Image(systemName: issue.map(IssueWords.symbol) ?? "circle.dashed").font(.system(size: 17 * signs))
                        .foregroundStyle(.secondary)
                }
            }
            .frame(width: 20 * signs, height: 22 * signs)
            VStack(alignment: .leading, spacing: 4) {
                Text(verbatim: issue?.title ?? draft?.title ?? "").font(.body.weight(.medium))
                    .lineLimit(size.isAccessibilitySize ? 3 : 2)
                if let issue {
                    facts(issue)
                } else if let draft {
                    Text(verbatim: IssueWords.drafted(by: draft.by)).font(.subheadline).foregroundStyle(Ink.waitingText)
                        .lineLimit(size.isAccessibilitySize ? 3 : 2)
                }
            }
            .fixedSize(horizontal: false, vertical: true)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .padding(.vertical, size.isAccessibilitySize ? 8 : 0)
        .contentShape(.rect)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: spoken))
    }

    @ViewBuilder private func facts(_ issue: Issue) -> some View {
        let second = Text(verbatim: IssueWords.second(issue, work: work)).font(.subheadline)
            .foregroundStyle(
                work?.state == .question || work?.state == .limit ? Ink.waitingText : Ink.secondary)
        if size.isAccessibilitySize {
            second.lineLimit(2)
            if !issue.labels.isEmpty { labels(issue.labels) }
        } else if issue.labels.isEmpty {
            second.lineLimit(1)
        } else {
            HelperLine(gap: 6) {
                second.lineLimit(1)
                labels(issue.labels)
            }
        }
    }

    /// Its first label by name, and how many more it has.
    private func labels(_ labels: [IssueLabel]) -> some View {
        HStack(spacing: 4) {
            IssueLabelPill(name: labels[0].name)
            if labels.count > 1 { IssueLabelPill(name: "+\(labels.count - 1)").fixedSize() }
        }
    }

    private var spoken: String {
        guard let issue else {
            return [draft?.title ?? "", IssueWords.drafted(by: draft?.by ?? "")].joined(separator: ", ")
        }
        return
            ([issue.title, IssueWords.state(issue), IssueWords.second(issue, work: work)] + issue.labels.map(\.name))
            .joined(separator: ", ")
    }
}

/// A label by its name.
struct IssueLabelPill: View {
    let name: String

    var body: some View {
        Text(verbatim: name).font(.caption.weight(.medium)).foregroundStyle(Ink.secondary).lineLimit(1)
            .padding(.horizontal, 7).padding(.vertical, 2)
            .background(Plane.field, in: .capsule)
    }
}

// MARK: - The page

/// An issue read whole: its words and what was said since. At its foot it
/// starts a workspace, or leads to the one that works on it.
struct IssuePage: View {
    let host: Computer
    let at: IssueAt
    @Environment(Fleet.self) private var fleet
    @Environment(\.openURL) private var openURL
    /// Start was pressed, and the issue's pictures are on their way.
    @State private var starting = false

    private var place: IssuesPlace { fleet.issuesPlace }
    private var book: IssueBook { place.book(at.project) }

    var body: some View {
        let read = book.reads[at.number]
        let issue = read?.view.issue ?? book.listing?.issues.first { $0.number == at.number }
        let work = host.issueWork(in: at.project.root)[at.number]
        Group {
            if let issue {
                ScrollView {
                    VStack(alignment: .leading, spacing: 14) {
                        if host.online, let why = book.refusals[at.number] {
                            NetLine(
                                .failed, text: Text(verbatim: IssueWords.refusal(why.words)),
                                actionTitle: Text("Try Again"),
                                actionID: "issue-again", action: again)
                        }
                        head(issue, work)
                        if let read {
                            words(read)
                            said(read)
                        } else if book.refusals[at.number] == nil, host.online {
                            ProgressView().frame(maxWidth: .infinity).padding(.top, 24)
                        }
                    }
                    .padding(.horizontal, Measure.margin).padding(.vertical, 12)
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
            } else {
                missing
            }
        }
        .accessibilityIdentifier("issue-page")
        .pageFoot {
            VStack(spacing: 0) {
                PlaceFoot(lone: host, said: saidHere)
                if host.online, let issue { action(issue, work) }
            }
        }
        .navigationTitle(Text(verbatim: "#\(at.number)")).navigationBarTitleDisplayMode(.inline)
        .navigationSubtitle(PlaceFoot.subtitle(host) ?? Text(verbatim: ""))
        .toolbar { if let issue { menu(issue, read?.view, work) } }
        .task(id: host.canInteract) { if host.canInteract { await look() } }
        .task(id: starting) {
            guard starting else { return }
            defer { starting = false }
            // Its words come with its page alone.
            var whole = book.reads[at.number]?.view
            if whole == nil { whole = await book.look(at.number, host.projectAnswer) }
            if let whole { await fleet.startWorkspace(with: whole.issue, in: at.project) }
        }
        .refreshable { await look() }
    }

    private func look() async {
        if let view = await book.look(at.number, host.projectAnswer) { place.writing.settle(view, of: at) }
    }
    private func again() { Task { await look() } }

    private var saidHere: Binding<Said?> {
        let place = place
        return Binding(get: { place.about == at ? place.said : nil }, set: { place.said = $0 })
    }

    @ViewBuilder private var missing: some View {
        if let why = book.refusals[at.number], host.online {
            ContentUnavailableView {
                Label {
                    why.unanswered
                        ? Text("\(fleet.computerName(host)) did not answer") : Text(verbatim: fleet.computerName(host))
                } icon: {
                    Image(systemName: HomeTab.issues.symbol)
                }
            } description: {
                if !why.unanswered { Text(verbatim: IssueWords.refusal(why.words)).foregroundStyle(Ink.secondary) }
            } actions: {
                Button("Try Again", action: again).accessibilityIdentifier("issue-again")
            }
        } else if host.online {
            ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
        } else {
            ContentUnavailableView("\(fleet.computerName(host)) is offline", systemImage: "wifi.slash")
        }
    }

    // MARK: What it says

    @ViewBuilder private func head(_ issue: Issue, _ work: IssueWork?) -> some View {
        Text(verbatim: issue.title).font(.title3.weight(.semibold)).fixedSize(horizontal: false, vertical: true)
            .textSelection(.enabled).accessibilityAddTraits(.isHeader)
        ChipFlow(spacing: 8) {
            HStack(spacing: 4) {
                Image(systemName: IssueWords.symbol(issue)).accessibilityHidden(true)
                Text(verbatim: IssueWords.state(issue))
            }
            .foregroundStyle(IssueWords.ink(issue))
            Text(
                verbatim: [issue.author, IssueWords.ago(issue.created)].filter { !$0.isEmpty }.joined(separator: " · ")
            )
            .foregroundStyle(Ink.secondary)
            ForEach(issue.labels) { IssueLabelPill(name: $0.name) }
        }
        .font(.subheadline)
        let more = [
            issue.assignees.isEmpty ? "" : String(localized: "Assigned to \(issue.assignees.joined(separator: ", "))"),
            issue.milestone.isEmpty ? "" : String(localized: "Milestone: \(issue.milestone)"),
        ].filter { !$0.isEmpty }
        if !more.isEmpty {
            Text(verbatim: more.joined(separator: " · ")).font(.subheadline).foregroundStyle(Ink.secondary)
        }
        if let work, let item = work.row.workspace {
            HStack(spacing: 6) {
                if let state = work.state { StatusGlyph(state: state, size: 16) }
                Text(verbatim: work.says ?? String(localized: "Worked on in \(host.projects.workspaceName(item))"))
            }
            .font(.subheadline)
            .foregroundStyle(work.state == .question || work.state == .limit ? Ink.waitingText : Ink.secondary)
            .accessibilityElement(children: .combine)
        }
    }

    @ViewBuilder private func words(_ read: IssueRead) -> some View {
        let issue = read.view.issue
        if issue.body.allSatisfy(\.isWhitespace) {
            Text("No description.").foregroundStyle(Ink.secondary)
        } else {
            ChatMarkdownView(blocks: read.words).textSelection(.enabled)
        }
        if issue.pictures > 0 { onGitHub }
    }

    private var onGitHub: some View {
        Text("Its pictures show on GitHub.").font(.footnote).foregroundStyle(Ink.secondary)
    }

    @ViewBuilder private func said(_ read: IssueRead) -> some View {
        let issue = read.view.issue
        if issue.said > 0 {
            Rectangle().fill(Plane.line).frame(height: 1)
            HeadingWords("Comments · \(issue.said)")
            if issue.commentCount > 0 {
                (issue.commentCount == 1
                    ? Text("1 earlier comment is on GitHub.")
                    : Text("\(issue.commentCount) earlier comments are on GitHub."))
                    .font(.footnote).foregroundStyle(Ink.secondary)
            }
            ForEach(Array(zip(issue.comments, read.said)), id: \.0.id) { comment, words in
                VStack(alignment: .leading, spacing: 3) {
                    HStack(spacing: 6) {
                        Text(verbatim: comment.author).fontWeight(.semibold)
                        Text(verbatim: IssueWords.age(comment.created)).foregroundStyle(Ink.secondary)
                    }
                    .font(.subheadline).accessibilityElement(children: .combine)
                    ChatMarkdownView(blocks: words).textSelection(.enabled)
                    if comment.pictures > 0 { onGitHub }
                }
            }
        }
    }

    // MARK: What can be done

    @ViewBuilder private func action(_ issue: Issue, _ work: IssueWork?) -> some View {
        if let work {
            MainAction("Open Its Workspace") { fleet.open(work.row, on: host) }.accessibilityIdentifier("issue-open")
        } else {
            MainAction(starting ? "Getting Its Pictures…" : "Start a Workspace", busy: starting) { starting = true }
                .disabled(!host.canInteract).accessibilityIdentifier("issue-start")
        }
    }

    @ToolbarContentBuilder private func menu(_ issue: Issue, _ view: IssueView?, _ work: IssueWork?)
        -> some ToolbarContent
    {
        let reached = host.canInteract && view != nil
        let mine = view.map { book.assigned(issue, to: $0.viewer) } ?? false
        PageMenu {
            Section {
                Button("Write a Comment…", systemImage: "text.bubble") { place.writing.openComment(on: at) }
                    .accessibilityIdentifier("issue-comment-write")
                Button(
                    mine ? "Unassign Me" : "Assign to Me",
                    systemImage: mine ? "person.badge.minus" : "person.badge.plus"
                ) {
                    act(.assign(!mine))
                }
                .disabled(!reached).accessibilityIdentifier("issue-assign")
                if let labels = view?.labels, !labels.isEmpty {
                    Menu("Labels", systemImage: "tag") {
                        ForEach(labels) { label in
                            let has = book.has(label.name, issue)
                            Toggle(isOn: Binding(get: { has }, set: { act(.label(label.name, $0)) })) {
                                Text(verbatim: label.name)
                            }
                        }
                    }
                    .disabled(!reached).accessibilityIdentifier("issue-labels")
                }
                if let page = issue.page {
                    Button("Open on GitHub", systemImage: "safari") { openURL(page) }.accessibilityIdentifier(
                        "issue-web")
                }
                if work != nil {
                    Button("Start Another", systemImage: "plus") { starting = true }
                        .disabled(!reached || starting).accessibilityIdentifier("issue-another")
                }
            }
            Section {
                if issue.open {
                    Button("Close as Done", systemImage: "checkmark.circle") { act(.close(planned: true)) }
                        .accessibilityIdentifier("issue-close")
                    Button("Close as Not Planned", systemImage: "slash.circle") { act(.close(planned: false)) }
                        .accessibilityIdentifier("issue-close-not-planned")
                } else {
                    Button("Reopen", systemImage: "arrow.uturn.backward.circle") { act(.reopen) }
                        .accessibilityIdentifier("issue-reopen")
                }
            }
            .disabled(!reached)
        }
    }

    private func act(_ act: IssueAct) {
        let place = place
        let book = book
        let at = at
        let ask = host.projectAnswer
        place.say(act.doing, about: at)
        Task {
            let why = await book.act(act, on: at.number, ask)
            place.say(why.map { IssueWords.refusal($0.words) } ?? act.did, about: at)
        }
    }
}
