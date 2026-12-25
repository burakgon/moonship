import MoonshipBridge
import SwiftUI

/// A project's work from a phone (0.29): its actions, run and watched, and
/// a workspace's pull request with its checks, threads and merge. All of
/// it is asked of the computer, which alone talks with GitHub.
/// The computer's words where it did not do what was asked.
struct Refusal: Error, Equatable {
    let words: String
    /// It went out and no answer came: it may be done all the same.
    let unanswered: Bool
    init(_ words: String, unanswered: Bool = false) {
        self.words = words
        self.unanswered = unanswered
    }

    /// What kept something from being done that was asked for by itself.
    init(_ error: any Error) {
        switch error {
        case BridgeFailure.remote(let words): self.init(words)
        case BridgeFailure.disconnected: self.init(String(localized: "Connect to the computer first."))
        case let issue as WorkspaceIssue where issue != .check: self.init(issue.localizedDescription)
        default: self.init(String(localized: "The computer did not answer. Try again."), unanswered: true)
        }
    }
}

extension Error {
    /// What ended a request that went out already. Of itself a line that
    /// breaks says that nothing was sent: that is not so of this one, and
    /// nobody knows whether it was done.
    var onceSent: any Error { self as? BridgeFailure == .disconnected ? BridgeFailure.ended : self }
}

extension Computer {
    /// Asks `projects WORDS…`; the answer, or the computer's words.
    func projectAnswer(_ words: [String]) async -> Result<ChatValue, Refusal> {
        guard canInteract, let bridge else { return .failure(Refusal(String(localized: "Connect to the computer first."))) }
        do {
            return .success(try await bridge.projectAnswer(words))
        } catch BridgeFailure.remote(let words) {
            return .failure(Refusal(words))
        } catch {
            return .failure(Refusal(String(localized: "The computer did not answer. Try again."), unanswered: true))
        }
    }

    /// Whether this computer lists and runs a project's actions.
    var doesWork: Bool { projects.catalog?.actions == true }
    /// Whether this computer reads its workspaces' pull requests.
    var readsPulls: Bool { projects.catalog?.pullRequests == true }
}

/// What the actions of the workspace in front are, read when it shows.
@MainActor @Observable
final class WorkspaceWork {
    var actions: ProjectActions?
    /// The Terminal each action was last run in, by its name.
    var running: [String: TerminalID] = [:]
    /// The Terminal each action runs in now, whoever started it, and the port
    /// that its server has there. The menu reads these alone: it closes as it
    /// is built anew, and what a Terminal says changes all the time.
    private(set) var runs: [String: TerminalID] = [:]
    private(set) var ports: [TerminalID: Int] = [:]
    @ObservationIgnored private var folder = ""
    var asking: ProjectAction?
    var problem: String?

    func read(_ host: Computer, folder: String) async {
        guard host.doesWork, !folder.isEmpty else { return }
        // In another workspace: what was started in the last one is not here.
        if folder != self.folder { (self.folder, running) = (folder, [:]) }
        if case .success(let answer) = await host.projectAnswer(["actions", folder]) {
            actions = ProjectActions(answer)
        }
    }

    /// Runs an action in a Terminal of the workspace in front, which its row
    /// names: another can share its folder.
    func run(_ host: Computer, _ action: ProjectAction, fleet: Fleet) {
        let begun = fleet.newWork
        let request = host.opening(["action:" + action.id])
        Task {
            do {
                guard case .opened(let id) = try await host.request(request) else { return }
                running[action.id] = id
                // New work opened meanwhile stays in front.
                if fleet.newWork == begun { host.selectOpened(id) }
            } catch { problem = error.localizedDescription }
        }
    }

    /// Allows a repository's action as the question showed it: one its
    /// file changed since is refused, and shown again as it is now.
    func allow(_ host: Computer, folder: String, _ action: ProjectAction) {
        Task {
            let shown = action.hash.isEmpty ? [] : ["--shown", action.hash]
            switch await host.projectAnswer(["actions", folder, "allow", action.id] + shown) {
            case .success(let answer): actions = ProjectActions(answer) ?? actions
            case .failure(let why):
                problem = why.words
                await read(host, folder: folder)
            }
        }
    }

    /// Whether the workspace in front has actions to offer.
    func offers(_ host: Computer) -> Bool { host.doesWork && actions?.actions.isEmpty == false }

    /// Takes in which actions run, and asks for the ports of their servers as
    /// long as one has none yet: it needs a while until it listens.
    func follow(_ host: Computer) async {
        let now = ServerWatch(host: host, work: self).runs
        if runs != now { runs = now }
        guard host.projects.catalog?.ports == true, let item = host.projects.row(for: host.selected)?.workspace else {
            return
        }
        for _ in 0..<60 {
            guard runs.values.contains(where: { ports[$0] == nil }), host.canInteract else { return }
            if case .success(let answer) = await host.projectAnswer(["ports", item.id.word]), !Task.isCancelled {
                let told = WorkspaceServers(answer).ports
                if ports != told { ports = told }
            }
            do { try await Task.sleep(for: .seconds(3)) } catch { return }
        }
    }
}

/// Where the actions are read: as another workspace comes in front, and once
/// the computer is reached and has listed what it does. The session in front
/// as the app starts is there before that list.
struct WorkReading: Equatable {
    let folder: String
    let listed: Bool

    @MainActor init(_ host: Computer) {
        folder = host.selectedTerminal?.workspaceFolder ?? ""
        listed = host.canInteract && host.doesWork
    }
}

/// Which actions run in the workspace in front, each in its newest Terminal
/// there, whoever started it. Their servers are asked for anew as one starts
/// or ends, and once the computer is reached again.
struct ServerWatch: Equatable {
    let workspace: Data?
    let online: Bool
    let runs: [String: TerminalID]

    @MainActor init(host: Computer, work: WorkspaceWork) {
        let row = host.projects.row(for: host.selected)
        workspace = row?.workspace?.id.key
        online = host.canInteract
        var runs = [String: TerminalID]()
        for action in work.actions?.actions ?? [] {
            var started = (row?.terminals ?? []).filter { host.facts[$0]?.program == "action:" + action.id }
            // One of just now is in no workspace's row yet.
            if let id = work.running[action.id], host.projects.row(for: id) == nil { started.append(id) }
            runs[action.id] = started.filter { host.terminals[$0].map { $0.facts.exitStatus == nil } ?? false }.max()
        }
        self.runs = runs
    }
}

/// A project's actions in the session's "…" (0.33): each run, shown where it
/// runs and stopped there, or asked first where the repository says so.
struct ProjectActionItems: View {
    let host: Computer
    let terminal: Terminal
    let work: WorkspaceWork
    @Environment(Fleet.self) private var fleet

    private var folder: String { terminal.workspaceFolder }

    var body: some View {
        if work.offers(host), let actions = work.actions {
            Section {
                ForEach(actions.actions) { action in
                    if let id = work.runs[action.id] {
                        let port = work.ports[id]
                        Menu {
                            if let port {
                                Button("Open", systemImage: "globe") { open(port) }
                                    .accessibilityIdentifier("action-open-" + action.id)
                            }
                            Button("Show Its Terminal", systemImage: "apple.terminal") { fleet.select(host, id) }
                            Button("Stop", systemImage: "stop.fill", role: .destructive) {
                                // As a person stops it in its Terminal: Control-C.
                                host.perform(.write(id, Data([3])))
                            }
                        } label: {
                            Label {
                                Text(verbatim: port.map { "\(action.name) · \($0)" } ?? action.name)
                                Text("Running")
                            } icon: {
                                Image(systemName: "circle.dotted")
                            }
                        }
                    } else if action.asks {
                        Button {
                            work.asking = action
                        } label: {
                            Label {
                                Text(verbatim: action.name)
                                Text("Asks to run by itself")
                            } icon: {
                                Image(systemName: "hand.raised")
                            }
                        }
                    } else {
                        Button {
                            work.run(host, action, fleet: fleet)
                        } label: {
                            Label {
                                Text(verbatim: action.name)
                                Text(verbatim: action.command)
                            } icon: {
                                Image(systemName: ActionIcon.symbol(action.icon))
                            }
                        }
                        .accessibilityIdentifier("action-" + action.id)
                    }
                }
            }
        }
    }
}

extension ProjectActionItems {
    /// The page of a server that runs, as an address in a Terminal opens:
    /// through a tunnel, which the browser asks about first.
    private func open(_ port: Int) {
        guard let url = URL(string: "http://localhost:\(port)/") else { return }
        host.browser.open(url)
        fleet.panel = .browser(host.id)
    }
}

/// The question a repository's action asks before it runs by itself, in
/// its own words.
struct ActionQuestion: ViewModifier {
    let host: Computer
    let folder: String
    let work: WorkspaceWork

    func body(content: Content) -> some View {
        content
            .alert(
                Text("Let “\(work.asking?.name ?? "")” run by itself?"),
                isPresented: Binding(get: { work.asking != nil }, set: { if !$0 { work.asking = nil } }),
                presenting: work.asking
            ) { action in
                Button("Allow") { work.allow(host, folder: folder, action) }
                Button("Cancel", role: .cancel) {}
            } message: { action in
                Text(
                    verbatim: String(
                        localized:
                            "From the repository: it runs by itself only once you allow it. It runs \(action.command) in the workspace’s folder \(action.when == "made" ? String(localized: "in each new workspace") : String(localized: "before a workspace is deleted"))."
                    ))
            }
            .alert(
                Text("The action did not run"),
                isPresented: Binding(get: { work.problem != nil }, set: { if !$0 { work.problem = nil } })
            ) {
                Button("OK", role: .cancel) {}
            } message: {
                Text(verbatim: ChatWords.local(work.problem ?? ""))
            }
    }
}

/// An action's icon as the window names it.
enum ActionIcon {
    static func symbol(_ icon: String) -> String {
        switch icon {
        case "test": "checkmark.seal"
        case "lint": "sparkles"
        case "build": "hammer"
        case "configure": "gearshape"
        case "debug": "ant"
        default: "play"
        }
    }
}

enum PullWords {
    static func checks(_ state: String) -> String {
        switch state {
        case "failing": String(localized: "Checks failing")
        case "running": String(localized: "Checks running")
        case "passing": String(localized: "Checks passed")
        default: String(localized: "No checks")
        }
    }

    static func state(_ state: String) -> String {
        switch state {
        case "draft": String(localized: "Draft")
        case "merged": String(localized: "Merged")
        case "closed": String(localized: "Closed")
        default: String(localized: "pull.state.open", defaultValue: "Open")
        }
    }

    static func method(_ word: String) -> String {
        switch word {
        case "squash": String(localized: "Squash and Merge")
        case "rebase": String(localized: "Rebase and Merge")
        default: String(localized: "Create a Merge Commit")
        }
    }
}
