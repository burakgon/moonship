import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

private final class ListCasesMarker {}

/// The list shows what `docs/cases/list.txt` says, the one table the window,
/// the iPhone and Android are tested by (ADR-0024).
@MainActor @Suite struct TheListsCases {
    /// The clock of every computer, and of the phone, while a case is told.
    private static let clock: UInt64 = 1_800_000_000
    /// What an agent calls itself, by its program.
    nonisolated private static func itself(_ program: String) -> String {
        ["claude": "claude-code", "agy": "antigravity"][program] ?? program
    }

    /// A computer as a case describes it, made of what the computer sends:
    /// its projects' JSON, its Sidebar and the facts of its Terminals.
    private struct Told {
        let name: String
        /// here, there, lost or off.
        let how: String
        var workspaces = [[String: Any]]()
        var temps = [[String: Any]]()
        var coming = [[String: Any]]()
        var facts = [TerminalID: Facts]()
        var layout = Sidebar()
        var list = ListState()
        /// What a case says of when the person wrote: of a row, or of a project
        /// by its folder.
        var wrote = [MarkedRow: Wrote]()
        var projects = [String: Wrote]()
        /// The number of a workspace's pull request.
        var pulls = [String: String]()

        init(_ name: String = "Studio", _ how: String = "here") { (self.name, self.how) = (name, how) }

        func catalog() throws -> ProjectCatalog {
            let programs = ["claude", "codex", "agy", "pi"]
            return try ProjectCatalog(
                reading: JSONSerialization.data(withJSONObject: [
                    "version": 1, "workspaces": workspaces, "temps": temps, "coming": coming, "agents": programs,
                    "profiles": programs.map { ["id": $0, "agent": $0, "title": AgentName.title($0)] },
                    "lastStart": ["profile": "claude", "always": "claude"],
                ]))
        }

        /// When a person wrote in each row: a piece of work, a folder or a
        /// project was written in when the last of its own was, where the case
        /// does not say it. None of it, where that says nothing at all.
        func times() -> WroteTimes? {
            guard !wrote.isEmpty || !projects.isEmpty else { return nil }
            var (rows, roots) = (wrote, projects)
            func last(_ all: [Wrote]) -> Wrote? {
                all.isEmpty
                    ? nil : Wrote(wrote: all.map(\.wrote).max() ?? 0, looked: all.map(\.looked).max() ?? 0)
            }
            var by = [String: [Wrote]]()
            for (rowed, loose) in workspaces.map({ ($0, false) }) + temps.map({ ($0, true) }) {
                guard let id = rowed["id"] as? String, let its = rowed["terminals"] as? [TerminalID] else { continue }
                let row = MarkedRow.workspace(id)
                if rows[row] == nil { rows[row] = last(its.compactMap { wrote[.terminal($0)] }) }
                by[loose ? "" : rowed["root"] as? String ?? "", default: []] += [rows[row]].compactMap { $0 }
            }
            for (root, all) in by where roots[root] == nil { roots[root] = last(all) }
            return WroteTimes(rows: rows, projects: roots)
        }
    }

    /// The computers of a case on this phone, its list of them, and what the
    /// case says of both.
    @MainActor private final class Case {
        var told = [Told]()
        var shut = [String]()
        var said = [String]()
        /// What is pressed there, and what that opens.
        var presses = [(what: String, which: String, opens: String)]()
        private let fleet = Fleet(windows: ProfileWindows())
        private let store: UserDefaults
        private let suite = "list-cases-" + UUID().uuidString
        private(set) lazy var keeper = ListKeeper(store: store) { Date(timeIntervalSince1970: TimeInterval(clock)) }
        /// What each computer of the case is here.
        private var hosts = [(told: Told, host: Computer)]()

        init() { store = UserDefaults(suiteName: suite)! }

        func end() {
            fleet.shutdown()
            store.removePersistentDomain(forName: suite)
        }

        /// The drawers as the list has them, by the app's own ways.
        func drawers() throws -> [ListDrawer] {
            if hosts.isEmpty {
                for one in told {
                    let host = fleet.add(
                        Profile(name: one.name, endpoint: .init(host: "\(one.name).invalid", user: "guest")))
                    host.state = .online
                    (host.layout, host.facts) = (one.layout, one.facts)
                    host.projects.take(try one.catalog(), on: host)
                    // The phone opens on the tab that is in front there.
                    host.selected = one.how == "here" ? one.layout.focus : nil
                    hosts.append((one, host))
                }
            }
            let shown = hosts.filter { $0.told.how != "off" }
            let drawers = shown.flatMap { one, host in
                var listing = host.listing
                (listing.now, listing.ahead, listing.lost) = (clock, 0, one.how == "lost")
                return listing.drawers(on: host.id, called: one.name)
            }
            return shown.count > 1 ? drawers.naming() : drawers
        }

        /// The page after what the case says that hands did.
        func page(search: String = "") throws -> ListPage {
            let drawers = try drawers()
            _ = keeper.take(drawers)
            for name in shut { keeper.shut(try #require(drawers.first { $0.name == name }).id) }
            return ListPage(drawers, keeper.take(drawers), search: CommandSearch(search))
        }

        func told(_ drawer: ListDrawer) -> Told? { hosts.first { $0.host.id == drawer.host }?.told }
        func host(_ drawer: ListDrawer) -> Computer? { hosts.first { $0.host.id == drawer.host }?.host }
    }

    private static func cases() throws -> [(String, [Substring])] {
        let url = try #require(Bundle(for: ListCasesMarker.self).url(forResource: "list", withExtension: "txt"))
        let lines = try String(contentsOf: url, encoding: .utf8).split(separator: "\n")
            .filter { !$0.isEmpty && !$0.hasPrefix("#") }
        var cases = [(String, [Substring])]()
        for line in lines {
            if line.hasPrefix("case\t") {
                cases.append((String(line.dropFirst(5)), []))
            } else {
                cases[cases.count - 1].1.append(line)
            }
        }
        return cases
    }

    private static func make(_ lines: [Substring]) -> Case {
        let made = Case()
        for line in lines {
            let fields = line.split(separator: "\t", omittingEmptySubsequences: false).map {
                $0 == "-" ? "" : String($0)
            }
            if fields[0] == "computer" {
                made.told.append(Told(fields[1], fields[2]))
                continue
            }
            if made.told.isEmpty { made.told.append(Told()) }
            read(fields, line, into: &made.told[made.told.count - 1], of: made)
        }
        for at in made.told.indices {
            // A Helper stands under the one that opened it, not among the tabs.
            let helpers = made.told[at].layout.parents.keys
            made.told[at].layout.rows.removeAll { row in helpers.contains { row.ids == [$0] } }
            made.told[at].layout.clock = clock
            made.told[at].list.wrote = made.told[at].times()
            made.told[at].layout.list = made.told[at].list
        }
        return made
    }

    private static func read(_ fields: [String], _ line: Substring, into one: inout Told, of made: Case) {
        let id = TerminalID(fields.count > 1 ? fields[1] : "") ?? 0
        func ago(_ field: String) -> UInt64 { UInt64(field).map { clock - $0 } ?? 0 }
        func open(_ terminals: String, in folder: String) -> [TerminalID] {
            let terminals = terminals.split(separator: ",").compactMap { TerminalID($0) }
            for terminal in terminals {
                one.layout.rows.append(.terminal(terminal))
                var facts = one.facts[terminal] ?? Facts(id: terminal)
                facts.folder = folder
                one.facts[terminal] = facts
            }
            return terminals
        }
        switch fields[0] {
        case "workspace":
            let (key, project, name, branch) = (fields[1], fields[2], fields[3], fields[4])
            let root = "/code/" + project
            let folder = name == project ? root : "/ws/" + key
            one.workspaces.append([
                "id": key, "root": root, "project": project, "name": name, "folder": folder, "branch": branch,
                "terminals": open(fields[5], in: folder), "git": !branch.isEmpty, "deletable": name != project,
            ])
        case "beside", "named":
            guard let at = one.workspaces.firstIndex(where: { $0["id"] as? String == fields[1] }) else {
                Issue.record("Of no workspace: \(line)")
                return
            }
            guard fields[0] == "beside" else {
                one.workspaces[at]["named"] = true
                return
            }
            let root = one.workspaces[at]["root"] as? String
            for other in one.workspaces.indices where one.workspaces[other]["folder"] as? String == root {
                one.workspaces[other]["shared"] = true
            }
            (one.workspaces[at]["folder"], one.workspaces[at]["shared"]) = (root, true)
        case "temp":
            one.temps.append([
                "id": fields[1], "root": fields[2], "project": fields[3], "name": fields[3], "folder": fields[2],
                "branch": "", "terminals": open(fields[4], in: fields[2]), "git": false, "deletable": false,
                "temp": true, "saved": true,
            ])
        case "coming":
            var coming: [String: Any] = [
                "id": fields[1], "key": "k" + fields[1], "folder": "/code/" + fields[2], "title": fields[2],
                "state": fields[3], "why": fields[5],
            ]
            if let terminal = open(fields[4], in: "/code/" + fields[2]).first { coming["terminal"] = terminal }
            one.coming.append(coming)
        case "pull": one.pulls[fields[1]] = fields[2]
        case "terminal":
            var facts = one.facts[id] ?? Facts(id: id)
            (facts.program, facts.app, facts.status) = (fields[2], fields[3], fields[4])
            (facts.message, facts.title, facts.name) = (fields[5], fields[6], fields[7])
            one.facts[id] = facts
        case "chat": one.facts[id]?.conversation = true
        case "sleep":
            let sleeps: [String: Sleep] = ["asleep": .asleep, "waking": .waking, "not-woken": .notWoken]
            if sleeps[fields[2]] == nil { Issue.record("Unknown sleep: \(line)") }
            one.facts[id]?.sleep = sleeps[fields[2]] ?? .untold
            one.facts[id]?.sleepSays = fields[3]
        case "bell": one.facts[id]?.inferred = true
        case "ended": one.facts[id]?.exitStatus = 0
        case "helper":
            let opener = TerminalID(fields[2]) ?? 0
            one.layout.parents[id] = opener
            // It is among the Terminals of its workspace, as a computer tells it.
            for at in one.workspaces.indices {
                let its = one.workspaces[at]["terminals"] as? [TerminalID] ?? []
                if its.contains(opener) { one.workspaces[at]["terminals"] = its + [id] }
            }
        case "unseen": one.layout.unseen.insert(id)
        case "since":
            if let at = one.coming.firstIndex(where: { $0["id"] as? String == fields[1] }) {
                one.coming[at]["since"] = Double(ago(fields[2]))
            } else {
                one.layout.since[id] = ago(fields[2])
            }
        case "wrote":
            let time = Wrote(wrote: ago(fields[2]), looked: ago(fields[3]))
            if id > 0 {
                one.wrote[.terminal(id)] = time
            } else if (one.workspaces + one.temps).contains(where: { $0["id"] as? String == fields[1] }) {
                one.wrote[.workspace(fields[1])] = time
            } else {
                one.projects["/code/" + fields[1]] = time
            }
        case "touched": one.list.touched[id > 0 ? .terminal(id) : .workspace(fields[1])] = ago(fields[2])
        case "shut": made.shut.append(fields[1])
        case "front": one.layout.focus = id
        case "row": made.said.append(fields.dropFirst().map { $0.isEmpty ? "-" : $0 }.joined(separator: "\t"))
        case "press":
            made.presses.append(
                (fields[1], fields[2], [fields[3], fields[4]].filter { !$0.isEmpty }.joined(separator: " ")))
        default: Issue.record("Unknown line: \(line)")
        }
    }

    /// As the window's `State::word` says it.
    private static func word(_ state: WorkspaceState) -> String {
        switch state {
        case .asleep: "asleep"
        case .quiet: "quiet"
        case .waking: "waking"
        case .plan: "plan"
        case .done: "done"
        case .working: "working"
        case .planNeedsYou: "plan-needs-you"
        case .waiting: "waiting"
        case .failed: "failed"
        }
    }

    /// What stands at the head of a row, as the cases tell it: an agent by its
    /// own word, and which branch it says it works on.
    private static func mark(_ look: RowLook) -> String {
        let head =
            switch look.head {
            case .agent(let program, _): itself(program ?? "moonship")
            case .branch: "branch"
            case .shell: "shell"
            }
        return head + (look.on.map { "+" + $0 } ?? "")
    }

    /// A row as the cases tell it. The words the app translates are said in
    /// the phone's language.
    private static func told(_ row: ListRow, _ page: ListPage, _ of: Case) -> String {
        let drawer = page.drawers[row.drawer]
        let one = of.told(drawer)
        let age = { (ago: Int?) in
            ago.map { ListAge.words($0, bundle: Bundle(for: ListCasesMarker.self)) } ?? ""
        }
        let pull = page.pulls(row).flatMap { one?.pulls[$0.id.word] } ?? ""
        // "here" is the name that the one here goes by.
        let computer = drawer.computer.map { one?.how == "here" ? "here" : $0 } ?? ""
        let words: [String]
        switch row.kind {
        case .project:
            let heading = page.heading(row)
            let goes = drawer.lost ? "lost" : heading.state.rests ? "" : word(heading.state)
            if drawer.coming != nil {
                words = ["\(row.deep)", "coming", drawer.name, goes, age(heading.age), heading.line, computer]
            } else {
                let door =
                    switch row.door {
                    case .open: "open"
                    case .shut: "shut"
                    case .none: ""
                    }
                words = [
                    "\(row.deep)", "project", drawer.name, goes, age(heading.age), door,
                    heading.count > 0 ? "\(heading.count)" : "", drawer.branch ?? "", pull, computer,
                ]
            }
        case .older(let count): words = ["\(row.deep)", "older", "\(count) more"]
        case .away, .sessions: words = ["\(row.kind)"]
        case .task, .agent, .helper, .folder:
            let look = page.look(row)
            let kind =
                switch row.kind {
                case .task: "task"
                case .agent: "agent"
                case .helper: "helper"
                default: "folder"
                }
            words = [
                "\(look.deep)", kind, look.name, drawer.lost ? "lost" : word(look.state), age(look.age), look.line,
                mark(look), pull,
            ]
        }
        return words.map { $0.isEmpty ? "-" : $0 }.joined(separator: "\t")
    }

    /// What a press leads to, as the cases tell it.
    private static func opens(_ what: String, _ which: String, _ page: ListPage, _ of: Case) -> String {
        /// By its project, with its computer where that is not the one here.
        func named(_ drawer: ListDrawer) -> String {
            let one = of.told(drawer)
            return drawer.name + (one?.how == "here" ? "" : "@" + (one?.name ?? ""))
        }
        let row = page.rows.first { row in
            let drawer = page.drawers[row.drawer]
            guard row.kind.isWork else {
                let older = if case .older = row.kind { true } else { false }
                return named(drawer) == which && older == (what == "older") && (older || row.kind == .project)
            }
            let entry = drawer.entries[row.entry]
            return switch row.kind {
            case .task: what == "task" && entry.row.workspace?.id.word == which
            case .folder: what == "folder" && entry.row.workspace?.id.word == which
            case .agent(let n): what == "agent" && "\(entry.agents[n].id)" == which
            case .helper(let n): what == "helper" && "\(entry.helpers[n].id)" == which
            default: false
            }
        }
        guard let row else { return "no row" }
        let press: ListPress = ["arrow": .arrow, "+": .add, "sign": .sign][what] ?? .name
        let drawer = page.drawers[row.drawer]
        switch page.lead(press, row) {
        case .tab(let id): return (drawer.lost ? "later " : "tab ") + "\(id)"
        case .page: return "page " + named(drawer)
        case .folder(let item): return "folder " + item.id.word
        case .coming(let coming): return (coming.state == .failed ? "back " : "page ") + named(drawer)
        case .start: return "start"
        case .open: return "open " + named(drawer)
        case .shut: return "shut " + named(drawer)
        case .more: return "more " + named(drawer)
        case .none: return "none"
        }
    }

    /// What the app says in words of its own: in the phone's language.
    private static func local(_ said: String) -> String {
        let translated: Set<String> = [
            "Ended", "Chat", "Wants your attention", "Needs your answer", "Needs your approval", "Asleep", "Waking…",
            "No Project", "Cloning…",
        ]
        var fields = said.split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
        // Why a project did not come is a sentence of the engine's.
        if fields[1] == "coming" { fields[5] = ChatWords.sentences(fields[5]) }
        return fields.map { field in
            if translated.contains(field) { return String(localized: String.LocalizationValue(field)) }
            // Its own words stay behind the app's; why it did not wake is the computer's.
            if let words = field.wholeMatch(of: /Asleep · (.+)/)?.1 {
                return String(localized: "Asleep · \(String(words))")
            }
            if let why = field.wholeMatch(of: /It did not wake: (.+)/)?.1 {
                return String(localized: "It did not wake: \(ChatWords.local(String(why)))")
            }
            return field
        }.joined(separator: "\t")
    }

    /// What is typed finds an agent by its name, by what it says and by its
    /// maker's name, under its project's heading; a branch stands over those of
    /// its conversations that are found; a project, a piece of work or a
    /// computer found shows all of it; and nothing is shut meanwhile.
    @Test func theSearchFindsAgentsUnderTheirProjects() throws {
        func found(_ query: String, _ more: String...) throws -> [String] {
            let made = Self.make(
                ([
                    "workspace w1 orbit orbit main 1,2", "workspace w2 orbit Skip_idle_frames skip 3,4",
                    "workspace w3 atlas atlas main 5",
                    "terminal 1 claude claude-code working Running_cargo_test Fix_the_list -",
                    "terminal 2 codex codex done Two_findings Review_of_render.rs -",
                    "terminal 3 claude claude-code working Measuring_frame_times Skip_the_frames -",
                    "terminal 4 codex codex idle Reviewing Second_opinion -",
                    "terminal 5 agy agy done All_tests_pass Limits_for_four_routes -",
                    "wrote 1 120 120", "wrote 2 60 60", "wrote 3 300 300", "wrote 4 240 240", "wrote 5 600 600",
                    "shut orbit",
                ] + more).map {
                    Substring($0.replacingOccurrences(of: " ", with: "\t").replacingOccurrences(of: "_", with: " "))
                })
            defer { made.end() }
            let page = try made.page(search: query)
            return page.rows.map { row in
                switch row.kind {
                case .project: "project " + page.drawers[row.drawer].name
                case .task: "task " + page.look(row).name
                case .agent: "agent " + page.look(row).name
                default: "\(row.kind)"
                }
            }
        }
        #expect(try found("render") == ["project orbit", "agent Review of render.rs"])
        #expect(try found("measuring") == ["project orbit", "task skip", "agent Skip the frames"])
        #expect(
            try found("codex") == ["project orbit", "agent Review of render.rs", "task skip", "agent Second opinion"])
        #expect(try found("antigravity") == ["project atlas", "agent Limits for four routes"])
        #expect(
            try found("skip idle") == ["project orbit", "task skip", "agent Skip the frames", "agent Second opinion"])
        #expect(try found("atlas") == ["project atlas", "agent Limits for four routes"])
        #expect(try found("nothing like it").isEmpty)
        // All of a computer, by its name, in the order it stands in.
        #expect(
            try found("studio")
                == [
                    "project orbit", "agent Review of render.rs", "agent Fix the list", "task skip",
                    "agent Skip the frames", "agent Second opinion", "project atlas", "agent Limits for four routes",
                ])
        // One that sleeps by that word in both languages, also while nobody
        // has read its answer, and by what it said last.
        for query in ["asleep", "Sleeping", "uyku", "uyuyor", "tests pass"] {
            #expect(
                try found(query, "sleep 5 asleep All_tests_pass") == ["project atlas", "agent Limits for four routes"],
                "\(query)")
        }
        // Not typing, the project that was shut shows its heading alone.
        #expect(try found("") == ["project orbit", "project atlas", "agent Limits for four routes"])
    }

    /// The clock of a computer is taken as each Sidebar comes, and a computer
    /// before 0.24 has none. The order of the list and its ages go by it: a time
    /// that is told twice is the same time, whatever the clocks do meanwhile.
    @Test func aTimeToldTwiceIsTheSameTimeWhateverTheClocksDo() {
        /// By the phone's clock a time that its computer told, for each time that
        /// its clock said so much and the phone's so much.
        func here(_ ahead: inout ClockAhead, _ wrote: Double, _ told: [(clock: UInt64, now: Double)]) -> [Double?] {
            told.map { ahead.take($0.clock, at: Date(timeIntervalSince1970: $0.now)).map { wrote - $0 } }
        }
        var none = ClockAhead()
        #expect(here(&none, 4900, [(0, 5000), (5030, 5000), (0, 5010)]) == [nil, 4870, nil])
        // One clock: what is told takes a moment to come, now more and now less.
        var one = ClockAhead()
        #expect(
            here(&one, 4900, [(5000, 5000), (5010, 5011), (5020, 5020), (5030, 5032)])
                == Array(repeating: 4900, count: 4))
        // An hour before the phone's, until it is set meanwhile; and one behind.
        var ahead = ClockAhead()
        #expect(here(&ahead, 8500, [(8600, 5000), (8610, 5011), (8620, 5020)]) == [4900, 4900, 4900])
        #expect(here(&ahead, 4940, [(5040, 5040)]) == [4940])
        var behind = ClockAhead()
        #expect(here(&behind, 1300, [(1400, 5000), (1410, 5010)]) == [4900, 4900])
        // The phone slept for hours over what was told, and hears it as it wakes:
        // nobody wrote there just now. Nor does it wake for a moment over the
        // next one, hours later.
        var slept = ClockAhead()
        let waited: [(UInt64, Double)] = [
            (5000, 5000), (5100, 19_580), (5130, 19_600), (9000, 30_000), (30_010, 30_011),
        ]
        #expect(here(&slept, 4900, waited) == Array(repeating: 4900, count: 5))
        // The phone's clock is set an hour on: the next that says so is believed
        // once some time went by, or the first on a new link at once.
        #expect(
            here(&slept, 30_000, [(30_100, 33_700), (30_130, 33_730), (30_200, 33_800)]) == [30_000, 30_000, 33_600])
        slept.begin()
        #expect(here(&slept, 30_000, [(30_300, 30_300)]) == [30_000])
        slept.begin()
        #expect(here(&slept, 30_000, [(30_400, 37_600)]) == [37_200])
    }

    @Test func theListShowsWhatTheCasesSay() throws {
        let cases = try Self.cases()
        #expect(cases.count >= 27)
        var pressed = 0
        for (name, lines) in cases {
            let made = Self.make(lines)
            defer { made.end() }
            let page = try made.page()
            #expect(page.rows.map { Self.told($0, page, made) } == made.said.map(Self.local), "\(name)")
            pressed += made.presses.count
            for press in made.presses {
                let here = { (words: String) in
                    words.replacingOccurrences(of: "No Project", with: String(localized: "No Project"))
                }
                #expect(
                    Self.opens(press.what, here(press.which), page, made) == here(press.opens),
                    "\(name): \(press.what) \(press.which)")
            }
        }
        #expect(pressed >= 61)
    }
}
