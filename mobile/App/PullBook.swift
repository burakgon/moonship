import MoonshipBridge
import SwiftUI

/// What a pull request holds beyond its page: the reader's own review, the
/// files with what was viewed, the commits.
struct PullMore: Equatable {
    struct File: Equatable, Identifiable {
        let path: String
        let added, removed: Int
        /// changed, added, removed, renamed: GitHub's word.
        let change: String
        /// viewed, unviewed, changed.
        var viewed: String
        var id: String { path }
        /// Git's letter for what happened to it.
        var code: Character {
            switch change {
            case "added": "A"
            case "removed", "deleted": "D"
            case "renamed": "R"
            default: "M"
            }
        }
    }
    struct Commit: Equatable, Identifiable {
        let oid, title, author, ci: String
        let at: Double
        var id: String { oid }
    }
    /// The computer lists the first so many files, and the last so many commits.
    static let most = 100
    var files: [File]
    let commits: [Commit]
    /// The comments that wait in the reader's own review.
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

extension PullPage {
    /// What its diff and the numbers of its lines hold for: this request, at
    /// this commit, against this base.
    var tip: String { "\(number) \(head) \(base)" }
}

/// What a pull request changes, as GitHub prints it, cut into its files.
struct PullDiff: Sendable {
    /// The request's `tip` as it was read.
    let tip: String
    private let files: [String: String]

    @concurrent static func read(_ text: String, tip: String) async -> PullDiff { PullDiff(text, tip: tip) }

    init(_ text: String, tip: String) {
        self.tip = tip
        var files = [String: String]()
        var block = [Substring]()
        func close() {
            if let path = Self.path(of: block) { files[path] = block.joined(separator: "\n") + "\n" }
            block = []
        }
        // Cut at each byte of a line's end: "\r\n" is one character, and a
        // file that has it would go on into the next. Lines of a change begin
        // with their sign, so this can only be a file's head.
        for bytes in text.utf8.split(separator: 10, omittingEmptySubsequences: false) {
            let line = Substring(bytes)
            if line.hasPrefix("diff --git ") { close() }
            if !block.isEmpty || line.hasPrefix("diff --git ") { block.append(line) }
        }
        while block.last?.isEmpty == true { block.removeLast() }
        close()
        self.files = files
    }

    func text(of path: String) -> String? { files[path] }

    /// The file's changes, read; nil where it is not among them.
    @concurrent func file(_ path: String) async throws -> FileDiff? {
        guard let text = files[path] else { return nil }
        return FileDiff([(false, try ReviewPatch(text, untracked: false))])
    }

    /// The name a file has after the change; one that was deleted, before.
    /// Git puts a name in quotes where it holds more than plain letters.
    private static func path(of block: [Substring]) -> String? {
        guard let first = block.first else { return nil }
        var before: String?
        func name(_ line: Substring, after word: String) -> String {
            var name = line.dropFirst(word.count)
            // A name with a space in it ends in a tab.
            if name.hasSuffix("\t") { name = name.dropLast() }
            return ReviewSource.unquoted(String(name))
        }
        for line in block.dropFirst() {
            if line.hasPrefix("@@") { break }
            if line.hasPrefix("rename to ") { return name(line, after: "rename to ") }
            if line.hasPrefix("copy to ") { return name(line, after: "copy to ") }
            if line.hasPrefix("--- ") { before = name(line, after: "--- ") }
            if line.hasPrefix("+++ ") {
                let after = name(line, after: "+++ ")
                let path = after == "/dev/null" ? before ?? "" : after
                return path.contains("/") ? String(path.dropFirst(2)) : nil
            }
        }
        // No lines of its own: both halves of the head name the same file.
        let both = first.dropFirst("diff --git ".count)
        if both.hasSuffix("\""), let start = both.range(of: " \"b/") {
            return String(ReviewSource.unquoted(String(both[start.lowerBound...].dropFirst())).dropFirst(2))
        }
        let half = (both.count - 5) / 2
        return half > 0 ? String(both.suffix(half)) : nil
    }
}

/// A comment on a line of a pull request while it is written: the line as it
/// was read, by which it is found again where the branch moved meanwhile.
struct PullLineDraft: Codable, Equatable {
    var anchor: ReviewAnchor
    var text = ""
    var line: Int { anchor.rows.last?.number ?? 0 }
    /// On the side the change took away.
    var old: Bool { anchor.rows.last?.kind == .deletion }
    var written: Bool { !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
}

/// A workspace's pull request as its pages show it together: what GitHub
/// said last, the one thing being done with it, and the words being
/// written. Leaving the pages or losing the connection changes nothing
/// here, so nothing is sent twice and typed words stay.
@MainActor @Observable
final class PullBook {
    /// What is being done.
    enum Act: Equatable {
        /// The computer writes what the agent is to be told.
        case asking
        case merge, ready, draft, close, rerun, request, approve, askChanges, review, comment
        case reply(String), resolve(String), unresolve(String), viewed(String)
        case line(now: Bool)
    }
    /// The field that stands at the foot of the request's page.
    enum Writing { case comment, changes }

    @ObservationIgnored let key: Data
    @ObservationIgnored private weak var host: Computer?

    // MARK: What is there

    private(set) var page: PullPage?
    private(set) var more: PullMore?
    private(set) var diff: PullDiff?
    /// Why the diff could not be read.
    private(set) var diffFailure: String?
    /// GitHub knows no pull request of the branch.
    private(set) var none = false
    /// Why it could not be read last.
    private(set) var failure: String?
    /// The Moonship there is too old to tell files, commits and reviews.
    private(set) var older = false
    /// Why files, commits and reviews could not be read last.
    private(set) var moreFailure: String?
    /// What the computer noted of the request, which it tells without GitHub:
    /// read where the page could not be.
    private var noted: PullNote?
    @ObservationIgnored private var reading: Task<Void, Never>?
    /// The comments from outside the repository it was told a person has read.
    @ObservationIgnored private var told = Set<String>()
    /// Something was done with it since that was asked: it is read once more.
    @ObservationIgnored private var outdated = false
    @ObservationIgnored private var diffing: (tip: String, task: Task<Void, Never>)?
    /// Counts the files marked viewed or not, from here.
    @ObservationIgnored private var marks = 0

    // MARK: What is done

    private(set) var acting: Act?
    /// What the last act came to, until the next.
    private(set) var result: String?
    var issue: String?
    /// Pressed, and not told by the computer yet.
    private(set) var watching: Bool?
    /// News that the computer wrote out for the agent, and that no agent
    /// has yet: the computer counts them as told.
    private var written: News?

    // MARK: What is written

    private(set) var writing: Writing?
    /// Counts up each time the field is to take the keyboard.
    private(set) var focusRequests = 0
    /// The request the words are about: those written for others the
    /// workspace had wait for them.
    private var number: Int?
    /// This device keeps them.
    @ObservationIgnored private let words: WorkWords
    private var talk: PullTalk {
        get { number.flatMap { words.pulls[$0] } ?? PullTalk() }
        set { if let number { words.pulls[number] = newValue == PullTalk() ? nil : newValue } }
    }
    var comment: String {
        get { talk.comment }
        set { talk.comment = newValue }
    }
    /// What a review that asks for changes says.
    var changes: String {
        get { talk.changes }
        set { talk.changes = newValue }
    }
    var replies: [String: String] {
        get { talk.replies }
        set { talk.replies = newValue }
    }
    /// The comment being written on a line of each file.
    var lines: [String: PullLineDraft] {
        get { talk.lines }
        set { talk.lines = newValue }
    }
    /// The login of who is asked to review it.
    var reviewer: String {
        get { talk.reviewer }
        set { talk.reviewer = newValue }
    }

    init(key: Data, host: Computer, words: WorkWords) {
        self.key = key
        self.host = host
        self.words = words
    }

    /// The workspace, or the one repository of several as one of its own.
    var item: ProjectWorkspace? { host?.projects.item(key) }
    /// The name of its repository, where the row has several.
    var name: String? { host?.projects.called(key) }
    /// The request by its number, after that name: "web #12".
    var called: String? { page.map { host?.projects.called($0.number, of: key) ?? "#\($0.number)" } }
    var ready: Bool { host?.canInteract == true }
    /// Whether the agent hears of its news by itself; nil where there is
    /// nothing to choose: nobody watches the pull request of another branch.
    var watches: Bool? { page?.watch.map { watching ?? $0 } }
    /// Something can be pressed: nothing else is being done.
    var free: Bool { ready && acting == nil }

    func thread(_ id: String) -> PullPage.Thread? { page?.threads.first { $0.id == id } }
    func check(_ id: String) -> PullPage.Check? { page?.checks.first { $0.id == id } }

    /// What waits to be handed to the agent: what it was not told, in words,
    /// and how many comments are from outside the repository.
    struct News: Equatable {
        let untold: String
        let outside: Int
    }

    var news: News? {
        guard let page, page.live else { return nil }
        guard page.untold.isEmpty, page.outside == 0 else { return News(untold: page.untold, outside: page.outside) }
        return written
    }

    /// What is known of a request whose page could not be read.
    struct Known: Equatable {
        let number: Int
        var title = ""
        var state: String?
        let page: URL?
    }

    /// As the computer noted it last, else as its notification names it.
    var known: Known? {
        guard let host, let word = item?.id.word else { return nil }
        if let note = noted ?? host.inbox.pulls[word] {
            return Known(number: note.number, title: note.title, state: note.state, page: note.page)
        }
        let told = host.inbox.news?.items.first { $0.newest.kind == .checks && $0.newest.workspace == word }
        guard let page = told?.newest.page, let number = Int(page.lastPathComponent) else { return nil }
        return Known(number: number, page: page)
    }

    /// What stands over the words why its page is not there: what it is
    /// called, with its repository's name where the row has several, and its
    /// own title as far as that is known.
    var heading: String? {
        guard let host, let known else { return nil }
        return [host.projects.called(known.number, of: key), ReviewSource.visible(known.title)]
            .filter { !$0.isEmpty }.joined(separator: " ")
    }

    // MARK: Reading

    /// Asks GitHub anew; one question at a time.
    func refresh() {
        guard let host, host.canInteract, reading == nil else { return }
        reading = Task {
            repeat {
                outdated = false
                await read(on: host)
            } while outdated && host.canInteract
            reading = nil
        }
    }

    /// Reads it after something was done with it: what is being read may be
    /// from before that.
    private func reread() {
        outdated = true
        refresh()
    }

    /// Returns once what was asked last is read.
    func settled() async { await reading?.value }

    private func read(on host: Computer) async {
        guard let item else {
            if page == nil { failure = String(localized: "This tab is in no workspace of a project.") }
            return
        }
        await look(on: host)
        guard let page, failure == nil else { return }
        if !page.threads.isEmpty { needDiff() }
        let asked = marks
        let answer = await host.projectAnswer(["pull-more", item.id.word, String(page.number)])
        // Of the request before: this one is asked for by itself.
        guard number == page.number else { return }
        switch answer {
        case .success(let answer):
            // A file marked meanwhile is not in this answer yet.
            if asked == marks { more = PullMore(answer) } else { outdated = true }
            moreFailure = nil
            older = false
        case .failure(let refusal):
            older = refusal.words == "Unknown Projects command."
            moreFailure = older ? nil : refusal.words
        }
    }

    private func look(on host: Computer) async {
        guard let item else { return }
        var words = ["pull-page", item.id.word]
        if let number = host.projects.ships[key]?.pr?.number { words.append(String(number)) }
        switch await host.projectAnswer(words) {
        case .success(let answer): show(PullPage(answer: answer))
        case .failure(let refusal):
            if page == nil, case .success(let answer) = await host.projectAnswer(["pulls"]) {
                noted = PullNote.list(answer)[item.id.word]
            }
            failure = refusal.words
        }
    }

    /// Shows the request as GitHub tells it now. Where the workspace has
    /// another one by now, what was written stays with the one it is about.
    func show(_ page: PullPage?) {
        if let page, page.number != number {
            if number != nil {
                writing = nil
                result = nil
                written = nil
                more = nil
                moreFailure = nil
                diff = nil
                diffFailure = nil
                diffing = nil
            }
            number = page.number
        }
        self.page = page
        none = page == nil
        failure = nil
        // It was merged on GitHub meanwhile, say. Of one of several that is not
        // read whole its row has what the list was told.
        let projects = host?.projects
        let read = projects?.ships[key]?.pr.map { ($0.number, $0.state.rawValue) }
        let told = projects?.repositories(holding: key)?.looks[key]?.pull.map { ($0.number, $0.state) }
        if let page, let (number, state) = read ?? told, number == page.number, state != page.state { passOn() }
    }

    /// Reads what the request changes, once for each commit its branch is at.
    func needDiff(again: Bool = false) {
        guard let host, host.canInteract, let item, let page else { return }
        if again { diffing = nil }
        guard diff?.tip != page.tip || again, diffing?.tip != page.tip else { return }
        diffFailure = nil
        diffing = (page.tip, Task { await readDiff(of: page, item, on: host) })
    }

    private func readDiff(of page: PullPage, _ item: ProjectWorkspace, on host: Computer) async {
        let answer = await host.projectAnswer(["pull-diff", item.id.word, String(page.number)])
        var read: PullDiff?
        if case .success(let answer) = answer { read = await PullDiff.read(answer["diff"]?.string ?? "", tip: page.tip) }
        // Asked for anew, or of the request before.
        guard diffing?.tip == page.tip else { return }
        diffing = nil
        if let read { diff = read }
        if case .failure(let refusal) = answer { diffFailure = refusal.words }
    }

    /// A file's changes: the request's own, as GitHub gives them; on a
    /// computer that does not ask for those, the branch's there against its base.
    func file(_ path: String, for terminal: Terminal) async throws -> FileDiff? {
        await settled()
        needDiff()
        await diffing?.task.value
        if let diff { return try await diff.file(path) }
        guard let diffFailure, diffFailure == "Unknown Projects command." else {
            if let diffFailure { throw BridgeFailure.remote(diffFailure) }
            throw BridgeFailure.disconnected
        }
        guard let host, let revision = host.projects.ships[key]?.commits?.revision else {
            throw BridgeFailure.remote(
                String(localized: "This branch’s commits are not here yet. Pull it in Changes first."))
        }
        do {
            let changes = host.projects.changes(of: terminal, on: host, in: key)
            return try await FileDiff.read(path, of: revision, in: changes, on: host)
        } catch is FileDiff.Gone { return nil }
    }

    // MARK: One at a time

    /// Has the computer do `words` with the request, and shows it as it is
    /// then. Nothing starts while something else is done.
    @discardableResult private func act(_ act: Act, _ words: [String], then: @escaping () -> Void = {}) -> Task<Bool, Never>? {
        guard acting == nil, let host, host.canInteract, item != nil, page != nil else { return nil }
        acting = act
        result = nil
        return Task {
            defer { acting = nil }
            guard await tell(words, on: host) else { return false }
            then()
            return true
        }
    }

    private func tell(_ words: [String], on host: Computer) async -> Bool {
        guard let item, let page else { return false }
        switch await host.projectAnswer(["pull-do", item.id.word, String(page.number)] + words) {
        case .success(let answer):
            // The answer has only the request: what the watcher said stays
            // until the next look. Another one may be shown by now.
            if number == page.number, let next = PullPage(answer: answer) { self.page = next.keeping(page) }
            if reading != nil { outdated = true }
            return true
        case .failure(let refusal):
            issue =
                refusal.words == "Unknown Projects command."
                ? String(localized: "Update Moonship on that computer to do this here.") : refusal.words
            return false
        }
    }

    /// The branch's row in Changes shows it as it is now, and so does the
    /// list.
    private func passOn() {
        guard let host, let item else { return }
        host.projects.ship(item, on: host, refresh: true)
        host.projects.pullNews += 1
    }

    /// Merges it as it was when that was asked, at the commit `head`: where
    /// the branch moved since, the computer refuses.
    func merge(_ method: String, at head: String) {
        act(.merge, ["merge", method, head]) { [self] in passOn() }
    }
    func markReady() { act(.ready, ["ready"]) { [self] in passOn() } }
    func makeDraft() { act(.draft, ["draft"]) { [self] in passOn() } }
    func close() { act(.close, ["close"]) { [self] in passOn() } }
    func rerun() {
        act(.rerun, ["rerun", "failed"]) { [self] in
            result = String(localized: "The failed checks run again.")
            passOn()
        }
    }
    func requestReview() {
        let (about, written) = (number, reviewer)
        let login = written.trimmingCharacters(in: .whitespaces)
        guard !login.isEmpty else { return }
        act(.request, ["request", login]) { [self] in
            if let about, words.pulls[about]?.reviewer == written { words.pulls[about]?.reviewer = "" }
        }
    }
    func approve() { act(.approve, ["review", "approve", ""]) { [self] in refresh() } }
    /// Sends the comments that wait in the reader's review.
    func sendReview() { act(.review, ["review", "comment", ""]) { [self] in refresh() } }
    func resolve(_ thread: String) { act(.resolve(thread), ["resolve", thread]) }
    func unresolve(_ thread: String) { act(.unresolve(thread), ["unresolve", thread]) }

    func reply(to thread: String) {
        guard let text = replies[thread] else { return }
        let about = number
        act(.reply(thread), ["reply", thread, text]) { [self] in take(text, from: \.[reply: thread], of: about) }
    }

    /// What GitHub has goes from the field it was sent from: that of the
    /// request `number`, though the workspace may have another one by now.
    private func take(_ sent: String, from field: WritableKeyPath<PullTalk, String>, of number: Int?) {
        guard let number, var talk = words.pulls[number] else { return }
        talk[keyPath: field] = Self.left(in: talk[keyPath: field], after: sent)
        words.pulls[number] = talk == PullTalk() ? nil : talk
    }

    /// What stays in a field once `sent` went from it: what was written on
    /// since, never the part GitHub already has. Words that were written
    /// anew meanwhile stay whole.
    static func left(in written: String, after sent: String) -> String {
        let sent = sent.trimmingCharacters(in: .whitespacesAndNewlines)
        let words = written.drop(while: \.isWhitespace)
        guard words.hasPrefix(sent) else { return written }
        return String(words.dropFirst(sent.count).drop(while: \.isWhitespace))
    }

    /// Marks a file viewed, or no longer. It shows at once, and goes back
    /// where GitHub did not take it.
    func view(_ path: String, _ on: Bool) {
        let was = more?.files.first { $0.path == path }?.viewed
        let now = on ? "viewed" : "unviewed"
        guard let task = act(.viewed(path), ["viewed", path, on ? "on" : "off"], then: { [self] in marks += 1 }) else { return }
        marks += 1
        mark(path, now)
        Task { mark(path, await task.value ? now : was) }
    }

    private func mark(_ path: String, _ viewed: String?) {
        guard let viewed, let index = more?.files.firstIndex(where: { $0.path == path }) else { return }
        more?.files[index].viewed = viewed
    }

    /// Has the agent hear of each change without a press, or no longer.
    func watch(_ on: Bool) {
        guard let host, host.canInteract, let item, watching == nil else { return }
        watching = on
        Task {
            if case .failure(let refusal) = await host.projectAnswer(["pull-watch", item.id.word, on ? "on" : "off"]) {
                issue = refusal.words
            }
            await reading?.value
            await look(on: host)
            watching = nil
        }
    }

    /// A person saw these comments from outside the repository: the
    /// computer counts the others.
    func shown(_ comments: [PullPage.Comment]) {
        let ids = comments.filter { $0.outside && !told.contains($0.id) }.map(\.id).prefix(300)
        guard !ids.isEmpty, (page?.outside ?? 0) > 0, let host, host.canInteract, let item else { return }
        told.formUnion(ids)
        Task {
            guard case .success = await host.projectAnswer(["pull-shown", item.id.word] + ids) else {
                return told.subtract(ids)
            }
            reread()
        }
    }

    /// What the computer writes for the agent about `what`: the failed
    /// checks, a conflict, a thread, everything that waits. The news stay on
    /// the page until the agent has them, to be handed over again.
    func ask(_ what: [String], give: @escaping (HandedWords) -> Void) {
        guard acting == nil, let host, host.canInteract, let item, let page else { return }
        let news = what == ["news"] ? news : nil
        acting = .asking
        result = nil
        Task {
            defer { acting = nil }
            switch await host.projectAnswer(["pull-ask", item.id.word, String(page.number)] + what) {
            case .success(let answer):
                if let text = answer["text"]?.string?.nilIfEmpty {
                    if let news { written = news }
                    give(HandedWords(text) { [self] in if news != nil { written = nil } })
                } else {
                    written = nil
                    result = String(localized: "Handed to the agent.")
                }
                reread()
            case .failure(let refusal):
                // Nothing of it waits any more.
                if news != nil { written = nil }
                issue = refusal.words
            }
        }
    }

    // MARK: Words for the whole

    func write(_ what: Writing) {
        writing = what
        focusRequests += 1
    }

    func stopWriting() { writing = nil }

    /// Sends what is in the field, which goes once nothing is left in it.
    func send() {
        let about = number
        switch writing {
        case .comment:
            let text = comment
            act(.comment, ["comment", text]) { [self] in
                take(text, from: \.comment, of: about)
                if comment.isEmpty { writing = nil }
                result = String(localized: "Commented.")
            }
        case .changes:
            let text = changes
            act(.askChanges, ["review", "request-changes", text]) { [self] in
                take(text, from: \.changes, of: about)
                if changes.isEmpty { writing = nil }
                refresh()
            }
        case nil: break
        }
    }

    /// Says something of the page's own where an act would say it.
    func say(_ words: String) { result = words }

    // MARK: Words on a line

    /// The comment being written on a line of `path` goes with its line to the
    /// diff that is shown now. One whose line is gone stays as it was.
    func follow(_ path: String, in file: FileDiff?) {
        guard let draft = lines[path], let patch = file?.halves.first?.patch, let place = patch.place(of: draft.anchor)
        else { return }
        lines[path]?.anchor = patch.anchor(place)
    }

    /// Sends the comment written on a line of `path`: now, or into the
    /// reader's review. The computer puts it on the branch as it is by then,
    /// so the line is always looked for first in the diff of that.
    func comment(on path: String, now: Bool) {
        guard acting == nil, let host, host.canInteract, item != nil, let draft = lines[path], draft.written else { return }
        let about = number
        acting = .line(now: now)
        result = nil
        Task {
            defer { acting = nil }
            await reading?.value
            await look(on: host)
            guard let page, failure == nil else {
                let none =
                    name == nil
                    ? String(localized: "This workspace has no open pull request.")
                    : String(localized: "This branch has no open pull request.")
                issue = failure ?? none
                failure = nil
                return
            }
            guard page.number == about else {
                issue = String(localized: "The workspace’s pull request is #\(String(page.number)) now. What you wrote stays with the one before.")
                return
            }
            var line = draft
            if diff != nil {
                needDiff()
                await diffing?.task.value
                guard let fresh = diff, fresh.tip == page.tip else {
                    issue = diffFailure ?? BridgeFailure.disconnected.localizedDescription
                    return
                }
                guard let patch = try? await fresh.file(path)?.halves.first?.patch, let place = patch.place(of: draft.anchor)
                else {
                    issue = String(
                        localized: "The branch changed, and that line is no longer in its diff. Press the line you mean now.")
                    return
                }
                line.anchor = patch.anchor(place)
                lines[path]?.anchor = line.anchor
            }
            guard await tell(["line", path, String(line.line), line.old ? "left" : "right", now ? "now" : "add", line.text], on: host)
            else { return }
            if let about, let written = words.pulls[about]?.lines[path] {
                let left = Self.left(in: written.text, after: draft.text)
                words.pulls[about]?.lines[path] = left.isEmpty ? nil : PullLineDraft(anchor: written.anchor, text: left)
            }
            result = now ? String(localized: "Commented.") : String(localized: "Added to your review.")
            refresh()
        }
    }
}

/// What comes next for a pull request, by where it stands, in the order the
/// window has it: the page's one main action, and why it cannot be taken.
enum PullSteps {
    enum Main: Hashable { case ready, conflicts, checks, review, merge }

    /// The main action, and whether it can be taken now; nil where nothing
    /// of the request waits for this person.
    static func main(_ page: PullPage) -> (step: Main, ready: Bool)? {
        // In the queue, or on its way by itself: it waits for GitHub.
        guard page.live, page.queue == 0, page.auto.isEmpty else { return nil }
        if page.state == "draft", page.write { return (.ready, true) }
        if page.mergeable == "no" { return (.conflicts, true) }
        if !page.failing.isEmpty { return (.checks, true) }
        if page.review == "changes" { return (.review, true) }
        guard page.write, page.state == "open" else { return nil }
        let held = page.checksState == "running" || page.queues || page.refusesMerge
        return (.merge, !held && !page.methods.isEmpty)
    }

    /// What is to be known of merging it now: why it cannot be, or what a
    /// merge goes past; nil where the main action does something about it.
    static func why(_ page: PullPage) -> String? {
        guard page.live, page.queue == 0, page.auto.isEmpty, page.mergeable != "no", page.failing.isEmpty,
            page.review != "changes"
        else { return nil }
        if !page.write { return String(localized: "Only someone who can write to the repository merges it.") }
        guard page.state == "open" else { return nil }
        if page.queues { return String(localized: "\(page.base) takes merges from the merge queue only. Add it there on GitHub.") }
        if page.checksState == "running" { return String(localized: "Checks run. Merge is possible once they pass.") }
        return page.blocked.nilIfEmpty
    }

    static func title(_ step: Main, _ page: PullPage) -> String {
        switch step {
        case .ready: String(localized: "Mark Ready for Review")
        case .conflicts: String(localized: "Ask an Agent to Resolve the Conflicts")
        case .checks:
            page.failing.count == 1
                ? String(localized: "Ask an Agent to Fix the Check") : String(localized: "Ask an Agent to Fix the Checks")
        case .review: String(localized: "Ask an Agent to Answer the Review")
        case .merge: String(localized: "Merge…")
        }
    }

    /// The checks, those that need someone first.
    static func ranked(_ checks: [PullPage.Check]) -> [PullPage.Check] {
        func rank(_ check: PullPage.Check) -> Int {
            switch check.state {
            case "failing": 0
            case "approval": 1
            case "running", "waiting": 2
            case "passing": 3
            default: 4
            }
        }
        return checks.enumerated().sorted { (rank($0.element), $0.offset) < (rank($1.element), $1.offset) }.map(\.element)
    }
}
