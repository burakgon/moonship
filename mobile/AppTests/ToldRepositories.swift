import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// The examples of what a computer tells of several Git repositories: the
/// window's, Android's and its own tests read the same two files.
enum Told {
    private final class Here {}

    private static func file(_ name: String) throws -> [String: Any] {
        let url = try #require(Bundle(for: Here.self).url(forResource: name, withExtension: "json"))
        return try #require(JSONSerialization.jsonObject(with: Data(contentsOf: url)) as? [String: Any])
    }

    /// One of `part` ("lists", "changes", "works") by its name.
    static func repositories(_ part: String, _ name: String) throws -> [String: Any] {
        try #require((file("told")[part] as? [String: Any])?[name] as? [String: Any])
    }

    /// An item of a chat whose project has several, by its name: as its
    /// program says it, and as the app holds it.
    static func said(_ name: String) throws -> [String: Any] {
        try #require(file("several")[name] as? [String: Any])
    }
    static func turn(_ name: String) throws -> ChatItem { try #require(ChatItem(json: said(name))) }

    static func words(_ name: String) throws -> String { try #require(file("several")[name] as? String) }

    static func text(_ object: Any) -> String {
        String(decoding: (try? JSONSerialization.data(withJSONObject: object)) ?? Data(), as: UTF8.self)
    }

    /// The Turkish of a sentence of the app.
    static func turkish(_ key: String, _ arguments: any CVarArg...) throws -> String {
        let bundle = try #require(Bundle.main.path(forResource: "tr", ofType: "lproj").flatMap(Bundle.init(path:)))
        return String(format: bundle.localizedString(forKey: key, value: nil, table: nil), arguments: arguments)
    }
}

/// A computer whose project has several repositories, as `Told` has it, and
/// what a tick, a commit and a push make of them there.
@MainActor final class ToldRepositories {
    struct Repository {
        let id, name, folder, branch: String
        /// Its changed files, and whether each is staged.
        var files: [(path: String, staged: Bool)]
        var ahead: Int
        /// The look at all of them, but for what is told above.
        var look: [String: Any]
        /// Its folder is not there.
        var isGone = false
        /// Its folder is there, and Git's own in it is not.
        var isBare = false
    }

    private(set) var computer: ScriptedComputer!
    let row: String
    var repositories: [Repository]
    /// Why the next commit or push of one of them is refused, by its name.
    var refuses = [String: String]()
    /// Whether a push of one runs hooks.
    var hooks = Set<String>()
    /// The questions that are not answered for now: "ship web", "commit web".
    var holds = Set<String>()
    /// Those whose next commit goes, and whose answer cannot be read.
    var loses = Set<String>()
    /// What was committed and pushed there, in its order: "commit web: Fix".
    private(set) var did = [String]()
    /// The page that shows them.
    let page = Repositories.Page()

    var host: Computer { computer.host }
    var terminal: Terminal { computer.terminal }

    typealias Answers = [String: ([String]) -> String?]

    /// `row`: which row of the list the Terminal is in, `only` the names of
    /// those that are left in it, and `more` those of others that are in it
    /// too. `change` makes the computer's look at them another one before it
    /// is told. `make`: the computer that answers so, as that of a `Stage`.
    init(
        _ name: String, row at: Int, only: [String]? = nil, more: [String] = [],
        _ change: (inout [Repository]) -> Void = { _ in },
        make: (Answers) async throws -> ScriptedComputer = { try await ScriptedComputer($0) }
    ) async throws {
        var list = try Told.repositories("lists", name)
        var rows = try #require(list["workspaces"] as? [[String: Any]])
        let changes = try Told.repositories("changes", name)
        let others = more.enumerated().map { i, name -> [String: Any] in
            let (id, folder) = (String(format: "%032x", 0xa0 + i), "/home/dev/" + name)
            return ["id": id, "name": name, "at": "../" + name, "folder": folder, "source": folder, "branch": "main"]
        }
        func left(_ all: Any?) -> [[String: Any]] {
            (all as? [[String: Any]] ?? []).filter { only?.contains($0["name"] as? String ?? "") != false }
        }
        rows[at]["terminals"] = [1]
        rows[at]["repositories"] = left(rows[at]["repositories"]) + others
        list["workspaces"] = rows
        row = try #require(rows[at]["id"] as? String)
        try #require(changes["workspace"] as? String == row)
        repositories = (left(changes["repositories"]) + others).map { look in
            let count = look["files"] as? Int ?? 0
            let staged = look["staged"] as? Int ?? 0
            return Repository(
                id: look["id"] as? String ?? "", name: look["name"] as? String ?? "",
                folder: look["folder"] as? String ?? "", branch: look["branch"] as? String ?? "",
                files: (0..<count).map { ("src/\($0).rs", $0 < staged) }, ahead: look["ahead"] as? Int ?? 0,
                look: look, isGone: look["problem"] as? String == RepositoryWords.gone)
        }
        change(&repositories)
        computer = try await make([
            "list": { [unowned self] _ in
                var rows = rows
                rows[at]["repositories"] = (rows[at]["repositories"] as? [[String: Any]] ?? []).map { one in
                    let isGone = repositories.first { $0.id == one["id"] as? String }?.isGone == true
                    return one.merging(isGone ? ["missing": true] : [:]) { $1 }
                }
                return Told.text(list.merging(["workspaces": rows]) { $1 })
            },
            "ship": { [unowned self] in answer($0) { $1.count > 2 ? light : whole($0) } },
            "stage": { [unowned self] in answer($0) { stage($0, $1, true) } },
            "unstage": { [unowned self] in answer($0) { stage($0, $1, false) } },
            "commit": { [unowned self] in answer($0) { commit($0, $1) } },
            "push": { [unowned self] in answer($0) { push($0, $1) } },
            "pr": { [unowned self] in answer($0) { request($0, $1) } },
        ])
        host.selected = 1
        // Files: a name of its own in each, and one that all of them have.
        let place = rows[at]["folder"] as? String ?? "/"
        var facts = host.facts[1] ?? Facts(id: 1)
        facts.folder = place
        host.facts[1] = facts
        computer.root = (place, rows[at]["git"] as? Bool ?? true)
        for one in repositories {
            let texts = ["README.md": "# \(one.name)\n", "src/\(one.name).rs": "// \(one.name)\n"]
            computer.kept[one.id] = .init(
                folder: one.folder, branch: one.branch, texts: texts, changed: one.files.map(\.path))
            if one.folder == place { (computer.files, computer.texts) = (Array(texts.keys), texts) }
        }
        if computer.files == nil { (computer.files, computer.texts) = (["notes.md"], ["notes.md": "# Notes\n"]) }
    }

    func stop() { computer.stop() }

    /// The key of one of them.
    func key(_ name: String) -> Data { Data((repositories.first { $0.name == name }?.id ?? "").utf8) }

    func at(_ name: String) throws -> Int { try #require(repositories.firstIndex { $0.name == name }) }

    /// Opens Changes on them, and waits until it stands.
    func open() async throws -> Repositories {
        let several = try #require(host.projects.repositories(of: terminal, on: host))
        arrive(at: several)
        try await computer.until { several.shown }
        return several
    }

    /// Changes come in front, opened anew.
    func arrive(at several: Repositories) { several.arrive(at: terminal, computer: "Office", on: page) }

    func book(_ name: String) -> ChangesBook {
        let book = host.projects.changes(of: terminal, on: host, in: key(name))
        book.show(for: terminal, computer: "Office")
        return book
    }

    /// The names of those with these keys.
    func names(_ keys: [Data]) -> [String] {
        keys.map { key in repositories.first { Data($0.id.utf8) == key }?.name ?? "?" }
    }

    /// Answers what was held back.
    func release() {
        holds = []
        computer.release()
    }

    private func answer(_ words: [String], _ say: (Int, [String]) -> String) -> String? {
        guard let at = repositories.firstIndex(where: { $0.id == words[1] }) ?? (words[1] == row ? 0 : nil) else {
            return "This workspace is not on this computer. Refresh the list."
        }
        return holds.contains(words[0] + " " + repositories[at].name) ? nil : say(at, words)
    }

    private var light: String {
        let clean: [String: Any] = [
            "added": 0, "removed": 0, "complete": true, "behind": 0, "conflicts": 0, "paused": "", "problem": "",
        ]
        let all = repositories.map { one -> [String: Any] in
            if one.isGone || one.isBare {
                let why = one.isGone ? RepositoryWords.gone : "There is no Git repository in this folder."
                return clean.merging(["id": one.id, "name": one.name, "branch": "", "problem": why]) { $1 }
            }
            return clean.merging(one.look) { $1 }.merging([
                "files": one.files.count, "staged": one.files.count(where: \.staged), "ahead": one.ahead,
            ]) { $1 }
        }
        return Told.text(["version": 1, "workspace": row, "repositories": all, "found": [String]()])
    }

    private func whole(_ at: Int) -> String {
        let one = repositories[at]
        if one.isGone { return "This workspace folder moved or is unavailable. Check the folder on this computer." }
        if one.isBare {
            return Told.text([
                "version": 1, "workspace": one.id, "git": false, "branch": "", "head": "", "base": "", "remote": "",
                "target": "", "repo": "", "next": "none", "step": "none", "files": 0, "added": 0, "removed": 0,
                "ahead": 0, "behind": 0, "changes": [String](),
                "why": "Open a Git checkout or initialize this folder with git init.",
            ])
        }
        let waits = one.look["allow"] as? Bool == true
        if let problem = one.look["problem"] as? String, !problem.isEmpty, !waits { return problem }
        let conflicts = one.look["conflicts"] as? Int ?? 0
        var ship: [String: Any] = [
            "version": 1, "workspace": one.id, "branch": one.branch, "head": String(repeating: "a", count: 40),
            "base": "main", "remote": "origin", "target": one.branch, "repo": "acme/" + one.name, "next": "none",
            "step": conflicts > 0 ? "resolve" : !one.files.isEmpty ? "commit" : one.ahead > 0 ? "push" : "none",
            "files": one.files.count, "added": one.look["added"] ?? 0, "removed": one.look["removed"] ?? 0,
            "ahead": one.ahead, "behind": one.look["behind"] ?? 0,
            "changes": one.files.enumerated().map { i, file -> [String: Any] in
                [
                    "path": file.path, "from": "", "status": i < conflicts ? "U" : "M", "staged": file.staged,
                    "unstaged": !file.staged, "added": 1, "removed": 0,
                ]
            },
        ]
        if waits { ship["programs"] = ["allowed": false, "list": [["key": "pre-commit", "hook": true]]] }
        if let why = one.look["why"] as? String { ship["why"] = why }
        if let pull = one.look["pull"] as? [String: Any] {
            ship["pr"] = pull.merging(["title": "Fix", "base": "main"]) { $1 }
        }
        if let paused = one.look["paused"] as? String, !paused.isEmpty {
            let named = one.files.prefix(conflicts).map(\.path)
            ship["paused"] = [
                "operation": paused, "onto": "main", "branch": one.branch, "conflicts": named, "unresolved": named,
            ]
        }
        return Told.text(ship)
    }

    private func stage(_ at: Int, _ words: [String], _ staged: Bool) -> String {
        for i in repositories[at].files.indices where words.dropFirst(3).contains(repositories[at].files[i].path) {
            repositories[at].files[i].staged = staged
        }
        return #"{"version":1,"message":""}"#
    }

    private func commit(_ at: Int, _ words: [String]) -> String {
        let one = repositories[at]
        let staged = one.files.filter(\.staged).map(\.path)
        guard words.count > 3 else {
            return Told.text([
                "version": 1, "key": ScriptedComputer.key, "branch": one.branch, "head": "1", "paths": staged,
                "unstaged": one.files.filter { !$0.staged }.map(\.path), "message": "Change \(one.name)",
                "hooks": false, "signed": false,
            ])
        }
        if let why = refuses.removeValue(forKey: one.name) { return why }
        let named = words.count > 5 ? Array(words[5...]) : staged
        repositories[at].files.removeAll { named.contains($0.path) }
        repositories[at].ahead += 1
        did.append("commit \(one.name): \(words[3])")
        if loses.remove(one.name) != nil { return #"{"version":1"# }
        return #"{"version":1,"message":"Committed."}"#
    }

    private func push(_ at: Int, _ words: [String]) -> String {
        let one = repositories[at]
        guard words.count > 2 else {
            return Told.text([
                "version": 1, "key": ScriptedComputer.key, "branch": one.branch, "head": "1", "remote": "origin",
                "target": one.branch, "destination": "origin/" + one.branch, "setUpstream": false,
                "hooks": hooks.contains(one.name), "signed": false,
            ])
        }
        if let why = refuses.removeValue(forKey: one.name) { return why }
        repositories[at].ahead = 0
        did.append("push \(one.name)")
        return #"{"version":1,"message":"Pushed."}"#
    }

    /// The form of a pull request with its proposed words, and one that is
    /// opened.
    private func request(_ at: Int, _ words: [String]) -> String {
        let one = repositories[at]
        guard words.count > 3 else {
            return Told.text([
                "version": 1, "key": ScriptedComputer.key, "repo": "acme/" + one.name, "branch": one.branch,
                "head": "1", "target": one.branch, "base": "main", "title": "Change \(one.name)", "body": "",
                "draft": false,
            ])
        }
        if let why = refuses.removeValue(forKey: one.name) { return why }
        did.append("open \(one.name): \(words[4])")
        let pull: [String: Any] = [
            "number": 9, "state": "open", "checks": "none", "url": "https://github.com/acme/\(one.name)/pull/9",
        ]
        repositories[at].look["pull"] = pull
        return Told.text([
            "version": 1, "created": true, "pr": pull.merging(["title": words[4], "base": "main"]) { $1 },
        ])
    }
}
