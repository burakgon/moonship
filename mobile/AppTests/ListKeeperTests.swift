import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// The list and its drawers over the hours in which the phone is used and is
/// not, with computers that answer late and clocks that differ. Which place each
/// project takes in it `docs/cases/order.txt` says.
@MainActor @Suite struct TheListWhileItIsUsed {
    /// A phone with a clock of its own, and what it keeps.
    @MainActor private final class Phone {
        var now = Date(timeIntervalSince1970: 1_800_000_000)
        let store: UserDefaults
        private let suite = "list-keeper-" + UUID().uuidString
        let host = UUID()

        init() { store = UserDefaults(suiteName: suite)! }
        func end() { store.removePersistentDomain(forName: suite) }

        func keeper() -> ListKeeper { ListKeeper(store: store) { [unowned self] in now } }

        /// A project written in so many seconds ago by the clock of its
        /// computer, which is `ahead` of the phone's.
        func project(_ name: String, _ ago: TimeInterval, ahead: TimeInterval = 0) -> ListDrawer {
            let time = UInt64(now.timeIntervalSince1970 + ahead - ago)
            return ListDrawer(
                id: ListDrawer.key(host, name), host: host, kind: .project, root: name, name: name,
                blocks: [ListBlock(line: .init(key: "a1", wrote: time), rows: [], put: nil)],
                time: Wrote(wrote: time, looked: time), ahead: ahead)
        }

        /// The same, written in now.
        func written(_ drawer: ListDrawer) -> ListDrawer {
            var drawer = drawer
            let time = UInt64(now.timeIntervalSince1970 + drawer.ahead)
            drawer.time = Wrote(wrote: time, looked: time)
            drawer.blocks = [ListBlock(line: .init(key: "a1", wrote: time), rows: [], put: nil)]
            return drawer
        }

        /// The same, with an agent in it that asks something, or does no more.
        func asks(_ drawer: ListDrawer, _ asks: Bool = true) -> ListDrawer {
            var drawer = drawer
            drawer.blocks[0].line.alive = asks
            return drawer
        }
    }

    private func names(_ shown: [ListOrder.Shown]) -> [String] {
        shown.map { $0.key.split(separator: "\t").last.map(String.init)! + ($0.open ? "" : " shut") }
    }

    /// What they write in is on top at once, also under their hands. No drawer
    /// shuts there: only once nobody touched the phone for an hour, before the
    /// list is seen.
    @Test func whatTheyWriteInIsOnTopAtOnceAndNoDrawerShutsWhileThePhoneIsUsed() {
        let phone = Phone()
        defer { phone.end() }
        let keeper = phone.keeper()
        var (orbit, notes) = (phone.project("orbit", 600), phone.project("notes", 7200))
        let atlas = phone.project("atlas", TimeInterval(ListOrder.fresh) - 1800)
        #expect(names(keeper.take([orbit, notes, atlas])) == ["orbit", "notes", "atlas"])
        phone.now += 60
        keeper.touch()
        notes = phone.written(notes)
        #expect(names(keeper.take([orbit, notes, atlas])) == ["notes", "orbit", "atlas"])
        // Every touch holds the drawers for an hour more.
        phone.now += 3000
        keeper.touch()
        phone.now += 3000
        orbit = phone.written(orbit)
        #expect(names(keeper.take([orbit, notes, atlas])) == ["orbit", "notes", "atlas"])
        phone.now += 700
        keeper.returned()
        #expect(names(keeper.take([orbit, notes, atlas])) == ["orbit", "notes", "atlas shut"])
    }

    /// A person who touches the screen while the computers are still on their
    /// way has the drawers by what they tell, and not by what was kept: but none
    /// opens under the finger.
    @Test func theDrawersAreByWhatTheComputersTellAlsoAfterAnEarlyTouch() {
        let phone = Phone()
        defer { phone.end() }
        let keeper = phone.keeper()
        var (orbit, notes) = (phone.project("orbit", 600), phone.project("notes", 90_000))
        #expect(names(keeper.take([orbit, notes], waits: true)) == ["orbit", "notes shut"])
        phone.now += 1
        keeper.hand(down: true)
        notes = phone.asks(notes)
        #expect(names(keeper.take([orbit, notes], waits: true)) == ["orbit", "notes shut"], "A finger is on it")
        phone.now += 1
        keeper.hand(down: false)
        #expect(names(keeper.take([orbit, notes])) == ["orbit", "notes shut"], "It presses something now")
        phone.now += 2
        #expect(names(keeper.take([orbit, notes])) == ["orbit", "notes"])
        // All have told theirs: from now on they hold, by that touch.
        notes = phone.asks(notes, false)
        #expect(names(keeper.take([orbit, notes])) == ["orbit", "notes"])
        orbit = phone.project("orbit", 90_000)
        #expect(names(keeper.take([orbit, notes])).allSatisfy { !$0.hasSuffix("shut") })
    }

    /// Looked at again for a person who used it before, it is seen from its top:
    /// once, and never while they use it.
    @Test func theListIsSeenFromItsTopOnceItsDrawersWereLookedAtAgain() {
        let phone = Phone()
        defer { phone.end() }
        let keeper = phone.keeper()
        let all = [phone.project("orbit", 600), phone.project("notes", 7200)]
        func renewals() -> Int {
            _ = keeper.take(all)
            return keeper.renewals
        }
        #expect(renewals() == 0, "It begins there")
        phone.now += 11
        keeper.touch()
        #expect(renewals() == 0)
        phone.now += 3500
        #expect(renewals() == 0)
        phone.now += 200
        keeper.returned()
        #expect(renewals() == 1)
        #expect(renewals() == 1)
        // The first touch comes while the computers still tell theirs.
        keeper.touch()
        phone.now += 2
        #expect(renewals() == 1)
        // Two hours later that touch comes before the list was looked at.
        phone.now += 7200
        keeper.returned()
        keeper.touch()
        #expect(renewals() == 1, "Under the finger it stays")
        phone.now += 2
        #expect(renewals() == 2)
        #expect(renewals() == 2)
    }

    /// One that never answers is not waited for longer than ten seconds.
    @Test func aComputerThatDoesNotAnswerKeepsNoListOpen() {
        let phone = Phone()
        defer { phone.end() }
        let keeper = phone.keeper()
        let orbit = phone.project("orbit", 600)
        var notes = phone.asks(phone.project("notes", 90_000))
        keeper.touch()
        phone.now += 5
        #expect(names(keeper.take([orbit, notes], waits: true)) == ["orbit", "notes"])
        notes = phone.asks(notes, false)
        #expect(names(keeper.take([orbit, notes], waits: true)) == ["orbit", "notes shut"], "It is waited for")
        phone.now += 6
        #expect(names(keeper.take([orbit, notes], waits: true)) == ["orbit", "notes shut"])
        notes = phone.asks(notes)
        #expect(names(keeper.take([orbit, notes], waits: true)) == ["orbit", "notes shut"], "They hold now")
    }

    /// How far a clock is ahead is read again and again and is never twice the
    /// same: that is no writing of the person's.
    @Test func anotherSecondOfAComputersClockIsNoWriting() {
        let phone = Phone()
        defer { phone.end() }
        let keeper = phone.keeper()
        let orbit = phone.project("orbit", 600)
        var notes = phone.project("notes", 7200, ahead: 300)
        _ = keeper.take([orbit, notes])
        phone.now += 11
        keeper.touch()
        keeper.shut(notes.id)
        #expect(names(keeper.take([orbit, notes])) == ["orbit", "notes shut"])
        for ahead in [299.0, 298, 301] {
            notes.ahead = ahead
            #expect(names(keeper.take([orbit, notes])) == ["orbit", "notes shut"], "\(ahead)")
        }
        // Written in, it comes to the top at once, and open.
        notes = phone.written(notes)
        #expect(names(keeper.take([orbit, notes])) == ["notes", "orbit"])
    }

    /// Nor is it a sign that somebody else wrote there: what comes back into a
    /// project is as late in it as its computer tells, though its time is turned
    /// into the phone's another time than the project's was.
    @Test func anotherSecondOfAComputersClockTakesNothingFromThePerson() {
        let phone = Phone()
        defer { phone.end() }
        for ahead in [280.0, 320] {
            let keeper = phone.keeper()
            let orbit = phone.project("orbit", 600)
            var notes = phone.project("notes", 60, ahead: 300)
            let (last, old) = (notes.blocks[0].line, UInt64(phone.now.timeIntervalSince1970) + 300 - 7200)
            // The last written was marked as done, and is brought back.
            notes.blocks = [
                ListBlock(line: last, rows: [], put: .done),
                ListBlock(line: .init(key: "a2", wrote: old), rows: [], put: nil),
            ]
            #expect(names(keeper.take([orbit, notes])) == ["orbit", "notes"])
            notes.ahead = ahead
            notes.blocks[0] = ListBlock(line: last, rows: [], put: nil)
            #expect(names(keeper.take([orbit, notes])) == ["notes", "orbit"], "\(ahead)")
            // What an agent began a second after they wrote there stays its own.
            var begun = last
            begun.wrote += 1
            notes.blocks[0] = ListBlock(line: begun, rows: [], put: nil)
            #expect(names(keeper.take([orbit, notes])) == ["orbit", "notes"], "\(ahead)")
        }
    }

    /// By this phone's own clock a computer whose clock is an hour ahead stands
    /// no higher for it.
    @Test func eachComputersTimesAreByItsOwnClock() {
        let phone = Phone()
        defer { phone.end() }
        let ahead = phone.project("notes", 1200, ahead: 3600)
        #expect(names(phone.keeper().take([ahead, phone.project("orbit", 600)])) == ["orbit", "notes"])
        #expect(names(phone.keeper().take([ahead, phone.project("orbit", 1800)])) == ["notes", "orbit"])
    }

    @Test func whatAHandDidIsThereWithTheNextStartAndGoesWithItsComputer() {
        let phone = Phone()
        defer { phone.end() }
        let (orbit, notes) = (phone.project("orbit", 600), phone.project("notes", 90_000))
        var keeper = phone.keeper()
        #expect(names(keeper.take([orbit, notes])) == ["orbit", "notes shut"])
        keeper.shut(orbit.id)
        keeper.open(notes.id)
        #expect(names(keeper.take([orbit, notes])) == ["orbit shut", "notes"])
        phone.now += 7200
        keeper = phone.keeper()
        #expect(names(keeper.take([orbit, notes])) == ["orbit shut", "notes"])
        // Opened by hand it is open as if they had written there: for twelve hours.
        phone.now += 11 * 3600
        #expect(names(phone.keeper().take([orbit, notes])) == ["orbit shut", "notes shut"])
        // Shut by hand it is shut until they write there.
        #expect(names(phone.keeper().take([phone.written(orbit), notes])) == ["orbit", "notes shut"])

        keeper.shut(orbit.id)
        keeper.look(at: orbit.id)
        #expect(phone.keeper().looked(at: orbit.id) > 0)
        keeper.forget(phone.host)
        #expect(phone.keeper().looked(at: orbit.id) == 0)
        #expect(names(phone.keeper().take([phone.project("orbit", 60)])) == ["orbit"])
    }
}

/// The list of several computers, as the app's own window has it.
@MainActor @Suite struct TheListOfSeveralComputers {
    private let fleet = Fleet(windows: ProfileWindows())

    /// A computer with one project and an agent in it, written to so many
    /// seconds ago.
    private func computer(_ name: String, _ project: String, _ id: TerminalID, _ ago: UInt64) throws -> Computer {
        let host = fleet.add(Profile(name: name, endpoint: .init(host: "\(name).invalid", user: "dev")))
        host.state = .online
        host.projects.take(
            try ProjectCatalog(
                reading: Data(
                    #"""
                    {"version":1,"agents":[],"begin":1,"workspaces":[{"id":"w-\#(name)","root":"/code/\#(project)","project":"\#(project)",
                    "name":"\#(project)","folder":"/code/\#(project)","branch":"main","terminals":[\#(id)],"git":true}]}
                    """#.utf8)), on: host)
        var facts = Facts(id: id)
        (facts.program, facts.app, facts.status, facts.title) = ("claude", "claude-code", "working", "Agent \(id)")
        host.facts[id] = facts
        host.terminals[id] = Terminal(id: id, host: host)
        let time = UInt64(Date.now.timeIntervalSince1970) - ago
        var list = ListState()
        list.wrote = WroteTimes(
            rows: [.terminal(id): Wrote(wrote: time, looked: time)],
            projects: ["/code/" + project: Wrote(wrote: time, looked: time)])
        host.layout.rows = [.terminal(id)]
        host.layout.list = list
        host.projects.arrange(on: host)
        return host
    }

    /// The page as it stands now: each drawer with its computer, and the state
    /// of its rows.
    private func stands() -> [String] {
        let drawers = fleet.drawers(of: fleet.listed)
        let page = ListPage(drawers, ListOrder.fresh(drawers))
        return page.rows.map { row in
            let drawer = page.drawers[row.drawer]
            if row.kind == .project {
                return drawer.name + (drawer.computer.map { "@" + $0 } ?? "") + (drawer.lost ? " lost" : "")
            }
            let look = page.look(row)
            return "- " + look.name + (look.state.rests ? "" : " \(look.state)")
        }
    }

    /// Each project says which computer it is on, that of the one the phone is
    /// connected with too.
    @Test func eachProjectSaysItsComputerWhereTheListHasSeveral() throws {
        defer { fleet.shutdown() }
        let studio = try computer("Studio", "orbit", 1, 600)
        #expect(stands() == ["orbit", "- Agent 1 working"], "One alone has no name anywhere")
        let other = try computer("workbench", "notes", 2, 60)
        #expect(stands() == ["notes@workbench", "- Agent 2 working", "orbit@Studio", "- Agent 1 working"])
        let third = try computer("attic", "orbit", 3, 6000)
        #expect(stands().filter { !$0.hasPrefix("-") } == ["notes@workbench", "orbit@Studio", "orbit@attic"])

        // It does not answer: its places stay, without a sign of work.
        other.disconnect()
        #expect(stands().prefix(2) == ["notes@workbench lost", "- Agent 2"])
        #expect(stands().count == 6)
        // The person disconnects one: it leaves the list at once.
        third.leave()
        #expect(stands() == ["notes@workbench lost", "- Agent 2", "orbit@Studio", "- Agent 1 working"])
        #expect(fleet.listed.map(\.id) == [studio.id, other.id])
        other.leave()
        #expect(stands() == ["orbit", "- Agent 1 working"], "It is alone again")
    }

    /// One the person disconnected is out of the list also when the app begins
    /// again, until they connect it.
    @Test func oneThatWasDisconnectedStaysOutUntilItIsConnected() throws {
        defer { fleet.shutdown() }
        _ = try computer("Studio", "orbit", 1, 600)
        let other = try computer("workbench", "notes", 2, 60)
        defer { Computer.forget(other.id) }
        other.leave()
        #expect(other.letGo && !Computer(other.profile).online && Computer(other.profile).letGo)
        fleet.connect(other)
        #expect(!other.letGo && !Computer(other.profile).letGo)
        #expect(fleet.listed.count == 2)
        // The only one of a phone stays: there is no list without it.
        let one = Fleet(windows: ProfileWindows())
        defer { one.shutdown() }
        let alone = one.add(Profile(name: "Box", endpoint: .init(host: "box.invalid", user: "dev")))
        defer { Computer.forget(alone.id) }
        alone.leave()
        #expect(one.listed.map(\.id) == [alone.id])
    }

    /// What a computer told last is on this phone: the next start has every
    /// place before that one answers, and a press leads to what stands there.
    @Test func aStartHasEveryPlaceBeforeTheComputersAnswer() throws {
        defer { fleet.shutdown() }
        let (studio, other) = (try computer("Studio", "orbit", 1, 600), try computer("workbench", "notes", 2, 60))
        defer { for host in [studio, other] { KeptLists.forget(host.id) } }
        fleet.keepLists()
        KeptLists.reread()

        let next = Fleet(windows: ProfileWindows())
        defer { next.shutdown() }
        for host in [studio, other] { _ = next.add(host.profile) }
        let drawers = next.drawers(of: next.listed)
        let page = ListPage(drawers, ListOrder.fresh(drawers))
        #expect(page.drawers.map(\.name) == ["notes", "orbit"])
        #expect(page.drawers.filter { !$0.lost }.isEmpty)
        let looks = page.rows.filter(\.kind.isWork).map(page.look)
        #expect(looks.map(\.name) == ["Agent 2", "Agent 1"])
        // How it went nobody knows, but when they last wrote there.
        #expect(looks.filter { !$0.state.rests || $0.age == nil }.isEmpty)
        let row = try #require(page.rows.first { $0.kind.isWork })
        guard case .tab(2) = page.lead(.name, row) else {
            Issue.record("It leads to \(page.lead(.name, row))")
            return
        }
        next.follow(page.lead(.name, row), of: page.drawers[row.drawer])
        #expect(next.current?.id == other.id && next.current?.selected == 2)

        // Forgotten, nothing of it is here.
        KeptLists.forget(other.id)
        KeptLists.reread()
        #expect(KeptLists.of(other.id) == nil && KeptLists.of(studio.id) != nil)
    }

    /// A list that was kept while a look at a row counted is read by the rules
    /// of now. Of a computer that does not tell when they wrote it has only when
    /// they looked, and a branch goes by its first conversation in it.
    @Test func aListThatWasKeptBeforeStandsByTheRulesOfNow() throws {
        let now = UInt64(Date.now.timeIntervalSince1970)
        let works = try ProjectCatalog(
            reading: Data(
                #"""
                {"version":1,"agents":[],"workspaces":[{"id":"w1","root":"/code/orbit","project":"orbit","name":"orbit",
                "folder":"/code/orbit","branch":"main","terminals":[1],"git":true},{"id":"w2","root":"/code/orbit",
                "project":"orbit","name":"Look into it","folder":"/ws/look","branch":"look","terminals":[2,3],"git":true}]}
                """#.utf8)).workspaces
        /// What it shows: how far in each row stands, its name and how long ago
        /// they wrote there.
        func rows(_ list: KeptList) -> [String] {
            let drawers = list.drawers(on: UUID(), called: "Studio", at: Date(timeIntervalSince1970: TimeInterval(now)))
            let page = ListPage(drawers, ListOrder.fresh(drawers))
            return page.rows.filter(\.kind.isWork).map(page.look).map { look in
                "\(look.deep) \(look.name)" + (look.age.map { " \($0)" } ?? "")
            }
        }
        for wrote in [true, false] {
            func time(_ ago: UInt64) -> [String: Any] { ["wrote": wrote ? now - ago : 0, "looked": now - ago] }
            func agent(_ id: Int, _ name: String, _ ago: UInt64) -> [String: Any] {
                ["id": id, "name": name, "mark": "codex", "strange": true, "talks": true, "time": time(ago)]
            }
            func entry(_ at: Int, _ name: String, _ agents: [[String: Any]], _ ago: UInt64) throws -> [String: Any] {
                [
                    "item": try #require(works[at].kept).base64EncodedString(), "folder": works[at].folder,
                    "terminals": agents.compactMap { $0["id"] }, "task": at > 0, "name": name, "pinned": false,
                    "time": time(ago), "agents": agents,
                ]
            }
            let entries = [
                try entry(0, "orbit", [agent(1, "Fix the list", 600)], 600),
                try entry(1, "Look into it", [agent(2, "Look into it", 60), agent(3, "Second opinion", 120)], 60),
            ]
            let told: [String: Any] = [
                "ahead": 0,
                "drawers": [
                    [
                        "root": "/code/orbit", "name": "orbit", "letters": "Or", "hue": 3, "pinned": false,
                        "archived": false, "time": time(60), "entries": entries,
                    ] as [String: Any]
                ],
            ]
            let before = try JSONDecoder().decode(KeptList.self, from: JSONSerialization.data(withJSONObject: told))
            #expect(
                rows(before) == ["1 look", "2 Look into it 60", "2 Second opinion 120", "1 Fix the list 600"], "\(wrote)")
        }
        // Kept by now, one that they only looked at has no age here either.
        var drawer = ListDrawer(
            id: "orbit", host: UUID(), kind: .project, root: "/code/orbit", name: "orbit",
            time: Wrote(wrote: 0, looked: now))
        var entry = ListEntry(
            row: Projects.Row(workspace: works[0], folder: "/code/orbit", terminals: [1]), place: .own,
            root: "/code/orbit", project: "orbit", name: "orbit", letters: "Or", hue: 3, state: .quiet)
        entry.agents = [
            ListAgent(id: 1, mark: "codex", name: "Fix the list", line: "", time: drawer.time, state: .quiet)
        ]
        drawer.entries = [entry]
        ListComputer(rows: [], facts: [:], layout: Sidebar()).settle(&drawer)
        let kept = try JSONDecoder().decode(KeptList.self, from: JSONEncoder().encode(KeptList([drawer])))
        let agent = try #require(kept.drawers(on: UUID(), called: "Studio").first?.entries.first?.agents.first)
        #expect(agent.name == "Fix the list" && agent.time == drawer.time && agent.age == nil)
    }

    /// The Helpers of a computer that has not answered yet have their rows: they
    /// are there until they are closed. An agent's, and one that a shell opened.
    @Test func theHelpersOfAListThatIsKeptHaveTheirRows() throws {
        let now = UInt64(Date.now.timeIntervalSince1970)
        var drawer = ListDrawer(
            id: "orbit", host: UUID(), kind: .project, root: "/code/orbit", name: "orbit", time: Wrote(at: now - 60))
        func agent(_ id: TerminalID, _ name: String, _ ago: UInt64, _ state: WorkspaceState = .quiet) -> ListAgent {
            ListAgent(id: id, mark: "codex", name: name, line: "", time: Wrote(at: now - ago), state: state)
        }
        var entry = ListEntry(
            row: Projects.Row(workspace: nil, folder: "/code/orbit", terminals: [1, 2, 3, 4]), place: .own,
            root: "/code/orbit", project: "orbit", name: "orbit", letters: "Or", hue: 3, state: .quiet)
        entry.agents = [agent(1, "Fix the list", 60)]
        entry.helpers = [
            ListHelper(agent: agent(2, "Second opinion", 600, .working), under: 1),
            ListHelper(agent: agent(4, "Look at the log", 1200), under: nil),
        ]
        drawer.entries = [entry]
        ListComputer(rows: [], facts: [:], layout: Sidebar()).settle(&drawer)
        let kept = try JSONDecoder().decode(KeptList.self, from: JSONEncoder().encode(KeptList([drawer])))
        let drawers = kept.drawers(on: UUID(), called: "Studio", at: Date(timeIntervalSince1970: TimeInterval(now)))
        let page = ListPage(drawers, ListOrder.fresh(drawers))
        let rows = page.rows.filter(\.kind.isWork).map(page.look).map { "\($0.deep) \($0.name) \($0.age ?? -1)" }
        #expect(rows == ["1 Fix the list 60", "2 Second opinion 600", "1 Look at the log 1200"])
        #expect(page.drawers[0].entries[0].helpers.map(\.agent.state) == [.quiet, .quiet])
    }

    /// While its computer does not answer a project stays where it stood: by
    /// what is there and by its shells, of which nothing else is kept. One that
    /// was kept before stands by its rows.
    @Test func aProjectThatIsKeptStandsByWhatWasThere() throws {
        let now = UInt64(Date.now.timeIntervalSince1970)
        /// A project they wrote in so many seconds ago, in what was closed
        /// there since; in the one conversation it has; and in a shell.
        func project(_ name: String, closed: UInt64, row: UInt64, shell: UInt64? = nil) -> ListDrawer {
            var drawer = ListDrawer(
                id: name, host: UUID(), kind: .project, root: "/code/" + name, name: name,
                time: Wrote(at: now - closed))
            var entry = ListEntry(
                row: Projects.Row(workspace: nil, folder: drawer.root, terminals: [1]), place: .own,
                root: drawer.root, project: name, name: name, letters: "", hue: 0, state: .quiet)
            entry.agents = [
                ListAgent(id: 1, mark: "codex", name: "Fix it", line: "", time: Wrote(at: now - row), state: .quiet)
            ]
            entry.shells = shell.map { now - $0 } ?? 0
            drawer.entries = [entry]
            ListComputer(rows: [], facts: [:], layout: Sidebar()).settle(&drawer)
            return drawer
        }
        /// The projects as they stand, each with how long ago its heading says.
        func stands(_ kept: Data) throws -> [String] {
            let list = try JSONDecoder().decode(KeptList.self, from: kept)
            let drawers = list.drawers(on: UUID(), called: "Studio", at: Date(timeIntervalSince1970: TimeInterval(now)))
            let page = ListPage(drawers, ListOrder.fresh(drawers))
            return page.rows.filter { $0.kind == .project }.map { row in
                page.drawers[row.drawer].name + (page.heading(row).age.map { " \($0)" } ?? "")
            }
        }
        let kept = try JSONEncoder().encode(
            KeptList([
                project("orbit", closed: 60, row: 1200), project("notes", closed: 600, row: 7200, shell: 600),
                project("atlas", closed: 900, row: 900),
            ]))
        #expect(try stands(kept) == ["notes 600", "atlas", "orbit"])
        var before = try #require(JSONSerialization.jsonObject(with: kept) as? [String: Any])
        let drawers = try #require(before["drawers"] as? [[String: Any]])
        before["drawers"] = drawers.map { $0.filter { $0.key != "stands" } }
        #expect(try stands(JSONSerialization.data(withJSONObject: before)) == ["atlas", "orbit", "notes"])
    }

    /// A second computer that is reached over SSH alone has one drawer, by when
    /// it was in front last; alone it has no heading, for the title is its name.
    @Test func aComputerReachedOverSSHIsADrawerOfItsOwn() throws {
        defer { fleet.shutdown() }
        let box = fleet.add(Profile(name: "Box", endpoint: .init(host: "box.invalid", user: "dev"), mode: .tmux))
        defer { fleet.list.forget(box.id) }
        box.state = .online
        let id = box.shells.add(.init(program: .tmux, session: "notes"))
        box.syncShells()
        let alone = fleet.drawers(of: fleet.listed)
        #expect(ListPage(alone, ListOrder.fresh(alone), untitled: true).rows.map(\.kind) == [.sessions])

        _ = try computer("Studio", "orbit", 1, 600)
        #expect(stands().first == "orbit@Studio")
        fleet.list.look(at: ListDrawer.key(box.id, ""))
        let drawers = fleet.drawers(of: fleet.listed)
        let page = ListPage(drawers, ListOrder.fresh(drawers))
        #expect(page.drawers.map(\.name) == ["Box", "orbit"])
        #expect(page.drawers[0].computer == nil && page.drawers[1].computer == "Studio")
        #expect(page.rows.map(\.kind).prefix(2) == [.project, .sessions])
        guard case .tab(id) = page.lead(.name, page.rows[0]) else {
            Issue.record("It leads to \(page.lead(.name, page.rows[0]))")
            return
        }
    }

    /// A project on its way says how much of it is there for as long as its row
    /// is in sight: in its heading, or where it has a chat, in the row of that.
    @Test func aProjectOnItsWaySaysHowMuchOfItIsThere() async throws {
        var (coming, percent) = (
            #"{"id":"c1","folder":"/code/gum","title":"gum","state":"cloning"}"#, #","percent":43"#
        )
        let computer = try await ScriptedComputer([
            "list": { _ in
                #"""
                {"version":1,"agents":[],"begin":1,"coming":[\#(coming)],"workspaces":[{"id":"w","root":"/shop","project":"shop",
                "name":"shop","folder":"/shop","branch":"main","terminals":[1],"git":true}]}
                """#
            },
            "coming": { _ in #"{"version":1,"state":"cloning"\#(percent)}"# },
        ])
        defer { computer.stop() }
        let host = computer.host
        /// What its rows say, and which of them asks its computer.
        func stands() -> [String] {
            let drawers = host.listing.drawers(on: host.id, called: "Studio").filter { $0.coming != nil }
            let page = ListPage(drawers, ListOrder.fresh(drawers))
            return page.rows.map { row in
                let told = page.heading(row)
                let says = row.kind == .project ? told.arrived.map(ComingProject.percent) ?? "" : page.look(row).line
                return says + (page.arriving(row) == nil ? "" : " asks")
            }
        }
        #expect(stands() == [" asks"])
        let project = try #require(host.projects.coming.first)
        let watching = Task { await host.projects.watch(project, on: host) }
        defer { watching.cancel() }
        try await computer.until { host.projects.arrived == ["c1": 43] }
        #expect(stands() == [ComingProject.percent(43) + " asks"])
        // Nothing comes from its server: it does not say how much.
        percent = #","waits":"github.com""#
        try await computer.until { host.projects.arrived.isEmpty }
        // Its chat says it, once it has one.
        percent = #","percent":44"#
        try await computer.until { host.projects.arrived == ["c1": 44] }
        var facts = Facts(id: 7)
        (facts.program, facts.app, facts.status, facts.title) = ("moonship", "claude-code", "working", "Look into it")
        host.facts[7] = facts
        host.terminals[7] = Terminal(id: 7, host: host)
        host.layout.rows.append(.terminal(7))
        coming = #"{"id":"c1","folder":"/code/gum","title":"gum","state":"cloning","terminal":7,"words":true}"#
        host.projects.refresh(on: host)
        try await computer.until { host.projects.coming.first?.terminal == 7 }
        #expect(stands() == ["", String(localized: "Cloning…") + " " + ComingProject.percent(44) + " asks"])
        // It is there, and nothing of it is kept.
        coming = ""
        host.projects.refresh(on: host)
        try await computer.until { host.projects.coming.isEmpty }
        #expect(host.projects.arrived.isEmpty && stands().isEmpty)
        #expect(computer.asked("coming").allSatisfy { $0 == ["coming", "c1"] })
    }

    /// That a person stopped a project on its way is no failure: its row says it
    /// quietly, and it is not among what needs somebody. And its chat works for
    /// as long as the clone does, also before that says so itself.
    @Test func aProjectStoppedOnItsWaySaysSoAndDidNotFail() throws {
        defer { fleet.shutdown() }
        let host = fleet.add(Profile(name: "Studio", endpoint: .init(host: "studio.invalid", user: "dev")))
        host.state = .online
        func tell(_ state: String) throws {
            host.projects.take(
                try ProjectCatalog(
                    reading: Data(
                        #"""
                        {"version":1,"agents":[],"begin":1,"workspaces":[],
                        "coming":[{"id":"c1","folder":"/code/gum","title":"gum","state":\#(state)}]}
                        """#.utf8)), on: host)
        }
        func rows(_ filter: ListShows = .all) -> [String] {
            let drawers = host.listing.drawers(on: host.id, called: "Studio")
            let page = ListPage(drawers, ListOrder.fresh(drawers), filter: filter)
            return page.rows.map { row in
                guard row.kind == .project else { return "- \(page.look(row).state) \(page.look(row).line)" }
                return "\(page.heading(row).state) \(page.heading(row).line)"
            }
        }
        let why = "github.com did not answer."
        try tell(#""failed","why":"\#(why)""#)
        #expect(rows() == ["failed " + ChatWords.sentences(why)])
        #expect(rows(.needsYou).count == 1)
        try tell(#""failed","stopped":true"#)
        #expect(rows() == ["quiet " + String(localized: "Stopped")])
        #expect(rows(.needsYou).isEmpty)

        var facts = Facts(id: 7)
        (facts.program, facts.app, facts.title) = ("moonship", "claude-code", "Look into it")
        host.facts[7] = facts
        host.terminals[7] = Terminal(id: 7, host: host)
        host.layout.rows = [.terminal(7)]
        try tell(#""cloning","terminal":7"#)
        #expect(rows() == ["quiet ", "- working " + String(localized: "Cloning…")])
        // Once the files are there it says for itself how it goes.
        try tell(#""trust","terminal":7"#)
        #expect(rows() == ["quiet ", "- quiet "])
    }

    /// The row of what is in front beside the list, whatever that is.
    @Test func theRowOfWhatIsInFrontIsLit() throws {
        defer { fleet.shutdown() }
        let studio = try computer("Studio", "orbit", 1, 600)
        let other = try computer("workbench", "notes", 2, 60)
        let drawers = fleet.drawers(of: fleet.listed)
        var order = ListOrder()
        var page = ListPage(drawers, order.take(0, drawers.map { $0.told { time, _ in time } }))
        func lit(_ focus: ListFocus) -> String? {
            page.lit(focus).flatMap { id in
                page.rows.first { $0.id == id }.map { row in
                    row.kind == .project ? page.drawers[row.drawer].name : page.look(row).name
                }
            }
        }
        #expect(lit(.tab(studio.id, 1)) == "Agent 1" && lit(.tab(other.id, 2)) == "Agent 2")
        #expect(lit(.tab(other.id, 1)) == nil)
        #expect(lit(.page(other.id, root: "/code/notes", work: nil)) == "notes")
        // In a drawer that is shut its heading stands for it.
        order.shut(ListDrawer.key(other.id, "/code/notes"))
        page = ListPage(drawers, order.take(0, drawers.map { $0.told { time, _ in time } }))
        #expect(lit(.tab(other.id, 2)) == "notes")
    }
}

extension ListOrder {
    /// How drawers stand at the start of a window that nobody has touched.
    static func fresh(_ drawers: [ListDrawer], at now: UInt64 = UInt64(Date.now.timeIntervalSince1970)) -> [Shown] {
        var order = ListOrder()
        return order.take(now, drawers.map { drawer in drawer.told { time, _ in time } })
    }
}
