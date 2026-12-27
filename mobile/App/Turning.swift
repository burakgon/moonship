import Foundation
import MoonshipBridge

/// A conversation in no project that is to go on in one: how it stands, as its
/// computer says, and what is chosen for it on its page. The page has a draft
/// of its own. What is half-written for new work neither shows on it nor is
/// used up by it.
@MainActor @Observable
final class Turning {
    let computer: UUID
    let terminal: TerminalID
    /// The folder under an answer that was pressed.
    let pressed: MadeFolder?
    let draft: StartDraft
    /// How it stands, once its computer told.
    private(set) var look: TurnLook?
    /// The folder of its own that becomes the project; nil: a new one.
    private(set) var own: String?
    /// Nothing tells where it works, so none of its folders is chosen for its
    /// person.
    private(set) var neither = false
    /// A folder that was pressed or chosen and is not there as it was, and
    /// what was chosen as that was told: with the next choice it is over.
    private var gone: (name: String, goals: StartGoals, project: String?)?
    /// It is on its way there.
    var going = false
    /// How often it was looked at anew.
    private(set) var again = 0
    /// The one of its folders that stands beside a new one.
    private var last: String?
    /// An order nobody answered, and its key.
    @ObservationIgnored private var unanswered: (to: TurnTo, key: String)?

    /// `before`: what its page had the last time it was open.
    init(_ terminal: TerminalID, on host: Computer, pressed: MadeFolder? = nil, facts: StartFacts, before: Turning?) {
        (computer, self.terminal, self.pressed) = (host.id, terminal, pressed)
        draft = StartDraft(facts: facts)
        draft.computer = host.id
        draft.goals.kind = .new
        // A name that was half-written for it is there again.
        draft.goals.new = before?.draft.goals.new ?? StartNew(computer: host.id)
    }

    /// The name of that folder.
    var missing: String? {
        gone.flatMap { $0.goals == draft.goals && $0.project == draft.source?.root ? $0.name : nil }
    }

    func lookAgain() { again += 1 }

    /// The same after it did not come about.
    func tryAgain() {
        draft.problem = nil
        lookAgain()
    }

    /// What its computer told. What was chosen meanwhile stays, as far as it
    /// is there.
    func take(_ told: TurnLook, on host: Computer) {
        let first = look == nil
        look = told
        if first { return choose(on: host) }
        if let own, !told.own.contains(where: { $0.folder == own }) { went(FolderPath.name(own)) }
        if told.own.isEmpty { neither = false }
    }

    /// The folder that was pressed, else the first of its own. One that is of
    /// a project already leads to that.
    private func choose(on host: Computer) {
        guard let look else { return }
        if let pressed, !look.own.contains(where: { $0.folder == pressed.folder }) { return went(pressed.name) }
        guard let one = pressed?.folder ?? look.own.first?.folder, pressed != nil || !look.now.isEmpty else {
            neither = !look.own.isEmpty
            if !neither { nameIfNone() }
            return
        }
        // Its project is told of the first alone.
        if one == look.own.first?.folder, let id = look.project,
            let item = host.projects.catalog?.workspaces.first(where: { $0.id.word == id })
        {
            last = one
            let work = look.work.flatMap { id in host.projects.catalog?.workspaces.first { $0.id.word == id } }
            draft.choose(work ?? item, on: host.id)
            draft.place = work == nil ? .folder : .row
        } else {
            become(one, on: host)
        }
    }

    private func went(_ name: String) {
        (own, neither) = (nil, look?.own.isEmpty == false)
        gone = (name, draft.goals, draft.source?.root)
    }

    /// A folder of its own is chosen, or with nil a new one. One that is a
    /// project of the list by now is that project.
    func become(_ folder: String?, on host: Computer) {
        draft.acted()
        (own, neither, gone, draft.problem) = (folder, false, nil, nil)
        last = folder ?? last
        if let item = folder.flatMap(host.projects.item(at:)) {
            draft.choose(item, on: host.id)
            draft.place = .folder
        } else {
            draft.choose(kind: .new, on: host.id)
            if folder == nil { nameIfNone() }
        }
    }

    /// Existing Project or New Project: each is as it was left.
    func choose(kind: StartScene.Kind, on host: Computer) {
        guard draft.goals.kind != kind else { return }
        (gone, draft.problem) = (nil, nil)
        // One that is a project already becomes none.
        if kind == .new, let own, host.projects.item(at: own) != nil { self.own = nil }
        draft.choose(kind: kind, on: host.id)
        if kind == .new, own == nil, !neither { nameIfNone() }
    }

    /// A name is written: it is for a new folder.
    func write(name: String) {
        guard name != draft.goals.new.name else { return }
        (own, neither, gone) = (nil, false, nil)
        draft.write(name: name)
    }

    /// A new folder has no name of its own accord: its person is asked for one.
    private func nameIfNone() {
        if draft.goals.new.trimmed.isEmpty { draft.askKeyboard(name: true) }
    }

    /// The one of its folders that is offered beside a new one.
    var offered: TurnLook.Own? { look.flatMap { look in look.own.first { $0.folder == last } ?? look.own.first } }

    /// The key a press is asked under: the same for as long as nobody answered it.
    func key(for to: TurnTo) -> String {
        if let unanswered, unanswered.to == to { return unanswered.key }
        let key = BeginOrder.key()
        unanswered = (to, key)
        return key
    }
    func answered() { unanswered = nil }
}

extension StartNow {
    /// The folder of its own that a conversation becomes a project with, while that is chosen.
    var turnOwn: TurnLook.Own? {
        guard let turning, kind == .new, let folder = turning.own else { return nil }
        return turning.look?.own.first { $0.folder == folder }
    }

    /// How it goes on in what is chosen: its agent is only touched where that
    /// is another folder than the one it was begun in, and holds it neither.
    var goes: TurnLook.Goes {
        guard let look = turning?.look else { return .whole }
        let there: String? =
            switch (goals.kind, goals.other) {
            case (.new, _): turnOwn?.folder
            case (.project, .folder(let folder)?): folder.path
            case (.project, nil) where row != nil: row?.folder
            case (.project, nil) where place == .folder: home?.folder
            default: nil
            }
        guard let there else { return look.goes }
        if let own = look.own.first(where: { $0.folder == there }) { return own.goes }
        return look.own.contains { $0.goes == .stays && FolderPath.holds(there, $0.folder) } ? .stays : look.goes
    }

    /// What the page says of the conversation; nil: it is about new work.
    var turn: StartScene.Turn? {
        guard let turning else { return nil }
        var turn = StartScene.Turn()
        turn.failed = draft.problem ?? ""
        turn.missing = turning.missing
        guard let look = turning.look else { return turn }
        turn.own = turnOwn.map { $0.works ? .works : .made }
        turn.neither = kind == .new && turning.neither
        (turn.loose, turn.from) = (look.loose, look.now.isEmpty ? "~" : short(look.now))
        (turn.moves, turn.ends) = (goes != .stays, look.ends)
        turn.unsent = !look.prompt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        turn.waits = look.can ? "" : look.waits.nilIfEmpty ?? TurnWords.notNow
        return turn
    }

    /// What the button asks its computer for.
    var turnsTo: TurnTo? {
        guard turning?.look != nil else { return nil }
        switch (goals.kind, goals.other) {
        case (.new, _):
            if let turnOwn { return .own(turnOwn.folder) }
            return newPath.map { .new(folder: $0, title: goals.new.trimmed) }
        case (.project, .folder(let folder)?): return .own(folder.path)
        case (.project, nil):
            guard let source else { return nil }
            let project = (home ?? source).id.word
            if let row {
                let own = row.id == home?.id
                return .project(
                    home == nil ? turning?.look?.project ?? project : project, work: own ? nil : row.id.word)
            }
            return place == .folder ? .project(project) : .branch(project)
        default: return nil
        }
    }

    /// Whether a folder can become a project: not one with files of all kinds.
    func becomes(_ path: String) -> Bool {
        guard let places else { return path != "/" }
        return path != "/" && path != places.home && path != places.usual && !places.general.contains(path)
    }
}

/// Whether "Turn into Project…" is offered for a Terminal, and why not now.
enum TurnOffer: Equatable {
    case turn
    /// In the language of the device.
    case not(String)
}

extension Computer {
    /// An agent is, or was, at work in it; else it is a shell alone.
    func talks(_ id: TerminalID) -> Bool {
        guard let facts = facts[id] else { return true }
        return !facts.app.isEmpty || layout.chats[id] != nil || facts.sleep.off
    }

    /// Of a conversation in no project, and of a shell in a folder that can be
    /// one. A Helper goes where the agent goes that asked it.
    func turnOffer(_ id: TerminalID, _ name: String, places: ComputerPlaces?) -> TurnOffer? {
        guard profile.mode == .moonship, layout.parents[id] == nil, let row = projects.loose(id) else { return nil }
        if !talks(id) {
            // Where a shell went since it opened is not in the list.
            let now = facts[id]?.folder.nilIfEmpty ?? row.folder
            let general =
                now == row.folder && row.isGeneral || now == places?.home || now == places?.usual
                || places?.general.contains(now) == true
            guard !general else { return nil }
        }
        guard projects.catalog?.turns == true else {
            return .not(String(localized: "\(name) has an older Moonship."))
        }
        switch facts[id]?.attentionStatus {
        case "working": return .not(String(localized: "When it is done"))
        case "blocked": return .not(String(localized: "When it is answered"))
        default: return .turn
        }
    }
}

extension Fleet {
    /// The conversation whose page is open over its session.
    var turns: Turning? {
        guard let turning, let route = openPages.first(where: { $0.page == .project }),
            route.computer == turning.computer, route.terminal == turning.terminal
        else { return nil }
        return turning
    }

    /// What is chosen on the page in sight: a conversation's own, else that of new work.
    var pageDraft: StartDraft { turns?.draft ?? startDraft }

    func turnOffer(_ id: TerminalID, on host: Computer) -> TurnOffer? {
        host.turnOffer(id, computerName(host), places: startDraft.facts.places[host.id])
    }

    /// "Turn into Project…": the page over the conversation, on the folder that
    /// was pressed under an answer where one was. A shell has nothing to
    /// choose: its folder becomes a project at once.
    func turn(_ terminal: TerminalID, on host: Computer, pressed: MadeFolder? = nil) {
        guard turnOffer(terminal, on: host) == .turn else { return }
        guard host.talks(terminal) else { return turnShell(terminal, on: host) }
        let before = turning.flatMap { $0.computer == host.id && $0.terminal == terminal ? $0 : nil }
        // One that is on its way is shown as it is.
        if before?.going != true {
            turning = Turning(terminal, on: host, pressed: pressed, facts: startDraft.facts, before: before)
        }
        panel = nil
        open(.project, of: terminal, on: host)
    }

    /// A folder of its own is chosen on its page, or with nil a new one.
    func become(_ folder: String?) {
        guard let turning = turns, let host = computers.first(where: { $0.id == turning.computer }) else { return }
        turning.become(folder, on: host)
    }

    /// Asks how it stands, as its page opens and as something about it changed.
    func look(at turning: Turning, on host: Computer) async {
        guard host.canInteract else { return }
        let answer = await host.projectAnswer(["turn-look", String(turning.terminal)])
        guard !Task.isCancelled, !turning.going else { return }
        switch answer {
        case .success(let told):
            guard let look = TurnLook(told) else {
                turning.draft.problem = StartUnsure.words
                return
            }
            // It is a shell by now: there is nothing to choose.
            if look.isShell, turning.look == nil, turns === turning {
                closePages()
                return turnShell(turning.terminal, look, on: host)
            }
            turning.take(look, on: host)
        case .failure(let why):
            // Over the next connection it is asked again.
            if !why.unanswered || host.canInteract { turning.draft.problem = why.words }
        }
    }

    /// The button of its page.
    func pressTurn() {
        guard let turning = turns, !turning.going else { return }
        let now = StartNow(self, turning: turning)
        if let step = now.scene.step { return go(on: step, now) }
        guard let host = now.computer, host.canInteract, let to = now.turnsTo else { return }
        turning.draft.dropKeyboard()
        turning.draft.problem = nil
        turning.going = true
        Task {
            defer { turning.going = false }
            do {
                let turned = try await turn(turning.terminal, to, key: turning.key(for: to), on: host)
                turning.answered()
                // It goes on there, or asks in the conversation first whether
                // that folder is trusted: either way that is where to look.
                if turns === turning { closePages() }
                if self.turning === turning { self.turning = nil }
                // An agent in its own program asks there, not in the chat that follows it.
                if turned.asks, host.terminals[turning.terminal]?.talkShown == true {
                    host.showTalk(turning.terminal, as: .terminal, choosing: false)
                }
                if !turned.warning.isEmpty { notice = turned.warning }
            } catch {
                if !(error is StartUnsure) { turning.answered() }
                let why = error is StartUnsure ? StartUnsure.words : (error as? LocalizedError)?.errorDescription
                turning.draft.problem = why ?? error.localizedDescription
                turning.lookAgain()
            }
        }
    }

    private func turn(_ terminal: TerminalID, _ to: TurnTo, key: String, on host: Computer) async throws -> Turned {
        let turned = try await ask(to.words(terminal, key: key), of: host, Turned.init)
        // The row stands in its project as the page goes.
        try? await host.projects.update(on: host) { try await $0.projects() }
        return turned
    }

    /// The folder a shell stands in becomes a project, or the shell goes to
    /// the one that folder is of.
    private func turnShell(_ terminal: TerminalID, _ look: TurnLook? = nil, on host: Computer) {
        Task {
            do {
                var look = look
                if look == nil { look = TurnLook(try await host.projectAnswer(["turn-look", String(terminal)]).get()) }
                guard let look else { throw StartUnsure() }
                guard look.can else {
                    notice = TurnWords.told(look.waits.nilIfEmpty ?? TurnWords.notNow)
                    return
                }
                // An agent began in it meanwhile: its page has the choice.
                guard look.isShell else { return turn(terminal, on: host) }
                let own = look.own.first.map { TurnTo.own($0.folder) }
                guard let to = look.project.map({ TurnTo.project($0, work: look.work) }) ?? own else { return }
                let turned = try await turn(terminal, to, key: BeginOrder.key(), on: host)
                if !turned.warning.isEmpty { notice = turned.warning }
            } catch let why as Refusal {
                notice = why.words
            } catch {
                notice = error is StartUnsure ? StartUnsure.words : error.localizedDescription
            }
        }
    }

    /// Undo beside "Goes on in": the conversation is in no project again.
    func turnBack(_ terminal: TerminalID, on host: Computer) {
        let asked = WorkRoute(.project, terminal, on: host)
        guard turningBack.insert(asked).inserted else { return }
        Task {
            defer { turningBack.remove(asked) }
            if case .failure(let why) = await host.projectAnswer(["turn-undo", String(terminal)]) {
                notice = why.words
            }
            host.projects.refresh(on: host)
        }
    }

    /// The Terminal with the words that stand unsent in it.
    func showTurned() {
        guard let turning = turns, let host = computers.first(where: { $0.id == turning.computer }) else { return }
        closePages()
        host.showTalk(turning.terminal, as: .terminal, choosing: false)
    }
}

/// What is said of a conversation that turns into a project.
enum TurnWords {
    /// "a.py", "a.py and b.py", "a.py and 3 other files".
    private static func names(_ files: [String], bundle: Bundle) -> String {
        guard files.count > 2 else { return StartWords.listed(files, bundle: bundle) }
        return String(localized: "\(files[0]) and \(files.count - 1) other files", bundle: bundle)
    }

    /// What it made in the folder it leaves stays there.
    static func stay(_ files: [String], in folder: String, bundle: Bundle = .main) -> String {
        let names = names(files, bundle: bundle)
        return files.count == 1
            ? String(localized: "\(names) stays in \(folder).", bundle: bundle)
            : String(localized: "\(names) stay in \(folder).", bundle: bundle)
    }

    static func stayed(_ files: [String], in folder: String, bundle: Bundle = .main) -> String {
        String(localized: "\(names(files, bundle: bundle)) stayed in \(folder).", bundle: bundle)
    }

    /// The commands that stop as its agent begins again. Those that nobody can
    /// name are said in the computer's words, which may be of several.
    static func stops(_ commands: [String], bundle: Bundle = .main) -> String? {
        guard let first = commands.first else { return nil }
        if commands.count > 1 {
            return String(localized: "\(first) and \(commands.count - 1) more stop with it.", bundle: bundle)
        }
        if first.wholeMatch(of: /\d+ commands it started/) != nil {
            return String(localized: "\(ChatWords.local(first)) stop with it.", bundle: bundle)
        }
        let name = first == "A command it started" ? ChatWords.local(first) : first
        return String(localized: "\(name) stops with it.", bundle: bundle)
    }

    static var notNow: String { String(localized: "It cannot be done now.") }

    /// Why not, as its computer says it: a reason in a few words is no
    /// sentence there.
    static func told(_ why: String) -> String {
        let said = ChatWords.sentences(why)
        return said.last.map { ".!?…".contains($0) } == true ? said : said + "."
    }

    /// How much of it goes along.
    static func along(_ goes: TurnLook.Goes, agent: String, bundle: Bundle = .main) -> String {
        goes == .summary
            ? String(
                localized: "\(agent) goes on with a summary of it. What was said stays here to read.", bundle: bundle)
            : String(localized: "The whole conversation goes along.", bundle: bundle)
    }

    /// Under the name of a folder it has: how it has it, and how many more there are.
    static func has(_ own: TurnLook.Own, more: Int, bundle: Bundle = .main) -> String {
        switch (own.works, more) {
        case (true, 0): String(localized: "Where it works now", bundle: bundle)
        case (true, _): String(localized: "Where it works now, \(more) more", bundle: bundle)
        case (false, 0): String(localized: "Made in this conversation", bundle: bundle)
        case (false, _): String(localized: "Made in this conversation, \(more) more", bundle: bundle)
        }
    }
}
