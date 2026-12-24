import Foundation

/// What a phone does of a project's work (0.29): its actions, and the pull
/// request of a workspace. Each answer is read member by member: what
/// cannot be read is left out, never the whole.
extension Bridge {
    /// A `projects` request whose answer is JSON of its own shape: the
    /// object, or the computer's words where it refused.
    public func projectAnswer(_ args: [String]) async throws -> ChatValue {
        let call = ProjectRequest(args: args, connection: projectConnection)
        guard case .projects(let data) = try await request(.projects(call)) else { throw BridgeFailure.malformed }
        return try ProjectAnswer.read(data)
    }
}

enum ProjectAnswer {
    static func read(_ data: Data) throws -> ChatValue {
        var r = Reader(data)
        let tag = try r.u8()
        if tag == 4 { throw BridgeFailure.remote(try r.string()) }
        guard tag == 18 else { throw BridgeFailure.malformed }
        let json = try r.blob()
        guard r.available == 0, json.count <= 8 << 20,
            let object = try? JSONSerialization.jsonObject(with: json) as? [String: Any]
        else { throw BridgeFailure.malformed }
        return ChatValue(object)
    }
}

/// An action of a project, as `projects actions FOLDER` lists it.
public struct ProjectAction: Equatable, Sendable, Identifiable {
    public let id, name, command, icon: String
    /// own, repository or setup.
    public let source: String
    /// When it runs by itself: "" when pressed, made, deleting.
    public let when: String
    /// A repository's that runs by itself is allowed to.
    public let on: Bool
    /// Its address opens in the browser once it is up.
    public let opens: Bool
    /// What the question shows of a repository's action, as its computer
    /// counts it: an allow names it, and one the file changed since is
    /// refused. Empty from a computer of before.
    public let hash: String

    init?(_ value: ChatValue) {
        guard let name = value["name"]?.string, !name.isEmpty, name.utf8.count <= 200,
            let command = value["command"]?.string, command.utf8.count <= 4096
        else { return nil }
        id = value["id"]?.string ?? name
        self.name = name
        self.command = command
        icon = value["icon"]?.string ?? ""
        source = value["source"]?.string ?? "own"
        when = ["made", "deleting"].contains(value["when"]?.string ?? "") ? value["when"]?.string ?? "" : ""
        on = value["on"]?.bool ?? false
        opens = value["opens"]?.bool ?? false
        hash = value["hash"]?.string.flatMap { $0.utf8.count <= 128 && !$0.contains(where: \.isWhitespace) ? $0 : nil } ?? ""
    }

    /// A repository's that would run by itself and was not allowed: a person
    /// says yes first.
    public var asks: Bool { source == "repository" && !when.isEmpty && !on }
}

/// A project's actions, the one run last, and whether its file is broken.
public struct ProjectActions: Equatable, Sendable {
    public let actions: [ProjectAction]
    public let last: String
    public let broken: Bool

    public init?(_ value: ChatValue) {
        guard let list = value["actions"]?.array else { return nil }
        actions = Array(list.compactMap(ProjectAction.init).prefix(100))
        last = value["last"]?.string ?? ""
        broken = value["broken"]?.bool ?? false
    }
}

/// What listens on a workspace's ports, as `projects ports ID` tells it.
public struct WorkspaceServers: Equatable, Sendable {
    /// The first of the ports that the programs of a Terminal have, by that
    /// Terminal. Whatever runs outside Moonship is left out.
    public let ports: [TerminalID: Int]

    public init(_ value: ChatValue) {
        let taken = (value["inUse"]?.array ?? []).compactMap { one -> (TerminalID, Int)? in
            guard let port = one["port"]?.int, (1...65535).contains(port),
                let terminal = one["terminal"]?.int.flatMap(TerminalID.init(exactly:)), terminal != 0
            else { return nil }
            return (terminal, port)
        }
        ports = Dictionary(taken, uniquingKeysWith: min)
    }
}

/// A workspace's pull request as `projects pull-page ID [NUMBER]` reads it.
public struct PullPage: Equatable, Sendable {
    public struct Check: Equatable, Sendable, Identifiable {
        public let name, state, job, url: String
        public let required: Bool
        public let seconds: Double
        public var id: String { name + "\u{1}" + job }
        public var failed: Bool { state == "failing" }
    }

    public struct Comment: Equatable, Sendable, Identifiable {
        public let id, author, body, kind, url: String
        public let at: Double
        /// owner, member or collaborator of the repository, empty for
        /// anyone else; nil from a computer that does not say.
        public let role: String?
        /// Someone outside the repository wrote it: a person reads it
        /// before an agent does.
        public var outside: Bool { role == "" }
    }

    /// Who was asked to review it, or did.
    public struct Reviewer: Equatable, Sendable {
        public let name: String
        /// approved, changes, commented, dismissed or requested.
        public let state: String
    }

    public struct Thread: Equatable, Sendable, Identifiable {
        public let id, path: String
        public let line: Int
        /// The line is counted in the file as it was before the change; nil
        /// from a computer before 0.34, which does not say.
        public let old: Bool?
        public let resolved, outdated: Bool
        public let comments: [Comment]
    }

    public let number: Int
    public let title, url, state, author, branch, base, head: String
    /// yes, no or unknown.
    public let mergeable: String
    public let blocked: String
    /// approved, changes, required or none.
    public let review: String
    public let checksState: String
    public let methods: [String]
    public let write: Bool
    public let added, removed, files: Int
    public let checks: [Check]
    public let threads: [Thread]
    /// What was said of the whole: reviews and comments, oldest first.
    public let comments: [Comment]
    /// Who reads it on GitHub: their own comments say "(you)".
    public let viewer: String
    public let host: String
    /// What the watcher did not tell the agent yet (0.29's repair), in words.
    public private(set) var untold: String
    /// Comments by people outside the repository that were not handed to
    /// the agent yet: a person reads them first.
    public private(set) var outside: Int
    /// Whether the agent hears of its news by itself; nil where the computer
    /// watches it for nobody, as one that is not the branch's own.
    public private(set) var watch: Bool?
    public let reviewers: [Reviewer]
    /// Its place in the merge queue; 0 where it is in none.
    public let queue: Int
    /// The method it merges itself with once its checks pass; empty where
    /// it does not.
    public let auto: String
    /// Its base takes merges from the merge queue alone.
    public let queues: Bool

    /// The page of an answer; nil where the workspace has none.
    public init?(answer: ChatValue) {
        guard let page = answer["pull"], page.object != nil, let number = page["number"]?.int, number > 0,
            let head = page["head"]?.string
        else { return nil }
        func text(_ key: String, _ most: Int = 2000) -> String { String((page[key]?.string ?? "").prefix(most)) }
        self.number = number
        title = text("title", 400)
        url = text("url")
        state = text("state", 20)
        author = text("author", 100)
        branch = text("branch", 256)
        base = text("base", 256)
        self.head = head
        mergeable = text("mergeable", 20)
        blocked = text("blocked")
        review = text("review", 20)
        checksState = text("checks_state", 20)
        methods = (page["methods"]?.strings ?? []).filter { ["merge", "squash", "rebase"].contains($0) }
        write = page["write"]?.bool ?? false
        added = max(0, page["added"]?.int ?? 0)
        removed = max(0, page["removed"]?.int ?? 0)
        files = max(0, page["files"]?.int ?? 0)
        host = text("host", 40).isEmpty ? "GitHub" : text("host", 40)
        checks = (page["checks"]?.array ?? []).prefix(200).compactMap { check in
            guard let name = check["name"]?.string else { return nil }
            return Check(
                name: String(name.prefix(200)), state: check["state"]?.string ?? "neutral",
                job: check["job"]?.string ?? "", url: check["url"]?.string ?? "",
                required: check["required"]?.bool ?? false, seconds: max(0, check["seconds"]?.number ?? 0))
        }
        func comments(_ list: [ChatValue]?) -> [Comment] {
            (list ?? []).prefix(100).compactMap { comment in
                guard let id = comment["id"]?.string else { return nil }
                return Comment(
                    id: id, author: comment["author"]?.string ?? "", body: String((comment["body"]?.string ?? "").prefix(20000)),
                    kind: comment["kind"]?.string ?? "comment", url: String((comment["url"]?.string ?? "").prefix(2000)),
                    at: comment["at"]?.number ?? 0, role: comment["role"]?.string)
            }
        }
        threads = (page["threads"]?.array ?? []).prefix(200).compactMap { thread in
            guard let id = thread["id"]?.string, !id.isEmpty else { return nil }
            return Thread(
                id: id, path: thread["path"]?.string ?? "", line: max(0, thread["line"]?.int ?? 0),
                old: thread["old"]?.bool, resolved: thread["resolved"]?.bool ?? false,
                outdated: thread["outdated"]?.bool ?? false,
                comments: comments(thread["comments"]?.array))
        }
        self.comments = comments(page["comments"]?.array)
        viewer = text("viewer", 100)
        untold = String((answer["untold"]?.string ?? page["untold"]?.string ?? "").prefix(4000))
        watch = answer["watch"]?.bool
        outside = max(0, min(answer["outside"]?.int ?? 0, 10000))
        reviewers = (page["reviewers"]?.array ?? []).prefix(100).compactMap { reviewer in
            guard let name = reviewer["name"]?.string, !name.isEmpty else { return nil }
            return Reviewer(name: String(name.prefix(100)), state: reviewer["state"]?.string ?? "")
        }
        queue = max(0, page["queue"]?.int ?? 0)
        auto = text("auto", 20)
        queues = page["queueRequired"]?.bool ?? false
    }

    public var openThreads: [Thread] { threads.filter { !$0.resolved } }
    /// The page as an act answered it, which has only the request itself:
    /// what the watcher said of it stays as `page` had it.
    public func keeping(_ page: PullPage) -> PullPage {
        var next = self
        (next.untold, next.outside, next.watch) = (page.untold, page.outside, page.watch)
        return next
    }
    /// It can still be merged or closed.
    public var live: Bool { state == "open" || state == "draft" }
    /// Those whose review says `state`, by name.
    public func reviewers(who state: String) -> [String] { reviewers.filter { $0.state == state }.map(\.name) }
    public var failing: [Check] { checks.filter(\.failed) }
    /// GitHub refuses a merge now, for the reason in `blocked`. Checks that
    /// did not pass and that no rule asks for hold none back.
    public var refusesMerge: Bool { !blocked.isEmpty && blocked != "Some checks did not pass." }
    public var page: URL? { url.hasPrefix("https://") || url.hasPrefix("http://") ? URL(string: url) : nil }
}

/// What the watcher saw of a workspace's pull request, for its row.
public struct PullNote: Equatable, Sendable {
    public let workspace: String
    public let number: Int
    /// open, draft, merged or closed.
    public let state: String
    /// failing, running, passing or none.
    public let checks: String
    public let conflict: Bool
    /// changes, approved, required or none.
    public let review: String
    /// What it is called and where it stands on GitHub; empty where the
    /// computer does not say.
    public let title: String
    private let url: String
    public var page: URL? { url.hasPrefix("https://") || url.hasPrefix("http://") ? URL(string: url) : nil }

    /// That of `workspace`, or of one of a workspace's repositories.
    init?(_ item: ChatValue, of workspace: String) {
        guard let number = item["number"]?.int, number > 0 else { return nil }
        self.workspace = workspace
        self.number = number
        state = item["state"]?.string ?? "open"
        checks = item["checks"]?.string ?? "none"
        conflict = item["conflict"]?.bool ?? false
        review = item["review"]?.string ?? "none"
        title = String((item["title"]?.string ?? "").prefix(512))
        url = item["url"]?.string ?? ""
    }

    /// As the look at a branch names its pull request.
    init(_ pull: ShipStatus.PullRequest, of workspace: String) {
        self.workspace = workspace
        number = pull.number
        state = pull.state.rawValue
        checks = pull.checks.rawValue
        conflict = false
        review = "none"
        title = String(pull.title.prefix(512))
        url = pull.url
    }

    /// Each workspace's of a `pulls` answer. A repository beside a row's own
    /// has one by its own id.
    public static func list(_ answer: ChatValue) -> [String: PullNote] {
        var notes = [String: PullNote]()
        for item in (answer["pulls"]?.array ?? []).prefix(500) {
            guard let workspace = item["workspace"]?.string, !workspace.isEmpty else { continue }
            notes[workspace] = PullNote(item, of: workspace) ?? notes[workspace]
        }
        return notes
    }

    /// The one of several that needs a look first: what fails, then what is
    /// in conflict with its base, what waits for a person, what is on its way,
    /// what is open and what is over. Of two alike the one that comes first.
    public static func first(of notes: [PullNote]) -> PullNote? {
        notes.enumerated().min { ($0.element.need, $0.offset) < ($1.element.need, $1.offset) }?.element
    }

    private var need: Int {
        switch state {
        case "merged": 5
        case "closed": 6
        case _ where checks == "failing": 0
        case _ where conflict: 1
        case _ where checks == "waiting": 2
        case _ where checks == "running": 3
        default: 4
        }
    }
}
