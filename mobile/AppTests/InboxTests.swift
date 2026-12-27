import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// A computer's answer, written as JSON.
func told(_ json: String) throws -> ChatValue {
    func value(_ any: Any) -> ChatValue {
        switch any {
        case let number as NSNumber where CFGetTypeID(number) == CFBooleanGetTypeID(): .bool(number.boolValue)
        case let number as NSNumber: .number(number.doubleValue)
        case let text as String: .string(text)
        case let list as [Any]: .array(list.map(value))
        case let object as [String: Any]: .object(object.mapValues(value))
        default: .null
        }
    }
    return value(try JSONSerialization.jsonObject(with: Data(json.utf8)))
}

/// A computer as a place asks it: what it was asked, and its answers, each
/// as it stood when it was asked, however late it is let go.
@MainActor final class AskedComputer {
    private(set) var asked = [[String]]()
    var answers: ([String]) -> Result<ChatValue, Refusal>
    /// Which answers wait until the test lets them go.
    var holds: ([String]) -> Bool = { _ in false }
    private var waiting = [CheckedContinuation<Void, Never>]()

    init(_ answers: @escaping ([String]) -> Result<ChatValue, Refusal>) { self.answers = answers }

    func ask(_ words: [String]) async -> Result<ChatValue, Refusal> {
        asked.append(words)
        let answer = answers(words)
        if holds(words) { await withCheckedContinuation { waiting.append($0) } }
        return answer
    }

    /// The asks of one kind, by their first words: "tasks add".
    func count(_ words: String) -> Int { asked.count { $0.joined(separator: " ").hasPrefix(words) } }

    /// Lets one answer go, the oldest held first unless told which.
    func letGo(_ at: Int = 0) { waiting.remove(at: at).resume() }

    /// Waits until so many answers are held.
    func held(_ count: Int) async {
        while waiting.count < count { await Task.yield() }
    }
}

extension Refusal {
    static let silence = Refusal("The computer did not answer. Try again.", unanswered: true)
}

@MainActor @Suite struct InboxTests {
    private func notices(_ list: String, unread: Int = 0, revision: Int = 1) throws -> ListNotices {
        try JSONDecoder().decode(
            ListNotices.self,
            from: Data(#"{"version":1,"unread":\#(unread),"revision":\#(revision),"notifications":[\#(list)]}"#.utf8))
    }

    /// One notification: its number, kind and title, and what else is said of it.
    private func notice(
        _ number: Int, _ kind: String, _ title: String, _ rest: String = "", at: Double = 1000, read: Bool = false
    )
        -> String
    {
        #"{"number":\#(number),"kind":"\#(kind)","title":"\#(title)","at":\#(at),"read":\#(read)\#(rest.isEmpty ? "" : "," + rest)}"#
    }

    private func computer(_ list: String, now: UInt64 = 2000) throws -> InboxComputer {
        InboxComputer(id: UUID(), news: InboxNews(try notices(list).notifications), now: now, words: ChatWords([:]))
    }

    private func task(_ json: String) throws -> ScheduledTask {
        try #require(ScheduledTasks(told(#"{"version":1,"tasks":[\#(json)]}"#))?.tasks.first)
    }

    /// An agent that spoke five times is one row, with its newest word; the
    /// badge counts the rows not read, so it is never more than what shows.
    @Test func aTabThatSpokeOftenIsOneRowAndTheBadgeCountsRows() throws {
        let news = InboxNews(
            try notices(
                [
                    notice(9, "asks", "Claude Code asks you", #""terminal":3"#),
                    notice(8, "done", "Codex finished", #""terminal":4"#),
                    notice(7, "done", "Claude Code finished", #""terminal":3"#),
                    notice(6, "failed", "Claude Code stopped with an error", #""terminal":3"#, read: true),
                    notice(5, "checks", "Checks failed", #""workspace":"w1","link":"https://github.com/a/b/pull/7""#),
                    notice(4, "tasks", "Nightly failed", read: true),
                    notice(3, "tasks", "Nightly did not start"),
                ].joined(separator: ",")
            ).notifications)
        #expect(
            news.items.map(\.subject) == [.tab(3), .tab(4), .pull("https://github.com/a/b/pull/7"), .task("Nightly")])
        #expect(news.items.map(\.unread) == [[9, 7], [8], [5], [3]])
        #expect(news.items[0].newest.number == 9 && news.items.count { !$0.unread.isEmpty } == 4)

        // What a program posted in words of its own stands for itself.
        let program = InboxNews(
            try notices(
                notice(2, "done", "Deploy finished", #""terminal":3,"about":"From Terminal 3""#) + ","
                    + notice(1, "done", "Claude Code finished", #""terminal":3"#)
            ).notifications)
        #expect(program.items.map(\.subject) == [.alone(2), .tab(3)])

        // A task an agent made is told from the agent's Terminal, and is
        // the task's row, neither the agent's nor one of its own.
        let made = InboxNews(
            try notices(
                notice(
                    3, "tasks", "Made by Claude Code in Terminal 25",
                    #""terminal":25,"about":"From Terminal 25","body":"“Dependency audit”, Monthly on the 15th at 08:00. Switch it on in Scheduled Tasks to let it run.""#
                ) + "," + notice(2, "tasks", "Nightly failed", #""terminal":25,"about":"From Terminal 25""#)
            ).notifications)
        #expect(made.items.map(\.subject) == [.task("Dependency audit"), .alone(2)])
    }

    /// What waits for the person stands first, whether or not a notification
    /// of it was kept; an answered question and a failure left behind do not.
    @Test func whoeverWaitsNowStandsFirst() throws {
        var mac = try computer(
            [
                notice(5, "asks", "Claude Code asks you", #""terminal":3"#, at: 1900),
                notice(4, "failed", "Codex stopped with an error", #""terminal":4"#, at: 1800),
                notice(3, "done", "Codex finished", #""terminal":5"#, at: 1700, read: true),
            ].joined(separator: ","))
        mac.tabs = [3, 4, 5, 6, 7, 8]
        mac.agents = [
            // Answered since: it works again.
            .init(id: 3, mark: "claude", name: "Fix the header", project: "orbit", line: "Editing", state: .working),
            .init(id: 4, mark: "codex", name: "Crash", project: "atlas", line: "It stopped", ago: 200, state: .failed),
            .init(id: 5, mark: "codex", name: "Notes", project: "atlas", line: "Done", state: .done),
            // Waits, and its notification went with the oldest.
            .init(id: 6, mark: "claude", name: "Login", project: "orbit", line: "Which one?", ago: 50, state: .waiting),
            // Its plan ran out: one goes on by itself, one does not.
            .init(
                id: 7, mark: "claude", name: "Goes on", project: "orbit", line: "Goes on at 14:00", ago: 10,
                state: .plan),
            .init(id: 8, mark: "claude", name: "Does not", project: "orbit", line: "Used up", ago: 20, state: .plan),
        ]
        mac.plans = [
            7: PlanStop(case: .goesOn, until: 9000, limit: "5-hour limit"),
            8: PlanStop(case: .usedUp, until: 9000, limit: "5-hour limit"),
        ]
        let (waiting, happened) = InboxRow.arranged(mac.rows())
        #expect(waiting.map(\.title) == ["Does not", "Login", "Crash"])
        #expect(waiting.map(\.goes) == [.tab(8), .tab(6), .tab(4)])
        #expect(happened.map(\.title) == ["Fix the header", "Notes"])
        // Its question no longer holds: the sign says so, the row stays.
        #expect(happened[0].past && happened[0].sign == .question && !happened[1].past)
        #expect(happened[0].unread == [5] && happened[1].unread.isEmpty)
    }

    /// A touch leads to where it can be answered, and says so where nothing
    /// is left to open.
    @Test func aRowLeadsToWhatItIsOf() throws {
        var mac = try computer(
            [
                notice(9, "done", "Codex finished", #""terminal":4,"workspace":"w1""#),
                notice(8, "done", "Codex finished", #""terminal":5,"workspace":"gone""#),
                notice(7, "checks", "Checks failed", #""workspace":"w1","link":"https://github.com/a/b/pull/7""#),
                notice(6, "checks", "Merged", #""workspace":"gone","link":"https://github.com/a/b/pull/8""#),
                notice(5, "renewed", "Claude Code can work again"),
                notice(4, "tasks", "Nightly failed"),
            ].joined(separator: ","))
        mac.workspaces = ["w1": ("orbit", "Fix the header")]
        let rows = mac.rows()
        #expect(
            rows.map(\.goes) == [
                .workspace("w1"), .gone, .pull(workspace: "w1", page: URL(string: "https://github.com/a/b/pull/7")),
                .page(try #require(URL(string: "https://github.com/a/b/pull/8"))), .usage,
                .task(id: nil, name: "Nightly"),
            ])
        #expect(rows[2].title == "#7 Fix the header" && rows[2].place == "orbit")
        #expect(rows[4].mark == .agent("claude"))
    }

    /// The words that were written for a repository that did not come wait behind
    /// its row in the list: its notification leads there too.
    @Test func aRepositoryThatDidNotComeLeadsToItsPage() throws {
        var mac = try computer(
            notice(9, "failed", "Couldn’t clone arena", #""workspace":"c1","body":"github.com did not answer.""#))
        mac.coming = ["c1"]
        let row = try #require(mac.rows().first)
        #expect(row.title == "Couldn’t clone arena" && row.line == "github.com did not answer.")
        #expect(row.goes == .coming("c1"))
        // It came the second time: its project. Its page took all of it back: nothing.
        mac.workspaces = ["c1": ("arena", "arena")]
        #expect(mac.rows().map(\.goes) == [.workspace("c1")])
        (mac.workspaces, mac.coming) = ([:], [])
        #expect(mac.rows().map(\.goes) == [.gone])
    }

    /// An agent in a workspace with a folder of its own has the sign it has in
    /// the agents' list, also once its tab is closed; a task's run, called by
    /// its task, has none.
    @Test func anAgentInAWorkspaceOfItsOwnIsSigned() throws {
        var mac = try computer(
            [
                notice(4, "done", "Codex finished", #""terminal":3,"workspace":"w1""#),
                notice(3, "done", "Codex finished", #""terminal":4,"workspace":"w0""#),
                notice(2, "done", "Codex finished", #""terminal":5,"workspace":"w1""#),
                notice(1, "tasks", "Nightly asks you something", #""terminal":6,"workspace":"w1""#),
            ].joined(separator: ","))
        mac.tabs = [3, 4, 6]
        mac.workspaces = ["w0": ("orbit", "orbit"), "w1": ("orbit", "Fix the header")]
        mac.apart = ["w1"]
        mac.agents = [
            .init(id: 3, mark: "codex", name: "Header", project: "orbit", line: "Done", state: .done, apart: true),
            .init(id: 4, mark: "codex", name: "Notes", project: "orbit", line: "Done", state: .done),
            .init(
                id: 6, mark: "claude", name: "Nightly 2026-12-22", project: "orbit", line: "Run it?", state: .waiting,
                apart: true),
        ]
        let rows = Dictionary(uniqueKeysWithValues: mac.rows().map { ($0.title, $0.apart) })
        #expect(rows == ["Header": true, "Notes": false, "Fix the header": true, "Nightly": false])
    }

    /// The sign says that the work has a folder of its own, in the agents'
    /// list as here: none for work in the project's own folder, though a name
    /// was given to it and it has a row under the project.
    @Test func onlyWorkInAFolderOfItsOwnIsSigned() throws {
        let host = Computer(Profile(name: "Mac", endpoint: .init(host: "host.invalid", user: "dev")))
        let work = [("orbit", "/orbit"), ("Can you read the log", "/orbit"), ("The header is off", "/ws/header")]
        let titles = ["Skip idle frames", "Read the log", "Fix the header"]
        let rows = work.enumerated().map { at, one in
            #"""
            {"id":"w\#(at)","root":"/orbit","project":"orbit","name":"\#(one.0)","folder":"\#(one.1)","branch":"main",
            "terminals":[\#(at + 1)],"git":true,"shared":\#(one.1 == "/orbit")}
            """#
        }
        host.projects.take(
            try ProjectCatalog(
                reading: Data(#"{"version":1,"agents":[],"workspaces":[\#(rows.joined(separator: ","))]}"#.utf8)),
            on: host)
        for id: TerminalID in [1, 2, 3] {
            var facts = Facts(id: id)
            (facts.program, facts.app, facts.status) = ("claude", "claude-code", "blocked")
            facts.title = titles[Int(id) - 1]
            host.facts[id] = facts
            host.terminals[id] = Terminal(id: id, host: host)
            host.layout.rows.append(.terminal(id))
        }
        host.projects.arrange(on: host)
        #expect(host.entries.map(\.name) == ["orbit", "Read the log", "Fix the header"])
        #expect(host.entries.map(\.apart) == [false, false, true])
        let bell = Dictionary(uniqueKeysWithValues: host.inboxRows(tasks: nil).map { ($0.title, $0.apart) })
        #expect(bell == ["Skip idle frames": false, "Read the log": false, "Fix the header": true])
    }

    /// The row of pull request 7, whose notification said that it conflicts,
    /// by what the computer's note of its workspace says.
    struct PullCase: CustomTestStringConvertible {
        let testDescription: String
        var workspace = "Fix the header"
        var said = "Conflicts"
        /// The note, its number and its title apart; none for no note.
        var note: String? = #""state":"open","conflict":true"#
        var number = 7
        var title = "Keep the header on one line"
        let row: String
        var place = "orbit"
        var waits = true
    }

    @Test(arguments: [
        PullCase(testDescription: "its title is held", row: "#7 Keep the header on one line"),
        PullCase(testDescription: "its title is not held", title: "", row: "#7 Fix the header"),
        PullCase(testDescription: "nothing is noted", note: nil, row: "#7 Fix the header", waits: false),
        PullCase(testDescription: "another one is noted", number: 9, row: "#7 Fix the header", waits: false),
        PullCase(
            testDescription: "the workspace is named as the project", workspace: "orbit", title: "", row: "#7 orbit",
            place: ""),
        PullCase(
            testDescription: "the workspace is named as the project, its title is held", workspace: "orbit",
            row: "#7 Keep the header on one line"),
        PullCase(
            testDescription: "its checks fail", note: #""state":"open","checks":"failing""#,
            row: "#7 Keep the header on one line"),
        PullCase(
            testDescription: "changes are asked for", note: #""state":"open","review":"changes""#,
            row: "#7 Keep the header on one line"),
        PullCase(
            testDescription: "a draft conflicts", note: #""state":"draft","conflict":true"#,
            row: "#7 Keep the header on one line"),
        PullCase(
            testDescription: "it was mended since", note: #""state":"open","checks":"passing","review":"approved""#,
            row: "#7 Keep the header on one line", waits: false),
        PullCase(
            testDescription: "it was merged since", note: #""state":"merged","conflict":true"#,
            row: "#7 Keep the header on one line", waits: false),
        PullCase(
            testDescription: "it was closed since", note: #""state":"closed","checks":"failing""#,
            row: "#7 Keep the header on one line", waits: false),
        PullCase(
            testDescription: "it says that it was merged", said: "Merged", row: "#7 Keep the header on one line",
            waits: false),
    ]) func aPullRequestIsCalledByItsTitleAndWaitsWhileItsNoteSaysSo(_ one: PullCase) throws {
        var mac = try computer(
            notice(
                7, "checks", one.said,
                #""workspace":"w1","body":"It conflicts with main and cannot be merged.","link":"https://github.com/a/b/pull/7""#
            ))
        mac.workspaces = ["w1": ("orbit", one.workspace)]
        if let note = one.note {
            mac.pulls = PullNote.list(
                try told(
                    #"{"pulls":[{"workspace":"w1","number":\#(one.number),"title":"\#(one.title)",\#(note)}]}"#))
        }
        let row = try #require(mac.rows().first)
        #expect(row.title == one.row && row.place == one.place && row.waits == one.waits)
        #expect(
            row.line == "It conflicts with main and cannot be merged."
                && row.goes == .pull(workspace: "w1", page: URL(string: "https://github.com/a/b/pull/7")))
        // What no longer holds has a sign without its colour.
        #expect(row.past == (!one.waits && one.said != "Merged"))
        // Read or not, it stands where its note says.
        let (waiting, happened) = InboxRow.arranged([row])
        #expect(waiting.count == (one.waits ? 1 : 0) && happened.count == (one.waits ? 0 : 1))
    }

    /// Why its agent was not told stands beside what came, and that it was
    /// not is said once.
    @Test func aPullRequestsRowSaysWhyItsAgentWasNotTold() throws {
        func line(_ title: String, _ body: String) throws -> String {
            let mac = try computer(
                notice(
                    7, "checks", title,
                    #""workspace":"w1","body":"\#(body)","link":"https://github.com/a/b/pull/7""#))
            return try #require(mac.rows().first).line
        }
        let none = "The agent was not told: no agent runs in a Terminal of this workspace."
        #expect(try line("Checks failed, and the agent was not told", none) == "Checks failed · \(none)")
        let refused = "The agent was not told. Terminal 17 holds no chat."
        #expect(try line("Comments came, and the agent was not told", refused) == "Comments came · \(refused)")
        #expect(
            try line("Checks failed, and the agent was not told", "No agent runs there.")
                == "Checks failed, and the agent was not told · No agent runs there.")
        #expect(
            try line("Checks failed, and the agent was not told", "") == "Checks failed, and the agent was not told")
    }

    /// The only repository in a folder without Git is not named, and its
    /// request has a note by an id of its own.
    @Test(arguments: ["lint failed.", "web: lint failed."])
    func theOnlyRepositoryOfAFolderHasItsOwnNote(_ said: String) throws {
        let list = try ProjectCatalog(reading: Data(Told.text(Told.repositories("lists", "beside")).utf8))
        let web = list.workspaces[0].repos[0].id
        var mac = try computer(
            notice(
                4, "checks", "Checks failed",
                #""body":"\#(said)","workspace":"row","link":"https://github.com/acme/web/pull/7""#, at: 1500))
        mac.workspaces = ["row": ("acme", "acme")]
        mac.repositories = ["row": ["web": web]]
        func row(_ checks: String) throws -> InboxRow {
            mac.pulls = PullNote.list(
                try told(
                    #"{"pulls":[{"workspace":"\#(web.word)","number":7,"url":"https://github.com/acme/web/pull/7","state":"open","checks":"\#(checks)"}]}"#
                ))
            return try #require(mac.rows().first)
        }
        #expect(try row("failing").waits && !row("passing").waits)
        let failing = try row("failing")
        #expect(failing.title == "#7 acme" && failing.line == "lint failed.")
        #expect(
            failing.goes
                == .pull(workspace: "row", repository: nil, page: URL(string: "https://github.com/acme/web/pull/7")))
    }

    /// Of several repositories a notification names the one its pull request
    /// is of: the row has that name, waits by that one's note, and leads to
    /// its page.
    @Test func ofSeveralRepositoriesTheRowIsOfTheOneThatIsNamed() throws {
        let list = try ProjectCatalog(reading: Data(Told.text(Told.repositories("lists", "beside")).utf8))
        let item = list.workspaces[1]
        let (row, web, server) = (item.id.word, item.repos[0].id, item.repos[1].id)
        var mac = try computer(
            [
                notice(
                    4, "checks", "Checks failed",
                    #""body":"server: lint failed.","workspace":"\#(row)","link":"https://github.com/acme/server/pull/8""#,
                    at: 1500),
                notice(
                    3, "checks", "Merged",
                    #""body":"web: Merged into main.","workspace":"\#(row)","link":"https://github.com/acme/web/pull/12""#,
                    at: 1400),
            ].joined(separator: ","))
        mac.workspaces = [row: ("web", "Fix")]
        mac.repositories = [row: ["web": web, "server": server]]
        let rows = mac.rows()
        #expect(rows.map(\.title) == ["server #8 Fix", "web #12 Fix"] && rows.map(\.place) == ["web", "web"])
        #expect(rows.map(\.line) == ["lint failed.", "Merged into main."])
        #expect(rows.map(\.sign) == [.failed, .done] && rows.map(\.waits) == [false, false])
        #expect(
            rows.map(\.goes) == [
                .pull(
                    workspace: row, repository: server.key, page: URL(string: "https://github.com/acme/server/pull/8")),
                .pull(workspace: row, repository: web.key, page: URL(string: "https://github.com/acme/web/pull/12")),
            ])
        // What the other one's checks do says nothing of this one.
        func notes(_ first: String, _ second: String) throws -> [String: PullNote] {
            PullNote.list(
                try told(
                    #"{"pulls":[{"workspace":"\#(web.word)","number":12,"state":"open","checks":"\#(first)"},{"workspace":"\#(server.word)","number":8,"state":"open","checks":"\#(second)"}]}"#
                ))
        }
        mac.pulls = try notes("failing", "passing")
        #expect(!mac.rows()[0].waits && mac.rows()[0].past)
        mac.pulls = try notes("passing", "failing")
        #expect(mac.rows()[0].waits)
        // Its own title follows the repository's name, where that is known.
        mac.pulls = PullNote.list(
            try told(
                #"{"pulls":[{"workspace":"\#(web.word)","number":12,"title":"The form","state":"open"}]}"#))
        #expect(mac.rows().map(\.title) == ["server #8 Fix", "web #12 The form"])
        // The list has one mark for the row: of the one that needs a look.
        let (marking, computer) = (ListMarking(), UUID())
        marking.pulls[computer] = try notes("passing", "failing")
        #expect(marking.pull(of: item, on: computer)?.number == 8)
        marking.pulls[computer] = try notes("failing", "passing")
        #expect(marking.pull(of: item, on: computer)?.number == 12)
        // That repository is no more of it, or the workspace is gone: its
        // page of the web is what is left, and the words as they came.
        let page = InboxRow.Goes.page(try #require(URL(string: "https://github.com/acme/server/pull/8")))
        mac.repositories = [row: ["web": web]]
        #expect(mac.rows()[0].title == "#8 Fix" && mac.rows()[0].line == "server: lint failed.")
        #expect(mac.rows()[0].goes == page && !mac.rows()[0].waits)
        mac.workspaces = [:]
        #expect(mac.rows()[0].title == "#8" && mac.rows()[0].line == "server: lint failed.")
        #expect(mac.rows()[0].goes == page)
    }

    /// One of a second repository has that one's own id: its row is of the
    /// workspace that holds it, leads to that request, and is as quiet as
    /// the workspace.
    @Test func aNotificationOfASecondRepositoryIsOfTheWorkspaceThatHoldsIt() throws {
        let list = try ProjectCatalog(reading: Data(Told.text(Told.repositories("lists", "beside")).utf8))
        let item = list.workspaces[1]
        let (row, web, server) = (item.id.word, item.repos[0].id, item.repos[1].id)
        let eight = "https://github.com/acme/server/pull/8"
        func told(_ body: String) -> String {
            notice(4, "checks", "Checks failed", #""body":"\#(body)","workspace":"\#(server.word)","link":"\#(eight)""#)
        }
        for body in ["server: lint failed.", "lint failed.", "web: Is it kept?"] {
            var mac = try computer(told(body))
            mac.workspaces = [row: ("web", "Fix")]
            mac.repositories = [row: ["web": web, "server": server]]
            let its = try #require(mac.rows().first)
            #expect(its.title == "server #8 Fix" && its.place == "web")
            // No other's name is taken off the words, as that of whoever
            // wrote a comment.
            #expect(its.line == (body.hasPrefix("web") ? body : "lint failed."))
            #expect(its.goes == .pull(workspace: row, repository: server.key, page: URL(string: eight)))
        }
        // Muted with its workspace, and found by it.
        let host = Computer(Profile(name: "Mac", endpoint: .init(host: "host.invalid", user: "dev")))
        host.projects.take(list, on: host)
        let its = try #require(try notices(told("server: lint failed.")).notifications.first)
        var state = ListState()
        state.muted = [row]
        host.layout.list = state
        #expect(host.mutes(its) && host.projects.row(of: server.word)?.workspace?.id == item.id)
        state.muted = [list.workspaces[0].id.word]
        host.layout.list = state
        #expect(!host.mutes(its))
    }

    /// Before the words stands a repository's name only where the workspace
    /// has one of that name: who wrote a comment is named there too.
    @Test func aNameBeforeTheWordsIsARepositoryOnlyWhereTheWorkspaceHasIt() throws {
        let list = try ProjectCatalog(reading: Data(Told.text(Told.repositories("lists", "beside")).utf8))
        let item = list.workspaces[1]
        let (row, web, server) = (item.id.word, item.repos[0].id, item.repos[1].id)
        let (eight, twelve) = ("https://github.com/acme/server/pull/8", "https://github.com/acme/web/pull/12")
        func said(_ title: String, _ body: String, several: Bool = true, read: Bool = false) throws -> InboxRow {
            var mac = try computer(
                notice(
                    4, "checks", title, #""body":"\#(body)","workspace":"\#(row)","link":"\#(eight)""#, at: 1500))
            mac.workspaces = [row: ("web", "Fix")]
            if several { mac.repositories = [row: ["web": web, "server": server]] }
            if read {
                let notes = try told(
                    #"{"pulls":[{"workspace":"\#(web.word)","number":12,"url":"\#(twelve)"},{"workspace":"\#(server.word)","number":8,"url":"\#(eight)"}]}"#
                )
                mac.pulls = PullNote.list(notes)
            }
            return try #require(mac.rows().first)
        }
        let its = InboxRow.Goes.pull(workspace: row, repository: server.key, page: URL(string: eight))
        let review = try said("A review came", "server: ada: Is it kept?")
        #expect(review.title == "server #8 Fix" && review.line == "ada: Is it kept?")
        #expect(review.sign == .question && review.goes == its)
        let untold = try said("Checks failed, and the agent was not told", "server: No agent runs there.")
        #expect(untold.title == "server #8 Fix" && untold.sign == .failed && untold.goes == its)
        #expect(untold.line == "Checks failed, and the agent was not told · No agent runs there.")
        // One that names none is of the repository whose request it is;
        // before that was read, its page of the web is certain.
        let bare = try said("A review came", "ada: Is it kept?")
        #expect(bare.title == "#8 Fix" && bare.line == "ada: Is it kept?")
        #expect(bare.goes == .page(try #require(URL(string: eight))))
        let known = try said("A review came", "ada: Is it kept?", read: true)
        #expect(known.title == "server #8 Fix" && known.line == "ada: Is it kept?" && known.goes == its)
        // With one repository the words are as they came.
        let alone = try said("Checks failed", "server: lint failed.", several: false)
        #expect(alone.title == "#8 Fix" && alone.line == "server: lint failed.")
        #expect(alone.goes == .pull(workspace: row, repository: nil, page: URL(string: eight)))
    }

    /// The project is no title of a request of one of its repositories: it
    /// stands beside "server #8" where the news is of its own folder. A work
    /// goes by its own name there, and with one repository the project's
    /// folder by the project's, once.
    @Test func theProjectIsNoTitleOfARequestOfOneOfItsRepositories() throws {
        func row(_ list: String, _ at: Int, _ one: Int) throws -> [String] {
            let host = Computer(Profile(name: "Mac", endpoint: .init(host: "host.invalid", user: "dev")))
            let told = try Told.repositories("lists", list)
            host.projects.take(try ProjectCatalog(reading: Data(Told.text(told).utf8)), on: host)
            let item = try #require(host.projects.catalog?.workspaces[at])
            let of = item.repos.indices.contains(one) ? item.repos[one] : nil
            let body = [of?.name, "lint failed."].compactMap(\.self).joined(separator: ": ")
            let asked = host.inbox.ask()
            host.inbox.take(
                try notices(
                    notice(
                        4, "checks", "Checks failed",
                        #""body":"\#(body)","workspace":"\#((of?.id ?? item.id).word)","link":"https://github.com/acme/server/pull/8""#
                    )), asked: asked)
            let its = try #require(host.inboxRows(tasks: nil).first)
            #expect(its.line == ChatWords.sentences("lint failed."))
            return [its.title, its.place]
        }
        #expect(try row("beside", 0, 1) == ["server #8", "web"])
        #expect(try row("beside", 0, 0) == ["web #8", "web"])
        #expect(try row("beside", 1, 1) == ["server #8 ms/fix", "web"])
        #expect(try row("inside a folder", 0, 0) == ["api #8", "acme"])
        #expect(try row("one", 0, 0)[0] == "#8 orbit")
    }

    /// A long name of a repository is cut in what its pull request is
    /// called, in the bell as in every other row and on its pages: as on a
    /// button, and so that two of a project are told apart.
    @Test func aLongNameIsCutInWhatARequestIsCalled() throws {
        let host = Computer(Profile(name: "Mac", endpoint: .init(host: "host.invalid", user: "dev")))
        func item(_ names: [String]) throws -> ProjectWorkspace {
            var list = try Told.repositories("lists", "beside")
            var rows = try #require(list["workspaces"] as? [[String: Any]])
            let all = rows[1]["repositories"] as? [[String: Any]] ?? []
            rows[1]["repositories"] = zip(all, names).map { one, name in one.merging(["name": name]) { $1 } }
            list["workspaces"] = rows
            host.projects.take(try ProjectCatalog(reading: Data(Told.text(list).utf8)), on: host)
            return try #require(host.projects.catalog?.workspaces[1])
        }
        func called(_ item: ProjectWorkspace) -> [String] {
            zip(item.repos, [12, 8]).map { host.projects.called($1, of: $0.id.key) }
        }
        #expect(called(try item(["web", "server"])) == ["web #12", "server #8"])
        // One alone goes without its name.
        #expect(called(try item(["web"])) == ["#12"])
        let names = ["customer-payments-service", "customer-notifications-service"]
        let long = try item(names)
        #expect(called(long) == ["customer-pay…rvice #12", "customer-not…rvice #8"])
        let (row, server) = (long.id.word, long.repos[1].id)
        let eight = "https://github.com/acme/notifications/pull/8"
        var mac = try computer(
            notice(
                4, "checks", "Checks failed",
                #""body":"\#(names[1]): lint failed.","workspace":"\#(server.word)","link":"\#(eight)""#))
        mac.workspaces = [row: ("web", "Fix")]
        mac.repositories = [row: [names[0]: long.repos[0].id, names[1]: server]]
        let its = try #require(mac.rows().first)
        #expect(its.title == "customer-not…rvice #8 Fix" && its.line == "lint failed.")
        #expect(its.goes == .pull(workspace: row, repository: server.key, page: URL(string: eight)))
    }

    /// A task an agent made waits for the person's switch, and one that
    /// switched itself off for a look, until that is done.
    @Test func aTasksNewsWaitsUntilItIsLookedAt() throws {
        var mac = try computer(
            notice(
                3, "tasks", "Made by an agent in Terminal 4",
                #""body":"“Tidy”, Every day at 09:00. Switch it on in Scheduled Tasks to let it run.""#, at: 1500)
                + "," + notice(2, "tasks", "Nightly switched itself off", at: 1500))
        #expect(mac.rows().map(\.title) == ["Tidy", "Nightly"] && mac.rows().allSatisfy(\.waits))
        func tasks(_ tidy: String, _ nightly: String) throws -> [ScheduledTask] {
            let place = #""place":{"kind":"new","folder":"/w/orbit"}"#
            return try [
                task(#"{"id":"t1","name":"Tidy","by":"Agent in Terminal 4",\#(place),\#(tidy)}"#),
                task(#"{"id":"t2","name":"Nightly",\#(place),\#(nightly)}"#),
            ]
        }
        let paused = #""on":false,"last":{"run":"r1","end":"paused"}"#
        mac.tasks = (try tasks(#""on":false"#, paused), 1600)
        #expect(mac.rows().map(\.goes) == [.task(id: "t1", name: "Tidy"), .task(id: "t2", name: "Nightly")])
        #expect(mac.rows().allSatisfy(\.waits) && mac.rows().map(\.place) == ["orbit", "orbit"])
        mac.tasks = (try tasks(#""on":true"#, #""on":true,"last":{"run":"r2","end":"done"}"#), 1600)
        #expect(!mac.rows()[0].waits && !mac.rows()[1].waits)
    }

    /// A scheduled task's run is called by its task, not after the day its
    /// workspace is named for; a conversation a task writes into keeps its
    /// own name.
    @Test func aRunIsCalledByItsTask() throws {
        var mac = try computer(
            [
                notice(4, "tasks", "Nightly asks you something", #""terminal":3,"body":"Run it?""#, at: 1900),
                notice(3, "tasks", "Triage asks you something", #""terminal":5"#, at: 1800),
                notice(2, "done", "Claude Code finished", #""terminal":4"#, at: 1700),
                notice(1, "tasks", "Gone failed", #""terminal":6"#, at: 1600),
            ].joined(separator: ","))
        mac.tabs = [3, 4, 5, 6]
        mac.agents = [
            .init(
                id: 3, mark: "claude", name: "Nightly 2026-12-22 09:30", project: "orbit", line: "Run it?", ago: 1,
                state: .waiting),
            .init(
                id: 5, mark: "claude", name: "The week's issues", project: "orbit", line: "Which?", ago: 2,
                state: .waiting),
            .init(id: 4, mark: "claude", name: "Notes 2026-12-21 09:30", project: "orbit", line: "Done", state: .done),
        ]
        let own = #""on":true,"place":{"kind":"new","folder":"/w/orbit"}"#
        mac.tasks = (
            [
                try task(#"{"id":"t1","name":"Nightly",\#(own)}"#),
                try task(
                    #"{"id":"t2","name":"Triage","on":true,"place":{"kind":"conversation","agent":"claude","id":"s"}}"#),
                try task(#"{"id":"t3","name":"Notes",\#(own),"last":{"run":"r1","end":"done","terminal":4}}"#),
            ], 2000
        )
        #expect(mac.rows().map(\.title) == ["Nightly", "The week's issues", "Notes", "Gone"])
        #expect(mac.rows().map(\.mark) == [.symbol("clock"), .agent("claude"), .symbol("clock"), .symbol("clock")])
    }

    @Test func aTasksNotificationIsReadInItsParts() throws {
        func news(_ title: String, _ rest: String = "") throws -> TaskNews? {
            TaskNews(try notices(notice(1, "tasks", title, rest)).notifications[0])
        }
        #expect(try news("Nightly tests failed").map { [$0.name] } == ["Nightly tests"])
        #expect(try news("Nightly tests failed")?.what == .failed)
        #expect(try news("A was stopped")?.what == .stopped && news("A switched itself off")?.what == .switchedOff)
        #expect(try news("A did not start")?.what == .didNotStart && news("A asks you something")?.what == .asks)
        let made = try news(
            "Made by a program in Terminal 3",
            #""body":"“Say “hi””, Weekdays at 09:00. Switch it on in Scheduled Tasks to let it run.""#)
        #expect(made?.name == "Say “hi”" && made?.what == .made)
        #expect(try news("Something else") == nil)
    }

    /// The list as it came last stands, whichever answer comes last.
    @Test func aLateAnswerDoesNotBringBackAnOldList() throws {
        let book = InboxBook()
        let first = book.ask()
        let second = book.ask()
        book.take(try notices(notice(2, "done", "New", read: true), revision: 5), asked: second)
        book.take(try notices(notice(1, "done", "Old"), revision: 4), asked: first)
        #expect(book.news?.items.map(\.newest.title) == ["New"] && book.revision == 5)
        // One that does not come leaves what is known, and says so.
        book.take(nil, asked: book.ask())
        #expect(book.failed && book.news?.items.count == 1)
    }

    /// What the person marked stands at once: through a list read before the
    /// computer had it, and back where it was refused.
    @Test func whatIsMarkedStandsUntilTheComputerSaysSo() throws {
        let book = InboxBook()
        let unread = try notices(notice(1, "done", "One"))
        let read = try notices(notice(1, "done", "One", read: true))
        book.take(unread, asked: book.ask())
        func shows() -> [UInt64] { book.news?.items.flatMap(\.unread) ?? [] }
        #expect(shows() == [1])

        let press = book.mark([1], read: true)
        #expect(shows().isEmpty)
        // A read that was on its way still says unread.
        let before = book.ask()
        book.settle(press, taken: true)
        book.take(unread, asked: before)
        #expect(shows().isEmpty)
        // One asked after it was taken is the computer's own word.
        book.take(read, asked: book.ask())
        #expect(shows().isEmpty)
        book.take(unread, asked: book.ask())
        #expect(shows() == [1])

        let refused = book.mark([1], read: true)
        book.settle(refused, taken: false)
        #expect(shows() == [1])

        // The answer to a press that was taken back since changes nothing.
        let one = book.mark([1], read: true)
        let two = book.mark([1], read: false)
        book.settle(one, taken: false)
        #expect(shows() == [1])
        book.settle(two, taken: true)
        #expect(shows() == [1])
    }
}

/// What a computer says no to, of the list's marks and the bell.
@MainActor @Suite struct WhatTheListIsRefused {
    /// It is said in the computer's own words.
    @Test func aRefusedMarkIsSaidInTheComputersWords() async throws {
        let there = try await ScriptedComputer(["done": { _ in "This row is not in the list any more." }])
        defer { there.stop() }
        let marking = ListMarking()
        marking.act(there.host, ["done", "terminal:1"], done: "Marked done.", undo: nil)
        try await there.until { marking.said != nil }
        #expect(marking.said?.words == "This row is not in the list any more.")
    }

    /// One of before knows no kinds: it is asked again without them, and not
    /// with them any more.
    @Test func aBellThatKnowsNoKindsIsAskedWithoutThem() async throws {
        let usage = "moonship list rows | done ID | notifications [MOST] | read all"
        let list =
            #"{"unread":1,"revision":3,"notifications":[{"number":4,"kind":"done","title":"Draw less","read":false}]}"#
        let there = try await ScriptedComputer([
            "notifications": { $0.contains("kinds") ? usage : list },
            "read": { $0.contains("kinds") ? usage : #"{"done":true}"# },
        ])
        defer { there.stop() }
        let host = there.host
        host.layout.list = ListState()
        #expect(await host.notices()?.notifications.map(\.title) == ["Draw less"])
        #expect(await host.notices()?.unread == 1)
        #expect(there.asked("notifications").map { $0.contains("kinds") } == [true, false, false])
        #expect(await host.readAllNotices() == nil)
        #expect(there.asked("read") == [["read", "all"]])
        // The same where the bell was not asked before.
        host.listNamesKinds = nil
        #expect(await host.readAllNotices() == nil)
        #expect(there.asked("read").map { $0.contains("kinds") } == [false, true, false])
    }
}
