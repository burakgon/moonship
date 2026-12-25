import Foundation
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// One more of its project's repositories for a piece of work: which are
/// offered, what is said while it is made and after, and what is said to
/// those whose agent already runs there.
@MainActor struct JoinRepositoryTests {
    private final class Here {}
    private let english = Bundle(for: Here.self)
    private var turkish: Bundle {
        get throws { try #require(Bundle.main.path(forResource: "tr", ofType: "lproj").flatMap(Bundle.init(path:))) }
    }
    private func id(_ at: Int) -> String { String(format: "%032x", at) }

    /// The rows of a list, on a computer of their own.
    private func rows(
        _ name: String, _ change: (inout [[String: Any]]) -> Void = { _ in }
    ) throws -> (projects: Projects, rows: [ProjectWorkspace]) {
        let host = Computer(Profile(name: "Studio", endpoint: .init(host: "private.invalid", user: "me")))
        host.projects.take(try ProjectCatalog(reading: Data(Told.text(list(name, change)).utf8)), on: host)
        return (host.projects, host.projects.catalog?.workspaces ?? [])
    }

    private func list(
        _ name: String, _ change: (inout [[String: Any]]) -> Void = { _ in }
    ) throws -> [String: Any] {
        var list = try Told.repositories("lists", name)
        var rows = try #require(list["workspaces"] as? [[String: Any]])
        change(&rows)
        list["workspaces"] = rows
        return list
    }

    /// Leaves a row some of its repositories; with none it tells of none.
    private func keep(_ row: inout [String: Any], _ which: (String) -> Bool) {
        let all = (row["repositories"] as? [[String: Any]] ?? []).filter { which($0["name"] as? String ?? "") }
        row["repositories"] = all.isEmpty ? nil : all
    }

    @Test func aWorkIsOfferedWhatItsProjectHasBesideItsOwn() throws {
        let whole = try rows("beside")
        #expect(whole.rows.count == 2 && whole.rows.allSatisfy { whole.projects.lacking($0).isEmpty })
        // By where each comes from: in the work they have other ids. One that
        // is told alone is not told at all, and is the project's own.
        for had in [["web"], []] {
            let (projects, rows) = try rows("beside") { rows in keep(&rows[1]) { had.contains($0) } }
            #expect(projects.lacking(rows[1]).map(\.name) == ["server"])
            #expect(projects.lacking(rows[1]).map(\.id.word) == [id(2)] && projects.lacking(rows[0]).isEmpty)
        }
        let folder = try rows("inside a folder") { rows in keep(&rows[1]) { $0 != "api" } }
        #expect(folder.projects.lacking(folder.rows[1]).map(\.name) == ["api"])
        // One whose folder is gone cannot join.
        let work: [String: Any] = [
            "id": id(9), "name": "fix", "folder": "/w/trees/fix/app", "git": true, "branch": "ms/fix", "stage": "doing",
            "terminals": [Int](), "deletable": true,
        ]
        let inside = try rows("inside a repository") {
            $0.append(work.merging(["project": "app", "root": "/home/dev/app"]) { $1 })
        }
        #expect(inside.projects.lacking(try #require(inside.rows.last)).map(\.name) == ["engine"])
        // Nothing can on a computer that keeps one repository for each project.
        let older = try rows("an earlier version") {
            $0.append(work.merging(["project": "web", "root": "/home/dev/web"]) { $1 })
        }
        #expect(older.rows.count == 2 && older.projects.lacking(older.rows[1]).isEmpty)
        // The project's own row left the list: what it has is not known.
        let alone = try rows("beside") { rows in
            keep(&rows[1]) { $0 == "web" }
            rows.removeFirst()
        }
        #expect(alone.rows.count == 1 && alone.projects.lacking(alone.rows[0]).isEmpty)
    }

    @Test func theWayToItIsSaidAsAnAgentTypesIt() {
        #expect(Joins.way(to: "/w/fix/server", from: "/w/fix/web") == "../server")
        #expect(Joins.way(to: "/w/fix/server", from: "/w/fix/") == "server")
        #expect(Joins.way(to: "/w/b/server", from: "/w/fix/web") == "../../b/server")
        #expect(Joins.way(to: "/w/fix/app/engine", from: "/w/fix/app") == "engine")
    }

    @Test func whatGivesItToAnAgentInATerminalIsSaidAsThatAgentTakesIt() throws {
        func gives(_ agents: String..., at way: String = "../server") throws -> [String?] {
            try [english, turkish].map { Joins.gives(agents, at: way, bundle: $0) }
        }
        #expect(
            try gives("claude") == [
                "Start Claude Code again to give it the folder.",
                "Klasörü vermek için Claude Code ajanını yeniden başlatın.",
            ])
        for (agent, name) in [
            ("antigravity", "Antigravity"), ("codex", "Codex"), ("pi", "Pi"), ("gemini", "Gemini CLI"),
            ("qwen", "Qwen Code"),
        ] {
            #expect(try gives(agent)[0] == "Start \(name) again to give it the folder.")
        }
        #expect(try gives("kimi") == ["Tell Kimi where it is: ../server.", "Kimi ajanına yerini söyleyin: ../server."])
        for (agent, name) in [("opencode", "OpenCode"), ("auggie", "Auggie"), ("cline", "Cline"), ("droid", "Droid")] {
            #expect(try gives(agent)[0] == "Tell \(name) where it is: ../server.")
        }
        #expect(
            try gives("claude", "codex") == [
                "Start its agents again to give them the folder.", "Klasörü vermek için ajanlarını yeniden başlatın.",
            ])
        #expect(
            try gives("opencode", "kimi") == [
                "Tell its agents where it is: ../server.", "Ajanlarına yerini söyleyin: ../server.",
            ])
        // Of both kinds each is said what gives it to that one.
        #expect(
            try gives("claude", "kimi") == [
                "Tell Kimi where it is: ../server. Start Claude Code again to give it the folder.",
                "Kimi ajanına yerini söyleyin: ../server. Klasörü vermek için Claude Code ajanını yeniden başlatın.",
            ])
        #expect(
            try gives("claude", "opencode", "codex", "kimi") == [
                "Tell OpenCode and Kimi where it is: ../server. Start its other agents again to give them the folder.",
                "OpenCode ve Kimi ajanlarına yerini söyleyin: ../server. Klasörü vermek için diğer ajanlarını yeniden başlatın.",
            ])
        // Two of one agent are one to a person.
        #expect(try gives("claude", "claude") == gives("claude"))
        // None runs there, and one that has it in its own folder needs nothing.
        #expect(try gives() == [nil, nil])
        #expect(try gives("claude", at: "server") == [nil, nil])
        #expect(try gives("claude", "kimi", at: "vendor/server") == [nil, nil])
    }

    // MARK: Over a computer

    /// The work that has web alone, with a Terminal in it.
    private func work(
        _ join: @escaping ([String]) -> String?
    ) async throws -> (computer: ScriptedComputer, item: ProjectWorkspace) {
        let listed = Told.text(
            try list("beside") { rows in
                keep(&rows[1]) { $0 == "web" }
                rows[1]["terminals"] = [1]
            })
        let computer = try await ScriptedComputer(["list": { _ in listed }, "join": join])
        return (computer, try #require(computer.host.projects.row(for: 1)?.workspace))
    }

    /// What the computer says once it made it.
    private func joined(warning: String? = nil) throws -> String {
        var answer = try Told.repositories("works", "joined")
        (answer["name"], answer["warning"]) = ("server", warning)
        answer["folder"] = "/home/dev/Moonship Workspaces/web-0000/fix/server"
        return Told.text(answer)
    }

    @Test func itIsAddedOnceAndSaidWithWhatComesNext() async throws {
        var answer: String?
        let (computer, item) = try await work { _ in answer }
        defer { computer.stop() }
        let host = computer.host
        var facts = Facts(id: 1)
        (facts.program, facts.app, facts.status) = ("claude", "claude", "idle")
        host.facts[1] = facts
        let marking = ListMarking()
        let server = try #require(host.joins.offer(item).first)
        #expect(server.name == "server")
        host.joins.join(server, to: item, marking: marking)
        // While it is on its way it is offered to nobody, and asked for once.
        #expect(host.joins.offer(item).isEmpty)
        host.joins.join(server, to: item, marking: marking)
        #expect(marking.said == nil)
        try await computer.until { marking.said != nil }
        #expect(marking.said?.words == String(localized: "Adding \("server")…") && marking.said?.lasts == true)
        #expect(computer.asked("join") == [["join", item.id.word, id(2)]])
        let lists = computer.asked("list").count
        answer = try joined(warning: "The setup did not start.")
        computer.release()
        try await computer.until { marking.said?.lasts == false }
        let said = try #require(marking.said)
        #expect(
            said.words
                == [
                    String(localized: "\("server") was added."),
                    String(localized: "Start \("Claude Code") again to give it the folder."),
                    ChatWords.sentences("The setup did not start."),
                ].joined(separator: " "))
        // It stands long enough to be done, and the list is read again.
        #expect(said.next)
        try await computer.until { computer.asked("list").count > lists }
    }

    /// The line breaks while the computer is at it: nobody says that it was
    /// not asked, nor of a project that is being added.
    @Test func aLineThatBreaksUnderItIsNoRefusal() async throws {
        let (computer, item) = try await work { _ in nil }
        defer { computer.stop() }
        computer.answers["add"] = { _ in nil }
        let (host, marking) = (computer.host, ListMarking())
        host.joins.join(try #require(host.joins.offer(item).first), to: item, marking: marking)
        let added = Task { try await host.projects.update(on: host) { try await $0.addProject("/home/dev/docs") } }
        try await computer.until { !computer.asked("join").isEmpty && !computer.asked("add").isEmpty }
        host.bridge?.close()
        await #expect(throws: BridgeFailure.ended) { try await added.value }
        try await computer.until { marking.said?.lasts == false }
        #expect(marking.said?.words == String(localized: "The computer did not answer. Try again."))
    }

    /// One asleep lacks the folder too, and one that ended lacks nothing.
    @Test(arguments: [Sleep.asleep, .waking, .notWoken, .can])
    func anAgentAsleepCountsAsOneAwake(_ sleep: Sleep) async throws {
        let answer = try joined()
        let (computer, item) = try await work { _ in answer }
        defer { computer.stop() }
        let (host, marking) = (computer.host, ListMarking())
        let server = try #require(host.joins.offer(item).first)
        var facts = Facts(id: 1)
        (facts.app, facts.sleep) = ("claude-code", sleep)
        host.facts[1] = facts
        host.joins.join(server, to: item, marking: marking)
        try await computer.until { marking.said?.lasts == false }
        let added = String(localized: "\("server") was added.")
        let start = String(localized: "Start \("Claude Code") again to give it the folder.")
        #expect(marking.said?.words == added + " " + start)
        try await computer.until { !host.joins.offer(item).isEmpty }
        facts.exitStatus = 0
        host.facts[1] = facts
        host.joins.join(server, to: item, marking: marking)
        try await computer.until { marking.said?.words == added }
    }

    @Test func whyItWasNotAddedIsSaidAndItIsOfferedAgain() async throws {
        let why = "server has a branch ms/fix already. Write another name, or untick server."
        let (computer, item) = try await work { _ in why }
        defer { computer.stop() }
        let marking = ListMarking()
        let server = try #require(computer.host.joins.offer(item).first)
        computer.host.joins.join(server, to: item, marking: marking)
        try await computer.until { marking.said != nil }
        #expect(marking.said?.words == ChatWords.sentences(why))
        #expect(marking.said?.lasts == false && marking.said?.next == false)
        try await computer.until { !computer.host.joins.offer(item).isEmpty }
        // Nobody works there: it was added, and that is all there is to say.
        let answer = try joined()
        computer.answers["join"] = { _ in answer }
        computer.host.joins.join(server, to: item, marking: marking)
        try await computer.until { marking.said?.words == String(localized: "\("server") was added.") }
        #expect(marking.said?.next == false)
    }
}
