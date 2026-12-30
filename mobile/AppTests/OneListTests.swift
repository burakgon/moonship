import MoonshipBridge
import SwiftUI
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

    /// What is in something begins under the name of that, so that no
    /// conversation is taken for a project. With room for few words, in a narrow
    /// list or with large text, it is less far in, and still further than what
    /// it is in; and names keep most of the room.
    @Test func whatIsInAProjectStandsUnderItsName() {
        for (scale, width, whole) in [
            (1, 402, true), (1.35, 402, true), (1, 320, true), (1.35, 320, false), (3.1, 402, false), (3.1, 320, false),
        ] as [(CGFloat, CGFloat, Bool)] {
            let size = ListMetrics(scale: scale, width: width)
            let room = { deep in width - size.words(deep) - size.outside - size.inside }
            for deep in 1...3 {
                let far = size.start(deep) - size.start(deep - 1)
                #expect(whole ? size.start(deep) == size.words(deep - 1) : far > 12, "\(scale) in \(width): \(far)")
                #expect(room(deep) > room(0) * 0.6, "\(scale) in \(width): \(room(deep)) of \(room(0))")
            }
        }
    }

    /// The branch of a project's own folder is told beside its name where one can
    /// read it: all of it, or so much of a long one as says something.
    @Test func aBranchIsToldOnlyWhereOneCanReadIt() throws {
        let size = ListMetrics(scale: 1)
        /// How a heading is drawn in so much room, else in as much as it needs.
        func drawn(_ branch: String?, in width: CGFloat? = nil) throws -> UIImage {
            var drawer = ListDrawer(id: "orbit", host: UUID(), kind: .project, root: "/code/orbit", name: "orbit")
            (drawer.computer, drawer.branch) = ("Studio", branch)
            let name = DrawerName(drawer: drawer, open: true, size: size)
            return try #require(ImageRenderer(content: name.frame(width: width, alignment: .leading)).uiImage)
        }
        func told(_ branch: String, in width: CGFloat) throws -> Bool {
            try drawn(branch, in: width).pngData() != drawn(nil, in: width).pngData()
        }
        let least = try drawn(nil).size.width + size.gap + size.line + ComputerSign.gap + 64
        let long = "a-branch-with-quite-a-long-name"
        #expect(try drawn(long).size.width > least + 40)
        #expect(try !told(long, in: least - 2) && told(long, in: least + 2))
        let short = try drawn("ui").size.width
        #expect(short < least - 20)
        #expect(try !told("ui", in: short - 2) && told("ui", in: short + 2))
    }

    /// Typed without the marks of its letters a word finds the one that has them, and what an
    /// agent does is found as its name is.
    @Test func aSearchNeedsNoMarksOnItsLetters() {
        #expect(CommandSearch("ISTANBUL").score("İstanbul") == 0 && CommandSearch("igd").score("Iğdır") == 1)
        #expect(CommandSearch("calisiyor").score("Klavye", "Çalışıyor") == 3)
        #expect(CommandSearch("inceleme bekliyor").score("İnceleme", "Yanıtınızı bekliyor Claude Code") == 3)
        #expect(CommandSearch("inceleme calisiyor").score("İnceleme", "Yanıtınızı bekliyor") == nil)
        #expect(CommandSearch("  ").isEmpty && CommandSearch("  ").score("İnceleme") == 0)
    }

    /// A computer of before Projects tells folders alone: each stands for its
    /// project, and another row of it under it.
    @Test func aProjectsRowsStandTogetherWhereItFirstAppears() {
        let rows = [row("/code/orbit", [1]), row("/code/atlas", [2]), row("/code/orbit", [3]), row("/code/notes", [4])]
        let entries = ListComputer(rows: rows, facts: [:], layout: Sidebar()).entries()
        #expect(entries.map(\.row.terminals) == [[1], [3], [2], [4]])
        #expect(entries.map(\.place) == [.own, .task, .own, .own])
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
        // Why it asks is the agent's own, and stands before that.
        agent(8, "blocked", "To measure it · Run cargo bench?")
        #expect(host.says(8, words: words) == "To measure it · cargo bench çalıştırılsın mı?")
        #expect(host.says(9, words: words) == "Running the migration")
    }

    /// A press on a piece of work goes to its agent where that asks, failed or is done, as the row
    /// says of it; else back to where the person was in it, as on the desktop.
    @Test func aPressOnARowOpensTheAgentTheRowSpeaksOf() throws {
        let fleet = Fleet(windows: ProfileWindows())
        fleet.started = true
        fleet.locked = false
        defer { fleet.shutdown() }
        let host = fleet.add(Profile(name: "Mac", endpoint: .init(host: "host.invalid", user: "dev")))
        host.state = .online
        host.projects.take(
            try ProjectCatalog(
                reading: Data(
                    #"""
                    {"version":1,"agents":[],"workspaces":[{"id":"\#(ScriptedComputer.id)","root":"/orbit","project":"orbit",
                    "name":"Flaky test","folder":"/ws/flaky","branch":"ms/flaky","terminals":[1,2,3],"git":true}]}
                    """#.utf8)), on: host)
        host.layout.rows = [.terminal(1), .terminal(2), .terminal(3)]
        for id: TerminalID in [1, 2, 3] {
            var facts = Facts(id: id)
            facts.program = id == 2 ? "claude" : "zsh"
            facts.app = id == 2 ? "claude-code" : ""
            facts.folder = "/ws/flaky"
            host.facts[id] = facts
            host.terminals[id] = Terminal(id: id, host: host)
        }
        host.projects.arrange(on: host)
        fleet.show(host)
        /// Which tab a press opens while the second says `status`, and the first was in front.
        func opens(_ status: String, unseen: Bool = false) throws -> TerminalID? {
            host.facts[2]?.status = status
            host.layout.unseen = unseen ? [2] : []
            fleet.select(host, 1)
            let drawers = fleet.drawers(of: [host])
            let page = ListPage(drawers, fleet.list.take(drawers))
            let work = try #require(page.rows.first { $0.kind == .task })
            fleet.follow(page.lead(.name, work), of: page.drawers[work.drawer])
            return host.selected
        }
        #expect(try opens("blocked") == 2, "It asks")
        #expect(try opens("error") == 2, "It failed")
        #expect(try opens("done", unseen: true) == 2, "It is done")
        #expect(try opens("working") == 1, "It works: back to where the person was")
        #expect(try opens("idle") == 1, "Nothing is new")
        // With several the row is its branch's, which leads back to where the
        // person was whoever asks, and the row of each leads to its own.
        host.facts[3]?.app = "codex"
        #expect(try opens("blocked") == 1, "Its own row says that it asks")
        let drawers = fleet.drawers(of: [host])
        let page = ListPage(drawers, fleet.list.take(drawers))
        for row in page.rows where row.kind.isWork && row.kind != .task {
            fleet.follow(page.lead(.name, row), of: page.drawers[row.drawer])
            #expect(host.selected == (row.kind == .agent(0) ? 2 : 3))
        }
        #expect(page.rows.map(\.kind) == [.project, .task, .agent(0), .agent(1)])
    }

    /// A Helper has a row and a tab of its own, steadily: the row of who opened
    /// it leads to that, whichever was looked at last and whatever one asks. The
    /// computer has it among the Terminals of the same workspace.
    @Test func aRowLeadsToItsOwnConversationWhicheverHelperOfItWasLookedAt() throws {
        let fleet = Fleet(windows: ProfileWindows())
        fleet.started = true
        fleet.locked = false
        defer { fleet.shutdown() }
        let host = fleet.add(Profile(name: "Mac", endpoint: .init(host: "host.invalid", user: "dev")))
        host.state = .online
        host.projects.take(
            try ProjectCatalog(
                reading: Data(
                    #"""
                    {"version":1,"agents":[],"workspaces":[{"id":"w1","root":"/game","project":"game","name":"game",
                    "folder":"/game","branch":"","shared":true,"terminals":[]},{"id":"w2","root":"/game",
                    "project":"game","name":"Name the game","folder":"/game","branch":"","shared":true,
                    "terminals":[1,2,3,4]}]}
                    """#.utf8)), on: host)
        host.layout.rows = [.terminal(1), .terminal(4)]
        host.layout.parents = [2: 1, 3: 2]
        for (id, program) in [1: "claude", 2: "codex", 3: "agy", 4: "zsh"] as [TerminalID: String] {
            var facts = Facts(id: id)
            (facts.program, facts.app) = (program, id == 4 ? "" : program)
            (facts.status, facts.folder) = (id == 4 ? "" : "idle", "/game")
            host.facts[id] = facts
            host.terminals[id] = Terminal(id: id, host: host)
        }
        host.projects.arrange(on: host)
        fleet.show(host)
        /// Where the row leads while `id` is in front here.
        func leads(from id: TerminalID) throws -> TerminalID? {
            fleet.select(host, id)
            let drawers = fleet.drawers(of: [host])
            let page = ListPage(drawers, fleet.list.take(drawers))
            #expect(page.rows.map(\.kind) == [.project, .task, .helper(0), .helper(1)], "\(id) is in front")
            #expect(page.rows.compactMap { ListPage.terminal(of: $0, page.drawers[0].entries[$0.entry]) } == [1, 2, 3])
            #expect(host.tabOrder == [1, 2, 3, 4], "Nor does a look move a tab")
            let row = try #require(page.rows.first { $0.kind == .task })
            guard case .tab(let tab) = page.lead(.name, row) else { return nil }
            return tab
        }
        for (status, unseen) in [("idle", []), ("working", []), ("done", [2, 3]), ("blocked", [2, 3])]
            as [(String, Set<TerminalID>)]
        {
            for id: TerminalID in [2, 3] { host.facts[id]?.status = status }
            host.layout.unseen = unseen
            for id: TerminalID in [1, 2, 3] { #expect(try leads(from: id) == 1, "\(status), from \(id)") }
        }
        // Back to its other tab, where they were before they looked at one.
        for (id, tab) in [(4, 4), (2, 4), (1, 1)] as [(TerminalID, TerminalID)] {
            #expect(try leads(from: id) == tab, "From \(id)")
        }
        // It is there to be read once its program ended, too.
        host.facts[3]?.exitStatus = 0
        #expect(try leads(from: 2) == 1)
    }

    /// A plan's stop, as `sidebar/list.rs` tells it: no failure; under
    /// Working while it goes on by itself, under Needs You where it waits
    /// for the person; its words, by the computer's clock.
    @Test func aConversationItsPlanStoppedWaitsForItAndNeedsThePersonOnlyWhereNothingGoesOnWithoutThem() {
        let host = Computer(Profile(name: "Mac", endpoint: .init(host: "host.invalid", user: "dev")))
        let now = UInt64(Date.now.timeIntervalSince1970)
        var stopped = Facts(id: 2)
        stopped.status = "error"
        stopped.message = "Claude Code reached its usage limit"
        stopped.app = "claude"
        stopped.program = "claude"
        host.facts[2] = stopped
        // Told nothing of a plan: a failure, as a computer of before tells it.
        #expect(host.state(of: 2) == .failed && host.says(2) == "Claude Code reached its usage limit")
        var list = ListState()
        let clock = { (at: UInt64) in PlanStopWords.when(at, now: now, phone: Date(timeIntervalSince1970: Double(now))) }
        for (stop, state) in [
            (PlanStop(case: .goesOn, until: now + 600, limit: "5-hour limit"), WorkspaceState.plan),
            (PlanStop(case: .usedUp, until: now + 600, limit: "5-hour limit"), .plan),
            (PlanStop(case: .usedUp, until: now - 60, limit: "5-hour limit"), .planNeedsYou),
            (PlanStop(case: .usedUp, until: nil, limit: "5-hour limit"), .planNeedsYou),
            (PlanStop(case: .passed, until: now - 60, limit: "5-hour limit"), .planNeedsYou),
            (PlanStop(case: .willNotTerminal, until: now + 600, limit: "5-hour limit"), .planNeedsYou),
        ] {
            list.plans = [2: stop]
            host.layout.list = list
            #expect(host.state(of: 2) == state, "\(stop)")
            #expect(host.says(2) == PlanStopWords.line(stop, now: now, clock: clock), "\(stop)")
            #expect(ListShows.working.shows(state) == (state == .plan) && ListShows.needsYou.shows(state) == (state == .planNeedsYou))
            #expect(state.spoken != WorkspaceState.failed.spoken)
        }
        list.plans = [2: PlanStop(case: .goesOn, until: now + 600, limit: "5-hour limit")]
        host.layout.list = list
        #expect(host.says(2, words: ChatWords([:])) == "Goes on at \(clock(now + 600))")
        // In the phone's language by the engine's table, as the bell's entry says it.
        let words = ChatWords(["Goes on at %@": "%@ saatinde sürer"])
        #expect(host.says(2, words: words) == "\(clock(now + 600)) saatinde sürer")
        #expect(host.state(of: 2) == .plan && host.subtitle(of: 2) == host.says(2))
        // Once it works again its plan's stop is no more: the Core tells it
        // only beside the error.
        stopped.status = "working"
        host.facts[2] = stopped
        #expect(host.state(of: 2) == .working)
    }

    /// One that was put to sleep says so before what it said last, whatever
    /// sign it keeps: an answer nobody has read keeps its own, and so does
    /// its plan's stop, as of any agent. That it did not wake is a failure.
    @Test func anAgentAsleepSaysSoWhateverSignItKeeps() {
        let host = Computer(Profile(name: "Mac", endpoint: .init(host: "host.invalid", user: "dev")))
        func told(
            _ status: String, _ sleep: Sleep = .asleep, _ says: String = "All 14 tests pass", unseen: Bool = false,
            plan: PlanStop? = nil
        ) -> WorkspaceState {
            var facts = Facts(id: 2)
            (facts.status, facts.app, facts.program) = (status, "claude", "claude")
            (facts.message, facts.sleep, facts.sleepSays) = ("Asleep · Press Return to wake it", sleep, says)
            host.facts[2] = facts
            host.layout.unseen = unseen ? [2] : []
            var list = ListState()
            list.plans = plan.map { [2: $0] } ?? [:]
            host.layout.list = list
            return host.state(of: 2)
        }
        let asleep = String(localized: "Asleep · \("All 14 tests pass")")
        #expect(told("idle") == .asleep && host.says(2) == asleep && host.subtitle(of: 2).hasSuffix(asleep))
        #expect(told("idle", .asleep, "") == .asleep && host.says(2) == String(localized: "Asleep"))
        #expect(told("done", unseen: true) == .done && host.says(2) == asleep)
        #expect(told("done") == .asleep)
        #expect(told("error", unseen: true) == .failed && host.says(2) == asleep)
        #expect(told("idle", .waking, "") == .waking && host.says(2) == String(localized: "Waking…"))
        // Nobody has to do anything for one on its way, and it is not at work.
        #expect(!ListShows.working.shows(.waking) && !ListShows.needsYou.shows(.waking))
        // Its plan's stop is no failure, and its words wait until it is awake.
        let now = UInt64(Date.now.timeIntervalSince1970)
        for (stop, state) in [
            (PlanStop(case: .goesOn, until: now + 600, limit: "5-hour limit"), WorkspaceState.plan),
            (PlanStop(case: .willNotTerminal, until: now + 600, limit: "5-hour limit"), .planNeedsYou),
        ] {
            #expect(told("error", unseen: true, plan: stop) == state && host.says(2) == asleep)
            #expect(told("error", .notWoken, "Its conversation is gone.", plan: stop) == .failed)
            let why = ChatWords.local("Its conversation is gone.")
            #expect(host.says(2) == String(localized: "It did not wake: \(why)"))
        }
    }

    /// The phone's own alert: an error waits for the Sidebar answer that
    /// tells the plans, so a plan's stop sent its status first is said in
    /// the plan's words, never as an error; any other goes at once.
    @Test func anAlertOfAnErrorWaitsForThePlansAndSaysAPlansStopInItsWords() async throws {
        let now: UInt64 = 1_800_000_000
        var plans = [TerminalID: PlanStop]()
        var told = [String]()
        let alerts = HeldAlerts(wait: .milliseconds(200))
        alerts.tell = { facts in told.append(Fleet.alerted(facts, plan: plans[facts.id], now: now)) }
        func agent(_ id: TerminalID, _ status: String) -> Facts {
            var facts = Facts(id: id)
            facts.status = status
            facts.program = "claude"
            return facts
        }
        // The status first, the plans after.
        alerts.status(agent(3, "error"))
        #expect(told.isEmpty && alerts.holds(3))
        plans[3] = PlanStop(case: .goesOn, until: now + 3630, limit: "5-hour limit")
        alerts.release()
        let words = PlanStopWords.line(plans[3]!, now: now)
        let title = ChatWords.shared.local("Claude Code reached its 5-hour limit")
        #expect(told == ["\(title). \(words)."])
        #expect(!told[0].contains("error") && !alerts.holds(3))
        // No Sidebar answer comes: after its wait, an error is an error.
        told = []
        alerts.status(agent(4, "error"))
        try await Task.sleep(for: .milliseconds(600))
        #expect(told == [String(localized: "An agent reported an error.")])
        // One that went on before its answer is alerted no more; any other
        // status goes at once.
        told = []
        alerts.status(agent(5, "error"))
        alerts.drop(5)
        alerts.status(agent(6, "blocked"))
        #expect(told == [String(localized: "An agent is waiting for you.")])
        try await Task.sleep(for: .milliseconds(400))
        #expect(told.count == 1)
    }

    /// A note of taking back is made of sentences the table holds one by
    /// one, as Android's `EngineWords.sentences` says them.
    @Test func aNoteOfSeveralSentencesIsSaidSentenceBySentence() {
        let words = ChatWords([
            "Went back to before %@.": "%@ öncesine dönüldü.",
            "Went back to before your message.": "Mesajınızın öncesine dönüldü.",
            "The files were taken back too.": "Dosyalar da geri alındı.",
            "A repository inside this folder at that checkpoint, %@, is no longer there: files made since were kept, as some may be its own.":
                "O kontrol noktasında bu klasörün içinde olan bir depo, %@, artık yerinde değil: o zamandan beri oluşan dosyalar, bazıları onun olabileceği için tutuldu.",
            "%@ was not started. Its folder is not trusted.": "%@ başlatılmadı. Klasörüne güvenilmiyor.",
            "%@ reached its 5-hour limit": "%@ 5 saatlik sınırına ulaştı",
            "Terminal %@ holds no chat. Open its agent as a chat.":
                "Terminal %@ içinde sohbet yok. Ajanını sohbet olarak açın.",
            "Send Again to try once more. Nothing was lost.":
                "Yeniden denemek için Tekrar Gönder. Hiçbir şey kaybolmadı."
        ])
        #expect(
            words.sentences(
                "Went back to before “Fix the parser.”. The files were taken back too. A repository inside this folder at that checkpoint, vendor/lib/, is no longer there: files made since were kept, as some may be its own."
            )
                == "“Fix the parser.” öncesine dönüldü. Dosyalar da geri alındı. O kontrol noktasında bu klasörün içinde olan bir depo, vendor/lib/, artık yerinde değil: o zamandan beri oluşan dosyalar, bazıları onun olabileceği için tutuldu."
        )
        // One the table does not know stays as it came beside those it does.
        #expect(
            words.sentences("Went back to before your message. Two of them had never been kept at all.")
                == "Mesajınızın öncesine dönüldü. Two of them had never been kept at all.")
        // A key of more than one sentence is taken whole, and one sentence as the table says it.
        #expect(words.sentences("Codex was not started. Its folder is not trusted.") == "Codex başlatılmadı. Klasörüne güvenilmiyor.")
        // So it is behind another sentence, with a place in it and without one.
        #expect(
            words.sentences("The files were taken back too. Terminal 3 holds no chat. Open its agent as a chat.")
                == "Dosyalar da geri alındı. Terminal 3 içinde sohbet yok. Ajanını sohbet olarak açın.")
        #expect(
            words.sentences(
                "Two of them were kept. The files were taken back too. Send Again to try once more. Nothing was lost.")
                == "Two of them were kept. Dosyalar da geri alındı. Yeniden denemek için Tekrar Gönder. Hiçbir şey kaybolmadı."
        )
        #expect(words.sentences("Claude Code reached its 5-hour limit") == "Claude Code 5 saatlik sınırına ulaştı")
        #expect(words.sentences("Measure the frames. Then stop.") == "Measure the frames. Then stop.")
        #expect(ChatWords.sentences(of: "One. Two!  “Three” 4 four. e.g. five").map(String.init) == ["One.", " Two!", "  “Three” 4 four. e.g. five"])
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

    /// A conversation has one name wherever it is said: in the list, on its tab
    /// and over its chat. A branch that has several has one of its own.
    @Test func aConversationHasOneNameWhereverItIsSaid() throws {
        /// What the row of a piece of work is called whose first words were "Look
        /// into the bridge", and each of its agents, as the list has them and as
        /// their tabs do.
        func names(
            _ agents: Int = 2, named: Bool = false, title: String = "", given: String = "", folder: String = "/ws/bridge"
        ) throws -> [String] {
            let host = Computer(Profile(name: "Studio", endpoint: .init(host: "studio.invalid", user: "dev")))
            host.projects.take(
                try ProjectCatalog(
                    reading: Data(
                        #"""
                        {"version":1,"agents":[],"workspaces":[{"id":"w","root":"/orbit","project":"orbit",
                        "name":"\#(folder == "/orbit" ? "orbit" : "Look into the bridge")","folder":"\#(folder)",
                        "branch":"ms/bridge","terminals":\#(Array(1...agents)),"git":true,"named":\#(named)}]}
                        """#.utf8)), on: host)
            let tabs = [(TerminalID(1), title), (2, "")].prefix(agents)
            for (id, title) in tabs {
                var facts = Facts(id: id)
                (facts.program, facts.app, facts.status) = ("claude", "claude-code", "idle")
                (facts.title, facts.name) = (title, id == 1 ? given : "")
                host.facts[id] = facts
                host.terminals[id] = Terminal(id: id, host: host)
            }
            host.layout.rows = tabs.map { .terminal($0.0) }
            host.projects.arrange(on: host)
            let entry = try #require(host.entries.first)
            let listed = entry.agents.map(\.name)
            #expect(tabs.compactMap { host.terminals[$0.0]?.called } == listed)
            let without = given.isEmpty ? listed[0] : try names(agents, named: named, title: title, folder: folder)[1]
            #expect(host.called(1, given: false) == without)
            return [entry.name] + listed
        }
        for (one, name) in [
            (try names(1), "Look into the bridge"), (try names(1, title: "Flaky bridge"), "Flaky bridge"),
            // It says no more than its agent's name.
            (try names(1, title: "Claude Code"), "Look into the bridge"),
            (try names(1, named: true, title: "Flaky bridge"), "Look into the bridge"),
            (try names(1, named: true, title: "Flaky bridge", given: "Mine"), "Mine"),
        ] { #expect(one == [name, name]) }
        // Of several the first has the words the work began with, until it has
        // a title. What a person called the branch is the name of none of them,
        // and what they called one of them is not the branch's.
        #expect(try names() == ["ms/bridge", "Look into the bridge", "Claude Code"])
        #expect(try names(title: "Flaky bridge") == ["ms/bridge", "Flaky bridge", "Claude Code"])
        #expect(try names(given: "Mine") == ["ms/bridge", "Mine", "Claude Code"])
        #expect(try names(named: true) == ["Look into the bridge", "Claude Code", "Claude Code"])
        #expect(try names(named: true, title: "Flaky bridge") == ["Look into the bridge", "Flaky bridge", "Claude Code"])
        #expect(try names(named: true, given: "Mine") == ["Look into the bridge", "Mine", "Claude Code"])
        // In the project's own folder the project's name is none of a conversation.
        #expect(try names(folder: "/orbit") == ["orbit", "Claude Code", "Claude Code"])
        #expect(try names(title: "Flaky bridge", folder: "/orbit") == ["orbit", "Flaky bridge", "Claude Code"])
    }

    /// An agent has its mark in the colour of its profile, if that has one and
    /// is not the one new work starts with there.
    @Test func anAgentOfAnotherAccountHasTheColourOfThat() throws {
        /// The colour of the agent of each project, by the profile it was
        /// started through.
        func hues(_ profiles: [TerminalID: String], last: String = "claude") throws -> [Int?] {
            let host = Computer(Profile(name: "Studio", endpoint: .init(host: "studio.invalid", user: "dev")))
            func project(_ name: String, _ id: TerminalID, _ more: String = "") -> String {
                #"""
                {"id":"w\#(id)","root":"/\#(name)","project":"\#(name)","name":"\#(name)","folder":"/\#(name)",
                "branch":"main","terminals":[\#(id)],"git":true\#(more)}
                """#
            }
            let rows = [project("orbit", 1), project("notes", 2, #","lastStart":{"always":"claude@work"}"#)]
            host.projects.take(
                try ProjectCatalog(
                    reading: Data(
                        #"""
                        {"version":1,"agents":["claude","codex"],"workspaces":[\#(rows.joined(separator: ","))],
                        "profiles":[{"id":"claude","agent":"claude","title":"Claude Code"},
                        {"id":"claude@work","agent":"claude","title":"Claude Code · Work","colour":"green"},
                        {"id":"codex","agent":"codex","title":"Codex"}],
                        "lastStart":{"profile":"\#(last)","always":"\#(last)"}}
                        """#.utf8)), on: host)
            for id: TerminalID in [1, 2] {
                var facts = Facts(id: id)
                (facts.program, facts.app, facts.status) = ("claude", "claude-code", "idle")
                host.facts[id] = facts
            }
            (host.layout.rows, host.layout.profiles) = ([.terminal(1), .terminal(2)], profiles)
            host.projects.arrange(on: host)
            return host.entries.flatMap(\.agents).map(\.hue)
        }
        let green = ProjectHue.index("green")
        #expect(green != nil)
        #expect(try hues([:]) == [nil, nil], "The agent's own has no colour")
        #expect(try hues([1: "claude@work", 2: "claude@work"]) == [green, nil], "Notes starts with it")
        #expect(try hues([1: "claude@work"], last: "claude@work") == [nil, nil])
    }

    /// New work has the mark of its agent from the moment it was asked for, as
    /// it will once that is there, and keeps it where it could not be started.
    /// A Terminal alone has a shell's.
    @Test func newWorkHasTheMarkOfItsAgentFromTheFirstMoment() throws {
        let source = try ProjectCatalog(
            reading: Data(
                #"""
                {"version":1,"agents":[],"workspaces":[{"id":"w1","root":"/orbit","project":"orbit","name":"orbit",
                "folder":"/orbit","branch":"main","terminals":[],"git":true}]}
                """#.utf8)
        ).workspaces[0]
        func look(_ agent: String, title: String? = nil, failure: String? = nil) throws -> RowLook {
            var order = StartOrder(
                computer: UUID(), source: source, ask: StartAsk(), agent: agent, place: .main, tasks: true)
            order.profile = title.map {
                AgentProfile(id: agent, agent: String(agent.prefix { $0 != "@" }), title: $0)
            }
            let start = Starting(order)
            start.failure = failure
            var list = ListComputer(rows: [], facts: [:], layout: Sidebar())
            (list.starts, list.colours, list.usual) = ([start], ["claude": 1, "claude@work": 3], ["": "claude"])
            let drawers = list.drawers(on: UUID(), called: "Studio")
            let page = ListPage(drawers, ListOrder.fresh(drawers))
            let row = page.rows.first { $0.kind.isWork }
            return page.look(try #require(row))
        }
        #expect(try look("claude", title: "Claude Code").head == .agent("claude", hue: nil))
        let work = try look("claude@work", title: "Claude Code · Work")
        #expect(work.head == .agent("claude", hue: 3) && work.maker == "Claude Code · Work" && work.state == .working)
        // A computer that tells no profiles is asked for the program.
        let failed = try look("agy", failure: "There is no room left.")
        #expect(failed.head == .agent("agy", hue: nil) && failed.maker == "Antigravity" && failed.state == .failed)
        #expect(try look("kimi").head == .agent(nil, hue: nil), "One that the app has no mark for")
        let shell = try look("")
        #expect(shell.head == .shell && shell.maker == nil)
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
            // As the computer gives them: its own examples (`names.rs`).
            ("Fix the login", "Fix the login"),
            ("Fix the login.", "Fix the login"),
            ("Why is the build slow?", "Why is the build slow?"),
            ("Rename foo(bar) to baz", "Rename foo(bar) to baz"),
            (
                "Write a function refuel(fuel, liters) in orbit/math.py that never goes over 100, with a test",
                "Write a function refuel"
            ),
            ("Fix the crash in the parser. It happens when a file is empty.", "Fix the crash in the parser"),
            ("Can you make it faster? The fans are loud.", "Can you make it faster?"),
            ("Support macOS e.g. Sonoma, then newer ones too please", "Support macOS e.g. Sonoma"),
            ("Update to v1.2. Then run everything once more again", "Update to v1.2. Then run everything"),
            ("Girişi düzelt. Boş parola kabul ediliyor.", "Girişi düzelt"),
            ("Bir dosyanın adını değiştirince açık sekme için uyarı ver", "Bir dosyanın adını değiştirince açık"),
            ("Add tests:\n- one\n- two", "Add tests"),
            ("...", "Task"),
            ("(wip", "(wip"),
        ] {
            #expect(WorkspaceTitle.firstLine(task) == name, "\(task)")
        }
    }

    @Test func onlyATakenNameGetsTheNextNumber() {
        #expect(
            Array(WorkspaceTitle.names("Fix login", used: []).prefix(3)) == ["Fix login", "Fix login 2", "Fix login 3"])
        #expect(WorkspaceTitle.names("Fix login", used: ["fix login", "fix login 2"]).first == "Fix login 3")
        #expect(WorkspaceTitle.names("  ", used: ["workspace 1"]).first == "Workspace 2")
        // Past the first few further apart, for branches the list does not know of.
        let names = WorkspaceTitle.names("Fix login", used: ["fix login 3", "fix login 16"])
        #expect(names.prefix(7).map { $0.dropFirst(9) } == ["", " 2", " 4", " 5", " 10", " 20", " 40"])
        #expect(names.count == 20 && Set(names).count == 20)
    }
}

/// An agent its shell holds stopped with Ctrl-Z (0.29): at rest, ringing
/// nothing, its row saying so in the computer's words.
@MainActor @Suite struct AnAgentStoppedWithCtrlZ {
    @Test func itsRowSaysSoAndAsksNothing() {
        var facts = Facts(id: 4)
        facts.program = "claude"
        facts.status = "idle"
        facts.message = Facts.stoppedJob
        var listing = ListComputer(rows: [], facts: [4: facts], layout: Sidebar())
        listing.words = ChatWords([:])
        #expect(listing.says(4) == "Stopped with Ctrl-Z · type fg")
        #expect(ListComputer.state(facts, unseen: [4]) == .quiet && !facts.needsAttention)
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

/// What stands before a tab's name.
@MainActor @Suite struct TheSignOfATab {
    @Test func anAgentThatHasNotToldHowItGoesHasItsMark() {
        let host = Computer(Profile(name: "Studio", endpoint: .init(host: "studio.invalid", user: "test")))
        let terminal = Terminal(id: 4, host: host)
        var facts = Facts(id: 4)
        facts.program = "zsh"
        (host.facts[4], host.terminals[4]) = (facts, terminal)
        #expect(host.sign(of: terminal).shell && host.sign(of: terminal).agent == nil)
        // Typed to that shell, or woken there a moment ago.
        facts.app = "claude-code"
        host.facts[4] = facts
        #expect(!host.sign(of: terminal).shell && host.sign(of: terminal).agent == "claude")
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
        guard case .close(let computer, let id, let others) = fleet.panel else {
            Issue.record("closing a tab with a Helper did not ask")
            return
        }
        #expect(computer == host.id && id == 1 && others.isEmpty)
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
