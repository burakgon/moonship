import Foundation
import MoonshipBridge
import Observation

/// What was written anew of a pull request before it is opened; the rest
/// stays as the computer proposes it.
struct RequestWords: Codable, Equatable {
    var title, text: String?
    var draft: Bool?
}

/// What is written about a pull request and not sent yet.
struct PullTalk: Codable, Equatable {
    var comment = ""
    /// What a review that asks for changes says.
    var changes = ""
    /// The answers, each by its thread.
    var replies = [String: String]()
    /// The comment being written on a line of each file.
    var lines = [String: PullLineDraft]()
    /// The login of who is asked to review it.
    var reviewer = ""

    subscript(reply thread: String) -> String {
        get { replies[thread] ?? "" }
        set { replies[thread] = newValue.isEmpty ? nil : newValue }
    }

    /// It without the fields that are only open; nil where nobody wrote.
    fileprivate var written: PullTalk? {
        var words = self
        if comment.allSatisfy(\.isWhitespace) { words.comment = "" }
        if changes.allSatisfy(\.isWhitespace) { words.changes = "" }
        if reviewer.allSatisfy(\.isWhitespace) { words.reviewer = "" }
        words.replies = replies.filter { !$0.value.allSatisfy(\.isWhitespace) }
        words.lines = lines.filter(\.value.written)
        return words == PullTalk() ? nil : words
    }
}

/// What is written in one workspace's Changes and about its pull requests,
/// until it is sent. The pages of every window write in the same words.
@MainActor @Observable
final class WorkWords {
    /// The next commit's message, and the last one's where it is amended.
    var message = CommitWords(text: "", proposed: "") { didSet { tell() } }
    var amended = CommitWords(text: "", proposed: "") { didSet { tell() } }
    /// The message of a commit in several of a row's repositories.
    var together = CommitWords(text: "", proposed: "") { didSet { tell() } }
    /// Of pull requests that are not opened yet, by their branch.
    var requests = [String: RequestWords]() { didSet { tell() } }
    /// About each pull request, by its number.
    var pulls = [Int: PullTalk]() { didSet { tell() } }
    /// The notes on the changes, for an agent.
    let notes: ReviewBook
    @ObservationIgnored fileprivate var changed: ((WorkWords) -> Void)? {
        didSet { notes.changed = { [weak self] in self?.tell() } }
    }
    private func tell() { changed?(self) }

    /// As this device keeps them, also over an update of the app: what is
    /// added to them later is optional, or none of them can be read again.
    struct Kept: Codable, Equatable {
        var message, amended: CommitWords?
        var requests = [String: RequestWords]()
        var pulls = [Int: PullTalk]()
        var notes = [ReviewComment]()
        /// Those in the field of a file's page.
        var writing = [ReviewComment]()
        var together: CommitWords?
    }

    init(_ kept: Kept = Kept()) {
        notes = ReviewBook(kept.notes, writing: kept.writing)
        if let words = kept.message { message = words }
        if let words = kept.amended { amended = words }
        if let words = kept.together { together = words }
        requests = kept.requests
        pulls = kept.pulls
    }

    fileprivate var kept: Kept {
        Kept(
            message: message.written ? message : nil, amended: amended.written ? amended : nil, requests: requests,
            pulls: pulls.compactMapValues(\.written), notes: notes.notes, writing: notes.writing,
            together: together.written ? together : nil)
    }
}

/// Keeps those words on this device: the system ends an app that is not in
/// front without asking. They go once they were sent or thrown away, with a
/// workspace that is deleted here, and with its computer. A list that lacks
/// their workspace takes none of them: its disk may be away for a while, or
/// its project is added again later.
@MainActor
final class WorkShelf {
    static let shared = WorkShelf(store: DraftArchive.forgets ? nil : .standard)

    /// What words are about: a workspace, by the id its computer gave it, or
    /// a folder there that is in none.
    private struct Place: Codable {
        let owner: FileOwner
        var work: Data
        let folder: Bool
        /// The workspace's folder, where nobody deletes it with Moonship.
        var stays: Data?

        func holds(_ workspace: Data, on profile: Profile) -> Bool {
            !folder && work == workspace && owner.matches(profile)
        }
    }
    private struct Slot: Codable {
        let place: Place
        let words: WorkWords.Kept
        var written: Date?
    }
    private struct Open {
        var place: Place
        let words: WorkWords
        var kept = WorkWords.Kept()
        var written: Date?
        /// The slot as it is stored; nil while nothing is written.
        var data: Data?
    }
    private static let key = "work-words"
    /// More places than anyone has words in, and more bytes than anyone types
    /// in all of them. The chats' words are in the same store, and iOS takes
    /// only so much there. For more than this, the place that was written in
    /// longest ago goes.
    private static let most = 200
    private static let room = 2 << 20
    /// Nobody types as many bytes in one place. A paste that is larger is
    /// not kept, and what was kept there before it stays.
    private static let limit = 256 << 10
    private let store: UserDefaults?
    private var open = [Open]()

    init(store: UserDefaults?) {
        self.store = store
        for data in store?.array(forKey: Self.key) as? [Data] ?? [] {
            guard let slot = try? JSONDecoder().decode(Slot.self, from: data) else { continue }
            add(
                Open(
                    place: slot.place, words: WorkWords(slot.words), kept: slot.words, written: slot.written,
                    data: data))
        }
    }

    /// The words of a workspace, as its computer's `list` has it now, or of a
    /// folder that is in none. What was written in `folder` before the
    /// computer had named the workspace is the workspace's own.
    func words(
        of workspace: Data?, in folder: Data?, among list: [ProjectWorkspace] = [], on profile: Profile
    ) -> WorkWords {
        let stood = folder.map { words(of: $0, folder: true, on: profile) }
        guard let workspace else { return stood ?? WorkWords() }
        let stays = list.first { $0.id.key == workspace }?.stays
        if let stays { settle(workspace, in: stays, among: list, on: profile) }
        let words = words(of: workspace, folder: false, stays: stays, on: profile)
        if let stood { words.notes.take(stood.notes) }
        return words
    }

    private func words(of work: Data, folder: Bool, stays: Data? = nil, on profile: Profile) -> WorkWords {
        let there = open.first {
            $0.place.work == work && $0.place.folder == folder && $0.place.owner.matches(profile)
        }
        if let there { return there.words }
        let words = WorkWords()
        // Of a computer that nobody verified yet nothing is kept.
        if let owner = FileOwner(profile) {
            add(Open(place: Place(owner: owner, work: work, folder: folder, stays: stays), words: words))
        }
        return words
    }

    /// A project that was taken off the list and is added again has another
    /// id there, in the folder it always had: its words are found by that.
    private func settle(_ workspace: Data, in folder: Data, among list: [ProjectWorkspace], on profile: Profile) {
        let known = open.firstIndex { $0.place.holds(workspace, on: profile) }
        let left = open.lastIndex { one in
            one.place.stays == folder && one.place.owner.matches(profile)
                && !list.contains { $0.id.key == one.place.work }
        }
        guard let at = known ?? left, open[at].place.work != workspace || open[at].place.stays != folder else { return }
        (open[at].place.work, open[at].place.stays) = (workspace, folder)
        seal(at)
        write()
    }

    private func add(_ one: Open) {
        open.append(one)
        one.words.changed = { [weak self] in self?.keep($0) }
    }

    private func keep(_ words: WorkWords) {
        guard let at = open.firstIndex(where: { $0.words === words }) else { return }
        let kept = words.kept
        guard kept != open[at].kept else { return }
        (open[at].kept, open[at].written) = (kept, .now)
        seal(at)
        makeRoom(for: at)
        write()
    }

    private func seal(_ at: Int) {
        let one = open[at]
        guard one.kept != .init() else {
            open[at].data = nil
            return
        }
        let slot = Slot(place: one.place, words: one.kept, written: one.written)
        guard let data = try? JSONEncoder().encode(slot), data.count <= Self.limit else { return }
        open[at].data = data
    }

    /// What is being written stays, also where the clock was put back.
    private func makeRoom(for written: Int) {
        func age(_ at: Int) -> Date { open[at].written ?? .distantPast }
        while true {
            let kept = open.indices.filter { open[$0].data != nil }
            let size = kept.reduce(0) { $0 + (open[$1].data?.count ?? 0) }
            guard kept.count > Self.most || size > Self.room,
                let oldest = kept.filter({ $0 != written }).min(by: { age($0) < age($1) })
            else { return }
            // A page that still shows it goes on, and is kept with its next word.
            (open[oldest].kept, open[oldest].data) = (.init(), nil)
        }
    }

    private func write() {
        let slots = open.compactMap(\.data)
        if slots.isEmpty { store?.removeObject(forKey: Self.key) } else { store?.set(slots, forKey: Self.key) }
    }

    /// Whether something was written on a workspace and not sent.
    func holds(_ workspace: ProjectID, on profile: Profile) -> Bool {
        open.contains { $0.data != nil && $0.place.holds(workspace.key, on: profile) }
    }

    /// The workspace was deleted here: what was written on it goes with it.
    func forget(_ workspace: ProjectID, on profile: Profile) {
        open.removeAll { $0.place.holds(workspace.key, on: profile) }
        write()
    }

    /// The computer was removed: what was written on it goes with it.
    func forget(_ computer: UUID) {
        open.removeAll { $0.place.owner.computer == computer }
        write()
    }
}

extension Projects {
    /// The words of a workspace or a folder, as the list has it now.
    func words(of workspace: Data?, in folder: Data?, on host: Computer) -> WorkWords {
        let list = catalog?.workspaces ?? []
        // Each repository of several has words of its own, by its id.
        let others = list.flatMap { item in item.repos.filter { $0.id != item.id }.map(item.alone) }
        return shelf.words(of: workspace, in: folder, among: list + others, on: host.profile)
    }
}

extension ProjectWorkspace {
    /// Its folder, where Moonship only takes it off the list and deletes it
    /// for nobody: the same one, whatever its id is once it is added again.
    fileprivate var stays: Data? { holdsGit && !canDelete ? Data(folder.utf8) : nil }
}
