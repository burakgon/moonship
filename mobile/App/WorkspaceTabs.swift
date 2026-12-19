import MoonshipBridge
import SwiftUI

/// A tab's name as the strip says it (0.31): a bare shell is named by its
/// folder, "orbit zsh", never "sh" alone.
enum TabNames {
    static let shells: Set<String> = ["sh", "zsh", "bash", "fish", "dash", "ksh", "tcsh", "nu", "-zsh", "-bash"]

    static func title(_ name: String, folder: String) -> String {
        let bare = name.trimmingCharacters(in: .whitespaces)
        guard shells.contains(bare) else { return name }
        let place = (folder as NSString).lastPathComponent
        return place.isEmpty || place == "/" ? bare.trimmingCharacters(in: CharacterSet(charactersIn: "-")) : place + " " + bare.trimmingCharacters(in: CharacterSet(charactersIn: "-"))
    }
}

/// "3 tabs": the workspace's tabs by what goes on in them, New Tab, and
/// the workspace's places (Changes, the pull request, Files, Actions,
/// Browser, Issues), as Orca's session list on a phone has them.
struct WorkspaceTabsSheet: View {
    let host: Computer
    /// What was chosen, done once the sheet is away.
    let then: (@escaping () -> Void) -> Void
    @Environment(Fleet.self) private var fleet
    @Environment(\.dismiss) private var dismiss
    @Environment(\.theme) private var theme
    @State private var work = WorkspaceWork()

    private enum Group: Int, CaseIterable, Identifiable {
        case needsYou, working, idle
        var id: Int { rawValue }
        var title: LocalizedStringKey {
            switch self {
            case .needsYou: "Needs you"
            case .working: "Working"
            case .idle: "Idle"
            }
        }
    }

    private func group(_ id: TerminalID) -> Group {
        switch host.state(of: id) {
        case .waiting, .planNeedsYou, .failed: .needsYou
        case .working: .working
        default: .idle
        }
    }

    private var ids: [TerminalID] { host.tabOrder.filter { host.terminals[$0] != nil } }
    private var terminal: Terminal? { host.selectedTerminal }

    var body: some View {
        NavigationStack {
            List {
                ForEach(Group.allCases) { group in
                    let members = ids.filter { self.group($0) == group }
                    if !members.isEmpty {
                        Section(group.title) { ForEach(members, id: \.self) { row($0) } }
                    }
                }
                Section {
                    Button {
                        go { fleet.newTabRequested = true }
                    } label: {
                        Label("New Tab", systemImage: "plus")
                    }
                    .disabled(!host.canInteract)
                    .accessibilityIdentifier("tabs-new-tab")
                }
                if let terminal, host.profile.mode == .moonship { places(terminal) }
            }
            .navigationTitle(ids.count == 1 ? Text("1 tab") : Text("\(ids.count) tabs"))
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Close", systemImage: "xmark") { dismiss() }
                }
            }
        }
        .presentationDetents([.medium, .large])
        .presentationDragIndicator(.visible)
        .sheetGround(theme.raisedSheet)
        .tint(.primary)
        .task(id: terminal?.workspaceFolder) {
            if let folder = terminal?.workspaceFolder { await work.read(host, folder: folder) }
        }
        .modifier(ActionQuestion(host: host, folder: terminal?.workspaceFolder ?? "", work: work))
        .accessibilityIdentifier("workspace-tabs-sheet")
    }

    private func go(_ next: @escaping () -> Void) {
        then(next)
        dismiss()
    }

    private func row(_ id: TerminalID) -> some View {
        let terminal = host.terminals[id]
        let name = TabNames.title(terminal?.facts.displayName ?? "", folder: terminal?.workspaceFolder ?? "")
        let line = host.subtitle(of: id)
        return Button {
            go { fleet.select(host, id) }
        } label: {
            HStack(spacing: 12) {
                TabIcon(host: host, id: id)
                VStack(alignment: .leading, spacing: 2) {
                    Text(verbatim: name).font(.body.weight(host.selected == id ? .semibold : .regular)).lineLimit(1)
                    if !line.isEmpty {
                        Text(verbatim: line).font(.subheadline).foregroundStyle(Ink.secondary).lineLimit(2)
                    }
                }
                Spacer(minLength: 4)
                if host.selected == id {
                    Image(systemName: "checkmark").font(.footnote.weight(.semibold)).accessibilityHidden(true)
                }
            }
            .frame(minHeight: 44).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: name))
        .accessibilityValue(Text(verbatim: line))
        .accessibilityAddTraits(host.selected == id ? .isSelected : [])
        .accessibilityIdentifier("tabs-row-\(id)")
    }

    /// The workspace's places, each with what it holds now.
    @ViewBuilder private func places(_ terminal: Terminal) -> some View {
        let item = host.projects.row(for: terminal.id)?.workspace
        let ship = item.flatMap { host.projects.ships[$0.id.key] }
        Section("This workspace") {
            place("Changes", "doc.on.doc", detail: ship.map { $0.files == 1 ? String(localized: "1 file") : String(localized: "\($0.files) files") }) {
                fleet.panel = .changes(host.id, terminal.id)
            }
            .accessibilityIdentifier("tabs-changes")
            if let pull = ship?.pr, host.readsPulls {
                place(
                    LocalizedStringKey("Pull Request #\(pull.number)"), "arrow.triangle.pull",
                    detail: PullWords.checks(pull.checks.rawValue)
                ) { fleet.panel = .pull(host.id, terminal.id) }
                .accessibilityIdentifier("tabs-pull")
            }
            place("Files", "folder", detail: nil) {
                fleet.panel = .project(host.id, terminal.id)
            }
            if let actions = work.actions?.actions, !actions.isEmpty, host.doesWork {
                Menu {
                    ForEach(actions) { action in
                        Button {
                            go { run(action, terminal) }
                        } label: {
                            Label {
                                Text(verbatim: action.name)
                                if work.runs(host, action) != nil {
                                    Text("Running")
                                } else {
                                    Text(verbatim: action.command)
                                }
                            } icon: {
                                Image(systemName: ActionIcon.symbol(action.icon))
                            }
                        }
                    }
                } label: {
                    placeLabel("Actions", "play.rectangle", detail: actions.prefix(3).map(\.name).joined(separator: ", "))
                }
                .accessibilityIdentifier("tabs-actions")
            }
            place("Browser", "globe", detail: nil) { fleet.panel = .browser(host.id) }
            if let root = item?.root, host.doesWork {
                place("Issues", "smallcircle.filled.circle", detail: nil) { fleet.panel = .issues(host.id, root) }
            }
        }
    }

    /// An action: shown where it runs, asked first where it asks, else run.
    private func run(_ action: ProjectAction, _ terminal: Terminal) {
        if let id = work.runs(host, action) {
            fleet.select(host, id)
        } else if action.asks {
            work.asking = action
        } else {
            work.run(host, folder: terminal.workspaceFolder, action, fleet: fleet)
        }
    }

    private func place(
        _ title: LocalizedStringKey, _ symbol: String, detail: String?, action: @escaping () -> Void
    ) -> some View {
        Button {
            go(action)
        } label: {
            placeLabel(title, symbol, detail: detail)
        }
        .buttonStyle(.plain)
    }

    private func placeLabel(_ title: LocalizedStringKey, _ symbol: String, detail: String?) -> some View {
        HStack(spacing: 12) {
            Image(systemName: symbol).frame(width: 24).foregroundStyle(Ink.secondary)
            Text(title).foregroundStyle(.primary)
            Spacer(minLength: 8)
            if let detail, !detail.isEmpty {
                Text(verbatim: detail).font(.subheadline).foregroundStyle(Ink.secondary).lineLimit(1)
            }
            Image(systemName: "chevron.right").font(.footnote.weight(.semibold)).foregroundStyle(Ink.tertiary)
        }
        .frame(minHeight: 44).contentShape(.rect)
    }
}
