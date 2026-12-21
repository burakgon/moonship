import MoonshipBridge
import SwiftUI

/// Renaming and closing a tab, asked by the system's own questions over
/// whatever is in front: from a tab's menu, the session's "…", a row of the
/// list or ⌘W. `Panel.rename` and `Panel.close` hold what is asked.
struct TabQuestions: ViewModifier {
    /// Nothing else is shown over the window: a sheet that was in front is away.
    let ready: Bool
    @Environment(Fleet.self) private var fleet
    @State private var name = ""
    /// What closing the tab would end, read before it is asked.
    @State private var closing: Closing?

    private func host(_ id: UUID) -> Computer? { fleet.computers.first { $0.id == id } }

    private var renaming: Binding<TabAsked?> {
        Binding(
            get: {
                guard ready, case .rename(let h, let id) = fleet.panel, host(h)?.terminals[id] != nil else {
                    return nil
                }
                return TabAsked(host: h, id: id)
            },
            set: { if $0 == nil, case .rename = fleet.panel { fleet.panel = nil } })
    }

    /// The close asked now, once what it ends is read.
    private var asked: Closing? {
        guard ready, case .close(let h, let id) = fleet.panel, let closing, closing.host == h, closing.id == id else {
            return nil
        }
        return closing
    }

    func body(content: Content) -> some View {
        content
            .nameAlert(
                Text("Rename tab"), item: renaming, text: $name, prompt: Text(verbatim: programTitle),
                confirm: Text("Rename"), confirmID: "confirm-rename"
            ) { asked, name in
                guard let host = host(asked.host), host.online else { return }
                host.perform(.rename(asked.id, name))
            }
            .onChange(of: renaming.wrappedValue) { _, asked in
                // The field starts with the name given, empty where the tab follows its program.
                if let asked { name = host(asked.host)?.facts[asked.id]?.name ?? "" }
            }
            // An alert: a dialog's arrow would point at whatever stands in the
            // middle, another tab's row in the list.
            .alert(
                asked.map { Text("Close “\($0.name)”?") } ?? Text(verbatim: ""),
                isPresented: Binding(
                    get: { asked != nil },
                    set: { if !$0 { fleet.cancelCloseConfirmation() } }),
                presenting: asked
            ) { closing in
                Button("Close tab", role: .destructive) { close(closing, helpers: []) }
                    .accessibilityIdentifier("confirm-close")
                if !closing.helpers.isEmpty {
                    Button("Close with Its Helpers", role: .destructive) { close(closing, helpers: closing.helpers) }
                        .accessibilityIdentifier("confirm-close-helpers")
                }
                Button("Cancel", role: .cancel) { fleet.cancelCloseConfirmation() }
                    .accessibilityIdentifier("cancel-close")
            } message: { closing in
                Text(verbatim: closing.words)
            }
            .task(id: closeAsked) {
                guard let closeAsked, let host = host(closeAsked.host) else {
                    closing = nil
                    return
                }
                closing = await Closing.read(host, id: closeAsked.id)
            }
    }

    /// The close the window asks about now, before what it ends is read.
    private var closeAsked: TabAsked? {
        guard case .close(let h, let id) = fleet.panel else { return nil }
        return TabAsked(host: h, id: id)
    }

    /// What the tab is called while its name is empty: its program's title.
    private var programTitle: String {
        guard case .rename(let h, let id) = fleet.panel, var facts = host(h)?.facts[id] else { return "" }
        facts.name = ""
        return facts.displayName
    }

    private func close(_ closing: Closing, helpers: [TerminalID]) {
        // A draft being saved now is not discarded under it.
        guard let host = host(closing.host), host.canInteract, host.terminals[closing.id] != nil,
            !([closing.id] + helpers).contains(where: {
                host.terminals[$0]?.projectDrafts.contains(where: \.busy) == true
            })
        else { return }
        fleet.prepareClose(host, id: closing.id, helpers: helpers)
    }
}

/// A tab a question is about.
struct TabAsked: Equatable {
    let host: UUID
    let id: TerminalID
}

/// What closing a tab would end, said in its question: a program at work,
/// its helpers, the drafts of files it holds, or only the client where a
/// multiplexer keeps the session.
struct Closing {
    let host: UUID
    let id: TerminalID
    let name: String
    /// Every helper under it, in the list's order: they may close with it.
    let helpers: [TerminalID]
    let words: String

    @MainActor static func read(_ host: Computer, id: TerminalID) async -> Closing {
        var helpers = [TerminalID]()
        var program = ""
        var running = true
        if host.profile.mode == .moonship {
            var tree: Set<TerminalID> = [id]
            for child in host.layout.ordered {
                if let parent = host.layout.parents[child], tree.contains(parent) {
                    tree.insert(child)
                    helpers.append(child)
                }
            }
            if case .foreground(let name, let busy) = try? await host.request(.foreground(id)) {
                program = name
                running = busy
            }
        }
        let facts = host.facts[id] ?? Facts(id: id)
        var lines = [String]()
        if host.shells.targets[id]?.program != nil {
            lines.append(String(localized: "This detaches the client. The session stays on the computer."))
        } else if running {
            lines.append(
                program.isEmpty
                    ? String(localized: "Closing this terminal may end running work.")
                    : String(localized: "\(AgentName.title(program)) is running."))
        }
        if !helpers.isEmpty {
            lines.append(
                helpers.count == 1
                    ? String(localized: "It has 1 helper.") : String(localized: "It has \(helpers.count) helpers."))
        }
        // Its own drafts, and its helpers' that close with them.
        let drafts = ([id] + helpers).flatMap { host.terminals[$0]?.projectDrafts.filter(\.retained) ?? [] }
        if !drafts.isEmpty {
            lines.append(String(localized: "Closing will discard local drafts for these files."))
            lines += drafts.map { ReviewSource.visible($0.file.path) }
        }
        return Closing(
            host: host.id, id: id, name: facts.displayName, helpers: helpers, words: lines.joined(separator: "\n"))
    }
}
