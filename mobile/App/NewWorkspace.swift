import MoonshipBridge
import SwiftUI

/// Where new work goes: a new branch from the project's default one, a new
/// branch from another, the project's own folder, or the folder an earlier
/// work has, that of the row its page was opened from.
enum StartPlace: Hashable, Codable {
    case main
    case from(String)
    case folder
    case row
}

/// What is asked of new work, whole: the words, what goes with them, and
/// what was chosen for them.
struct StartAsk {
    /// The same for as long as it is written: a picture still being read
    /// finds its words by it.
    var id = UUID()
    var words = ""
    /// Pictures and files that go with the words.
    var files = [Attachment]()
    /// Those that were chosen for them and are not on this device any more.
    var missing = [KeptFile]()
    /// How many more are being read.
    var reading = 0
    var computer: UUID?
    var source: ProjectWorkspace?
    /// The row it was opened from, for "from its branch".
    var row: ProjectWorkspace?
    /// nil: not chosen yet; "": a Terminal only.
    var agent: String?
    /// nil: as this phone last chose; true: the agent as a chat.
    var chat: Bool?
    /// The model and effort chosen for a profile's start; nil: its own.
    var model: ModelSelection?
    /// nil: not chosen yet, the project's default.
    var place: StartPlace?
    /// What was chosen of the project's repositories, where it has several;
    /// nil: they are as the computer has them.
    var ticks: StartTicks?
    /// What the page showed for what was not chosen, as the words began.
    var found: StartDraft.Found?
    /// Where they go: `computer`, `source` and `row` are of a project of the list.
    var goals = StartGoals()
    /// The names after "@" in the words that were files where they were to go.
    var filesNamed = Set<String>()

    var empty: Bool {
        files.isEmpty && reading == 0 && words.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    /// Nothing was written that would be lost with it.
    var idle: Bool { empty && (goals.kind != .new || goals.new.trimmed.isEmpty) }
    /// What the words are for.
    var spot: StartSpot { StartSpot(goals, computer: computer, root: source?.root) }
    /// The computer they go to.
    var host: UUID? { goals.computer(computer) }

    /// The same words and files, for the same project, with the same chosen
    /// for them.
    func same(as other: StartAsk) -> Bool {
        words == other.words && files.map(\.id) == other.files.map(\.id) && computer == other.computer
            && source?.root == other.source?.root && agent == other.agent && chat == other.chat
            && model == other.model && place == other.place && ticks == other.ticks
            && goals.kind == other.goals.kind && spot == other.spot
            && (goals.kind == .new ? goals.new == other.goals.new : goals.other == other.goals.other)
    }

    /// Several that were left for the same, as one: the words of each under
    /// those before them, with what was chosen for the last.
    static func joined(_ asks: [StartAsk]) -> StartAsk? {
        guard var one = asks.last, asks.count > 1 else { return asks.last }
        one.words = asks.map { $0.words.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty }
            .joined(separator: "\n\n")
        one.files = asks.flatMap(\.files)
        one.missing = asks.flatMap(\.missing)
        return one
    }
}

/// What a person is writing for new work, with what goes with the words. It
/// stays while its page is closed, after the project or the computer changed,
/// and after the app was closed.
@MainActor @Observable
final class StartDraft {
    /// The words' own: those that come next have another.
    private(set) var id = UUID()
    var words = "" {
        didSet {
            guard words != oldValue else { return }
            let long = words.utf8.count > StartOrder.longest
            if long != self.long { self.long = long }
            // Where the caret is known its page tells of both together.
            if caret == nil { names(FieldNames()) { _ in false } }
            // Where one was in other words says nothing of these: one goes on at their end.
            caret = nil
            if words.isEmpty { linked = nil }
            wrote()
            changed()
        }
    }
    /// Where the words are written, and what is marked there; nil before they had the keyboard.
    var caret: TextSelection?
    /// Talking instead of typing them.
    @ObservationIgnored private(set) lazy var talk = Talk(into: self)
    /// A file is being named where one writes.
    private(set) var mention: FieldAsk?
    @ObservationIgnored private var asking = FieldAsking()
    /// Something is written, or is on its way.
    private(set) var begun = false
    /// They are more than an agent is started with.
    private(set) var long = false
    var files = [Attachment]() {
        didSet {
            wrote()
            changed()
        }
    }
    /// Those of them that are not on this device any more: the page says so
    /// until the words are sent or gone, or another is chosen.
    private(set) var missing = [KeptFile]() { didSet { if missing != oldValue { keep() } } }
    /// The keys whose places stand in the words: held while the app runs, and written nowhere. Those that a person
    /// wanted among the words as they are.
    var keys = [String: String]()
    @ObservationIgnored var plainKeys = Set<String>()
    /// How many more files are being read for the words: they wait for them.
    private(set) var reading = 0 { didSet { wrote() } }
    /// Those that could not be read and may be tried again, by the words they were chosen for.
    private var unreadOf = [UUID: [UnreadFile]]()
    var unread: [UnreadFile] {
        get { unreadOf[id] ?? [] }
        set { unreadOf[id] = newValue.isEmpty ? nil : newValue }
    }
    var computer: UUID?
    var source: ProjectWorkspace? {
        // The same one over another connection is no change.
        didSet { if source?.id.key != oldValue?.id.key { changed() } }
    }
    var row: ProjectWorkspace?
    var agent: String? { didSet { changed() } }
    var chat: Bool? { didSet { changed() } }
    var model: ModelSelection? { didSet { changed() } }
    var place: StartPlace? { didSet { changed() } }
    var ticks: StartTicks? { didSet { changed() } }
    /// Where the words go, in each of the three ways to begin.
    var goals = StartGoals() { didSet { if goals != oldValue { changed() } } }
    /// What the computers told of the places to begin in.
    let facts: StartFacts
    /// What the page did last for the project it stands on.
    var note: (root: String, says: StartScene.Note)?
    /// What is made, cloned or added now without a start: it is asked once.
    var making: UUID?
    /// The computer of the row whose "+" opened the page: another way to
    /// begin starts on it too.
    @ObservationIgnored var opened: UUID?
    /// The keyboard is, or was last, the name's of a new project, and not that
    /// of the words.
    private(set) var names = false
    /// How often the sentence was looked for: it lights up then.
    private(set) var pointed = 0
    /// The names after "@" in the words that were files where they were to go,
    /// and those of them that are none where they go now.
    @ObservationIgnored private(set) var filesNamed = Set<String>()
    private(set) var filesLost = [String]()
    /// A project that is to be published: for everybody, or for its person?
    var publishes: StartPublishing?
    /// The folders that the project whose folder is gone may be in now.
    var fits = [String]()
    /// The one that was chosen of them may be another repository, and why.
    var differs: (folder: String, why: String)?
    /// An order nobody answered, and its key: sent once more as it was it is
    /// asked with the same.
    @ObservationIgnored private var unanswered: (order: BeginOrder, key: String)?
    /// The branch chosen for a new one, kept while the work goes in the
    /// project's folder instead.
    @ObservationIgnored private var base: StartPlace?
    /// A link filled the page: that is said until the words are started or gone.
    var linked: StartLinked?
    /// One that waits for the person's word, as something is written already.
    var offered: StartLink?
    /// Why the last try did not start; gone with the next change.
    var problem: String?
    /// The start that failed and is written anew here. It stays in the list
    /// until it is sent again.
    private(set) var again: Starting?
    /// The start sent from the page, while the page waits for what it opens.
    var sent: Starting?
    /// The last one that was started while the page stayed.
    var stayed: StartStayed?
    /// Where the page was opened from, on a narrow screen.
    var back = Back.list
    /// What the agents' place was left with before the page stood in it. It
    /// is so again after Back to another place.
    var under = NavigationSplitViewColumn.sidebar
    /// The Terminal under the page had the keyboard, and has it again at Back.
    var held = false
    /// The keyboard is up for the field, and is again once a sheet over it closes.
    var typing = false
    /// When the field last lost it, and when the device last folded or opened.
    @ObservationIgnored private var lost: ContinuousClock.Instant?
    @ObservationIgnored private var folded: ContinuousClock.Instant?
    /// Told of all the person does on the page: a session asked for before
    /// it does not come in front of it.
    @ObservationIgnored var acted: () -> Void = {}
    /// What changes now is not the person's doing.
    @ObservationIgnored private var quiet = false
    /// How often the field was asked to take the keyboard.
    private(set) var asked = 0
    /// The branches of the project, as last read.
    var branches: Branches?
    /// Whose commands go without the project's variables, as last read.
    var withheld: Withheld?
    /// What the choices over the field last said.
    var choices: StartChoices?
    /// What the project starts with where nothing is chosen, as the page
    /// shows it. It follows the computer until something is written: under
    /// words nothing changes by itself.
    private(set) var found: Found?

    enum Back: Equatable {
        case list, session
        case place(HomeTab)
    }

    /// A project's branches: none where it has no commit yet.
    struct Branches {
        let computer: UUID
        let root: String
        let source: Data
        var bases: [WorkspaceBase]
        /// How many files in its own folder are not committed, and how it
        /// names a new branch; nil until the computer has told.
        var changed: Int?
        var naming: BranchNaming?
        /// The repositories of a project that has several, as a new branch
        /// would start in each: `bases` are those of the first that gets one.
        var repos = [RepositoryBase]()
        /// What lies beside them in a folder without Git: what goes along
        /// into the folder of new work, and what is too large for that.
        var beside = [String]()
        var left = [String]()
    }

    /// The accounts whose agent's commands go without a project's variables
    /// in its Terminal, as the computer told: none where the project has no
    /// variables, or its computer says nothing of them.
    struct Withheld {
        let computer: UUID
        let root: String
        let from: [String]
    }

    /// What a project starts with where nothing is chosen: its defaults and
    /// its computer's.
    struct Found: Equatable, Codable {
        let computer: UUID
        let root: String?
        /// The agents in turn, to begin with the first that is still there.
        var agents: [String?]
        /// One that can be talked with starts as a chat.
        let chat: Bool
        let place: StartPlace?
    }

    /// What was being written when others' words came, whole; the last is
    /// the next to come back.
    private var aside = [StartAsk]() { didSet { keep() } }

    init(facts: StartFacts = StartFacts()) { self.facts = facts }

    /// All of it as one, to be put aside and back.
    private(set) var ask: StartAsk {
        get {
            StartAsk(
                id: id, words: words, files: files, missing: missing, reading: reading, computer: computer,
                source: source, row: row, agent: agent, chat: chat, model: model, place: place, ticks: ticks,
                found: found, goals: goals, filesNamed: filesNamed)
        }
        set {
            let before = quiet
            quiet = true
            defer { quiet = before }
            id = newValue.id
            words = newValue.words
            files = newValue.files
            missing = newValue.missing
            reading = newValue.reading
            computer = newValue.computer
            source = newValue.source
            row = newValue.row
            agent = newValue.agent
            chat = newValue.chat
            model = newValue.model
            place = newValue.place
            ticks = newValue.ticks
            found = newValue.found
            goals = newValue.goals
            filesNamed = newValue.filesNamed
        }
    }

    var empty: Bool {
        files.isEmpty && reading == 0 && words.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    /// The field tells its words. A last correction, as the keyboard goes, is
    /// not the person's doing, and nothing to do with other words that stand
    /// in the field by then.
    func write(_ words: String, for id: UUID) {
        guard sent == nil, id == self.id else { return }
        let before = quiet
        quiet = quiet || !typing
        defer { quiet = before }
        if words.isEmpty, !self.words.isEmpty { missing = [] }
        self.words = words
    }

    /// The same by hand: a Return in a list goes on with it. `caret`: where one writes on, where more was
    /// taken away than one letter.
    func typed(_ words: String, for id: UUID, caret: Int? = nil) {
        let goesOn = id == self.id && caret == nil ? FieldTyping.goesOn(from: self.words, to: words) : nil
        // By hand the caret goes on from where it stands; the field tells where to.
        let (stood, before) = (self.caret, self.id)
        write(goesOn?.words ?? words, for: id)
        if id == before { self.caret = stood }
        if let goesOn, self.words == goesOn.words { self.caret = goesOn.caret }
        if let caret, self.words == words { self.caret = TextSelection(caret: caret, in: words) }
    }

    /// The field takes the keyboard, now or once its page is there; or the
    /// name of a new project does.
    func askKeyboard(name: Bool = false) {
        acted()
        names = name
        askAgain()
    }

    /// The one that had it last takes it, once nothing stands over the page.
    func askAgain() {
        typing = true
        asked += 1
    }

    /// Return in a name that will not do: the sentence says why.
    func point() {
        pointed += 1
        askKeyboard(name: true)
    }

    /// The page puts it down, and a fold does not bring it up again.
    func dropKeyboard() {
        typing = false
        lost = nil
    }

    /// The field took the keyboard, or lost it; or the name of a new project.
    func types(_ on: Bool, name: Bool = false) {
        if on { names = name }
        guard on != typing else { return }
        if on { acted() } else { lost = .now }
        typing = on
        writesOn()
    }

    /// The device folds or opens.
    func folds() {
        folded = .now
        writesOn()
    }

    /// A fold takes the keyboard from the field, and makes the page anew a
    /// moment before or after: that one writes on.
    private func writesOn() {
        guard !typing, sent == nil, let lost, let folded else { return }
        guard .now - lost < .milliseconds(600), .now - folded < .milliseconds(600) else { return }
        typing = true
        asked += 1
    }

    /// The project the words are for from now on, opened from `item`'s row.
    /// Where it starts was chosen for the one before it.
    func choose(_ item: ProjectWorkspace?, on computer: UUID) {
        let other = self.computer != computer || source?.id.key != item?.id.key
        if source != nil, other { (place, base, ticks) = (nil, nil, nil) }
        if goals.kind != .project || goals.other != nil || goals.want != nil && other {
            var goals = goals
            (goals.kind, goals.other, goals.want) = (.project, nil, nil)
            self.goals = goals
        }
        self.computer = computer
        source = item
        row = item.flatMap { $0.folder.utf8.elementsEqual($0.root.utf8) ? nil : $0 }
    }

    /// A project of the list that the address of a branch or a pull request
    /// led to: what is written starts in a new branch from that one, unless
    /// the project's folder stands on it already.
    func move(to item: ProjectWorkspace, about place: RepositoryPlace, on computer: UUID) {
        move(to: item, on: computer)
        guard let want = StartWant(place) else { return }
        goals.want = want
        if want.pull != nil {
            self.place = .main
        } else if let branch = want.branch {
            self.place = item.on == branch ? .folder : .from(branch)
        }
    }

    /// Something that the list does not have is chosen of Existing Project:
    /// a folder, a repository, one on its way. The words go along, and where
    /// there are none those that were left for it come.
    func choose(_ other: StartOther, on computer: UUID) {
        acted()
        (place, base, ticks) = (nil, nil, nil)
        var goals = goals
        (goals.kind, goals.other, goals.want) = (.project, other, nil)
        self.goals = goals
        self.computer = computer
        (source, row, note) = (nil, nil, nil)
        // A pull request is always gone on with in a branch of its own.
        if case .clone(let clone) = other, clone.place.pull != nil { place = .main }
        fetch()
    }

    /// Another way to begin is chosen, first on `computer`. What was written
    /// and chosen for each of them stays.
    func choose(kind: StartScene.Kind, on computer: UUID?) {
        guard sent == nil, goals.kind != kind else { return }
        acted()
        var goals = goals
        goals.kind = kind
        if kind == .new { goals.new.computer = goals.new.computer ?? computer }
        if kind == .none { goals.loose.computer = goals.loose.computer ?? computer }
        self.goals = goals
        fetch()
    }

    /// Another computer for a new project, or for work in none.
    func choose(computer: UUID) {
        acted()
        switch goals.kind {
        case .project: return
        case .new:
            // A folder was chosen on the one before it.
            if goals.new.computer != computer { goals.new.parent = nil }
            goals.new.computer = computer
        case .none: goals.loose = StartLoose(computer: computer)
        }
        fetch()
    }

    /// What a new project is called, as it is typed.
    func write(name: String) {
        guard sent == nil, name != goals.new.name else { return }
        goals.new.name = name
    }

    /// Where a new project's folder goes, or that of a clone: into `parent`,
    /// as `leaf`; nil: as its name is spelled.
    func put(in parent: String, leaf: String?) {
        acted()
        var goals = goals
        if goals.kind == .new {
            (goals.new.parent, goals.new.leaf) = (parent, leaf)
            // A path that was written whole has the name in it too.
            if goals.new.trimmed.isEmpty, let leaf { goals.new.name = leaf }
        } else if case .clone(var clone)? = goals.other {
            (clone.parent, clone.leaf) = (parent, leaf ?? clone.place.name)
            (clone.failed, clone.detail) = (nil, nil)
            goals.other = .clone(clone)
        }
        self.goals = goals
    }

    /// What a person called the folder of a new project, or of a clone.
    var leaf: String? { goals.kind == .new ? goals.new.leaf : goals.clone?.leaf }

    /// One's home folder is no project: work there is in none.
    func chooseLoose(on computer: UUID) {
        choose(kind: .none, on: computer)
        if goals.loose.computer != computer { choose(computer: computer) }
        choose(loose: nil)
    }

    /// Work in no project goes into this folder of the computer the page
    /// stands on; nil: the home folder.
    func choose(loose folder: String?, on computer: UUID? = nil) {
        acted()
        goals.loose = StartLoose(computer: computer ?? goals.loose.computer, folder: folder)
        fetch()
    }

    /// The names after "@" that are files where the words go now, and those
    /// that were some where they were to go before and are none here.
    func looked(up here: Set<String> = [], lost: [String]) {
        if !here.isSubset(of: filesNamed) {
            filesNamed.formUnion(here)
            keep()
        }
        if filesLost != lost { filesLost = lost }
    }

    /// New work is opened for `item`'s project, or for any of `computer`
    /// where none is named. Words written for another one stay with it: they
    /// go aside whole, and those that wait for this one are in the field
    /// again. Words no project was known for yet go with the page.
    func turn(to item: ProjectWorkspace?, on computer: UUID) {
        turn { ask in
            guard ask.goals.kind == .project, ask.host == computer else { return false }
            let root: String
            switch (ask.goals.other, ask.spot) {
            case (nil, .project(_, let its)): root = its
            // Written while it was still being cloned, or for its folder before
            // that was a project: for it all the same, once it is there.
            case (.coming(let coming)?, _):
                if let item, item.id.word == coming.id { return true }
                root = coming.folder
            case (.folder(let folder)?, _): root = folder.path
            default: return false
            }
            return item.map { $0.root.utf8.elementsEqual(root.utf8) } ?? (ask.goals.other == nil)
        }
    }

    /// The same for work in no project on `computer`: in the folder something
    /// is being written for there, else in the home folder; or in `folder`.
    func turn(toLooseOn computer: UUID, in folder: String? = nil) {
        turn { ask in
            guard case .loose(computer, let its) = ask.spot else { return false }
            return folder.map { $0 == its } ?? true
        }
        if case .loose(computer, let its) = ask.spot, !empty, folder == nil || folder == its { return }
        var goals = goals
        (goals.kind, goals.other, goals.want) = (.none, nil, nil)
        goals.loose = StartLoose(computer: computer, folder: folder.flatMap(\.nilIfEmpty))
        self.goals = goals
    }

    private func turn(_ its: (StartAsk) -> Bool) {
        let mine = ask
        if !empty, its(mine) { return join() }
        guard empty || mine.spot != .page else { return }
        let waiting = aside.last(where: its)?.spot
        guard !empty || waiting != nil else { return }
        bring(waiting, for: empty ? nil : mine)
    }

    /// What else was left for what the field's words are for comes before them.
    private func join() {
        let spot = ask.spot
        let more = aside.filter { $0.spot == spot && $0.reading == 0 }
        guard !more.isEmpty, again == nil, let all = StartAsk.joined(more + [ask]) else { return }
        aside.removeAll { one in more.contains { $0.id == one.id } }
        ask = here(all)
    }

    /// Where the page has no words, those that were left for what it stands on
    /// now are in the field again.
    private func fetch() {
        let spot = ask.spot
        guard empty, again == nil, sent == nil, aside.contains(where: { $0.spot == spot }) else { return }
        bring(spot, for: nil)
    }

    /// Puts `mine` aside, and all that waits for `spot` into the field. One
    /// whose files are still being read waits on: they find it by its name.
    private func bring(_ spot: StartSpot?, for mine: StartAsk?) {
        let last = aside.last { $0.spot == spot }?.id
        let back = aside.filter { $0.spot == spot && ($0.reading == 0 || $0.id == last) }
        var others = aside.filter { one in !back.contains { $0.id == one.id } }
        if let mine { others.append(mine) }
        ask = here(StartAsk.joined(back) ?? StartAsk())
        aside = others
    }

    /// An ask as it comes back to the page, which keeps what it has of the
    /// other ways to begin: that is newer.
    private func here(_ ask: StartAsk) -> StartAsk {
        var ask = ask
        let its = ask.goals
        ask.goals = goals
        (ask.goals.kind, ask.goals.other, ask.goals.want) = (its.kind, its.other, its.want)
        if its.kind == .new, !its.new.trimmed.isEmpty { ask.goals.new = its.new }
        if its.kind == .none { ask.goals.loose = its.loose }
        return ask
    }

    /// Another project is chosen on the page: the words in the field are for
    /// that one now; where there are none, those that wait for it come. A
    /// start that failed without any is given none.
    func move(to item: ProjectWorkspace?, on computer: UUID) {
        if empty, again == nil { turn(to: item, on: computer) }
        choose(item, on: computer)
        note = nil
    }

    /// The page shows its words for a project nobody chose, the one in front
    /// as it opened: from now on they are for that one, whatever comes in
    /// front meanwhile. So it is with what the project starts with, and with
    /// the computer of a new project and of work in none.
    func hold(_ now: StartNow) {
        guard sent == nil, now.known, !now.gone, let computer = now.computer else { return }
        quiet = true
        defer { quiet = false }
        switch goals.kind {
        case .new:
            if goals.new.computer != computer.id {
                goals.new.parent = now.goals.new.parent
                goals.new.computer = computer.id
            }
        case .none: if goals.loose.computer != computer.id { goals.loose.computer = computer.id }
        case .project where goals.other != nil:
            if self.computer != computer.id {
                goals.other = now.goals.other
                self.computer = computer.id
            }
        case .project:
            guard let source = now.source else { return }
            if self.computer != computer.id || self.source?.root.utf8.elementsEqual(source.root.utf8) != true {
                choose(source, on: computer.id)
            } else if self.source?.id != source.id {
                self.source = source
            }
        }
        // Where nothing was started yet it is the first agent offered, and
        // that can be another one once the plans are read.
        var last = now.last
        if !now.lacks, !last.agents.contains(now.agent) { last.agents.append(now.agent) }
        guard found != last else { return }
        found = last
        keep()
    }

    /// Where a file goes that is picked for the words in the field: with
    /// them, wherever they are once it was read.
    func target() -> FileTarget {
        acted()
        let id = id
        return FileTarget { [weak self] more in
            self?.change(id) { $0.reading += more }
        } add: { [weak self] file in
            self?.change(id) {
                $0.files.append(file)
                $0.missing = []
            }
        } failed: { [weak self] why in
            if self?.id == id { self?.problem = why }
        } unread: { [weak self] file in
            self?.unreadOf[id, default: []].append(file)
        }
    }

    /// One that was not read is tried once more.
    func readAgain(_ file: UnreadFile) {
        unread.removeAll { $0.id == file.id }
        problem = nil
        target().take([file.read])
    }

    /// The words go without the files still being read: those find them no more.
    func stopReading() {
        id = UUID()
        reading = 0
        acted()
    }

    /// The words `id` where they are by now: in the field, put aside, or
    /// with a start that failed.
    private func change(_ id: UUID, _ change: (inout StartAsk) -> Void) {
        if id == self.id {
            change(&ask)
        } else if let at = aside.firstIndex(where: { $0.id == id }) {
            change(&aside[at])
        } else if let start = unsent.first(where: { $0.ask.id == id }) {
            change(&start.ask)
        }
    }

    /// The work goes in the project's own folder, or on a new branch: from
    /// the one that was chosen for it before, else from the default one.
    func choose(folder: Bool) {
        if folder {
            if case .from? = place { base = place }
            place = .folder
        } else {
            place = base ?? .main
        }
    }

    /// Who does it. Another agent starts with its own model.
    func choose(agent: String) {
        if agent != self.agent { model = nil }
        self.agent = agent
    }

    /// Puts the words of a start that failed in the field, to be written
    /// anew. What was being written goes aside whole, and comes back once
    /// these are started or left.
    func put(_ start: Starting) {
        settle()
        if !ask.idle { aside.append(ask) }
        ask = here(start.ask)
        again = start
        problem = start.failure
        keep()
    }

    /// The page is left. A start that failed keeps what was written for it.
    func settle() {
        if let again {
            again.ask = ask
            self.again = nil
            next()
        } else if empty {
            next()
        }
        problem = nil
        keep()
    }

    /// Sent with `start`: the field is free, for what was put aside with all
    /// that was chosen for it. `noted`: the computer says what a start opens
    /// with, so an empty one opens with that.
    func went(_ start: Starting, noted: Bool) {
        again = nil
        used(by: start)
        unread = []
        if !next() { unchoose(noted: noted) }
        problem = nil
        dropKeyboard()
        sent = start
        unsent.append(start)
        acted()
    }

    /// What a start makes, clones or adds it does once: the name is used up,
    /// and the next one is for what is there by then.
    private func used(by start: Starting) {
        note = nil
        guard start.order.begin != nil else { return }
        // A branch or a pull request of a project that stays chosen.
        let listed = goals.kind == .project && goals.other == nil
        made(in: listed ? source : nil, on: start.order.computer)
    }

    /// The key that `order` is asked under: the same for as long as nobody
    /// answered it.
    func key(for order: BeginOrder) -> String {
        if let unanswered, unanswered.order == order { return unanswered.key }
        let key = BeginOrder.key()
        unanswered = (order, key)
        return key
    }
    func answered() { unanswered = nil }

    /// A repository is on its way for the page, which stands on it.
    func follow(_ coming: StartComing) {
        let before = quiet
        quiet = true
        defer { quiet = before }
        goals.other = .coming(coming)
    }

    /// A clone ended without its folder: the page of that very one again, with
    /// the words that were written for it in the order they came, and what
    /// stands in the field after them.
    func takeBack(
        _ clone: StartClone, words: [String], files: [Attachment] = [], missing: [KeptFile] = [], on computer: UUID
    ) {
        let before = quiet
        quiet = true
        defer { quiet = before }
        var goals = goals
        (goals.kind, goals.other) = (.project, .clone(clone))
        self.goals = goals
        (self.computer, source, row, note) = (computer, nil, nil, nil)
        let all = (words + [self.words]).map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
        if !words.isEmpty { self.words = all.filter { !$0.isEmpty }.joined(separator: "\n\n") }
        self.files = files + self.files
        self.missing = missing + self.missing
    }

    /// What is written waits for what it is for, and the page is free.
    func leave() {
        guard !ask.idle else { return }
        aside.append(ask)
        ask = here(StartAsk())
    }

    /// With nothing written the page opens on what is in front: what was
    /// chosen of a new project, or of work in none, the last time is not meant.
    func open() {
        guard ask.idle else { return }
        let before = quiet
        quiet = true
        defer { quiet = before }
        (goals, note) = (StartGoals(), nil)
    }

    /// The page stands on `item` now, which was made, cloned or added there;
    /// nil: on what comes in front.
    func made(in item: ProjectWorkspace?, on computer: UUID, says note: StartScene.Note? = nil) {
        let before = quiet
        quiet = true
        defer { quiet = before }
        var goals = goals
        if goals.kind == .new { goals.new = StartNew(computer: goals.new.computer) }
        // What its address was about is chosen in it too, once.
        let want: StartWant? =
            if case .coming(let coming)? = goals.other, item != nil { StartWant(coming.clone.place) } else { nil }
        (goals.kind, goals.other, goals.want) = (.project, nil, want)
        self.goals = goals
        (self.computer, source, row) = (computer, item, nil)
        self.note = note.flatMap { note in item.map { ($0.root, note) } }
    }

    /// What was chosen for one start is that one's alone. A computer that
    /// notes none of it does not know the agent and the place: they stay.
    func unchoose(noted: Bool) {
        let before = quiet
        quiet = true
        defer { quiet = before }
        model = nil
        chat = nil
        base = nil
        ticks = nil
        guard noted else { return }
        agent = nil
        place = nil
    }

    /// What was chosen for another start is for this one, too.
    func choose(as before: StartAsk, place alike: Bool) {
        let was = quiet
        quiet = true
        defer { quiet = was }
        (agent, chat, model) = (before.agent, before.chat, before.model)
        if alike { (place, ticks) = (before.place, before.ticks) }
    }

    /// Words that went out and reached nobody: in the field again, or next
    /// in it where something else is being written, or its page is `open`
    /// for another project.
    func giveBack(_ ask: StartAsk, open: Bool) {
        let its = ask.source?.id.key == source?.id.key && ask.spot == self.ask.spot
        if empty, !open || its { self.ask = here(ask) } else { aside.append(ask) }
    }

    /// A start nobody had heard of is there after all: the words it went
    /// with are needed no more. Where they were changed since, or something
    /// else was chosen for them, they are the person's own, and stay, in the
    /// field or for it. Whether the field held them as they went, with its
    /// page waiting for what they started.
    func came(_ start: Starting, open: Bool) -> Bool {
        let went = start.order.ask
        guard again === start else {
            if start.ask.reading > 0 || !start.ask.same(as: went) { giveBack(start.ask, open: open) }
            return false
        }
        let same = reading == 0 && ask.same(as: went)
        again = nil
        problem = nil
        if same { next() }
        return same
    }

    /// What was put aside last; else an empty field for the same project.
    @discardableResult private func next() -> Bool {
        aside.removeAll(where: \.idle)
        if let last = aside.popLast() {
            ask = here(last)
            return true
        }
        let before = quiet
        quiet = true
        defer { quiet = before }
        id = UUID()
        words = ""
        files = []
        missing = []
        reading = 0
        found = nil
        return false
    }

    /// The words of a start are still on their way: a chat's with pictures
    /// go once it is there.
    func holds(_ start: Starting) -> Bool { unsent.contains { $0 === start } }

    /// What a start came to is known, or that it is not: that is kept too.
    func told() { keep() }

    /// A start that is there, or was given up in the list: its words are
    /// kept no longer. Given up while they are written anew, they stay in the field.
    func done(_ start: Starting) {
        unsent.removeAll { $0 === start }
        if again === start { again = nil }
        keep()
    }

    // MARK: Kept while the app is closed

    /// The starts not known to have come about, whose words a closed app
    /// would lose.
    private var unsent = [Starting]() { didSet { keep() } }
    static let key = "start-words"
    /// Each window keeps its own words, under a name of its own.
    private let window = UUID().uuidString
    private var keeps = false
    /// When something was last written here.
    @ObservationIgnored private var at = Date.distantPast

    private struct Kept: Codable {
        let at: Date
        let words: [KeptWords]
    }

    /// What was written in windows that are gone by now, the last time the
    /// app ran or since: the last of it in the field. The starts nobody saw
    /// the end of are returned, for the list. The words of the `others`
    /// that are open stay theirs.
    func restore(beside others: [StartDraft] = []) -> [Starting] {
        var all = UserDefaults.standard.dictionary(forKey: Self.key) ?? [:]
        var kept = [Kept]()
        var left = [String]()
        for (window, data) in all where !others.contains(where: { $0.window == window }) {
            guard let data = data as? Data, let one = try? JSONDecoder().decode(Kept.self, from: data) else { continue }
            kept.append(one)
            all[window] = nil
            left.append(window)
        }
        UserDefaults.standard.set(all, forKey: Self.key)
        kept.sort { $0.at < $1.at }
        at = kept.last?.at ?? at
        let words = kept.flatMap(\.words)
        let mine = Self.key + window
        let starts = words.map { $0.start(for: mine) }
        var asks = zip(words, starts).filter { $1 == nil }.map { $0.0.ask.ask(for: mine) }
        if empty, let last = asks.popLast() { ask = last }
        aside = asks + aside
        unsent = starts.compactMap { $0 }
        keeps = true
        keep()
        for window in left { KeptFiles.hold([], for: Self.key + window) }
        return unsent
    }

    /// The window is closed: its words wait for the next one that opens.
    func close() {
        talk.stop()
        keeps = false
    }

    /// The names under which starts may still come up in a project whose
    /// windows are gone, beside the `open` ones.
    static func names(waitingOn computer: UUID, in root: String, beside open: [StartDraft]) -> Set<String> {
        let all = UserDefaults.standard.dictionary(forKey: key) ?? [:]
        let kept = all.filter { window, _ in !open.contains { $0.window == window } }.values.compactMap {
            ($0 as? Data).flatMap { try? JSONDecoder().decode(Kept.self, from: $0) }
        }
        return Set(
            kept.flatMap(\.words).compactMap { $0.start() }.filter {
                $0.unsure && $0.order.computer == computer && $0.order.source.root == root
            }.compactMap { $0.called?.lowercased() })
    }

    private func wrote() {
        let begun = !empty
        if begun != self.begun { self.begun = begun }
    }

    /// Another letter was written, or the caret went elsewhere. `known`: what the words may name; `goesOn`: whether
    /// something has these in its name, or is on its way.
    func names(_ known: FieldNames, goesOn: (String) -> Bool) {
        let place = FieldPlace(words, caret).marked
        asking.follow(words, at: place.isEmpty ? place.lowerBound : nil, names: known, goesOn: goesOn)
        let mention = asking.now.flatMap { $0.sort == .name ? $0 : nil }
        if mention != self.mention { self.mention = mention }
    }

    /// The list for the file being named was closed: that word stays as it is.
    func shutMention() {
        asking.close(in: words)
        mention = nil
    }

    /// What was chosen for it, and one writes on behind that.
    func mention(_ row: FieldSuggestions.Row) {
        guard let mention, sent == nil else { return }
        let edit = mention.put(row.puts ?? FieldNames.at(row.name), in: words)
        write(edit.applied(to: words), for: id)
        caret = TextSelection(caret: edit.caret, in: words)
    }

    private func changed() {
        if problem != nil { problem = nil }
        if !quiet {
            at = .now
            acted()
        }
        keep()
    }

    private func keep() {
        guard keeps else { return }
        var asks: [(ask: StartAsk, start: Starting?)] = unsent.map { ($0 === again ? ask : $0.ask, $0) }
        asks += aside.map { ($0, nil) }
        asks.removeAll { $0.ask.missing.isEmpty && $0.ask.files.isEmpty && $0.ask.idle }
        // What is chosen on the page stays with it also before a word is written.
        if again == nil, !ask.empty || !missing.isEmpty || goals.holds { asks.append((ask, nil)) }
        let kept = asks.map { KeptWords($0.ask, sent: $0.start) }
        var all = UserDefaults.standard.dictionary(forKey: Self.key) ?? [:]
        all[window] = kept.isEmpty ? nil : try? JSONEncoder().encode(Kept(at: at, words: kept))
        UserDefaults.standard.set(all.isEmpty ? nil : all, forKey: Self.key)
        KeptFiles.hold(asks.flatMap { [$0.ask.files, $0.start?.order.files ?? []] }, for: Self.key + window)
    }
}

/// Words as they are kept while the app is closed, with the project they
/// are for and what was chosen for them.
private struct KeptAsk: Codable {
    let words: String
    let files: [KeptFile]?
    let computer: UUID?
    let source, row: Data?
    let agent: String?
    let chat: Bool?
    let model: ModelSelection?
    let place: StartPlace?
    let ticks: StartTicks?
    let found: StartDraft.Found?
    let goals: StartGoals?
    let filesNamed: Set<String>?

    init(_ ask: StartAsk) {
        words = ask.words
        files = ask.missing + ask.files.map(KeptFile.init)
        computer = ask.computer
        source = ask.source?.kept
        row = ask.row?.kept
        agent = ask.agent
        chat = ask.chat
        model = ask.model
        place = ask.place
        ticks = ask.ticks
        found = ask.found
        goals = ask.goals
        filesNamed = ask.filesNamed.isEmpty ? nil : ask.filesNamed
    }

    /// With its files, where `window` takes it over.
    @MainActor func ask(for window: String? = nil) -> StartAsk {
        let read = window.map { KeptFiles.read(files ?? [], for: $0) }
        return StartAsk(
            words: words, files: read?.there ?? [], missing: read?.missing ?? [], computer: computer,
            source: source.flatMap(ProjectWorkspace.init(kept:)), row: row.flatMap(ProjectWorkspace.init(kept:)),
            agent: agent, chat: chat, model: model, place: place, ticks: ticks, found: found,
            goals: goals ?? StartGoals(), filesNamed: filesNamed ?? [])
    }
}

/// What is kept of new work: words not sent yet; or those of a start not
/// known to have come about, as they are now and as it went out.
private struct KeptWords: Codable {
    let ask: KeptAsk
    let sent: Sent?

    struct Sent: Codable {
        let ask: KeptAsk
        let agent: String
        let chat, apart: Bool
        let called: String?
        let asked: Date
        let before: Set<String>
        /// What stopped it; nil where nobody knows whether it came about.
        let failure: String?
        /// Of one that makes, clones or adds its folder first: what the
        /// computer was asked, and under which key.
        let begin: BeginOrder?
        let key: String?
        let begun: Bool?
    }

    @MainActor init(_ ask: StartAsk, sent start: Starting? = nil) {
        self.ask = KeptAsk(ask)
        sent = start.map {
            Sent(
                ask: KeptAsk($0.order.ask), agent: $0.order.agent, chat: $0.order.chat, apart: $0.order.byLine,
                called: $0.called, asked: $0.asked, before: $0.before, failure: $0.unsure ? nil : $0.failure,
                begin: $0.order.begin, key: $0.key, begun: $0.begun)
        }
    }

    /// One the app was closed over may have started all the same, unless
    /// the computer was not asked for it yet: then its words were never sent.
    @MainActor func start(for window: String? = nil) -> Starting? {
        guard let sent, sent.called != nil || sent.failure != nil || sent.key != nil else { return nil }
        let went = sent.ask.ask(for: window)
        let begins = sent.begin.flatMap { ProjectWorkspace(awaiting: $0.folder, named: $0.title) }
        guard let computer = went.host, let source = begins ?? went.source else { return nil }
        var order = StartOrder(
            computer: computer, source: source, ask: went, agent: sent.agent, chat: sent.chat,
            place: went.place ?? .folder, tasks: true, apart: sent.apart)
        order.begin = sent.begin
        let start = Starting(order, before: sent.before)
        start.key = sent.key
        start.begun = sent.begun == true
        start.ask = ask.ask(for: window)
        start.called = sent.called
        start.asked = sent.asked
        start.unsure = sent.failure == nil
        start.failure = sent.failure ?? StartUnsure.words
        return start
    }
}

/// One start, as it was asked for.
struct StartOrder {
    let computer: UUID
    let source: ProjectWorkspace
    /// What was written and chosen for it.
    let ask: StartAsk
    /// Who starts in the place of the one chosen, whose plan is used up.
    var standIn: StandIn?
    var words: String { ask.words }
    /// Pictures and files that go with the words.
    var files: [Attachment] { ask.files }
    let agent: String
    /// The agent as a chat, where the computer can.
    var chat = false
    /// The profile `agent` names (0.25), and what its start says of the
    /// model and effort: `--model M --effort E`, and what is cleared first.
    var profile: AgentProfile?
    var choice = [String]()
    let place: StartPlace
    /// The computer takes a first message for an agent.
    let tasks: Bool
    /// The app was closed over it: its words go no further by themselves.
    var apart = false
    /// The folder is made, cloned or added first, and all of it is asked at
    /// once: `source` stands for the project it will be.
    var begin: BeginOrder?
    /// The folder of work in no project, which `source` stands for.
    var loose: String?
    /// An agent is started with no more words than this, in bytes.
    static let longest = 16 << 10
    /// The words are the first message of an agent; else they name the workspace.
    var asks: Bool { tasks && !agent.isEmpty }
    var task: Bool { asks && !ask.empty }
    /// Nothing is written, and its folder is there already: a Terminal or an
    /// agent in a tab of it, and no work of its own, which would have no name.
    var tab: Bool { begin == nil && loose == nil && ask.empty && (place == .folder || place == .row) }
    /// A chat gets the pictures with its first message, once it is there,
    /// as its composer sends them (the window's `by_line`); so it gets words
    /// too long to be started with.
    var byLine: Bool {
        begin == nil && task && program.hasPrefix("chat:")
            && (apart || !files.isEmpty || words.utf8.count > Self.longest)
    }
    /// What the computer is told to start: `chat:claude` for a chat.
    var program: String { profile.map { AgentStarts.program($0, chat: chat) } ?? Self.program(agent, chat: chat) }
    static func program(_ agent: String, chat: Bool) -> String {
        chat && !agent.isEmpty ? "chat:" + AgentName.chatName(agent) : agent
    }

    /// What it is called before the computer says so: the same rule names
    /// it there.
    var name: String { Self.name(words) }
    static func name(_ words: String) -> String {
        let words = ChatPastedKeys.bare(words)
        return words.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? "Workspace" : WorkspaceTitle.firstLine(words)
    }
}

/// A workspace on its way, standing in the list until the list has it.
@MainActor @Observable
final class Starting: Identifiable {
    let id = UUID()
    let order: StartOrder
    /// What is put back in the field where it failed: as it was sent, or as
    /// it was changed there since.
    var ask: StartAsk
    var name: String { StartOrder.name(ask.words) }
    /// When it was sent.
    let began = Date.now
    /// The Terminal it opened, until the list has its workspace.
    var made: TerminalID?
    /// Under which key the computer is asked for one that makes, clones or
    /// adds its folder first: the same once more does nothing twice.
    var key: String?
    /// The keys that its first message has places for.
    @ObservationIgnored let keys: StartKeys?
    /// The computer said that it has the order.
    var begun = false
    var failure: String?
    /// No answer came to it: it may have started all the same.
    var unsure = false
    /// Its page did not wait for it (`StartStays`).
    var stays = false
    /// The name the computer was last asked for, by which it is known again
    /// in the list: no other start in the project is sent with it. nil until
    /// the computer is asked.
    var called: String?
    /// When that was.
    var asked = Date.now
    /// The workspaces the computer had when it was sent.
    let before: Set<String>
    /// It was found in the list, where no answer to it came.
    var found = false
    /// Told once the computer's list says what became of an unsure one: the
    /// Terminal it started, or nil where it did not start.
    @ObservationIgnored var came: ((TerminalID?) -> Void)?

    init(_ order: StartOrder, before: Set<String> = [], keys: StartKeys? = nil) {
        self.order = order
        ask = order.ask
        self.before = before
        self.keys = keys
    }

    /// As long as a computer is at one start at most, a fetch and a large
    /// checkout with it. What it does not list by then did not start.
    static let longest: TimeInterval = 240
    var late: Bool { Date.now.timeIntervalSince(asked) > Self.longest }

    /// It may still come up in the list under its name.
    var waits: Bool { made == nil && (failure == nil || unsure && !late) }

    /// Files alone go under a name that anyone gives: nothing in the list is
    /// taken for them.
    var named: Bool {
        order.files.isEmpty || !order.words.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    /// What it started, as the computer lists it: a workspace of the project
    /// that is new since, called just as was asked.
    func listed(in catalog: ProjectCatalog) -> ProjectWorkspace? {
        guard named, let name = called?.lowercased() else { return nil }
        return catalog.workspaces.first {
            $0.root.utf8.elementsEqual(order.source.root.utf8) && !before.contains($0.id.word)
                && $0.name.lowercased() == name
        }
    }

    /// The computer told its list: what became of a start no answer came to.
    func look(in catalog: ProjectCatalog) {
        let item = listed(in: catalog)
        if let terminal = item?.terminals.first {
            came?(terminal)
        } else if item == nil, named, late {
            came?(nil)
        }
    }
}

/// It went out, and no answer came: only the computer's list tells whether
/// it started.
struct StartUnsure: Error {
    static var words: String {
        String(
            localized: "The computer did not say whether it started. Look in the list before you send it again.")
    }
    /// Said once the list has not had it for long enough.
    static var never: String { String(localized: "It did not start: the connection was lost.") }
}

/// A branch as the place something starts from: "from main" in English, and
/// in Turkish its name with the ending that says so, "main’den". The ending
/// follows the name's last sound as it is read. So it is with the branch
/// something stands on: "on main", "main’de".
enum BranchWords {
    static func from(_ name: String, bundle: Bundle = .main) -> String {
        turkish(bundle) ? name + "’" + ending(name) : name
    }

    static func on(_ name: String, bundle: Bundle = .main) -> String {
        // -de beside -den, -ta beside -tan.
        turkish(bundle) ? name + "’" + ending(name).dropLast() : name
    }

    static func turkish(_ bundle: Bundle) -> Bool {
        bundle.preferredLocalizations.first == "tr" || bundle.bundlePath.hasSuffix("/tr.lproj")
    }

    /// Those that are not read as they are written.
    private static let read = ["mac": "mek", "iphone": "ayfon", "ipad": "ayped"]

    /// What the ending goes by: the vowel read last, whether it is one of the
    /// back of the mouth, whether the name ends in one, and whether in a hard
    /// sound.
    private static func sound(_ name: String) -> (back: Bool, open: Bool, hard: Bool) {
        // Its last word is what is heard before the ending.
        let written = String(name.lowercased().split { !$0.isLetter && !$0.isNumber }.last ?? "")
        let word = read[written] ?? written
        guard let last = word.last else { return (false, false, false) }
        if last.isNumber {
            // As its number is read: "bir", "üç", "on", "kırk".
            let digits = word.reversed().prefix { $0.isNumber }
            let zeros = digits.prefix { $0 == "0" }.count
            if zeros > 1 { return (false, false, false) }
            if zeros == 1, let ten = digits.dropFirst().first {
                return ("13469".contains(ten), "25".contains(ten), "467".contains(ten))
            }
            return ("069".contains(last), "267".contains(last), "345".contains(last))
        }
        // Letters no vowel is among are read one by one, each ending in e.
        let letters = word.reversed().prefix { $0.isLetter }
        guard let vowel = letters.first(where: "aeıioöuüâîû".contains) else { return (false, true, false) }
        return ("aıouâû".contains(vowel), vowel == last, "fstkçşhpcxq".contains(last))
    }

    /// -den after e, i, ö, ü and -dan after a, ı, o, u; -ten and -tan where a
    /// hard sound ends the name.
    static func ending(_ name: String) -> String {
        let sound = sound(name)
        return (sound.hard ? "t" : "d") + (sound.back ? "an" : "en")
    }

    /// -e and -a, with a y before them where a vowel ends the name.
    static func towards(_ name: String) -> String {
        let sound = sound(name)
        return (sound.open ? "y" : "") + (sound.back ? "a" : "e")
    }
}

/// The host's rule for a workspace named after its task (`names.rs`).
enum WorkspaceTitle {
    /// Words that only lead on to the next one.
    private static let leading: Set<String> = [
        "a", "an", "the", "of", "for", "to", "in", "on", "at", "by", "and", "or", "with", "from", "into", "so", "that",
        "then", "is", "as", "if", "ve", "ile", "için", "bir", "bu",
    ]

    /// Without what stands before something that is to come.
    private static func ended(_ title: some StringProtocol) -> String {
        var title = String(title)
        while let last = title.last, " ,;:-–—(".contains(last) { title.removeLast() }
        return title
    }

    /// Whether a word ends its sentence: not "e.g.", "v1.2." or an initial.
    private static func ends(_ word: some StringProtocol) -> Bool {
        word.last.map(".!?".contains) == true && word.count > 3 && !word.dropLast().contains(".")
    }

    /// Where the outermost bracket is that never closes.
    private static func opened(_ title: String) -> String.Index? {
        var open = [String.Index]()
        for at in title.indices {
            if "([{".contains(title[at]) { open.append(at) } else if ")]}".contains(title[at]) { _ = open.popLast() }
        }
        return open.first
    }

    private static func width(_ cluster: Character) -> Int {
        cluster.unicodeScalars.contains {
            $0.properties.isEmojiPresentation || (0x1100...0x115F).contains($0.value)
                || (0x2E80...0xA4CF).contains($0.value) || (0xAC00...0xD7A3).contains($0.value)
                || (0xF900...0xFAFF).contains($0.value) || (0xFF00...0xFF60).contains($0.value)
        } ? 2 : 1
    }

    static func firstLine(_ task: String) -> String {
        let line =
            // By scalar: "\r\n" is one Character, which no set of single ones holds.
            task.split(whereSeparator: {
                $0.unicodeScalars.contains { [0x0A, 0x0D, 0x2028, 0x2029].contains($0.value) }
            })
            .first { !$0.trimmingCharacters(in: .whitespaces).isEmpty } ?? ""
        let text = String(
            line.unicodeScalars.filter {
                $0.properties.isWhitespace
                    || $0.properties.generalCategory != .control && !(0x202A...0x202E).contains($0.value)
                        && !(0x2066...0x2069).contains($0.value)
            }.map(Character.init))
        var title = ""
        var columns = 0
        let all = text.split(whereSeparator: \.isWhitespace)
        words: for (at, word) in all.enumerated() {
            let before = title.utf8.count
            if before > 0 {
                title += " "
                columns += 1
            }
            for cluster in word {
                columns += width(cluster)
                if columns > 36 || title.utf8.count + String(cluster).utf8.count > 58 {
                    if before > 0 { title = String(decoding: title.utf8.prefix(before), as: UTF8.self) }
                    // Nor does one end inside what stood in brackets.
                    if let open = opened(title), title[..<open].contains(" ") { title = String(title[..<open]) }
                    // A name cut after "for the" reads as if it went on.
                    title = ended(title)
                    while let space = title.lastIndex(of: " "), title[..<space].contains(" "),
                        leading.contains(title[title.index(after: space)...].lowercased())
                    {
                        title = ended(title[..<space])
                    }
                    break words
                }
                title.append(cluster)
            }
            // The first sentence names the work, what follows explains it.
            if before > 0, ends(word), at + 1 < all.count, all[at + 1].first?.isUppercase == true { break }
        }
        title = ended(title)
        if let last = title.split(separator: " ").last, ends(last) {
            while title.last == "." { title.removeLast() }
        }
        return title.contains(where: { $0.isLetter || $0.isNumber }) ? title : "Task"
    }

    /// The names to try for new work, one after the other, until one is
    /// free. A branch stays when its workspace goes, and the list does not
    /// know of it: past the first few they lie further and further apart.
    static func names(_ words: String, used: Set<String>) -> [String] {
        let empty = words.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        let base = empty ? "Workspace" : firstLine(words)
        var names = [String]()
        var number = 1
        while names.count < 20 {
            let name = number == 1 && !empty ? base : base + " \(number)"
            if !used.contains(name.lowercased()) { names.append(name) }
            number += names.count < 4 ? 1 : number
        }
        return names
    }
}

/// What new work would start now: what was chosen for it, and where nothing
/// was, what the project and its computer start with.
@MainActor
struct StartNow {
    let fleet: Fleet
    /// The conversation that goes on in what is chosen, in place of new work.
    let turning: Turning?
    /// What is chosen, on the page it is chosen on.
    let draft: StartDraft
    /// The computer it starts on, reached or not.
    let computer: Computer?
    /// The project it starts in, as its computer lists it now: what a
    /// computer named before the connection was lost, it no longer knows by
    /// that name. The one it last told of stands while it cannot be asked.
    let source: ProjectWorkspace?
    /// What something is written for is no longer on the computer, or that
    /// computer was taken away.
    let vanished: StartScene.Gone?
    var gone: Bool { vanished != nil }
    /// Which of the three ways it begins, with what each of them has.
    let goals: StartGoals
    /// What the project starts with where nothing is chosen, as the page
    /// shows it.
    let last: StartDraft.Found
    /// The agent chosen, a profile's id where the computer has profiles; ""
    /// for a Terminal only.
    let agent: String
    let profile: AgentProfile?
    /// Who was chosen is not on this computer: nobody starts in their place.
    let lacks: Bool

    init(_ fleet: Fleet, turning: Turning? = nil) {
        self.fleet = fleet
        let turning = turning ?? fleet.turns
        let draft = turning?.draft ?? fleet.startDraft
        (self.turning, self.draft) = (turning, draft)
        // A conversation stays on its computer.
        let able = fleet.startComputers.filter { turning == nil || $0.id == turning?.computer }
        // Sent, it is what was sent: what comes next in the field is hidden.
        let sent = draft.sent?.order
        let told = sent?.ask.goals ?? draft.goals
        let wanted = sent?.computer ?? told.computer(draft.computer)
        let computer = able.first { $0.id == wanted } ?? able.first { $0 === fleet.current } ?? able.first
        self.computer = computer
        // The one it was chosen on was taken off this device: here is another.
        let strange = wanted != nil && computer.map { $0.id != wanted } == true
        let goals = strange ? told.elsewhere : told
        self.goals = goals
        guard let computer else {
            source = nil
            vanished = nil
            lacks = false
            last = .init(computer: UUID(), root: nil, agents: [], chat: true, place: nil)
            agent = draft.agent ?? ""
            profile = nil
            return
        }
        let projects = computer.projects
        let its = wanted == nil || wanted == computer.id
        // A new project, work in none and what is not in the list have none.
        let listing = goals.kind == .project && goals.other == nil
        let chosen = listing && (its || sent != nil || draft.begun) ? sent?.source ?? draft.source : nil
        let listed = chosen.flatMap { !its ? nil : projects.catalog == nil ? $0 : projects.now($0) }
        // Never another one in its place while there are words for it.
        let gone = sent == nil && chosen != nil && listed == nil && draft.begun
        // Nor another one's folder in the place of its own.
        let bound = strange && sent == nil ? goals.bound : nil
        vanished =
            bound.map { .computer(of: $0) }
            ?? (gone ? chosen : nil).map { its ? .list(of: $0.project) : .computer(of: $0.project) }
        // For a conversation none is made up either.
        let first = turning == nil ? projects.start(beside: computer.selected) : nil
        let source = !listing ? nil : listed ?? (gone || sent != nil ? chosen : first)
        self.source = source
        let found = draft.begun ? draft.found : nil
        let last =
            found.flatMap { $0.computer == computer.id && $0.root == source?.root ? $0 : nil }
            ?? StartDraft.Found(of: source, on: computer, in: fleet)
        self.last = last
        guard projects.catalog != nil else {
            agent = draft.agent ?? ""
            profile = nil
            lacks = false
            return
        }
        let profiles = computer.agentProfiles
        let there = profiles?.map(\.id) ?? computer.installedAgents
        let offered =
            profiles?.filter { !$0.hidden && computer.plans[$0.id]?.problem != .signedOut }.map(\.id)
            ?? computer.installedAgents
        let asked = sent?.agent ?? draft.agent
        let own = asked.flatMap { Self.account(for: $0, there: there, offered: offered) }
        lacks = sent == nil && asked != nil && own == nil && !there.isEmpty
        let agent =
            own ?? (lacks ? asked : nil) ?? Self.agent(of: last.agents, there: there, offered: offered)
        self.agent = agent
        profile = profiles?.first { $0.id == agent }
    }

    /// The computer has told what it has.
    var known: Bool { computer?.projects.catalog != nil }
    /// It is reached, and has not told its projects yet.
    var waits: Bool { computer.map { $0.online && $0.projects.awaited } ?? false }
    /// The computer takes a first message for an agent.
    var tasks: Bool { computer?.projects.catalog?.workspaceTasks == true }

    /// The first of what was chosen or what the project starts with that is
    /// still there; where there is none, the first agent offered.
    static func agent(of last: [String?], there: [String], offered: [String]) -> String {
        last.lazy.compactMap { $0 }.first { $0.isEmpty || there.contains($0) } ?? offered.first ?? there.first ?? ""
    }

    /// The one that was chosen as this computer has it: an account is one
    /// computer's, elsewhere another of its agent stands for it. nil: that
    /// agent is not here.
    static func account(for id: String, there: [String], offered: [String]) -> String? {
        if id.isEmpty || there.contains(id) { return id }
        return (offered + there).first { program(of: $0) == program(of: id) }
    }
    private static func program(of id: String) -> String { String(id.prefix { $0 != "@" }) }

    /// The agent's program: claude, codex…
    var program: String { profile?.agent ?? Self.program(of: agent) }
    var title: String { profile?.title ?? AgentName.title(program) }
    var canChat: Bool { computer?.canChat(program) == true }
    var chat: Bool { canChat && (draft.chat ?? last.chat) }

    /// The model and effort the agent starts with here: the profile's own,
    /// until one is chosen for it.
    var choice: ModelSelection { (draft.agent == agent ? draft.model : nil) ?? own }
    var own: ModelSelection { profile.map { AgentStarts.own($0, models: true) } ?? ModelSelection() }
    /// The commands of its agent go without the project's variables as it
    /// starts here, and would have them in a chat. A Codex told an effort
    /// runs them by itself, and has them.
    var withheld: Bool {
        guard canChat, !chat, choice.effort.isEmpty, let profile, let told = draft.withheld else { return false }
        return told.computer == computer?.id && told.root == source?.root && told.from.contains(profile.id)
    }
    /// Who starts in its place, as its plan is used up.
    var standIn: StandIn? { profile.flatMap { computer?.standIn(for: $0) } }

    // MARK: Where

    /// The branches of the project, once they were read.
    var branches: StartDraft.Branches? {
        guard let source, let read = draft.branches, read.computer == computer?.id, read.source == source.id.key else {
            return nil
        }
        return read
    }
    /// The repositories the project is told to have; none where it is one.
    var repositories: [Data] {
        guard let computer, let source else { return [] }
        return computer.projects.projectRepositories(of: source).map(\.id.key)
    }
    /// The project's repositories, where it has several, each with where a
    /// new branch would start in it now.
    var several: StartSeveral? {
        guard let computer, let source, let branches else { return nil }
        return StartSeveral(
            branches, of: source, in: computer.projects.group(of: source.root)?.primary, ticks: draft.ticks,
            place: draft.place)
    }
    /// The project has branches to start from: it is in Git, or its
    /// repositories are, with a commit.
    var git: Bool { source?.holdsGit == true && branches?.bases.isEmpty != true && several?.stuck != true }
    /// The branch new work starts from where none is chosen. The computer
    /// marks it where another one is checked out in the project's folder;
    /// else it is that one, the first it lists.
    var defaultBase: WorkspaceBase? { branches.flatMap { $0.bases.first(where: \.main) ?? $0.bases.first } }
    var defaultBranch: String? {
        defaultBase.map { $0.name.hasPrefix("origin/") ? String($0.name.dropFirst(7)) : $0.name }
    }
    /// The workspace of the project's own folder: the row new work is opened
    /// from can be a branch's, which has a folder of its own. nil where the
    /// list has the project by its branches alone.
    var home: ProjectWorkspace? {
        guard let computer, let source, !source.folder.utf8.elementsEqual(source.root.utf8) else { return source }
        let first = computer.projects.groups.first { $0.id == Data(source.root.utf8) }?.primary
        return first.flatMap { $0.folder.utf8.elementsEqual($0.root.utf8) ? $0 : nil }
    }
    /// The computer lets several workspaces use the project's own folder:
    /// one of before 0.16 keeps one to a folder.
    var sharesFolder: Bool { computer?.projects.older == false }
    /// The Terminals open in the project's own folder that have no row in
    /// the list.
    var open: [ListComputer.Plain] {
        guard let computer, let home, let row = computer.projects.row(of: home.id.word) else { return [] }
        return computer.listing.plain(in: row)
    }
    /// The work whose folder is chosen, as long as the computer has it.
    var row: ProjectWorkspace? {
        guard draft.place == .row, let row = draft.row, let source, source.id.key == row.id.key else { return nil }
        return source
    }
    /// As chosen here, else where the project's work goes by itself; on a
    /// computer that never said, a new branch from the default one.
    var place: StartPlace {
        if goals.kind != .project || goals.other != nil { return awaitedPlace }
        if row != nil { return .row }
        guard git else { return .folder }
        let chosen = draft.place == .row ? nil : draft.place
        // A conversation goes on in the project itself where nothing else is chosen.
        let place = chosen ?? (turning == nil ? last.place : .folder) ?? .main
        return place == .folder && !sharesFolder ? .main : place
    }

    /// What "@" names files of, that in which its agent starts first: of the
    /// folders the work goes in, as they are, or of the branch it starts from
    /// in each. nil as long as that is not known.
    var files: [StartFiles]? {
        guard let source else { return nil }
        let place = place
        if place == .row || place == .folder {
            let folder = row ?? home ?? source
            let others = folder.repos.filter { $0.id != folder.id && !$0.isMissing }
            return [StartFiles(id: folder.id)] + others.map { StartFiles(id: $0.id, at: $0.at) }
        }
        if let several { return several.files(in: source.id) }
        var base = defaultBase
        if case .from(let name) = place { base = branches?.bases.named(name) }
        guard let base else { return nil }
        // In a folder without Git what lies beside its one repository goes along.
        guard !source.isGit, source.repos.count == 1, let only = source.repos.first else {
            return [StartFiles(id: source.id, key: base.id)]
        }
        let at = branches?.repos.first?.at.nilIfEmpty ?? only.at
        return [StartFiles(id: source.id), StartFiles(id: only.id, at: at, key: base.id)]
    }

    // MARK: Whether it can start

    /// Why it cannot go as it is written: no agent is there to take the files,
    /// or it is more than one is started with.
    var stays: String? {
        guard let computer, known, !gone else { return nil }
        if !draft.files.isEmpty {
            if agent.isEmpty { return String(localized: "Choose an agent for the files to go to.") }
            if !tasks {
                return String(
                    localized: "Update Moonship on \(fleet.computerName(computer)) to start its agents with files.")
            }
        }
        if let keys = staysForKeys { return keys }
        if draft.long, asks, !chat, !lacks {
            return canChat
                ? String(localized: "That is too long for a first message. Shorten it, or start it as a chat.")
                : String(localized: "That is too long for a first message. Shorten it.")
        }
        return nil
    }

    /// What it stays for is its computer's Moonship, which is to be updated.
    var outdated: Bool { !gone && !draft.files.isEmpty && !agent.isEmpty && !tasks }

    /// The words are the first message of an agent; else they name the workspace.
    var asks: Bool { !agent.isEmpty && tasks }

    /// What a tab opened from the page goes by, on its computer.
    static let tab = "new-work"
    /// A tab for what is chosen here is being opened.
    var opening: Bool { computer.map { $0.workspaceOpening != nil && $0.opens == Self.tab } ?? false }

    /// It can be sent, or what it says be done. A chat begins with words; a
    /// Terminal needs none.
    var ready: Bool {
        guard let computer, computer.canInteract, computer.bridge != nil, source != nil || awaited != nil, known,
            stays == nil, draft.reading == 0, !opening, draft.making == nil
        else { return false }
        let scene = scene
        return scene.step == nil && !(scene.verb.starts && chat && asks && draft.empty)
    }

    /// The start as the computer is asked for it.
    var order: StartOrder? {
        guard let computer, let source = source ?? awaited else { return nil }
        var ask = draft.ask
        ask.goals = goals
        switch goals.kind {
        case .project: ask.computer = computer.id
        case .new: ask.goals.new.computer = computer.id
        case .none: ask.goals.loose.computer = computer.id
        }
        ask.source = self.source
        ask.agent = agent
        ask.model = draft.agent == agent ? draft.model : nil
        if canChat { ask.chat = chat }
        // Of several repositories each says for itself where its branch starts.
        let several = [.folder, .row].contains(self.place) || self.source == nil ? nil : several
        let place = several == nil ? self.place : .main
        ask.place = git || row != nil || self.source == nil ? place : nil
        if let several {
            // The next work is made in the same ones as this; of what goes on
            // from a work only where they were chosen here.
            let own = source.folder.utf8.elementsEqual(source.root.utf8)
            ask.ticks = several.asked(named: own || draft.ticks?.on != nil)
        }
        let standIn = standIn
        let starts = standIn?.profile ?? profile
        var order = StartOrder(
            computer: computer.id, source: place == .folder ? home ?? source : source, ask: ask, standIn: standIn,
            agent: starts?.id ?? agent, chat: chat && computer.canChat(starts?.agent ?? program), place: place,
            tasks: tasks)
        // Through the profile: the model and effort only where they were
        // changed here, as the options of "+" say them, and only for an
        // agent they are of.
        if let starts {
            order.profile = starts
            let chosen = starts.agent == program ? ask.model : nil
            order.choice = AgentStarts.choice(
                starts, chosen: chosen ?? AgentStarts.own(starts, models: true),
                models: computer.modelLists[starts.agent].map { !$0.isEmpty } ?? true)
        }
        order.begin = begin(order)
        if goals.kind == .none { order.loose = goals.loose.folder ?? places?.home ?? "" }
        return order
    }
}

extension StartDraft.Found {
    @MainActor init(of source: ProjectWorkspace?, on computer: Computer, in fleet: Fleet) {
        let last = computer.lastStarted(in: source?.root)
        self.init(
            computer: computer.id, root: source?.root,
            agents: [last.profile] + (computer.tellsDefaults ? [] : [fleet.lastAgent(on: computer)]),
            chat: StartForm.chats, place: last.place)
    }
}

extension Projects {
    /// A workspace as the computer lists it now: the same one, else its project's own.
    func now(_ item: ProjectWorkspace) -> ProjectWorkspace? {
        let listed = groups.lazy.flatMap(\.workspaces).compactMap(\.workspace)
        return listed.first { $0.id.key == item.id.key } ?? groups.first { $0.id == Data(item.root.utf8) }?.primary
    }
}

extension Computer {
    /// It says which agent a start opens on. One of before does not: there
    /// it is the one this phone started last.
    var tellsDefaults: Bool { projects.catalog?.lastStart?.always != nil }
}

extension Fleet {
    /// The agent a computer's last new workspace was opened with ("": a
    /// Terminal only); nil where this phone opened none there yet.
    func lastAgent(on host: Computer) -> String? {
        UserDefaults.standard.string(forKey: "workspace-agent-" + host.id.uuidString)
            ?? UserDefaults.standard.string(forKey: "workspace-program-" + host.id.uuidString)
    }

    // MARK: Its page

    /// Its page is in sight: in a place that holds the work, beside the list or over it.
    var newWorkInSight: Bool { newWork && homeTab.holdsWork && (expanded || compactColumn == .detail) }

    /// New work, on the project in front or as it was being written. On its
    /// page already, the field takes the keyboard, free of a start that
    /// failed. A computer that cannot be reached says so on the page.
    func startWorkspace() {
        startDraft.settle()
        if newWorkInSight, startDraft.sent == nil {
            startDraft.askKeyboard()
            return
        }
        let able = startComputers
        startDraft.opened = nil
        // What was being written is as it was left, its project with it.
        if !startDraft.ask.idle, startDraft.ask.spot != .page, !able.isEmpty {
            openNewWork()
            return
        }
        // Out of a conversation in no project it is the same again.
        if let host = current, host.projects.catalog?.begins == true, let loose = host.projects.loose(host.selected) {
            startLoose(on: host, in: isHome(loose.folder, on: host) ? nil : loose.folder)
            startDraft.opened = nil
            return
        }
        // The computer in front, also while it is reached again: another one
        // only where this one cannot be, or has no project to start in.
        let front = able.first { $0 === current && ($0.online || $0.state == .dialing || $0.state == .suspended) }
        let hosts = [front].compactMap { $0 } + workspaceComputers.filter { $0 !== front }
        let host =
            hosts.first { $0.projects.catalog == nil || $0.projects.start() != nil } ?? hosts.first
            ?? able.first { $0 === current } ?? able.first
        if let host {
            startWork(on: host)
        } else if computers.isEmpty {
            panel = .connections
        } else {
            openMore(.computers)
        }
    }

    /// New work in a project of a computer: that of `item`, else the one
    /// something is being written for there, else the one in front. What is
    /// written for another project waits there.
    func startWork(on host: Computer, in item: ProjectWorkspace? = nil) {
        turnNewWork(to: item, on: host)
        startDraft.opened = item.map { _ in host.id }
        openNewWork()
    }

    /// The same, on a new branch that goes on from `item`'s own, or from the
    /// project's where `item` has none of its own.
    func startBranch(from item: ProjectWorkspace, on host: Computer) {
        turnNewWork(to: item, on: host)
        let row = startDraft.row
        let ticks = row.flatMap { StartTicks(goingOnFrom: $0, in: host.projects.group(of: $0.root)?.primary) }
        startDraft.ticks = ticks
        startDraft.place = row == nil || ticks != nil || item.on.isEmpty ? .main : .from(item.on)
        openNewWork()
    }

    /// The page of `item`'s project, as a press on its name opens it: nothing
    /// starts, and the keyboard waits for the field to be pressed. A computer
    /// that is away is reached meanwhile.
    func openPage(of item: ProjectWorkspace, on host: Computer) {
        turnNewWork(to: item, on: host)
        openNewWork(keyboard: false)
        if !host.online { reconnect(host) }
    }

    /// The same page, with the folder chosen that the work `item` has.
    func openPage(at item: ProjectWorkspace, on host: Computer) {
        openPage(of: item, on: host)
        if startDraft.row != nil {
            startDraft.place = .row
        } else if host.projects.group(of: item.root)?.primary?.id != item.id {
            startDraft.place = .folder
        }
    }

    private func turnNewWork(to item: ProjectWorkspace?, on host: Computer) {
        startDraft.settle()
        startDraft.open()
        startDraft.turn(to: item, on: host.id)
        // Nothing is written: it opens on the defaults.
        if startDraft.empty { startDraft.unchoose(noted: host.projects.catalog?.lastStart != nil) }
        if item != nil || startDraft.empty || startDraft.source == nil {
            startDraft.choose(item ?? host.projects.start(beside: host.selected), on: host.id)
        }
    }

    /// Goes on with one of the project's conversations instead. Where the
    /// person writes or chooses something after all, it opens behind the page.
    func resumeFromNewWork(
        _ talk: Conversation, on host: Computer, chat: Bool?, refused: @escaping (String) -> Void
    ) {
        startDraft.dropKeyboard()
        resume(talk, on: host, chat: chat, refused: refused)
    }

    /// A session was asked for, and nothing was done on the page since: it is
    /// what comes in front next.
    private var opensSession: Bool { computers.contains { $0.workspaceOpening != nil && !$0.opensBehind } }

    /// The page in front. The words of a start that failed are read first:
    /// the keyboard stays down for them.
    func openNewWork(keyboard: Bool = true) {
        let draft = startDraft
        if !newWorkInSight {
            // A page that waits behind another place is not what was there before it.
            if !newWork { draft.under = column(of: .agents) }
            draft.back = !homeTab.holdsWork ? .place(homeTab) : showsDetail && !expanded ? .session : .list
            draft.held = currentTerminal.map { $0.keyboard || $0.chatKeyboard != nil } == true
        }
        // What was still opening does not come in front of it.
        draft.acted()
        currentTerminal?.pendingOpen = nil
        currentTerminal?.keyboard = false
        currentTerminal?.chatKeyboard = nil
        draft.sent = nil
        newWork = true
        panel = nil
        if !homeTab.holdsWork { homeTab = .agents }
        compactColumn = .detail
        if keyboard { draft.askKeyboard() } else { draft.dropKeyboard() }
    }

    /// A narrow window went back to its list: the page ends once it has
    /// gone from sight, not under the finger that swipes it away.
    func newWorkLeft() {
        guard newWork, !expanded, compactColumn == .sidebar else { return }
        Task {
            try? await Task.sleep(for: .milliseconds(600))
            if newWork, !expanded, compactColumn == .sidebar { leaveNewWork() }
        }
    }

    /// The page ends: what was being written waits for the next time, and
    /// what was sent goes on in the list.
    func leaveNewWork() {
        guard newWork else { return }
        startDraft.sent = nil
        startDraft.settle()
        startDraft.dropKeyboard()
        newWork = false
        close(.branches)
        if case .startFrom? = panel { panel = nil }
    }

    /// Back to where the page was opened from.
    func backFromNewWork() {
        switch startDraft.back {
        case .list: compactColumn = .sidebar
        case .session:
            leaveNewWork()
            guard startDraft.held, let terminal = currentTerminal else { return }
            // The chat's field takes it as the chat comes back into sight.
            if terminal.showsChatView { terminal.chatKeyboard = UUID() } else { terminal.keyboard = true }
        case .place(let place):
            // First, as the agents' place keeps the column it is left with.
            compactColumn = startDraft.under
            homeTab = place
            leaveNewWork()
        }
    }

    // MARK: Its start

    /// Sends what is written. The page stays in front and goes over into the
    /// session once that is there; a row stands in the list meanwhile.
    /// `stays`: the page is there for the next one.
    func sendNewWork(stays: Bool = false) {
        let now = StartNow(self)
        guard now.ready, let order = now.order, let host = now.computer, let bridge = host.bridge else { return }
        let draft = startDraft
        if now.canChat, let chosen = draft.chat { StartForm.chats = chosen }
        if !host.tellsDefaults {
            UserDefaults.standard.set(now.agent, forKey: "workspace-agent-" + host.id.uuidString)
        }
        if order.tab, now.sharesFolder { return openTab(order, on: host) }
        let chosen = draft.ask
        // Sent once more as it was, where nobody knows of the first time: what
        // that one started, if it did, is what this one is for.
        let first = draft.again.flatMap { $0.unsure && order.ask.same(as: $0.order.ask) ? $0 : nil }
        if let again = draft.again { giveUp(again) }
        let start = Starting(
            order, before: first?.before ?? Set(host.projects.catalog?.workspaces.map(\.id.word) ?? []),
            keys: order.asks ? first?.keys ?? StartKeys(order.words, held: draft.keys) : nil)
        if let first {
            start.called = first.called
            start.asked = first.asked
        }
        if order.begin != nil { start.key = first?.key ?? BeginOrder.key() }
        host.projects.starts.append(start)
        draft.went(start, noted: host.projects.catalog?.lastStart != nil)
        if stays { draft.stays(after: start, chosen: chosen) }
        carry(start, on: host, over: bridge, since: first?.asked)
    }

    /// Has a computer start it. `since`: when it was asked for the first time,
    /// where nobody knows of that.
    private func carry(_ start: Starting, on host: Computer, over bridge: Bridge?, since: Date? = nil) {
        let draft = startDraft
        let order = start.order
        Task {
            do {
                let made: StartedWorkspace
                // A chat that gets its first message by the line has them with that.
                if !order.byLine { try await handKeys(of: start, to: host) }
                if var begin = order.begin, let key = start.key {
                    if let keys = start.keys, let words = begin.start?.words { begin.start?.words = keys.handed(words) }
                    made = try await self.begin(start, begin, key: key, on: host)
                } else {
                    guard let bridge else { throw BridgeFailure.disconnected }
                    made = try await make(start, on: host, bridge: bridge)
                    // Over another connection the list says which Terminal it is.
                    guard host.bridge === bridge else { throw StartUnsure() }
                }
                start.made = made.terminal
                if let called = start.called {
                    host.projects.given[order.source.root, default: []].insert(called.lowercased())
                }
                host.projects.refresh(on: host)
                if let warning = made.warning, !warning.isEmpty { notice = ReviewSource.visible(warning) }
                enter(start, made.terminal, on: host)
                draft.forgetKeys(of: start)
                draft.say(start)
                if order.byLine {
                    sendFirst(start, to: made.terminal, on: host)
                } else if order.begin != nil {
                    bringFiles(of: start, to: host)
                } else {
                    draft.done(start)
                }
                // Its row stands until the list has the workspace with its
                // Terminal, without which it would have none there; over a slow
                // way that takes a while.
                for _ in 0..<100 where host.projects.row(for: made.terminal) == nil {
                    try? await Task.sleep(for: .milliseconds(100))
                }
                host.projects.starts.removeAll { $0 === start }
            } catch {
                let unsure = error is StartUnsure
                // Not asked for once more, it may have started the first time still.
                start.unsure = unsure || since.map { $0 == start.asked } == true
                start.failure =
                    unsure
                    ? StartUnsure.words : (error as? LocalizedError)?.errorDescription ?? error.localizedDescription
                if start.unsure { watch(start, on: host) }
                draft.told()
                draft.say(start)
                // Where its page still waits, the words are in the field again, with why.
                if newWork, draft.sent === start {
                    draft.sent = nil
                    draft.put(start)
                }
                host.projects.refresh(on: host)
                if !computers.contains(where: { $0 === host }) { keepWords(of: host) }
            }
        }
    }

    /// Opens what nothing was written for as a tab of its folder. The page
    /// stays until the tab is there, and where it does not open says why.
    private func openTab(_ order: StartOrder, on host: Computer) {
        let draft = startDraft
        if let again = draft.again { giveUp(again) }
        draft.dropKeyboard()
        openWorkspace(
            on: host, of: StartNow.tab, chat: order.program.hasPrefix("chat:"),
            failure: { draft.problem = $0.localizedDescription }
        ) { [self] bridge in
            let item = try await folder(of: order, on: host)
            if order.agent.isEmpty { return try await bridge.openProject(item.id) }
            let asked = host.opening([order.program] + order.choice, in: item)
            guard case .opened(let id) = try await host.request(asked), id != 0 else { throw WorkspaceIssue.check }
            return id
        } opened: { [self] terminal in
            if let standIn = order.standIn { say(standIn.words, in: terminal) }
        }
    }

    /// The workspace whose folder new work shares. Where the list has a
    /// project by its branches alone, its own folder is taken into it first.
    private func folder(of order: StartOrder, on host: Computer) async throws -> ProjectWorkspace {
        let source = order.source
        @MainActor func own() -> ProjectWorkspace? {
            host.projects.catalog?.workspaces.first {
                $0.root.utf8.elementsEqual(source.root.utf8) && $0.folder.utf8.elementsEqual(source.root.utf8)
            }
        }
        guard order.place == .folder, !source.folder.utf8.elementsEqual(source.root.utf8) else { return source }
        if let own = own() { return own }
        try await host.projects.update(on: host) { try await $0.addProject(source.root) }
        guard let own = own() else { throw WorkspaceIssue.missing }
        return own
    }

    /// A computer was taken away, and with it the rows of what did not start
    /// there: the words are in the field, or next in it.
    func keepWords(of host: Computer) {
        for start in host.projects.starts where start.failure != nil {
            if startDraft.again === start {
                startDraft.problem = nil
            } else {
                startDraft.giveBack(start.ask, open: newWork)
            }
            giveUp(start)
        }
        host.projects.starts.removeAll { $0.failure != nil }
    }

    /// A start no answer came to stands in the list as one that failed,
    /// until the computer lists what it started after all, or does not have
    /// it for so long that it did not start.
    private func watch(_ start: Starting, on host: Computer) {
        // One that has a key is asked for with it again, and one in no project
        // has no name to be known by.
        guard start.key == nil, start.order.loose == nil else { return }
        Task { [weak start, weak host] in
            let left = Starting.longest + 1 - Date.now.timeIntervalSince(start?.asked ?? .now)
            try? await Task.sleep(for: .seconds(max(0, left)))
            if let host, start?.unsure == true, host.canInteract { host.projects.refresh(on: host) }
        }
        start.came = { [weak self, weak start, weak host] terminal in
            guard let self, let start, let host else { return }
            start.came = nil
            start.unsure = false
            guard let terminal else {
                if startDraft.again === start, startDraft.problem == start.failure {
                    startDraft.problem = StartUnsure.never
                }
                start.failure = StartUnsure.never
                startDraft.told()
                return
            }
            start.found = true
            start.failure = nil
            start.made = terminal
            host.projects.starts.removeAll { $0 === start }
            // The page that has its words in the field, as they went, goes
            // in, unless a session was pressed there meanwhile.
            if startDraft.came(start, open: newWork), newWork, !opensSession {
                startDraft.dropKeyboard()
                startDraft.sent = start
                enter(start, terminal, on: host)
            }
            if start.order.byLine {
                sendFirst(start, to: terminal, on: host)
            } else {
                startDraft.done(start)
            }
        }
    }

    /// What was being written for new work the last time the app ran, or in
    /// a window that was closed; and in the list the starts nobody saw the
    /// end of.
    func restoreNewWork() {
        for start in startDraft.restore(beside: windows.others(than: self).map(\.startDraft)) {
            if let host = computers.first(where: { $0.id == start.order.computer }) {
                // Asked under its key it is done once: the computer says what
                // became of it, and gets the files that did not come there.
                if start.key != nil, start.begun || start.unsure && !start.late {
                    (start.failure, start.unsure) = (nil, false)
                    host.projects.starts.append(start)
                    carry(start, on: host, over: nil)
                    continue
                }
                if start.unsure { watch(start, on: host) }
                host.projects.starts.append(start)
            } else {
                startDraft.giveBack(start.ask, open: false)
                startDraft.done(start)
            }
        }
        KeptFiles.sweep()
        ChatWriting.sweep()
    }

    /// Goes into what was started where its page still waits for it, once it
    /// can be shown as the page shows it, with what was said; while a sheet,
    /// another place or another app is in front, once it is not. A person
    /// who left the page stays where they are, and a session pressed since
    /// comes first.
    private func enter(_ start: Starting, _ terminal: TerminalID, on host: Computer) {
        let keeper = host.profile.keeper
        Task {
            await host.awaitOpened(terminal, chat: start.order.program.hasPrefix("chat:"))
            let limit = ContinuousClock.now + .seconds(10)
            while start.order.begin == nil, host.terminals[terminal]?.chatID != nil, startDraft.holds(start),
                ContinuousClock.now < limit
            {
                try? await Task.sleep(for: .milliseconds(100))
            }
            while newWork, startDraft.sent === start {
                guard has(host, keeper) else {
                    startDraft.sent = nil
                    return
                }
                if acceptsNavigation, panel == nil, newWorkInSight, !opensSession {
                    host.selectOpened(terminal)
                    Task { await AgentAlerts.shared.asks(after: host) }
                    if let standIn = start.order.standIn, let there = host.terminals[terminal] {
                        say(standIn.words, in: there)
                    }
                    return
                }
                try? await Task.sleep(for: .milliseconds(200))
            }
        }
    }

    /// The computer is still this window's, with the Terminals it had: started
    /// anew it counts them from the first again, and a number is another's.
    private func has(_ host: Computer, _ keeper: Data?) -> Bool {
        computers.contains { $0 === host } && host.profile.keeper == keeper
    }

    /// A chat's first message with its pictures. One that does not reach it
    /// is in the chat's own field again, or in that of new work where the
    /// chat never came or is gone. A chat found in the list may be another
    /// one's of the same name: nothing goes behind what was said in it.
    private func sendFirst(_ start: Starting, to id: TerminalID, on host: Computer) {
        let order = start.order
        let keeper = host.profile.keeper
        Task {
            do {
                // Nobody knows how far they came: they wait in the chat's own field.
                guard !order.apart else { throw StartUnsure() }
                try await ChatFirstMessage.send(
                    order.words, files: order.files, keys: start.keys?.all ?? [:], to: id, first: start.found
                ) { [self] in
                    guard has(host, keeper) else { throw ChatFailure.none }
                    return host.canInteract ? host.bridge : nil
                }
            } catch {
                if has(host, keeper) { await host.awaitOpened(id, chat: true) }
                if has(host, keeper), let terminal = host.terminals[id], let chat = terminal.conversation {
                    ChatWriting.of(chat).keys.merge(start.keys?.all ?? [:]) { $1 }
                    terminal.chatFeed().writeAgain(order.words, files: order.files, chat: chat)
                    ChatWriting.of(chat).missing += order.ask.missing
                } else {
                    startDraft.giveBack(order.ask, open: newWork)
                }
                guard !order.apart else {
                    startDraft.done(start)
                    return
                }
                let why = ChatWords.sentences(
                    (error as? LocalizedError)?.errorDescription ?? error.localizedDescription)
                notice = String(localized: "The first message did not reach the chat: \(why)")
            }
            startDraft.done(start)
        }
    }

    /// A start's row in the list: what stopped it, with its words to change
    /// and send again; else the page that waits for it.
    func open(_ start: Starting) {
        if start.failure != nil {
            if startDraft.again !== start { startDraft.put(start) }
            openNewWork(keyboard: false)
        } else if let made = start.made, let host = computers.first(where: { $0.id == start.order.computer }) {
            host.selectOpened(made)
        } else {
            startDraft.settle()
            openNewWork(keyboard: false)
            startDraft.sent = start
        }
    }

    /// Takes a start that failed out of the list. One that may have started
    /// keeps its name for as long: what comes up under it is no other one's.
    func giveUp(_ start: Starting) {
        for host in computers {
            host.projects.starts.removeAll { $0 === start }
            if start.waits, host.id == start.order.computer { host.projects.gone.append(start) }
        }
        start.came = nil
        startDraft.done(start)
    }

    private func make(_ start: Starting, on host: Computer, bridge: Bridge) async throws -> StartedWorkspace {
        let order = start.order
        // The road of before 0.16 only for a computer known to be that old:
        // a catalog still on its way is waited for, a few seconds at most.
        if host.projects.awaited {
            host.projects.readIfAwaited(on: host)
            for _ in 0..<50 where host.projects.awaited { try await Task.sleep(for: .milliseconds(100)) }
        }
        let named = !host.projects.older
        let task = try await firstTask(order, on: host).map { start.keys?.handed($0) ?? $0 }
        if let folder = order.loose { return try await startLoose(start, in: folder, task: task, on: host) }
        var key: Data?
        if order.place != .folder && order.place != .row && order.source.holdsGit {
            var project: WorkspaceProject?
            let bases: [WorkspaceBase]
            if host.projects.projectRepositories(of: order.source).isEmpty {
                let read = try await bridge.workspaces(in: order.source, named: named)
                (project, bases) = (read, read.bases)
            } else {
                let read = try await each(order, on: host, bridge: bridge)
                if let each = read.each {
                    return try await attempt(start, on: host, over: bridge) { name in
                        try await bridge.start(
                            from: order.source, name: name, base: nil, latest: false, agent: order.program,
                            task: task, choice: order.choice, several: each)
                    }
                }
                bases = read.bases
            }
            let base: WorkspaceBase? =
                switch order.place {
                case .main: bases.first(where: \.main) ?? bases.first
                case .from(let branch): bases.named(branch)
                case .folder, .row: nil
                }
            guard let base else {
                if bases.isEmpty && named {
                    key = nil
                    return try await share(start, task: task, on: host, bridge: bridge)
                }
                throw BridgeFailure.remote(String(localized: "That branch is gone. Choose another one to start from."))
            }
            key = base.id
            if !named, let project {
                // A computer of before 0.16 knows only its own form.
                let program = AgentSetup.Program(rawValue: order.agent)
                let result = try await sure(start, as: order.words.isEmpty ? "Workspace" : order.name) {
                    try await bridge.newWorkspace($0, in: project, from: base, agent: program)
                }
                guard case .opened(let id) = result else { throw StartUnsure() }
                return try StartedWorkspace(id)
            }
        }
        guard let key else { return try await share(start, task: task, on: host, bridge: bridge) }
        return try await attempt(start, on: host, over: bridge) { name in
            try await bridge.start(
                from: order.source, name: name, base: key, latest: order.tasks, agent: order.program,
                task: task, choice: order.choice)
        }
    }

    /// The branch in each of the project's repositories that gets it: which
    /// they are, where the start is to say so, and what it starts from in
    /// those where that is not their default branch, as each has its branches
    /// now. nil where it holds one after all, whose `bases` they are: none
    /// before its first commit.
    private func each(_ order: StartOrder, on host: Computer, bridge: Bridge) async throws
        -> (each: BranchInEach?, bases: [WorkspaceBase])
    {
        let told: ProjectBases
        do { told = try await bridge.bases(of: order.source.id) } catch WorkspaceIssue.noHistory { return (nil, []) }
        guard
            let several = StartSeveral(
                .init(order.source, on: host.id, told), of: order.source,
                in: host.projects.group(of: order.source.root)?.primary, ticks: order.ask.ticks, place: order.place)
        else { return (nil, told.bases) }
        var from = [BranchInEach.Start]()
        for one in several.taking {
            guard let name = one.chosen else { continue }
            var base = one.here.flatMap { $0.name == name ? $0 : nil }
            if base == nil { base = try await bridge.bases(of: one.asks).bases.named(name) }
            guard let base else {
                let name = ReviewSource.visible(one.name)
                throw BridgeFailure.remote(
                    String(localized: "That branch of \(name) is gone. Choose another one to start from."))
            }
            from.append(.init(one.id, from: base))
        }
        return (BranchInEach(in: order.ask.ticks?.on == nil ? nil : several.taking.map(\.id), from: from), told.bases)
    }

    private func share(_ start: Starting, task: String?, on host: Computer, bridge: Bridge) async throws
        -> StartedWorkspace
    {
        let order = start.order
        let item = try await folder(of: order, on: host)
        return try await attempt(start, on: host, over: bridge) { name in
            try await bridge.start(
                from: item, name: name, base: nil, latest: false, agent: order.program,
                task: task, choice: order.choice)
        }
    }

    /// The first message as the computer is told it: the words, and for an
    /// agent in a Terminal the paths its pictures got there behind them, as
    /// a drop writes them. Nothing is made if one does not get there. A
    /// chat gets them with its first message, once it is there.
    private func firstTask(_ order: StartOrder, on host: Computer) async throws -> String? {
        guard order.task, !order.byLine else { return nil }
        guard !order.files.isEmpty else { return order.words }
        guard let session = host.fileSession, host.canInteract else { throw BridgeFailure.disconnected }
        var paths = [String]()
        for file in order.files {
            do {
                paths.append(try Shell.pathForPaste(try await session.upload(file.bytes, name: file.name)))
            } catch {
                let why = ChatWords.sentences(
                    (error as? LocalizedError)?.errorDescription ?? error.localizedDescription)
                throw BridgeFailure.remote(String(localized: "\(why) Nothing was started. Try again."))
            }
        }
        var words = order.words
        while words.last?.isWhitespace == true { words.removeLast() }
        words = ((words.isEmpty ? [] : [words]) + paths).joined(separator: " ")
        guard words.utf8.count <= StartOrder.longest else {
            throw BridgeFailure.remote(String(localized: "That is too long for a first message. Shorten it."))
        }
        return words
    }

    /// Asks for a start under a name. What the computer says is an answer;
    /// where the line ended or was silent, it may have started it all the
    /// same, and is known again by that name.
    private func sure<Answer>(_ start: Starting, as name: String, _ ask: (String) async throws -> Answer) async throws
        -> Answer
    {
        start.called = name
        start.asked = .now
        startDraft.told()
        do { return try await ask(name) } catch let issue as WorkspaceIssue where issue != .check {
            throw issue
        } catch BridgeFailure.remote(let words) {
            throw BridgeFailure.remote(words)
        } catch {
            throw StartUnsure()
        }
    }

    /// Only a name that is taken is tried again: nothing was made then. The
    /// name is given here, by the computer's own rule, so that what came of
    /// a start without an answer is told from what came of another one.
    private func attempt(
        _ start: Starting, on host: Computer, over bridge: Bridge,
        _ call: (String) async throws -> StartedWorkspace
    ) async throws -> StartedWorkspace {
        // The line ended before it went: nothing was started.
        guard host.bridge === bridge, host.online else { throw BridgeFailure.disconnected }
        var refused = Set<String>()
        // Sent before without an answer, it goes under the same name: where
        // the computer has that one, it is still at the first, or was.
        if let name = start.called, start.named {
            let since = start.asked
            do { return try await sure(start, as: name, call) } catch WorkspaceIssue.conflict {
                if let terminal = try await turnedUp(start, since: since, on: host, over: bridge) {
                    return try .init(terminal)
                }
                refused = [name.lowercased()]
            }
        }
        let root = start.order.source.root
        let open = [self] + windows.others(than: self)
        let kept = StartDraft.names(waitingOn: host.id, in: root, beside: open.map(\.startDraft))
        // Every name in the list, and any that another start here has or may
        // come up under. Others may be sent while this one is asked for.
        @MainActor func used() -> Set<String> {
            let listed = (host.projects.catalog?.workspaces ?? []).filter { $0.root == root }.map {
                $0.name.lowercased()
            }
            return open.reduce(into: kept.union(listed)) { used, window in
                guard let projects = window.computers.first(where: { $0.id == host.id })?.projects else { return }
                used.formUnion(projects.given[root] ?? [])
                for other in projects.starts + projects.gone
                where other !== start && other.waits && other.order.source.root == root {
                    if let called = other.called { used.insert(called.lowercased()) }
                }
            }
        }
        for name in WorkspaceTitle.names(ChatPastedKeys.bare(start.order.words), used: used().union(refused))
        where !used().contains(name.lowercased()) {
            do { return try await sure(start, as: name, call) } catch WorkspaceIssue.conflict {}
        }
        throw WorkspaceIssue.conflict
    }

    /// The Terminal of what words sent once more had started the first time,
    /// at `since`: their name is taken, and the computer may be at it still.
    /// nil where it was something else that had the name.
    private func turnedUp(_ start: Starting, since: Date, on host: Computer, over bridge: Bridge) async throws
        -> TerminalID?
    {
        while true {
            guard let catalog = try? await bridge.projects(), host.bridge === bridge, host.online else {
                throw StartUnsure()
            }
            host.projects.take(catalog, on: host)
            if let item = start.listed(in: catalog) {
                start.found = !item.terminals.isEmpty
                return item.terminals.first
            }
            guard Date.now.timeIntervalSince(since) < Starting.longest else { return nil }
            try? await Task.sleep(for: .seconds(2))
        }
    }
}

extension StartedWorkspace {
    /// One known by its Terminal alone.
    init(_ terminal: TerminalID) throws {
        self = try JSONDecoder().decode(Self.self, from: Data(#"{"version":1,"terminal":\#(terminal)}"#.utf8))
    }
}

/// Chips go on as long as there is room, then on the next line.
struct ChipFlow: Layout {
    var spacing: CGFloat = 8

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.width ?? .infinity
        var x: CGFloat = 0
        var y: CGFloat = 0
        var line: CGFloat = 0
        var widest: CGFloat = 0
        for view in subviews {
            let size = view.sizeThatFits(.init(width: width, height: nil))
            if x > 0 && x + size.width > width {
                y += line + spacing
                x = 0
                line = 0
            }
            widest = max(widest, x + size.width)
            x += size.width + spacing
            line = max(line, size.height)
        }
        return CGSize(width: min(widest, width), height: y + line)
    }

    /// In the lines it was measured in, by the same sums: against the width
    /// it was given, what just fits can come out a hair too wide, and its
    /// last piece would stand over what follows.
    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let width = proposal.width ?? .infinity
        var x: CGFloat = 0
        var y: CGFloat = 0
        var line: CGFloat = 0
        for view in subviews {
            let size = view.sizeThatFits(.init(width: width, height: nil))
            if x > 0 && x + size.width > width {
                y += line + spacing
                x = 0
                line = 0
            }
            view.place(at: CGPoint(x: bounds.minX + x, y: bounds.minY + y), proposal: .init(size))
            x += size.width + spacing
            line = max(line, size.height)
        }
    }
}
