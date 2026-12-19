import MoonshipBridge
import SwiftUI

/// A project's work from a phone (0.29): its actions, run and watched, and
/// a workspace's pull request with its checks, threads and merge. All of
/// it is asked of the computer, which alone talks with GitHub.
/// The computer's words where it did not do what was asked.
struct Refusal: Error {
    let words: String
    init(_ words: String) { self.words = words }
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
            return .failure(Refusal(String(localized: "The computer did not answer. Try again.")))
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
    var asking: ProjectAction?
    var problem: String?

    func read(_ host: Computer, folder: String) async {
        guard host.doesWork, !folder.isEmpty else { return }
        if case .success(let answer) = await host.projectAnswer(["actions", folder]) {
            actions = ProjectActions(answer)
        }
    }

    func run(_ host: Computer, folder: String, _ action: ProjectAction, fleet: Fleet) {
        Task {
            switch await host.projectAnswer(["actions", folder, "run", action.id]) {
            case .success(let answer):
                if let id = answer["terminal"]?.int, id > 0 {
                    running[action.id] = TerminalID(id)
                    fleet.select(host, TerminalID(id))
                }
            case .failure(let why): problem = why.words
            }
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

    /// The Terminal it runs in now, where it still runs.
    func runs(_ host: Computer, _ action: ProjectAction) -> TerminalID? {
        guard let id = running[action.id], let terminal = host.terminals[id], terminal.facts.exitStatus == nil else {
            return nil
        }
        return id
    }
}

/// The workspace menu's part of the project's work: its actions and its
/// pull request.
struct WorkMenuItems: View {
    let host: Computer
    let terminal: Terminal
    let work: WorkspaceWork
    @Environment(Fleet.self) private var fleet

    private var folder: String { terminal.workspaceFolder }
    private var pull: ShipStatus.PullRequest? {
        host.projects.row(for: terminal.id)?.workspace.flatMap { host.projects.ships[$0.id.key]?.pr }
    }

    var body: some View {
        if host.doesWork || host.readsPulls {
            if let actions = work.actions, !actions.actions.isEmpty {
                Menu("Actions", systemImage: "play.rectangle") {
                    ForEach(actions.actions) { action in
                        if let id = work.runs(host, action) {
                            Menu {
                                Button("Show Its Terminal", systemImage: "apple.terminal") { fleet.select(host, id) }
                                Button("Stop", systemImage: "stop.fill", role: .destructive) {
                                    // As a person stops it in its Terminal: Control-C.
                                    host.perform(.write(id, Data([3])))
                                }
                            } label: {
                                Label {
                                    Text(verbatim: action.name)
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
                                work.run(host, folder: folder, action, fleet: fleet)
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
                .accessibilityIdentifier("workspace-actions")
            }
            if let pull, host.readsPulls {
                Button {
                    fleet.panel = .pull(host.id, terminal.id)
                } label: {
                    Label {
                        Text("Pull Request #\(pull.number)")
                        Text(verbatim: PullWords.checks(pull.checks.rawValue))
                    } icon: {
                        Image(systemName: "arrow.triangle.pull")
                    }
                }
                .accessibilityIdentifier("workspace-pull")
            }
            if let root = host.projects.row(for: terminal.id)?.workspace?.root, host.doesWork {
                Button("Issues", systemImage: "smallcircle.filled.circle") { fleet.panel = .issues(host.id, root) }
                    .accessibilityIdentifier("workspace-issues")
            }
            Divider()
        }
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
                Text("Let “\(work.asking?.name ?? "")” Run by Itself?"),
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
        default: String(localized: "Open")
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

