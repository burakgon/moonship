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

        func page() throws -> ListPage {
            let catalog = try ProjectCatalog(
                reading: JSONSerialization.data(withJSONObject: ["version": 1, "workspaces": workspaces, "agents": []]))
            let positions = Dictionary(uniqueKeysWithValues: layout.ordered.enumerated().map { ($1, $0) })
            let computer = ListComputer(
                rows: catalog.workspaces.map { Projects.row($0, positions: positions) }, facts: facts, layout: layout,
                selected: layout.focus)
            return ListPage(computer.entries(now: TheListsCases.clock), folded: folded)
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
            case "bell": made.facts[id]?.inferred = true
            case "ended": made.facts[id]?.exitStatus = 0
            case "helper": made.layout.parents[id] = TerminalID(fields[2])
            case "unseen": made.layout.unseen.insert(id)
            case "since": made.layout.since[id] = clock - UInt64(fields[2])!
            case "folded": made.folded.insert("/code/" + fields[1])
            case "front": made.layout.focus = id
            case "row": made.said.append(fields.dropFirst().map { $0.isEmpty ? "-" : $0 }.joined(separator: "\t"))
            default: Issue.record("Unknown line: \(line)")
            }
        }
        made.layout.clock = clock
        return made
    }

    /// A row as the cases tell it: how deep, kind, name, state, age, line.
    /// The words the app translates are said in the phone's language.
    private static func told(_ row: ListRow, _ page: ListPage, folded: Set<String>) -> String {
        let entry = page.entries[row.entry]
        let age = { (ago: Int?) in ago.map { ConversationAge.words(seconds: $0, bundle: Bundle(for: ListCasesMarker.self)) } ?? "" }
        let word = { (state: WorkspaceState) in ["quiet", "done", "working", "waiting", "failed"][state.rawValue] }
        let words: [String]
        switch row.kind {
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
        }
        let kind = switch row.kind {
        case .task: "task"
        case .agent: "agent"
        default: "helper"
        }
        return (["\(row.deep)", kind] + words).map { $0.isEmpty ? "-" : $0 }.joined(separator: "\t")
    }

    /// What the app says in words of its own: in the phone's language.
    private static func local(_ said: String) -> String {
        let translated: Set<String> = ["Ended", "Chat", "Wants your attention", "Needs your answer", "Needs your approval"]
        return said.split(separator: "\t", omittingEmptySubsequences: false).map { field in
            translated.contains(String(field)) ? String(localized: String.LocalizationValue(String(field))) : String(field)
        }.joined(separator: "\t")
    }

    @Test func theListShowsWhatTheCasesSay() throws {
        let cases = try Self.cases()
        #expect(cases.count > 5)
        for (name, lines) in cases {
            let made = Self.make(lines)
            let page = try made.page()
            let shown = page.rows.map { Self.told($0, page, folded: made.folded) }
            #expect(shown == made.said.map(Self.local), "\(name)")
        }
    }
}
