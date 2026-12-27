import Foundation
import MoonshipBridge

/// A project of a computer, as another one's page names it.
struct StartSource: Codable, Equatable {
    let computer: UUID
    /// Its own folder there.
    let root: String
    let name: String
    /// It is a repository, wherever that is.
    var git = true
}

/// A folder that is no project yet.
struct StartFolder: Codable, Equatable {
    let path: String
    var repository: RepositoryPlace?
    /// Whether it is in Git; nil: nobody looked.
    var git: Bool?

    var name: String { FolderPath.name(path) }
}

/// A repository that is not on the computer yet.
struct StartClone: Codable, Equatable {
    /// With the branch or the pull request its address was about.
    var place: RepositoryPlace
    /// The address as it was pasted, to be mended.
    var typed: String?
    /// Where a person said it goes; nil: where the computer puts it.
    var parent, leaf: String?
    /// The project of another computer it was chosen from.
    var from: StartSource?
    /// Why the last try ended, and what the server said.
    var failed, detail: String?

    /// A person named the folder: a second copy is meant.
    var named: Bool { parent != nil || leaf != nil }
    /// What Git is given.
    var address: String { typed.flatMap { RepositoryPlace.pasted($0) == nil ? nil : $0 } ?? place.address }
}

/// A repository on its way, which the page stands on until its folder is a
/// project.
struct StartComing: Codable, Equatable {
    /// The id that the project will have.
    let id: String
    let folder, title: String
    /// What brought it, to be there again if it fails.
    var clone: StartClone
}

/// A new project: its name as it was typed, and where its folder goes where a
/// person said so.
struct StartNew: Codable, Equatable {
    var computer: UUID?
    var name = ""
    var parent, leaf: String?

    var trimmed: String { name.trimmingCharacters(in: .whitespacesAndNewlines) }
    /// The folder in `parent`: as it was written, else spelled from the name.
    var folder: String? { RepositoryPlace.isAddress(name) ? nil : FolderName.spelled(name).map { leaf ?? $0 } }
}

/// Work in no project: in the home folder, or in another one.
struct StartLoose: Codable, Equatable {
    var computer: UUID?
    var folder: String?
}

/// What is chosen of Existing Project where the list does not have it.
enum StartOther: Codable, Equatable {
    case folder(StartFolder)
    case clone(StartClone)
    /// A project of another computer that has no address to clone from.
    case lost(StartSource)
    case coming(StartComing)
}

/// The branch or the pull request that led to a project of the list.
struct StartWant: Codable, Equatable {
    var branch: String?
    var pull: Int?

    init?(_ place: RepositoryPlace) {
        guard place.branch != nil || place.pull != nil else { return nil }
        (branch, pull) = (place.branch, place.pull)
    }
}

/// Where a start goes, in each of the three ways to begin. The page keeps all
/// three whole: whoever goes from one to another and back finds each as it
/// was left.
struct StartGoals: Codable, Equatable {
    var kind = StartScene.Kind.project
    var other: StartOther?
    var want: StartWant?
    var new = StartNew()
    var loose = StartLoose()

    /// The computer it starts on: a new project and work in none have their
    /// own, `existing` is that of the project.
    func computer(_ existing: UUID?) -> UUID? {
        switch kind {
        case .project: existing
        case .new: new.computer ?? existing
        case .none: loose.computer ?? existing
        }
    }

    /// The repository that is cloned for it, or is on its way.
    var clone: StartClone? {
        guard kind == .project else { return nil }
        return switch other {
        case .clone(let clone)?: clone
        case .coming(let coming)?: coming.clone
        default: nil
        }
    }

    /// The same on another computer than the one they were chosen on: the place
    /// that a person named there is none here.
    var elsewhere: StartGoals {
        var goals = self
        goals.new.parent = nil
        if case .clone(var clone)? = goals.other {
            (clone.parent, clone.leaf) = (nil, nil)
            goals.other = .clone(clone)
        }
        return goals
    }

    /// The folder of one computer that they are about, by its name: on no other
    /// one there is that folder.
    var bound: String? {
        switch (kind, other) {
        case (.none, _): loose.folder.map(FolderPath.name)
        case (.project, .folder(let folder)?): folder.name
        case (.project, .coming(let coming)?): coming.title
        default: nil
        }
    }

    /// The same is chosen: what comes late is an answer to it.
    func same(as other: StartGoals) -> Bool {
        guard kind == other.kind else { return false }
        return switch kind {
        case .project: self.other == other.other
        case .new: new == other.new
        case .none: loose == other.loose
        }
    }

    /// Something of it was written or chosen, and is not to be lost with the
    /// app.
    var holds: Bool { !new.trimmed.isEmpty || other != nil || loose.folder != nil }
}

/// What words are for. Those left for one stay with it while others are
/// written, and are in the field again once the page comes back to it.
enum StartSpot: Hashable {
    /// Nothing is chosen yet: the words go with the page.
    case page
    case project(UUID, root: String)
    case folder(UUID, String)
    /// A repository is the same on every computer; its branches are not.
    case repository(String)
    case new
    case loose(UUID, String)

    init(_ goals: StartGoals, computer: UUID?, root: String?) {
        switch (goals.kind, goals.computer(computer)) {
        case (.new, _): self = .new
        case (.none, let computer?): self = .loose(computer, goals.loose.folder ?? "")
        case (.project, let computer?):
            switch goals.other {
            case .folder(let folder): self = .folder(computer, folder.path)
            case .clone(let clone): self = Self.of(clone.place)
            case .lost(let source): self = .project(source.computer, root: source.root)
            case .coming(let coming): self = .project(computer, root: coming.folder)
            case nil: self = root.map { .project(computer, root: $0) } ?? .page
            }
        default: self = .page
        }
    }

    private static func of(_ place: RepositoryPlace) -> StartSpot {
        let page = place.pull.map { "#\($0)" } ?? place.branch.map { ":" + $0 } ?? ""
        return .repository(place.origin.lowercased() + page)
    }
}

extension FolderPath {
    /// The folder that `path` is in.
    static func above(_ path: String) -> String {
        guard let slash = path.lastIndex(of: "/"), slash != path.startIndex else { return "/" }
        return String(path[..<slash])
    }
}

extension Projects {
    /// The conversations and Terminals in one folder without a project that
    /// `terminal` is one of.
    func loose(_ terminal: TerminalID?) -> ProjectWorkspace? {
        terminal.flatMap { id in catalog?.temps.first { $0.terminals.contains(id) } }
    }

    /// Where a conversation goes on that was in no project, while that can be
    /// taken back.
    func moved(_ terminal: TerminalID) -> MovedWork? {
        catalog?.workspaces.lazy.compactMap { $0.moved.first { $0.terminal == terminal } }.first
    }
}

extension Fleet {
    /// Whether a folder of a computer is the home folder there.
    func isHome(_ folder: String, on host: Computer) -> Bool {
        startDraft.facts.places[host.id].map { $0.home == folder } ?? (FolderPath.short(folder) == "~")
    }
}
