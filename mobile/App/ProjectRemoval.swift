import MoonshipBridge
import SwiftUI

/// What taking a project out of Moonship closes and lets go, as its computer
/// tells it before the question (`projects remove FOLDER --look`). The key
/// of that answer does exactly it.
struct ProjectRemoval: Equatable {
    /// The project's folder, which stays where it is.
    let root: String
    /// None from an older computer. It takes a project out only while nothing
    /// is open in it, and does not tell what was set for it.
    var key: String?
    /// The ids of the rows that leave the list, the project's own first.
    var rows = [String]()
    /// The tabs that close, helpers too, in the list's order.
    var tabs = [TerminalID]()
    /// What a person set for it there, by the pages of its settings, and how
    /// many variables are among it.
    var settings = [String]()
    var variables = 0
    /// Something there changed since it was asked the last time.
    var changed = false

    /// What the computer says where that is so.
    static let changed = "This project changed. Look again at what would go."

    /// It can't go before its tabs are closed.
    var waits: Bool { key == nil && !tabs.isEmpty }

    /// What is said before the answer, each a sentence of its own, in the
    /// order of what matters: the desktop's words.
    @MainActor func lines(on host: Computer, called computer: String) -> [String] {
        if waits {
            return [
                tabs.count == 1
                    ? String(localized: "Close its tab first, or update Moonship on \(computer).")
                    : String(localized: "Close its \(tabs.count) tabs first, or update Moonship on \(computer).")
            ]
        }
        var lines = [String]()
        if changed { lines.append(String(localized: "This project changed. Look again at what would go.")) }
        if tabs.contains(where: { host.terminals[$0]?.holdsWords == true }) {
            lines.append(String(localized: "What you wrote there and did not send is lost."))
        }
        if let working = WorkspaceDeletion.working(tabs, on: host) { lines.append(working) }
        let names = Self.listed(tabs.map { host.called($0) }, of: tabs.count)
        if tabs.count == 1 {
            lines.append(String(localized: "Its tab closes: \(names)."))
        } else if !tabs.isEmpty {
            lines.append(String(localized: "\(tabs.count) tabs close: \(names)."))
        }
        let items = rows.compactMap { host.projects.row(of: $0)?.workspace }
        if rows.count > 1 {
            // The first stands for the project: more work in its folder goes by its own name.
            let names = items.map {
                $0.isProject && $0.id.word == rows[0] ? host.projects.projectName(for: $0) : $0.name
            }
            lines.append(
                String(localized: "\(rows.count) rows leave the list: \(Self.listed(names, of: rows.count))."))
        } else {
            lines.append(String(localized: "Its row leaves the list."))
        }
        let pages = pages
        if !pages.isEmpty {
            lines.append(String(localized: "Its settings here go: \(pages.joined(separator: ", "))."))
        } else if key == nil || !settings.isEmpty {
            lines.append(String(localized: "Its settings here go."))
        }
        lines.append(
            Set(items.map(\.folder)).count > 1
                ? String(localized: "Its folders and everything in them stay where they are.")
                : String(localized: "The folder and everything in it stay where they are."))
        return lines
    }

    /// What was set for it, by the names its settings have there. One that
    /// only a newer Moonship knows is left out.
    private var pages: [String] {
        settings.compactMap { page in
            switch page {
            case "new-work": String(localized: "New Work")
            case "copied": String(localized: "Copied Files")
            case "variables" where variables == 1: String(localized: "1 variable")
            case "variables": String(localized: "\(variables) variables")
            case "cleanup": String(localized: "Cleanup")
            case "name-and-mark": String(localized: "Name and Mark")
            default: nil
            }
        }
    }

    /// "zsh, Fix login and npm run dev": four names at most, then how many
    /// more there are of the `count`.
    static func listed(_ names: [String], of count: Int) -> String {
        let shown = names.prefix(4).map(ReviewSource.visible)
        if count > shown.count {
            return String(localized: "\(shown.joined(separator: ", ")) and \(count - shown.count) more")
        }
        guard let last = shown.last, shown.count > 1 else { return shown.first ?? "" }
        return String(localized: "\(shown.dropLast().joined(separator: ", ")) and \(last)")
    }
}

extension ProjectRemoval {
    init?(_ told: ChatValue, root: String) {
        guard let key = told["key"]?.string, !key.isEmpty else { return nil }
        self.init(
            root: root, key: key, rows: told["workspaces"]?.strings ?? [],
            tabs: (told["terminals"]?.array ?? []).compactMap { $0.int.flatMap(TerminalID.init(exactly:)) },
            settings: told["settings"]?.strings ?? [], variables: told["variables"]?.int ?? 0)
    }
}

extension ProjectWorkspace {
    /// It is the project's own folder, not a branch's beside it.
    var isProject: Bool { folder.utf8.elementsEqual(root.utf8) }
}

extension Computer {
    /// Whether taking this row away takes the whole project out of Moonship:
    /// its own row, on a computer that can.
    func removesProject(_ item: ProjectWorkspace) -> Bool {
        doesWork && !item.canDelete && item.isProject && projects.group(of: item.root)?.primary?.id == item.id
    }

    /// What would close and go with the project in the folder `root`.
    /// Nothing changes by it.
    fileprivate func removal(of root: String) async -> Result<ProjectRemoval, Refusal> {
        switch await projectAnswer(["remove", root, "--look"]) {
        case .success(let told):
            return ProjectRemoval(told, root: root).map { .success($0) }
                ?? .failure(Refusal(String(localized: "The computer did not answer. Try again.")))
        case .failure(let why) where why.words == "Unknown Projects command.":
            let rows = projects.group(of: root)?.workspaces.compactMap(\.workspace) ?? []
            return .success(ProjectRemoval(root: root, rows: rows.map(\.id.word), tabs: rows.flatMap(\.terminals)))
        case .failure(let why): return .failure(why)
        }
    }
}

/// Asks beside a project's row whether the project is taken out of Moonship:
/// one question and one act wherever it is asked from. It names what closes,
/// what goes and what stays, then does exactly that.
struct RemovalQuestion: ViewModifier {
    let host: Computer
    /// The project's folder.
    let root: String
    @Binding var asked: Bool
    /// Says where the question stood why nothing was done.
    let say: (String) -> Void
    @Environment(Fleet.self) private var fleet
    @State private var plan: ProjectRemoval?
    /// Something had changed there: it is looked at, and asked, once more.
    @State private var changed = false

    private var name: String {
        host.projects.group(of: root)?.primary.map(host.projects.projectName) ?? (root as NSString).lastPathComponent
    }

    func body(content: Content) -> some View {
        content
            .task(id: asked) {
                plan = nil
                guard asked else { return }
                // A tab whose close can still be undone closes now: the question names what is left.
                fleet.finishClose()
                let read = await host.removal(of: root)
                guard !Task.isCancelled else { return }
                switch read {
                case .success(var read):
                    read.changed = changed
                    plan = read
                case .failure(let why):
                    asked = false
                    say(ProjectWords.refusal(why.words))
                }
                changed = false
            }
            .askBeside(
                Text("Remove “\(name)” from Moonship?"),
                item: Binding(get: { asked ? plan : nil }, set: { if $0 == nil { asked = false } }),
                // One paragraph: each line is a sentence of its own.
                message: Text(
                    verbatim: plan?.lines(on: host, called: fleet.computerName(host)).joined(separator: " ") ?? "")
            ) { plan in
                if !plan.waits {
                    Button("Remove", role: .destructive) { remove(plan) }
                        .accessibilityIdentifier("project-remove-now")
                }
            }
    }

    private func remove(_ plan: ProjectRemoval) {
        asked = false
        let chats = plan.tabs.compactMap { host.terminals[$0]?.conversation }
        host.projects.leaving.insert(plan.root)
        Task {
            defer { host.projects.leaving.remove(plan.root) }
            let answer = await host.projectAnswer(["remove", plan.root] + [plan.key].compactMap { $0 })
            host.projects.refresh(on: host)
            switch answer {
            case .success:
                // The fields went with their tabs, and what was chosen for them too.
                for chat in chats { ChatWriting.of(chat).forget() }
            case .failure(let why) where why.words == ProjectRemoval.changed:
                // Nothing was done: it is asked anew, with what is there now,
                // once the question before has gone.
                repeat { try? await Task.sleep(for: .milliseconds(50)) } while UIApplication.shared.isAsking
                changed = true
                asked = true
            case .failure(let why): say(ProjectWords.refusal(why.words))
            }
        }
    }
}
