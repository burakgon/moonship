import MoonshipBridge
import SwiftUI

/// Changes: what a workspace changed and what comes next for it, pushed over
/// the session. The branch, its pull request, the files with a mark for what
/// the next commit takes of each, and the branch's commits. One main action
/// at the foot follows where the branch stands; everything else is in "…".
/// Where the workspace has several Git repositories their files stand each
/// under its name, and all else is of the chosen one, whose name is on the
/// main action.
struct ChangesView: View {
    let host: Computer
    let terminal: Terminal
    @Environment(Fleet.self) private var fleet
    @Environment(\.openURL) private var openURL
    @PageStack private var stack
    @State private var opened = false
    /// What the workspace's repositories know this page by.
    @State private var page = Repositories.Page()
    @State private var handing: HandedWords?
    /// A file in conflict, opened as it is in its folder.
    @State private var file: ProjectTarget?

    var body: some View {
        let several = host.projects.repositories(of: terminal, on: host)
        // Of several the chosen one's.
        let book = host.projects.changes(of: terminal, on: host)
        ScrollViewReader { reader in
            list(book, several)
                .onChange(of: several?.bring) { _, bring in
                    if let bring { withAnimation(.snappy) { reader.scrollTo(bring.key) } }
                }
        }
        .pageFoot { foot(book, several) }
        .navigationTitle("Changes").navigationBarTitleDisplayMode(.inline)
        .toolbar {
            PageMenu {
                ChangesMenu(book: book, several: several, notes: route(.notes, of: nil)) { take($0, book) }.equatable()
            }
        }
        .refreshable {
            if let several { return await several.refresh() }
            book.refresh(github: true)
            await book.settled()
        }
        .modifier(AskingInTurn(next: several?.asking ?? book) { route(.refusal, of: $0) })
        .navigationDestination(isPresented: Binding(get: { file != nil }, set: { if !$0 { file = nil } })) {
            if let file { ProjectPicker(host: host, terminal: file.terminal, initial: file) }
        }
        .onAppear {
            let computer = fleet.computerName(host)
            book.show(for: terminal, computer: computer)
            if !opened {
                book.open()
                several?.arrive(at: terminal, computer: computer, on: page)
            } else {
                several?.back(on: page)
            }
            book.refresh(github: !opened)
            opened = true
        }
        .onDisappear { several?.leave(page) }
        // The computer named the workspace while the page was open.
        .onChange(of: ObjectIdentifier(book)) { book.show(for: terminal, computer: fleet.computerName(host)) }
        .onChange(of: several.map { ObjectIdentifier($0) }) {
            several?.arrive(at: terminal, computer: fleet.computerName(host), on: page)
        }
        // The agents' turns change the files; a computer reached anew tells them again.
        .onChange(of: ShipWatch(host: host, terminal: terminal.id)) {
            several?.look()
            book.refresh(github: true)
        }
        // While one works, those that nobody reads whole are looked at too.
        .task(id: several != nil && book.agentWorks) {
            guard let several, book.agentWorks else { return }
            while (try? await Task.sleep(for: Repositories.every)) != nil { several.look() }
        }
    }

    private func list(_ book: ChangesBook, _ several: Repositories?) -> some View {
        let ship = book.ship
        let commits = book.commits
        let shown = several?.shown != false
        return List {
            if shown {
                Section {
                    // Nothing is checked out in one of several whose folder is gone.
                    if several == nil || ship?.git != false { branch(book, ship) }
                    if let pull = ship?.pr {
                        request(pull, book)
                    } else if let words = ship.flatMap(ChangesSteps.missed) {
                        MissedRow(words: words)
                    } else if several?.haveRequest == true, ship?.git != false {
                        // The rows under it stay where they are as another is chosen.
                        MissedRow(words: String(localized: "No pull request"))
                    }
                    if let ship, ChangesSteps.waits(ship) { ProgramsRow(programs: ship.programs) }
                    // Where its files would stand under its name, it is said there.
                    if let several, !several.isOpen(book.key), ship == nil, let failure = book.failure {
                        MissedRow(words: failure, symbol: "exclamationmark.triangle")
                    }
                }
                .listRowInsets(ChangesRow.insets)
                if let several {
                    RepositorySections(host: host, terminal: terminal, several: several, open: opens)
                } else {
                    if let paused = ship?.paused {
                        ConflictSection(book: book, paused: paused, branch: ship?.branch ?? "", open: opens(book))
                    }
                    FileSection(host: host, terminal: terminal, book: book, choice: book.choice, ship: ship)
                }
                CommitSections(host: host, terminal: terminal, book: book, commits: commits, ship: ship)
            }
        }
        .listStyle(.plain)
        .scrollDismissesKeyboard(.interactively)
        .overlay {
            if several == nil { empty(book, ship, commits) } else if !shown { ProgressView() }
        }
    }

    private func foot(_ book: ChangesBook, _ several: Repositories?) -> some View {
        Group {
            if several?.shown == false {
                HostLine(host: host)
            } else if let several, several.field != nil {
                TogetherFoot(host: host, several: several)
            } else {
                ChangesFoot(host: host, book: book, choice: book.choice, several: several) { take($0, book) }
                    // Another one's words and keyboard are not this one's.
                    .id(ObjectIdentifier(book))
            }
        }
        .handsWords($handing, host: host, terminal: terminal) { book.say($0) }
    }

    /// A page of the workspace, about the repository of `book` where it has several.
    private func route(_ page: WorkPage, of book: ChangesBook?) -> WorkRoute {
        WorkRoute(page, terminal, on: host, in: book?.among)
    }

    /// Opens a file of the folder, on a computer that opens files.
    private func opens(_ book: ChangesBook) -> ((String) -> Void)? {
        guard !terminal.raw, book.opens else { return nil }
        return { file = book.target($0) }
    }

    // MARK: Rows

    private func branch(_ book: ChangesBook, _ ship: ShipStatus?) -> some View {
        // A workspace with a folder of its own keeps its branch.
        let own = book.item.map { $0.folder != $0.root } ?? true
        let switches = !own && ship?.git == true && ship?.paused == nil && host.canInteract && book.step == nil
        return Group {
            if switches {
                NavigationLink(value: route(.branches, of: book)) { BranchRow(book: book, ship: ship, switches: true) }
                    .navigationLinkIndicatorVisibility(.hidden)
                    .accessibilityHint("Switch Branch…")
                    .accessibilityIdentifier("changes-switch")
            } else {
                BranchRow(book: book, ship: ship, switches: false)
            }
        }
        .listRowSeparator(.hidden, edges: .top)
    }

    @ViewBuilder private func request(_ pull: ShipStatus.PullRequest, _ book: ChangesBook) -> some View {
        Group {
            if host.readsPulls {
                NavigationLink(value: route(.pull, of: book)) { RequestRow(pull: pull, symbol: "chevron.right") }
                    .navigationLinkIndicatorVisibility(.hidden)
            } else {
                // A computer that reads no pull requests: GitHub's own page.
                Button {
                    if let url = URL(string: pull.url) { openURL(url) }
                } label: {
                    RequestRow(pull: pull, symbol: "arrow.up.right")
                }
                .buttonStyle(.plain)
            }
        }
        .accessibilityIdentifier("changes-pull-request")
    }

    /// Nothing is listed: why, in the middle of the page.
    @ViewBuilder private func empty(_ book: ChangesBook, _ ship: ShipStatus?, _ commits: ChangesBook.Commits)
        -> some View
    {
        if let ship {
            if !ship.git {
                ContentUnavailableView {
                    Label("This folder is not a Git repository yet", systemImage: "arrow.triangle.branch")
                } description: {
                    Text(verbatim: ChatWords.sentences(ship.about)).foregroundStyle(Ink.secondary)
                }
            } else if ship.files == 0, commits.isEmpty, ship.pr == nil, ship.paused == nil {
                ContentUnavailableView("No changes since the last commit", systemImage: "checkmark.circle")
            }
        } else if let failure = book.failure {
            RetryNotice(error: failure) { book.refresh(github: true) }
        } else if book.repo != nil {
            if book.files.isEmpty {
                ContentUnavailableView("No changes since the last commit", systemImage: "checkmark.circle")
            }
        } else {
            ProgressView()
        }
    }

    // MARK: Steps

    /// A press is taken for the one whose name it was made on: of several
    /// repositories the chosen one, once its name has stood there a moment.
    private func takes(_ book: ChangesBook) -> Bool {
        host.projects.repositories(of: terminal, on: host)?.takes(book.key) ?? true
    }

    private func take(_ step: ChangesSteps.Main, _ book: ChangesBook) {
        guard takes(book) else { return }
        switch step {
        case .commit: book.write()
        case .push: book.push()
        case .open: book.propose()
        case .view:
            if host.readsPulls {
                stack.open(route(.pull, of: book))
            } else if let url = (book.ship?.pr?.url).flatMap(URL.init(string:)) {
                openURL(url)
            }
        case .delete: delete()
        case .pull: book.take(.pull)
        case .update: book.take(.update)
        case .replace: book.take(.replace)
        case .goOn: book.take(.continue)
        case .hand:
            guard let ship = book.ship, let paused = ship.paused else { return }
            handing = HandedWords(book.about(Onward.conflictWords(paused, branch: ship.branch)))
        }
    }

    private func take(_ step: ChangesSteps.Other, _ book: ChangesBook) {
        guard step == .delete || takes(book) else { return }
        switch step {
        case .push: book.push()
        case .open: book.propose()
        case .delete: delete()
        case .amend: book.writeAmend()
        case .all(let on): book.pressAll(on)
        case .onward(let step): book.take(step)
        }
    }

    /// The workspace goes as a whole, with the folder of each repository.
    private func delete() {
        if let item = host.projects.row(for: terminal.id)?.workspace { fleet.panel = .delete(host.id, item) }
    }
}

/// What the rows of Changes and its pages share.
enum ChangesRow {
    @MainActor static let insets = EdgeInsets(top: 9, leading: Measure.margin, bottom: 9, trailing: Measure.margin)
    /// The column of a row's sign.
    static let sign: CGFloat = 24
    /// From the edge to the words after a sign.
    @MainActor static let words = Measure.margin + sign + 12
}

/// A row's sign, in a column of its own. It grows no further than the column
/// is wide: at the largest text sizes the words need the room.
struct RowSign: View {
    let symbol: String
    var ink = AnyShapeStyle(.secondary)

    var body: some View {
        Image(systemName: symbol).font(.body).foregroundStyle(ink).dynamicTypeSize(...DynamicTypeSize.xxxLarge)
            .frame(width: ChangesRow.sign).accessibilityHidden(true)
    }
}

/// The branch and where it comes from, or what Git does to it now.
private struct BranchRow: View {
    let book: ChangesBook
    let ship: ShipStatus?
    let switches: Bool

    var body: some View {
        HStack(spacing: 12) {
            RowSign(symbol: "arrow.triangle.branch")
            // A long name takes the row's width, with the rest under it.
            ViewThatFits(in: .horizontal) {
                HStack(alignment: .firstTextBaseline, spacing: 12) {
                    title
                    about
                }
                .fixedSize()
                VStack(alignment: .leading, spacing: 2) {
                    title.lineLimit(2).truncationMode(.middle).fixedSize(horizontal: false, vertical: true)
                    about.lineLimit(2).truncationMode(.middle).fixedSize(horizontal: false, vertical: true)
                }
            }
            Spacer(minLength: 8)
            if switches {
                Image(systemName: "chevron.up.chevron.down").font(.footnote).foregroundStyle(.tertiary)
                    .accessibilityHidden(true)
            }
        }
        .contentShape(.rect)
        .accessibilityElement(children: .combine)
        .accessibilityLabel(Text(verbatim: [book.name, name, beside].compactMap { $0 }.joined(separator: ", ")))
        .accessibilityIdentifier("changes-branch")
    }

    private var title: Text { Text(verbatim: name).font(.body.weight(.medium)) }

    @ViewBuilder private var about: some View {
        if let beside { Text(verbatim: beside).font(.subheadline).foregroundStyle(Ink.secondary) }
    }

    /// The branch by its name; without one, the commit that is checked out.
    private var name: String {
        let branch = ship?.branch.nilIfEmpty ?? ship?.paused?.branch.nilIfEmpty
        if let branch { return ReviewSource.visible(Onward.plain(branch)) }
        guard let ship else { return ReviewSource.visible(book.repo?.branch ?? book.item?.branch ?? "") }
        return ship.head.isEmpty ? String(localized: "No branch") : String(localized: "Detached at \(String(ship.head.prefix(7)))")
    }

    private var beside: String? {
        guard let ship else { return nil }
        if let paused = ship.paused { return Onward.doing(paused) }
        guard !ship.base.isEmpty, ship.base != ship.branch else { return nil }
        return String(localized: "from \(Onward.plain(ship.base))")
    }
}

/// The branch's pull request: its number, where it stands and its checks.
private struct RequestRow: View {
    let pull: ShipStatus.PullRequest
    let symbol: String
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        HStack(spacing: 12) {
            RowSign(symbol: "arrow.triangle.pull")
            let words = size.isAccessibilitySize
                ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4)) : AnyLayout(HStackLayout(spacing: 12))
            words {
                HStack(alignment: .firstTextBaseline, spacing: 12) {
                    Text(verbatim: "#\(pull.number)").font(.body.weight(.medium))
                    Text(PullWords.state(pull.state.rawValue)).font(.subheadline).foregroundStyle(Ink.secondary)
                }
                if !size.isAccessibilitySize { Spacer(minLength: 8) }
                if pull.checks != .none, pull.state != .merged {
                    HStack(spacing: 10) {
                        sign.frame(width: 18)
                        Text(PullWords.checks(pull.checks.rawValue)).font(.subheadline).foregroundStyle(Ink.secondary)
                            .lineLimit(1)
                    }
                }
            }
            if size.isAccessibilitySize { Spacer(minLength: 8) }
            WaySign(name: symbol)
        }
        .contentShape(.rect)
        .accessibilityElement(children: .combine)
    }

    private var sign: some View {
        StatusGlyph(state: pull.checks == .passing ? .done : pull.checks == .failing ? .failed : .working, size: 18)
            .accessibilityHidden(true)
    }
}

/// GitHub could not be asked for the branch's pull request, and why; or that
/// there is none, where others beside it have one.
private struct MissedRow: View {
    let words: String
    var symbol = "arrow.triangle.pull"

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 12) {
            RowSign(symbol: symbol)
            Text(verbatim: ChatWords.sentences(words)).font(.subheadline).foregroundStyle(Ink.secondary)
        }
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("changes-no-github")
    }
}

/// The repository runs programs of its own, and nobody allowed them yet:
/// Git takes no step here until someone does, in the window on a computer.
private struct ProgramsRow: View {
    let programs: ShipStatus.Programs?

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 12) {
            RowSign(symbol: "hand.raised", ink: AnyShapeStyle(Ink.waiting))
            VStack(alignment: .leading, spacing: 3) {
                Text(
                    programs?.hooks == true
                        ? "This repository’s own Git hooks run programs." : "This repository’s own Git settings run programs."
                )
                Text("Allow them first in Changes in the Moonship window on the computer.")
                    .font(.subheadline).foregroundStyle(Ink.secondary)
            }
        }
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("changes-programs")
    }
}

/// A file by its name, and its folder after it in grey; at the largest text
/// sizes under it.
struct PathName: View {
    let path: String
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        let path = ReviewSource.visible(path) as NSString
        let folder = path.deletingLastPathComponent
        let layout = size.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 2))
            : AnyLayout(HStackLayout(alignment: .firstTextBaseline, spacing: 12))
        layout {
            NameOfFile(path.lastPathComponent, lines: 2).font(.body.weight(.medium)).layoutPriority(1)
            if !folder.isEmpty {
                Text(verbatim: folder).font(.subheadline).foregroundStyle(Ink.secondary).truncationMode(.head)
                    .lineLimit(size.isAccessibilitySize ? 2 : 1)
            }
        }
    }
}

/// A file's name on one line, cut in its middle where it is long. At the
/// largest text sizes it has more, and a line ends there between two parts
/// of the name: "README.m" stood over a "d".
struct NameOfFile: View {
    let name: String
    let lines: Int
    @Environment(\.dynamicTypeSize) private var size

    init(_ name: String, lines: Int = 3) {
        self.name = name
        self.lines = lines
    }

    var body: some View {
        let large = size.isAccessibilitySize
        Text(verbatim: large ? FileName.parts(name) : name).lineLimit(large ? lines : 1).truncationMode(.middle)
            .accessibilityLabel(Text(verbatim: name))
    }
}

/// How many lines came and went: "+17 −3".
struct LineCounts: View {
    let added, removed: Int

    var body: some View {
        // A new empty file or a name alone: no line came or went.
        if added + removed > 0 {
            HStack(spacing: 6) {
                if added > 0 { Text(verbatim: "+\(added)").foregroundStyle(Ink.added) }
                if removed > 0 { Text(verbatim: "−\(removed)").foregroundStyle(Ink.removed) }
            }
            .font(.footnote.monospaced()).lineLimit(1).fixedSize()
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(Text("\(added) added, \(removed) removed"))
        }
    }
}

/// Git's letter for what happened to a file, in its colour; said in a word.
struct ChangeLetter: View {
    let code: Character

    var body: some View {
        Text(verbatim: String(code)).font(.subheadline.monospaced()).foregroundStyle(ink)
            .accessibilityLabel(word)
    }

    private var ink: Color {
        switch code {
        case "A": Ink.added
        case "D", "U": Ink.removed
        default: Ink.waitingText
        }
    }

    private var word: Text {
        switch code {
        case "A": Text("New")
        case "D": Text("Deleted")
        case "R": Text("Renamed")
        case "U": Text("In conflict")
        default: Text("Changed")
        }
    }
}

/// The files in conflict while Git waits: those to settle and those settled.
private struct ConflictSection: View {
    let book: ChangesBook
    let paused: ShipStatus.Paused
    let branch: String
    let open: ((String) -> Void)?

    var body: some View {
        let listed = Onward.files(paused)
        if !listed.isEmpty {
            Section {
                HStack {
                    Text(verbatim: title).font(.subheadline.weight(.semibold))
                    Spacer(minLength: 8)
                    let done = listed.count - paused.unresolved.count
                    if done > 0, !paused.unresolved.isEmpty { Text("\(done) settled").font(.subheadline) }
                }
                .foregroundStyle(Ink.secondary)
                .titleRow().accessibilityIdentifier("changes-paused")
                ConflictRows(book: book, paused: paused, branch: branch, open: open) { book.settle($0, $1) }
            }
        }
    }

    private var title: String {
        switch paused.unresolved.count {
        case 0: String(localized: "Nothing is in conflict")
        case 1: String(localized: "1 file is in conflict")
        default: String(localized: "\(paused.unresolved.count) files are in conflict")
        }
    }
}

/// A row for each of them, with the ways to settle it.
struct ConflictRows: View {
    let book: ChangesBook
    let paused: ShipStatus.Paused
    let branch: String
    let open: ((String) -> Void)?
    let settle: (String, String) -> Void

    var body: some View {
        ForEach(Onward.files(paused), id: \.self) { path in
            ConflictRow(
                path: path, paused: paused, branch: branch,
                settling: book.settling.contains { $0.path == path },
                enabled: book.ready && (book.step == nil || book.step == .settling),
                open: Onward.stands(path, paused) ? open.map { open in { open(path) } } : nil
            ) { settle(path, $0) }
            .listRowInsets(EdgeInsets(top: 0, leading: Measure.margin, bottom: 0, trailing: Measure.margin))
        }
    }
}

/// The changed files under how many they are.
private struct FileSection: View {
    let host: Computer
    let terminal: Terminal
    let book: ChangesBook
    let choice: ChangesBook.Choice
    let ship: ShipStatus?

    var body: some View {
        let count = FileRows.shown(choice, ship).count
        if count > 0 {
            Section {
                HStack {
                    Text(count == 1 ? "1 file" : "\(count) files").font(.subheadline.weight(.semibold))
                    Spacer(minLength: 8)
                    if let ship, ship.linesComplete, ship.paused == nil {
                        LineCounts(added: ship.added, removed: ship.removed)
                    }
                }
                .foregroundStyle(Ink.secondary).titleRow()
                FileRows(host: host, terminal: terminal, book: book, choice: choice) { book.press($0) }
            }
        }
    }
}

/// The changed files, each with a mark for what the next commit takes of it.
struct FileRows: View {
    let host: Computer
    let terminal: Terminal
    let book: ChangesBook
    let choice: ChangesBook.Choice
    /// Which of several repositories they are in.
    var repository: ProjectRepository?
    /// The button at the foot takes those that are marked.
    var taken = true
    let press: (ChangedFile) -> Void

    /// While Git waits, the files in conflict stand above by themselves, and
    /// the operation takes the others as they are.
    static func shown(_ choice: ChangesBook.Choice, _ ship: ShipStatus?)
        -> [(file: ChangedFile, tick: ChangesBook.Tick)]
    {
        let apart = Set((ship?.paused?.conflicts ?? []) + (ship?.paused?.unresolved ?? []))
        return choice.files.filter { !apart.contains($0.file.path) }
    }

    var body: some View {
        // Only a workspace's files can be committed from here.
        let marked = book.ship?.paused == nil && book.item != nil
        let words = marked ? ChangesRow.words : Measure.margin
        let within = repository.map { $0.name + ":" } ?? ""
        let insets = EdgeInsets(top: 0, leading: marked ? 0 : Measure.margin, bottom: 0, trailing: Measure.margin)
        ForEach(Self.shown(choice, book.ship), id: \.file.id) { file, tick in
            HStack(spacing: 0) {
                if marked {
                    FileMark(file: file, tick: tick, taken: taken, within: within) { press(file) }
                        .disabled(!book.marks)
                }
                let diff = WorkRoute(.diff(file.path, of: nil), terminal, on: host, in: repository?.id.key)
                NavigationLink(value: diff) {
                    FileRow(file: file)
                }
                .navigationLinkIndicatorVisibility(.hidden)
                .accessibilityIdentifier("changes-file-" + within + file.path)
            }
            .listRowInsets(insets)
            .alignmentGuide(.listRowSeparatorLeading) { _ in words }
        }
    }
}

/// Whether a file goes into the next commit: a press puts it in whole, or
/// takes it out. A dash says that only a part of it is staged. What the
/// button at the foot does not take, being of another repository, has a ring
/// in place of the full round.
private struct FileMark: View {
    let file: ChangedFile
    let tick: ChangesBook.Tick
    let taken: Bool
    /// Its repository before its path, where there are several.
    let within: String
    let press: () -> Void

    var body: some View {
        if file.unmerged {
            StatusGlyph(state: .failed, size: 18).frame(width: ChangesRow.words, height: Measure.target)
                .accessibilityHidden(true)
        } else {
            Button(action: press) {
                Image(systemName: symbol).font(.title3).dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                    .foregroundStyle(ink)
                    .frame(width: ChangesRow.sign).padding(.leading, Measure.margin).padding(.trailing, 12)
                    .frame(minHeight: Measure.target).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(tick == .on ? Text("Unstage \(file.path)") : Text("Stage \(file.path)"))
            .accessibilityAddTraits(tick == .on ? .isSelected : [])
            .accessibilityIdentifier((tick == .on ? "changes-unstage-" : "changes-stage-") + within + file.path)
        }
    }

    private var symbol: String {
        switch tick {
        case .on: taken ? "checkmark.circle.fill" : "checkmark.circle"
        case .part: taken ? "minus.circle.fill" : "minus.circle"
        case .off: "circle"
        }
    }

    private var ink: AnyShapeStyle {
        tick == .off ? AnyShapeStyle(.tertiary) : taken ? AnyShapeStyle(.primary) : AnyShapeStyle(Ink.secondary)
    }
}

/// A changed file: Git's letter, its name and folder, and its lines, which
/// at the largest text sizes stand under the name.
struct FileRow: View {
    let file: ChangedFile
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        HStack(spacing: 12) {
            ChangeLetter(code: file.code)
            if size.isAccessibilitySize {
                VStack(alignment: .leading, spacing: 2) {
                    PathName(path: file.path)
                    lines
                }
                Spacer(minLength: 0)
            } else {
                PathName(path: file.path)
                Spacer(minLength: 8)
                lines
            }
        }
        .padding(.vertical, 9).frame(minHeight: Measure.target)
        .contentShape(.rect)
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder private var lines: some View {
        if let added = file.added { LineCounts(added: added, removed: file.removed ?? 0) }
    }
}

/// The branch's commits: those its remote does not have yet, then the rest.
/// Of several repositories they are the chosen one's, and say its name.
private struct CommitSections: View {
    let host: Computer
    let terminal: Terminal
    let book: ChangesBook
    let commits: ChangesBook.Commits
    let ship: ShipStatus?

    var body: some View {
        let name = book.name
        if !commits.unpushed.isEmpty {
            Section {
                let count = count(commits.unpushed, last: commits.pushed.isEmpty)
                let what = String(localized: "Unpushed commits")
                TitleRow(
                    name.map { Text(verbatim: RepositoryWords.step(what, in: $0) + " · " + count) }
                        ?? Text("Unpushed commits · \(count)"))
                rows(commits.unpushed)
                if commits.more, commits.pushed.isEmpty { more }
            }
        }
        if !commits.pushed.isEmpty {
            Section {
                let count = count(commits.pushed, last: true)
                let alone = ship?.remoteless == true
                let what = alone ? String(localized: "Commits") : String(localized: "Pushed commits")
                TitleRow(
                    name.map { Text(verbatim: RepositoryWords.step(what, in: $0) + " · " + count) }
                        ?? (alone ? Text("Commits · \(count)") : Text("Pushed commits · \(count)")))
                rows(commits.pushed)
                if commits.more { more }
            }
        }
    }

    /// How many are listed, with "+" where the last group goes on.
    private func count(_ rows: [ChangesBook.Commits.Row], last: Bool) -> String {
        "\(rows.count)" + (last && commits.more ? "+" : "")
    }

    private func rows(_ rows: [ChangesBook.Commits.Row]) -> some View {
        ForEach(rows) { commit in
            NavigationLink(value: WorkRoute(.commit(commit.revision), terminal, on: host, in: book.among)) {
                CommitRow(subject: commit.revision.name, time: commit.time)
            }
            .navigationLinkIndicatorVisibility(.hidden)
            .listRowInsets(ChangesRow.insets)
            .accessibilityIdentifier("changes-commit-" + commit.revision.name)
        }
    }

    private var more: some View {
        Button {
            book.showMore()
        } label: {
            HStack(spacing: Measure.gap) {
                Text("Show More").foregroundStyle(Brand.blue)
                if book.readingOlder { ProgressView().controlSize(.small) }
            }
            .font(.subheadline.weight(.medium)).contentShape(.rect)
        }
        .buttonStyle(.plain).padding(.leading, 36).listRowInsets(ChangesRow.insets)
        .disabled(!book.ready)
        .accessibilityIdentifier("changes-commits-more")
    }
}

/// A commit by its subject, and how long ago it was made.
struct CommitRow: View {
    let subject: String
    /// In seconds since 1970; none where the computer does not say.
    let time: Int
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        HStack(spacing: 12) {
            RowSign(symbol: "smallcircle.filled.circle")
            if size.isAccessibilitySize {
                VStack(alignment: .leading, spacing: 2) {
                    name.lineLimit(3)
                    age
                }
                Spacer(minLength: 0)
            } else {
                name.lineLimit(1)
                Spacer(minLength: 8)
                age
            }
        }
        .contentShape(.rect)
        .accessibilityElement(children: .combine)
    }

    private var name: Text { Text(verbatim: ReviewSource.visible(subject)) }

    @ViewBuilder private var age: some View {
        if time > 0 {
            Text(verbatim: ConversationAge.words(seconds: Int(Date().timeIntervalSince1970) - time))
                .font(.subheadline).foregroundStyle(Ink.secondary).fixedSize()
        }
    }
}

/// The foot of Changes: the main action by where the branch stands, the
/// message field in its place while a commit is written, and one line for
/// what the last step said or why the action cannot be taken now.
private struct ChangesFoot: View {
    let host: Computer
    let book: ChangesBook
    let choice: ChangesBook.Choice
    /// The others beside it, where the row has several repositories: then
    /// all that is said and pressed here names the one it is for.
    let several: Repositories?
    let take: (ChangesSteps.Main) -> Void
    @FocusState private var typing: Bool
    @State private var selection: TextSelection?

    var body: some View {
        let ship = book.ship
        let main = ship.flatMap(ChangesSteps.main)
        VStack(spacing: 0) {
            HostLine(host: host)
            if let several { OthersUndo(several: several) }
            if host.canInteract || book.step != nil { line(ship, main) }
            if let words = several?.round?.words ?? book.step?.words {
                MainAction(Text(verbatim: words), busy: true) {}.accessibilityIdentifier("next-step")
            } else if let writing = book.field {
                field(writing)
            } else if let ship, let main {
                let title = ChangesSteps.title(main.step, ship, taking: choice.taken.count, in: book.short)
                let ready = main.ready && !(main.step == .commit && choice.taken.isEmpty) && book.ready
                MainAction(Text(verbatim: title), busy: book.step == .preparing) { take(main.step) }
                    .disabled(!ready)
                    .accessibilityIdentifier(ready ? "next-step" : "next-step-off")
            }
        }
        .onChange(of: book.focusRequests) {
            selection = (book.writing == .amend ? book.amended : book.message).selection
            typing = true
        }
    }

    /// What the last step said, with Undo after a discard; else what is
    /// missing for the main action, or what the step is about.
    @ViewBuilder private func line(_ ship: ShipStatus?, _ main: (step: ChangesSteps.Main, ready: Bool)?) -> some View {
        if several?.slow ?? book.slow {
            FootLine(text: Text("Still working on the computer…"), id: "changes-still-working")
        } else if book.step?.words != nil || several?.round != nil {
            EmptyView()
        } else if let said = several?.said {
            FootLine(text: Text(verbatim: said), id: "changes-result")
        } else if let result = book.result {
            FootLine(
                text: Text(verbatim: ChatWords.sentences(result)), id: "changes-result", undoID: "changes-undo",
                undo: book.stash == nil ? nil : { book.undoDiscard() })
        } else if let writing = book.field {
            if let words = about(writing) { FootLine(text: words, id: "changes-result") }
        } else if let ship, let words = why(ship, main) {
            FootLine(text: words, id: "changes-result")
        }
    }

    /// What goes with the commit being written. While the keyboard is up
    /// only what keeps it from being made, and of several repositories which
    /// one it is for: the round button in the field has no name on it.
    private func about(_ writing: ChangesBook.Writing) -> Text? {
        var lines = [String]()
        if let name = book.name {
            let files = writing == .commit ? choice.taken.count : 0
            lines.append(files > 0 ? name + " · " + RepositoryWords.files(files) : name)
        }
        if let note = note(writing) { lines.append(note) }
        return lines.isEmpty ? nil : Text(verbatim: lines.joined(separator: "\n"))
    }

    private func note(_ writing: ChangesBook.Writing) -> String? {
        switch writing {
        case .commit:
            if choice.taken.isEmpty { return String(localized: "Choose at least one file.") }
            guard !typing else { return nil }
            return book.hooks
                ? String(localized: "Hooks run on the computer before the commit.")
                : book.signed ? String(localized: "The commit is signed on the computer.") : nil
        case .amend:
            guard let draft = book.amending else { return nil }
            if !draft.on.isEmpty {
                return String(
                    localized: "\(Onward.plain(draft.on)) has this commit already: the next push replaces it there.")
            }
            switch choice.taken.count {
            case 0: return String(localized: "Only its message changes: nothing is staged.")
            case 1: return String(localized: "The 1 staged file goes into it too.")
            case let count: return String(localized: "The \(count) staged files go into it too.")
            }
        }
    }

    private func why(_ ship: ShipStatus, _ main: (step: ChangesSteps.Main, ready: Bool)?) -> Text? {
        // The row above says it.
        if ChangesSteps.waits(ship), ship.paused == nil { return nil }
        if main?.step == .commit, main?.ready == true {
            return choice.taken.isEmpty ? Text("Choose at least one file.") : nil
        }
        if main?.step == .hand { return nil }
        if main?.ready != true, book.asksGitHub, !ship.checked { return Text("Checking GitHub…") }
        // What kept GitHub from being asked stands where its row would.
        let words = main?.ready == true ? ship.why : ship.about
        guard !words.isEmpty, ship.git else { return nil }
        let said = several == nil ? words : several?.rest(words)
        return said.map { Text(verbatim: ChatWords.sentences($0)) }
    }

    private func field(_ writing: ChangesBook.Writing) -> some View {
        @Bindable var book = book
        let count = choice.taken.count
        let commits = count == 1 ? String(localized: "Commit 1 File") : String(localized: "Commit \(count) Files")
        return Group {
            switch writing {
            case .commit:
                FootField(
                    Text("Message"), text: $book.message.text, selection: $selection, focused: $typing,
                    symbol: "checkmark", name: named(commits), ready: count > 0 && book.ready && book.step == nil,
                    fieldID: "commit-message", confirmID: "commit-confirm"
                ) {
                    guard several?.takes(book.key) != false else { return }
                    typing = false
                    book.commit()
                } beside: {
                    away
                }
            case .amend:
                FootField(
                    Text("Message"), text: $book.amended.text, selection: $selection, focused: $typing,
                    symbol: "checkmark", name: named(String(localized: "Amend Last Commit")),
                    ready: book.ready && book.step == nil, fieldID: "amend-message", confirmID: "amend-confirm"
                ) {
                    guard several?.takes(book.key) != false else { return }
                    typing = false
                    book.amend()
                } beside: {
                    away
                }
            }
        }
        .accessibilityAction(.escape) { book.stopWriting() }
    }

    /// What the field's round button does, read aloud with the repository it is for.
    private func named(_ words: String) -> Text { Text(verbatim: book.named(words)) }

    /// The way back to the page's other steps, once the keyboard is down:
    /// what was written waits for the next time.
    @ViewBuilder private var away: some View {
        if !typing {
            FootChip(Text("Cancel"), systemImage: "xmark") { book.stopWriting() }
                .accessibilityIdentifier("commit-cancel")
        }
    }
}

/// The other steps of Changes, in its "…". Kept apart from what changes
/// around it, as `SessionMenu` is: an open menu stays as it is.
private struct ChangesMenu: View, Equatable {
    let book: ChangesBook
    let several: Repositories?
    let notes: WorkRoute
    let take: (ChangesSteps.Other) -> Void
    @PageStack private var stack

    nonisolated static func == (a: Self, b: Self) -> Bool {
        a.book === b.book && a.several === b.several && a.notes == b.notes
    }

    var body: some View {
        let ship = book.ship
        let choice = book.choice
        let count = book.toSend.count
        if count > 0 {
            Section {
                Button("Review Notes · \(count)", systemImage: "text.bubble") { stack.open(notes) }
                    .accessibilityIdentifier("review-notes")
            }
        }
        if let ship, ship.git, book.item != nil {
            // Git takes no step until its programs are allowed.
            let off = !book.ready || book.step != nil || several?.round != nil || ChangesSteps.waits(ship)
            let groups = ChangesSteps.others(ship, choice: choice, canDelete: book.item?.canDelete == true)
            ForEach(groups, id: \.self) { group in
                // The steps of the chosen one of several stand under its name.
                if group == groups.first, let name = book.name {
                    Section(name) { steps(group, ship, off) }
                } else {
                    Section { steps(group, ship, off) }
                }
            }
        }
        if let several { TogetherSteps(several: several) }
    }

    private func steps(_ group: [ChangesSteps.Other], _ ship: ShipStatus, _ off: Bool) -> some View {
        ForEach(group, id: \.self) { step in
            Button(role: ChangesSteps.destroys(step) ? .destructive : nil) {
                take(step)
            } label: {
                Label {
                    Text(verbatim: ChangesSteps.title(step, ship))
                } icon: {
                    Image(systemName: ChangesSteps.symbol(step))
                }
            }
            .disabled(off && step != .delete)
        }
    }
}

/// What the repositories of a page ask over it, one after another. The next
/// one's comes once nothing of the last is in sight: the system puts away
/// what is asked in the place of a question on its way out, unseen, and a
/// form there would turn into the next one under the finger that sent it.
private struct AskingInTurn: ViewModifier {
    /// The one whose turn it is.
    let next: ChangesBook
    let output: (ChangesBook) -> WorkRoute
    /// The one that has it, as long as anything of it is in sight.
    @State private var front: ChangesBook?
    /// Its form is.
    @State private var form = false

    func body(content: Content) -> some View {
        let book = front ?? next
        content
            .modifier(ChangesAsking(book: book, output: output(book), form: $form))
            .task(id: ObjectIdentifier(next)) {
                if front != nil, front !== next {
                    repeat {
                        guard (try? await Task.sleep(for: .milliseconds(50))) != nil else { return }
                    } while form || UIApplication.shared.isAsking
                }
                front = next
            }
    }
}

/// What Changes asks over itself: a question before a step, what was
/// refused, and the pull request's form.
private struct ChangesAsking: ViewModifier {
    @Bindable var book: ChangesBook
    let output: WorkRoute
    /// The form stands over the page, or is on its way out.
    @Binding var form: Bool
    @PageStack private var stack
    @Environment(Fleet.self) private var fleet

    private var host: Computer? { fleet.computers.first { $0.id == output.computer } }

    func body(content: Content) -> some View {
        content
            .inSystemInk {
                let title = book.named(String(localized: "A hook refused the commit"))
                return $0.alert(Text(verbatim: title), isPresented: $book.refused) {
                    Button("Show Output") { stack.open(output) }.keyboardShortcut(.defaultAction)
                    Button("OK", role: .cancel) {}
                } message: {
                    Text("Read what it said, or hand it to the agent.")
                }
            }
            .inSystemInk {
                $0.alert(
                    Text(verbatim: book.question?.title ?? ""),
                    isPresented: Binding(get: { book.question != nil }, set: { if !$0 { book.question = nil } }),
                    presenting: book.question
                ) { question in
                    Button(role: question.destructive ? .destructive : nil) {
                        question.yes()
                    } label: {
                        Text(verbatim: question.button)
                    }
                    .keyboardShortcut(question.destructive ? nil : .defaultAction)
                    Button("Cancel", role: .cancel) {}
                } message: { question in
                    Text(verbatim: question.message)
                }
            }
            .alert(
                "That did not work",
                isPresented: Binding(get: { book.issue != nil }, set: { if !$0 { book.issue = nil } })
            ) {
                PullIssue.ways(book.issue) { fleet.openUpdates(of: host) }
            } message: {
                let words = ChatWords.sentences(book.issue ?? "")
                Text(verbatim: book.name.map { RepositoryWords.of($0, words) } ?? words)
            }
            .sheet(isPresented: $book.proposing, onDismiss: { form = false }) {
                if let draft = Binding($book.proposal) {
                    NavigationStack {
                        PullRequestForm(draft: draft, ready: book.ready && book.step == nil) { book.openPullRequest() }
                    }
                    .onAppear { form = true }
                }
            }
    }
}

/// The computer cannot be reached: said at the foot, with the way on.
struct HostLine: View {
    let host: Computer
    /// It stands at the foot by itself, in the margins of a page.
    var alone = true
    @Environment(Fleet.self) private var fleet

    var body: some View {
        if !host.online {
            // A page in a place that holds no work keeps the person there.
            ComputerLine(host: host, id: "page-connect", stays: !fleet.homeTab.holdsWork)
                .padding(.horizontal, alone ? Measure.margin : 0).padding(.top, alone ? 6 : 0)
        }
    }
}
