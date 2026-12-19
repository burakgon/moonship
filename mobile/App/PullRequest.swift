import MoonshipBridge
import SwiftUI

/// What a pull request holds beyond its page (0.31's `pull-more`): the
/// reader's own, the files with what was viewed, the commits.
struct PullMore: Equatable {
    struct File: Equatable, Identifiable {
        let path: String
        let added, removed: Int
        /// changed, added, removed, renamed: GitHub's word.
        let change: String
        /// viewed, unviewed, changed.
        var viewed: String
        var id: String { path }
    }
    struct Commit: Equatable, Identifiable {
        let oid, title, author, ci: String
        let at: Double
        var id: String { oid }
    }
    let files: [File]
    let commits: [Commit]
    let pending: Int

    init(_ answer: ChatValue) {
        files = (answer["files"]?.array ?? []).prefix(3000).compactMap { file in
            guard let path = file["path"]?.string, !path.isEmpty else { return nil }
            return File(
                path: String(path.prefix(4096)), added: max(0, file["added"]?.int ?? 0),
                removed: max(0, file["removed"]?.int ?? 0), change: file["change"]?.string ?? "changed",
                viewed: file["viewed"]?.string ?? "unviewed")
        }
        commits = (answer["commits"]?.array ?? []).prefix(250).compactMap { commit in
            guard let oid = commit["oid"]?.string, !oid.isEmpty else { return nil }
            return Commit(
                oid: String(oid.prefix(64)), title: String((commit["title"]?.string ?? "").prefix(400)),
                author: String((commit["author"]?.string ?? "").prefix(100)), ci: commit["ci"]?.string ?? "none",
                at: commit["at"]?.number ?? 0)
        }
        pending = (answer["pending"]?["comments"]?.int).map { max(0, $0) } ?? 0
    }
}

/// A workspace's pull request (0.31), as T3 Code's on a phone: the merge at
/// its head, then Conversation, Files, Checks and Commits; every comment
/// answered where it stands, and a review of the whole.
struct PullRequestPage: View {
    let host: Computer
    let terminal: Terminal
    @Environment(\.dismiss) private var dismiss
    @Environment(\.openURL) private var openURL
    @Environment(Fleet.self) private var fleet
    @State private var page: PullPage?
    @State private var more: PullMore?
    /// The computer is older than 0.31: no files, commits or reviews here.
    @State private var older = false
    /// The page has been asked for some seconds.
    @State private var slow = false
    @State private var problem: String?
    @State private var none = false
    @State private var busy = false
    @State private var merging: String?
    @State private var log: (check: PullPage.Check, text: String)?
    @State private var handed: String?
    @State private var watching: Bool?
    @State private var part = Part.conversation
    @State private var replies = [String: String]()
    @State private var comment = ""
    @State private var asking = false
    @State private var reviewer = ""
    @State private var editing = false
    @State private var title = ""
    @State private var body_ = ""
    @State private var closing = false
    @AppStorage("pull-hide-viewed") private var hideViewed = false

    enum Part: String, CaseIterable, Identifiable {
        case conversation, files, checks, commits
        var id: Self { self }
    }

    private var id: String? { host.projects.row(for: terminal.id)?.workspace?.id.word }
    private var number: Int? {
        host.projects.row(for: terminal.id)?.workspace.flatMap { host.projects.ships[$0.id.key]?.pr?.number }
    }
    /// The agent of the workspace's chat, by name: "Claude Code".
    private var agent: String {
        let chat = host.projects.row(for: terminal.id)?.terminals.compactMap { host.terminals[$0] }.first { $0.chatID != nil }
        return chat.map { AgentName.title($0.facts) } ?? String(localized: "the agent")
    }

    var body: some View {
        List {
            if let problem {
                Section {
                    Text(verbatim: ChatWords.local(problem)).foregroundStyle(Ink.failed)
                    Button("Try Again") { Task { await read() } }
                }
            }
            if let page {
                head(page)
                Section {
                    Picker("Part", selection: $part) {
                        Text("Conversation").tag(Part.conversation)
                        Text(more.map { "Files \($0.files.count)" } ?? "Files \(page.files)").tag(Part.files)
                        Text(page.failing.isEmpty ? "Checks" : "Checks \(page.failing.count)").tag(Part.checks)
                        Text(more.map { "Commits \($0.commits.count)" } ?? "Commits").tag(Part.commits)
                    }
                    .pickerStyle(.segmented)
                    .listRowBackground(Color.clear).listRowInsets(EdgeInsets())
                    .accessibilityIdentifier("pull-parts")
                }
                switch part {
                case .conversation:
                    merge(page)
                    threads(page)
                    said(page)
                    whole(page)
                case .files: files(page)
                case .checks: checks(page)
                case .commits: commits(page)
                }
            } else if none {
                Text("This workspace has no open pull request.").foregroundStyle(Ink.secondary)
            } else if problem == nil {
                HStack(spacing: 10) {
                    ProgressView()
                    slow ? Text("Still reading from GitHub…").foregroundStyle(Ink.secondary)
                        : Text("Asking \(host.profile.name)…").foregroundStyle(Ink.secondary)
                }
                .task {
                    try? await Task.sleep(for: .seconds(4))
                    if !Task.isCancelled { slow = true }
                }
            }
        }
        .sheetTitle(LocalizedStringKey(number.map { String(localized: "Pull Request #\($0)") } ?? String(localized: "Pull Request")))
        .toolbar {
            if let page {
                ToolbarItem(placement: .primaryAction) { menu(page) }
            }
        }
        .task { await read() }
        .refreshable { await read() }
        .alert(
            Text(merging.map(PullWords.method) ?? ""),
            isPresented: Binding(get: { merging != nil }, set: { if !$0 { merging = nil } }), presenting: merging
        ) { method in
            Button(PullWords.method(method), role: .destructive) { act(["merge", method, page?.head ?? ""]) }
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            if let page {
                Text(
                    "#\(page.number) goes into \(page.base) on \(page.host) as it stands now: \(page.files) files, +\(page.added) −\(page.removed). This cannot be undone from here."
                )
            }
        }
        .alert("Request review", isPresented: $asking) {
            TextField("Their GitHub login", text: $reviewer).textInputAutocapitalization(.never).autocorrectionDisabled()
            Button("Request") {
                let login = reviewer.trimmingCharacters(in: .whitespaces)
                if !login.isEmpty { act(["request", login]) }
                reviewer = ""
            }
            Button("Cancel", role: .cancel) { reviewer = "" }
        } message: {
            Text("GitHub asks them to review it.")
        }
        .alert("Close Pull Request?", isPresented: $closing) {
            Button("Close Pull Request", role: .destructive) { act(["close"]) }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("It stays on GitHub, closed; it can be opened again there.")
        }
        .sheet(isPresented: $editing) {
            NavigationStack {
                Form {
                    Section("Title") { TextField("Title", text: $title) }
                    Section("Description") { TextField("Description", text: $body_, axis: .vertical).lineLimit(6...20) }
                }
                .navigationTitle("Edit").navigationBarTitleDisplayMode(.inline)
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) { Button("Cancel") { editing = false } }
                    ToolbarItem(placement: .confirmationAction) {
                        Button("Save") {
                            editing = false
                            act(["edit", title, body_])
                        }
                        .disabled(title.trimmingCharacters(in: .whitespaces).isEmpty)
                    }
                }
            }
        }
        .sheet(
            isPresented: Binding(get: { log != nil }, set: { if !$0 { log = nil } })
        ) {
            if let log {
                NavigationStack {
                    ScrollView([.vertical, .horizontal]) {
                        Text(verbatim: log.text).font(.caption.monospaced()).textSelection(.enabled).padding()
                    }
                    .defaultScrollAnchor(.bottom)
                    .sheetTitle(LocalizedStringKey(log.check.name))
                }
            }
        }
        .accessibilityIdentifier("pull-page")
    }

    // MARK: Asking

    private func read() async {
        guard let id else {
            problem = String(localized: "This tab is in no workspace of a project.")
            return
        }
        var words = ["pull-page", id]
        if let number { words.append(String(number)) }
        switch await host.projectAnswer(words) {
        case .success(let answer):
            page = PullPage(answer: answer)
            none = page == nil
            problem = nil
        case .failure(let why): problem = why.words
        }
        guard let page, !older else { return }
        switch await host.projectAnswer(["pull-more", id, String(page.number)]) {
        case .success(let answer): more = PullMore(answer)
        case .failure(let why): older = why.words == "Unknown Projects command."
        }
    }

    private func act(_ words: [String], then: @escaping () -> Void = {}) {
        guard let id, let page else { return }
        busy = true
        Task {
            defer { busy = false }
            switch await host.projectAnswer(["pull-do", id, String(page.number)] + words) {
            case .success(let answer):
                self.page = PullPage(answer: answer) ?? self.page
                problem = nil
                then()
            case .failure(let why):
                problem = why.words == "Unknown Projects command."
                    ? String(localized: "Update Moonship on that computer to do this here.") : why.words
            }
        }
    }

    private func watch(_ on: Bool) {
        guard let id else { return }
        watching = on
        Task {
            switch await host.projectAnswer(["pull-watch", id, on ? "on" : "off"]) {
            case .success:
                await read()
                watching = nil
            case .failure(let why):
                watching = nil
                problem = why.words
            }
        }
    }

    /// "Ask Claude Code to …": what the computer writes for the agent, into
    /// the field of the workspace's chat, to be read and sent; else copied.
    private func hand(_ what: [String]) {
        guard let id, let page else { return }
        Task {
            switch await host.projectAnswer(["pull-ask", id, String(page.number)] + what) {
            case .success(let answer):
                let text = answer["text"]?.string ?? ""
                let chats = host.projects.row(for: terminal.id)?.terminals.compactMap { host.terminals[$0] }
                    .filter { $0.chatID != nil } ?? []
                if let chat = chats.first {
                    if !text.isEmpty {
                        let feed = chat.chatFeed()
                        feed.draft = feed.draft.isEmpty ? text : feed.draft + "\n\n" + text
                        feed.typed()
                    }
                    dismiss()
                    fleet.panel = nil
                    fleet.select(host, chat.id)
                } else if text.isEmpty {
                    handed = String(localized: "Handed to the agent.")
                } else {
                    UIPasteboard.general.string = text
                    handed = String(localized: "Copied: this workspace has no chat to put it in.")
                }
            case .failure(let why): problem = why.words
            }
        }
    }

    // MARK: Parts

    @ViewBuilder private func head(_ page: PullPage) -> some View {
        Section {
            VStack(alignment: .leading, spacing: 6) {
                Text(verbatim: page.title).font(.headline)
                Text(verbatim: "\(PullWords.state(page.state)) · \(page.branch) → \(page.base)")
                    .font(.subheadline).foregroundStyle(Ink.secondary)
            }
            .padding(.vertical, 4)
            .accessibilityElement(children: .combine)
            if !page.untold.isEmpty || page.outside > 0 {
                VStack(alignment: .leading, spacing: 8) {
                    if !page.untold.isEmpty { Text(verbatim: page.untold).font(.subheadline) }
                    if page.outside > 0 {
                        Text(
                            page.outside == 1
                                ? "1 comment is from outside the repository: read it before your agent does."
                                : "\(page.outside) comments are from outside the repository: read them before your agent does."
                        )
                        .font(.subheadline).foregroundStyle(Ink.waitingText)
                    }
                    Button("Ask \(agent) to answer") { hand(["news"]) }.fontWeight(.semibold)
                        .accessibilityIdentifier("pull-hand-news")
                }
            }
            if let handed { Text(verbatim: handed).font(.footnote).foregroundStyle(Ink.secondary) }
        }
    }

    /// The merge at the head: the button, dimmed with why where it cannot
    /// merge, and what would let it.
    @ViewBuilder private func merge(_ page: PullPage) -> some View {
        if page.state == "open" || page.state == "draft" {
            Section {
                let why = mergeWhy(page)
                if let why { Text(verbatim: why).foregroundStyle(Ink.secondary) }
                HStack(spacing: 12) {
                    if !page.failing.isEmpty {
                        Button("Ask \(agent) to fix the check") { hand(["checks"]) }.fontWeight(.semibold)
                            .buttonStyle(.borderless).accessibilityIdentifier("pull-hand-checks")
                    } else if page.mergeable == "no" {
                        Button("Ask \(agent) to resolve the conflicts") { hand(["conflicts"]) }.fontWeight(.semibold)
                            .buttonStyle(.borderless)
                    }
                    Spacer(minLength: 0)
                    Menu {
                        ForEach(page.methods, id: \.self) { method in
                            Button(PullWords.method(method)) { merging = method }
                                .accessibilityIdentifier("pull-merge-" + method)
                        }
                    } label: {
                        Text("Merge").fontWeight(.semibold).padding(.horizontal, 16).frame(minHeight: 36)
                            .foregroundStyle(why == nil ? Ink.buttonLabel : Ink.secondary)
                            .background(why == nil ? Ink.button : Ink.chip, in: .capsule)
                    }
                    .disabled(why != nil || busy || page.methods.isEmpty)
                    .accessibilityIdentifier("pull-merge")
                }
            }
        }
    }

    /// Why it cannot merge now, in the drawing's words; nil where it can.
    private func mergeWhy(_ page: PullPage) -> String? {
        if !page.write { return String(localized: "Only someone who can write to the repository merges it.") }
        if page.state == "draft" { return String(localized: "A draft. Mark it Ready for Review to merge it.") }
        if page.mergeable == "no" { return String(localized: "It conflicts with \(page.base).") }
        if !page.failing.isEmpty { return String(localized: "Checks fail. Merge is possible once they pass.") }
        if page.checksState == "running" { return String(localized: "Checks run. Merge is possible once they pass.") }
        if !page.blocked.isEmpty { return page.blocked }
        return nil
    }

    /// Each comment on a line, open ones first: its words, a field to answer
    /// in, Reply, Resolve and Ask the agent to answer.
    @ViewBuilder private func threads(_ page: PullPage) -> some View {
        let threads = page.openThreads + page.threads.filter(\.resolved)
        ForEach(threads) { thread in
            Section {
                ForEach(thread.comments) { comment in
                    VStack(alignment: .leading, spacing: 2) {
                        Text(verbatim: author(comment.author, page)).font(.subheadline.weight(.semibold))
                        Text(verbatim: comment.body).font(.subheadline).lineLimit(12)
                    }
                    .accessibilityElement(children: .combine)
                }
                if !thread.resolved {
                    TextField("Reply…", text: Binding(get: { replies[thread.id] ?? "" }, set: { replies[thread.id] = $0 }), axis: .vertical)
                        .lineLimit(1...6).accessibilityIdentifier("pull-reply-field")
                    HStack(spacing: 16) {
                        Button("Reply") {
                            let text = replies[thread.id] ?? ""
                            act(["reply", thread.id, text]) { replies[thread.id] = nil }
                        }
                        .disabled(busy || (replies[thread.id] ?? "").trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                        if page.write { Button("Resolve") { act(["resolve", thread.id]) }.disabled(busy) }
                        Button("Ask \(agent) to answer") { hand(["thread", thread.id]) }
                    }
                    .buttonStyle(.borderless).font(.subheadline.weight(.medium))
                } else if page.write {
                    Button("Unresolve") { act(["unresolve", thread.id]) }.buttonStyle(.borderless).font(.subheadline)
                        .disabled(busy)
                }
            } header: {
                let asked = thread.comments.first.map { author($0.author, page) } ?? ""
                Text(verbatim: thread.path.split(separator: "/").last.map(String.init).map { name in
                    name + (thread.line > 0 ? " · " + String(localized: "line \(thread.line)") : "")
                        + (asked.isEmpty ? "" : " · " + asked) + (thread.resolved ? " · " + String(localized: "Resolved") : "")
                } ?? "")
            }
        }
    }

    private func author(_ name: String, _ page: PullPage) -> String {
        name == page.viewer && !page.viewer.isEmpty ? String(localized: "\(name) (you)") : name
    }

    /// What was said of the whole.
    @ViewBuilder private func said(_ page: PullPage) -> some View {
        let said = page.comments.filter { !$0.body.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || $0.kind != "comment" }
        if !said.isEmpty {
            Section("On the whole") {
                ForEach(said.suffix(30)) { comment in
                    VStack(alignment: .leading, spacing: 4) {
                        HStack(spacing: 8) {
                            Text(verbatim: author(comment.author, page)).font(.subheadline.weight(.semibold))
                            if let (word, ink) = Self.kind(comment.kind) {
                                Text(word).font(.caption.weight(.medium)).foregroundStyle(ink)
                                    .padding(.horizontal, 6).padding(.vertical, 2)
                                    .background(ink.opacity(0.14), in: .rect(cornerRadius: 5))
                            }
                        }
                        if !comment.body.isEmpty {
                            Text(verbatim: comment.body).font(.subheadline).foregroundStyle(Ink.secondary).lineLimit(8)
                        }
                    }
                    .padding(.vertical, 2)
                    .accessibilityElement(children: .combine)
                }
            }
        }
    }

    /// A comment on the whole request, the review's three ways, and a
    /// reviewer to ask.
    @ViewBuilder private func whole(_ page: PullPage) -> some View {
        Section {
            TextField("Comment on the pull request…", text: $comment, axis: .vertical).lineLimit(1...8)
                .accessibilityIdentifier("pull-comment-field")
            HStack(spacing: 14) {
                Button("Comment") { act(["comment", comment]) { comment = "" } }
                    .disabled(busy || comment.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                Menu {
                    Button("Approve") { act(["review", "approve", comment]) { comment = "" } }
                    Button("Comment") { act(["review", "comment", comment]) { comment = "" } }
                        .disabled(comment.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && (more?.pending ?? 0) == 0)
                    Button("Request Changes") { act(["review", "request-changes", comment]) { comment = "" } }
                        .disabled(comment.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                } label: {
                    HStack(spacing: 4) {
                        Text("Review")
                        Image(systemName: "chevron.down").font(.caption.weight(.semibold))
                    }
                }
                .disabled(busy || older)
                .accessibilityIdentifier("pull-review")
                Button("Request review") { asking = true }.disabled(busy)
                    .accessibilityIdentifier("pull-request-review")
            }
            .buttonStyle(.borderless).font(.subheadline.weight(.medium))
            if let pending = more?.pending, pending > 0 {
                Text(pending == 1 ? "1 comment waits in your review." : "\(pending) comments wait in your review.")
                    .font(.footnote).foregroundStyle(Ink.secondary)
            }
            if older {
                Text("Update Moonship on that computer to review here.").font(.footnote).foregroundStyle(Ink.secondary)
            }
            if page.state == "open" || page.state == "draft" {
                Toggle(isOn: Binding(get: { watching ?? page.watch }, set: watch)) {
                    VStack(alignment: .leading, spacing: 3) {
                        Text("Tell \(agent)")
                        Text("When a check fails or a comment comes, the agent hears of it without a press.")
                            .font(.footnote).foregroundStyle(Ink.secondary)
                    }
                }
                .toggleStyle(GreenSwitch())
                .disabled(watching != nil)
                .accessibilityIdentifier("pull-watch")
            }
        }
    }

    /// "…": Ready for Review or back to a draft, Edit, Close, the web.
    private func menu(_ page: PullPage) -> some View {
        Menu {
            if page.write && page.state == "draft" { Button("Ready for Review") { act(["ready"]) } }
            if page.write && page.state == "open" { Button("Convert to Draft") { act(["draft"]) } }
            if page.write && (page.state == "open" || page.state == "draft") {
                // No Edit here: the page does not carry the description, and
                // an edit sends title and description whole (0.31's wire).
                Button("Close Pull Request…", role: .destructive) { closing = true }
            }
            if let url = page.page { Button("Open on the Web", systemImage: "safari") { openURL(url) } }
        } label: {
            Label("More", systemImage: "ellipsis")
        }
        .accessibilityIdentifier("pull-menu")
    }

    @ViewBuilder private func files(_ page: PullPage) -> some View {
        if let more {
            let viewed = more.files.filter { $0.viewed == "viewed" }.count
            Section {
                Toggle(isOn: $hideViewed) {
                    Text("\(viewed) of \(more.files.count) viewed")
                }
                .accessibilityIdentifier("pull-hide-viewed")
            } footer: {
                Text("Hide viewed")
            }
            Section {
                let shown = more.files.filter { !hideViewed || $0.viewed != "viewed" }
                ForEach(shown) { file in
                    HStack(spacing: 10) {
                        Button {
                            act(["viewed", file.path, file.viewed == "viewed" ? "off" : "on"]) { Task { await read() } }
                        } label: {
                            Image(systemName: file.viewed == "viewed" ? "checkmark.square.fill" : "square")
                                .foregroundStyle(file.viewed == "viewed" ? Color.primary : Ink.secondary)
                                .frame(width: 30, height: 30).contentShape(.rect)
                        }
                        .buttonStyle(.borderless)
                        .accessibilityLabel(Text("Viewed"))
                        .accessibilityValue(file.viewed == "viewed" ? Text("On") : Text("Off"))
                        NavigationLink {
                            PullFileView(
                                host: host, terminal: terminal, number: page.number, files: shown, at: file.path,
                                reload: { Task { await read() } })
                        } label: {
                            VStack(alignment: .leading, spacing: 2) {
                                Text(verbatim: (file.path as NSString).lastPathComponent).lineLimit(1)
                                HStack(spacing: 6) {
                                    Text(PullFileView.change(file.change))
                                    if file.viewed == "changed" { Text("Changed since you viewed it").foregroundStyle(Ink.waitingText) }
                                    Text(verbatim: "+\(file.added)").foregroundStyle(Ink.added)
                                    Text(verbatim: "−\(file.removed)").foregroundStyle(Ink.removed)
                                }
                                .font(.caption).foregroundStyle(Ink.secondary).monospacedDigit()
                            }
                        }
                    }
                }
            }
        } else {
            Section {
                Text(older ? "Update Moonship on that computer to see the files here." : slow ? "Still reading from GitHub…" : "Reading…")
                    .task {
                        try? await Task.sleep(for: .seconds(4))
                        if !Task.isCancelled { slow = true }
                    }
                    .foregroundStyle(Ink.secondary)
            }
        }
    }

    @ViewBuilder private func checks(_ page: PullPage) -> some View {
        Section {
            if page.checks.isEmpty { Text("No checks ran.").foregroundStyle(Ink.secondary) }
            ForEach(page.checks) { check in
                Button {
                    guard check.failed, !check.job.isEmpty, let id else { return }
                    Task {
                        switch await host.projectAnswer(["pull-log", id, check.job]) {
                        case .success(let answer):
                            let step = answer["step"]?.string ?? ""
                            let text = answer["log"]?.string ?? ""
                            log = (check, (step.isEmpty ? "" : step + "\n\n") + String(text.suffix(200_000)))
                        case .failure(let why): problem = why.words
                        }
                    }
                } label: {
                    HStack(spacing: 10) {
                        Image(systemName: Self.symbol(check.state)).foregroundStyle(Self.ink(check.state)).frame(width: 20)
                        Text(verbatim: check.name).lineLimit(2)
                        Spacer(minLength: 6)
                        if check.required { Text("Required").font(.caption).foregroundStyle(Ink.tertiary) }
                        if check.failed && !check.job.isEmpty {
                            Image(systemName: "doc.text.magnifyingglass").foregroundStyle(Ink.secondary)
                        }
                    }
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityHint(check.failed ? Text("Shows its log") : Text(""))
            }
            if !page.failing.isEmpty {
                Button("Ask \(agent) to fix the check") { hand(["checks"]) }
                if page.write {
                    Button("Run failed checks again") { act(["rerun", "failed"]) }.disabled(busy)
                        .accessibilityIdentifier("pull-rerun")
                }
            }
        } header: {
            Text(verbatim: PullWords.checks(page.checksState))
        }
    }

    @ViewBuilder private func commits(_ page: PullPage) -> some View {
        Section {
            if let more {
                if more.commits.isEmpty { Text("No commits.").foregroundStyle(Ink.secondary) }
                ForEach(more.commits) { commit in
                    HStack(spacing: 10) {
                        Image(systemName: Self.symbol(commit.ci)).foregroundStyle(Self.ink(commit.ci)).frame(width: 20)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(verbatim: commit.title).lineLimit(2)
                            Text(verbatim: String(commit.oid.prefix(7)) + " · " + commit.author)
                                .font(.caption.monospaced()).foregroundStyle(Ink.secondary)
                        }
                    }
                    .accessibilityElement(children: .combine)
                }
            } else {
                Text(older ? "Update Moonship on that computer to see the commits here." : "Reading…")
                    .foregroundStyle(Ink.secondary)
            }
        }
    }

    static func kind(_ kind: String) -> (LocalizedStringKey, Color)? {
        switch kind {
        case "approved": ("Approved", Ink.done)
        case "changes": ("Asks for Changes", Ink.failed)
        case "dismissed": ("Dismissed", Ink.tertiary)
        default: nil
        }
    }

    static func symbol(_ state: String) -> String {
        switch state {
        case "passing": "checkmark.circle.fill"
        case "failing": "xmark.circle.fill"
        case "running", "waiting": "circle.dotted"
        case "approval": "hand.raised.circle"
        default: "minus.circle"
        }
    }

    static func ink(_ state: String) -> Color {
        switch state {
        case "passing": Ink.done
        case "failing": Ink.failed
        case "running", "waiting", "approval": Ink.waitingText
        default: Ink.tertiary
        }
    }
}

/// One file of a pull request: its diff as the branch has it against its
/// base, a comment opened under the line pressed ("Add to review" or
/// "Comment now"), Viewed and the next file.
struct PullFileView: View {
    let host: Computer
    let terminal: Terminal
    let number: Int
    let files: [PullMore.File]
    let at: String
    let reload: () -> Void
    @State private var path = ""
    @State private var lines: [Line]?
    @State private var problem: String?
    @State private var open: Line.ID?
    @State private var words = ""
    @State private var busy = false
    @State private var said: String?
    @State private var viewed: [String: Bool] = [:]
    /// Its diff has been asked for some seconds: GitHub answers through the computer.
    @State private var slow = false

    struct Line: Identifiable, Equatable {
        let id: Int
        /// " ", "+", "-", or "@" for a hunk's head.
        let kind: Character
        let text: String
        let old, new: Int?
    }

    static func change(_ word: String) -> LocalizedStringKey {
        switch word {
        case "added": "New"
        case "removed", "deleted": "Deleted"
        case "renamed": "Renamed"
        default: "Changed"
        }
    }

    /// A unified diff's lines with their numbers on each side.
    static func lines(_ diff: String) -> [Line] {
        var result = [Line]()
        var old = 0
        var new = 0
        var inHunk = false
        for raw in diff.split(separator: "\n", omittingEmptySubsequences: false).prefix(20000) {
            let line = String(raw)
            if line.hasPrefix("@@") {
                // @@ -a,b +c,d @@
                let parts = line.split(separator: " ")
                if parts.count >= 3 {
                    old = Int(parts[1].dropFirst().split(separator: ",").first ?? "") ?? 0
                    new = Int(parts[2].dropFirst().split(separator: ",").first ?? "") ?? 0
                }
                inHunk = true
                result.append(Line(id: result.count, kind: "@", text: line, old: nil, new: nil))
                continue
            }
            guard inHunk, let first = line.first else { continue }
            switch first {
            case "+":
                result.append(Line(id: result.count, kind: "+", text: String(line.dropFirst()), old: nil, new: new))
                new += 1
            case "-":
                result.append(Line(id: result.count, kind: "-", text: String(line.dropFirst()), old: old, new: nil))
                old += 1
            case " ":
                result.append(Line(id: result.count, kind: " ", text: String(line.dropFirst()), old: old, new: new))
                old += 1
                new += 1
            default: continue
            }
        }
        return result
    }

    private var file: PullMore.File? { files.first { $0.path == path } }
    private var next: PullMore.File? {
        guard let index = files.firstIndex(where: { $0.path == path }), index + 1 < files.count else { return nil }
        return files[index + 1]
    }

    var body: some View {
        ScrollView([.vertical]) {
            LazyVStack(alignment: .leading, spacing: 0) {
                if let problem {
                    Text(verbatim: ChatWords.local(problem)).foregroundStyle(Ink.failed).padding()
                } else if let lines {
                    if lines.isEmpty { Text("Nothing to show in this file.").foregroundStyle(Ink.secondary).padding() }
                    ForEach(lines) { line in
                        row(line)
                        if open == line.id { commentField(line) }
                    }
                } else {
                    VStack(spacing: 10) {
                        ProgressView()
                        if slow { Text("Still reading from GitHub…").font(.subheadline).foregroundStyle(Ink.secondary) }
                    }
                    .frame(maxWidth: .infinity).padding(.top, 40)
                    .task(id: path) {
                        slow = false
                        try? await Task.sleep(for: .seconds(4))
                        if !Task.isCancelled { slow = true }
                    }
                }
                if let said { Text(verbatim: said).font(.footnote).foregroundStyle(Ink.secondary).padding() }
            }
        }
        .navigationTitle(Text(verbatim: (path as NSString).lastPathComponent)).navigationBarTitleDisplayMode(.inline)
        .safeAreaInset(edge: .bottom) {
            HStack {
                let on = viewed[path] ?? (file?.viewed == "viewed")
                Button {
                    viewed[path] = !on
                    act(["viewed", path, on ? "off" : "on"])
                } label: {
                    Label("Viewed", systemImage: on ? "eye.fill" : "eye")
                }
                .accessibilityValue(on ? Text("On") : Text("Off"))
                Spacer()
                if let next {
                    Button {
                        path = next.path
                    } label: {
                        HStack(spacing: 4) {
                            Text("Next file")
                            Image(systemName: "chevron.right")
                        }
                    }
                    .accessibilityIdentifier("pull-next-file")
                }
            }
            .font(.subheadline.weight(.medium)).padding(.horizontal, 16).frame(minHeight: 48).background(.bar)
        }
        .onAppear { if path.isEmpty { path = at } }
        .task(id: path) { await load() }
    }

    private func row(_ line: Line) -> some View {
        Button {
            guard line.kind != "@" else { return }
            open = open == line.id ? nil : line.id
            words = ""
        } label: {
            HStack(alignment: .top, spacing: 6) {
                Text(verbatim: line.new.map(String.init) ?? line.old.map(String.init) ?? "")
                    .foregroundStyle(Ink.tertiary).frame(width: 40, alignment: .trailing)
                Text(verbatim: line.kind == "@" ? line.text : String(line.kind) + " " + line.text)
                    .foregroundStyle(line.kind == "@" ? Ink.secondary : .primary)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
            .font(.caption.monospaced()).padding(.vertical, 2).padding(.trailing, 8)
            .background(line.kind == "+" ? Ink.added.opacity(0.12) : line.kind == "-" ? Ink.removed.opacity(0.12) : .clear)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityHint(line.kind == "@" ? Text("") : Text("Opens a comment on this line"))
    }

    private func commentField(_ line: Line) -> some View {
        let number = line.new ?? line.old ?? 0
        return VStack(alignment: .leading, spacing: 8) {
            Label("Comment on line \(number)", systemImage: "text.bubble").font(.subheadline.weight(.medium))
            TextField("Comment…", text: $words, axis: .vertical).lineLimit(1...8)
                .textFieldStyle(.roundedBorder).accessibilityIdentifier("pull-line-field")
            HStack(spacing: 16) {
                Button("Add to review") { comment(line, now: false) }
                Button("Comment now") { comment(line, now: true) }.fontWeight(.semibold)
                Spacer()
                Button("Cancel") { open = nil }
            }
            .font(.subheadline).disabled(busy || words.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        }
        .padding(12).background(Ink.chip.opacity(0.5), in: .rect(cornerRadius: 10)).padding(.horizontal, 8)
    }

    private func comment(_ line: Line, now: Bool) {
        let side = line.new != nil ? "right" : "left"
        let number = line.new ?? line.old ?? 0
        act(["line", path, String(number), side, now ? "now" : "add", words]) {
            open = nil
            words = ""
            said = now ? String(localized: "Sent.") : String(localized: "Added to your review.")
        }
    }

    private func act(_ words: [String], then: @escaping () -> Void = {}) {
        guard let id = host.projects.row(for: terminal.id)?.workspace?.id.word else { return }
        busy = true
        Task {
            defer { busy = false }
            switch await host.projectAnswer(["pull-do", id, String(number)] + words) {
            case .success:
                then()
                reload()
            case .failure(let why):
                said = why.words == "Unknown Projects command."
                    ? String(localized: "Update Moonship on that computer to do this here.") : why.words
            }
        }
    }

    /// The diff of one file of a whole unified diff: from its `diff --git`
    /// line to the next.
    static func section(_ diff: String, path: String) -> String? {
        var found: [Substring] = []
        var inside = false
        for line in diff.split(separator: "\n", omittingEmptySubsequences: false) {
            if line.hasPrefix("diff --git ") {
                if inside { break }
                inside = line.hasSuffix(" b/" + path) || line == "diff --git a/\(path) b/\(path)"
            }
            if inside { found.append(line) }
        }
        return found.isEmpty ? nil : found.joined(separator: "\n")
    }

    /// The file's diff: the pull request's own, as GitHub gives it (0.31's
    /// `pull-diff`); on a computer of before, the branch here against its
    /// base, as Changes reads a commit's.
    private func load() async {
        lines = nil
        problem = nil
        if let id = host.projects.row(for: terminal.id)?.workspace?.id.word {
            switch await host.projectAnswer(["pull-diff", id, String(number)]) {
            case .success(let answer):
                guard let diff = answer["diff"]?.string, let part = Self.section(diff, path: path) else {
                    problem = String(localized: "This file is not among the branch's changes here.")
                    return
                }
                lines = Self.lines(part)
                return
            case .failure(let why) where why.words != "Unknown Projects command.":
                problem = why.words
                return
            case .failure: break
            }
        }
        do {
            guard let bridge = host.bridge, let item = host.projects.row(for: terminal.id)?.workspace,
                let revision = host.projects.ships[item.id.key]?.commits?.revision
            else {
                problem = String(localized: "This branch's commits are not here yet. Pull it in Changes first.")
                return
            }
            let folder = terminal.facts.folder.isEmpty ? terminal.workspaceFolder : terminal.facts.folder
            let repo = try await bridge.compare(revision, terminal: terminal.id, in: folder)
            guard let change = repo.changes.first(where: { $0.path == path }) else {
                problem = String(localized: "This file is not among the branch's changes here.")
                return
            }
            let preview = try await bridge.preview(change, in: repo)
            lines = Self.lines(preview.text)
        } catch {
            problem = error.localizedDescription
        }
    }
}
