import Foundation
import MoonshipBridge

/// What the computers told for the page of a start: where work can begin on
/// each, what a repository's address leads to, what stands at a folder, what
/// another computer would not get. Each answer is kept by what was asked, so
/// that a late one is never taken for that of something else.
@MainActor @Observable
final class StartFacts {
    /// One question to one computer.
    struct Asked: Hashable {
        let computer: UUID
        let what: String
        var folder = ""
    }

    private(set) var places = [UUID: ComputerPlaces]()
    private(set) var own = [UUID: OwnRepositories]()
    private(set) var looks = [Asked: AddressLook]()
    private(set) var checks = [Asked: FolderCheck]()
    private(set) var left = [Asked: StaysBehind]()
    /// How far each clone is, by its id.
    var clones = [Asked: CloneProgress]()
    /// What GitHub itself found, and for which words.
    private(set) var found = [Asked: OwnRepositories]()
    /// What is being asked now.
    private(set) var asking = Set<Asked>()
    /// Clones that are being stopped from here.
    var stopping = Set<String>()
    /// The files that went with the order of a clone, by its key and by the
    /// names they were announced under, to be there again if it ends without
    /// its folder.
    @ObservationIgnored var sent = [String: [(name: String, file: Attachment)]]()
    /// The chat that waits for a clone, by its computer and its id: what
    /// stands unsent there comes along if that ends, also after the app was
    /// closed.
    @ObservationIgnored private var chats =
        UserDefaults.standard.dictionary(forKey: StartFacts.waits) as? [String: String] ?? [:]
    {
        didSet {
            guard chats != oldValue else { return }
            UserDefaults.standard.set(chats.isEmpty ? nil : chats, forKey: Self.waits)
        }
    }
    /// The Terminal of that chat.
    @ObservationIgnored private var seats = [String: TerminalID]()
    /// The clone whose chat was in front as it left, before the list says why;
    /// and what came in front by itself then.
    struct Left {
        let computer: UUID
        let id: String
        let beside: TerminalID?
    }
    @ObservationIgnored var gone: Left?
    /// Those whose page is on its way.
    @ObservationIgnored var opening = Set<String>()
    /// Those whose page came back, which their computer has not heard yet.
    @ObservationIgnored var back = Set<String>()
    /// An address is looked at anew.
    private(set) var again = 0

    static let own = "own"
    static let places = "places"
    private static let waits = "start-clone-chats"

    /// Asks once at a time; the answer that was there stands meanwhile.
    private func ask<Answer>(
        _ words: [String], as asked: Asked, of host: Computer, _ read: (ChatValue) -> Answer?
    ) async -> Result<Answer, Refusal>? {
        guard host.canInteract, host.projects.catalog?.begins == true, !asking.contains(asked) else { return nil }
        asking.insert(asked)
        defer { asking.remove(asked) }
        switch await host.projectAnswer(words) {
        case .success(let value): return read(value).map { .success($0) }
        case .failure(let refusal): return .failure(refusal)
        }
    }

    /// Where work begins there: read as the page opens, and again as something
    /// was made.
    func readPlaces(of host: Computer) async {
        let asked = Asked(computer: host.id, what: Self.places)
        if case .success(let answer)? = await ask(["places"], as: asked, of: host, ComputerPlaces.init) {
            places[host.id] = answer
        }
    }

    /// The person's own repositories, as a computer signed in there reads
    /// them. It keeps them for ten minutes: asking once more costs nothing.
    func readOwn(on host: Computer) async {
        let asked = Asked(computer: host.id, what: Self.own)
        if case .success(let answer)? = await ask(["repositories", "--all"], as: asked, of: host, OwnRepositories.init)
        {
            own[host.id] = answer
        }
    }

    /// They are being read, on one of the computers.
    var readsOwn: Bool { asking.contains { $0.what == Self.own } }

    /// What GitHub itself has for the words, which only Clone Repository… asks.
    func find(_ words: String, on host: Computer) async {
        let asked = Asked(computer: host.id, what: words)
        guard found[asked] == nil else { return }
        if case .success(let answer)? = await ask(
            ["repositories", "--find", words], as: asked, of: host, OwnRepositories.init)
        {
            found[asked] = answer
        }
    }

    /// Whether the computer that would clone it can read a repository, which
    /// branch it begins on, and where it would go. `folder`: where a person
    /// said it goes.
    func look(at address: String, in folder: String?, on host: Computer) async {
        let asked = Asked(computer: host.id, what: address, folder: folder ?? "")
        let words = ["look", address] + (folder.map { [$0] } ?? [])
        if case .success(let answer)? = await ask(words, as: asked, of: host, AddressLook.init) {
            looks[asked] = answer
        }
    }

    /// What was said of it is asked again.
    func forget(_ address: String, on computer: UUID) {
        looks = looks.filter { $0.key.computer != computer || $0.key.what != address }
        again += 1
    }

    func check(_ folder: String, on host: Computer) async {
        let asked = Asked(computer: host.id, what: folder)
        if case .success(let answer)? = await ask(["check", folder], as: asked, of: host, FolderCheck.init) {
            checks[asked] = answer
        }
    }

    func readLeft(of root: String, on host: Computer) async {
        let asked = Asked(computer: host.id, what: root)
        if case .success(let answer)? = await ask(["left", root], as: asked, of: host, { StaysBehind($0) }) {
            left[asked] = answer
        }
    }

    private static func name(_ id: String, _ computer: UUID) -> String { computer.uuidString + " " + id }

    func chat(of id: String, on computer: UUID) -> String? { chats[Self.name(id, computer)] }

    /// The clone that this Terminal waits for, or waited for.
    func clone(at terminal: TerminalID, on computer: UUID) -> String? {
        let mine = Self.name("", computer)
        return seats.first { $0.value == terminal && $0.key.hasPrefix(mine) }.map {
            String($0.key.dropFirst(mine.count))
        }
    }

    func keep(_ terminal: TerminalID, chat: String?, of id: String, on computer: UUID) {
        seats[Self.name(id, computer)] = terminal
        if let chat { chats[Self.name(id, computer)] = chat }
    }

    /// The clones that a computer has now, after `before`: nothing is kept for others, but
    /// for one whose Terminal is still among those `there`.
    func listed(
        _ coming: [ComingProject], after before: [ComingProject], there: Set<TerminalID>, on computer: UUID
    ) {
        let mine = Self.name("", computer)
        let names = Set(coming.map { mine + $0.id.word })
        func stays(_ name: String) -> Bool {
            !name.hasPrefix(mine) || names.contains(name) || seats[name].map(there.contains) == true
        }
        chats = chats.filter { stays($0.key) }
        seats = seats.filter { stays($0.key) }
        for one in before where !names.contains(mine + one.id.word) {
            sent[one.key] = nil
            back.remove(one.id.word)
        }
    }

    /// How far a clone is. A computer that no longer knows it says so: it is
    /// there by then, or was taken back.
    @discardableResult func readClone(_ id: String, on host: Computer) async -> CloneProgress? {
        let asked = Asked(computer: host.id, what: id)
        switch await ask(["coming", id], as: asked, of: host, CloneProgress.init) {
        case .success(let answer)?:
            clones[asked] = answer
            return answer
        case .failure(let refusal)? where !refusal.unanswered: clones[asked] = nil
        default: break
        }
        return nil
    }
}
