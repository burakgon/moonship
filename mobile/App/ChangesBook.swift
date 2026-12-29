import MoonshipBridge
import SwiftUI

/// One changed file, once, however Git splits it between index and folder.
struct ChangedFile: Identifiable, Equatable {
    let path: String
    /// Its name before, where it was renamed.
    var from = ""
    let code: Character
    var staged = false
    var unstaged = true
    var added: Int?
    var removed: Int?
    var id: String { path }
    /// Git waits for a person to settle it: it goes into no commit yet.
    var unmerged: Bool { code == "U" }
    /// It with the name it had: Git counts a renamed file as both.
    var names: [String] { from.isEmpty ? [path] : [path, from] }
}

extension ChangedFile {
    init(_ file: ShipStatus.File) {
        let code = file.status.first ?? "M"
        self.init(
            path: file.path, from: file.from, code: code == "?" ? "A" : code, staged: file.staged,
            unstaged: file.unstaged, added: file.added, removed: file.added.map { _ in file.removed ?? 0 })
    }

    /// From Git's own list, its rows for one path joined.
    init(_ rows: [Change], lines: (Int, Int)?) {
        let first = rows[0]
        let pair = Array(first.status)
        let tree = pair.last ?? " "
        self.init(
            path: first.path, from: first.from ?? "",
            code: first.untracked ? "A" : tree != " " ? tree : pair.first ?? "M",
            staged: rows.contains(where: \.staged), unstaged: rows.contains { $0.modified || $0.untracked },
            added: lines?.0, removed: lines?.1)
    }
}

/// A commit's message, or an amended one's, while it is written.
struct CommitWords: Codable, Equatable {
    var text: String
    /// What the computer proposed, or the last commit's own message.
    let proposed: String
    /// Someone wrote in it: it is kept until it is used.
    var written: Bool { text != proposed && !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
    /// What the field opens with: words proposed are chosen whole, and
    /// typing takes their place; one's own go on at their end.
    var selection: TextSelection { TextSelection(range: (written ? text.endIndex : text.startIndex)..<text.endIndex) }
}

/// The last commit to amend, as the computer told it.
struct AmendDraft: Equatable {
    let message: String
    /// The remote branch that has it already.
    let on: String
}

/// A pull request before it is opened. What was typed stays in it while the
/// form is away, and goes on with the branch as it is by then.
struct PullDraft: Equatable {
    let preview: PullRequestPreview
    var title, text: String
    var draft: Bool

    /// `words` as they were written over an earlier look at the branch; what
    /// nobody changed is proposed anew.
    init(_ preview: PullRequestPreview, _ words: RequestWords? = nil) {
        self.preview = preview
        title = words?.title ?? preview.title
        text = words?.text ?? preview.body
        draft = words?.draft ?? preview.draft
    }

    /// What of it is not as the computer proposed it.
    var words: RequestWords? {
        let words = RequestWords(
            title: title == preview.title ? nil : title, text: text == preview.body ? nil : text,
            draft: draft == preview.draft ? nil : draft)
        return words == RequestWords() ? nil : words
    }
}

/// What is asked before a step is taken, and the step a yes takes.
struct ChangesQuestion: Identifiable {
    let id = UUID()
    let title, message, button: String
    var destructive = false
    let yes: @MainActor () -> Void
}

/// A commit that a hook of the repository refused: what the hook printed,
/// and what was to be committed, for the agent that is to fix it.
struct HookRefusal: Equatable {
    let output: String
    /// The message of the commit it refused; none where Git made its own.
    var message = ""
    var files = [String]()
    /// The last commit was to be amended.
    var amends = false

    /// The computer says it with these words, and keeps what the hook said.
    static func said(_ words: String) -> Bool { words.hasPrefix("A hook of this repository refused the commit.") }

    /// The message handed to the workspace's agent, in the window's words.
    func words(on branch: String) -> String {
        var said = output
        while said.last?.isWhitespace == true { said.removeLast() }
        // Its end says what went wrong.
        if said.utf8.count > 12 << 10 {
            said = "…\n" + String(decoding: Array(said.utf8.suffix(12 << 10)).drop { $0 & 0xC0 == 0x80 }, as: UTF8.self)
        }
        var words = "A hook of this repository refused the commit on \(branch). This is what it said:\n\n```\n\(said)\n```\n\n"
        words += "Fix what it asks for, without turning the hook off"
        let message = message.trimmingCharacters(in: .whitespacesAndNewlines)
        if message.isEmpty { return words + ", then commit again.\n" }
        words += amends ? ", then amend the last commit again with this message:" : ", then make the commit again with this message:"
        words += "\n\n\(message)\n"
        if !files.isEmpty {
            words += "\nIt is to hold these files:\n" + files.prefix(40).map { "- \($0)\n" }.joined()
            if files.count > 40 { words += "- and \(files.count - 40) more\n" }
        }
        return words
    }
}

/// What is being done with one workspace's changes: the step at work, what
/// it said, what is asked, the files the next commit takes and its message.
/// The pages only show it. Leaving them, folding the device or losing the
/// connection changes nothing here, so a step at work is not started twice
/// and typed words stay.
@MainActor @Observable
final class ChangesBook {
    /// What the computer does now, as the main action says it meanwhile.
    enum Step: Equatable {
        /// Something is read before the main action goes on: it keeps its words.
        case preparing
        /// Files in conflict are being settled, which their own rows show.
        case settling
        case committing, amending, pushing, opening, pulling, updating, rebasing, continuing, aborting
        case discarding, bringingBack, switching
        case fetching(String)

        var words: String? {
            switch self {
            case .preparing, .settling: nil
            case .committing: String(localized: "Committing…")
            case .amending: String(localized: "Amending…")
            case .pushing: String(localized: "Pushing…")
            case .opening: String(localized: "Opening the Pull Request…")
            case .pulling: String(localized: "Pulling…")
            case .updating: String(localized: "Updating…")
            case .rebasing: String(localized: "Rebasing…")
            case .continuing: String(localized: "Continuing…")
            case .aborting: String(localized: "Aborting…")
            case .discarding: String(localized: "Discarding…")
            case .bringingBack: String(localized: "Bringing Back…")
            case .switching: String(localized: "Switching…")
            case .fetching(let remote): String(localized: "Fetching from \(remote)…")
            }
        }
    }

    /// What of a changed file goes into the next commit.
    enum Tick { case on, part, off }

    /// The message field stands at the foot, for a commit or to amend one.
    enum Writing { case commit, amend }

    @ObservationIgnored private(set) var key: Data
    @ObservationIgnored private weak var host: Computer?
    @ObservationIgnored private weak var terminal: Terminal?
    /// The computer's name as the window says it.
    @ObservationIgnored private var computer = ""

    // MARK: What is there

    /// The computer's last answer, kept while it cannot be reached.
    var last: ShipStatus?
    private(set) var repo: Repository?
    private(set) var failure: String?
    /// The lines of each file counted here, for a computer that sends none.
    private(set) var counts = [String: (Int, Int)]()
    /// The branch's commits read here, for a computer that sends none.
    private(set) var history: [ReviewRevision] = []
    /// Those read past the first page with Show More, of one branch tip.
    private(set) var older: [ShipStatus.Commits.Commit] = []
    private(set) var olderMore = true
    private(set) var readingOlder = false
    @ObservationIgnored private var olderOf = ""
    @ObservationIgnored private var reading: Task<Void, Never>?

    // MARK: What is done

    private(set) var step: Step?
    /// The step at work, to wait for its end.
    @ObservationIgnored private var working: Task<Void, Never>?
    /// A commit went, and nobody was told yet.
    @ObservationIgnored private var committed = false
    /// The step is this one's part of one for several repositories, which
    /// tells what kept it.
    @ObservationIgnored private var partly = false
    @ObservationIgnored private var kept: String?
    /// What the step is for went out to the computer. `unknown`: and its
    /// answer never came.
    @ObservationIgnored private var asked = false
    @ObservationIgnored private var unknown = false
    /// The message of the commit that is being made.
    @ObservationIgnored private var making = ""
    /// The step has been at work for some seconds: Git may merge, rebase or
    /// run hooks there for minutes.
    private(set) var slow = false
    /// What the last step said, until the next.
    private(set) var result: String?
    /// What a discard kept in Git's stash, for Undo beside what it said.
    private(set) var stash: String?
    /// The files in conflict that are being settled, and how, in the order
    /// they were pressed.
    private(set) var settling = [(path: String, how: String)]()
    var issue: String?
    /// What a hook said that refused the last step, and whether that is
    /// being told. It stays to be read until a commit is made.
    private(set) var refusal: HookRefusal?
    var refused = false
    var question: ChangesQuestion?
    /// The pull request being written, and whether its form is open.
    var proposal: PullDraft? {
        didSet { if let proposal { words.requests[proposal.preview.branch] = proposal.words } }
    }
    var proposing = false

    /// What is written here and not sent yet, kept on this device.
    private(set) var words = WorkWords()
    /// The notes written on the changes, to send to the agent. Those on the
    /// repositories of one row go to it together.
    var notes: ReviewBook { shared ?? words.notes }
    private var shared: ReviewBook?

    // MARK: The next commit

    private(set) var writing: Writing?
    /// Counts up each time the message field is to take the keyboard.
    private(set) var focusRequests = 0
    var message: CommitWords {
        get { words.message }
        set { words.message = newValue }
    }
    var amended: CommitWords {
        get { words.amended }
        set { words.amended = newValue }
    }
    private(set) var amending: AmendDraft?
    /// The commit that is amended: the last one as the field was opened.
    @ObservationIgnored private var amendOf: String?
    /// The commit runs the repository's hooks, or is signed there.
    private(set) var hooks = false
    private(set) var signed = false
    /// Files put in or taken out here that the computer has not told yet.
    private var wanted = [String: Bool]()
    /// Every file was taken out: none is put in by itself.
    private var none = false
    /// The computer stages files; on one with an older Moonship, what is
    /// ticked is only named when it is committed.
    @ObservationIgnored private var stages = true
    @ObservationIgnored private var staging: Task<Void, Never>?
    @ObservationIgnored private var stagings = 0

    init(key: Data, host: Computer) {
        self.key = key
        self.host = host
    }

    /// The computer has named the workspace that its folder stood for. One
    /// of several repositories shares the `notes` of its row.
    func moves(to key: Data, with words: WorkWords, notes: ReviewBook? = nil) {
        self.key = key
        (notes ?? words.notes).take(self.notes)
        self.words = words
        shared = notes
    }

    /// The workspace, or the one repository of several as one of its own.
    var item: ProjectWorkspace? { host?.projects.item(key) }
    /// The notes an agent gets with the next message, of what is there now.
    var toSend: [ReviewComment] { notes.notes.there(in: host?.projects.row(holding: key)?.workspace) }
    /// It is one of the repositories a row names: the computer reads it by its
    /// id, whatever Terminal is in front and wherever that stands.
    var isRepository: Bool { host?.projects.repository(key) != nil }
    /// The others of its row with it, where there are several.
    private var several: Repositories? { host?.projects.repositories(holding: key) }
    /// Its name, where its row has several repositories.
    var name: String? { host?.projects.called(key) }
    /// The same as a button says it.
    var short: String? { host?.projects.short(key) }
    /// What a page that is about it names it by: nothing where it is alone.
    var among: Data? { name == nil ? nil : key }
    /// Something is asked or told over the page, and waits for a person.
    var asks: Bool { question != nil || issue != nil || refused || proposing }
    /// Words with its name, where there are several: "Discard 3 files in web?".
    func named(_ words: String) -> String { name.map { RepositoryWords.step(words, in: $0) } ?? words }
    /// Words for an agent, which may have begun in another of them, or above
    /// the only one.
    func about(_ words: String) -> String {
        host?.projects.repository(key).map { RepositoryWords.about($0, words) } ?? words
    }
    var ship: ShipStatus? { host?.projects.ships[key] ?? last }
    var ready: Bool { host?.canInteract == true }
    /// GitHub is being asked what it knows of the branch.
    var asksGitHub: Bool { host?.projects.asksGitHub(key) == true }

    // MARK: Files

    /// The files as the computer counts them, where it does; else from Git's
    /// list, each counted from its patch.
    var files: [ChangedFile] {
        if let changes = ship?.changes { return changes.map { ChangedFile($0) } }
        var order = [String]()
        var rows = [String: [Change]]()
        for change in repo?.changes ?? [] {
            if rows[change.path] == nil { order.append(change.path) }
            rows[change.path, default: []].append(change)
        }
        return order.compactMap { path in rows[path].map { ChangedFile($0, lines: counts[path]) } }
    }

    /// The files with what of each the next commit takes. Where nothing is
    /// staged it takes all of them, as the computer proposes it, until a
    /// person takes one out. An amend takes only what is staged.
    struct Choice {
        var files = [(file: ChangedFile, tick: Tick)]()
        /// Nothing is staged, and so every file goes in.
        var all = false
        var taken: [ChangedFile] { files.filter { $0.tick != .off }.map(\.file) }
        var whole: Bool { files.allSatisfy { $0.tick == .on || $0.file.unmerged } }
    }

    var choice: Choice {
        let files = files
        let own = files.map { ($0, stands($0)) }
        guard !none, writing != .amend, own.allSatisfy({ $0.1 == .off }) else { return Choice(files: own) }
        return Choice(files: files.map { ($0, $0.unmerged ? .off : .on) }, all: true)
    }

    /// Staged now, or on its way there.
    private func stands(_ file: ChangedFile) -> Tick {
        guard !file.unmerged else { return .off }
        if let wanted = wanted[file.path] { return wanted ? .on : .off }
        return !file.staged ? .off : file.unstaged ? .part : .on
    }

    /// The marks can be pressed. An amend takes what is staged, which an
    /// older Moonship there changes only at the computer.
    var marks: Bool { ready && (step == nil || step == .preparing) && (stages || writing != .amend) }

    /// Puts a file into the next commit whole, or takes it out.
    func press(_ file: ChangedFile) {
        guard marks, !file.unmerged else { return }
        let choice = choice
        guard let tick = choice.files.first(where: { $0.file.path == file.path })?.tick else { return }
        if tick != .on {
            none = false
            wanted[file.path] = true
            stage([["stage", "--", file.path]])
        } else if choice.all {
            // Every file went in by itself: the others stay in by name.
            let others = choice.taken.map(\.path).filter { $0 != file.path }
            for path in others { wanted[path] = true }
            wanted[file.path] = false
            none = others.isEmpty
            guard !others.isEmpty else { return }
            stage(others.count <= 200 ? [["stage", "--"] + others] : [["stage-all"], ["unstage", "--", file.path]])
        } else {
            wanted[file.path] = false
            none = files.allSatisfy { stands($0) == .off }
            stage([["unstage", "--", file.path]])
        }
    }

    /// Puts every file in, or takes every one out.
    func pressAll(_ on: Bool) {
        guard ready, step == nil else { return }
        let choice = choice
        none = !on
        guard on || !choice.all else { return }
        for file in choice.files.map(\.file) where !file.unmerged { wanted[file.path] = on }
        stage([[on ? "stage-all" : "unstage-all"]])
    }

    /// Tells the computer what was put in or taken out, one after another.
    private func stage(_ steps: [[String]]) {
        guard stages, let item, let host else { return }
        stagings += 1
        let before = staging
        staging = Task {
            await before?.value
            for step in steps {
                let answer = await host.projectAnswer([step[0], item.id.word] + step.dropFirst())
                guard case .failure(let refusal) = answer else { continue }
                if refusal.words == "Unknown Projects command." {
                    // An older Moonship there: the commit names the files.
                    stages = false
                    if writing == .amend {
                        wanted = [:]
                        issue = PullIssue.older
                    }
                } else {
                    wanted = [:]
                    none = false
                    issue = refusal.words
                }
                break
            }
            stagings -= 1
            guard stagings == 0, stages else { return }
            host.projects.ship(item, on: host)
            await host.projects.looked(key)
            // Pressed meanwhile: the next look tells it.
            if stagings == 0 { wanted = [:] }
        }
    }

    // MARK: Commits

    /// The branch's own commits, newest first, those its remote lacks apart.
    struct Commits {
        fileprivate(set) var unpushed = [Row]()
        fileprivate(set) var pushed = [Row]()
        fileprivate(set) var more = false
        struct Row: Identifiable {
            let revision: ReviewRevision
            let time: Int
            var id: Data { revision.id }
        }
        var isEmpty: Bool { unpushed.isEmpty && pushed.isEmpty }
    }

    /// The commits as the computer lists them: the branch's own. The base
    /// has none: of its newest, those its remote lacks, or with no remote
    /// all of them, since nothing else has them.
    private var listed: (list: [ShipStatus.Commits.Commit], more: Bool) {
        guard let ship else { return ([], false) }
        if let own = ship.commits, !own.list.isEmpty { return (own.list, own.more) }
        if ship.remoteless, ship.since == nil { return (ship.recent, ship.recent.count >= 20) }
        // Of one that does not say which: as many as the remote lacks.
        return (ship.recent.enumerated().filter { !($1.pushed ?? ($0 >= ship.ahead)) }.map(\.element), false)
    }

    var commits: Commits {
        guard let ship else { return Commits() }
        var commits = Commits()
        let listed = listed
        guard !listed.list.isEmpty else {
            // A computer of before lists none.
            let rows = history.map { Commits.Row(revision: $0, time: 0) }
            commits.unpushed = Array(rows.prefix(ship.ahead))
            commits.pushed = Array(rows.dropFirst(ship.ahead))
            return commits
        }
        var seen = Set<Data>()
        for (at, commit) in (listed.list + older).enumerated() {
            guard let row = Self.row(commit), seen.insert(row.id).inserted else { continue }
            if ship.remoteless || commit.pushed ?? (at >= ship.ahead) {
                commits.pushed.append(row)
            } else {
                commits.unpushed.append(row)
            }
        }
        commits.more = listed.more && olderMore
        return commits
    }

    private static func row(_ commit: ShipStatus.Commits.Commit) -> Commits.Row? {
        commit.revision.map { Commits.Row(revision: $0, time: commit.time) }
    }

    /// The next 30 of the branch's commits.
    func showMore() {
        guard !readingOlder, ready, let item, let host else { return }
        let tip = ship?.head
        var words = ["log", item.id.word, String(listed.list.count + older.count), "30"]
        if let base = ship?.since { words.append(base) }
        readingOlder = true
        Task {
            let answer = await host.projectAnswer(words)
            readingOlder = false
            // Of another tip by now: they no longer follow on.
            guard ship?.head == tip else { return }
            switch answer {
            case .success(let answer):
                older += (answer["commits"]?.array ?? []).prefix(200).compactMap(ShipStatus.Commits.Commit.init)
                olderMore = answer["more"]?.bool ?? false
            case .failure(let refusal):
                // Another try can go well; an older Moonship there never tells them.
                olderMore = refusal.words != "Unknown Projects command."
                issue = olderMore ? refusal.words : PullIssue.older
            }
        }
    }

    // MARK: The commit

    /// Opens the message field with the message the computer proposes, or
    /// with the words left in it.
    func write() {
        run(.preparing) { [self] item, host in
            await staging?.value
            guard let bridge = host.bridge else { throw BridgeFailure.disconnected }
            let preview = try await bridge.previewCommit(item.id)
            if !message.written {
                message = CommitWords(text: preview.message ?? "", proposed: preview.message ?? "")
            }
            hooks = preview.hooks
            signed = preview.signed
            begin(.commit)
        }
    }

    /// The field takes the main action's place, and the keyboard. That of one
    /// message to several is put away for it, but not by one that comes late,
    /// when another is chosen: somebody writes in it.
    func begin(_ what: Writing) {
        if let several, several.chosen != key, several.field != nil { return }
        several?.stopWriting()
        writing = what
        focusRequests += 1
    }

    /// The field at the page's foot: none while Git waits or its folder is
    /// gone, and none for a commit once there is no file left to commit.
    var field: Writing? {
        guard let writing, ship?.paused == nil else { return nil }
        guard writing == .amend ? ship?.git != false : !files.isEmpty else { return nil }
        return writing
    }

    /// Opens the field with the last commit's message.
    func writeAmend() {
        run(.preparing) { [self] item, host in
            await staging?.value
            await look(item, on: host)
            amendOf = ship?.head
            guard let last = await lastCommit(item, on: host) else { return }
            // Words left for another commit are not this one's.
            if !amended.written || amended.proposed != last.draft.message {
                amended = CommitWords(text: last.draft.message, proposed: last.draft.message)
            }
            amending = last.draft
            begin(.amend)
        }
    }

    /// The workspace as it is now, once the computer has told it.
    private func look(_ item: ProjectWorkspace, on host: Computer) async {
        host.projects.ship(item, on: host)
        await host.projects.looked(key)
    }

    /// Puts an amend away once another commit is the last: neither the
    /// words in its field nor what is staged are that one's.
    private func endsAmend() -> Bool {
        guard writing == .amend, let ship, ship.head != amendOf else { return false }
        writing = nil
        amending = nil
        // Of one whose folder is gone its name says so.
        if result == nil, ship.git {
            result = String(localized: "The last commit is another one now: the amend was closed.")
        }
        return true
    }

    /// The last commit as the computer tells it now, with the key that
    /// amends it as it is and what is staged for it.
    private func lastCommit(_ item: ProjectWorkspace, on host: Computer) async
        -> (key: String, draft: AmendDraft, staged: [String])?
    {
        let answer = await host.projectAnswer(["amend", item.id.word])
        guard case .success(let preview) = answer, let key = preview["key"]?.string else {
            if case .failure(let refusal) = answer { issue = refusal.words }
            return nil
        }
        return (
            key, AmendDraft(message: preview["message"]?.string ?? "", on: preview["on"]?.string ?? ""),
            preview["paths"]?.strings ?? []
        )
    }

    /// Puts the field away; what was written in it stays for the next time,
    /// and what was said over it goes with it.
    func stopWriting() {
        writing = nil
        several?.forgetSaid()
    }

    /// Commits the files that are ticked, as they are ticked.
    func commit() {
        let choice = choice
        let text = message.text
        guard !choice.taken.isEmpty, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return }
        run(.committing) { [self] item, host in
            if try await commit(choice, item, host, words: { _ in text }) { sent(text) }
        }
    }

    /// Its part of a commit in several repositories: the files as they were
    /// ticked, with the `common` message that is in sight. Where that was
    /// left empty it gets one of its own: what was written for it alone, else
    /// what the computer proposes. Its own field keeps its words until they
    /// went. One that could not be read, or where Git waits by now, is not
    /// passed over.
    func commit(_ choice: Choice, among common: String) async -> Ended {
        await ended()
        if let why = host?.projects.troubles[key] { return .refused(why) }
        guard let ship, let item else { return .refused(Self.away.words) }
        if let waits = RepositoryWords.waiting(RepositoryLook(ship, of: item.id)), waits.held {
            return .waits(waits)
        }
        guard !choice.taken.isEmpty else { return .nothing }
        return await part(.committing) { [self] item, host in
            let words = message.text
            let own =
                message.written
                && (common.isEmpty || words.trimmingCharacters(in: .whitespacesAndNewlines) == common)
            let went = try await commit(
                choice, item, host, words: { common.nilIfEmpty ?? (own ? words : $0.message ?? "") })
            if went, own { sent(words) }
        }
    }

    /// The message went with a commit: what was written on meanwhile, as in
    /// another window, stays.
    private func sent(_ words: String) {
        if message.text == words { message = CommitWords(text: "", proposed: "") }
    }

    /// What the computer has staged by now is compared first: a file staged
    /// there meanwhile is not taken unseen. Whether it went.
    private func commit(
        _ choice: Choice, _ item: ProjectWorkspace, _ host: Computer, words: (CommitPreview) -> String
    ) async throws -> Bool {
        await staging?.value
        guard let bridge = host.bridge else { throw BridgeFailure.disconnected }
        let preview = try await bridge.previewCommit(item.id)
        defer { refresh() }
        let text = words(preview)
        making = text
        let paths: [String]?
        switch Self.names(choice, in: preview) {
        case .staged: paths = nil
        case .files(let files): paths = files
        case .moved:
            kept = String(localized: "The staged files changed. Look at them, then commit.")
            if !partly { result = kept }
            return false
        }
        asked = true
        result = try await bridge.commit(item.id, preview, message: text, paths: paths).message
        writing = nil
        none = false
        refusal = nil
        committed = true
        return true
    }

    /// What a commit names for the files that are ticked.
    enum Names: Equatable {
        /// Nothing: exactly those are staged, and a file staged in part keeps its parts.
        case staged
        case files([String])
        /// The index holds something else by now, and naming the files
        /// would take more of them than was shown.
        case moved
    }

    static func names(_ choice: Choice, in preview: CommitPreview) -> Names {
        if !preview.paths.isEmpty, shows(choice, preview.paths) { return .staged }
        // A computer of before the choice of files commits what is staged.
        guard preview.choosable else { return .moved }
        let names = Set(choice.taken.flatMap(\.names))
        let named = preview.all.filter(names.contains)
        return named.isEmpty || choice.files.contains { $0.tick == .part } ? .moved : .files(named)
    }

    /// The marks show exactly what is staged; a renamed file is both its names.
    static func shows(_ choice: Choice, _ staged: [String]) -> Bool {
        let staged = Set(staged)
        return staged.isSubset(of: Set(choice.taken.flatMap(\.names)))
            && choice.taken.allSatisfy { staged.contains($0.path) }
    }

    /// Amends the last commit with the words in the field and with what is
    /// staged, as the marks show it. The computer is asked first what it has
    /// by now: neither another commit nor a file staged there meanwhile is
    /// taken unseen.
    func amend() {
        let choice = choice
        let text = amended.text
        guard let draft = amending, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return }
        run(.amending) { [self] item, host in
            await staging?.value
            guard let last = await lastCommit(item, on: host) else { return }
            await look(item, on: host)
            guard !endsAmend() else { return }
            guard last.draft == draft, !stages || Self.shows(choice, last.staged) else {
                amending = last.draft
                result = String(localized: "The last commit or the staged files changed. Look at them, then amend.")
                refresh()
                return
            }
            guard await finish(["amend", item.id.word, last.key, text], on: host) == .done else { return }
            if amended.text == text { amended = CommitWords(text: "", proposed: "") }
            amending = nil
            writing = nil
            refusal = nil
            committed = true
        }
    }

    /// Says why a step was refused. Where a hook did it, with what it said.
    private func fail(_ words: String, on host: Computer) async {
        kept = words
        guard HookRefusal.said(words), let item,
            case .success(let answer) = await host.projectAnswer(["refused", item.id.word]),
            let output = answer["output"]?.string?.nilIfEmpty
        else {
            // The step for several says it, with this one's name.
            guard !partly else { return }
            // What there is to look at says first what it is about.
            let bare = step == .pushing && words.hasPrefix("Check ")
            issue = bare ? String(localized: "The push did not go.") + " " + words : words
            return
        }
        switch step {
        case .committing:
            refusal = HookRefusal(output: output, message: making, files: choice.taken.map(\.path))
        case .amending: refusal = HookRefusal(output: output, message: amended.text, amends: true)
        default: refusal = HookRefusal(output: output)
        }
        refused = true
    }

    // MARK: Push and pull request

    /// What is asked before a step in this one, with its name. The yes to it
    /// is a press on that name: it chooses this one, as a tick in it does.
    private func asked(
        _ title: String, _ message: String, _ button: String, destructive: Bool = true,
        yes: @escaping @MainActor () -> Void
    ) -> ChangesQuestion {
        ChangesQuestion(title: named(title), message: message, button: button, destructive: destructive) { [self] in
            several?.turn(to: key)
            yes()
        }
    }

    /// Goes at once; asks first only where hooks run there.
    func push() {
        run(.pushing) { [self] item, host in
            guard let bridge = host.bridge else { throw BridgeFailure.disconnected }
            let preview = try await bridge.previewPush(item.id)
            guard preview.hooks else {
                try await push(preview, item, bridge)
                return
            }
            var message = String(localized: "Hooks run on \(computer) before it goes to \(preview.destination).")
            if preview.signed { message += " " + String(localized: "The commits are signed there.") }
            question = asked(
                String(localized: "Push \(preview.branch) to \(preview.remote)?"), message,
                String(localized: "Push"), destructive: false
            ) { [self] in
                run(.pushing) { item, host in
                    guard let bridge = host.bridge else { throw BridgeFailure.disconnected }
                    try await self.push(preview, item, bridge)
                }
            }
        }
    }

    private func push(_ preview: PushPreview, _ item: ProjectWorkspace, _ bridge: Bridge) async throws {
        defer { refresh(github: true) }
        asked = true
        result = try await bridge.push(item.id, preview).message
    }

    /// What its part of a push in several repositories would send, and where.
    func planPush() async -> Result<PushPreview, Refusal> {
        await ended()
        guard let item, let host, host.canInteract, let bridge = host.bridge else { return .failure(Self.away) }
        do { return .success(try await bridge.previewPush(item.id)) } catch {
            return .failure(Refusal(error.localizedDescription))
        }
    }

    /// That part, as it was looked at.
    func push(_ preview: PushPreview) async -> Ended {
        await ended()
        return await part(.pushing) { [self] item, host in
            guard let bridge = host.bridge else { throw BridgeFailure.disconnected }
            try await push(preview, item, bridge)
        }
    }

    /// Opens the pull request's form, with the words left in it.
    func propose() {
        run(.preparing) { [self] item, host in
            guard let bridge = host.bridge else { throw BridgeFailure.disconnected }
            let preview = try await bridge.previewPullRequest(item.id)
            if let pr = preview.pr {
                result = String(localized: "#\(String(pr.number)) is open already.")
                refresh(github: true)
            } else {
                propose(preview)
            }
        }
    }

    /// The form for the branch as it is now. The words written for another
    /// branch wait until that one is in front again.
    func propose(_ preview: PullRequestPreview) {
        proposal = PullDraft(preview, words.requests[preview.branch])
        proposing = true
    }

    func openPullRequest() {
        guard let draft = proposal else { return }
        // The form stays where it cannot begin.
        proposing = !run(.opening) { [self] item, host in
            guard let bridge = host.bridge else { throw BridgeFailure.disconnected }
            // A lost reply: look before anything else.
            defer { refresh(github: true) }
            let title = draft.title.trimmingCharacters(in: .whitespacesAndNewlines)
            asked = true
            let made = try await bridge.openPullRequest(
                item.id, draft.preview, title: title, body: draft.text, draft: draft.draft)
            result = String(localized: "Opened #\(String(made.pr.number)).")
            proposal = nil
            let branch = draft.preview.branch
            if words.requests[branch] == draft.words { words.requests[branch] = nil }
        }
        // Another may be chosen since it was asked for: what comes of it is
        // said in this one.
        if !proposing { several?.turn(to: key) }
    }

    // MARK: The steps beside the main one

    /// Asks the computer for the step's preview, then takes it: at once for
    /// pull, update and a continue that runs no hooks; after a question for
    /// what throws something away and a continue that runs hooks.
    func take(_ onward: OnwardStep) {
        let working: Step =
            switch onward {
            case .pull: .pulling
            case .update: .updating
            case .rebase: .rebasing
            case .replace: .pushing
            case .continue: .continuing
            case .abort: .aborting
            case .discard: .discarding
            case .restore: .bringingBack
            case .fetch: .fetching(ship?.remote ?? "")
            }
        run(working) { [self] item, host in
            let id = item.id.word
            switch onward {
            case .fetch:
                switch await host.projectAnswer(["fetch", id]) {
                case .success(let answer): result = answer["message"]?.string?.nilIfEmpty
                case .failure(let refusal): issue = refusal.words
                }
                refresh(github: true)
                return
            case .restore:
                if let stash = ship?.keptStash { await bringBack(stash, on: host) }
                return
            default: break
            }
            let asked = await host.projectAnswer([onward.words, id])
            guard case .success(let preview) = asked, let key = preview["key"]?.string else {
                if case .failure(let refusal) = asked { issue = refusal.words }
                return
            }
            guard let question = asking(onward, preview, [onward.words, id, key], working) else {
                let yes = [onward.words, id, key]
                await finish(yes, on: host)
                return
            }
            self.question = question
        }
    }

    /// What is asked before the step, by its preview; nil where it goes at once.
    private func asking(_ onward: OnwardStep, _ preview: ChatValue, _ yes: [String], _ working: Step) -> ChangesQuestion? {
        let operation = preview["operation"]?.string ?? "merge"
        func question(_ title: String, _ message: String, _ button: String, _ words: [String], destructive: Bool = true)
            -> ChangesQuestion
        {
            asked(title, message, button, destructive: destructive) { [self] in
                run(working) { [self] _, host in
                    // What changed while it was asked is asked again, as it is now.
                    if await finish(words, on: host) == .moved { again = onward }
                }
            }
        }
        switch onward {
        case .rebase:
            let base = Onward.base(ship)
            return question(
                String(localized: "Rebase onto \(base)?"),
                String(
                    localized:
                        "This branch’s commits are made again on top of \(base). Where they conflict, it pauses and says so."
                ), String(localized: "Rebase"), yes + ["rebase"])
        case .replace:
            // As the window asks: how many commits of the remote it takes
            // the place of, and only where the remote stood then.
            let lease = preview["lease"]?.string ?? ""
            guard preview["replaces"]?.bool == true, !lease.isEmpty else { return nil }
            let remote = [preview["remote"]?.string, preview["target"]?.string].compactMap { $0 }.joined(separator: "/")
            let count = preview["replacing"]?.int ?? 0
            return question(
                String(localized: "Replace \(remote)?"),
                count == 1
                    ? String(
                        localized:
                            "The push takes the place of 1 commit on \(remote) that this branch no longer has. It stays only where someone else has it."
                    )
                    : String(
                        localized:
                            "The push takes the place of \(count) commits on \(remote) that this branch no longer has. They stay only where someone else has them."
                    ), String(localized: "Push and Replace"), yes + ["replace", lease])
        case .continue where preview["hooks"]?.bool == true:
            return question(
                Onward.continueQuestion(operation),
                String(localized: "The repository’s hooks run on \(computer) as it commits."),
                String(localized: "Continue"), yes, destructive: false)
        case .abort:
            return question(
                Onward.abortQuestion(operation),
                String(
                    localized: "The branch goes back to before it began. The files settled meanwhile go back with it."),
                Onward.abort(operation), yes)
        case .discard:
            let paths = preview["paths"]?.strings ?? []
            let named = paths.prefix(6).joined(separator: "\n") + (paths.count > 6 ? "\n…" : "")
            return question(
                paths.count == 1
                    ? String(localized: "Discard 1 file?") : String(localized: "Discard \(paths.count) files?"),
                named + "\n\n"
                    + (paths.count == 1
                        ? String(localized: "It is kept in Git’s stash first, and Undo brings it back.")
                        : String(localized: "They are kept in Git’s stash first, and Undo brings them back.")),
                String(localized: "Discard"), Onward.discarding(preview, yes))
        default: return nil
        }
    }

    /// How a step ended: taken, refused because the workspace or its remote
    /// changed since the preview, or refused.
    private enum Ending { case done, moved, refused }

    /// Takes a step with its key, and says what it did.
    @discardableResult private func finish(_ words: [String], on host: Computer) async -> Ending {
        // Another commit is there or on the remote, or another branch in front.
        defer { refresh(github: ["pull", "push", "switch"].contains(words.first)) }
        switch await host.projectAnswer(words) {
        case .success(let answer):
            result = answer["message"]?.string?.nilIfEmpty
            if words.first == "discard" { stash = answer["kept"]?.string }
            return .done
        case .failure(let refusal):
            let moved = ["changed since the preview", "changed while you were asked"]
            guard moved.contains(where: refusal.words.contains) else {
                await fail(refusal.words, on: host)
                return .refused
            }
            result = refusal.words
            return .moved
        }
    }

    /// Undo of a discard: its files come back from Git's stash. That is done
    /// in this one, and chooses it.
    func undoDiscard() {
        guard let stash else { return }
        let said = result
        several?.turn(to: key)
        run(.bringingBack) { [self] _, host in
            guard await !bringBack(stash, on: host) else { return }
            // They are in the stash still, and Undo is asked again.
            result = said
            self.stash = stash
        }
    }

    @discardableResult private func bringBack(_ stash: String, on host: Computer) async -> Bool {
        guard let item else { return false }
        defer { refresh() }
        switch await host.projectAnswer(["restore", item.id.word, stash]) {
        case .success(let answer):
            result = answer["message"]?.string?.nilIfEmpty
            return true
        case .failure(let refusal):
            issue = refusal.words
            return false
        }
    }

    /// An agent works in the folder: a switch would change its files under it.
    var agentWorks: Bool {
        guard let host, let row = host.projects.row(holding: key) else { return false }
        return row.terminals.contains { host.state(of: $0) == .working }
    }

    /// The name of a new branch until it is made: it stands in the field
    /// again where it was not, until it is emptied there.
    @ObservationIgnored var newBranch = ""

    func switchBranch(_ choice: BranchChoice, to branch: String, new: Bool) {
        guard !agentWorks else { return }
        newBranch = new ? branch : ""
        run(.switching) { [self] item, host in
            let ending = await finish(["switch", item.id.word, choice.id, branch] + (new ? ["new"] : []), on: host)
            if ending == .done { newBranch = "" }
        }
    }

    /// Settles a file in conflict with one side, or takes that back. Several
    /// pressed one after another are settled in that order. One that was
    /// resolved by hand is asked about before it goes back: what was written
    /// in it is lost.
    func settle(_ path: String, _ how: String, sure: Bool = false) {
        guard ready, step == nil || step == .settling, !settling.contains(where: { $0.path == path }) else { return }
        if !sure, how == "undo", ship?.paused?.conflicts.contains(path) == true {
            let name = ReviewSource.visible((path as NSString).lastPathComponent)
            question = asked(
                String(localized: "Undo the resolution of “\(name)”?"),
                String(
                    localized: "Git’s markers come back, and what was written in it to resolve the conflict is lost."),
                String(localized: "Undo Resolution")
            ) { [self] in settle(path, how, sure: true) }
            return
        }
        settling.append((path, how))
        if step == nil { settleNext() }
    }

    private func settleNext() {
        let begun = run(.settling) { [self] item, host in
            while let (path, how) = settling.first {
                switch await host.projectAnswer(["resolve", item.id.word]) {
                case .success(let preview):
                    guard let key = preview["key"]?.string,
                        await finish(["resolve", item.id.word, key, how, path], on: host) == .done
                    else {
                        settling = []
                        return
                    }
                    await host.projects.looked(self.key)
                    settling.removeFirst()
                    // Its row says how it was settled.
                    result = nil
                case .failure(let refusal):
                    issue = refusal.words
                    settling = []
                    return
                }
            }
        }
        if !begun { settling = [] }
    }

    /// Says something of the page's own where a step would say it.
    func say(_ words: String) { result = words }

    // MARK: One at a time

    /// The step to ask of again once the one at work is over.
    @ObservationIgnored private var again: OnwardStep?

    /// How this one's part of a step for several repositories ended.
    enum Ended: Equatable {
        case done, nothing
        /// Git waits there by now, or its programs do for an Allow.
        case waits(RepositoryWords.Waiting)
        case refused(String)
        /// Its answer never came: nobody knows whether it went.
        case unknown(String)
    }

    private static var away: Refusal {
        Refusal(String(localized: "Connect to the computer first."))
    }

    /// Returns once no step is at work here.
    func ended() async { while let working { await working.value } }

    /// Takes a step as this one's part of one for several.
    private func part(
        _ next: Step, _ work: @escaping @MainActor (ProjectWorkspace, Computer) async throws -> Void
    ) async -> Ended {
        partly = true
        defer { partly = false }
        guard run(next, work) else { return .refused(Self.away.words) }
        await ended()
        return kept.map { unknown ? .unknown($0) : .refused($0) } ?? .done
    }

    /// Takes one step at a time: nothing starts while another is at work.
    @discardableResult private func run(
        _ next: Step, _ work: @escaping @MainActor (ProjectWorkspace, Computer) async throws -> Void
    ) -> Bool {
        guard step == nil, let item, let host, host.canInteract else { return false }
        if !partly { several?.forgetSaid() }
        step = next
        slow = false
        result = nil
        stash = nil
        kept = nil
        asked = false
        unknown = false
        let clock = Task { [weak self] in
            try await Task.sleep(for: .seconds(4))
            self?.slow = true
        }
        working = Task {
            do { try await work(item, host) } catch {
                let error = asked ? error.onceSent : error
                unknown = asked && Refusal(error).unanswered
                await fail(error.localizedDescription, on: host)
            }
            // It is over once the page can show what came of it. What only
            // asks or opens a field changed nothing: an answer is taken at once.
            if next != .preparing, question == nil { await host.projects.looked(key) }
            clock.cancel()
            step = nil
            slow = false
            working = nil
            if committed {
                committed = false
                // What waits for an answer keeps the person here.
                if !asks { several?.committed(key) }
            }
            if let onward = again {
                again = nil
                take(onward)
            } else if !settling.isEmpty {
                // Pressed while the last of them was being shown.
                settleNext()
            }
        }
        return true
    }

    // MARK: Reading

    /// The page shows it for this Terminal, whose folder the computer reads.
    func show(for terminal: Terminal, computer: String) {
        self.terminal = terminal
        self.computer = computer
    }

    /// A page of one file, a turn or a commit is opened for `terminal`, from a chat maybe before Changes ever
    /// was: without a Terminal to read for it would say that the computer is not connected.
    func reads(for terminal: Terminal) {
        if reader == nil { self.terminal = terminal }
    }

    /// The page was opened: a message nobody wrote in is proposed anew.
    func open() {
        guard step == nil else { return }
        if writing == .commit && !message.written || writing == .amend && !amended.written { writing = nil }
    }

    func refresh(github: Bool = false) {
        guard let host else { return }
        if let item { host.projects.ship(item, on: host, refresh: github) }
        reading?.cancel()
        reading = Task {
            await read()
            guard !Task.isCancelled, step == nil, !endsAmend() else { return }
            // Committed by someone else: what was written waits for the next.
            if writing == .commit, ship?.paused == nil, files.isEmpty { writing = nil }
        }
    }

    /// Returns once what was asked last is read.
    func settled() async {
        await host?.projects.looked(key)
        await reading?.value
    }

    /// The Terminal the computer reads the changes for: this one, or another
    /// of the workspace where this one's folder is elsewhere by now.
    var reader: Terminal? {
        guard let terminal, let host, host.terminals[terminal.id] === terminal else { return nil }
        guard let folder = item?.folder, !terminal.reads(in: folder) else { return terminal }
        let others = host.projects.row(for: terminal.id)?.terminals ?? []
        return others.compactMap { host.terminals[$0] }.first { $0.reads(in: folder) } ?? terminal
    }

    /// The folder its paths are in.
    var root: String? { isRepository ? item?.folder : repo?.root }

    /// This one, where it lies beside the row's own: an agent names a file of
    /// it from its own folder.
    var beside: ProjectRepository? {
        guard let one = host?.projects.repository(key), one.at != "." else { return nil }
        return one
    }

    /// A file of it can be opened as it is now.
    var opens: Bool { root != nil && reader != nil }

    /// That file for the page that opens it, at a line: asked of the Terminal
    /// that reads the changes, in the folder it has now, or of the repository
    /// by its id.
    func target(_ path: String, line: Int = 1) -> ProjectTarget? {
        guard let root, let reader else { return nil }
        return ProjectTarget(
            terminal: reader, path: path, root: root, folder: reader.facts.folder, line: line,
            repository: isRepository ? item?.id : nil)
    }

    /// Git's list of its changes as they are now, or as they are in a commit.
    func list(of commit: ReviewRevision? = nil) async throws -> Repository {
        guard let host, host.canInteract else { throw BridgeFailure.disconnected }
        if isRepository, let item {
            guard let bridge = host.bridge else { throw BridgeFailure.disconnected }
            guard let commit else { return try await bridge.repository(of: item.id) }
            return try await bridge.compare(commit, of: item.id)
        }
        guard let terminal = reader else { throw BridgeFailure.disconnected }
        guard let commit else { return try await Self.repository(for: terminal, on: host) }
        guard let bridge = host.bridge else { throw BridgeFailure.disconnected }
        return try await bridge.compare(commit, terminal: terminal.id, in: terminal.changesFolder)
    }

    /// Git's list of the changes, over whichever connection reads it here.
    static func repository(for terminal: Terminal, on host: Computer) async throws -> Repository {
        guard host.online, host.terminals[terminal.id] === terminal else { throw BridgeFailure.disconnected }
        let folder = terminal.changesFolder
        if host.directDestination != nil || host.profile.mode == .moonship, let bridge = host.bridge {
            return try await bridge.repository(terminal: terminal.id, in: folder)
        }
        guard let session = host.ssh else { throw BridgeFailure.disconnected }
        return try await session.repository(in: folder)
    }

    private func read() async {
        guard let host else { return }
        await host.projects.looked(key)
        guard !Task.isCancelled else { return }
        if let ship, ship.head != olderOf {
            // Another tip: what was read past it no longer follows on.
            olderOf = ship.head
            older = []
            olderMore = true
        }
        // The look tells all there is of one repository of several.
        if isRepository {
            failure = host.projects.troubles[key]
            return
        }
        do {
            guard let reader else { throw BridgeFailure.disconnected }
            let fresh = try await Self.repository(for: reader, on: host)
            guard !Task.isCancelled else { return }
            repo = fresh
            failure = nil
            if ship?.commits == nil && ship?.recent.isEmpty != false { await readHistory(reader, on: host) }
            if ship?.changes == nil { await count(fresh, on: host) }
        } catch { if !Task.isCancelled { failure = error.localizedDescription } }
    }

    /// The commits of this branch since its base: the newest of HEAD down to
    /// the tip of the base, or of its `origin/` copy. The computer sends no
    /// list of them with `ship`.
    private func readHistory(_ terminal: Terminal, on host: Computer) async {
        guard let ship, !ship.base.isEmpty, ship.branch != ship.base, let bridge = host.bridge,
            let read = try? await bridge.history(terminal: terminal.id, in: terminal.changesFolder)
        else {
            history = []
            return
        }
        guard !Task.isCancelled else { return }
        let base = Onward.plain(ship.base)
        let tips = Set(read.branches.filter { [base, "origin/" + base, ship.base].contains($0.name) }.map(\.short))
        if let end = read.commits.firstIndex(where: { tips.contains($0.short) }) {
            history = Array(read.commits.prefix(end))
        } else {
            history = ship.published ? [] : Array(read.commits.prefix(ship.ahead))
        }
    }

    /// Lines of each file, counted from its patch, one after another.
    private func count(_ repo: Repository, on host: Computer) async {
        guard let bridge = host.bridge, repo.usesBridge else { return }
        for file in repo.changes.prefix(40) {
            guard !Task.isCancelled else { return }
            if let patch = try? await bridge.preview(file, in: repo),
                let parsed = try? ReviewPatch(patch.text, untracked: false)
            {
                counts[file.path] = (parsed.additions, parsed.deletions)
            }
        }
    }
}

extension Terminal {
    /// The folder whose changes the computer reads for this Terminal.
    var changesFolder: String { facts.folder.isEmpty ? workspaceFolder : facts.folder }
    /// It is `folder`, or one inside it.
    func reads(in folder: String) -> Bool { changesFolder == folder || changesFolder.hasPrefix(folder + "/") }
}
