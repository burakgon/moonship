import MoonshipBridge
import SwiftUI

/// What the window asks a name for.
enum NameAsked: Hashable {
    case tab(TabAsked)
    /// A workspace, by its id in its computer's list: that is the same in
    /// every connection.
    case workspace(UUID, String)
    /// A project, by its folder.
    case project(UUID, String)
    /// A group of the list, by its id.
    case group(UUID, String)
    /// A new group for projects, by their folders: it stands where the first
    /// of them does.
    case newGroup(UUID, [String])
    /// A session of an SSH computer, to go to or to make, and where.
    case session(UUID, Multiplexer)

    var computer: UUID {
        switch self {
        case .tab(let tab): tab.host
        case .workspace(let host, _), .project(let host, _), .group(let host, _), .newGroup(let host, _),
            .session(let host, _): host
        }
    }

    /// Where the window keeps what is written for it.
    var field: FormWords.Field {
        if case .session(let host, _) = self { .session(host) } else { .name(self) }
    }

    fileprivate var title: Text {
        switch self {
        case .tab: Text("Rename Tab")
        case .workspace: Text("Rename Workspace")
        case .project: Text("Rename Project")
        case .group: Text("Rename Group")
        case .newGroup: Text("New Group")
        case .session: Text("New Session")
        }
    }

    fileprivate var confirm: Text {
        switch self {
        case .session: Text("Open")
        case .newGroup: Text("Create")
        default: Text("Rename")
        }
    }

    fileprivate var confirmID: String {
        switch self {
        case .tab: "confirm-rename"
        case .workspace: "workspace-rename"
        case .project: "project-rename"
        case .group: "group-rename"
        case .newGroup: "group-create"
        case .session: "session-open"
        }
    }

    /// Whether what is written can be its name. A tab and a project without
    /// one are called after their program and their folder.
    fileprivate func takes(_ name: String) -> Bool {
        switch self {
        case .tab: true
        case .workspace, .group, .newGroup: !name.allSatisfy(\.isWhitespace) && name.utf8.count <= 512
        case .project: name.utf8.count <= 512
        case .session: Multiplexer.valid(name)
        }
    }
}

/// Asks a name in the system's one-field alert, over whatever is in front:
/// for a tab, from its menu, the session's "…" or its row, for a workspace,
/// a project or a group, and for a session. `Panel.name` holds what is
/// asked, so that it is asked again after the app lock.
struct NameQuestion: ViewModifier {
    /// Nothing else is shown over the window: a sheet that was in front is away.
    let ready: Bool
    @Environment(Fleet.self) private var fleet
    @State private var name = ""
    /// What was asked last: the question keeps its words on its way out.
    @State private var last: NameAsked?
    /// What an answer was given for.
    @State private var given: NameAsked?

    private var asked: Binding<NameAsked?> {
        Binding(
            get: {
                guard ready, case .name(let asked) = fleet.panel, fleet.knows(asked) else { return nil }
                return asked
            },
            set: { if $0 == nil, case .name = fleet.panel { fleet.panel = nil } })
    }

    /// What a name was asked for went, also while the app was locked.
    private var gone: NameAsked? {
        guard ready, case .name(let asked) = fleet.panel, !fleet.knows(asked) else { return nil }
        return asked
    }

    func body(content: Content) -> some View {
        let about = asked.wrappedValue ?? last
        let literal = if case .session = about { true } else { false }
        let against = asked.wrappedValue.flatMap { asked in
            fleet.objection(to: fleet.forms.asking == asked ? name : fleet.words(for: asked), for: asked)
        }
        content
            .nameAlert(
                about?.title ?? Text(verbatim: ""), item: asked, text: $name,
                prompt: about.map { fleet.prompt($0) } ?? Text(verbatim: ""), confirm: about?.confirm ?? Text("Rename"),
                message: against.map { Text(verbatim: $0) }, confirmID: about?.confirmID, literal: literal,
                takes: { about?.takes($0) != false && against == nil }
            ) { asked, name in
                given = asked
                fleet.answer(asked, name)
            }
            .onChange(of: asked.wrappedValue) { before, asked in
                // The field starts with the name it has; after the app lock,
                // which only took the question away, and after a try that was
                // refused, with what was written.
                fleet.forms.asking = asked
                if let asked {
                    (last, given) = (asked, nil)
                    name = fleet.words(for: asked)
                } else if let before, !fleet.locked, given != before {
                    fleet.forms[before.field] = nil
                }
            }
            .onChange(of: name) { if let asked = asked.wrappedValue { fleet.forms[asked.field] = name } }
            // The system's question takes no other words from here once it
            // stands: they are given to itself.
            .onChange(of: against) { _, against in
                guard asked.wrappedValue != nil, let question = UIApplication.shared.question else { return }
                question.message = against
                if let against { AccessibilityNotification.Announcement(against).post() }
            }
            .onChange(of: gone) { _, gone in
                guard let gone else { return }
                fleet.forms[gone.field] = nil
                fleet.panel = nil
            }
    }
}

extension Fleet {
    /// Asks what a tab is called from now on.
    func rename(_ tab: TerminalID, on host: Computer) { panel = .name(.tab(TabAsked(host: host.id, id: tab))) }

    private func computer(_ asked: NameAsked) -> Computer? { computers.first { $0.id == asked.computer } }

    /// What a name is asked for is there. A computer that is reached anew
    /// first tells what it has again.
    fileprivate func knows(_ asked: NameAsked) -> Bool {
        guard let host = computer(asked) else { return false }
        switch asked {
        case .tab(let tab): return host.terminals[tab.id] != nil
        case .workspace(_, let id): return host.projects.catalog == nil || host.projects.row(of: id) != nil
        case .project(_, let root): return host.projects.catalog == nil || host.projects.group(of: root) != nil
        case .newGroup(_, let roots):
            return host.projects.catalog == nil || roots.allSatisfy { host.projects.group(of: $0) != nil }
        case .group(_, let id): return host.projects.catalog?.groups.contains { $0.id == id } != false
        case .session: return true
        }
    }

    /// The name it has.
    fileprivate func name(of asked: NameAsked) -> String {
        guard let host = computer(asked) else { return "" }
        switch asked {
        case .tab(let tab): return host.facts[tab.id]?.name ?? ""
        case .workspace(_, let id): return host.projects.row(of: id)?.workspace?.name ?? ""
        case .project(_, let root): return host.projects.group(of: root)?.name ?? ""
        case .group(_, let id): return host.projects.catalog?.groups.first { $0.id == id }?.name ?? ""
        case .newGroup, .session: return ""
        }
    }

    /// What its field starts with: what was written in it, else that name.
    fileprivate func words(for asked: NameAsked) -> String { forms[asked.field] ?? name(of: asked) }

    /// Why what is written cannot be the name, said while it is written:
    /// another group has it, or the computer did not take it.
    fileprivate func objection(to written: String, for asked: NameAsked) -> String? {
        let but: String?
        switch asked {
        case .group(_, let id): but = id
        case .newGroup: but = nil
        default: return nil
        }
        let name = written.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let groups = computer(asked)?.projects.catalog?.groups ?? []
        if groups.contains(where: { $0.id != but && $0.name.lowercased() == name }) {
            return ChatWords.local(ArrangeIssue.taken)
        }
        return written == forms[asked.field] ? forms.refusal(of: asked.field) : nil
    }

    /// What it is called while its name is empty, or what is to be written.
    fileprivate func prompt(_ asked: NameAsked) -> Text {
        switch asked {
        case .tab(let tab):
            guard var facts = computer(asked)?.facts[tab.id] else { return Text(verbatim: "") }
            facts.name = ""
            return Text(verbatim: facts.displayName)
        case .workspace, .group, .newGroup: return Text("Name")
        case .project(_, let root): return Text(verbatim: (root as NSString).lastPathComponent)
        case .session: return Text("Session name")
        }
    }

    /// Does what was asked with the name that was written. The words go with
    /// it; where it is refused they stay for the next time, and why is said.
    func answer(_ asked: NameAsked, _ written: String) {
        guard let host = computer(asked) else { return }
        let name = written.trimmingCharacters(in: .whitespacesAndNewlines)
        Task {
            do {
                guard host.canInteract else { throw Refusal(String(localized: "Connect to the computer first.")) }
                switch asked {
                case .session(_, let tool):
                    host.newShell(.init(program: tool, session: written), create: true)
                case _ where name == self.name(of: asked): break
                case .tab(let tab):
                    if host.profile.mode == .moonship {
                        _ = try await host.request(.rename(tab.id, name))
                    } else {
                        host.changeShell(.rename(tab.id, name))
                    }
                case .workspace(_, let id):
                    guard let item = host.projects.row(of: id)?.workspace else { throw WorkspaceIssue.missing }
                    try await host.projects.update(on: host) { try await $0.renameProject(item.id, name: name) }
                case .project(_, let root):
                    defer { host.projects.refresh(on: host) }
                    _ = try await host.projectAnswer(["settings", root, "name", name]).get()
                case .group(_, let id):
                    try await host.projects.arrange(on: host) { ["groups", "rename", id, name] }
                case .newGroup(_, let roots):
                    try await host.projects.arrange(on: host) { ["groups", "new", name] + roots }
                }
                forms[asked.field] = nil
            } catch let issue as ArrangeIssue {
                let why = issue.words(computerName(host))
                guard issue.isOfName else {
                    forms[asked.field] = written
                    notice = why
                    return
                }
                // The question comes again with what was written, and why not:
                // once the one before it is away, which would take it along,
                // and the window has seen it go: else it would show no other.
                forms.refuse(written, in: asked.field, why: why)
                repeat {
                    try? await Task.sleep(for: .milliseconds(50))
                } while UIApplication.shared.isAsking || forms.asking != nil
                if panel == nil, notice == nil { panel = .name(asked) } else { notice = why }
            } catch {
                forms[asked.field] = written
                if case .project = asked, let why = error as? Refusal {
                    morePlace.say(ProjectWords.refusal(why.words))
                } else {
                    notice = (error as? Refusal)?.words ?? error.localizedDescription
                }
            }
        }
    }
}
