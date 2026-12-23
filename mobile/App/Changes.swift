import MoonshipBridge
import SwiftUI

/// Changes: what a workspace changed and what comes next for it, pushed over
/// the session. The branch, its pull request, the files with a mark for what
/// the next commit takes of each, and the branch's commits. One main action
/// at the foot follows where the branch stands; everything else is in "…".
struct ChangesView: View {
    let host: Computer
    let terminal: Terminal
    @Environment(Fleet.self) private var fleet
    @Environment(\.openURL) private var openURL
    @PageStack private var stack
    @State private var opened = false
    @State private var handing: HandedWords?
    /// A file in conflict, opened as it is in its folder.
    @State private var file: ProjectTarget?

    var body: some View {
        let book = host.projects.changes(of: terminal, on: host)
        let ship = book.ship
        let choice = book.choice
        let commits = book.commits
        List {
            Section {
                branch(book, ship)
                if let pull = ship?.pr {
                    request(pull)
                } else if let words = ship.flatMap(ChangesSteps.missed) {
                    MissedRow(words: words)
                }
                if let ship, ChangesSteps.waits(ship) { ProgramsRow(programs: ship.programs) }
            }
            .listRowInsets(ChangesRow.insets)
            if let paused = ship?.paused {
                ConflictSection(book: book, paused: paused, branch: ship?.branch ?? "", open: opens(book))
            }
            FileSection(host: host, terminal: terminal, book: book, choice: choice, ship: ship)
            CommitSections(host: host, terminal: terminal, book: book, commits: commits, ship: ship)
        }
        .listStyle(.plain)
        .scrollDismissesKeyboard(.interactively)
        .overlay { empty(book, ship, commits) }
        .pageFoot {
            ChangesFoot(host: host, book: book, choice: choice) { take($0, book) }
                .handsWords($handing, host: host, terminal: terminal) { book.say($0) }
        }
        .navigationTitle("Changes").navigationBarTitleDisplayMode(.inline)
        .toolbar {
            PageMenu { ChangesMenu(book: book, notes: route(.notes)) { take($0, book) }.equatable() }
        }
        .refreshable {
            book.refresh(github: true)
            await book.settled()
        }
        .modifier(ChangesAsking(book: book, output: route(.refusal)))
        .navigationDestination(isPresented: Binding(get: { file != nil }, set: { if !$0 { file = nil } })) {
            if let file { ProjectPicker(host: host, terminal: book.reader ?? terminal, initial: file) }
        }
        .onAppear {
            book.show(for: terminal, computer: fleet.computerName(host))
            if !opened { book.open() }
            book.refresh(github: !opened)
            opened = true
        }
        // The computer named the workspace while the page was open.
        .onChange(of: ObjectIdentifier(book)) { book.show(for: terminal, computer: fleet.computerName(host)) }
        // The agents' turns change the files; a computer reached anew tells them again.
        .onChange(of: ShipWatch(host: host, terminal: terminal.id)) { book.refresh(github: true) }
    }

    private func route(_ page: WorkPage) -> WorkRoute { WorkRoute(page, terminal, on: host) }

    /// Opens a file of the folder, on a computer that opens files.
    private func opens(_ book: ChangesBook) -> ((String) -> Void)? {
        guard !terminal.raw, let root = book.repo?.root, let folder = book.reader?.facts.folder else { return nil }
        return { file = ProjectTarget(path: $0, root: root, folder: folder, line: 1) }
    }

    // MARK: Rows

    private func branch(_ book: ChangesBook, _ ship: ShipStatus?) -> some View {
        // A workspace with a folder of its own keeps its branch.
        let own = book.item.map { $0.folder != $0.root } ?? true
        let switches = !own && ship?.git == true && ship?.paused == nil && host.canInteract && book.step == nil
        return Group {
            if switches {
                NavigationLink(value: route(.branches)) { BranchRow(book: book, ship: ship, switches: true) }
                    .navigationLinkIndicatorVisibility(.hidden)
                    .accessibilityHint("Switch Branch…")
                    .accessibilityIdentifier("changes-switch")
            } else {
                BranchRow(book: book, ship: ship, switches: false)
            }
        }
        .listRowSeparator(.hidden, edges: .top)
    }

    @ViewBuilder private func request(_ pull: ShipStatus.PullRequest) -> some View {
        Group {
            if host.readsPulls {
                NavigationLink(value: route(.pull)) { RequestRow(pull: pull, symbol: "chevron.right") }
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

    private func take(_ step: ChangesSteps.Main, _ book: ChangesBook) {
        switch step {
        case .commit: book.write()
        case .push: book.push()
        case .open: book.propose()
        case .view:
            if host.readsPulls {
                stack.open(route(.pull))
            } else if let url = (book.ship?.pr?.url).flatMap(URL.init(string:)) {
                openURL(url)
            }
        case .delete: delete(book)
        case .pull: book.take(.pull)
        case .update: book.take(.update)
        case .replace: book.take(.replace)
        case .goOn: book.take(.continue)
        case .hand:
            guard let ship = book.ship, let paused = ship.paused else { return }
            handing = HandedWords(Onward.conflictWords(paused, branch: ship.branch))
        }
    }

    private func take(_ step: ChangesSteps.Other, _ book: ChangesBook) {
        switch step {
        case .push: book.push()
        case .open: book.propose()
        case .delete: delete(book)
        case .amend: book.writeAmend()
        case .all(let on): book.pressAll(on)
        case .onward(let step): book.take(step)
        }
    }

    private func delete(_ book: ChangesBook) {
        if let item = book.item { fleet.panel = .delete(host.id, item) }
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

/// GitHub could not be asked for the branch's pull request, and why.
private struct MissedRow: View {
    let words: String

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 12) {
            RowSign(symbol: "arrow.triangle.pull")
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
                ForEach(listed, id: \.self) { path in
                    ConflictRow(
                        path: path, paused: paused, branch: branch,
                        settling: book.settling.contains { $0.path == path },
                        enabled: book.ready && (book.step == nil || book.step == .settling),
                        open: Onward.stands(path, paused) ? open.map { open in { open(path) } } : nil
                    ) { book.settle(path, $0) }
                    .listRowInsets(EdgeInsets(top: 0, leading: Measure.margin, bottom: 0, trailing: Measure.margin))
                }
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

/// The changed files, each with a mark for what the next commit takes of it.
private struct FileSection: View {
    let host: Computer
    let terminal: Terminal
    let book: ChangesBook
    let choice: ChangesBook.Choice
    let ship: ShipStatus?

    var body: some View {
        // While Git waits, the files in conflict stand above by themselves,
        // and the operation takes the others as they are.
        let paused = ship?.paused
        let apart = Set((paused?.conflicts ?? []) + (paused?.unresolved ?? []))
        let files = choice.files.filter { !apart.contains($0.file.path) }
        // Only a workspace's files can be committed from here.
        let marked = paused == nil && book.item != nil
        if !files.isEmpty {
            Section {
                HStack {
                    Text(files.count == 1 ? "1 file" : "\(files.count) files").font(.subheadline.weight(.semibold))
                    Spacer(minLength: 8)
                    if let ship, ship.linesComplete, paused == nil {
                        LineCounts(added: ship.added, removed: ship.removed)
                    }
                }
                .foregroundStyle(Ink.secondary).titleRow()
                let words = marked ? ChangesRow.words : Measure.margin
                ForEach(files, id: \.file.id) { file, tick in
                    HStack(spacing: 0) {
                        if marked {
                            FileMark(file: file, tick: tick) { book.press(file) }
                                .disabled(!book.marks)
                        }
                        NavigationLink(value: WorkRoute(.diff(file.path, of: nil), terminal, on: host)) {
                            FileRow(file: file)
                        }
                        .navigationLinkIndicatorVisibility(.hidden)
                        .accessibilityIdentifier("changes-file-" + file.path)
                    }
                    .listRowInsets(
                        EdgeInsets(top: 0, leading: marked ? 0 : Measure.margin, bottom: 0, trailing: Measure.margin))
                    .alignmentGuide(.listRowSeparatorLeading) { _ in words }
                }
            }
        }
    }
}

/// Whether a file goes into the next commit: a press puts it in whole, or
/// takes it out. A dash says that only a part of it is staged.
private struct FileMark: View {
    let file: ChangedFile
    let tick: ChangesBook.Tick
    let press: () -> Void

    var body: some View {
        if file.unmerged {
            StatusGlyph(state: .failed, size: 18).frame(width: ChangesRow.words, height: Measure.target)
                .accessibilityHidden(true)
        } else {
            Button(action: press) {
                Image(systemName: symbol).font(.title3).dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                    .foregroundStyle(tick == .off ? AnyShapeStyle(.tertiary) : AnyShapeStyle(.primary))
                    .frame(width: ChangesRow.sign).padding(.leading, Measure.margin).padding(.trailing, 12)
                    .frame(minHeight: Measure.target).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(tick == .on ? Text("Unstage \(file.path)") : Text("Stage \(file.path)"))
            .accessibilityAddTraits(tick == .on ? .isSelected : [])
            .accessibilityIdentifier((tick == .on ? "changes-unstage-" : "changes-stage-") + file.path)
        }
    }

    private var symbol: String {
        switch tick {
        case .on: "checkmark.circle.fill"
        case .part: "minus.circle.fill"
        case .off: "circle"
        }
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
private struct CommitSections: View {
    let host: Computer
    let terminal: Terminal
    let book: ChangesBook
    let commits: ChangesBook.Commits
    let ship: ShipStatus?

    var body: some View {
        if !commits.unpushed.isEmpty {
            Section {
                TitleRow(Text("Unpushed commits · \(count(commits.unpushed, last: commits.pushed.isEmpty))"))
                rows(commits.unpushed)
                if commits.more, commits.pushed.isEmpty { more }
            }
        }
        if !commits.pushed.isEmpty {
            Section {
                TitleRow(
                    ship?.remoteless == true
                        ? Text("Commits · \(count(commits.pushed, last: true))")
                        : Text("Pushed commits · \(count(commits.pushed, last: true))"))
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
            NavigationLink(value: WorkRoute(.commit(commit.revision), terminal, on: host)) {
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
    let take: (ChangesSteps.Main) -> Void
    @FocusState private var typing: Bool
    @State private var selection: TextSelection?

    var body: some View {
        let ship = book.ship
        let main = ship.flatMap(ChangesSteps.main)
        VStack(spacing: 0) {
            HostLine(host: host)
            if host.canInteract || book.step != nil { line(ship, main) }
            if let words = book.step?.words {
                MainAction(Text(verbatim: words), busy: true) {}.accessibilityIdentifier("next-step")
            } else if let writing = book.field {
                field(writing)
            } else if let ship, let main {
                let title = ChangesSteps.title(main.step, ship, taking: choice.taken.count)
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
        if book.slow {
            FootLine(text: Text("Still working on the computer…"), id: "changes-still-working")
        } else if book.step?.words != nil {
            EmptyView()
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
    /// only what keeps it from being made.
    private func about(_ writing: ChangesBook.Writing) -> Text? {
        switch writing {
        case .commit:
            if choice.taken.isEmpty { return Text("Choose at least one file.") }
            guard !typing else { return nil }
            return book.hooks
                ? Text("Hooks run on the computer before the commit.")
                : book.signed ? Text("The commit is signed on the computer.") : nil
        case .amend:
            guard let draft = book.amending else { return nil }
            if !draft.on.isEmpty { return Text("\(Onward.plain(draft.on)) has this commit already: the next push replaces it there.") }
            switch choice.taken.count {
            case 0: return Text("Only its message changes: nothing is staged.")
            case 1: return Text("The 1 staged file goes into it too.")
            case let count: return Text("The \(count) staged files go into it too.")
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
        return words.isEmpty || !ship.git ? nil : Text(verbatim: ChatWords.sentences(words))
    }

    private func field(_ writing: ChangesBook.Writing) -> some View {
        @Bindable var book = book
        let count = choice.taken.count
        return Group {
            switch writing {
            case .commit:
                FootField(
                    Text("Message"), text: $book.message.text, selection: $selection, focused: $typing,
                    symbol: "checkmark", name: count == 1 ? Text("Commit 1 File") : Text("Commit \(count) Files"),
                    ready: count > 0 && book.ready && book.step == nil, fieldID: "commit-message",
                    confirmID: "commit-confirm"
                ) {
                    typing = false
                    book.commit()
                } beside: {
                    away
                }
            case .amend:
                FootField(
                    Text("Message"), text: $book.amended.text, selection: $selection, focused: $typing,
                    symbol: "checkmark", name: Text("Amend Last Commit"), ready: book.ready && book.step == nil,
                    fieldID: "amend-message", confirmID: "amend-confirm"
                ) {
                    typing = false
                    book.amend()
                } beside: {
                    away
                }
            }
        }
        .accessibilityAction(.escape) { book.stopWriting() }
    }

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
    let notes: WorkRoute
    let take: (ChangesSteps.Other) -> Void
    @PageStack private var stack

    nonisolated static func == (a: Self, b: Self) -> Bool { a.book === b.book && a.notes == b.notes }

    var body: some View {
        let ship = book.ship
        let choice = book.choice
        let count = book.notes.notes.count
        if count > 0 {
            Section {
                Button("Review Notes · \(count)", systemImage: "text.bubble") { stack.open(notes) }
                    .accessibilityIdentifier("review-notes")
            }
        }
        if let ship, ship.git, book.item != nil {
            // Git takes no step until its programs are allowed.
            let off = !book.ready || book.step != nil || ChangesSteps.waits(ship)
            let groups = ChangesSteps.others(ship, choice: choice, canDelete: book.item?.canDelete == true)
            ForEach(groups, id: \.self) { group in
                Section {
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
        }
    }
}

/// What Changes asks over itself: a question before a step, what was
/// refused, and the pull request's form.
private struct ChangesAsking: ViewModifier {
    @Bindable var book: ChangesBook
    let output: WorkRoute
    @PageStack private var stack

    func body(content: Content) -> some View {
        content
            .inSystemInk {
                $0.alert("A hook refused the commit", isPresented: $book.refused) {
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
                Button("OK", role: .cancel) {}
            } message: {
                Text(verbatim: ChatWords.sentences(book.issue ?? ""))
            }
            .sheet(isPresented: $book.proposing) {
                if let draft = Binding($book.proposal) {
                    NavigationStack {
                        PullRequestForm(draft: draft, ready: book.ready && book.step == nil) { book.openPullRequest() }
                    }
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
