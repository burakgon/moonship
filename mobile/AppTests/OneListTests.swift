import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// The list, names and settings follow the desktop's rules (`sidebar/list.rs`,
/// `projects/names.rs`, `app/starts.rs`); the expected values come from them.
@MainActor @Suite struct OneListRules {
    private func row(_ folder: String, _ terminals: [TerminalID]) -> Projects.Row {
        Projects.Row(workspace: nil, folder: folder, terminals: terminals)
    }

    @Test func aProjectGoesByItsFirstLettersAsOnTheDesktop() {
        for (name, tile) in [
            ("orbit", "Or"), ("api-server", "AS"), ("karargah-hq2", "KH"), ("moonship.dev", "MD"), ("work/orbit", "Or"),
            ("x", "X"), ("日本語", "日"), ("--", "·"),
        ] {
            #expect(Computer.letters(name) == tile, "\(name)")
        }
    }

    @Test func projectsTakeTheDesktopsColoursAndNeighboursDiffer() {
        let four = Computer.hues([("/o", "orbit"), ("/a", "atlas"), ("/n", "notes"), ("/i", "ingest")])
        #expect([four["/o"], four["/a"], four["/n"], four["/i"]] == [7, 3, 6, 4])
        #expect(Computer.hues([("/a", "atlas")])["/a"] == 3)
        let names = ["orbit", "orbit2", "moonship", "api-server", "web", "docs", "infra", "mobile", "cli"]
        let many = Computer.hues(names.map { ("/" + $0, $0) })
        #expect(names.map { many["/" + $0] } == [7, 1, 6, 3, 4, 5, 0, 2, 5])
    }

    @Test func aProjectsRowsStandTogetherWhereItFirstAppearsAndPinnedRowsComeFirst() {
        func listed(_ rows: [Projects.Row], ordered: [TerminalID], pins: Set<TerminalID>) -> [[TerminalID]] {
            var layout = Sidebar()
            layout.rows = ordered.map { .terminal($0) }
            layout.pins = pins
            return ListComputer(rows: rows, facts: [:], layout: layout).entries().map(\.row.terminals)
        }
        let rows = [row("/code/orbit", [1]), row("/code/atlas", [2]), row("/code/orbit", [3]), row("/code/notes", [4])]
        #expect(listed(rows, ordered: [1, 2, 3, 4], pins: []) == [[1], [3], [2], [4]])
        // A project that holds a pinned Terminal comes first, in the order of
        // the pins, and the pinned workspace first in it, as on the desktop.
        let pinned = listed(rows + [row("/code/atlas", [5])], ordered: [4, 1, 2, 3, 5], pins: [5, 4])
        #expect(pinned == [[4], [5], [2], [1], [3]])
    }

    @Test func theSecondLineSaysWhatTheAgentAsksAsTheDesktopDoes() {
        let host = Computer(Profile(name: "Mac", endpoint: .init(host: "host.invalid", user: "dev")))
        func agent(_ id: TerminalID, _ status: String, _ message: String, inferred: Bool = false, kind: String = "") {
            var facts = Facts(id: id)
            facts.status = status
            facts.message = message
            facts.app = "claude"
            facts.program = "claude"
            facts.inferred = inferred
            facts.kind = kind
            facts.folder = "/Users/dev/code/orbit"
            host.facts[id] = facts
        }
        // The computer reads a trust question off the screen: it waits, in words.
        agent(1, "blocked", "Asks whether you trust this folder", inferred: true)
        #expect(host.state(of: 1) == .waiting)
        #expect(host.says(1) == String(localized: "Asks whether you trust this folder"))
        agent(2, "blocked", "", inferred: true)
        #expect(host.says(2) == String(localized: "Wants your attention"))
        agent(3, "blocked", "allow edit to retry.rs?")
        #expect(host.says(3) == "Allow edit to retry.rs?")
        agent(4, "working", "\n measuring frame times\nmore")
        #expect(host.state(of: 4) == .working)
        #expect(host.says(4) == "measuring frame times")
        agent(5, "blocked", "", kind: "permission")
        #expect(host.says(5) == String(localized: "Needs your approval"))
        var questions = Facts(id: 6)
        questions.app = "claude"
        questions.questions = 2
        host.facts[6] = questions
        #expect(host.state(of: 6) == .waiting)
        #expect(host.says(6) == String(localized: "There are questions for you"))
        var shell = Facts(id: 7)
        shell.program = "zsh"
        shell.title = "zsh"
        shell.folder = "/Users/dev/code/notes"
        host.facts[7] = shell
        #expect(host.says(7) == "~/code/notes")
        // A chat's line is the engine's, in the phone's language; a Terminal's agent's words stay its own.
        let words = ChatWords(["Run %@?": "%@ çalıştırılsın mı?", "Running %@": "Çalıştırıyor: %@"])
        agent(8, "blocked", "Run cargo bench?")
        agent(9, "working", "Running the migration")
        host.layout.chats = [8: "0123456789abcdef0123456789abcdef"]
        #expect(host.says(8, words: words) == "cargo bench çalıştırılsın mı?")
        #expect(host.says(9, words: words) == "Running the migration")
    }

    @Test func anAgentIsKnownByWhatItTellsOfItself() {
        func facts(_ app: String, _ program: String) -> Facts {
            var facts = Facts(id: 1)
            facts.app = app
            facts.program = program
            return facts
        }
        // Typed in a shell, opened by name, and a chat, whose program is Moonship's.
        for agent in [facts("claude-code", "zsh"), facts("", "claude"), facts("claude", "moonship")] {
            #expect(AgentName.program(agent) == "claude" && AgentName.title(agent) == "Claude Code")
        }
        #expect(AgentName.program(facts("", "zsh")) == "zsh")
    }

    @Test func aTabIsCalledByItsConversationWhicheverAgentItIsWith() {
        func called(_ app: String, _ program: String, title: String = "", name: String = "") -> String {
            var facts = Facts(id: 7)
            (facts.app, facts.program, facts.title, facts.name) = (app, program, title, name)
            return facts.displayName
        }
        for (app, program, agent) in [
            ("claude-code", "zsh", "Claude Code"), ("codex", "moonship", "Codex"), ("", "codex", "Codex"),
            ("antigravity", "zsh", "Antigravity"), ("antigravity", "moonship", "Antigravity"),
        ] {
            #expect(called(app, program, title: "Fix the retry") == "Fix the retry")
            // Nothing was said to it yet.
            #expect(called(app, program) == agent)
            #expect(called(app, program, title: "Fix the retry", name: "Mine") == "Mine")
        }
        #expect(called("", "zsh") == "zsh" && called("", "zsh", title: "~/orbit") == "~/orbit")
        #expect(called("my-agent", "zsh") == "my-agent" && called("", "") == "Terminal 7")
        #expect(called("", "moonship") == String(localized: "Chat"))
    }

    @Test func aNameFromATaskEndsBeforeItsLittleWords() {
        for (task, name) in [
            ("Make the retry test wait for the server instead of sleeping", "Make the retry test wait"),
            ("Add a retry budget to the uploader", "Add a retry budget to the uploader"),
            ("Giriş sayfasındaki hatayı düzelt ve testleri bir de", "Giriş sayfasındaki hatayı düzelt"),
            ("\n\n  Fix login\nsecond line", "Fix login"),
            ("Refactor the scheduler so that it is able to", "Refactor the scheduler so that it"),
            ("???", "Task"),
            ("Ünlü harfleri büyük ve küçük yaz ile birlikte uzun", "Ünlü harfleri büyük ve küçük yaz"),
        ] {
            #expect(WorkspaceTitle.firstLine(task) == name, "\(task)")
        }
    }

    @Test func onlyATakenNameGetsTheNextNumber() {
        #expect(
            Array(WorkspaceTitle.names("Fix login", used: []).prefix(3)) == ["Fix login", "Fix login 2", "Fix login 3"])
        #expect(WorkspaceTitle.names("Fix login", used: ["fix login", "fix login 2"]).first == "Fix login 3")
        #expect(WorkspaceTitle.names("  ", used: ["workspace 1"]).first == "Workspace 2")
    }
}

@MainActor @Suite struct SettingsOfEarlierVersions {
    /// As build 94 (0.15.8) saved them on a phone in use, with a key bar
    /// that names the drawn shortcut key, which left.
    private let build94 = #"""
        {"lock":true,"type":{"cursor":2,"bright":false,"improveContrast":false,"leading":1.5,"family":"Menlo","size":15},
         "haptics":true,"shortcuts":[{"enter":false,"label":"git","id":"4F206539-6CF1-40DF-86A7-4A8D1C7FB537",
         "text":"git status --short"}],"alerts":true,"watch":false,"theme":"OLED",
         "keyBar":{"left":["key-1","draw","key-3","mod-4"],"right":["ctrl-C","char-/"],"symbols":true,
                   "keepKeyboard":false,"manual":false,"delay":330,"horizontal":70,"vertical":70}}
        """#

    @Test func theThemeTextAlertsLockAndKeyBarOfBuild94Survive() {
        let preferences = Preferences(data: Data(build94.utf8))
        #expect(preferences.choice == "OLED")
        #expect(preferences.theme(for: .light).name == Theme.oled.name)
        #expect(preferences.type.size == 15 && preferences.type.family == "Menlo")
        #expect(preferences.lock && preferences.alerts)
        #expect(preferences.keyBar.keys(leftSide: true).map(\.id) == ["key-1", "key-3", "mod-4"])
        #expect(preferences.keyBar.keys(leftSide: false).map(\.id) == ["ctrl-C", "char-/"])
        #expect(preferences.keyBar.symbols)
    }

    @Test func settingsWithoutAControlAnyMoreAreIgnored() {
        let type = Preferences(data: Data(build94.utf8)).type
        #expect(type.leading == TypeSettings().leading && type.cursor == 1 && type.bright && type.improveContrast)
    }

    @Test func onePartInAnotherShapeKeepsTheOthers() {
        let odd = build94.replacingOccurrences(of: #""keyBar":{"left""#, with: #""keyBar":{"left":7,"was""#)
        let preferences = Preferences(data: Data(odd.utf8))
        #expect(preferences.keyBar == .standard)
        #expect(preferences.choice == "OLED" && preferences.lock && preferences.type.size == 15)
    }
}

@MainActor @Suite struct ClosingATab {
    @Test func aTabWithHelpersAsksFirst() throws {
        let fleet = Fleet(windows: ProfileWindows())
        fleet.started = true
        fleet.locked = false
        let host = fleet.add(Profile(name: "Mac", endpoint: .init(host: "host.invalid", user: "dev")))
        host.state = .online
        host.layout.rows = [.terminal(1), .terminal(2)]
        host.layout.parents[2] = 1
        fleet.closeTab(host, id: 1)
        guard case .close(let computer, let id) = fleet.panel else {
            Issue.record("closing a tab with a Helper did not ask")
            return
        }
        #expect(computer == host.id && id == 1)
    }

    @Test func aTabOfAPlainSSHComputerAsksFirst() throws {
        let fleet = Fleet(windows: ProfileWindows())
        fleet.started = true
        fleet.locked = false
        let host = fleet.add(Profile(name: "Box", endpoint: .init(host: "host.invalid", user: "dev"), mode: .tmux))
        host.state = .online
        let id = host.shells.add(.init(program: .tmux, session: "notes"))
        host.syncShells()
        fleet.closeTab(host, id: id)
        guard case .close = fleet.panel else {
            Issue.record("closing a tmux tab did not ask")
            return
        }
    }
}
