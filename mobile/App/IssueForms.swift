import MoonshipBridge
import SwiftUI

/// What is being written on issues, until GitHub has it: a new issue, a
/// program's draft as it was changed here, and each issue's comment. The
/// phone keeps it, through a closed sheet and the end of the app.
@MainActor @Observable
final class IssueWriting {
    /// An issue being written.
    struct Form: Codable, Equatable {
        var project: IssueProject
        var title = "", words = ""
        var label: String?
        /// Set when it goes out, until an answer comes: GitHub may have it.
        var sent: Sent?

        /// Nothing was written in it.
        var blank: Bool { (title + words).allSatisfy(\.isWhitespace) }
    }
    struct Comment: Codable, Equatable {
        var words = ""
        var sent: Sent?
    }
    /// What went out, and when.
    struct Sent: Codable, Equatable {
        var title = ""
        let words: String
        let at: Double

        /// Whether something of GitHub's is this: said by the same person,
        /// in the same words, since. The two clocks need not agree.
        func same(_ said: String, _ mine: String, at created: Double) -> Bool {
            func plain(_ text: String) -> String {
                text.replacing("\r\n", with: "\n").trimmingCharacters(in: .whitespacesAndNewlines)
            }
            return plain(said) == plain(mine) && created > at - 600
        }
    }
    /// What its sheet shows.
    enum Sheet: Hashable, Identifiable {
        case issue
        case comment(IssueAt)
        var id: Self { self }
    }

    private struct Kept: Codable, Equatable {
        var new: Form?
        /// Programs' drafts by their ids, where they were changed here.
        var drafts = [String: Form]()
        var comments = [String: Comment]()
        /// Drafts that were sent or let go and the computer they are on,
        /// until that one knows.
        var gone = [String: UUID]()
    }
    private static let key = "issue-words"

    @ObservationIgnored private let store: UserDefaults
    private var kept: Kept {
        didSet { if kept != oldValue { store.set(try? JSONEncoder().encode(kept), forKey: Self.key) } }
    }
    var sheet: Sheet?
    /// The program's draft that is open; nil for one's own new issue.
    private(set) var draft: IssueDraft?
    private var now: Form?
    /// What is on its way.
    private var going: Sheet?
    var sending: Bool { going != nil }
    /// Why something was not sent, each said in its own sheet.
    private var refusals = [Sheet: String]()
    var refused: String? { sheet.flatMap { refusals[$0] } }

    init(store: UserDefaults = .standard) {
        self.store = store
        kept = store.data(forKey: Self.key).flatMap { try? JSONDecoder().decode(Kept.self, from: $0) } ?? Kept()
    }

    // MARK: An issue

    /// New Issue, in `project`; what was written of one before is back.
    func begin(in project: IssueProject) {
        show(nil, kept.new ?? Form(project: project))
    }

    /// A program's draft, as it wrote it or as it was changed here since.
    func open(_ draft: IssueDraft, in project: IssueProject) {
        show(draft, kept.drafts[draft.id] ?? Form(project: project, title: draft.title, words: draft.body))
    }

    /// Opens a form. One that is on its way stays the one that is open until
    /// its answer is here, and the same one comes back with why it was refused.
    private func show(_ draft: IssueDraft?, _ form: Form) {
        if going != .issue, draft != self.draft || form != now {
            self.draft = draft
            now = form
            refusals[.issue] = nil
        }
        sheet = .issue
    }

    /// The issue that is open.
    var form: Form? {
        get { now }
        set {
            now = newValue
            if let draft {
                kept.drafts[draft.id] = changed ? newValue : nil
            } else {
                kept.new = changed ? newValue : nil
            }
        }
    }

    /// Whether it can still go to another project: one that went out with no
    /// answer may be there, and is looked for where it was sent.
    var movable: Bool { now?.sent == nil }

    /// Puts it in another project, whose labels are its own.
    func move(to project: IssueProject) {
        guard movable, project != now?.project else { return }
        form?.project = project
        form?.label = nil
    }

    /// Something in it would be lost with it.
    var changed: Bool {
        guard let now else { return false }
        guard let draft else { return !now.blank || now.sent != nil }
        return now != Form(project: now.project, title: draft.title, words: draft.body)
    }

    /// Lets go what was written; a program's draft stays as that wrote it.
    func discard() {
        if let draft { kept.drafts[draft.id] = nil } else { kept.new = nil }
        close()
    }

    private func close() {
        if sheet == .issue { sheet = nil }
        refusals[.issue] = nil
        now = nil
        draft = nil
    }

    /// Makes the issue: its number, or nil, with why in `refused`. One that
    /// went out before with no answer is looked for first: it is not made twice.
    func make(_ ask: IssueBook.Ask) async -> Int? {
        guard !sending, let form = now, let title = lackless(form) else { return nil }
        let root = form.project.root
        going = .issue
        refusals[.issue] = nil
        defer { going = nil }

        /// The one made of what went out; as it is written by now.
        func found(_ sent: Sent) async -> Result<Int?, Refusal> {
            let answer = await ask(["issues", "list", root, "--state", "all", "--mine"])
            guard case .success(let value) = answer, let list = IssueListing(value) else {
                if case .failure(let why) = answer { return .failure(why) }
                return .failure(.unread)
            }
            guard let made = list.issues.first(where: { sent.same($0.title, sent.title, at: $0.created) }) else {
                return .success(nil)
            }
            if title != sent.title || form.words != sent.words,
                case .failure(let why) = await ask(["issues", "edit", root, String(made.number), title, form.words])
            {
                return .failure(why)
            }
            return .success(made.number)
        }

        if let sent = form.sent {
            switch await found(sent) {
            case .success(let number?): return ended(number)
            case .success(nil): break
            case .failure(let why):
                refusals[.issue] = IssueWords.refusal(why.words)
                return nil
            }
        }
        let sent = Sent(title: title, words: form.words, at: Date.now.timeIntervalSince1970)
        self.form?.sent = sent
        switch await ask(["issues", "new", root, title, form.words] + (form.label.map { ["--label", $0] } ?? [])) {
        case .success(let answer): return ended(answer["number"]?.int ?? 0)
        case .failure(let why):
            if !why.unanswered {
                self.form?.sent = nil
            } else if case .success(let number?) = await found(sent) {
                return ended(number)
            }
            refusals[.issue] = IssueWords.refusal(why.words)
            return nil
        }
    }

    /// Its title, where it can go as it is; else why not is said.
    private func lackless(_ form: Form) -> String? {
        let title = form.title.trimmingCharacters(in: .whitespacesAndNewlines)
        if title.isEmpty {
            refusals[.issue] = String(localized: "An issue needs a title.")
        } else if title.unicodeScalars.count > 256 || form.words.unicodeScalars.count > 65_536 {
            refusals[.issue] = ChatWords.sentences(
                "An issue needs a title of at most 256 characters, and words of at most 65,536.")
        } else {
            return title
        }
        return nil
    }

    private func ended(_ number: Int) -> Int {
        if let draft, let now { drop(draft, on: now.project.computer) } else { kept.new = nil }
        close()
        return number
    }

    /// A program's draft goes: it was sent, or the person let it go.
    func drop(_ draft: IssueDraft, on computer: UUID) {
        kept.drafts[draft.id] = nil
        kept.gone[draft.id] = computer
        if self.draft == draft { close() }
    }

    /// Whether a draft is only there until its computer knows it is gone.
    func dropped(_ draft: IssueDraft) -> Bool { kept.gone[draft.id] != nil }

    /// Tells a computer which of its drafts are gone.
    func sweep(_ computer: UUID, _ ask: IssueBook.Ask) async {
        for (id, _) in kept.gone.filter({ $0.value == computer }) {
            guard case .success = await ask(["issues", "drop-draft", id]) else { return }
            kept.gone[id] = nil
        }
    }

    // MARK: A comment

    private func key(_ at: IssueAt) -> String { "\(at.project.computer.uuidString) \(at.project.root)#\(at.number)" }

    func comment(on at: IssueAt) -> String { kept.comments[key(at)]?.words ?? "" }

    func write(_ words: String, on at: IssueAt) {
        let key = key(at)
        kept.comments[key, default: Comment()].words = words
        if words.isEmpty, kept.comments[key]?.sent == nil { kept.comments[key] = nil }
    }

    func openComment(on at: IssueAt) { sheet = .comment(at) }

    func discardComment(on at: IssueAt) {
        kept.comments[key(at)] = nil
        refusals[.comment(at)] = nil
        if sheet == .comment(at) { sheet = nil }
    }

    /// Sends the comment on an issue; whether GitHub has it. One that went
    /// out before with no answer is looked for first: it is not said twice.
    func send(on at: IssueAt, _ book: IssueBook, _ ask: IssueBook.Ask) async -> Bool {
        let key = key(at)
        guard !sending, let comment = kept.comments[key], !comment.words.allSatisfy(\.isWhitespace) else {
            return false
        }
        guard comment.words.unicodeScalars.count <= 65_536 else {
            refusals[.comment(at)] = ChatWords.sentences("A comment needs words, at most 65,536 characters of them.")
            return false
        }
        going = .comment(at)
        refusals[.comment(at)] = nil
        defer { going = nil }
        func ended() -> Bool {
            discardComment(on: at)
            return true
        }
        if let sent = comment.sent {
            guard let view = await book.look(at.number, ask) else {
                refusals[.comment(at)] = String(localized: "The computer did not answer. Try again.")
                return false
            }
            if said(sent, in: view) {
                if sent.words == comment.words { return ended() }
                kept.comments[key]?.sent = nil
                refusals[.comment(at)] = String(
                    localized: "It arrived as you first wrote it. Press again to send this too.")
                return false
            }
        }
        let sent = Sent(words: comment.words, at: Date.now.timeIntervalSince1970)
        kept.comments[key]?.sent = sent
        switch await ask(["issues", "comment", at.project.root, String(at.number), comment.words]) {
        case .success:
            await book.look(at.number, ask)
            return ended()
        case .failure(let why):
            if !why.unanswered {
                kept.comments[key]?.sent = nil
            } else if let view = await book.look(at.number, ask), said(sent, in: view) {
                return ended()
            }
            refusals[.comment(at)] = IssueWords.refusal(why.words)
            return false
        }
    }

    private func said(_ sent: Sent, in view: IssueView) -> Bool {
        view.issue.comments.contains { $0.author == view.viewer && sent.same($0.body, sent.words, at: $0.created) }
    }

    /// An issue was read: a comment that went out with no answer, and is
    /// there, is no longer one to be sent.
    func settle(_ view: IssueView, of at: IssueAt) {
        let key = key(at)
        guard !sending, let comment = kept.comments[key], let sent = comment.sent, sent.words == comment.words,
            said(sent, in: view)
        else { return }
        kept.comments[key] = nil
    }
}

/// New Issue, or a program's draft: read, changed, then sent or let go.
struct IssueFormSheet: View {
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @State private var discarding = false
    @State private var dropping: IssueDraft?
    @FocusState private var typing: Bool

    private var place: IssuesPlace { fleet.issuesPlace }
    private var writing: IssueWriting { place.writing }
    private var project: IssueProject? { writing.form?.project }
    private var host: Computer? { fleet.computers.first { $0.id == project?.computer } }

    private func field(_ path: WritableKeyPath<IssueWriting.Form, String>) -> Binding<String> {
        Binding(get: { writing.form?[keyPath: path] ?? "" }, set: { writing.form?[keyPath: path] = $0 })
    }

    var body: some View {
        NavigationStack {
            ScrollViewReader { scroll in
                Form {
                    top
                    Section {
                        TextField(
                            "Title", text: field(\.title), prompt: Text("Title").foregroundStyle(Ink.tertiary),
                            axis: .vertical
                        )
                        .lineLimit(1...3).focused($typing).accessibilityIdentifier("issue-title")
                        TextField(
                            "Steps to see it, and what you expected", text: field(\.words),
                            prompt: Text("Steps to see it, and what you expected").foregroundStyle(Ink.tertiary),
                            axis: .vertical
                        )
                        .lineLimit(4...10).accessibilityIdentifier("issue-words")
                    }
                    Section {
                        projects
                        labels
                    }
                    if let draft = writing.draft {
                        Section {
                            Button("Discard Draft…", role: .destructive) { dropping = draft }
                                .accessibilityIdentifier("issue-discard-ask")
                                .askBeside(Text("Discard the draft “\(draft.title)”?"), item: $dropping) { draft in
                                    Button("Discard Draft", role: .destructive) { drop(draft) }
                                        .accessibilityIdentifier("issue-discard")
                                }
                        }
                    }
                }
                .labeledContentStyle(ValueRow())
                .disabled(writing.sending)
                .onChange(of: writing.refused) { _, refused in
                    if refused != nil { withAnimation { scroll.scrollTo("refused", anchor: .top) } }
                }
            }
            .navigationTitle("New Issue").navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel", systemImage: "xmark") {
                        if writing.changed { discarding = true } else { writing.discard() }
                    }
                    .disabled(writing.sending).accessibilityIdentifier("issue-cancel")
                    .askBeside(
                        writing.draft == nil ? Text("Discard what you wrote?") : Text("Discard your edits?"),
                        isPresented: $discarding
                    ) {
                        Button("Discard", role: .destructive) { writing.discard() }
                            .accessibilityIdentifier("issue-cancel-discard")
                    }
                }
                ToolbarItem(placement: .confirmationAction) {
                    if writing.sending {
                        ProgressView().accessibilityLabel(Text("Making…"))
                    } else {
                        Button("Make Issue", systemImage: "checkmark", action: make)
                            .tint(Brand.blue).disabled(host?.canInteract != true)
                            .accessibilityIdentifier("issue-make")
                    }
                }
            }
        }
        .sheetGround(theme.raisedSheet)
        // A swipe down leaves what was written as it is; not while it goes.
        .interactiveDismissDisabled(writing.sending)
        .tint(.primary)
        .task(id: Asked(of: project, reached: host?.canInteract == true)) {
            // The labels to choose from, where its list was not read yet.
            guard let host, let project, host.canInteract, place.book(project).listing == nil else { return }
            await place.book(project).read(IssueFilter(), host.projectAnswer)
        }
        .onAppear { typing = writing.draft == nil }
        .accessibilityIdentifier("issue-form")
    }

    @ViewBuilder private var top: some View {
        let away = host.map { !$0.online } ?? false
        if writing.refused != nil || writing.draft != nil || away {
            Section {
                if let refused = writing.refused {
                    Text(verbatim: refused).foregroundStyle(Ink.failedText).id("refused")
                        .accessibilityIdentifier("issue-refused")
                }
                if let host, away {
                    LabeledContent {
                        if host.state == .dialing {
                            ProgressView()
                        } else {
                            Button("Connect") { host.connect() }.foregroundStyle(Brand.blue)
                        }
                    } label: {
                        Text("\(fleet.computerName(host)) is offline")
                    }
                }
                if let draft = writing.draft {
                    Text("Drafted by \(TaskWords.madeBy(draft.by)). Nothing goes to GitHub until you press Make Issue.")
                        .foregroundStyle(Ink.waitingText)
                }
            }
            .font(.subheadline)
        }
    }

    @ViewBuilder private var projects: some View {
        let offered = fleet.issueProjects.filter { !place.offGitHub($0) }
        if let project, writing.draft == nil, writing.movable, offered.contains(where: { $0 != project }) {
            Picker("Project", selection: Binding(get: { project }, set: { writing.move(to: $0) })) {
                if !offered.contains(project) { Text(verbatim: fleet.issueProjectName(project)).tag(project) }
                ForEach(offered, id: \.self) { Text(verbatim: fleet.issueProjectName($0)).tag($0) }
            }
            .accessibilityIdentifier("issue-form-project")
        } else if let project {
            LabeledContent("Project") { Text(verbatim: fleet.issueProjectName(project)) }
        }
    }

    @ViewBuilder private var labels: some View {
        let names = (project.map { place.book($0) }?.listing?.labels ?? []).map(\.name)
        Picker("Label", selection: Binding(get: { writing.form?.label }, set: { writing.form?.label = $0 })) {
            Text("None").tag(String?.none)
            if let label = writing.form?.label, !names.contains(label) {
                Text(verbatim: label).tag(String?.some(label))
            }
            ForEach(names, id: \.self) { Text(verbatim: $0).tag(String?.some($0)) }
        }
        .disabled(names.isEmpty).accessibilityIdentifier("issue-form-label")
    }

    private func make() {
        guard let host, let project, host.canInteract else { return }
        let place = place
        let book = place.book(project)
        let ask = host.projectAnswer
        typing = false
        Task {
            guard let number = await writing.make(ask) else {
                if writing.form?.title.allSatisfy(\.isWhitespace) == true { typing = true }
                return
            }
            // Its own project's, whichever list was in front; not under
            // something else that is written since.
            let free = writing.sheet == nil
            if free { place.show(project) }
            if number > 0 {
                let at = IssueAt(project: project, number: number)
                if free { place.chosen = at }
                place.say(String(localized: "Issue #\(String(number)) was made."), about: at)
                await book.look(number, made: true, ask)
            }
            await writing.sweep(project.computer, ask)
            await book.readDrafts(ask)
        }
    }

    private func drop(_ draft: IssueDraft) {
        guard let project else { return }
        let book = place.book(project)
        let writing = writing
        let ask = host?.projectAnswer
        writing.drop(draft, on: project.computer)
        Task {
            guard let ask else { return }
            await writing.sweep(project.computer, ask)
            await book.readDrafts(ask)
        }
    }
}

/// A comment on one issue.
struct IssueCommentSheet: View {
    let at: IssueAt
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @State private var discarding = false
    @FocusState private var typing: Bool

    private var writing: IssueWriting { fleet.issuesPlace.writing }
    private var host: Computer? { fleet.computers.first { $0.id == at.project.computer } }

    var body: some View {
        let words = writing.comment(on: at)
        let blank = words.allSatisfy(\.isWhitespace)
        NavigationStack {
            Form {
                if let refused = writing.refused {
                    Section {
                        Text(verbatim: refused).font(.subheadline).foregroundStyle(Ink.failedText)
                            .accessibilityIdentifier("issue-comment-refused")
                    }
                }
                Section {
                    TextField(
                        "Write a comment", text: Binding(get: { words }, set: { writing.write($0, on: at) }),
                        prompt: Text("Write a comment").foregroundStyle(Ink.tertiary), axis: .vertical
                    )
                    .lineLimit(5...14).focused($typing).accessibilityIdentifier("issue-comment-words")
                }
            }
            .disabled(writing.sending)
            .navigationTitle("Comment on #\(String(at.number))").navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel", systemImage: "xmark") {
                        if blank { writing.discardComment(on: at) } else { discarding = true }
                    }
                    .disabled(writing.sending).accessibilityIdentifier("issue-comment-cancel")
                    .askBeside(Text("Discard what you wrote?"), isPresented: $discarding) {
                        Button("Discard", role: .destructive) { writing.discardComment(on: at) }
                            .accessibilityIdentifier("issue-comment-discard")
                    }
                }
                ToolbarItem(placement: .confirmationAction) {
                    if writing.sending {
                        ProgressView().accessibilityLabel(Text("Commenting…"))
                    } else {
                        Button("Comment", systemImage: "checkmark", action: send)
                            .tint(Brand.blue).disabled(blank || host?.canInteract != true)
                            .accessibilityIdentifier("issue-comment")
                    }
                }
            }
        }
        .sheetGround(theme.raisedSheet)
        // A swipe down leaves what was written as it is; not while it goes.
        .interactiveDismissDisabled(writing.sending)
        .tint(.primary)
        .onAppear { typing = true }
        .accessibilityIdentifier("issue-comment-form")
    }

    private func send() {
        guard let host, host.canInteract else { return }
        let place = fleet.issuesPlace
        let book = place.book(at.project)
        Task {
            if await place.writing.send(on: at, book, host.projectAnswer) {
                place.say(String(localized: "Commented."), about: at)
            }
        }
    }
}
