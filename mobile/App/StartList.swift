import MoonshipBridge
import SwiftUI

/// What the sheet over a start's page goes on to.
enum StartStep: Hashable {
    /// Clone Repository…, with this in its field first.
    case repositories(String)
    /// Open Folder on: which computer.
    case computers
    case folder(UUID, String?, FolderUse)
}

/// The sheet over a start's page: all that work can begin in, one list, and
/// what leads out of it: a computer's folders, a repository's address, and
/// where a new folder goes.
struct StartSheet: View {
    let opens: StartOpens
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @State private var way: [StartStep]

    init(opens: StartOpens, computers: [Computer]) {
        self.opens = opens
        let able = computers.filter(\.canInteract)
        let way: [StartStep] =
            switch opens {
            case .repositories(let words): [.repositories(words)]
            // Of one computer it is not asked.
            case .folder: able.count == 1 ? [.folder(able[0].id, nil, .open)] : [.computers]
            case .folders(let computer, .open): [.folder(computer, nil, .open)]
            case .list, .folders, .path: []
            }
        _way = State(initialValue: way)
    }

    var body: some View {
        NavigationStack(path: $way) {
            Group {
                switch opens {
                case .folders(let computer, let use) where use != .open:
                    StartFolders(computer: computer, asked: nil, use: use, way: $way)
                case .path: StartPathPage(way: $way)
                // A conversation goes on where it is: of its computer alone.
                case .list where fleet.turns != nil:
                    StartList(scope: .alone(fleet.turns?.computer ?? UUID()), first: "", way: $way)
                // An address that was pasted is there again, to be mended.
                default: StartList(scope: .all, first: fleet.startDraft.goals.clone?.typed ?? "", way: $way)
                }
            }
            // The path that was written goes with who puts it away, not with an alert that is opened.
            .closesSheet { if opens == .path { fleet.forms.leavePlace() } }
            .navigationDestination(for: StartStep.self) { step in
                Group {
                    switch step {
                    case .repositories(let words): StartList(scope: .repositories, first: words, way: $way)
                    case .computers: StartList(scope: .computers, first: "", way: $way)
                    case .folder(let computer, let asked, let use):
                        StartFolders(computer: computer, asked: asked, use: use, way: $way)
                    }
                }
                // On the ground of the first page, not on the grey the system
                // gives one over it.
                .containerBackground(theme.raisedSheet, for: .navigation)
            }
        }
        .wholeSheet(true)
    }
}

/// The projects of all computers, by when they were last written in; with
/// letters typed also folders that are none yet, and the person's own
/// repositories. What comes late only joins at the end: what is about to be
/// pressed never moves.
struct StartList: View {
    let scope: StartFinds.Scope
    /// What stands in its field first.
    let first: String
    @Binding var way: [StartStep]
    @Environment(Fleet.self) private var fleet
    @State private var typed = ""
    @FocusState private var searching: Bool
    /// What stands there, and for which words.
    @State private var shown: (typed: String, rows: [StartFinds.Row]) = ("", [])
    /// The words that GitHub itself was asked for last, answered or not.
    @State private var sought: String?

    private var words: String { StartFinds.trimmed(typed) }

    var body: some View {
        let now = StartNow(fleet)
        let finds = fleet.startFinds(for: now.computer?.id, words: scope == .repositories ? words : "")
        let found = finds.rows(typed, scope)
        let rows = shown.typed == typed ? StartFinds.joined(found, to: shown.rows) : found
        // Back leads to all projects here.
        let feet = finds.feet(typed, scope, found: rows, signedIn: signedIn).filter { $0 != .allProjects }
        List {
            if let stays { said(stays) }
            ForEach(Self.groups(rows)) { group in
                Section {
                    if let title = title(group.of, now: now) { TitleRow(Text(verbatim: title), first: group.first) }
                    ForEach(group.rows) { line($0, now) }
                }
                .listSectionSeparator(.hidden).listRowBackground(Color.clear)
            }
            if let says = finds.said(typed, scope, found: rows, signedIn: signedIn, looking: looking) { said(says) }
        }
        .listStyle(.plain).clearTop().scrollContentBackground(.hidden)
        .environment(\.defaultMinListRowHeight, 1)
        .contentMargins(.top, 0, for: .scrollContent)
        .scrollDismissesKeyboard(.immediately)
        .navigationTitle(Text(verbatim: heading)).navigationBarTitleDisplayMode(.inline)
        // Return takes the first that is found; it makes nothing by itself.
        .startSearch($typed, prompt: Text(verbatim: prompt), id: "start-find", focused: $searching) {
            if !words.isEmpty, let row = rows.first { choose(row) }
        }
        .safeAreaBar(edge: .bottom, spacing: 0) {
            if !feet.isEmpty { StartFeet(feet: feet, words: words, joined: searching, press: press) }
        }
        .onAppear {
            guard typed.isEmpty else { return }
            // What the app lock took away with the sheet, else what it opens with.
            typed = fleet.forms[.find] ?? first
            // An address is pasted here, or a name written.
            if scope == .repositories { searching = true }
        }
        .onDisappear { if !fleet.locked { fleet.forms[.find] = nil } }
        .onChange(of: rows.map(\.id), initial: true) { shown = (typed, rows) }
        .onChange(of: typed) {
            shown = (typed, found)
            fleet.forms[.find] = typed.nilIfEmpty
        }
        .task(id: Sought(words: words, computer: signed?.id)) {
            // GitHub itself is asked only here, once the words stand a moment.
            guard seeks, let host = signed else { return }
            try? await Task.sleep(for: .milliseconds(400))
            guard !Task.isCancelled else { return }
            await now.facts.find(words, on: host)
            if !Task.isCancelled { sought = words }
        }
    }

    private struct Sought: Equatable {
        let words: String
        let computer: UUID?
    }

    /// The words are something to ask GitHub itself for.
    private var seeks: Bool { scope == .repositories && words.count > 1 && !RepositoryPlace.isAddress(words) }

    /// An answer of GitHub is still to come: what is found may be more by then.
    private var looking: Bool {
        fleet.startDraft.facts.readsOwn || seeks && signed != nil && sought != words
    }

    /// The computer that asks GitHub: the page's own where it is signed in
    /// there, else one that is.
    private var signed: Computer? {
        let places = fleet.startDraft.facts.places
        let able = fleet.startComputers.filter { $0.canInteract && places[$0.id]?.gitHub?.nilIfEmpty != nil }
        return able.first { $0.id == StartNow(fleet).computer?.id } ?? able.first
    }

    /// Whether one's own repositories can be told: nobody is asked to sign in
    /// before the computers have said that none of them is.
    private var signedIn: Bool { signed != nil || fleet.startDraft.facts.places.isEmpty }

    private var heading: String {
        switch scope {
        case .all: String(localized: "Existing Project")
        case .repositories: String(localized: "Clone Repository")
        case .computers: String(localized: "Open Folder on")
        case .alone(let id):
            fleet.computers.first { $0.id == id }.map {
                String(localized: "Your projects on \(NameWords.on(fleet.computerName($0)))")
            } ?? ""
        }
    }

    private var prompt: String {
        switch scope {
        case .all: String(localized: "Find a project, a folder or a repository")
        case .repositories: String(localized: "Find a repository, or paste an address")
        case .computers: String(localized: "Which computer?")
        case .alone(let id):
            fleet.computers.first { $0.id == id }.map {
                String(localized: "Find a project or a folder on \(NameWords.on(fleet.computerName($0)))")
            } ?? ""
        }
    }

    /// Why the projects of one's other computers are not here.
    private var stays: String? {
        guard case .alone(let id) = scope, fleet.startComputers.count > 1,
            let computer = fleet.computers.first(where: { $0.id == id })
        else { return nil }
        return String(
            localized: "A conversation stays on its computer, so only \(fleet.computerName(computer)) is here.")
    }

    private struct Group: Identifiable {
        let of: StartFinds.Group
        let first: Bool
        var rows: [StartFinds.Row]
        var id: String { "\(of)" }
    }

    private static func groups(_ rows: [StartFinds.Row]) -> [Group] {
        var all = [Group]()
        for row in rows {
            if let at = all.firstIndex(where: { $0.of == row.group }) {
                all[at].rows.append(row)
            } else {
                all.append(Group(of: row.group, first: all.isEmpty, rows: [row]))
            }
        }
        return all
    }

    private func title(_ group: StartFinds.Group, now: StartNow) -> String? {
        switch group {
        case .projects, .computers: nil
        case .folders: String(localized: "Folders not in your projects")
        case .own:
            scope == .repositories
                ? String(localized: "On your GitHub")
                : String(
                    localized:
                        "On your GitHub, not on \(NameWords.on(now.computer.map(fleet.computerName) ?? ""))")
        case .gitHub: String(localized: "On GitHub")
        case .address: String(localized: "A repository’s address")
        }
    }

    private func said(_ says: StartFinds.Said) -> some View {
        SwiftUI.Group {
            switch says {
            case .looking: Text("Looking on GitHub…").accessibilityIdentifier("start-find-looking")
            case .nothing(let silent):
                let away = silent.map { String(localized: "\($0) is not connected.") }
                Text(verbatim: ([String(localized: "Nothing found for “\(words)”.")] + away).joined(separator: " "))
                    .accessibilityIdentifier("start-find-nothing")
            case .address:
                Text("Paste a repository’s address. Your own repositories are listed here once you sign in to GitHub.")
            case .noProject: Text("No project yet")
            }
        }
        .padding(.vertical, 14).modifier(SaidRow())
    }

    private func said(_ words: String) -> some View {
        Text(verbatim: words).padding(.top, 2).padding(.bottom, 10).modifier(SaidRow())
            .accessibilityIdentifier("start-find-stays")
    }

    private func line(_ row: StartFinds.Row, _ now: StartNow) -> some View {
        Button {
            choose(row)
        } label: {
            StartLine(row: row, chosen: chosen(row, now))
        }
        .disabled(row.side == .off && scope == .computers)
        .listRowInsets(.init(top: 0, leading: Measure.margin, bottom: 0, trailing: Measure.margin))
        .listRowSeparator(.hidden)
        .accessibilityIdentifier("start-find-" + StartLine.name(row))
    }

    /// The page stands on it.
    private func chosen(_ row: StartFinds.Row, _ now: StartNow) -> Bool {
        guard row.machine == now.computer?.id, now.kind == .project else { return false }
        return switch row.what {
        case .project(let project): now.goals.other == nil && now.source?.root == project.root
        case .folder(let folder):
            now.goals.other == .folder(StartFolder(path: folder.folder, repository: folder.repository, git: folder.git))
        default: false
        }
    }

    private func choose(_ row: StartFinds.Row) {
        if case .computer = row.what {
            if let id = row.machine { way.append(.folder(id, nil, .open)) }
        } else {
            fleet.take(row, typed: words)
            fleet.closeStart()
        }
    }

    /// What stands at the list's foot.
    private func press(_ foot: StartFinds.Foot) {
        switch foot {
        case .newProject(let name):
            fleet.closeStart()
            fleet.nameNewWork(name)
        case .openFolder:
            searching = false
            if case .alone(let id) = scope { return way.append(.folder(id, nil, .open)) }
            let able = fleet.startComputers.filter(\.canInteract)
            way.append(able.count == 1 ? .folder(able[0].id, nil, .open) : .computers)
        case .cloneRepository:
            searching = false
            way.append(.repositories(words))
        case .allProjects: way = []
        case .signIn:
            guard let host = StartNow(fleet).computer, host.canInteract else { return }
            fleet.closeStart()
            fleet.signInToGitHub(on: host)
        }
    }
}

/// What is said in the list where a row would be.
private struct SaidRow: ViewModifier {
    func body(content: Content) -> some View {
        content.font(.subheadline).foregroundStyle(Ink.secondary)
            .frame(maxWidth: .infinity, alignment: .leading)
            .listRowInsets(.init(top: 0, leading: Measure.margin, bottom: 0, trailing: Measure.margin))
            .listRowSeparator(.hidden).listRowBackground(Color.clear)
    }
}

extension Fleet {
    /// A computer that was disconnected is connected as a project of it is
    /// chosen. Where that asks something of the person first the page says that
    /// it is away: they pressed a project, and no sign-in.
    func reach(_ host: Computer) {
        let first = host.waitsFor ?? host
        if first.otherAt == nil, !first.forgot { _ = dial(host) }
    }

    /// The page stands on what this row of the list is; `typed`: the address
    /// it was found by.
    func take(_ row: StartFinds.Row, typed: String = "") {
        let host = row.machine.flatMap { id in computers.first { $0.id == id } }
        switch row.what {
        case .project(let project):
            guard let host else { return }
            stand(on: project.root, on: host)
            reach(host)
        case .folder(let folder): if let host { stand(on: folder.folder, on: host) }
        case .repository(let place):
            // Onto the computer the page stands on. That it is there already
            // the page says, and leads to it.
            guard let page = StartNow(self).computer else { return }
            let typed = row.group == .address ? typed : nil
            startDraft.choose(.clone(StartClone(place: place, typed: typed)), on: page.id)
        case .computer: break
        }
    }
}

/// The field at the head of a start's sheet. What the sheet is about and the
/// way out of it stay over it while one types.
private struct StartSearch: ViewModifier {
    @Binding var words: String
    let prompt: Text
    let id: String
    var focused: FocusState<Bool>.Binding
    let submit: () -> Void

    func body(content: Content) -> some View {
        content.safeAreaInset(edge: .top, spacing: 0) {
            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass").foregroundStyle(Ink.secondary).accessibilityHidden(true)
                TextField(text: $words, prompt: prompt.foregroundStyle(Ink.tertiary)) { prompt }
                    .literalInput().focused(focused).submitLabel(.search).onSubmit(submit)
                    .accessibilityIdentifier(id)
                if !words.isEmpty {
                    Button("Clear Search", systemImage: "xmark.circle.fill") {
                        words = ""
                        focused.wrappedValue = true
                    }
                    .labelStyle(.iconOnly).buttonStyle(.plain).foregroundStyle(Ink.tertiary)
                    .frame(width: Measure.target, height: Measure.target).contentShape(.rect)
                    .accessibilityIdentifier(id + "-clear")
                }
            }
            .padding(.leading, Measure.inset).padding(.trailing, words.isEmpty ? Measure.inset : 0)
            .frame(minHeight: Measure.target)
            .background(Plane.field, in: .capsule)
            .contentShape(.capsule).onTapGesture { focused.wrappedValue = true }
            .padding(.horizontal, Measure.edge).padding(.bottom, Measure.gap)
        }
    }
}

extension View {
    func startSearch(
        _ words: Binding<String>, prompt: Text, id: String, focused: FocusState<Bool>.Binding,
        submit: @escaping () -> Void = {}
    ) -> some View {
        modifier(StartSearch(words: words, prompt: prompt, id: id, focused: focused, submit: submit))
    }
}

/// One line of the list: its tile or its sign, its name, and where it is.
struct StartLine: View {
    let row: StartFinds.Row
    let chosen: Bool
    @Environment(Fleet.self) private var fleet
    @Environment(\.dynamicTypeSize) private var type
    @ScaledMetric(relativeTo: .body) private var scale: CGFloat = 1

    static func name(_ row: StartFinds.Row) -> String {
        switch row.what {
        case .project(let project): project.name
        case .folder(let folder): folder.name
        case .repository(let place): place.shown
        case .computer(let name): name
        }
    }

    var body: some View {
        let tall = type.isAccessibilitySize
        let edge = 28 * min(scale, 1.5)
        HStack(spacing: 12) {
            sign(edge).frame(width: edge, height: edge)
            let words =
                tall ? AnyLayout(VStackLayout(alignment: .leading, spacing: 2)) : AnyLayout(HStackLayout(spacing: 10))
            words {
                Text(verbatim: ReviewSource.visible(Self.name(row))).lineLimit(tall ? 2 : 1).truncationMode(.middle)
                    .layoutPriority(1)
                if let computer = row.computer {
                    HStack(spacing: 5) {
                        Image(systemName: "desktopcomputer").font(.footnote).accessibilityHidden(true)
                        Text(verbatim: computer).lineLimit(1).truncationMode(.middle)
                    }
                    .font(.subheadline).foregroundStyle(Ink.tertiary)
                    .accessibilityElement(children: .combine)
                }
            }
            Spacer(minLength: 6)
            if let side {
                Text(verbatim: side).font(.subheadline).foregroundStyle(Ink.secondary).lineLimit(1).truncationMode(
                    .middle)
            }
            if chosen {
                Image(systemName: "checkmark").font(.subheadline.weight(.bold)).foregroundStyle(Brand.blue)
                    .accessibilityHidden(true)
            }
        }
        .frame(maxWidth: .infinity, minHeight: 46, alignment: .leading).contentShape(.rect)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(chosen ? .isSelected : [])
    }

    @ViewBuilder private func sign(_ edge: CGFloat) -> some View {
        switch row.what {
        case .project(let project):
            let tile = fleet.computers.first { $0.id == row.machine }?.projects.tile(root: project.root)
            ProjectTile(
                letters: tile?.letters ?? Computer.letters(project.name), hue: tile?.hue ?? 0, edge: edge)
        case .folder: symbol("folder")
        case .repository: symbol("arrow.down.to.line")
        case .computer: symbol("desktopcomputer")
        }
    }

    private func symbol(_ name: String) -> some View {
        Image(systemName: name).font(.body).foregroundStyle(Ink.secondary).accessibilityHidden(true)
    }

    private var side: String? {
        switch row.side {
        case nil: nil
        case .path(let path): ReviewSource.visible(path)
        case .cloning: String(localized: "Cloning…")
        case .off: String(localized: "Not connected")
        case .archived: String(localized: "Archived")
        case .on(let first, let more):
            more > 0
                ? String(localized: "On \(NameWords.on(first)) and \(more) more")
                : String(localized: "On \(NameWords.on(first))")
        case .isPublic: String(localized: "Public")
        case .isPrivate: String(localized: "Private")
        case .server(let name): name
        }
    }
}

/// What stands at the foot of the list, always: over a keyboard side by
/// side, else one under the other.
private struct StartFeet: View {
    let feet: [StartFinds.Foot]
    let words: String
    /// The keyboard leaves room for one line of them.
    let joined: Bool
    let press: (StartFinds.Foot) -> Void

    var body: some View {
        Group {
            if joined {
                ScrollView(.horizontal) {
                    HStack(spacing: Measure.gap) {
                        ForEach(feet, id: \.self) { foot in
                            button(foot) {
                                label(foot).labelStyle(.titleAndIcon).font(.subheadline.weight(.medium))
                                    .padding(.horizontal, 14).frame(minHeight: 38).background(Plane.field, in: .capsule)
                                    .padding(.vertical, 3).contentShape(.rect)
                            }
                        }
                    }
                    .padding(.horizontal, Measure.edge)
                }
                .scrollIndicators(.hidden).padding(.vertical, 6)
            } else {
                VStack(spacing: 0) {
                    ForEach(Array(feet.enumerated()), id: \.element) { at, foot in
                        if at > 0 { Divider().padding(.leading, 50) }
                        button(foot) {
                            label(foot).labelStyle(StartFootLabel())
                                .frame(maxWidth: .infinity, minHeight: 48, alignment: .leading)
                                .padding(.horizontal, 16).contentShape(.rect)
                        }
                    }
                }
                .background(Plane.field, in: .rect(cornerRadius: 22))
                .padding(.horizontal, Measure.edge).padding(.bottom, Measure.gap)
            }
        }
        .dynamicTypeSize(...DynamicTypeSize.accessibility2)
    }

    private func button(_ foot: StartFinds.Foot, @ViewBuilder _ face: () -> some View) -> some View {
        Button {
            press(foot)
        } label: {
            face()
        }
        .buttonStyle(.plain).accessibilityIdentifier(id(foot))
    }

    private func id(_ foot: StartFinds.Foot) -> String {
        switch foot {
        case .newProject: "start-find-new"
        case .openFolder: "start-find-open-folder"
        case .cloneRepository: "start-find-clone"
        case .allProjects: "start-find-all"
        case .signIn: "start-find-sign-in"
        }
    }

    private func symbol(_ foot: StartFinds.Foot) -> String {
        switch foot {
        case .newProject: "plus"
        case .openFolder: "folder"
        case .cloneRepository: "arrow.down.to.line"
        case .allProjects: "square.stack"
        case .signIn: "person.crop.circle"
        }
    }

    private func label(_ foot: StartFinds.Foot) -> some View {
        Label {
            Group {
                switch foot {
                case .newProject(let name):
                    name.isEmpty ? Text("New Project…") : Text("New Project “\(name)”…")
                case .openFolder: Text("Open Folder…")
                case .cloneRepository: Text("Clone Repository…")
                case .allProjects: Text("All Projects")
                case .signIn: Text("Sign In to GitHub…")
                }
            }
            .lineLimit(1).truncationMode(.middle)
        } icon: {
            Image(systemName: symbol(foot))
        }
    }
}

private struct StartFootLabel: LabelStyle {
    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: 14) {
            configuration.icon.font(.body).foregroundStyle(Ink.secondary).frame(width: 22)
            configuration.title
        }
    }
}
