import MoonshipBridge
import SwiftUI

/// The Git repositories of a row that has several, as its Changes shows them
/// together: what waits in each, which stand open, and the chosen one, which
/// the button at the foot is for. It outlives the page and the connection, as
/// each one's own `ChangesBook` does. With one repository none of it is there.
@MainActor @Observable
final class Repositories {
    /// More with changes than this, and only the chosen one stands open at first.
    static let few = 4
    /// More without changes than this stand together in one row.
    static let quiet = 3
    /// How long the button takes no press once another name is on it.
    static let named = Duration.milliseconds(500)
    /// How often all of them are looked at while an agent works there.
    static let every = Duration.seconds(30)

    /// How one stands in the list.
    private struct Stand {
        /// Its files are in sight, as long as nobody says otherwise.
        var opens = false
        /// What a person did with it last.
        var byHand: Bool?
        /// It had changes when they were looked at last.
        var had = false
    }

    /// The row's key.
    @ObservationIgnored let row: Data
    @ObservationIgnored private weak var host: Computer?
    /// The Terminal whose Changes shows them, and what its computer is called.
    @ObservationIgnored private weak var terminal: Terminal?
    @ObservationIgnored private var computer = ""

    // MARK: What waits in them

    /// What each heading says: of one that is read whole what was read, of
    /// the others the computer's last look at all of them.
    private(set) var looks = [Data: RepositoryLook]()
    /// That last look by itself.
    @ObservationIgnored private var told = [Data: RepositoryLook]()
    /// Those that could not be read whole, or held no repository then, though
    /// that look says nothing of it: all are looked at once more for each.
    @ObservationIgnored private var unsure = Set<Data>()
    /// Those whose folder that look found gone, or there again, where the list
    /// of projects says otherwise: that is read anew once for each.
    @ObservationIgnored private var doubted = [Data: Bool]()
    /// When each was read whole last, by the count of all such reads.
    @ObservationIgnored private var reads = [Data: Int]()
    @ObservationIgnored private var count = 0
    @ObservationIgnored private var looking: Task<Void, Never>?
    @ObservationIgnored private var again = false
    /// The page shows them: all that stands open was read, or a moment has
    /// passed. It comes at once, and nothing in it moves for what comes late.
    private(set) var shown = false
    @ObservationIgnored private var looked = false
    @ObservationIgnored private var late = false
    /// Which there were as they were listed last.
    @ObservationIgnored private var known = [Data]()

    // MARK: What a person made of them

    /// The one the button is for: the project's own until they were looked at.
    private(set) var chosen: Data
    /// It was chosen by what waits in them, or by a person: from then on it
    /// is theirs, and goes on by itself only after a commit that leaves
    /// nothing in it.
    @ObservationIgnored private var settled = false
    private var stands = [Data: Stand]()
    /// Those without changes stand each in a row of its own.
    private(set) var quietOpen = false
    /// The button takes a press: the name on it is not a new one.
    private(set) var takesPress = true
    @ObservationIgnored private var naming: Task<Void, Never>?
    /// The one to be chosen as soon as it is read.
    @ObservationIgnored private var next: Data?
    /// The heading that is to come into sight, as the choice went on to it.
    private(set) var bring: Bring?

    struct Bring: Equatable {
        let key: Data
        private let id = UUID()

        init(_ key: Data) { self.key = key }
    }

    // MARK: What is done with several

    /// A step that goes through several of them, one after another.
    private(set) var round: Round?
    /// What was done last where the choice went on by itself, or in several
    /// at once. The next step or choice puts it away.
    private(set) var said: String?
    /// That was done while no page showed them: its person is told as they
    /// come back.
    @ObservationIgnored private var tells = false
    /// The page that shows them.
    @ObservationIgnored private weak var page: Page?

    /// A page of their changes, for as long as it is there.
    final class Page {}

    /// Those one message is written for, in a field at the foot.
    private(set) var writing: [Data]?
    /// Counts up each time that field is to take the keyboard.
    private(set) var focusRequests = 0
    @ObservationIgnored private var keyboard = false
    /// What is written on the row as a whole, kept on this device.
    private let words: WorkWords

    init(_ row: Data, on host: Computer) {
        self.row = row
        self.host = host
        words = host.projects.words(of: row, in: nil, on: host)
        chosen = host.projects.row(holding: row)?.workspace?.repos.first?.id.key ?? row
        known = all.map(\.id.key)
    }

    // MARK: Which there are

    /// They as the computer lists them: the project's own first.
    var all: [ProjectRepository] { host?.projects.row(holding: row)?.workspace?.repos ?? [] }

    func name(of key: Data) -> String { all.first { $0.id.key == key }?.name ?? "" }

    /// The Changes of one of them.
    private func book(_ key: Data) -> ChangesBook? {
        guard let host else { return nil }
        let book = host.projects.changes(in: key, of: row, on: host)
        if let terminal { book.show(for: terminal, computer: computer) }
        return book
    }

    /// Something can be done in it: its folder is there, and holds a repository.
    func isThere(_ one: ProjectRepository) -> Bool {
        !one.isMissing && looks[one.id.key]?.isThere != false
    }

    private func isChanged(_ one: ProjectRepository) -> Bool { looks[one.id.key]?.changed == true }

    /// The list's order: those with changes, then those without, each as the
    /// project has them. A choice changes nothing in it, nor does a push.
    struct Order: Equatable {
        /// Those with changes, each with its files under its name.
        var changed = [ProjectRepository]()
        /// The others, each a row. Where many of them stand together, those
        /// that have something else to say come before these.
        var quiet = [ProjectRepository]()
        /// How many more stand together in the last row.
        var folded = 0
    }

    var order: Order {
        let all = all
        func isPlain(_ one: ProjectRepository) -> Bool {
            guard !one.isMissing, let look = looks[one.id.key] else { return false }
            return look.ahead == 0 && look.pull == nil && look.problem.isEmpty
        }
        let others = all.filter { !isChanged($0) }
        let plain = others.filter(isPlain)
        let folded = plain.count { $0.id.key != chosen }
        let changed = all.filter(isChanged)
        guard folded > Self.quiet else { return Order(changed: changed, quiet: others) }
        let telling = others.filter { !isPlain($0) }
        guard !quietOpen else { return Order(changed: changed, quiet: telling + plain) }
        return Order(changed: changed, quiet: telling + plain.filter { $0.id.key == chosen }, folded: folded)
    }

    /// Nothing changed in any of them. It is said over their names, once for
    /// all.
    var calm: Bool { !looks.isEmpty && !all.contains(where: isChanged) }

    /// What is `said` under the button of the chosen one: with nothing changed
    /// anywhere only what is more than that, "web: Everything is pushed."
    func rest(_ said: String) -> String? {
        let nothing = "Nothing to commit."
        guard calm, said.hasPrefix(nothing) else { return said }
        let more = said.dropFirst(nothing.count).trimmingCharacters(in: .whitespaces)
        return more.isEmpty ? nil : RepositoryWords.of(name(of: chosen), more)
    }

    /// Its files are in sight.
    func isOpen(_ key: Data) -> Bool {
        guard looks[key]?.changed == true else { return false }
        return stands[key]?.byHand ?? (stands[key]?.opens == true || key == chosen)
    }

    /// The next with something to commit after this one, going round.
    private func after(_ key: Data) -> ProjectRepository? {
        let all = all
        guard let at = all.firstIndex(where: { $0.id.key == key }) else { return nil }
        return (all[(at + 1)...] + all[..<at]).first { isThere($0) && looks[$0.id.key].map { $0.files > 0 } == true }
    }

    // MARK: Reading

    /// The page of the Changes of `terminal` was opened.
    func arrive(at terminal: Terminal, computer: String, on page: Page) {
        self.terminal = terminal
        self.computer = computer
        if !tells { said = nil }
        (next, quietOpen) = (nil, false)
        (self.page, tells) = (page, false)
        // A message nobody wrote in is no longer asked for.
        if round == nil, !message.written { writing = nil }
        unfold(afresh: true)
        look()
        guard !shown else { return }
        Task {
            try? await Task.sleep(for: .seconds(1))
            late = true
            show()
        }
    }

    /// The page is in front again, and what was said is still there.
    func back(on page: Page) {
        (self.page, tells) = (page, false)
        look()
    }

    /// The page is out of sight. What goes on here ends without it.
    func leave(_ page: Page) {
        if self.page === page { self.page = nil }
    }

    /// Looks at all of them once; no server is asked. Asked for while a look
    /// is on its way, one more follows it.
    func look() {
        guard let host, host.canInteract, let id = host.projects.row(holding: row)?.workspace?.id else { return }
        guard looking == nil else {
            again = true
            return
        }
        let connection = host.connectionID
        looking = Task {
            // The page, the session under it and its list may all ask at the
            // same moment.
            await Task.yield()
            repeat {
                again = false
                let begun = count
                let answer = await host.projectAnswer(["ship", id.word, "--repositories"])
                guard host.connectionID == connection, host.canInteract else { break }
                if case .success(let words) = answer, let told = RepositoryLook.all(words, of: id) {
                    take(told, since: begun)
                }
                looked = true
                settle()
            } while again
            looking = nil
            // Asked for over the next connection while this one ended.
            if again { look() } else { show() }
        }
    }

    /// Returns once all were looked at.
    func looked() async {
        look()
        while let looking { await looking.value }
    }

    /// Reads all of them anew, as a person asks for it.
    func refresh() async {
        for one in all where isWhole(one.id.key) { read(one) }
        await looked()
        await book(chosen)?.settled()
    }

    private func whole(_ one: ProjectRepository, _ look: RepositoryLook) -> RepositoryLook? {
        guard let ship = host?.projects.ships[one.id.key], ship.git else { return nil }
        return RepositoryLook(ship, of: one.id, before: look)
    }

    /// It is read whole and stays so: the chosen one, those whose files stand
    /// open, and those one message is written for.
    private func isWhole(_ key: Data) -> Bool { key == chosen || isOpen(key) || writing?.contains(key) == true }

    private func take(_ told: [Data: RepositoryLook], since begun: Int) {
        let before = self.told
        self.told = told
        for one in all {
            let key = one.id.key
            guard var look = told[key] else { continue }
            // No server was asked. Until the computer hears something new of
            // its pull request, what was seen of that is newer, as of one that
            // was opened just now.
            if let seen = looks[key], before[key]?.pull == look.pull, seen.branch == look.branch { look.pull = seen.pull }
            // What stands open says what its files say.
            let read = reads[key, default: 0] > begun || isWhole(key)
            looks[key] = look.problem.isEmpty && read ? whole(one, look) ?? look : look
        }
        for one in all where told[one.id.key]?.problem == RepositoryWords.gone { host?.projects.lose(one.id.key) }
        unfold(afresh: false)
        // Where the computer counts otherwise now, they are read again, and
        // the heading follows them.
        for one in all where isWhole(one.id.key) {
            guard let look = told[one.id.key], let ship = host?.projects.ships[one.id.key] else { continue }
            if ship.git != look.isThere || whole(one, look).map({ look.counts(as: $0) }) == false {
                read(one, github: false)
            }
        }
        var behind = false
        for one in all {
            guard let look = told[one.id.key] else { continue }
            let gone = look.problem == RepositoryWords.gone
            if gone == one.isMissing {
                doubted[one.id.key] = nil
            } else if doubted.updateValue(gone, forKey: one.id.key) != gone {
                behind = true
            }
        }
        if behind, let host { host.projects.refresh(on: host) }
    }

    /// One was read whole.
    func read(_ ship: ShipStatus, of key: Data) {
        guard let one = all.first(where: { $0.id.key == key }) else { return }
        count += 1
        reads[key] = count
        if ship.git {
            unsure.remove(key)
            looks[key] = RepositoryLook(ship, of: one.id, before: told[key] ?? looks[key])
        } else {
            doubt(key)
        }
        unfold(afresh: false)
        if next == key { turn(to: key) }
        show()
    }

    /// It could not be read: nothing waits for it.
    func missed(_ key: Data) {
        doubt(key)
        if next == key { turn(to: key) }
        show()
    }

    /// Whether there is still a repository only the look at all of them says.
    private func doubt(_ key: Data) {
        guard host?.canInteract == true, told[key]?.isThere != false, unsure.insert(key).inserted else { return }
        look()
    }

    /// The computer told its list: the project may have others by now.
    func listed() {
        let keys = all.map(\.id.key)
        guard !keys.isEmpty, keys != known else { return }
        let first = known.isEmpty
        known = keys
        if !keys.contains(chosen) { choose() }
        if !first { look() }
    }

    private func settle() {
        guard !all.isEmpty else { return }
        if !settled && !looks.isEmpty { choose() }
        for one in all where isWhole(one.id.key) {
            if host?.projects.ships[one.id.key] == nil || hasFailed(one.id.key) { read(one) }
        }
        show()
    }

    /// Chooses the first with changes, else the project's own.
    private func choose() {
        let there = all.filter(isThere)
        guard let first = there.first(where: isChanged) ?? there.first ?? all.first else { return }
        settled = !looks.isEmpty
        guard first.id.key != chosen else { return }
        chosen = first.id.key
        if shown { rename() }
        read(first)
    }

    /// Reads one whole, and of the chosen one what GitHub says.
    private func read(_ one: ProjectRepository, github: Bool = true) {
        guard let host else { return }
        if one.id.key == chosen {
            book(one.id.key)?.refresh(github: github)
        } else if let item = host.projects.item(one.id.key) {
            host.projects.ship(item, on: host)
        }
    }

    /// The last look at it did not go.
    private func hasFailed(_ key: Data) -> Bool { host?.projects.troubles[key] != nil }

    /// Reads one anew where that is so: it may be over.
    private func retry(_ one: ProjectRepository) {
        read(one)
        host?.projects.forgive(one.id.key)
    }

    private func show() {
        guard !shown, let host, looked || late && !host.canInteract else { return }
        shown =
            late
            || all.allSatisfy { one in
                let key = one.id.key
                return !isWhole(key) || host.projects.ships[key] != nil || hasFailed(key)
            }
    }

    /// Those that got changes stand open, unless they are many; one that has
    /// none any more folds, whatever a person did with it.
    private func unfold(afresh: Bool) {
        let all = all
        let many = all.count(where: isChanged) > Self.few
        for one in all {
            var stand = stands[one.id.key] ?? Stand()
            let has = isChanged(one)
            if !has {
                (stand.opens, stand.byHand) = (false, nil)
            } else if afresh || !stand.had {
                stand.opens = !many
            }
            stand.had = has
            stands[one.id.key] = stand
        }
    }

    // MARK: Choosing

    /// A press on a name: chooses it and opens it; on the chosen one it folds
    /// and opens. One that was not read yet is chosen as soon as it is, or
    /// after a moment.
    func press(_ key: Data) {
        guard let host, let one = all.first(where: { $0.id.key == key }), isThere(one) else { return }
        if key == chosen {
            next = nil
            stands[key, default: Stand()].byHand = !isOpen(key)
            return
        }
        stands[key, default: Stand()].byHand = true
        writing = nil
        guard host.projects.ships[key] == nil, host.canInteract else { return turn(to: key) }
        next = key
        read(one)
        Task {
            try? await Task.sleep(for: .milliseconds(300))
            if next == key { turn(to: key) }
        }
    }

    /// The button is for this one from now on. What was typed for another
    /// waits with that one.
    func turn(to key: Data) {
        (next, said) = (nil, nil)
        guard key != chosen, let one = all.first(where: { $0.id.key == key }) else { return }
        // The one before stays as it stands.
        stands[chosen, default: Stand()].opens = isOpen(chosen)
        chosen = key
        settled = true
        rename()
        read(one)
    }

    /// Another name is on the button: a finger on its way there meant the
    /// one before.
    private func rename() {
        takesPress = false
        naming?.cancel()
        naming = Task {
            try? await Task.sleep(for: Self.named)
            if !Task.isCancelled { takesPress = true }
        }
    }

    /// A press on what the button said is taken: it was made for this one,
    /// and its name had stood there long enough to be read.
    func takes(_ key: Data) -> Bool { takesPress && round == nil && key == chosen }

    /// Those that stood together in one row stand each in its own.
    func showQuiet() { quietOpen = true }

    /// A commit went in this one. Where it left nothing there, the next one
    /// that has something to commit is chosen; nowhere else does the choice
    /// move by itself. One that went while its person was in another is told
    /// of there.
    func committed(_ key: Data) {
        guard round == nil else { return }
        let words = RepositoryWords.done(.committed, [name(of: key)])
        guard key == chosen else {
            if book(chosen)?.step == nil { tell(words) }
            return
        }
        if looks[key]?.changed == false, let next = after(key) { go(on: next, saying: words) }
    }

    private func go(on one: ProjectRepository, saying words: String?) {
        go(to: one.id.key)
        tell(words)
    }

    /// One is chosen by itself: it comes into sight.
    private func go(to key: Data) {
        turn(to: key)
        bring = Bring(key)
    }

    private func tell(_ words: String?) { (said, tells) = (words, page == nil) }

    /// A step is taken: what was said of the last one is over.
    func forgetSaid() { said = nil }

    // MARK: Several at once

    /// What a step for several takes: those it goes through, by name.
    struct Together: Equatable {
        let push: Bool
        var keys = [Data]()
        var names = [String]()
        var files = 0
    }

    struct Round: Equatable {
        let push: Bool
        /// The one it is at.
        var at: Data?
        var words: String { push ? String(localized: "Pushing…") : String(localized: "Committing…") }
    }

    /// The one it stopped at, and how it ended there.
    private typealias Stop = (key: Data, ended: ChangesBook.Ended)

    /// The message to several of them, until they were committed.
    var message: CommitWords {
        get { words.together }
        set { words.together = newValue }
    }

    /// It is read whole, and says what the computer saw last: what goes in is
    /// what its marks show.
    private func isRead(_ key: Data) -> Bool {
        guard let one = all.first(where: { $0.id.key == key }), let look = looks[key] else { return false }
        return whole(one, look)?.counts(as: look) == true
    }

    /// How many files a commit of this one takes: those its marks show.
    private func takes(_ key: Data, _ look: RepositoryLook) -> Int {
        if isRead(key), let book = book(key) { return book.choice.taken.count }
        return look.staged > 0 ? look.staged : max(0, look.files - look.conflicts)
    }

    /// The step for all that have something to it; nil where that is one or
    /// none. `keys`: for those of them alone, and be it one.
    func together(push: Bool, of keys: [Data]? = nil) -> Together? {
        guard round == nil else { return nil }
        var step = Together(push: push)
        for one in all where isThere(one) && keys?.contains(one.id.key) != false {
            guard let look = looks[one.id.key], look.paused.isEmpty, look.conflicts == 0 else { continue }
            let files = push ? 0 : takes(one.id.key, look)
            guard push ? look.ahead > 0 && look.behind == 0 : files > 0 else { continue }
            step.keys.append(one.id.key)
            step.names.append(all.short(one))
            step.files += files
        }
        return step.keys.count > (keys == nil ? 1 : 0) ? step : nil
    }

    /// What one message is written for: those it was begun for that still
    /// have something to commit. None joins them by itself.
    var field: Together? { writing.flatMap { together(push: false, of: $0) } }

    /// They are all read whole, but those that cannot be.
    func isRead(_ step: Together) -> Bool { step.keys.allSatisfy { isRead($0) || hasFailed($0) } }

    /// The step at the foot takes longer than one does: for several that of the
    /// one it is at, whichever is chosen.
    var slow: Bool { book(round?.at ?? chosen)?.slow == true }

    /// A step for several can begin.
    var ready: Bool { round == nil && host?.canInteract == true && book(chosen)?.step == nil }

    /// Opens the field for the message of such a step. An amend that is open in
    /// one of them, or in sight, comes first: a commit would take the place of
    /// what it is for. That one is chosen then, and says so.
    func write(_ step: Together) {
        guard ready, takesPress else { return }
        if let amends = ([chosen] + step.keys).first(where: { book($0)?.field == .amend }) {
            go(to: amends)
            said = RepositoryWords.of(name(of: amends), String(localized: "Finish or cancel the amend first."))
            return
        }
        said = nil
        writing = step.keys
        keyboard = true
        focusRequests += 1
        for one in all where step.keys.contains(one.id.key) {
            if hasFailed(one.id.key) { retry(one) } else if !isRead(one.id.key) { read(one) }
        }
    }

    /// The field is to take the keyboard: once each time it is opened.
    func takesKeyboard() -> Bool {
        defer { keyboard = false }
        return keyboard
    }

    func stopWriting() { writing = nil }

    /// Commits all of them, one after another, with the message in the field;
    /// left empty, each gets one of its own. It stops at the first that
    /// refuses or cannot be read, which is chosen then: the field stays, with
    /// its words, for those that are left.
    func commit() {
        guard ready, takesPress, let step = field, isRead(step) else { return }
        let common = message.text.trimmingCharacters(in: .whitespacesAndNewlines)
        let parts = step.keys.compactMap { key in book(key).map { (key, $0, $0.choice) } }
        said = nil
        round = Round(push: false)
        Task {
            var went = [String]()
            var stop: Stop?
            for (key, book, choice) in parts where stop == nil {
                round?.at = key
                switch await book.commit(choice, among: common) {
                case .done: went.append(name(of: key))
                case .nothing: break
                case let ended: stop = (key, ended)
                }
            }
            round = nil
            writing = stop.map { at in Array(step.keys.drop { $0 != at.key }) }
            if stop == nil { message = CommitWords(text: "", proposed: "") }
            end(step, went, stop)
            if stop == nil, looks[chosen]?.changed == false, let next = after(chosen) { go(on: next, saying: said) }
        }
    }

    /// What such a step does in this one now, as its heading says it.
    func doing(in key: Data) -> String? {
        guard let round, round.at == key else { return nil }
        return round.words
    }

    /// Pushes each that has commits its remote lacks, one after another.
    /// Asks before, once, where hooks run on the computer as they go.
    func push(_ step: Together) {
        guard ready, takesPress else { return }
        said = nil
        round = Round(push: true)
        Task {
            var plans = [Plan]()
            var stop: Stop?
            for key in step.keys where stop == nil {
                guard let book = book(key) else { continue }
                switch await book.planPush() {
                case .success(let preview): plans.append(Plan(key: key, book: book, preview: preview))
                case .failure(let refusal): stop = (key, .refused(refusal.words))
                }
            }
            guard plans.contains(where: \.preview.hooks) else { return await push(step, plans, stop) }
            round = nil
            var words = String(localized: "Hooks run on \(computer) before anything goes to a remote.")
            if plans.contains(where: \.preview.signed) {
                words += " " + String(localized: "The commits are signed there.")
            }
            book(chosen)?.question = ChangesQuestion(
                title: RepositoryWords.asksToPush(plans.map { name(of: $0.key) }), message: words,
                button: String(localized: "Push")
            ) { [self] in
                guard round == nil else { return }
                round = Round(push: true)
                Task { await push(step, plans, stop) }
            }
        }
    }

    private struct Plan {
        let key: Data
        let book: ChangesBook
        let preview: PushPreview
    }

    private func push(_ step: Together, _ plans: [Plan], _ refused: Stop?) async {
        var went = [String]()
        var stop: Stop?
        for plan in plans where stop == nil {
            round?.at = plan.key
            switch await plan.book.push(plan.preview) {
            case .done: went.append(name(of: plan.key))
            case .nothing: break
            case let ended: stop = (plan.key, ended)
            }
        }
        round = nil
        end(step, went, stop ?? refused)
    }

    /// Says how far it got: where it went, and where it did not. The one it
    /// stopped at is chosen.
    private func end(_ step: Together, _ went: [String], _ stop: Stop?) {
        let did: RepositoryWords.Done = step.push ? .pushed : .committed
        var said = went.isEmpty ? [] : [RepositoryWords.done(did, went)]
        if let stop {
            go(to: stop.key)
            // Why it could not be read may be over by the next press.
            if hasFailed(stop.key), let one = all.first(where: { $0.id.key == stop.key }) { retry(one) }
            let left = step.keys.drop { $0 != stop.key }.map { name(of: $0) }
            said.append(RepositoryWords.stopped(did, left, stop.ended))
        }
        tell(said.joined(separator: " ").nilIfEmpty)
    }

    /// What was thrown away in the others, with the way back: it is told
    /// whichever is chosen.
    var undos: [(name: String, book: ChangesBook)] {
        all.filter { $0.id.key != chosen }.compactMap { one in
            guard let book = book(one.id.key), book.stash != nil, book.step == nil else { return nil }
            return (one.name, book)
        }
    }

    // MARK: The row as a whole

    /// The one that asks or tells something over the page. What stands there
    /// stays until it is answered or put away, whatever another one asks and
    /// whichever is chosen by then: a person may be writing in it. After it
    /// comes what the chosen one has to ask, then the others.
    var asking: ChangesBook? {
        let keys = all.map(\.id.key)
        let first = [front, chosen].compactMap(\.self).filter(keys.contains)
        front = (first + keys).first { book($0)?.asks == true }
        return front.flatMap { book($0) }
    }
    @ObservationIgnored private var front: Data?

    /// One of them has a pull request: the page keeps a row for it.
    var haveRequest: Bool { all.contains { looks[$0.id.key]?.pull != nil } }

    /// A pull request of one of them, by the name of its repository.
    struct Request: Identifiable, Equatable {
        let id: Data
        /// "server #8"
        let called: String
    }

    /// The open ones of the others that go with one from `branch`: those from
    /// a branch of the same name.
    func requests(beside key: Data, on branch: String) -> [Request] {
        all.compactMap { one in
            guard one.id.key != key, let look = looks[one.id.key], look.branch == branch, let pull = look.pull,
                ["open", "draft"].contains(pull.state)
            else { return nil }
            return Request(id: one.id.key, called: all.short(one) + " #\(pull.number)")
        }
    }

    /// How many files are changed in all of them, as their headings say it.
    var files: Int { all.reduce(0) { $0 + (looks[$1.id.key]?.files ?? 0) } }

    /// The pull request a row's one way there leads to: the chosen one's, or
    /// that of the one that needs a look first.
    var pull: PullNote? {
        looks[chosen]?.pull ?? PullNote.first(of: all.compactMap { looks[$0.id.key]?.pull })
    }
}

extension [ProjectRepository] {
    /// What a button and a row call one of them.
    func short(_ one: ProjectRepository) -> String { RepositoryWords.short(one.name, among: map(\.name)) }
}

/// How the pages name one repository of several, and more of them together.
enum RepositoryWords {
    /// The computer's words for one whose folder is gone.
    static let gone = "Its folder is not there."
    /// How many letters of a name a button has room for.
    static let most = 18
    /// How many of them stand there of what sets a name apart from one that
    /// would read the same, and how many there are at least behind the cut.
    private static let apart = 3
    /// So many of them a sentence about new work names; more are counted.
    static let named = 3

    /// A name as a button says it, beside the `names` of its project: a long
    /// one is cut in its middle or, where another of them would read the same,
    /// behind what sets the two apart, "customer-not…rvice" and
    /// "customer-pay…rvice".
    static func short(_ name: String, among names: [String] = []) -> String {
        let own = Array(ReviewSource.visible(name))
        guard own.count > most else { return String(own) }
        let others = names.map { Array(ReviewSource.visible($0)) }.filter { $0 != own }
        var head = most / 2
        while true {
            let tail = max(most - 1 - head, apart)
            func cut(_ of: [Character]) -> String {
                of.count <= head + 1 + tail ? String(of) : String(of.prefix(head)) + "…" + String(of.suffix(tail))
            }
            let shown = cut(own)
            let alike = others.filter { cut($0) == shown }.map { zip($0, own).prefix { $0 == $1 }.count }.max()
            guard let alike else { return shown }
            head = max(head + 1, alike + apart)
        }
    }

    /// What a row says of the setup of one of several, with a long name cut
    /// so that what runs there stays in sight: its computer names it whole.
    static func ofSetup(_ line: String, names: () -> [String]) -> String {
        guard let head = ["Setting up ", "Setup of "].first(where: line.hasPrefix) else { return line }
        let rest = line.dropFirst(head.count)
        let all = names()
        let told = all.filter { name in
            rest.hasPrefix(name) && [":", " ", nil].contains(rest.dropFirst(name.count).first)
        }
        guard let name = told.max(by: { $0.count < $1.count }) else { return line }
        return head + short(name, among: all) + rest.dropFirst(name.count)
    }

    /// Words with what they are for: "Commit 3 Files in web…", "Discard 3
    /// files in web?". What ends them stays at their end.
    static func step(_ words: String, in name: String) -> String {
        let end = words.last.flatMap { "…?".contains($0) ? String($0) : nil } ?? ""
        let bare = String(words.dropLast(end.count))
        return String(localized: "repository.step %@ %@", defaultValue: "\(bare) in \(name)") + end
    }

    /// Those a step goes through, by their names as they are to stand there:
    /// "web and server", and from three on how many they are. `title`: on a
    /// button, whose words begin in capitals.
    static func together(_ names: [String], title: Bool = false) -> String {
        guard names.count > 2 else { return listed(names) }
        return title
            ? String(localized: "\(names.count) Repositories") : String(localized: "\(names.count) repositories")
    }

    static func files(_ count: Int) -> String {
        count == 1 ? String(localized: "1 file") : String(localized: "\(count) files")
    }

    /// What one waits for.
    struct Waiting: Equatable {
        enum Kind { case conflict, held, allow, push }
        let words: String
        let kind: Kind

        /// It holds a commit up.
        var held: Bool { kind != .push }
        /// Red for a conflict, as the files in it are, and amber for what else
        /// holds a commit up.
        var ink: Color {
            switch kind {
            case .conflict: Ink.failedText
            case .held, .allow: Ink.waitingText
            case .push: Ink.secondary
            }
        }
    }

    /// A conflict before all else, then an operation Git paused, its own
    /// programs, and last what is to be pushed.
    static func waiting(_ look: RepositoryLook) -> Waiting? {
        if look.conflicts > 0 {
            let words =
                look.conflicts == 1
                ? String(localized: "1 conflict") : String(localized: "\(look.conflicts) conflicts")
            return Waiting(words: words, kind: .conflict)
        }
        switch look.paused {
        case "": break
        case "rebase": return Waiting(words: String(localized: "Rebasing"), kind: .held)
        case "cherry-pick": return Waiting(words: String(localized: "Cherry-picking"), kind: .held)
        case "revert": return Waiting(words: String(localized: "Reverting"), kind: .held)
        default: return Waiting(words: String(localized: "Merging"), kind: .held)
        }
        if look.waits, look.files > 0 {
            return Waiting(words: String(localized: "Waits for your Allow"), kind: .allow)
        }
        guard look.ahead > 0 else { return nil }
        let words =
            look.ahead == 1
            ? String(localized: "1 commit to push") : String(localized: "\(look.ahead) commits to push")
        return Waiting(words: words, kind: .push)
    }

    /// Whether what is under a name is in sight, read aloud.
    static func stands(open: Bool) -> String {
        open ? String(localized: "fold.open", defaultValue: "Open") : String(localized: "Folded")
    }

    /// Every name in a sentence: "web, server and docs".
    static func listed(_ names: [String], bundle: Bundle = .main) -> String {
        let names = names.map(ReviewSource.visible)
        guard names.count > 1, let last = names.last else { return names.first ?? "" }
        return String(localized: "\(names.dropLast().joined(separator: ", ")) and \(last)", bundle: bundle)
    }

    /// In which of them something is: "in web and server".
    static func within(_ names: [String], bundle: Bundle = .main) -> String {
        let listed = listed(names, bundle: bundle)
        return switch names.count {
        case ...1: String(localized: "place.within %@", defaultValue: "in \(listed)", bundle: bundle)
        case ...named: String(localized: "place.within.all %@", defaultValue: "in \(listed)", bundle: bundle)
        default: String(localized: "place.within %lld", defaultValue: "in \(names.count) repositories", bundle: bundle)
        }
    }

    /// The same read aloud: without the dots at its end, as of any button, and
    /// with those of a long name.
    static func spoken(_ step: Repositories.Together) -> String {
        let title = title(step)
        return title.hasSuffix("…") ? String(title.dropLast()) : title
    }

    /// The step of the menu for several: "Commit 4 Files in web and server…",
    /// "Push web and server".
    static func title(_ step: Repositories.Together) -> String {
        let names = together(step.names, title: true)
        guard step.push else { return self.step(ChangesSteps.commit(step.files), in: names) }
        // "Push web and server", but "Push in 3 Repositories".
        return step.names.count > 2
            ? self.step(String(localized: "Push"), in: names) : String(localized: "Push \(names)")
    }

    static func asksToPush(_ names: [String]) -> String { String(localized: "Push \(together(names))?") }

    enum Done { case committed, pushed }

    /// What a step did in some: "Committed in web and server."
    static func done(_ what: Done, _ names: [String]) -> String {
        let names = together(names)
        return switch what {
        case .committed: String(localized: "Committed in \(names).")
        case .pushed: String(localized: "Pushed \(names).")
        }
    }

    /// What a step for several says of those that are `left`, from the one on
    /// that it stopped at: "server was not committed: Merging.", "server and
    /// docs were not committed: Merging in server." A reason that is a
    /// sentence of its own stands behind them all, with that one's name.
    static func stopped(_ what: Done, _ left: [String], _ ended: ChangesBook.Ended) -> String {
        let alone = left.count == 1
        let first = left.first ?? ""
        let names = listed(left)
        switch ended {
        case .waits(let waits):
            let why = holds(waits, alone ? nil : first) + "."
            return alone
                ? String(localized: "\(names) was not committed: \(why)")
                : String(localized: "\(names) were not committed: \(why)")
        case .refused(let words):
            let why = ChatWords.sentences(words)
            guard alone else { return not(what, left) + " " + of(first, why) }
            return switch what {
            case .committed: String(localized: "\(names) was not committed: \(why)")
            case .pushed: String(localized: "\(names) was not pushed: \(why)")
            }
        case .unknown(let words):
            // It is said of the others alone that it did not go there.
            let said = of(first, ChatWords.sentences(words))
            return alone ? said : said + " " + not(what, Array(left.dropFirst()))
        case .done, .nothing: return not(what, left)
        }
    }

    private static func not(_ what: Done, _ names: [String]) -> String {
        let listed = listed(names)
        return switch what {
        case .committed:
            names.count > 1
                ? String(localized: "\(listed) were not committed.") : String(localized: "\(listed) was not committed.")
        case .pushed:
            names.count > 1
                ? String(localized: "\(listed) were not pushed.") : String(localized: "\(listed) was not pushed.")
        }
    }

    /// What holds one up, in a sentence about it, or by its name in one about
    /// more.
    private static func holds(_ waits: Waiting, _ name: String?) -> String {
        guard let name = name.map(ReviewSource.visible) else {
            return waits.kind == .allow ? String(localized: "it waits for your Allow") : waits.words
        }
        return waits.kind == .allow ? String(localized: "\(name) waits for your Allow") : step(waits.words, in: name)
    }

    /// What a search says of those whose files it could not list: "The files
    /// of server and docs were not searched."
    static func notSearched(_ names: [String], bundle: Bundle = .main) -> String {
        let listed = listed(names, bundle: bundle)
        guard names.count > 1 else {
            return String(
                localized: "files.missed.one %@", defaultValue: "The files of \(listed) were not searched.",
                bundle: bundle)
        }
        return String(
            localized: "files.missed.all %@", defaultValue: "The files of \(listed) were not searched.", bundle: bundle)
    }

    /// What is said of one: "server: Its folder is not there."
    static func of(_ name: String, _ words: String) -> String { ReviewSource.visible(name) + ": " + words }

    /// Words for an agent, which may have begun in another of them.
    static func about(_ one: ProjectRepository, _ words: String) -> String {
        words + "\n\nThis is about the repository \(one.name), in \(one.folder)."
    }

    /// The line over what is about this one, in words that go on with
    /// another.
    static func over(_ one: ProjectRepository) -> String { "The repository \(one.name), in \(one.folder):" }
}
