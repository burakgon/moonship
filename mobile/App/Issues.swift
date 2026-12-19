import MoonshipBridge
import SwiftUI

/// A project's GitHub issues (0.29), asked of the computer the project is
/// on, which alone talks with GitHub: the list with its filters, an issue's
/// page with what a person does with it, and an issue opened as a new
/// workspace whose first words are the issue's.
struct IssueProject: Hashable, Identifiable {
    let computer: UUID
    let root: String
    let name: String
    var id: String { computer.uuidString + "\u{1}" + root }
}

enum IssueWords {
    static func refusal(_ words: String) -> String {
        if words == "Unknown Projects command." || words == "Update Moonship on that computer to see its issues here." {
            return String(localized: "Update Moonship on that computer to see its issues here.")
        }
        return ChatWords.sentences(words)
    }

    static func ago(_ at: Double) -> String {
        at > 0 ? TaskTime.fromNow(at, now: Date.now.timeIntervalSince1970) : ""
    }

    static func state(_ issue: Issue) -> String {
        issue.open
            ? String(localized: "issue.open", defaultValue: "Open")
            : issue.reason == "not_planned" ? String(localized: "Closed as not planned") : String(localized: "Closed")
    }

    static func ink(_ issue: Issue) -> Color { issue.open ? Ink.done : Color(rgb: 0xa371f7) }

    /// The workspace that works on issue `number` of the project at `root`.
    @MainActor static func workspace(_ number: Int, root: String, on host: Computer) -> Projects.Row? {
        host.projects.rows.first { row in
            guard let item = row.workspace, item.root == root else { return false }
            return IssueOfWorkspace.number(name: item.name, branch: item.branch) == number
        }
    }
}

/// A label as GitHub colours it.
struct IssueLabelPill: View {
    let label: IssueLabel
    var body: some View {
        let hex = UInt32(label.color, radix: 16) ?? 0x888888
        Text(verbatim: label.name).font(.caption.weight(.medium)).lineLimit(1)
            .padding(.horizontal, 7).padding(.vertical, 2)
            .background(Color(rgb: hex).opacity(0.22), in: .capsule)
            .overlay(Capsule().strokeBorder(Color(rgb: hex).opacity(0.6), lineWidth: 1))
    }
}

struct IssuesPage: View {
    let computer: UUID?
    let root: String?
    @Environment(Fleet.self) private var fleet
    @State private var chosen: IssueProject?
    @State private var listing: IssueListing?
    @State private var problem: String?
    /// Each list asked, so that only the last asked is shown.
    @State private var asked = 0
    @State private var state = "open"
    @State private var who = "all"
    @State private var label: String?
    @State private var search = ""
    @State private var making = false
    /// What programs in Terminals drafted, for the person to send or let go.
    @State private var drafts = [IssueDraft]()
    @State private var draft: IssueDraft?

    /// Every project of a connected computer that is in Git.
    private var projects: [IssueProject] {
        fleet.computers.filter { $0.online && $0.profile.mode == .moonship }.flatMap { host in
            host.projects.groups.compactMap { group -> IssueProject? in
                guard let primary = group.primary, primary.isGit else { return nil }
                return IssueProject(computer: host.id, root: primary.root, name: host.projects.projectName(group))
            }
        }
    }

    private var host: Computer? { chosen.flatMap { project in fleet.computers.first { $0.id == project.computer } } }
    private var several: Bool { Set(projects.map(\.computer)).count > 1 }
    private var filtered: Bool { !search.isEmpty || label != nil || who != "all" }

    var body: some View {
        List {
            if projects.isEmpty {
                Text("Open a folder of a project on GitHub first: its issues show here.").foregroundStyle(Ink.secondary)
            } else {
                Section { filters }
                Section {
                    if let problem {
                        Text(verbatim: problem).foregroundStyle(Ink.failed)
                        Button("Try Again") { Task { await read() } }
                    } else if let listing, let host, let chosen {
                        ForEach(drafts.filter { $0.root == chosen.root }) { draft in
                            Button {
                                self.draft = draft
                            } label: {
                                HStack(alignment: .firstTextBaseline, spacing: 10) {
                                    Circle().strokeBorder(Ink.secondary, lineWidth: 1.5).frame(width: 9, height: 9)
                                    VStack(alignment: .leading, spacing: 4) {
                                        Text(verbatim: draft.title).lineLimit(2)
                                        Text(
                                            verbatim: String(
                                                localized: "Draft by \(TaskWords.madeBy(draft.by.isEmpty ? "A program" : draft.by)) · not sent")
                                        )
                                        .font(.subheadline).foregroundStyle(Ink.waitingText).lineLimit(1)
                                    }
                                }
                                .contentShape(.rect)
                            }
                            .buttonStyle(.plain)
                        }
                        if listing.issues.isEmpty {
                            Text(filtered ? "No issue fits these filters." : "No issues here.").foregroundStyle(Ink.secondary)
                        }
                        ForEach(listing.issues) { issue in
                            NavigationLink {
                                IssuePage(host: host, project: chosen, number: issue.number, viewer: listing.viewer)
                            } label: {
                                row(issue, on: host, root: chosen.root)
                            }
                            .accessibilityIdentifier("issue-\(issue.number)")
                        }
                    } else {
                        HStack(spacing: 10) {
                            ProgressView()
                            Text("Asking GitHub…").foregroundStyle(Ink.secondary)
                        }
                    }
                }
            }
        }
        .searchable(text: $search, prompt: Text("Search issues"))
        .onSubmit(of: .search) { Task { await read() } }
        .sheetTitle("Issues")
        .toolbar {
            if chosen != nil {
                ToolbarItem(placement: .primaryAction) {
                    Button("New Issue", systemImage: "plus") { making = true }.accessibilityIdentifier("issue-new")
                }
            }
        }
        .sheet(isPresented: $making) {
            if let host, let chosen {
                NavigationStack { NewIssueForm(host: host, project: chosen, draft: nil) { Task { await read() } } }
            }
        }
        .sheet(item: $draft) { draft in
            if let host, let chosen {
                NavigationStack { NewIssueForm(host: host, project: chosen, draft: draft) { Task { await read() } } }
            }
        }
        .task {
            // The first choice reads by its change.
            if chosen == nil { choose() } else { await read() }
        }
        // Projects a computer tells after the page opened.
        .onChange(of: projects.map(\.id)) { if chosen == nil { choose() } }
        .onChange(of: chosen) {
            // Another project's list is never shown under this one's name.
            listing = nil
            problem = nil
            label = nil
            Task { await read() }
        }
        .onChange(of: state) { Task { await read() } }
        .onChange(of: who) { Task { await read() } }
        .onChange(of: label) { Task { await read() } }
        .onChange(of: search) { if search.isEmpty { Task { await read() } } }
        .refreshable { await read() }
        .accessibilityIdentifier("issues-page")
    }

    /// The project asked for, else the first of its computer, else the first.
    private func choose() {
        chosen =
            projects.first { $0.computer == computer && $0.root == root } ?? projects.first { $0.computer == computer }
            ?? projects.first
    }

    @ViewBuilder private var filters: some View {
        if projects.count > 1 {
            Picker("Project", selection: $chosen) {
                ForEach(projects) { project in
                    let computer = fleet.computers.first { $0.id == project.computer }.map(fleet.computerName) ?? ""
                    Text(verbatim: several ? project.name + " · " + computer : project.name).tag(Optional(project))
                }
            }
        }
        Picker("Show", selection: $state) {
            Text(String(localized: "issue.open", defaultValue: "Open")).tag("open")
            Text("Closed").tag("closed")
            Text("Open and Closed").tag("all")
        }
        Picker("Whose", selection: $who) {
            Text("Everyone's").tag("all")
            Text("Opened by Me").tag("mine")
            Text("Assigned to Me").tag("assigned")
        }
        if let labels = listing?.labels, !labels.isEmpty {
            Picker("Label", selection: $label) {
                Text("Any Label").tag(String?.none)
                ForEach(labels) { label in Text(verbatim: label.name).tag(Optional(label.name)) }
            }
        }
    }

    private func row(_ issue: Issue, on host: Computer, root: String) -> some View {
        let working = IssueWords.workspace(issue.number, root: root, on: host)
        var second = "#\(issue.number) · \(issue.author)"
        if issue.created > 0 { second += " · " + IssueWords.ago(issue.created) }
        if issue.commentCount > 0 {
            second += " · " + (issue.commentCount == 1 ? String(localized: "1 comment") : String(localized: "\(issue.commentCount) comments"))
        }
        if let item = working?.workspace { second = "#\(issue.number) · " + String(localized: "in \(host.projects.workspaceName(item))") }
        return HStack(alignment: .firstTextBaseline, spacing: 10) {
            Circle().fill(IssueWords.ink(issue)).frame(width: 9, height: 9)
            VStack(alignment: .leading, spacing: 4) {
                Text(verbatim: issue.title).lineLimit(2)
                Text(verbatim: second).font(.subheadline).foregroundStyle(working == nil ? Ink.secondary : Ink.working)
                    .lineLimit(1)
                if !issue.labels.isEmpty {
                    HStack(spacing: 4) { ForEach(issue.labels.prefix(4)) { IssueLabelPill(label: $0) } }
                }
            }
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .combine)
    }

    private func read() async {
        guard let chosen, let host else { return }
        asked += 1
        let stamp = asked
        var words = ["issues", "list", chosen.root, "--state", state]
        if who == "mine" { words.append("--mine") }
        if who == "assigned" { words.append("--assigned") }
        if let label { words += ["--label", label] }
        let search = search.trimmingCharacters(in: .whitespacesAndNewlines)
        if !search.isEmpty { words += ["--search", String(search.prefix(256))] }
        if case .success(let answer) = await host.projectAnswer(["issues", "drafts"]), stamp == asked {
            drafts = IssueDraft.list(answer)
        }
        let answer = await host.projectAnswer(words)
        guard stamp == asked, chosen == self.chosen else { return }
        switch answer {
        case .success(let answer):
            listing = IssueListing(answer)
            problem = listing == nil ? String(localized: "Its answer could not be read.") : nil
        case .failure(let why):
            listing = nil
            problem = IssueWords.refusal(why.words)
        }
    }
}

/// One issue: its facts, what a person does with it, its words and what
/// was said since.
struct IssuePage: View {
    let host: Computer
    let project: IssueProject
    let number: Int
    let viewer: String
    @Environment(Fleet.self) private var fleet
    @Environment(\.openURL) private var openURL
    @State private var view: IssueView?
    @State private var problem: String?
    @State private var busy: String?
    @State private var notice: String?
    @State private var comment = ""

    var body: some View {
        List {
            if let problem {
                Section {
                    Text(verbatim: problem).foregroundStyle(Ink.failed)
                    Button("Try Again") { Task { await read() } }
                }
            }
            if let view {
                head(view.issue, labels: view.labels)
                words(view.issue)
                said(view.issue)
            } else if problem == nil {
                HStack(spacing: 10) {
                    ProgressView()
                    Text("Reading…").foregroundStyle(Ink.secondary)
                }
            }
        }
        .navigationTitle(Text(verbatim: "#\(number)"))
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if let url = view?.issue.page {
                ToolbarItem(placement: .primaryAction) {
                    Button("Open on GitHub", systemImage: "safari") { openURL(url) }
                }
            }
        }
        .task { await read() }
        .refreshable { await read() }
        .accessibilityIdentifier("issue-page")
    }

    @ViewBuilder private func head(_ issue: Issue, labels: [IssueLabel]) -> some View {
        let working = IssueWords.workspace(issue.number, root: project.root, on: host)
        let mine = issue.assignees.contains(view?.viewer ?? viewer)
        Section {
            VStack(alignment: .leading, spacing: 6) {
                Text(verbatim: issue.title).font(.headline)
                Text(verbatim: facts(issue)).font(.subheadline).foregroundStyle(issue.open ? Ink.done : Ink.secondary)
                if !issue.labels.isEmpty {
                    HStack(spacing: 4) { ForEach(issue.labels.prefix(6)) { IssueLabelPill(label: $0) } }
                }
                let more = [
                    issue.assignees.isEmpty ? "" : String(localized: "Assigned to \(issue.assignees.joined(separator: ", "))"),
                    issue.milestone.isEmpty ? "" : String(localized: "Milestone: \(issue.milestone)"),
                    working.flatMap(\.workspace).map { String(localized: "Worked on in \(host.projects.workspaceName($0))") } ?? "",
                ].filter { !$0.isEmpty }
                if !more.isEmpty { Text(verbatim: more.joined(separator: " · ")).font(.subheadline).foregroundStyle(Ink.secondary) }
            }
            .padding(.vertical, 4)
            .accessibilityElement(children: .combine)
            if let working, let id = host.projects.preferred(in: working) {
                Button("Open Its Workspace", systemImage: "arrow.right.circle") {
                    fleet.panel = nil
                    fleet.select(host, id)
                }
                .fontWeight(.semibold)
                Button("Start Another", systemImage: "plus") { start(issue) }
            } else {
                Button("Start a Workspace", systemImage: "plus") { start(issue) }
                    .fontWeight(.semibold).accessibilityIdentifier("issue-start")
            }
            Menu {
                if issue.open {
                    Button("Close as Done", systemImage: "checkmark.circle") { act(["close"], String(localized: "Closing…")) }
                    Button("Close as Not Planned", systemImage: "slash.circle") {
                        act(["close", "not-planned"], String(localized: "Closing…"))
                    }
                } else {
                    Button("Reopen", systemImage: "arrow.uturn.backward.circle") { act(["reopen"], String(localized: "Reopening…")) }
                }
                Button(mine ? "Unassign Me" : "Assign to Me", systemImage: mine ? "person.badge.minus" : "person.badge.plus") {
                    act([mine ? "unassign" : "assign"], mine ? String(localized: "Taking you off it…") : String(localized: "Assigning it to you…"))
                }
                if !labels.isEmpty {
                    Menu("Labels…", systemImage: "tag") {
                        ForEach(labels) { label in
                            let has = issue.labels.contains { $0.name == label.name }
                            Button {
                                act(["label", label.name, has ? "off" : "on"], String(localized: "Changing its labels…"))
                            } label: {
                                if has { Label(label.name, systemImage: "checkmark") } else { Text(verbatim: label.name) }
                            }
                        }
                    }
                }
            } label: {
                Label("More", systemImage: "ellipsis.circle")
            }
            .disabled(busy != nil || !host.canInteract)
            if let busy {
                Text(verbatim: busy).font(.subheadline).foregroundStyle(Ink.secondary)
            } else if let notice {
                Text(verbatim: notice).font(.subheadline).foregroundStyle(Ink.done)
            }
        }
    }

    @ViewBuilder private func words(_ issue: Issue) -> some View {
        Section {
            if issue.body.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                Text("No description.").foregroundStyle(Ink.secondary)
            } else {
                ChatMarkdownView(blocks: ChatMarkdown.blocks(issue.body, open: false)).textSelection(.enabled)
            }
            if issue.pictures > 0 {
                Text("Its pictures show on GitHub.").font(.footnote).foregroundStyle(Ink.secondary)
            }
        }
    }

    @ViewBuilder private func said(_ issue: Issue) -> some View {
        Section {
            if issue.commentCount > 0 {
                Text(
                    verbatim: issue.commentCount == 1
                        ? String(localized: "1 earlier comment is on GitHub.")
                        : String(localized: "\(issue.commentCount) earlier comments are on GitHub."))
                    .font(.footnote).foregroundStyle(Ink.secondary)
            }
            ForEach(issue.comments) { said in
                VStack(alignment: .leading, spacing: 6) {
                    Text(verbatim: [said.author, IssueWords.ago(said.created)].filter { !$0.isEmpty }.joined(separator: " · "))
                        .font(.footnote.weight(.semibold)).foregroundStyle(Ink.secondary)
                    ChatMarkdownView(blocks: ChatMarkdown.blocks(said.body, open: false)).textSelection(.enabled)
                    if said.pictures > 0 {
                        Text("Its pictures show on GitHub.").font(.footnote).foregroundStyle(Ink.secondary)
                    }
                }
                .padding(.vertical, 4)
            }
            VStack(alignment: .trailing, spacing: 8) {
                TextField("Write a comment", text: $comment, axis: .vertical).lineLimit(1...8)
                Button("Comment") {
                    let body = comment
                    act(["comment", body], String(localized: "Commenting…")) { comment = "" }
                }
                .fontWeight(.semibold)
                .disabled(comment.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || busy != nil || !host.canInteract)
                .accessibilityIdentifier("issue-comment")
            }
        }
    }

    private func facts(_ issue: Issue) -> String {
        let state = IssueWords.state(issue)
        guard issue.created > 0 else { return "#\(issue.number) · \(state)" }
        return "#\(issue.number) · " + String(localized: "\(state) · opened \(IssueWords.ago(issue.created)) by \(issue.author)")
    }

    /// The New Workspace sheet with the issue's words in its field: its
    /// title names the workspace and its branch, its last line closes it.
    private func start(_ issue: Issue) {
        guard let item = host.projects.groups.first(where: { $0.primary?.root == project.root })?.primary else { return }
        let draft = fleet.startDraft
        draft.computer = host.id
        draft.source = item
        draft.row = nil
        draft.put(issue.firstWords)
        draft.problem = nil
        fleet.panel = .newWorkspace(host.id, item)
    }

    private func read() async {
        switch await host.projectAnswer(["issues", "view", project.root, String(number)]) {
        case .success(let answer):
            view = IssueView(answer)
            problem = view == nil ? String(localized: "Its answer could not be read.") : nil
        case .failure(let why): problem = IssueWords.refusal(why.words)
        }
    }

    private func act(_ words: [String], _ doing: String, then: @escaping () -> Void = {}) {
        guard busy == nil else { return }
        busy = doing
        notice = nil
        Task {
            let verb = words[0]
            let answer = await host.projectAnswer(["issues", verb, project.root, String(number)] + words.dropFirst())
            busy = nil
            switch answer {
            case .success:
                then()
                notice =
                    switch verb {
                    case "comment": String(localized: "Commented.")
                    case "close": String(localized: "Closed.")
                    case "reopen": String(localized: "Reopened.")
                    case "assign": String(localized: "Assigned to you.")
                    case "unassign": String(localized: "No longer assigned to you.")
                    default: String(localized: "Labels changed.")
                    }
                await read()
            case .failure(let why): problem = IssueWords.refusal(why.words)
            }
        }
    }
}

/// A new issue: a title and its words, sent by the computer; or a
/// program's draft, read, then sent or discarded.
private struct NewIssueForm: View {
    let host: Computer
    let project: IssueProject
    let draft: IssueDraft?
    let made: () -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var title = ""
    @State private var words = ""
    @State private var sending = false
    @State private var refused: String?
    @State private var filled = false

    var body: some View {
        Form {
            Section {
                TextField("What is wrong or wanted, in a line.", text: $title).accessibilityIdentifier("issue-title")
            } header: {
                Text("Title")
            }
            Section {
                TextField("Steps to see it, and what you expected", text: $words, axis: .vertical).lineLimit(4...14)
            } header: {
                Text("Description")
            } footer: {
                Text("Markdown, as GitHub reads it: what happens, what should, and how to see it.")
            }
            if let draft {
                Section {
                    Text(
                        verbatim: String(
                            localized:
                                "Drafted by \(TaskWords.madeBy(draft.by.isEmpty ? "A program" : draft.by)). Nothing goes to GitHub until you press Make Issue."
                        )
                    )
                    .font(.subheadline).foregroundStyle(Ink.waitingText)
                    Button("Discard Draft", role: .destructive) {
                        Task {
                            switch await host.projectAnswer(["issues", "drop-draft", draft.id]) {
                            case .success:
                                made()
                                dismiss()
                            case .failure(let why): refused = IssueWords.refusal(why.words)
                            }
                        }
                    }
                    .disabled(sending)
                }
            }
            if let refused { Text(verbatim: refused).foregroundStyle(Ink.failed) }
        }
        .onAppear {
            guard !filled, let draft else { return }
            filled = true
            title = draft.title
            words = draft.body
        }
        .navigationTitle(Text("New Issue in \(project.name)"))
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) { Button("Cancel") { dismiss() } }
            ToolbarItem(placement: .confirmationAction) {
                Button(sending ? "Making…" : "Make Issue") { make() }
                    .disabled(sending || !host.canInteract)
                    .accessibilityIdentifier("issue-make")
            }
        }
    }

    private func make() {
        let title = title.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !title.isEmpty else {
            refused = String(localized: "An issue needs a title.")
            return
        }
        sending = true
        refused = nil
        Task {
            defer { sending = false }
            switch await host.projectAnswer(["issues", "new", project.root, title, words]) {
            case .success:
                // A draft sent is let go.
                if let draft { _ = await host.projectAnswer(["issues", "drop-draft", draft.id]) }
                made()
                dismiss()
            case .failure(let why): refused = IssueWords.refusal(why.words)
            }
        }
    }
}
