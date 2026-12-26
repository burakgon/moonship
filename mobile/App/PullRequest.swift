import MoonshipBridge
import SwiftUI

/// A workspace's pull request as one list, pushed over the session: what it
/// is, its files and commits, where its checks and its review stand, what
/// waits for an answer, and what was said of the whole. One main action at
/// the foot follows where it stands; everything else is in "…".
struct PullRequestPage: View {
    let host: Computer
    let terminal: Terminal
    /// Which of the workspace's repositories it is about, where it has several.
    var repository: Data?
    @Environment(\.openURL) private var openURL
    @Environment(\.dynamicTypeSize) private var size
    @Environment(\.ownBar) private var ownBar
    @PageStack private var stack
    @State private var handing: HandedWords?
    /// The request as it stood when merging it was asked about.
    @State private var merging: PullPage?
    @State private var asking = false
    @State private var question: Question?
    /// The comments shown whole.
    @State private var whole = Set<String>()
    @State private var resolved = false
    @FocusState private var typing: Bool

    /// What is asked before it is done.
    private enum Question: Identifiable {
        case approve, close, send
        var id: Self { self }
    }

    var body: some View {
        @Bindable var book = host.projects.pull(of: terminal, on: host, in: repository)
        List {
            if let page = book.page {
                Section {
                    heading(page, called: ownBar ? nil : book.called)
                    beside(page, book)
                    untold(book)
                    facts(page, book)
                }
                .listRowInsets(ChangesRow.insets)
                checks(page)
                threads(page)
                said(page)
            }
        }
        .listStyle(.plain)
        // The list alone: over the foot it would take the button's own name.
        .accessibilityIdentifier("pull-page")
        .scrollDismissesKeyboard(.interactively)
        .overlay { if book.page == nil { PullWaiting(host: host, book: book) } }
        .pageFoot { foot(book) }
        .navigationTitle("Pull Request").navigationBarTitleDisplayMode(.inline)
        .barSubtitle(book.name)
        .toolbar { PageMenu { if let page = book.page { menu(page, book) } } }
        .refreshable {
            book.refresh()
            await book.settled()
        }
        .modifier(PullIssue(book: book, host: host))
        .alert("Request Review", isPresented: $asking) {
            TextField("Their GitHub login", text: $book.reviewer).textInputAutocapitalization(.never)
                .autocorrectionDisabled()
            Button("Request") { book.requestReview() }
            Button("Cancel", role: .cancel) { book.reviewer = "" }
        } message: {
            Text("GitHub asks them to review it.")
        }
        .onAppear {
            book.refresh()
            host.projects.repositories(of: terminal, on: host)?.look()
        }
        .followsPull(book, of: terminal, on: host)
    }

    private func route(_ page: WorkPage) -> WorkRoute { WorkRoute(page, terminal, on: host, in: repository) }

    // MARK: What it is

    /// `called`: how it goes where no bar says of which repository it is.
    private func heading(_ page: PullPage, called: String?) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            Text(verbatim: page.title).font(.title3.weight(.semibold)).fixedSize(horizontal: false, vertical: true)
            // At the largest sizes its branches go under how it stands.
            let layout =
                size.isAccessibilitySize
                ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4))
                : AnyLayout(HStackLayout(alignment: .firstTextBaseline, spacing: 8))
            layout {
                HStack(spacing: 4) {
                    Image(systemName: PullLook.symbol(page.state)).accessibilityHidden(true)
                    Text(verbatim: PullWords.state(page.state))
                }
                .foregroundStyle(PullLook.ink(page.state)).fixedSize()
                Text(verbatim: "\(called ?? "#\(page.number)") · \(page.branch) → \(page.base)")
                    .foregroundStyle(Ink.secondary)
            }
            .font(.subheadline)
        }
        .listRowSeparator(.hidden)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
    }

    /// The open requests that go with it, from a branch of the same name in
    /// another repository of the workspace. Each leads to its own page.
    @ViewBuilder private func beside(_ page: PullPage, _ book: PullBook) -> some View {
        let several = host.projects.repositories(of: terminal, on: host)
        ForEach(several?.requests(beside: book.key, on: page.branch) ?? []) { request in
            Button {
                stack.go(to: WorkRoute(.pull, terminal, on: host, in: request.id), from: route(.pull))
            } label: {
                PullFact(link: true) { Text("Goes with \(request.called)") }
            }
            .buttonStyle(.plain).accessibilityIdentifier("pull-beside-" + request.called)
        }
    }

    /// What the agent was not told, and the way to hand it over. What people
    /// outside the repository wrote is read by a person first.
    @ViewBuilder private func untold(_ book: PullBook) -> some View {
        if let news = book.news {
            let layout = size.isAccessibilitySize
                ? AnyLayout(VStackLayout(alignment: .leading, spacing: 10))
                : AnyLayout(HStackLayout(alignment: .firstTextBaseline, spacing: 12))
            layout {
                VStack(alignment: .leading, spacing: 4) {
                    if !news.untold.isEmpty {
                        Text(verbatim: ChatWords.sentences(news.untold)).foregroundStyle(Ink.secondary)
                    }
                    if news.outside > 0 {
                        Text(
                            news.outside == 1
                                ? "1 comment is from outside the repository: read it before your agent does."
                                : "\(news.outside) comments are from outside the repository: read them before your agent does."
                        )
                        .foregroundStyle(Ink.waitingText)
                    }
                }
                if !size.isAccessibilitySize { Spacer(minLength: 0) }
                Button {
                    hand(["news"], book)
                } label: {
                    Text(verbatim: host.handsTo(beside: terminal.id)).font(.subheadline.weight(.medium))
                        .padding(.horizontal, 12)
                        .padding(.vertical, size.isAccessibilitySize ? 6 : 0)
                        .frame(minHeight: 34).background(Plane.field, in: .capsule)
                }
                .buttonStyle(.plain).disabled(!book.free)
                .fixedSize(horizontal: !size.isAccessibilitySize, vertical: true)
                .accessibilityIdentifier("pull-hand-news")
            }
            .font(.subheadline)
        }
    }

    /// One row each for what it changes and where it stands.
    @ViewBuilder private func facts(_ page: PullPage, _ book: PullBook) -> some View {
        NavigationLink(value: route(.pullFiles)) {
            PullFact(link: true) {
                Text(page.files == 1 ? "1 file" : "\(page.files) files")
                LineCounts(added: page.added, removed: page.removed)
            }
        }
        .navigationLinkIndicatorVisibility(.hidden).accessibilityIdentifier("pull-files")
        NavigationLink(value: route(.pullCommits)) {
            PullFact(link: true) {
                switch book.more?.commits.count {
                case nil: Text("Commits")
                case 1: Text("1 commit")
                case PullMore.most: Text("The last \(PullMore.most) commits")
                case let count?: Text("\(count) commits")
                }
            }
        }
        .navigationLinkIndicatorVisibility(.hidden).accessibilityIdentifier("pull-commits")
        if page.live, page.queue > 0 {
            PullFact(.working) { Text("In the merge queue, place \(page.queue)") }
        } else if page.live, !page.auto.isEmpty {
            PullFact(.working) { Text("Merges itself once its checks pass") }
        }
        if page.live, page.mergeable == "no" { PullFact(.failed) { Text("Conflicts with \(page.base)") } }
        if !PullLook.open(page).isEmpty {
            // Each stands in a section of its own.
        } else if page.checks.isEmpty {
            if page.live { PullFact { Text("No checks ran") } }
        } else {
            let passed = page.checks.count { $0.state == "passing" }
            NavigationLink(value: route(.pullChecks)) {
                PullFact(passed > 0 ? .done : nil, link: true) {
                    Text(passed == 0 ? "No checks ran" : passed == 1 ? "1 check passed" : "\(passed) checks passed")
                }
            }
            .navigationLinkIndicatorVisibility(.hidden).accessibilityIdentifier("pull-checks")
        }
        review(page)
    }

    /// Who approved it, who asks for changes, and who was asked.
    @ViewBuilder private func review(_ page: PullPage) -> some View {
        let changes = page.reviewers(who: "changes")
        let approved = page.reviewers(who: "approved")
        let waiting = page.reviewers(who: "requested")
        if !changes.isEmpty {
            PullFact(.question) { Text("Changes asked for by \(changes.formatted(.list(type: .and)))") }
        } else if page.live, page.review == "changes" {
            PullFact(.question) { Text("Changes asked for") }
        }
        if !approved.isEmpty { PullFact(.done) { Text("Approved by \(approved.formatted(.list(type: .and)))") } }
        if page.live, !waiting.isEmpty {
            PullFact { Text("Waiting for a review from \(waiting.formatted(.list(type: .and)))") }
        } else if page.live, page.review == "required" {
            PullFact { Text("Waiting for a review") }
        }
    }

    /// The checks by name while one of them did not pass. Of many, the
    /// others are one row.
    @ViewBuilder private func checks(_ page: PullPage) -> some View {
        let open = PullLook.open(page)
        if !open.isEmpty {
            let ranked = PullSteps.ranked(page.checks)
            let shown = ranked.count <= 6 ? ranked : open
            Section {
                TitleRow("Checks")
                ForEach(shown) { CheckRow(check: $0, route: route(.pullCheck($0.id))) }
                    .listRowInsets(ChangesRow.insets)
                if shown.count < ranked.count {
                    NavigationLink(value: route(.pullChecks)) {
                        PullFact(link: true) { Text("All \(ranked.count) checks") }
                    }
                    .navigationLinkIndicatorVisibility(.hidden).accessibilityIdentifier("pull-checks")
                    .listRowInsets(ChangesRow.insets)
                }
            }
        }
    }

    // MARK: What was said

    @ViewBuilder private func threads(_ page: PullPage) -> some View {
        let open = page.openThreads
        if !open.isEmpty {
            Section {
                TitleRow(Text("Waiting for an answer · \(open.count)"))
                ForEach(open) { thread($0, page) }.listRowInsets(ChangesRow.insets)
            }
        }
        let done = page.threads.filter(\.resolved)
        if !done.isEmpty {
            Section {
                FoldRow(open: $resolved) {
                    Text(done.count == 1 ? "1 resolved" : "\(done.count) resolved").foregroundStyle(Ink.secondary)
                }
                .accessibilityIdentifier("pull-resolved")
                if resolved { ForEach(done) { thread($0, page) } }
            }
            .listRowInsets(ChangesRow.insets)
        }
    }

    private func thread(_ thread: PullPage.Thread, _ page: PullPage) -> some View {
        let first = thread.comments.first
        return NavigationLink(value: route(.pullThread(thread.id))) {
            HStack(spacing: 8) {
                VStack(alignment: .leading, spacing: 3) {
                    CommentHead(comment: first, page: page) {
                        Text(verbatim: PullLook.place(thread)).font(.footnote.monospaced())
                            .foregroundStyle(Ink.secondary).lineLimit(1).truncationMode(.middle)
                    }
                    Text(verbatim: PullLook.preview(first?.body ?? "")).lineLimit(2)
                }
                Spacer(minLength: 4)
                WaySign()
            }
            .contentShape(.rect)
            .accessibilityElement(children: .combine)
        }
        .navigationLinkIndicatorVisibility(.hidden)
        .accessibilityIdentifier("pull-thread-" + thread.id)
    }

    /// What was said of the whole, in the order it was said. A long one is
    /// shown to its eighth line, and whole after a press.
    @ViewBuilder private func said(_ page: PullPage) -> some View {
        let said = page.comments.filter {
            !$0.body.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || PullLook.kind($0.kind) != nil
        }
        if !said.isEmpty {
            Section {
                TitleRow("On the whole")
                ForEach(said.suffix(30)) { comment in
                    WholeComment(comment: comment, page: page, open: whole.contains(comment.id)) {
                        withAnimation(.snappy) { if whole.remove(comment.id) == nil { whole.insert(comment.id) } }
                    } read: {
                        host.projects.pull(of: terminal, on: host, in: repository).shown([comment])
                    }
                }
                .listRowInsets(ChangesRow.insets)
            }
        }
    }

    // MARK: The foot

    /// What "…" and a row above ask and hand over is taken here, whatever
    /// stands at the foot meanwhile.
    private func foot(_ book: PullBook) -> some View {
        VStack(spacing: 0) {
            HostLine(host: host)
            if let page = book.page {
                if let writing = book.writing {
                    if writing == .changes, let words = pending(book) { FootLine(text: words) }
                    field(writing, book)
                } else {
                    if host.canInteract { line(page, book) }
                    if let main = PullSteps.main(page) { action(main.step, main.ready, page, book) }
                }
            }
        }
        .askBeside(
            title(question, number: book.page?.number ?? 0), item: $question, message: message(question, book)
        ) { question in
            switch question {
            case .approve: Button("Approve") { book.approve() }
            case .send: Button("Send Review") { book.sendReview() }
            case .close: Button("Close Pull Request", role: .destructive) { book.close() }
            }
        }
        .handsWords($handing, host: host, terminal: terminal) { book.say($0) }
    }

    /// What was done last or is being done, else why the main action waits.
    @ViewBuilder private func line(_ page: PullPage, _ book: PullBook) -> some View {
        if let words = PullLook.doing(book.acting) {
            FootLine(text: Text(words), id: "pull-result")
        } else if let result = book.result {
            FootLine(text: Text(verbatim: ChatWords.sentences(result)), id: "pull-result")
        } else if let failure = book.failure {
            FootLine(text: Text(verbatim: ChatWords.sentences(failure)), id: "pull-result")
        } else if let why = PullSteps.why(page) {
            FootLine(text: Text(verbatim: ChatWords.sentences(why)), id: "pull-result")
        }
    }

    private func action(_ step: PullSteps.Main, _ ready: Bool, _ page: PullPage, _ book: PullBook) -> some View {
        let busy: Bool =
            switch (book.acting, step) {
            case (.merge, .merge), (.ready, .ready), (.asking, .checks), (.asking, .conflicts), (.asking, .review): true
            default: false
            }
        let title = busy && step == .merge ? String(localized: "Merging…") : PullSteps.title(step, page)
        let asked = merging ?? page
        return MainAction(Text(verbatim: title), busy: busy) {
            switch step {
            case .merge: merging = page
            case .ready: book.markReady()
            case .checks: hand(["checks"], book)
            case .conflicts: hand(["conflicts"], book)
            case .review: hand(["review"], book)
            }
        }
        .disabled(!ready || !book.ready || book.acting != nil)
        .accessibilityIdentifier(step == .merge ? "pull-merge" : "pull-main")
        .askBeside(
            Text("Merge #\(String(asked.number))?"), item: $merging,
            message: Text(
                "#\(String(asked.number)) goes into \(asked.base) on \(asked.host) as it stands now: \(asked.files) files, +\(asked.added) −\(asked.removed). This cannot be undone from here."
            )
        ) { page in
            ForEach(page.methods, id: \.self) { method in
                Button(PullWords.method(method)) { book.merge(method, at: page.head) }
                    .accessibilityIdentifier("pull-merge-" + method)
            }
        }
    }

    private func hand(_ what: [String], _ book: PullBook) { book.ask(what) { handing = $0 } }

    /// A comment on the whole, or what a review that asks for changes says.
    private func field(_ writing: PullBook.Writing, _ book: PullBook) -> some View {
        @Bindable var book = book
        let comments = writing == .comment
        return FootField(
            comments ? Text("Comment on the pull request") : Text("What should change?"),
            text: comments ? $book.comment : $book.changes, focused: $typing, symbol: "arrow.up",
            name: comments ? Text("Comment") : Text("Request Changes"), ready: book.free,
            busy: book.acting == (comments ? .comment : .askChanges), fieldID: "pull-comment-field",
            confirmID: "pull-comment-send"
        ) {
            typing = false
            book.send()
        }
        .onAppear { typing = true }
        .onChange(of: book.focusRequests) { typing = true }
        // An empty field goes with its keyboard.
        .onChange(of: typing) {
            let text = comments ? book.comment : book.changes
            if !typing, text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { book.stopWriting() }
        }
        .accessibilityAction(.escape) { book.stopWriting() }
    }

    // MARK: Questions

    private func title(_ question: Question?, number: Int) -> Text {
        switch question {
        case .approve: Text("Approve #\(String(number))?")
        case .send: Text("Send your review?")
        case .close, nil: Text("Close #\(String(number))?")
        }
    }

    /// The comments that wait in the reader's review become public with
    /// whatever review is sent; until they are read, that some may.
    private func pending(_ book: PullBook) -> Text? {
        switch book.more?.pending {
        case nil: Text("Comments that wait in your review go with it.")
        case 0: nil
        case 1: Text("1 comment waits in your review and goes with it.")
        case let count?: Text("\(count) comments wait in your review and go with it.")
        }
    }

    private func message(_ question: Question?, _ book: PullBook) -> Text? {
        switch question {
        case .approve: pending(book) ?? Text("Your approval stands on GitHub in your name.")
        case .send: pending(book)
        case .close, nil: Text("It stays on GitHub, closed; it can be opened again there.")
        }
    }

    // MARK: The menu

    /// Its other steps, in groups: who hears of it, what a person says of
    /// it, what is done with it, and closing it.
    @ViewBuilder private func menu(_ page: PullPage, _ book: PullBook) -> some View {
        if page.live, let watches = book.watches {
            Section {
                Toggle("Tell the Agent", systemImage: "bell", isOn: Binding(get: { watches }, set: book.watch))
                    .disabled(!book.ready || book.watching != nil)
                    .accessibilityIdentifier("pull-watch")
            }
        }
        Section {
            Button("Write a Comment…", systemImage: "text.bubble") { book.write(.comment) }
            if page.live, !book.older {
                Menu("Review", systemImage: "eye") {
                    Button("Approve…", systemImage: "checkmark.circle") { question = .approve }
                    if (book.more?.pending ?? 0) > 0 {
                        Button("Send Review…", systemImage: "text.bubble") { question = .send }
                    }
                    Button("Request Changes…", systemImage: "exclamationmark.circle") { book.write(.changes) }
                }
                .accessibilityIdentifier("pull-review")
            }
            if page.live {
                Button("Request Review…", systemImage: "person.badge.plus") { asking = true }
                    .accessibilityIdentifier("pull-request-review")
            }
        }
        .disabled(!book.free)
        Section {
            // Those that were cancelled run again with those that failed.
            if page.write, page.live, page.checks.contains(where: { $0.failed || $0.state == "cancelled" }) {
                Button("Rerun Failed", systemImage: "arrow.clockwise") { book.rerun() }.disabled(!book.free)
                    .accessibilityIdentifier("pull-rerun")
            }
            if page.write, page.state == "open" {
                Button("Convert to Draft", systemImage: "pencil.line") { book.makeDraft() }.disabled(!book.free)
            }
            if let url = page.page { Button("Open on GitHub", systemImage: "safari") { openURL(url) } }
        }
        if page.write, page.live {
            Section {
                Button("Close Pull Request…", systemImage: "xmark.circle", role: .destructive) { question = .close }
                    .disabled(!book.free)
            }
        }
    }
}

/// What stands in the middle of a request's page until it is read: that it is
/// being read, that there is none, or why it could not be.
struct PullWaiting: View {
    let host: Computer
    let book: PullBook
    @Environment(Fleet.self) private var fleet
    /// It has been asked for some seconds: GitHub answers through the computer.
    @State private var slow = false

    var body: some View {
        if let failure = book.failure {
            if let known = book.known, let heading = book.heading {
                PullUnread(known: known, heading: heading, why: ChatWords.sentences(failure)) { book.refresh() }
            } else {
                RetryNotice(error: failure) { book.refresh() }
            }
        } else if book.none {
            ContentUnavailableView(
                book.name == nil ? "This workspace has no open pull request" : "This branch has no open pull request",
                systemImage: "arrow.triangle.pull")
        } else {
            VStack(spacing: 10) {
                ProgressView()
                Group {
                    if slow { Text("Still reading from GitHub") } else { Text("Asking \(fleet.computerName(host))") }
                }
                .font(.subheadline).foregroundStyle(Ink.secondary)
            }
            .task {
                try? await Task.sleep(for: .seconds(4))
                if !Task.isCancelled { slow = true }
            }
        }
    }
}

/// A request whose page could not be read: what is known of it all the same,
/// why its page is not there, and the two ways on.
private struct PullUnread: View {
    let known: PullBook.Known
    let heading: String
    let why: String
    let retry: () -> Void
    @Environment(\.openURL) private var openURL

    var body: some View {
        let state = known.state ?? "open"
        ContentUnavailableView {
            Label {
                Text(verbatim: heading)
            } icon: {
                Image(systemName: PullLook.symbol(state)).foregroundStyle(PullLook.ink(state))
            }
        } description: {
            VStack(spacing: 8) {
                if let state = known.state {
                    Text(verbatim: PullWords.state(state)).fontWeight(.medium).foregroundStyle(PullLook.ink(state))
                }
                Text(verbatim: why).textSelection(.enabled).foregroundStyle(Ink.secondary)
            }
        } actions: {
            Button("Try Again", action: retry).quietWay()
            if let page = known.page {
                Button("Open on GitHub", systemImage: "safari") { openURL(page) }.quietWay()
            }
        }
    }
}

/// What a step was refused with.
struct PullIssue: ViewModifier {
    @Bindable var book: PullBook
    let host: Computer
    @Environment(Fleet.self) private var fleet

    /// That the computer does not know how: its Moonship is to be updated.
    static var older: String { String(localized: "Update Moonship on that computer to do this here.") }

    /// What such an alert offers: the way to update the computer, where that
    /// is what it takes.
    @ViewBuilder static func ways(_ issue: String?, update: @escaping () -> Void) -> some View {
        if issue == older { Button("Update…", action: update) }
        Button("OK", role: .cancel) {}
    }

    func body(content: Content) -> some View {
        content.alert(
            "That did not work",
            isPresented: Binding(get: { book.issue != nil }, set: { if !$0 { book.issue = nil } })
        ) {
            Self.ways(book.issue) { fleet.openUpdates(of: host) }
        } message: {
            Text(verbatim: ChatWords.sentences(book.issue ?? ""))
        }
    }
}

/// Reads a pull request again once an agent's turn has ended, which may have
/// pushed to it, and once its computer is reached anew.
private struct PullFollowing: ViewModifier {
    let book: PullBook
    let host: Computer
    let terminal: Terminal

    func body(content: Content) -> some View {
        content.onChange(of: ShipWatch(host: host, terminal: terminal.id)) { book.refresh() }
    }
}

extension View {
    /// Said of each page that shows the state of a pull request, not of its
    /// first alone: one that another page covers is told nothing.
    func followsPull(_ book: PullBook, of terminal: Terminal, on host: Computer) -> some View {
        modifier(PullFollowing(book: book, host: host, terminal: terminal))
    }
}

/// One thing a request says of itself: its sign, its words, and an arrow
/// where a press opens more.
struct PullFact<Words: View>: View {
    let sign: StatusGlyph.State?
    let link: Bool
    let words: Words

    init(_ sign: StatusGlyph.State? = nil, link: Bool = false, @ViewBuilder words: () -> Words) {
        self.sign = sign
        self.link = link
        self.words = words()
    }

    var body: some View {
        HStack(spacing: 12) {
            if let sign { StatusGlyph(state: sign, size: 18).accessibilityHidden(true) }
            words
            Spacer(minLength: 8)
            if link { WaySign() }
        }
        .contentShape(.rect)
        .accessibilityElement(children: .combine)
        .alignmentGuide(.listRowSeparatorLeading) { _ in 0 }
    }
}

/// A check by its name: how it stands, whether a merge needs it, and how
/// long it took. A press opens its log, or the page of whoever runs it.
struct CheckRow: View {
    let check: PullPage.Check
    let route: WorkRoute
    @Environment(\.openURL) private var openURL
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        Group {
            if !check.job.isEmpty {
                NavigationLink(value: route) { row("chevron.right") }.navigationLinkIndicatorVisibility(.hidden)
            } else if let url = PullLook.link(check.url) {
                Button { openURL(url) } label: { row("arrow.up.right") }.buttonStyle(.plain)
            } else {
                row(nil)
            }
        }
        .accessibilityIdentifier("pull-check-" + check.name)
    }

    private func row(_ symbol: String?) -> some View {
        HStack(spacing: 12) {
            StatusGlyph(state: PullLook.sign(check.state), size: 18).frame(width: ChangesRow.sign).accessibilityHidden(true)
            let layout = size.isAccessibilitySize
                ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4)) : AnyLayout(HStackLayout(spacing: 12))
            layout {
                Text(verbatim: check.name).font(.subheadline.monospaced()).lineLimit(size.isAccessibilitySize ? 3 : 1)
                    .truncationMode(.middle)
                if check.required {
                    Text("required").font(.caption).foregroundStyle(Ink.secondary).fixedSize()
                }
                if !size.isAccessibilitySize { Spacer(minLength: 4) }
                Text(verbatim: PullLook.detail(check)).font(.subheadline)
                    .foregroundStyle(check.failed ? Ink.failedText : Ink.secondary)
                    .lineLimit(size.isAccessibilitySize ? 2 : 1)
                    .fixedSize(horizontal: !size.isAccessibilitySize, vertical: true)
            }
            if size.isAccessibilitySize { Spacer(minLength: 4) }
            if let symbol { WaySign(name: symbol) }
        }
        .contentShape(.rect)
        .accessibilityElement(children: .combine)
    }
}

/// Who wrote a comment, and what stands beside the name; under it where the
/// line is too short, so that a writer from outside is always told.
struct CommentHead<Beside: View>: View {
    let comment: PullPage.Comment?
    let page: PullPage
    @ViewBuilder let beside: Beside

    var body: some View {
        ViewThatFits(in: .horizontal) {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                name
                beside
                outside
            }
            VStack(alignment: .leading, spacing: 2) {
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    name
                    beside
                }
                outside
            }
            VStack(alignment: .leading, spacing: 2) {
                name
                beside
                outside
            }
        }
    }

    private var name: some View {
        Text(verbatim: PullLook.author(comment?.author ?? "", page)).font(.subheadline.weight(.semibold)).lineLimit(1)
    }

    @ViewBuilder private var outside: some View {
        if comment?.outside == true {
            Text("outside the repository").font(.caption).foregroundStyle(Ink.waitingText)
        }
    }
}

/// What a comment says, with what its Markdown means.
struct CommentWords: View {
    let words: String

    var body: some View {
        ChatMarkdownView(blocks: ChatMarkdown.blocks(PullLook.plain(words))).textSelection(.enabled)
    }
}

/// What someone wrote of the request as a whole. A long one is shown to its
/// eighth line, and whole after a press. Once it stands there whole, a person
/// has read it.
private struct WholeComment: View {
    let comment: PullPage.Comment
    let page: PullPage
    let open: Bool
    let press: () -> Void
    let read: () -> Void

    var body: some View {
        let long = PullLook.long(comment.body)
        VStack(alignment: .leading, spacing: 3) {
            if long {
                Button(action: press) {
                    VStack(alignment: .leading, spacing: 3) {
                        head
                        if !open {
                            Text(verbatim: PullLook.preview(comment.body)).lineLimit(8)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading).contentShape(.rect)
                    .accessibilityElement(children: .combine)
                }
                .buttonStyle(.plain)
                .accessibilityValue(open ? Text("Expanded") : Text("Collapsed"))
                .accessibilityIdentifier("pull-said-" + comment.id)
            } else {
                head.accessibilityElement(children: .combine)
            }
            if open || !long { CommentWords(words: comment.body).onAppear(perform: read) }
        }
    }

    private var head: some View {
        CommentHead(comment: comment, page: page) {
            if let kind = PullLook.kind(comment.kind) {
                Text(kind.words).font(.subheadline).foregroundStyle(kind.ink)
            }
        }
    }
}

/// How a request's states, checks and comments look and read.
enum PullLook {
    static func symbol(_ state: String) -> String {
        state == "merged" ? "arrow.triangle.merge" : state == "closed" ? "xmark.circle" : "arrow.triangle.pull"
    }

    static func ink(_ state: String) -> Color {
        switch state {
        case "merged": Ink.merged
        case "closed": Ink.failedText
        case "draft": Ink.secondary
        default: Ink.added
        }
    }

    static func sign(_ state: String) -> StatusGlyph.State {
        switch state {
        case "passing": .done
        case "failing": .failed
        case "running", "waiting": .working
        case "approval": .question
        default: .idle
        }
    }

    /// The checks that are told by name: they failed, still run or wait;
    /// where none does, those called off. One skipped says nothing.
    static func open(_ page: PullPage) -> [PullPage.Check] {
        let ranked = PullSteps.ranked(page.checks)
        let open = ranked.filter { !["passing", "skipped", "neutral", "cancelled"].contains($0.state) }
        return open.isEmpty ? ranked.filter { $0.state == "cancelled" } : open
    }

    /// How long it took, or how it stands where that says more.
    static func detail(_ check: PullPage.Check) -> String {
        switch check.state {
        case "failing": return String(localized: "Failed")
        case "running": return String(localized: "Running")
        case "waiting": return String(localized: "Waiting")
        case "approval": return String(localized: "Waits for approval")
        case "skipped": return String(localized: "Skipped")
        case "cancelled": return String(localized: "Cancelled")
        default: return ChatTime.duration(Int(min(max(check.seconds, 0), 1e7) * 1000)) ?? ""
        }
    }

    /// "mod.rs:128".
    static func place(_ thread: PullPage.Thread) -> String {
        let name = ReviewSource.visible((thread.path as NSString).lastPathComponent)
        return thread.line > 0 ? "\(name):\(thread.line)" : name
    }

    static func author(_ name: String, _ page: PullPage) -> String {
        if name.isEmpty { return String(localized: "Someone") }
        return name == page.viewer ? String(localized: "\(name) (you)") : name
    }

    static func kind(_ kind: String) -> (words: LocalizedStringKey, ink: Color)? {
        switch kind {
        case "approved": ("approved it", Ink.added)
        case "changes": ("asks for changes", Ink.waitingText)
        case "dismissed": ("was dismissed", Ink.tertiary)
        default: nil
        }
    }

    static func age(_ at: Double) -> String {
        at > 0 && at < 1e11 ? ConversationAge.words(seconds: Int(Date().timeIntervalSince1970 - at)) : ""
    }

    static func link(_ url: String) -> URL? {
        url.hasPrefix("https://") || url.hasPrefix("http://") ? URL(string: url) : nil
    }

    /// Without what a person does not see on GitHub either: the notes
    /// programs leave for themselves in a comment.
    static func plain(_ body: String) -> String {
        body.replacing(/(?s)<!--.*?-->/, with: "").trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// Its first lines, where only a few are shown: without the blank ones
    /// between its paragraphs and the marks around its code.
    static func preview(_ body: String) -> String {
        plain(body).split(whereSeparator: \.isNewline)
            .filter { !$0.allSatisfy(\.isWhitespace) && !$0.hasPrefix("```") }.joined(separator: "\n")
    }

    /// It takes more than about eight lines of a phone.
    static func long(_ body: String) -> Bool {
        let words = plain(body)
        return words.count > 400 || words.count(where: \.isNewline) > 8
    }

    /// What is being done, where the main action does not say it.
    static func doing(_ act: PullBook.Act?) -> LocalizedStringKey? {
        switch act {
        case .draft: "Converting to a draft…"
        case .close: "Closing…"
        case .rerun: "Running the failed checks again…"
        case .request: "Asking for a review…"
        case .approve, .askChanges, .review: "Sending your review…"
        case .comment: "Commenting…"
        default: nil
        }
    }
}
