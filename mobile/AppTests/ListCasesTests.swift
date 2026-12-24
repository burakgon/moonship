import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

private final class ListCasesMarker {}

/// The list shows what `docs/cases/list.txt` says, the one table the window,
/// the iPhone and Android are tested by (ADR-0024).
@MainActor @Suite struct TheListsCases {
    /// The computer's clock while a case is told.
    private static let clock: UInt64 = 1_800_000_000

    /// A computer as a case describes it, made of what the computer sends:
    /// its projects' JSON, its Sidebar and the facts of its Terminals.
    @MainActor private struct Case {
        var workspaces = [[String: Any]]()
        var facts = [TerminalID: Facts]()
        var layout = Sidebar()
        var folded = Set<String>()
        var said = [String]()
        /// What is pressed there, and what that opens.
        var presses = [(what: String, which: String, opens: String)]()

        func catalog() throws -> ProjectCatalog {
            try ProjectCatalog(
                reading: JSONSerialization.data(withJSONObject: ["version": 1, "workspaces": workspaces, "agents": []]))
        }

        func page(search: String = "") throws -> ListPage {
            let catalog = try catalog()
            let positions = Dictionary(uniqueKeysWithValues: layout.ordered.enumerated().map { ($1, $0) })
            let computer = ListComputer(
                rows: catalog.workspaces.map { Projects.row($0, positions: positions) }, facts: facts, layout: layout,
                selected: layout.focus)
            return ListPage(
                computer.entries(now: TheListsCases.clock), folded: folded, search: CommandSearch(search),
                computer: "Studio")
        }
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
        var made = Case()
        for line in lines {
            let fields = line.split(separator: "\t", omittingEmptySubsequences: false).map {
                $0 == "-" ? "" : String($0)
            }
            let id = TerminalID(fields.count > 1 ? fields[1] : "") ?? 0
            switch fields[0] {
            case "workspace":
                let (key, project, name, branch) = (fields[1], fields[2], fields[3], fields[4])
                let root = "/code/" + project
                let folder = name == project ? root : "/ws/" + key
                let terminals = fields[5].split(separator: ",").compactMap { TerminalID($0) }
                for terminal in terminals {
                    made.layout.rows.append(.terminal(terminal))
                    var facts = made.facts[terminal] ?? Facts(id: terminal)
                    facts.folder = folder
                    made.facts[terminal] = facts
                }
                made.workspaces.append([
                    "id": key, "root": root, "project": project, "name": name, "folder": folder, "branch": branch,
                    "terminals": terminals, "git": !branch.isEmpty, "deletable": name != project,
                ])
            case "terminal":
                var facts = made.facts[id] ?? Facts(id: id)
                (facts.program, facts.app, facts.status) = (fields[2], fields[3], fields[4])
                (facts.message, facts.title, facts.name) = (fields[5], fields[6], fields[7])
                made.facts[id] = facts
            case "chat": made.facts[id]?.conversation = true
            case "sleep":
                let sleeps: [String: Sleep] = ["asleep": .asleep, "waking": .waking, "not-woken": .notWoken]
                if sleeps[fields[2]] == nil { Issue.record("Unknown sleep: \(line)") }
                made.facts[id]?.sleep = sleeps[fields[2]] ?? .untold
                made.facts[id]?.sleepSays = fields[3]
            case "bell": made.facts[id]?.inferred = true
            case "ended": made.facts[id]?.exitStatus = 0
            case "helper": made.layout.parents[id] = TerminalID(fields[2])
            case "unseen": made.layout.unseen.insert(id)
            case "since": made.layout.since[id] = clock - UInt64(fields[2])!
            case "folded": made.folded.insert("/code/" + fields[1])
            case "front": made.layout.focus = id
            case "row": made.said.append(fields.dropFirst().map { $0.isEmpty ? "-" : $0 }.joined(separator: "\t"))
            case "press": made.presses.append((fields[1], fields[2], fields[4].isEmpty ? fields[3] : fields[3] + " " + fields[4]))
            default: Issue.record("Unknown line: \(line)")
            }
        }
        // A Helper stands under the one that opened it, not among the tabs.
        made.layout.rows.removeAll { row in made.layout.parents.keys.contains { row.ids == [$0] } }
        made.layout.clock = clock
        return made
    }

    /// A row as the cases tell it: how deep, kind, name, state, age, line.
    /// The words the app translates are said in the phone's language.
    private static func told(_ row: ListRow, _ page: ListPage, folded: Set<String>) -> String {
        let entry = page.entries[row.entry]
        let age = { (ago: Int?) in ago.map { ConversationAge.words(seconds: $0, bundle: Bundle(for: ListCasesMarker.self)) } ?? "" }
        // As the window's `State::word` says it.
        let word = { (state: WorkspaceState) in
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
        let words: [String]
        switch row.kind {
        // No case has a group: `ArrangedListTests` has theirs.
        case .group: return ["0", "group", entry.group?.name ?? "-"].joined(separator: "\t")
        case .project:
            let folded = folded.contains(entry.root)
            let sum = page.sum(row.entry)
            words = [entry.project, folded ? word(sum.state) : "", folded ? "\(sum.agents)" : "", entry.own ? entry.aside : ""]
            return (["0", "project"] + words).map { $0.isEmpty ? "-" : $0 }.joined(separator: "\t")
        case .task where entry.says:
            words = [entry.name, word(entry.state), age(entry.ago), entry.line]
        case .task:
            words = [entry.name, entry.spreads ? "" : word(entry.state), "", ""]
        case .agent(let n):
            let agent = entry.agents[n]
            words = [agent.name, word(agent.state), age(agent.ago), agent.line]
        case .helper(let n):
            let helper = entry.helpers[n]
            words = [helper.name, word(helper.state), "", helper.line]
        case .away(let put, let n):
            return ["\(row.deep)", "away", "\(put)", "\(n)"].joined(separator: "\t")
        }
        let kind = switch row.kind {
        case .task: "task"
        case .agent: "agent"
        default: "helper"
        }
        return (["\(row.deep)", kind] + words).map { $0.isEmpty ? "-" : $0 }.joined(separator: "\t")
    }

    /// What a press opens, as the cases tell it, by the app's own ways in a
    /// window with that computer: a page of new work, a tab, or neither.
    private static func opens(_ what: String, _ which: String, _ made: Case) throws -> String {
        let page = try made.page()
        let first = page.rows.first { $0.kind == .project && page.entries[$0.entry].project == which }?.entry
        let fleet = Fleet(windows: ProfileWindows())
        let host = fleet.add(Profile(name: "Studio", endpoint: .init(host: "private.invalid", user: "me")))
        defer { fleet.shutdown() }
        host.state = .online
        fleet.focused = host.id
        (host.layout, host.facts) = (made.layout, made.facts)
        // The phone opens on the tab that is in front there.
        host.selected = made.layout.focus
        for id in made.layout.ordered { host.terminals[id] = Terminal(id: id, host: host) }
        host.projects.take(try made.catalog(), on: host)
        switch what {
        case "project":
            guard let first, let item = host.projects.group(of: page.entries[first].root)?.primary else { return "none" }
            fleet.openPage(of: item, on: host)
        case "fold": return first.map(page.folds) == true ? "fold " + which : "none"
        case "sign":
            guard let first, made.folded.contains(page.entries[first].root), case .tab(let id, _) = page.sum(first).wants
            else { return "none" }
            fleet.select(host, id)
        case "task":
            let row = page.rows.first { $0.kind == .task && page.entries[$0.entry].row.workspace?.id.word == which }
            guard let row else { return "none" }
            fleet.open(page.entries[row.entry].row, on: host)
        default:
            let there = page.rows.contains { row in
                switch row.kind {
                case .agent(let n): what == "agent" && "\(page.entries[row.entry].agents[n].id)" == which
                case .helper(let n): what == "helper" && "\(page.entries[row.entry].helpers[n].id)" == which
                default: false
                }
            }
            return there ? "tab " + which : "none"
        }
        guard fleet.newWork else { return "tab \(host.selected ?? 0)" }
        guard let source = fleet.startDraft.source else { return "none" }
        return fleet.startDraft.place == .row ? "folder " + source.id.word : "page " + source.project
    }

    /// What the app says in words of its own: in the phone's language.
    private static func local(_ said: String) -> String {
        let translated: Set<String> = [
            "Ended", "Chat", "Wants your attention", "Needs your answer", "Needs your approval", "Asleep", "Waking…",
        ]
        return said.split(separator: "\t", omittingEmptySubsequences: false).map(String.init).map { field in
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
    /// maker's name, under its project's heading; a task's name stands over
    /// the agents found in it; a project or task found shows all of it; and
    /// nothing is folded meanwhile.
    @Test func theSearchFindsAgentsUnderTheirProjects() throws {
        var made = Self.make(
            [
                "workspace w1 orbit orbit main 1,2", "workspace w2 orbit Skip_idle_frames skip 3,4",
                "workspace w3 atlas atlas main 5",
                "terminal 1 claude claude-code working Running_cargo_test Fix_the_list -",
                "terminal 2 codex codex done Two_findings Review_of_render.rs -",
                "terminal 3 claude claude-code working Measuring_frame_times Skip_the_frames -",
                "terminal 4 codex codex idle Reviewing Second_opinion -",
                "terminal 5 agy agy done All_tests_pass Limits_for_four_routes -",
            ].map { Substring($0.replacingOccurrences(of: " ", with: "\t").replacingOccurrences(of: "_", with: " ")) })
        made.folded = ["/code/orbit"]
        func found(_ query: String) throws -> [String] {
            let page = try made.page(search: query)
            return page.rows.map { row in
                let entry = page.entries[row.entry]
                return switch row.kind {
                case .group: "group " + (entry.group?.name ?? "")
                case .project: "project " + entry.project
                case .task: "task " + entry.name
                case .agent(let n): "agent " + entry.agents[n].name
                case .helper(let n): "helper " + entry.helpers[n].name
                case .away(let put, let n): "away \(put) \(n)"
                }
            }
        }
        #expect(try found("render") == ["project orbit", "agent Review of render.rs"])
        #expect(try found("measuring") == ["project orbit", "task Skip idle frames", "agent Skip the frames"])
        #expect(
            try found("codex")
                == ["project orbit", "agent Review of render.rs", "task Skip idle frames", "agent Second opinion"])
        #expect(try found("antigravity") == ["project atlas", "agent Limits for four routes"])
        #expect(try found("skip idle") == ["project orbit", "task Skip idle frames", "agent Skip the frames", "agent Second opinion"])
        #expect(try found("atlas") == ["project atlas", "agent Limits for four routes"])
        #expect(try found("nothing like it").isEmpty)
        // One that sleeps by that word in both languages, also while nobody
        // has read its answer, and by what it said last.
        made.facts[5]?.sleep = .asleep
        made.facts[5]?.sleepSays = "All tests pass"
        for query in ["asleep", "Sleeping", "uyku", "uyuyor", "tests pass"] {
            #expect(try found(query) == ["project atlas", "agent Limits for four routes"], "\(query)")
        }
        // Not typing, the folded project shows its heading alone.
        #expect(try found("") == ["project orbit", "project atlas", "agent Limits for four routes"])
    }

    /// Ages go by the computer's clock: how far it is from the phone's is
    /// taken when a Sidebar comes, and a computer before 0.24 has none.
    @Test func agesGoByTheComputersClockAsItCame() {
        let phone = Date(timeIntervalSince1970: 1_000)
        #expect(Computer.offset(0, at: phone, kept: nil) == nil)
        #expect(Computer.offset(0, at: phone, kept: 30) == nil)
        #expect(Computer.offset(1_030, at: phone, kept: nil) == 30)
        // A Sidebar a second on its way does not move the clock.
        #expect(Computer.offset(1_031, at: phone, kept: 30) == 30)
        #expect(Computer.offset(1_090, at: phone, kept: 30) == 90)
    }

    @Test func theListShowsWhatTheCasesSay() throws {
        let cases = try Self.cases()
        #expect(cases.count > 5)
        var pressed = 0
        for (name, lines) in cases {
            let made = Self.make(lines)
            let page = try made.page()
            let shown = page.rows.map { Self.told($0, page, folded: made.folded) }
            #expect(shown == made.said.map(Self.local), "\(name)")
            pressed += made.presses.count
            for press in made.presses {
                #expect(try Self.opens(press.what, press.which, made) == press.opens, "\(name): \(press.what) \(press.which)")
            }
        }
        #expect(pressed > 10)
    }
}
