import MoonshipBridge
import SwiftUI

/// The branches a repository can switch to, as the computer last read them.
struct BranchChoice: Identifiable, Equatable {
    /// The key of the list: a switch is to what it showed.
    let id: String
    let current: String
    /// How many files are changed and not committed.
    let changed: Int
    let local, remote: [String]
    /// Checked out in another folder, which Git lets no second one have.
    let held: [Held]

    struct Held: Equatable {
        let branch, folder: String
    }

    init?(_ answer: ChatValue) {
        guard let key = answer["key"]?.string else { return nil }
        id = key
        current = answer["current"]?.string ?? ""
        // A computer of before says only that some are.
        changed = answer["changed"]?.int ?? (answer["changed"]?.bool == true ? 1 : 0)
        local = Array((answer["local"]?.strings ?? []).prefix(300))
        remote = Array((answer["remote"]?.strings ?? []).prefix(300))
        held = (answer["held"]?.object ?? [:]).prefix(300)
            .compactMap { branch, folder in folder.string.map { Held(branch: branch, folder: $0) } }
            .sorted { $0.branch < $1.branch }
    }

    /// A row of the list, by what a press on it does.
    enum Row: Identifiable, Hashable {
        case local(String), remote(String), held(String, folder: String)
        /// A branch no one has yet, made from the one checked out.
        case new(String)
        var id: Self { self }
        var name: String {
            switch self {
            case .local(let name), .remote(let name), .held(let name, _), .new(let name): name
            }
        }
    }

    /// The rows for what is typed, by kind: those that hold it, then a new
    /// branch of that name where there is none and Git would take it.
    func rows(for typed: String) -> [(kind: Kind, rows: [Row])] {
        let typed = typed.trimmingCharacters(in: .whitespacesAndNewlines)
        func fits(_ name: String) -> Bool {
            typed.isEmpty || name.range(of: typed, options: [.caseInsensitive, .diacriticInsensitive]) != nil
        }
        let known =
            typed == current || local.contains(typed) || held.contains { $0.branch == typed }
            || remote.contains { $0.split(separator: "/", maxSplits: 1).last.map(String.init) == typed }
        let groups: [(Kind, [Row])] = [
            (.here, local.filter(fits).map(Row.local)), (.remotes, remote.filter(fits).map(Row.remote)),
            (.folders, held.filter { fits($0.branch) }.map { Row.held($0.branch, folder: $0.folder) }),
            (.new, Self.valid(typed) && !known ? [.new(typed)] : []),
        ]
        return groups.filter { !$0.1.isEmpty }.map { (kind: $0.0, rows: $0.1) }
    }

    enum Kind: Hashable { case here, remotes, folders, new }

    /// The folder another branch is checked out in, by its name. A piece of
    /// work in several repositories has a worktree of each, under the name that
    /// each has in the project (`home`): that alone says nothing of which work
    /// it is, so the folder before it is named too, as in "fix-login/server".
    static func place(_ folder: String, of home: String?) -> String {
        let (parts, own) = (folder.split(separator: "/"), (home ?? "").split(separator: "/"))
        let alike = zip(parts.reversed(), own.reversed()).prefix { $0 == $1 }.count
        return parts.isEmpty ? folder : parts.suffix(alike + 1).joined(separator: "/")
    }

    /// No branch has what is typed in its name, and Git takes it for no new one.
    func refuses(_ typed: String) -> Bool {
        let typed = typed.trimmingCharacters(in: .whitespacesAndNewlines)
        return !typed.isEmpty && !Self.valid(typed) && rows(for: typed).isEmpty
    }

    /// A name Git takes for a branch, as the window tells it.
    static func valid(_ name: String) -> Bool {
        guard let first = name.first, let last = name.last else { return false }
        let never = ["..", "//", "@{"]
        return !"-/.".contains(first) && !"/.".contains(last) && !name.hasSuffix(".lock") && name != "@"
            && !never.contains(where: name.contains)
            && !name.unicodeScalars.contains {
                CharacterSet.controlCharacters.union(.whitespacesAndNewlines).contains($0) || "~^:?*[\\".unicodeScalars.contains($0)
            }
    }
}

/// Switch Branch: the repository's branches under the system's search. A name
/// no branch has makes one from here. A press switches and goes back to
/// Changes, which says how it went.
struct BranchesPage: View {
    let host: Computer
    let terminal: Terminal
    /// Which of the workspace's repositories it is about, where it has several.
    var repository: Data?
    @PageStack private var stack
    @State private var choice: BranchChoice?
    @State private var failure: String?
    @State private var typed = ""
    @State private var reading = 0

    var body: some View {
        let book = host.projects.changes(of: terminal, on: host, in: repository)
        List {
            if let choice {
                Section {
                    row(Text(verbatim: ReviewSource.visible(choice.current)), current: true)
                        .accessibilityElement(children: .combine)
                        .listRowSeparator(.hidden, edges: .top)
                    Group {
                        if book.agentWorks {
                            Text("An agent is working in this folder. Wait for it to finish before switching branches.")
                        } else if choice.changed > 0 {
                            Text(
                                choice.changed == 1
                                    ? "1 changed file comes along to the branch you choose."
                                    : "\(choice.changed) changed files come along to the branch you choose."
                            )
                        }
                        if choice.refuses(typed) { Text("No branch of that name. Git does not take it as a new one.") }
                    }
                    .font(.subheadline).foregroundStyle(Ink.secondary)
                }
                .listRowInsets(ChangesRow.insets)
                ForEach(choice.rows(for: typed), id: \.kind) { group in
                    Section {
                        TitleRow(title(group.kind))
                        ForEach(group.rows) { row in self.row(row, choice, book) }.listRowInsets(ChangesRow.insets)
                    }
                }
            }
        }
        .listStyle(.plain)
        .overlay {
            if let failure {
                RetryNotice(error: failure) { reading += 1 }
            } else if choice == nil {
                ProgressView()
            }
        }
        .scrollDismissesKeyboard(.interactively)
        .clearTop()
        .searchable(
            text: $typed, placement: .navigationBarDrawer(displayMode: .always),
            prompt: Text("Switch to a branch, or name a new one")
        )
        .literalInput()
        .onAppear { if typed.isEmpty { typed = book.newBranch } }
        .onChange(of: typed) { if typed.isEmpty { book.newBranch = "" } }
        .background { SearchFieldName(id: "branch-search").frame(width: 0, height: 0) }
        .navigationTitle("Switch Branch").navigationBarTitleDisplayMode(.inline)
        .barSubtitle(book.name)
        .task(id: reading) {
            failure = nil
            guard let item = book.item else {
                failure = String(localized: "This tab is in no workspace of a project.")
                return
            }
            switch await host.projectAnswer(["branches", item.id.word]) {
            case .success(let answer): choice = BranchChoice(answer)
            case .failure(let refusal): failure = refusal.words
            }
        }
        // Reached anew after it could not be read: it is read by itself, once
        // the computer has told its workspaces again.
        .onChange(of: host.canInteract && book.item != nil) { _, can in if can, failure != nil { reading += 1 } }
    }

    private func title(_ kind: BranchChoice.Kind) -> LocalizedStringKey {
        switch kind {
        case .here: "On this computer"
        case .remotes: "On its remotes"
        case .folders: "In other folders"
        case .new: "New"
        }
    }

    @ViewBuilder private func row(_ row: BranchChoice.Row, _ choice: BranchChoice, _ book: ChangesBook) -> some View {
        let name = Text(verbatim: ReviewSource.visible(row.name))
        switch row {
        case .held(_, let folder):
            // Another workspace's: that one is opened instead.
            let place = BranchChoice.place(folder, of: host.projects.repository(book.key)?.folder)
            self.row(name.foregroundStyle(Ink.secondary), aside: Text("in \(ReviewSource.visible(place))"))
                .accessibilityElement(children: .combine)
        case .new(let name):
            press(row, choice, book) {
                self.row(Text("New Branch “\(name)”"), aside: Text("from \(ReviewSource.visible(choice.current))"), symbol: "plus")
            }
            .accessibilityIdentifier("branch-new")
        case .local, .remote:
            press(row, choice, book) { self.row(name) }
                .accessibilityIdentifier("branch-" + row.name)
        }
    }

    private func press(
        _ row: BranchChoice.Row, _ choice: BranchChoice, _ book: ChangesBook, @ViewBuilder label: () -> some View
    ) -> some View {
        Button {
            if case .new = row {
                book.switchBranch(choice, to: row.name, new: true)
            } else {
                book.switchBranch(choice, to: row.name, new: false)
            }
            stack.back(from: WorkRoute(.branches, terminal, on: host, in: repository))
        } label: {
            label()
        }
        .buttonStyle(.plain).disabled(!book.ready || book.step != nil || book.agentWorks)
    }

    private func row(
        _ name: Text, aside: Text? = nil, symbol: String = "arrow.triangle.branch", current: Bool = false
    ) -> some View {
        let aside = aside?.font(.subheadline).foregroundStyle(Ink.secondary)
        return HStack(spacing: 12) {
            RowSign(symbol: symbol)
            // Two long names stand one under the other.
            ViewThatFits(in: .horizontal) {
                HStack(spacing: 0) {
                    name
                    Spacer(minLength: 12)
                    aside
                }
                .lineLimit(1)
                VStack(alignment: .leading, spacing: 2) {
                    name
                    aside
                }
                .lineLimit(2).truncationMode(.middle).frame(maxWidth: .infinity, alignment: .leading)
            }
            if current {
                Image(systemName: "checkmark").foregroundStyle(Brand.blue).fontWeight(.semibold)
                    .accessibilityLabel("Current")
            }
        }
        .contentShape(.rect)
    }
}

/// The files of one commit, each opening its changes there.
struct CommitPage: View {
    let host: Computer
    let terminal: Terminal
    /// Which of the workspace's repositories it is about, where it has several.
    var repository: Data?
    let commit: ReviewRevision
    @State private var repo: Repository?
    @State private var failure: String?
    @State private var reading = 0

    var body: some View {
        List {
            Section {
                VStack(alignment: .leading, spacing: 6) {
                    Text(verbatim: ReviewSource.visible(commit.name)).font(.title3.weight(.semibold))
                        .fixedSize(horizontal: false, vertical: true)
                    let about = [commit.detail, commit.short].filter { !$0.isEmpty }.joined(separator: " · ")
                    if !about.isEmpty { Text(verbatim: about).font(.subheadline).foregroundStyle(Ink.secondary) }
                }
                .accessibilityElement(children: .combine)
                .listRowSeparator(.hidden, edges: .top)
                .listRowInsets(ChangesRow.insets)
            }
            if let repo, !repo.changes.isEmpty {
                Section {
                    TitleRow(repo.changes.count == 1 ? "1 file" : "\(repo.changes.count) files")
                    ForEach(repo.changes) { change in
                        let file = ChangedFile([change], lines: nil)
                        let diff = WorkRoute(.diff(file.path, of: commit), terminal, on: host, in: repository)
                        NavigationLink(value: diff) { FileRow(file: file) }
                        .navigationLinkIndicatorVisibility(.hidden)
                        .listRowInsets(
                            EdgeInsets(top: 0, leading: Measure.margin, bottom: 0, trailing: Measure.margin))
                        .accessibilityIdentifier("commit-file-" + file.path)
                    }
                }
            }
        }
        .listStyle(.plain)
        .overlay {
            if let failure {
                RetryNotice(error: failure) { reading += 1 }
            } else if repo == nil {
                ProgressView()
            } else if repo?.changes.isEmpty == true {
                ContentUnavailableView("This commit changes no file", systemImage: "doc")
            }
        }
        .navigationTitle("Commit").navigationBarTitleDisplayMode(.inline)
        .barSubtitle(host.projects.changes(of: terminal, on: host, in: repository).name)
        .task(id: reading) {
            failure = nil
            do {
                repo = try await host.projects.changes(of: terminal, on: host, in: repository).list(of: commit)
            } catch { if !Task.isCancelled { failure = error.localizedDescription } }
        }
        // Reached anew after it could not be read: it is read by itself.
        .onChange(of: host.canInteract) { _, can in if can, failure != nil { reading += 1 } }
    }
}

/// Open Pull Request: the title and the description the computer proposes, to
/// change, and whether it starts as a draft. What is typed stays when the
/// form is put away.
struct PullRequestForm: View {
    @Binding var draft: PullDraft
    /// The computer can open it now.
    let ready: Bool
    let open: () -> Void
    @Environment(\.dismiss) private var dismiss
    @FocusState private var typing: Field?

    private enum Field { case title, text }

    private var tooLong: Bool { draft.text.utf8.count > 24_576 }
    private var whole: Bool {
        let title = draft.title.trimmingCharacters(in: .whitespacesAndNewlines)
        return !title.isEmpty && draft.title.utf8.count <= 512 && !title.contains(where: \.isNewline) && !tooLong
    }

    var body: some View {
        Form {
            Section {
                TextField(
                    "Title", text: $draft.title, prompt: Text("Title").foregroundStyle(Ink.tertiary), axis: .vertical
                )
                .lineLimit(1...4).focused($typing, equals: .title).accessibilityIdentifier("pull-request-title")
                // A title is one line: Return goes on to the description.
                .onChange(of: draft.title) { before, title in
                    guard title.contains(where: \.isNewline) else { return }
                    let same = title.filter { !$0.isNewline } == before
                    draft.title = same ? before : title.split(whereSeparator: \.isNewline).joined(separator: " ")
                    typing = .text
                }
                TextField(
                    "Description", text: $draft.text, prompt: Text("Description").foregroundStyle(Ink.tertiary),
                    axis: .vertical
                )
                .lineLimit(5...14).focused($typing, equals: .text).accessibilityIdentifier("pull-request-body")
            } footer: {
                if tooLong {
                    Text("The description is too long. Shorten it to open the pull request.")
                        .foregroundStyle(Ink.waitingText)
                }
            }
            Section {
                LabeledContent("Repository") { Text(verbatim: draft.preview.repo).lineLimit(1).truncationMode(.middle) }
                LabeledContent("Branch") {
                    Text(verbatim: Onward.plain(draft.preview.branch) + " → " + Onward.plain(draft.preview.base))
                        .lineLimit(2).multilineTextAlignment(.trailing)
                }
                Toggle("Draft", isOn: $draft.draft).toggleStyle(GreenSwitch())
                    .accessibilityIdentifier("pull-request-draft")
            }
        }
        .labeledContentStyle(ValueRow())
        .navigationTitle("Open Pull Request").navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) {
                Button("Cancel", systemImage: "xmark") { dismiss() }.keyboardShortcut(.cancelAction)
            }
            ToolbarItem(placement: .confirmationAction) {
                Button("Open", systemImage: "checkmark", action: open).tint(Brand.blue).disabled(!whole || !ready)
                    .keyboardShortcut(.return, modifiers: .command)
                    .accessibilityIdentifier("pull-request-open")
            }
        }
        .presentationDetents([.large])
        .onAppear { typing = .title }
    }
}

/// What a hook printed that refused a commit, with the agent to fix it as
/// the page's one action.
struct HookRefusalPage: View {
    let host: Computer
    let terminal: Terminal
    /// Which of the workspace's repositories it is about, where it has several.
    var repository: Data?
    @State private var handing: HandedWords?

    var body: some View {
        let book = host.projects.changes(of: terminal, on: host, in: repository)
        let output = book.refusal?.output ?? ""
        PrintedText(output)
            .overlay {
                // Another commit was made meanwhile.
                if book.refusal == nil {
                    ContentUnavailableView("Its log is empty", systemImage: "doc.text")
                }
            }
            .pageFoot {
                VStack(spacing: 0) {
                    HostLine(host: host)
                    if let refusal = book.refusal {
                        if let result = book.result { FootLine(text: Text(verbatim: ChatWords.sentences(result))) }
                        MainAction("Ask an Agent to Fix It") {
                            handing = HandedWords(book.about(refusal.words(on: Onward.plain(book.ship?.branch ?? ""))))
                        }
                        .disabled(!book.ready)
                        .accessibilityIdentifier("refusal-hand")
                    }
                }
                .handsWords($handing, host: host, terminal: terminal) { book.say($0) }
            }
            .navigationTitle("What the Hook Printed").navigationBarTitleDisplayMode(.inline)
            .barSubtitle(book.name)
            .toolbar { PageMenu { PrintedText.Copy(output) } }
    }
}

/// What a program printed, a line at a time, its end in sight first: that is
/// where it says what went wrong.
struct PrintedText: View {
    private let lines: [Line]
    private let title: String

    private struct Line: Identifiable {
        let id: Int
        let text: Substring
    }

    /// `title` says what of it this is, as the step of a check that failed.
    init(_ text: String, title: String = "") {
        let text = String(text.suffix(200_000)).trimmingCharacters(in: .newlines)
        lines = text.isEmpty
            ? []
            : text.split(omittingEmptySubsequences: false, whereSeparator: \.isNewline).enumerated().map {
                Line(id: $0, text: $1)
            }
        self.title = title
    }

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 2) {
                if !title.isEmpty { HeadingWords(Text(verbatim: title)).padding(.bottom, 6) }
                ForEach(lines) { line in
                    Text(verbatim: line.text.isEmpty ? " " : String(line.text.prefix(2000)))
                        .font(.caption.monospaced()).fixedSize(horizontal: false, vertical: true)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, Measure.margin).padding(.vertical, 12)
        }
        .defaultScrollAnchor(lines.isEmpty ? .top : .bottom, for: .initialOffset)
    }

    /// Copies all of it, in a page's menu.
    struct Copy: View {
        private let text: String

        init(_ text: String) { self.text = text }

        var body: some View {
            if !text.isEmpty {
                Button("Copy Log", systemImage: "doc.on.doc") { UIPasteboard.general.string = text }
            }
        }
    }
}
