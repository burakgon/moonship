import MoonshipBridge
import SwiftUI

/// The files of a pull request, each with a mark for whether the reader
/// viewed it. A press opens its changes.
struct PullFilesPage: View {
    let host: Computer
    let terminal: Terminal
    /// Which of the workspace's repositories it is about, where it has several.
    var repository: Data?
    @AppStorage("pull-hide-viewed") private var hideViewed = false

    var body: some View {
        let book = host.projects.pull(of: terminal, on: host, in: repository)
        let files = book.more?.files ?? []
        let viewed = files.count { $0.viewed == "viewed" }
        let shown = files.filter { !hideViewed || $0.viewed != "viewed" }
        let rest = files.count < PullMore.most ? 0 : (book.page?.files ?? 0) - files.count
        List {
            if !files.isEmpty {
                HStack {
                    Text("\(viewed) of \(files.count) viewed").font(.subheadline.weight(.semibold))
                    Spacer(minLength: 8)
                    if let page = book.page { LineCounts(added: page.added, removed: page.removed) }
                }
                .foregroundStyle(Ink.secondary).titleRow(first: true)
                ForEach(shown) { row($0, book) }
                if rest > 0 {
                    PullElsewhere(rest == 1 ? "1 more file on GitHub" : "\(rest) more files on GitHub", book: book, at: "files")
                }
            }
        }
        .listStyle(.plain)
        .overlay {
            if book.more == nil, book.page != nil {
                PullMoreWaiting("Update Moonship on that computer to see the files here.", host: host, book: book)
            } else if book.page == nil {
                PullWaiting(host: host, book: book)
            } else if shown.isEmpty, !files.isEmpty, rest <= 0 {
                ContentUnavailableView("You viewed every file", systemImage: "checkmark.circle")
            }
        }
        .navigationTitle("Files").navigationBarTitleDisplayMode(.inline)
        .barSubtitle(book.called)
        .toolbar {
            PageMenu {
                Toggle("Hide Viewed", systemImage: "eye.slash", isOn: $hideViewed)
                    .accessibilityIdentifier("pull-hide-viewed")
            }
        }
        .refreshable {
            book.refresh()
            await book.settled()
        }
        .modifier(PullIssue(book: book, host: host))
        .onAppear {
            if book.more == nil { book.refresh() }
            book.needDiff()
        }
        .followsPull(book, of: terminal, on: host)
    }

    private func row(_ file: PullMore.File, _ book: PullBook) -> some View {
        let on = file.viewed == "viewed"
        let words = ChangesRow.words
        return HStack(spacing: 0) {
            Button {
                book.view(file.path, !on)
            } label: {
                Image(systemName: on ? "checkmark.circle.fill" : "circle").font(.title3)
                    .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                    .foregroundStyle(on ? AnyShapeStyle(.primary) : AnyShapeStyle(.tertiary))
                    .frame(width: ChangesRow.sign).padding(.leading, Measure.margin).padding(.trailing, 12)
                    .frame(minHeight: Measure.target).contentShape(.rect)
            }
            .buttonStyle(.plain).disabled(!book.free)
            .accessibilityLabel("Viewed").accessibilityValue(on ? Text("On") : Text("Off"))
            .accessibilityIdentifier("pull-viewed-" + file.path)
            NavigationLink(value: WorkRoute(.pullFile(file.path, line: nil), terminal, on: host, in: repository)) {
                VStack(alignment: .leading, spacing: -4) {
                    FileRow(
                        file: ChangedFile(path: file.path, code: file.code, added: file.added, removed: file.removed))
                    if file.viewed == "changed" {
                        Text("Changed since you viewed it").font(.caption).foregroundStyle(Ink.waitingText)
                            .padding(.bottom, 9)
                    }
                }
            }
            .navigationLinkIndicatorVisibility(.hidden)
            .accessibilityIdentifier("pull-file-" + file.path)
        }
        .listRowInsets(EdgeInsets(top: 0, leading: 0, bottom: 0, trailing: Measure.margin))
        .alignmentGuide(.listRowSeparatorLeading) { _ in words }
    }
}

/// One file of a pull request: its changes against the base. A press on a
/// line opens a field for a comment on it, sent now or kept in the reader's
/// review. The main action marks it viewed, and then opens the next file.
struct PullFileView: View {
    let host: Computer
    let terminal: Terminal
    /// Which of the workspace's repositories it is about, where it has several.
    var repository: Data?
    let path: String
    /// The line it opens at, and whether that is counted before the change.
    var line: Int?
    var old: Bool?
    @PageStack private var stack
    @Environment(\.openURL) private var openURL
    @State private var diff: FileDiff?
    @State private var failure: String?
    @State private var gone = false
    @State private var reading = UUID()
    @State private var place = DiffPlace()
    @State private var discarding = false
    @State private var slow = false
    @AppStorage("diff-wrap") private var wrap = true
    @AppStorage("pull-hide-viewed") private var hideViewed = false
    @FocusState private var typing: Bool

    var body: some View {
        let book = host.projects.pull(of: terminal, on: host, in: repository)
        ScrollViewReader { reader in
            content(book)
                .pageFoot { foot(book) }
                .toolbar {
                    DiffJumps(diff: diff, place: place, reader: reader)
                    PageMenu { menu(book) }
                }
                .onChange(of: typing) { if typing { reveal(book, reader) } }
                .onChange(of: diff == nil) { if diff != nil, let line { show(line, reader) } }
        }
        .navigationTitle(Text(verbatim: ReviewSource.visible((path as NSString).lastPathComponent)))
        .barSubtitle(PatchWords.subtitle(path, diff, in: book.name), beside: 3)
        .navigationBarTitleDisplayMode(.inline)
        .modifier(PullIssue(book: book, host: host))
        .task(id: reading) { await read(book) }
        // The branch moved on: its changes are read anew, and what is being
        // written goes with its line.
        .onChange(of: book.diff?.tip) { if diff != nil { reading = UUID() } }
        .onChange(of: host.canInteract && book.item != nil) { _, can in if can, diff == nil { reading = UUID() } }
    }

    private func read(_ book: PullBook) async {
        failure = nil
        do {
            if book.page == nil { book.refresh() }
            let read = try await book.file(path, for: terminal)
            book.follow(path, in: read)
            diff = read
            gone = read == nil
            place.change = nil
        } catch { if !Task.isCancelled, diff == nil { failure = error.localizedDescription } }
    }

    /// The row a comment is written on, in the diff that is shown.
    private func row(of draft: PullLineDraft?) -> Int? {
        guard let draft, let half = diff?.halves.first else { return nil }
        return half.patch.place(of: draft.anchor).map { half.offset + $0.upperBound }
    }

    @ViewBuilder private func content(_ book: PullBook) -> some View {
        if let failure {
            RetryNotice(error: failure) {
                book.needDiff(again: true)
                reading = UUID()
            }
        } else if gone {
            ContentUnavailableView("This file is no longer in the pull request", systemImage: "doc")
        } else if let diff {
            DiffLines(
                diff: diff, path: path, wrap: wrap, place: place, noted: row(of: book.lines[path]).map { $0...$0 },
                hint: book.page?.live == true ? "Writes a comment on this line" : nil,
                press: { press($0, in: diff, book) }
            ) { _, line in
                Button("Copy Line", systemImage: "doc.on.doc") { UIPasteboard.general.string = String(line.content) }
            } under: { _ in
                EmptyView()
            }
        } else {
            VStack(spacing: 10) {
                ProgressView()
                if slow { Text("Still reading from GitHub").font(.subheadline).foregroundStyle(Ink.secondary) }
            }
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .task {
                try? await Task.sleep(for: .seconds(4))
                if !Task.isCancelled { slow = true }
            }
        }
    }

    private func show(_ line: Int, _ reader: ScrollViewProxy) {
        guard let half = diff?.halves.first else { return }
        let now = old == true ? nil : half.rows.first { $0.after == line }
        guard let row = now ?? half.rows.first(where: { $0.before == line }) else { return }
        Task { reader.scrollTo(half.offset + row.id, anchor: .center) }
    }

    // MARK: A comment on a line

    private func press(_ id: Int, in diff: FileDiff, _ book: PullBook) {
        guard book.page?.live == true, let half = diff.half(of: id), half.patch.lines[id - half.offset].number != nil
        else { return }
        let at = id - half.offset
        if row(of: book.lines[path]) == id {
            typing.toggle()
        } else {
            // On another line now, with the words written so far.
            book.lines[path] = PullLineDraft(anchor: half.patch.anchor(at...at), text: book.lines[path]?.text ?? "")
            typing = true
        }
    }

    private func reveal(_ book: PullBook, _ reader: ScrollViewProxy) {
        guard let row = row(of: book.lines[path]) else { return }
        Task {
            try? await Task.sleep(for: .milliseconds(420))
            withAnimation(.snappy) { reader.scrollTo(row) }
        }
    }

    // MARK: The foot

    private func foot(_ book: PullBook) -> some View {
        VStack(spacing: 0) {
            HostLine(host: host)
            if let draft = book.lines[path] {
                field(draft, book)
            } else {
                if let result = book.result { FootLine(text: Text(verbatim: ChatWords.sentences(result)), id: "pull-result") }
                if diff != nil || gone { action(book) }
            }
        }
    }

    @ViewBuilder private func field(_ draft: PullLineDraft, _ book: PullBook) -> some View {
        // The branch moved on without it: there is no line to put it on.
        let lost = diff != nil && row(of: draft) == nil
        if lost { FootLine(text: Text("That line is no longer in the diff. Press the line you mean now.")) }
        FootField(
            draft.old
                ? Text("Comment on original line \(String(draft.line))")
                : Text("Comment on line \(String(draft.line))"),
            text: Binding(get: { book.lines[path]?.text ?? "" }, set: { book.lines[path]?.text = $0 }),
            focused: $typing, symbol: "arrow.up", name: Text("Comment Now"), ready: book.free && !lost,
            busy: book.acting == .line(now: true), fieldID: "pull-line-field", confirmID: "pull-line-send"
        ) {
            send(book, now: true)
        } beside: {
            HStack(spacing: 6) {
                FootChip(Text("Add to Review"), systemImage: "plus.bubble", busy: book.acting == .line(now: false)) {
                    send(book, now: false)
                }
                .disabled(!draft.written || !book.free || lost)
                .accessibilityIdentifier("pull-line-add")
                // An empty one just goes; one with words asks first.
                FootChip(Text("Cancel"), systemImage: "xmark") {
                    if draft.written { discarding = true } else { put(away: book) }
                }
                .askBeside(Text("Discard this comment?"), isPresented: $discarding) {
                    Button("Discard", role: .destructive) { put(away: book) }
                }
                .accessibilityIdentifier("pull-line-cancel")
            }
        }
        // An empty field goes with its keyboard.
        .onChange(of: typing) { if !typing, book.lines[path]?.written == false { book.lines[path] = nil } }
    }

    private func send(_ book: PullBook, now: Bool) {
        typing = false
        book.comment(on: path, now: now)
    }

    private func put(away book: PullBook) {
        typing = false
        book.lines[path] = nil
    }

    /// Read, it is marked viewed; then the next one is opened.
    @ViewBuilder private func action(_ book: PullBook) -> some View {
        let file = book.more?.files.first { $0.path == path }
        let next = next(book)
        if let file, file.viewed != "viewed" {
            MainAction("Mark as Viewed") { book.view(path, true) }
                .disabled(!book.free).accessibilityIdentifier("pull-viewed")
        } else if let next {
            MainAction("Next File") { open(next) }.accessibilityIdentifier("pull-next-file")
        }
    }

    /// The file after this one in the list the reader came from: the next
    /// one not viewed yet, where there is any.
    private func next(_ book: PullBook) -> String? {
        let files = book.more?.files ?? []
        guard let index = files.firstIndex(where: { $0.path == path }) else { return nil }
        let after = files[(index + 1)...]
        return (after.first { $0.viewed != "viewed" } ?? (hideViewed ? nil : after.first))?.path
    }

    private func open(_ next: String) {
        let here = WorkRoute(.pullFile(path, line: line, old: old), terminal, on: host, in: repository)
        stack.replace(here, with: WorkRoute(.pullFile(next, line: nil), terminal, on: host, in: repository))
    }

    @ViewBuilder private func menu(_ book: PullBook) -> some View {
        let file = book.more?.files.first { $0.path == path }
        Section {
            if file?.viewed == "viewed" {
                Button("Mark as Not Viewed", systemImage: "eye.slash") { book.view(path, false) }.disabled(!book.free)
            } else if let next = next(book) {
                Button("Next File", systemImage: "chevron.right") { open(next) }
            }
            if diff?.isEmpty == false { Toggle("Wrap Lines", systemImage: "text.wrap", isOn: $wrap) }
        }
        if let url = book.page?.page {
            Section { Button("Open on GitHub", systemImage: "safari") { openURL(url.appending(path: "files")) } }
        }
    }
}

/// The commits of a pull request, oldest first as GitHub lists them, each
/// with how its checks went.
struct PullCommitsPage: View {
    let host: Computer
    let terminal: Terminal
    /// Which of the workspace's repositories it is about, where it has several.
    var repository: Data?

    var body: some View {
        let book = host.projects.pull(of: terminal, on: host, in: repository)
        let commits = book.more?.commits ?? []
        List {
            // Only the last ones are listed, and what came before stands before them.
            if commits.count >= PullMore.most { PullElsewhere("Older commits on GitHub", book: book, at: "commits") }
            ForEach(commits) { commit in
                HStack(spacing: 12) {
                    StatusGlyph(state: PullLook.sign(commit.ci), size: 18).frame(width: ChangesRow.sign)
                    VStack(alignment: .leading, spacing: 3) {
                        Text(verbatim: ReviewSource.visible(commit.title)).fixedSize(horizontal: false, vertical: true)
                        Text(
                            verbatim: [String(commit.oid.prefix(7)), commit.author, PullLook.age(commit.at)]
                                .filter { !$0.isEmpty }.joined(separator: " · ")
                        )
                        .font(.subheadline).foregroundStyle(Ink.secondary)
                    }
                    Spacer(minLength: 0)
                }
                .listRowInsets(ChangesRow.insets)
                .listRowSeparator(commit.id == commits.first?.id ? .hidden : .automatic, edges: .top)
                .accessibilityElement(children: .combine)
            }
        }
        .listStyle(.plain)
        .overlay {
            if book.page == nil {
                PullWaiting(host: host, book: book)
            } else if let more = book.more {
                if more.commits.isEmpty {
                    ContentUnavailableView("No commits", systemImage: "smallcircle.filled.circle")
                }
            } else {
                PullMoreWaiting("Update Moonship on that computer to see the commits here.", host: host, book: book)
            }
        }
        .navigationTitle("Commits").navigationBarTitleDisplayMode(.inline)
        .barSubtitle(book.called)
        .refreshable {
            book.refresh()
            await book.settled()
        }
        .onAppear { if book.more == nil { book.refresh() } }
        .followsPull(book, of: terminal, on: host)
    }
}

/// Every check of a pull request.
struct PullChecksPage: View {
    let host: Computer
    let terminal: Terminal
    /// Which of the workspace's repositories it is about, where it has several.
    var repository: Data?

    var body: some View {
        let book = host.projects.pull(of: terminal, on: host, in: repository)
        let checks = PullSteps.ranked(book.page?.checks ?? [])
        List {
            ForEach(checks) { check in
                CheckRow(check: check, route: WorkRoute(.pullCheck(check.id), terminal, on: host, in: repository))
                    .listRowInsets(ChangesRow.insets)
                    .listRowSeparator(check.id == checks.first?.id ? .hidden : .automatic, edges: .top)
            }
        }
        .listStyle(.plain)
        .overlay {
            if book.page == nil {
                PullWaiting(host: host, book: book)
            } else if book.page?.checks.isEmpty == true {
                ContentUnavailableView("No checks ran", systemImage: "checkmark.circle")
            }
        }
        .navigationTitle("Checks").navigationBarTitleDisplayMode(.inline)
        .barSubtitle(book.called)
        .refreshable {
            book.refresh()
            await book.settled()
        }
        .onAppear { if book.page == nil { book.refresh() } }
        .followsPull(book, of: terminal, on: host)
    }
}

/// One check: what its log ends with. A failed one can be handed to the
/// agent from here, as from the request's page.
struct PullCheckPage: View {
    let host: Computer
    let terminal: Terminal
    /// Which of the workspace's repositories it is about, where it has several.
    var repository: Data?
    let check: String
    @Environment(\.openURL) private var openURL
    @State private var log: String?
    @State private var step = ""
    @State private var failure: String?
    @State private var reading = 0
    @State private var handing: HandedWords?

    var body: some View {
        let book = host.projects.pull(of: terminal, on: host, in: repository)
        let check = book.check(check)
        PrintedText(log ?? "", title: step)
            .id(log == nil)
            .overlay {
                if let failure {
                    RetryNotice(error: failure) { reading += 1 }
                } else if log == nil {
                    ProgressView()
                } else if log?.isEmpty == true, step.isEmpty {
                    ContentUnavailableView("Its log is empty", systemImage: "doc.text")
                }
            }
            .pageFoot {
                VStack(spacing: 0) {
                    HostLine(host: host)
                    if let result = book.result { FootLine(text: Text(verbatim: ChatWords.sentences(result))) }
                    if let page = book.page, page.live, check?.failed == true {
                        MainAction(Text(verbatim: PullSteps.title(.checks, page)), busy: book.acting == .asking) {
                            book.ask(["checks"]) { handing = $0 }
                        }
                        .disabled(!book.free)
                        .accessibilityIdentifier("pull-main")
                    }
                }
                .handsWords($handing, host: host, terminal: terminal) { book.say($0) }
            }
            // Run again meanwhile, it is another check of the same name.
            .navigationTitle(Text(verbatim: check?.name ?? String(self.check.prefix { $0 != "\u{1}" })))
            .navigationBarTitleDisplayMode(.inline)
            .barSubtitle(
                [book.called, check.map(PullLook.detail)?.nilIfEmpty].compactMap { $0 }.joined(separator: " · ")
            )
            .toolbar {
                PageMenu {
                    PrintedText.Copy(log ?? "")
                    if let url = PullLook.link(check?.url ?? "") {
                        // Another service's check has its page there.
                        Button(
                            url.host() == book.page?.page?.host() ? "Open on GitHub" : "Open in Browser",
                            systemImage: "safari"
                        ) { openURL(url) }
                    }
                }
            }
            .modifier(PullIssue(book: book, host: host))
            .task(id: reading) { await read(check?.job ?? "") }
            // Reached anew after it could not be read: it is read by itself.
            .onChange(of: host.canInteract && book.item != nil) { _, can in if can, failure != nil { reading += 1 } }
    }

    private func read(_ job: String) async {
        failure = nil
        guard !job.isEmpty, let id = host.projects.pull(of: terminal, on: host, in: repository).item?.id.word else {
            failure = String(localized: "This check is no longer on the pull request.")
            return
        }
        switch await host.projectAnswer(["pull-log", id, job]) {
        case .success(let answer):
            step = answer["step"]?.string ?? ""
            log = (answer["log"]?.string ?? "").trimmingCharacters(in: .newlines)
        case .failure(let refusal): if !Task.isCancelled { failure = refusal.words }
        }
    }
}

/// One thread of a review: the lines it is about, what was said, and the
/// field to answer in; over it, by name, the two other ways to end it.
struct PullThreadPage: View {
    let host: Computer
    let terminal: Terminal
    /// Which of the workspace's repositories it is about, where it has several.
    var repository: Data?
    let thread: String
    @PageStack private var stack
    @Environment(\.openURL) private var openURL
    @State private var excerpt = [ReviewPatch.Line]()
    @State private var looked = false
    @State private var handing: HandedWords?
    @FocusState private var typing: Bool

    var body: some View {
        let book = host.projects.pull(of: terminal, on: host, in: repository)
        let thread = book.thread(thread)
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                if let thread, let page = book.page {
                    lines(thread, book)
                    ForEach(thread.comments) { comment in
                        VStack(alignment: .leading, spacing: 3) {
                            CommentHead(comment: comment, page: page) {
                                Text(verbatim: PullLook.age(comment.at)).font(.subheadline)
                                    .foregroundStyle(Ink.secondary)
                            }
                            CommentWords(words: comment.body)
                        }
                    }
                }
            }
            .padding(.horizontal, Measure.margin).padding(.vertical, 12)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .scrollDismissesKeyboard(.interactively)
        .overlay {
            if book.page == nil {
                PullWaiting(host: host, book: book)
            } else if thread == nil {
                ContentUnavailableView("This conversation is no longer on the pull request", systemImage: "text.bubble")
            }
        }
        .pageFoot { if let thread, let page = book.page { foot(thread, page, book) } }
        .navigationTitle(Text(verbatim: thread.map(PullLook.place) ?? "")).navigationBarTitleDisplayMode(.inline)
        .barSubtitle(subtitle(thread, book))
        .toolbar {
            PageMenu {
                if let thread, !thread.outdated, !book.older {
                    Button("Show in Diff", systemImage: "plusminus") {
                        let there = WorkPage.pullFile(thread.path, line: thread.line, old: thread.old)
                        stack.open(WorkRoute(there, terminal, on: host, in: repository))
                    }
                }
                if let url = PullLook.link(thread?.comments.first?.url ?? "") ?? book.page?.page {
                    Button("Open on GitHub", systemImage: "safari") { openURL(url) }
                }
            }
        }
        .modifier(PullIssue(book: book, host: host))
        .task(id: book.diff?.tip) { await look(thread, book) }
        .onAppear { if book.page == nil { book.refresh() } }
        .followsPull(book, of: terminal, on: host)
        // Read by a person now: their agent may read it too.
        .onChange(of: thread?.comments, initial: true) { if let thread { book.shown(thread.comments) } }
    }

    private func subtitle(_ thread: PullPage.Thread?, _ book: PullBook) -> String {
        guard let thread, let called = book.called else { return "" }
        return called + " · "
            + (thread.resolved ? String(localized: "resolved") : String(localized: "waiting for an answer"))
    }

    /// The line it is about with those beside it, as the diff has them now.
    @ViewBuilder private func lines(_ thread: PullPage.Thread, _ book: PullBook) -> some View {
        if !excerpt.isEmpty {
            VStack(alignment: .leading, spacing: 0) {
                let digits = excerpt.map { String($0.number ?? 0).count }.max() ?? 1
                ForEach(excerpt) { DiffRow(line: $0, digits: digits) }
            }
            .clipShape(.rect(cornerRadius: 10))
            .accessibilityElement(children: .combine)
        } else if thread.outdated {
            Text("On an earlier version of the file.").font(.subheadline).foregroundStyle(Ink.secondary)
        } else if !looked, !book.older, book.diffFailure == nil {
            // About as tall as what comes, so that the words below stay.
            RoundedRectangle(cornerRadius: 10).fill(Plane.field).frame(height: 60).accessibilityHidden(true)
        }
    }

    private func look(_ thread: PullPage.Thread?, _ book: PullBook) async {
        guard let thread, !thread.outdated, thread.line > 0 else {
            looked = true
            return
        }
        guard let diff = book.diff else { return book.needDiff() }
        let file = try? await diff.file(thread.path)
        guard !Task.isCancelled else { return }
        looked = true
        guard let patch = file?.halves.first?.patch, let at = patch.rows(about: thread.line, old: thread.old)
        else { return }
        excerpt = Array(patch.lines[at])
    }

    private func foot(_ thread: PullPage.Thread, _ page: PullPage, _ book: PullBook) -> some View {
        VStack(spacing: 0) {
            HostLine(host: host)
            if let result = book.result { FootLine(text: Text(verbatim: ChatWords.sentences(result))) }
            FootField(
                Text("Reply"),
                text: Binding(get: { book.replies[thread.id] ?? "" }, set: { book.replies[thread.id] = $0 }),
                focused: $typing, symbol: "arrow.up", name: Text("Reply"), ready: book.free,
                busy: book.acting == .reply(thread.id), fieldID: "pull-reply-field", confirmID: "pull-reply-send"
            ) {
                typing = false
                book.reply(to: thread.id)
            } beside: {
                HStack(spacing: 6) {
                    if !thread.resolved {
                        FootChip(
                            Text(verbatim: host.handsTo(beside: terminal.id)), systemImage: "sparkle",
                            busy: book.acting == .asking
                        ) {
                            book.ask(["thread", thread.id]) { handing = $0 }
                        }
                        .accessibilityIdentifier("pull-hand-thread")
                    }
                    if page.write {
                        if thread.resolved {
                            FootChip(Text("Unresolve"), systemImage: "arrow.uturn.backward", busy: book.acting == .unresolve(thread.id)) {
                                book.unresolve(thread.id)
                            }
                            .accessibilityIdentifier("pull-unresolve")
                        } else {
                            FootChip(
                                Text("Resolve"), systemImage: "checkmark", busy: book.acting == .resolve(thread.id)
                            ) {
                                book.resolve(thread.id)
                            }
                            .accessibilityIdentifier("pull-resolve")
                        }
                    }
                }
                .disabled(!book.free)
            }
        }
        .handsWords($handing, host: host, terminal: terminal) { book.say($0) }
    }
}

/// What stands in the middle of the files and the commits until they are
/// read: that they are being read, or why they could not be.
private struct PullMoreWaiting: View {
    /// What to do about a Moonship there that does not tell them.
    let update: LocalizedStringKey
    let host: Computer
    let book: PullBook

    init(_ update: LocalizedStringKey, host: Computer, book: PullBook) {
        self.update = update
        self.host = host
        self.book = book
    }

    var body: some View {
        if book.older {
            ContentUnavailableView {
                Label(update, systemImage: "arrow.down.circle")
            } actions: {
                UpdateWay(host: host)
            }
        } else if let failure = book.moreFailure ?? book.failure {
            RetryNotice(error: failure) { book.refresh() }
        } else {
            ProgressView()
        }
    }
}

/// The rest of a long list, which GitHub's own page has.
private struct PullElsewhere: View {
    let words: LocalizedStringKey
    let book: PullBook
    /// The part of the request's page there.
    let part: String
    @Environment(\.openURL) private var openURL

    init(_ words: LocalizedStringKey, book: PullBook, at part: String) {
        self.words = words
        self.book = book
        self.part = part
    }

    var body: some View {
        Button {
            if let url = book.page?.page { openURL(url.appending(path: part)) }
        } label: {
            HStack(spacing: 8) {
                Text(words).foregroundStyle(Ink.secondary)
                Spacer(minLength: 8)
                WaySign(name: "arrow.up.right")
            }
            .frame(minHeight: Measure.target).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .listRowInsets(EdgeInsets(top: 0, leading: Measure.margin, bottom: 0, trailing: Measure.margin))
        .accessibilityIdentifier("pull-elsewhere")
    }
}
