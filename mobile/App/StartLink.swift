import Foundation
import MoonshipBridge
import SwiftUI

/// `moonship://new?prompt=…`: a link that fills the page of new work, and does nothing more. Whoever wrote it is not
/// known, so its words are read before they are started, and what could not be seen in them is taken out and told.
struct StartLink: Equatable, Hashable {
    enum Problem: Error, Equatable { case long, wordless, hidden }

    static let longest = 8_000

    var words = ""
    /// The agent's kept name, and the model's own.
    var agent: String?
    var model: String?
    /// The project's name, as the list has it.
    var project: String?
    /// So many characters were taken out.
    var removed = 0

    init(words: String, agent: String? = nil, model: String? = nil, project: String? = nil) {
        (self.words, self.agent, self.model, self.project) = (words, agent, model, project)
    }

    /// nil: the address is no such link.
    init?(_ url: URL) throws(Problem) {
        guard url.scheme?.lowercased() == "moonship" else { return nil }
        let rest = url.absoluteString.dropFirst("moonship:".count)
        let cut = rest.firstIndex(of: "?") ?? rest.endIndex
        guard rest[..<cut].trimmingCharacters(in: ["/"]).lowercased() == "new" else { return nil }
        let query = cut == rest.endIndex ? "" : rest[rest.index(after: cut)...].prefix { $0 != "#" }
        var members = [String: String]()
        for part in query.split(separator: "&") {
            let sides = part.split(separator: "=", maxSplits: 1, omittingEmptySubsequences: false)
            guard sides.count == 2, let name = Self.read(sides[0]), let value = Self.read(sides[1]) else { continue }
            if members[name] == nil { members[name] = value }
        }
        let told = members["prompt"] ?? ""
        guard told.contains(where: { !$0.isWhitespace }) else { throw .wordless }
        guard told.count <= Self.longest else { throw .long }
        words = HiddenCharacters.removed(from: told)
        removed = HiddenCharacters.count(in: told)
        guard words.contains(where: { !$0.isWhitespace }) else { throw .hidden }
        func name(_ key: String) -> String? {
            let said = HiddenCharacters.removed(from: members[key] ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
            return said.isEmpty || said.count > 200 ? nil : said
        }
        agent = name("agent")?.lowercased()
        model = agent == nil ? nil : name("model")
        project = name("project")
    }

    private static func read(_ part: Substring) -> String? {
        part.replacingOccurrences(of: "+", with: " ").removingPercentEncoding
    }

    /// To be passed on: the words, the agent, the model and the project's name. Neither the folder nor the computer.
    var url: String {
        var letters = CharacterSet.alphanumerics.intersection(CharacterSet(charactersIn: "\u{0}"..."\u{7f}"))
        letters.insert(charactersIn: "-._~")
        return "moonship://new?"
            + [("prompt", words), ("agent", agent), ("model", agent == nil ? nil : model), ("project", project)]
            .compactMap { key, value in value.flatMap { $0.addingPercentEncoding(withAllowedCharacters: letters) }.map { key + "=" + $0 } }
            .joined(separator: "&")
    }

    static func says(_ problem: Problem, bundle: Bundle = .main) -> String {
        switch problem {
        case .long: String(localized: "This link’s words are longer than 8,000 letters, so it was not opened.", bundle: bundle)
        case .wordless: String(localized: "This link has no words for new work.", bundle: bundle)
        case .hidden: String(localized: "This link’s words were only hidden characters, so it was not opened.", bundle: bundle)
        }
    }
}

/// What the page of new work says of the link that filled it, until its words are started or gone.
struct StartLinked: Equatable {
    var removed = 0
    var project: String?
    var agent: String?

    func says(_ bundle: Bundle = .main) -> String {
        var lines = [String(localized: "Filled in by a link. Read it before you start.", bundle: bundle)]
        if removed == 1 {
            lines.append(String(localized: "1 hidden character was removed.", bundle: bundle))
        } else if removed > 1 {
            lines.append(String(localized: "\(removed) hidden characters were removed.", bundle: bundle))
        }
        if let project { lines.append(String(localized: "No project here is called “\(project)”.", bundle: bundle)) }
        if let agent { lines.append(String(localized: "“\(agent)” is not set up here.", bundle: bundle)) }
        return lines.joined(separator: " ")
    }
}

extension Fleet {
    /// A link was opened: it fills the page of new work. Where something is written there already it is asked first.
    /// `byLink` off: the person said the words themself, to the phone.
    func fill(from link: StartLink, byLink: Bool = true) {
        startDraft.settle()
        guard startDraft.empty else {
            if !newWorkInSight { openNewWork(keyboard: false) }
            startDraft.offered = link
            return
        }
        put(link)
        if !byLink { startDraft.linked = nil }
    }

    /// `replacing`: what was written goes, as the person said.
    func put(_ link: StartLink, replacing: Bool = false) {
        let draft = startDraft
        draft.offered = nil
        if replacing {
            draft.stopReading()
            draft.files = []
            draft.words = ""
        }
        var linked = StartLinked(removed: link.removed)
        let hosts = startComputers
        func item(_ name: String) -> (Computer, ProjectWorkspace)? {
            // This window's computer before others, and the first of the list.
            for host in hosts.filter({ $0 === current }) + hosts.filter({ $0 !== current }) {
                for row in host.projects.rows {
                    guard let item = row.workspace, host.projects.projectName(row).caseInsensitiveCompare(name) == .orderedSame
                            || item.project.caseInsensitiveCompare(name) == .orderedSame
                    else { continue }
                    return (host, host.projects.group(of: item.root)?.primary ?? item)
                }
            }
            return nil
        }
        if let name = link.project, let (host, item) = item(name) {
            startWork(on: host, in: item)
        } else {
            linked.project = link.project
            startWorkspace()
        }
        guard newWork else { return }
        draft.words = link.words
        if let agent = link.agent {
            let host = StartNow(self).computer
            let there = host?.agentProfiles?.filter { !$0.hidden }.map(\.id) ?? host?.installedAgents ?? []
            if let own = StartNow.account(for: agent, there: there, offered: there), !own.isEmpty {
                draft.choose(agent: own)
                if let model = link.model { draft.model = ModelSelection(id: model) }
            } else {
                linked.agent = agent
            }
        }
        draft.linked = linked
    }

    /// The page of new work, with a message of a conversation quoted in its project and the cursor under it.
    func startWork(quoting words: String, from terminal: Terminal) {
        guard let host = terminal.host else { return }
        startDraft.leave()
        startWork(on: host, in: host.projects.row(for: terminal.id)?.workspace.flatMap { host.projects.group(of: $0.root)?.primary ?? $0 })
        let quote = words.split(separator: "\n", omittingEmptySubsequences: false).map { "> " + $0 }.joined(separator: "\n")
        startDraft.words = ChatWriting.joined([quote, startDraft.words]) + "\n\n"
        startDraft.caret = TextSelection(caret: startDraft.words.count, in: startDraft.words)
        startDraft.askKeyboard()
    }
}

/// Words stand on the page already, and a link brings others.
struct LinkFills: ViewModifier {
    let fleet: Fleet

    func body(content: Content) -> some View {
        @Bindable var draft = fleet.startDraft
        content.askInMiddle(
            Text("Replace what you have written with the words of the link?"), item: $draft.offered
        ) { link in
            Button("Replace", role: .destructive) { fleet.put(link, replacing: true) }
                .accessibilityIdentifier("link-replace")
            Button("Keep Mine", role: .cancel) { fleet.startDraft.offered = nil }
        }
    }
}
