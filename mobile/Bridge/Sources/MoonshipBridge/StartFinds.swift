import Foundation

/// The one list behind the name of a project on a start's page: a person's
/// projects of all computers by when they last wrote in one, and once letters
/// are typed the folders that are no project yet and the repositories on their
/// GitHub. All of it was fetched before, so that what is typed goes nowhere.
public struct StartFinds: Equatable, Sendable {
    public struct Project: Equatable, Sendable {
        /// Its own folder, which is what a computer knows it by.
        public var root: String
        public var name: String
        /// When a person last wrote in it, in seconds since 1970.
        public var wrote: Double
        public var repository: RepositoryPlace?
        public var upstreams: [String]
        /// It is a repository, wherever that is.
        public var git: Bool
        public var archived: Bool
        /// It is being cloned.
        public var coming: Bool

        public init(
            _ name: String, root: String, wrote: Double = 0, repository: RepositoryPlace? = nil,
            upstreams: [String] = [], git: Bool = true, archived: Bool = false, coming: Bool = false
        ) {
            (self.name, self.root, self.wrote, self.repository) = (name, root, wrote, repository)
            (self.upstreams, self.git, self.archived, self.coming) = (upstreams, git, archived, coming)
        }
    }

    /// A computer and what it told of itself.
    public struct Machine: Equatable, Sendable, Identifiable {
        public let id: UUID
        public var name: String
        public var reached: Bool
        public var projects: [Project]
        public var places: ComputerPlaces?

        public init(
            _ name: String, id: UUID = UUID(), reached: Bool = true, projects: [Project] = [],
            places: ComputerPlaces? = nil
        ) {
            (self.id, self.name, self.reached) = (id, name, reached)
            (self.projects, self.places) = (projects, places)
        }

        /// The folders there that are no project.
        public var folders: [ComputerPlaces.Folder] {
            (places?.folders ?? []).filter { folder in !projects.contains { $0.root == folder.folder } }
        }

        func short(_ path: String) -> String { places?.short(path) ?? path }
        func above(_ path: String) -> String {
            short(path.lastIndex(of: "/").map { $0 == path.startIndex ? "/" : String(path[..<$0]) } ?? path)
        }

        /// Whether that very repository is there, as a project or as a folder.
        func has(_ place: RepositoryPlace) -> Bool {
            (projects.map(\.repository) + folders.map(\.repository)).contains {
                $0.map { RepositoryPlace.same($0.origin, place.origin) } ?? false
            }
        }
    }

    public enum Scope: Equatable, Sendable {
        case all
        /// Clone Repository…: repositories alone.
        case repositories
        /// Open Folder…: on which computer.
        case computers
        /// What a conversation can go to, which stays on its computer.
        case alone(UUID)
    }

    public enum Group: Equatable, Sendable { case projects, folders, own, gitHub, address, computers }

    /// What a row has at its right.
    public enum Side: Equatable, Sendable {
        case path(String)
        case cloning, off, archived
        /// It is on this computer, and on so many more.
        case on(String, more: Int)
        case isPublic, isPrivate
        case server(String)
    }

    public struct Row: Equatable, Sendable, Identifiable {
        public enum What: Equatable, Sendable {
            case project(Project)
            case folder(ComputerPlaces.Folder)
            case repository(RepositoryPlace)
            case computer(String)
        }

        public let what: What
        public let group: Group
        /// Whose it is.
        public let machine: UUID?
        /// The name of that computer, where it has to be said.
        public var computer: String?
        public var side: Side?

        public var id: String {
            let own =
                switch what {
                case .project(let project): "project " + project.root
                case .folder(let folder): "folder " + folder.folder
                case .repository(let place): "repository " + place.origin.lowercased()
                case .computer: "computer"
                }
            return own + " " + (machine?.uuidString ?? "")
        }
    }

    public var machines: [Machine]
    /// The computer that the page stands on.
    public var page: UUID?
    /// The repositories on the person's GitHub, and what GitHub itself found
    /// for the words, which only Clone Repository… asks for.
    public var own: [OwnRepositories.Item]
    public var found: [OwnRepositories.Item]

    public init(
        _ machines: [Machine], page: UUID? = nil, own: [OwnRepositories.Item] = [], found: [OwnRepositories.Item] = []
    ) {
        (self.machines, self.page, self.own, self.found) = (machines, page, own, found)
    }

    public var several: Bool { machines.count > 1 }
    public var hasProjects: Bool { machines.contains { $0.projects.contains { !$0.archived } } }

    private var standing: Machine? { machines.first { $0.id == page } }

    private static func plain(_ text: String) -> String {
        text.folding(
            options: [.diacriticInsensitive, .widthInsensitive, .caseInsensitive],
            locale: Locale(identifier: "en_US_POSIX")
        ).replacing("ı", with: "i")
    }

    public static func trimmed(_ text: String) -> String { text.trimmingCharacters(in: .whitespacesAndNewlines) }

    /// The rows for what is typed, in the order they stand in.
    public func rows(_ typed: String, _ scope: Scope = .all) -> [Row] {
        let typed = Self.trimmed(typed)
        let words = Self.plain(typed).split(whereSeparator: \.isWhitespace)
        func hit(_ text: String) -> Bool {
            let text = Self.plain(text)
            return words.allSatisfy(text.contains)
        }
        switch scope {
        case .computers:
            return machines.filter { hit($0.name) }.map {
                Row(what: .computer($0.name), group: .computers, machine: $0.id, side: $0.reached ? nil : .off)
            }
        case .alone(let id):
            guard let machine = machines.first(where: { $0.id == id }) else { return [] }
            let none = !machine.projects.contains { !$0.archived }
            return projects(of: [machine]) { hit($0.name) && !$0.coming && (!$0.archived || !words.isEmpty) }
                + folders(of: [machine], asked: !words.isEmpty || none) { folder, _ in hit(folder.name) }
        case .all, .repositories: break
        }
        if let place = RepositoryPlace.pasted(typed) { return [Self.address(place)] }
        var rows = [Row]()
        if scope == .all {
            rows += projects(of: machines) { project in
                (!project.archived || !words.isEmpty) && hit(project.name + " " + machineName(of: project))
            }
            rows += folders(of: machines, asked: !words.isEmpty || !hasProjects) { hit($0.name + " " + $1.name) }
        }
        if scope == .repositories || !words.isEmpty {
            rows += repositories(own, .own) { hit($0.name) }
            if scope == .repositories {
                rows += repositories(found, .gitHub) { item in !own.contains { $0.name == item.name } }
            }
            // Owner and name alone are GitHub's, where nothing else is meant.
            if let place = RepositoryPlace.sought(typed),
                !rows.contains(where: { $0.what == .repository(place) })
            {
                rows.append(Self.address(place))
            }
        }
        return rows
    }

    private func machineName(of project: Project) -> String {
        machines.first { $0.projects.contains(project) }?.name ?? ""
    }

    private static func address(_ place: RepositoryPlace) -> Row {
        Row(what: .repository(place), group: .address, machine: nil, side: .server(place.server))
    }

    private func projects(of machines: [Machine], where fits: (Project) -> Bool) -> [Row] {
        let all = machines.enumerated().flatMap { at, machine in
            machine.projects.enumerated().map { (machine: machine, at: at, place: $0.offset, project: $0.element) }
        }
        func alike(_ one: Project, _ other: Project) -> Bool { Self.plain(one.name) == Self.plain(other.name) }
        return all.filter { fits($0.project) }
            .sorted { one, two in
                if one.project.archived != two.project.archived { return two.project.archived }
                if one.project.wrote != two.project.wrote { return one.project.wrote > two.project.wrote }
                return (one.at, one.place) < (two.at, two.place)
            }
            .map { one in
                let twins = all.filter { alike($0.project, one.project) }
                let far = one.machine.id != page || twins.contains { $0.machine.id != one.machine.id }
                let side: Side? =
                    if one.project.coming { .cloning } else if !one.machine.reached {
                        .off
                    } else if one.project.archived {
                        .archived
                    } else if twins.count(where: { $0.machine.id == one.machine.id }) > 1 {
                        .path(one.machine.above(one.project.root))
                    } else { nil }
                return Row(
                    what: .project(one.project), group: .projects, machine: one.machine.id,
                    computer: machines.count > 1 && far ? one.machine.name : nil, side: side)
            }
    }

    private func folders(
        of machines: [Machine], asked: Bool, where fits: (ComputerPlaces.Folder, Machine) -> Bool
    ) -> [Row] {
        guard asked else { return [] }
        return machines.filter(\.reached).flatMap { machine in
            machine.folders.filter { fits($0, machine) }.map {
                Row(
                    what: .folder($0), group: .folders, machine: machine.id,
                    computer: machines.count > 1 ? machine.name : nil, side: .path(machine.above($0.folder)))
            }
        }
    }

    private func repositories(
        _ items: [OwnRepositories.Item], _ group: Group, where fits: (OwnRepositories.Item) -> Bool
    ) -> [Row] {
        items.compactMap { item in
            guard fits(item), let place = item.place, standing?.has(place) != true else { return nil }
            let on = machines.filter { $0.id != page && $0.has(place) }
            return Row(
                what: .repository(place), group: group, machine: nil,
                side: on.first.map { .on($0.name, more: on.count - 1) } ?? (item.isPrivate ? .isPrivate : .isPublic))
        }
    }

    /// What was found later joins below what stands there already, so that no
    /// row moves under a finger.
    public static func joined(_ found: [Row], to shown: [Row]) -> [Row] {
        let now = Dictionary(found.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
        let known = Set(shown.map(\.id))
        return shown.compactMap { now[$0.id] } + found.filter { !known.contains($0.id) }
    }

    /// What always stands under the rows.
    public enum Foot: Hashable, Sendable {
        case newProject(named: String)
        case signIn, allProjects, openFolder, cloneRepository
    }

    public func feet(_ typed: String, _ scope: Scope = .all, found rows: [Row], signedIn: Bool = true) -> [Foot] {
        let typed = Self.trimmed(typed)
        switch scope {
        case .alone: return [.openFolder]
        case .computers: return [.allProjects]
        case .repositories:
            return
                (typed.isEmpty || !rows.isEmpty || RepositoryPlace.isAddress(typed) ? [] : [.newProject(named: typed)])
                + (signedIn ? [] : [.signIn]) + [.allProjects]
        case .all:
            let new = typed.isEmpty ? !hasProjects && rows.isEmpty : rows.isEmpty && !RepositoryPlace.isAddress(typed)
            return (new ? [.newProject(named: typed)] : []) + [.openFolder, .cloneRepository]
        }
    }

    /// The computers that could not be asked.
    public var silent: [String] { machines.filter { !$0.reached }.map(\.name) }

    /// What is said beside the rows.
    public enum Said: Equatable, Sendable {
        /// GitHub has not answered yet: what is found may be more by then.
        case looking
        /// Nothing was found, and these could not be asked.
        case nothing(silent: [String])
        /// An address can be pasted, and one's own are listed once one is signed in.
        case address
        case noProject
    }

    /// Nothing is said to be missing before all have answered, and who is signed
    /// in is not told to do so.
    public func said(
        _ typed: String, _ scope: Scope = .all, found rows: [Row], signedIn: Bool = true, looking: Bool = false
    ) -> Said? {
        if looking, scope == .all || scope == .repositories { return .looking }
        guard rows.isEmpty else { return nil }
        if !Self.trimmed(typed).isEmpty { return .nothing(silent: silent) }
        return switch scope {
        case .repositories: signedIn ? nil : .address
        case .computers: nil
        case .all, .alone: .noProject
        }
    }

    /// The folders that agents worked in, where there is no project yet: of the
    /// computer of the page, or of the first that has some.
    public func worked(_ most: Int = 4) -> (machine: Machine, folders: [ComputerPlaces.Folder])? {
        let order = machines.filter { $0.id == page } + machines.filter { $0.id != page }
        for machine in order where machine.reached {
            let folders = machine.folders.filter { !$0.agents.isEmpty }.prefix(most)
            if !folders.isEmpty { return (machine, Array(folders)) }
        }
        return nil
    }

    /// What it means to begin on another computer in what is chosen here.
    public enum Standing: Equatable, Sendable {
        /// It is there, as a project of the list or as a folder; `of`: whose it
        /// is, where it is a fork of it.
        case project(root: String, of: String?)
        case folder(ComputerPlaces.Folder, of: String?)
        case cloned
        case missing
        case off
    }

    /// The same project is the one with the same address, server and owner
    /// included; a folder that knows that one only as another remote is a fork
    /// of it. A name alone says nothing.
    public static func standings(of place: RepositoryPlace?, on machine: Machine) -> [Standing] {
        guard machine.reached else { return [.off] }
        guard let place else { return [.missing] }
        func same(_ other: RepositoryPlace?) -> Bool {
            other.map { RepositoryPlace.same($0.origin, place.origin) } ?? false
        }
        func forks(_ upstreams: [String]) -> Bool { upstreams.contains { RepositoryPlace.same($0, place.origin) } }
        let projects = machine.projects.filter { !$0.archived && !$0.coming }
        let there =
            projects.filter { same($0.repository) }.map { Standing.project(root: $0.root, of: nil) }
            + machine.folders.filter { same($0.repository) }.map { .folder($0, of: nil) }
        if !there.isEmpty { return there }
        let forks =
            projects.filter { forks($0.upstreams) }.map { Standing.project(root: $0.root, of: $0.repository?.shown) }
            + machine.folders.filter { forks($0.upstreams) }.map { .folder($0, of: $0.repository?.shown) }
        return forks.isEmpty ? [.cloned] : forks
    }
}
