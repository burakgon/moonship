import Foundation

/// What a computer offers whoever starts work on it (0.50), and a start that
/// makes, clones or adds its folder first: `projects places`, `repositories
/// --all`, `look`, `check`, `left` and `begin`. Each answer is read member by
/// member: what cannot be read is left out, never the whole.
private func path(_ value: ChatValue?) -> String? {
    value?.string.flatMap { $0.hasPrefix("/") && $0.utf8.count <= 4096 && !$0.utf8.contains(0) ? $0 : nil }
}

private func line(_ value: ChatValue?, _ most: Int = 400) -> String { String((value?.string ?? "").prefix(most)) }

/// Where work begins on a computer: its folders for projects, those that agents
/// worked in and that are none yet, and what it has of Git and GitHub.
public struct ComputerPlaces: Equatable, Sendable {
    /// A folder that is no project yet.
    public struct Folder: Equatable, Sendable, Identifiable {
        public let folder: String
        public let repository: RepositoryPlace?
        /// The others it has as remotes, as `server/owner/name`.
        public let upstreams: [String]
        public let git: Bool
        /// The agents that worked in it, and when one last did, in seconds
        /// since 1970.
        public let agents: [String]
        public let last: Double?
        public var id: String { folder }
        public var name: String { folder.split(separator: "/").last.map(String.init) ?? folder }

        init?(_ value: ChatValue) {
            guard let folder = path(value["folder"]) else { return nil }
            self.folder = folder
            repository = value["origin"]?.string.flatMap(RepositoryPlace.init(origin:))
            upstreams = Array((value["remotes"]?.strings ?? []).prefix(64))
            git = value["git"]?.bool ?? false
            agents = (value["agents"]?.strings ?? []).filter(AgentProfile.plainName)
            last = value["last"]?.number.flatMap { $0 > 0 ? $0 : nil }
        }
    }

    public let home: String
    /// Where a new project goes where nobody says another folder.
    public let usual: String
    public let usualThere: Bool
    /// Where the last ones went, the newest first; never the usual one.
    public let last: [String]
    /// The folders for files of all kinds that are there.
    public let general: [String]
    public let git: Bool
    /// The line that installs Git there; empty where none is known.
    public let gitInstall: String
    /// The account of GitHub that is signed in there: empty for none, nil
    /// without its program.
    public let gitHub: String?
    public let folders: [Folder]

    public init?(_ value: ChatValue) {
        guard let home = path(value["home"]), let usual = path(value["usual"]) else { return nil }
        (self.home, self.usual) = (home, usual)
        usualThere = value["usualThere"]?.bool ?? true
        last = Array((value["last"]?.array ?? []).compactMap(path).filter { $0 != usual }.prefix(3))
        general = Array((value["general"]?.array ?? []).compactMap(path).prefix(16))
        git = value["git"]?.bool ?? true
        gitInstall = line(value["gitInstall"])
        gitHub = value["github"]?.string.map { String($0.prefix(100)) }
        folders = Array((value["folders"]?.array ?? []).compactMap(Folder.init).prefix(500))
    }

    /// As a person reads a path there: with `~` for the home folder.
    public func short(_ path: String) -> String {
        guard home != "/", path == home || path.hasPrefix(home + "/") else { return path }
        return "~" + path.dropFirst(home.count)
    }

    /// The whole of what a person wrote, with `~` as it was meant; nil where it
    /// is no path.
    public func whole(_ written: String) -> String? {
        var text = written.trimmingCharacters(in: .whitespacesAndNewlines)
        if text == "~" || text.hasPrefix("~/") { text = home + text.dropFirst() }
        while text.count > 1 && text.hasSuffix("/") { text.removeLast() }
        return path(.string(text))
    }
}

/// The repositories of a person on GitHub, as a computer that is signed in
/// there reads them.
public struct OwnRepositories: Equatable, Sendable {
    public struct Item: Equatable, Sendable, Identifiable {
        /// `owner/name`.
        public let name: String
        public let isPrivate: Bool
        public let about: String
        public var id: String { name }
        public var place: RepositoryPlace? { RepositoryPlace(origin: "\(RepositoryPlace.gitHub)/\(name)") }

        init?(_ value: ChatValue) {
            guard let name = value["name"]?.string, name.utf8.count <= 200, name.split(separator: "/").count == 2 else {
                return nil
            }
            self.name = name
            isPrivate = value["private"]?.bool ?? false
            about = line(value["about"])
        }
    }

    public let login: String
    public let items: [Item]

    public init?(_ value: ChatValue) {
        guard let list = value["repositories"]?.array else { return nil }
        login = line(value["login"], 100)
        items = Array(list.compactMap(Item.init).prefix(2000))
    }
}

/// What came of a look at a repository's address from the computer that would
/// clone it.
public struct AddressLook: Equatable, Sendable {
    public enum State: String, Sendable {
        case open, refused, missing, silent, empty
        /// Git is not on that computer.
        case nogit
    }

    public struct Pull: Equatable, Sendable {
        public let number: Int
        public let title, branch, from: String
    }

    public let state: State
    /// What the server said, one line.
    public let why: String
    public let place: RepositoryPlace?
    /// The branch it starts on, and those the address leads to, where they are
    /// known.
    public let main, branch: String?
    public let pull: Pull?
    /// What would help where it is refused: `github` or `key`; empty for
    /// nothing that Moonship knows.
    public let signIn: String
    /// Where it would go; into a folder of its owner where another one of the
    /// name is there.
    public let folder: String?
    public let byOwner: Bool

    public init?(_ value: ChatValue) {
        guard let state = value["state"]?.string.flatMap(State.init) else { return nil }
        self.state = state
        why = line(value["why"], 2000)
        place = value["origin"]?.string.flatMap(RepositoryPlace.init(origin:))
        func word(_ key: String) -> String? { value[key]?.string.flatMap { $0.isEmpty ? nil : $0 } }
        (main, branch) = (word("default"), word("branch"))
        pull = value["pull"].flatMap { pull in
            pull["number"]?.int.map {
                Pull(
                    number: $0, title: line(pull["title"]), branch: line(pull["branch"], 256),
                    from: line(pull["from"], 256))
            }
        }
        signIn = word("signIn") ?? ""
        folder = path(value["folder"])
        byOwner = value["byOwner"]?.bool ?? false
    }

    /// It can be cloned as far as anybody knows: only a plain refusal stops a
    /// start, never a server that is slow or says nothing.
    public var refuses: Bool { state == .refused || state == .missing }
    /// The repository is there, and not the branch or the pull request that was asked
    /// about: `why` says so.
    public var lacks: Bool { state == .open && branch == nil && pull == nil && !why.isEmpty }
}

/// What stands at a folder before anything is made there.
public struct FolderCheck: Equatable, Sendable {
    public enum Taken: String, Sendable { case project, folder, file }

    public let folder: String
    public let taken: Taken?
    /// The project that it is, by its id.
    public let project: String?
    /// Folders above it that are made with it.
    public let makes: [String]
    public let writes: Bool
    /// A repository or a project around it, by its name.
    public let inside: String?
    /// A folder is there and has nothing in it.
    public let empty: Bool

    public init?(_ value: ChatValue) {
        guard let folder = path(value["folder"]) else { return nil }
        self.folder = folder
        taken = value["taken"]?.string.flatMap(Taken.init)
        project = value["project"]?.string.flatMap { $0.isEmpty ? nil : $0 }
        makes = Array((value["makes"]?.array ?? []).compactMap(path).prefix(32))
        writes = value["writes"]?.bool ?? true
        inside = value["inside"]?["name"]?.string.flatMap { $0.isEmpty ? nil : $0 }
        empty = value["empty"]?.bool ?? false
    }
}

/// A file that no repository has and that work may need, as `.env`.
public struct PrivateFile: Codable, Equatable, Hashable, Sendable, Identifiable {
    /// From the folder of its project on.
    public let path: String
    public let size: Int
    public var id: String { path }

    public init(path: String, size: Int) { (self.path, self.size) = (path, size) }

    init?(_ value: ChatValue) {
        guard let path = value["path"]?.string, !path.isEmpty, path.utf8.count <= 4096, !path.hasPrefix("/"),
            !path.split(separator: "/").contains("..")
        else { return nil }
        self.init(path: path, size: max(0, value["size"]?.int ?? 0))
    }

    static func list(_ value: ChatValue?) -> [PrivateFile] {
        Array((value?.array ?? []).compactMap(PrivateFile.init).prefix(50))
    }
}

/// What another computer would not get of a project by cloning it.
public struct StaysBehind: Equatable, Sendable {
    public let commits, changed: Int
    public let files: [PrivateFile]

    public init(commits: Int = 0, changed: Int = 0, files: [PrivateFile] = []) {
        (self.commits, self.changed, self.files) = (commits, changed, files)
    }

    public init(_ value: ChatValue) {
        self.init(
            commits: max(0, value["commits"]?.int ?? 0), changed: max(0, value["changed"]?.int ?? 0),
            files: PrivateFile.list(value["private"]))
    }

    public var nothing: Bool { commits == 0 && changed == 0 && files.isEmpty }
}

/// A start that makes, clones or adds its folder first, as a computer keeps it
/// and carries it out once, whoever asked for it.
public struct BeginOrder: Codable, Equatable, Sendable {
    public enum Kind: String, Codable, Sendable {
        /// A new folder.
        case new
        case clone
        /// A folder that is there becomes a project.
        case add
    }

    /// The computer that has the project already, and what a clone will lack
    /// of it.
    public struct From: Codable, Equatable, Sendable {
        public let computer, root: String
        public let files: [PrivateFile]

        private enum CodingKeys: String, CodingKey {
            case computer, root
            case files = "private"
        }

        public init(computer: String, root: String, files: [PrivateFile]) {
            (self.computer, self.root, self.files) = (computer, root, files)
        }
    }

    /// What starts once the folder is there; without one it is only made,
    /// cloned or added.
    public struct Start: Codable, Equatable, Sendable {
        /// A file of the first message that comes after the order.
        public struct Awaited: Codable, Equatable, Sendable {
            public let name, from: String
            public init(name: String, from: String) { (self.name, self.from) = (name, from) }
        }

        /// As `--agent` of a start; empty for a Terminal alone.
        public var agent: String
        public var words: String
        public var model, effort, name: String?
        public var standard: Bool?
        public var files: [String]?
        public var awaits: [Awaited]?

        private enum CodingKeys: String, CodingKey {
            case agent, words, model, effort, name, files, awaits
            case standard = "default"
        }

        public init(
            agent: String, words: String, model: String? = nil, effort: String? = nil, name: String? = nil,
            standard: Bool? = nil, files: [String]? = nil, awaits: [Awaited]? = nil
        ) {
            (self.agent, self.words, self.model, self.effort) = (agent, words, model, effort)
            (self.name, self.standard, self.files, self.awaits) = (name, standard, files, awaits)
        }
    }

    public var kind: Kind
    public var folder: String
    public var title: String?
    public var address, branch: String?
    public var pull: Int?
    /// `folder` or `branch`: where the start goes in it.
    public var place: String?
    public var from: From?
    public var start: Start?

    public init(kind: Kind, folder: String) { (self.kind, self.folder) = (kind, folder) }

    init?(_ value: ChatValue?) {
        // Anything but an object raises there, null too.
        guard let value, case .object = value, let data = try? JSONSerialization.data(withJSONObject: value.any),
            let order = try? JSONDecoder().decode(Self.self, from: data)
        else { return nil }
        self = order
    }

    /// The words that `begin` is asked with, under a key of its own: the same
    /// once more does nothing twice.
    public func words(key: String) throws -> [String] {
        let coder = JSONEncoder()
        coder.outputFormatting = [.withoutEscapingSlashes, .sortedKeys]
        let text = String(decoding: try coder.encode(self), as: UTF8.self)
        guard text.utf8.count <= 64 << 10 else { throw WorkspaceIssue.invalid }
        return ["begin", key, text]
    }

    public static func key() -> String { UUID().uuidString.replacing("-", with: "").lowercased() }
}

/// What became of such an order.
public struct Begun: Equatable, Sendable {
    /// The id of the project's own folder.
    public let id: String
    public let folder: String
    /// All is done, and the start with it; else a clone goes on.
    public let there: Bool
    public let terminal: TerminalID?
    /// A new folder has Git, and its first commit.
    public let git, commit: Bool
    public let warning: String

    public init?(_ value: ChatValue) {
        guard let id = value["id"]?.string, !id.isEmpty, let state = value["state"]?.string,
            ["there", "coming"].contains(state)
        else { return nil }
        self.id = id
        folder = path(value["folder"]) ?? ""
        there = state == "there"
        terminal = value["terminal"]?.int.flatMap(TerminalID.init(exactly:)).flatMap { $0 == 0 ? nil : $0 }
        git = value["git"]?.bool ?? true
        commit = value["commit"]?.bool ?? true
        warning = line(value["warning"], 2000)
    }
}

/// A repository that a computer clones as a project: it stands in the list from
/// the press on, until the project's own row takes its place.
public struct ComingProject: Decodable, Equatable, Sendable, Identifiable {
    public enum State: String, Sendable { case cloning, trust, stopping, failed }

    /// The id that the row of its folder will have.
    public let id: ProjectID
    /// That of its order.
    public let key: String
    public let folder, title, address: String
    /// Its chat or its Terminal, where something starts in it.
    public let terminal: TerminalID?
    public let state: State
    public let why, detail: String
    /// A person stopped it: that is why it did not come.
    public let stopped: Bool
    /// Something was written for it.
    public let words: Bool
    /// In seconds since 1970.
    public let since: Double

    private enum Key: String, CodingKey {
        case id, key, folder, title, address, terminal, state, why, detail, stopped, words, since
    }

    public init(from decoder: any Decoder) throws {
        let told = try decoder.container(keyedBy: Key.self)
        func text(_ key: Key) -> String { (try? told.decodeIfPresent(String.self, forKey: key)) ?? "" }
        id = try told.decode(ProjectID.self, forKey: .id)
        folder = try told.decode(String.self, forKey: .folder)
        guard folder.hasPrefix("/"), folder.utf8.count <= 4096, !folder.utf8.contains(0) else {
            throw BridgeFailure.malformed
        }
        (key, address, why, detail) = (text(.key), text(.address), text(.why), text(.detail))
        title = text(.title).isEmpty ? folder.split(separator: "/").last.map(String.init) ?? folder : text(.title)
        terminal = ((try? told.decodeIfPresent(TerminalID.self, forKey: .terminal)) ?? nil).flatMap {
            $0 == 0 ? nil : $0
        }
        // One this app does not know goes on all the same.
        state = State(rawValue: text(.state)) ?? .cloning
        stopped = ((try? told.decodeIfPresent(Bool.self, forKey: .stopped)) ?? nil) == true
        words = ((try? told.decodeIfPresent(Bool.self, forKey: .words)) ?? nil) == true
        since = ((try? told.decodeIfPresent(Double.self, forKey: .since)) ?? nil) ?? 0
    }

    public var repository: RepositoryPlace? { RepositoryPlace(origin: address) }
}

/// How far such a clone is, for whoever shows it.
public struct CloneProgress: Equatable, Sendable {
    public let state: ComingProject.State
    /// One number for the whole.
    public let percent: Int?
    /// The server that nothing comes from.
    public let waits: String
    public let why, detail: String
    /// What it was asked with, and every message written for it since that was
    /// not sent, the first words first.
    public let order: BeginOrder?
    public let said: [String]
    /// The files that went with those, where they lie on that computer.
    public let attached: [Attached]

    public struct Attached: Equatable, Sendable {
        public let name, path: String
        public let bytes: Int?
    }

    public init?(_ value: ChatValue) {
        guard let state = value["state"]?.string else { return nil }
        self.state = ComingProject.State(rawValue: state) ?? .cloning
        percent = value["percent"]?.int.map { min(100, max(0, $0)) }
        waits = line(value["waits"], 200)
        why = line(value["why"], 2000)
        detail = line(value["detail"], 20000)
        order = BeginOrder(value["order"])
        said = value["said"]?.strings ?? []
        attached = (value["attached"]?.array ?? []).prefix(100).compactMap { file in
            guard let path = file["path"]?.string, path.hasPrefix("/") else { return nil }
            return Attached(
                name: file["name"]?.string ?? path.split(separator: "/").last.map(String.init) ?? path, path: path,
                bytes: file["bytes"]?.int)
        }
    }
}
