import MoonshipBridge
import SwiftUI

struct DeskButton: View {
    let title: LocalizedStringKey
    let symbol: String
    let id: String
    var selected = false
    var action: () -> Void

    var body: some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.system(size: 16, weight: .medium))
                .foregroundStyle(selected ? .primary : .secondary)
                .frame(width: 33, height: 33)
                .background(selected ? Color.primary.opacity(0.1) : .clear, in: .rect(cornerRadius: 8))
                .frame(width: 44, height: 44).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(title)
        .accessibilityIdentifier(id)
        .accessibilityAddTraits(selected ? .isSelected : [])
        .accessibilityShowsLargeContentViewer { Label(title, systemImage: symbol) }
        .help(title)
        .hoverEffect(.highlight)
    }
}
struct WorkspaceTabs: View {
    let host: Computer
    var compact = false
    var offerInspector = false
    var showInspector: () -> Void = {}
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    private struct Tab: Identifiable {
        let id: TerminalID
        let target: TerminalID
        let split: Bool
    }
    private struct FileTab: Identifiable {
        let terminal: Terminal
        let draft: ProjectDraft
        var id: UUID { draft.id }
    }

    private var order: [TerminalID] { host.projects.row(for: host.selected)?.terminals ?? host.layout.ordered }

    private var files: [FileTab] {
        order.flatMap { id -> [FileTab] in
            guard let terminal = host.terminals[id] else { return [] }
            return terminal.projectDrafts.reversed().compactMap {
                $0.inTab ? FileTab(terminal: terminal, draft: $0) : nil
            }
        }
    }

    /// Group split panes only where they have their own visible headers.
    /// On a phone or in a zoomed pane, every terminal needs its own tab.
    private var tabs: [Tab] {
        let ordered = order
        guard host.canShowPanes, !host.zoomed else {
            return ordered.map { Tab(id: $0, target: $0, split: false) }
        }
        let members = Set(ordered)
        var byPane = [TerminalID: Tab]()
        for row in host.layout.rows {
            let ids = row.ids.filter { members.contains($0) }
            guard let first = ids.first else { continue }
            let target = host.selected.flatMap { ids.contains($0) ? $0 : nil } ?? first
            let tab = Tab(id: first, target: target, split: ids.count > 1)
            for id in ids { byPane[id] = tab }
        }
        return ordered.compactMap { id in
            guard let tab = byPane[id] else { return Tab(id: id, target: id, split: false) }
            return tab.id == id ? tab : nil
        }
    }

    @ViewBuilder private func tab(_ item: Tab) -> some View {
        if let terminal = host.terminals[item.target] {
            let selected = host.activeDocument == nil && host.selected == item.target
            let facts = terminal.facts
            let title = facts.displayName
            // Visible panes already carry their own titles. Keep the
            // selected name on the tab when the split is zoomed or hidden.
            let panes = selected && item.split ? host.group?.ids.count ?? 0 : 0
            HStack(spacing: 0) {
                Button {
                    guard host.terminals[item.target] === terminal else { return }
                    fleet.select(host, item.target)
                } label: {
                    HStack(spacing: compact ? 5 : 7) {
                        Image(systemName: item.split ? "rectangle.split.2x1" : facts.glyph)
                            .foregroundStyle(
                                facts.attentionStatus.isEmpty ? (selected ? theme.tint : .secondary) : facts.accent)
                        if panes > 1 {
                            Text(panes, format: .number).monospacedDigit()
                        } else {
                            Text(verbatim: title).lineLimit(1).truncationMode(facts.conversation ? .tail : .middle)
                                .frame(maxWidth: compact ? (facts.conversation ? 138 : 104) : 164)
                        }
                    }
                    .font((compact ? Font.footnote : .subheadline).weight(selected ? .semibold : .regular))
                    .foregroundStyle(selected ? Color.primary : theme.muted)
                    .padding(.leading, compact ? 8 : 11).padding(.trailing, selected ? 0 : 10)
                    .frame(minWidth: panes > 1 ? 44 : 64, minHeight: 44).contentShape(.rect)
                }
                .accessibilityIdentifier("workspace-tab-\(item.id)")
                .accessibilityLabel(panes > 1 ? Text("\(panes) panes") : Text(verbatim: title))
                .accessibilityValue(
                    Text(
                        verbatim: [panes > 1 ? facts.displayName : "", fleet.computerName(host), facts.subtitle]
                            .filter { !$0.isEmpty }.joined(separator: " · "))
                )
                .accessibilityAddTraits(selected ? .isSelected : [])
                .buttonStyle(.plain)
                .contextMenu { TerminalMenu(host: host, id: terminal.id) }
                .draggablePane(terminal.id, on: host)
                if selected && host.online {
                    Button {
                        terminal.keyboard = false
                        fleet.panel = .close(host.id, terminal.id)
                    } label: {
                        Image(systemName: "xmark").font(.system(size: 11, weight: .semibold))
                            .foregroundStyle(.secondary).frame(width: 44, height: 44).contentShape(.rect)
                    }
                    .disabled(!host.canInteract || terminal.isClosing)
                    .buttonStyle(.plain)
                    .accessibilityIdentifier("active-close-terminal")
                    .accessibilityLabel("Close terminal")
                    .accessibilityValue(Text(verbatim: facts.displayName))
                }
            }
            .background(selected ? theme.sheet : Color.clear, ignoresSafeAreaEdges: [])
            .overlay(alignment: .bottom) {
                if selected { Rectangle().fill(theme.tint).frame(height: 2) }
            }
        }
    }

    private func fileTab(_ item: FileTab) -> some View {
        let selected = host.activeDocument === item.draft
        let name = (item.draft.file.path as NSString).lastPathComponent
        return HStack(spacing: 0) {
            Button {
                host.showDocument(item.draft, in: item.terminal)
            } label: {
                HStack(spacing: 6) {
                    Image(systemName: item.draft.changed ? "pencil.circle.fill" : "doc.text")
                        .foregroundStyle(selected || item.draft.changed ? theme.tint : theme.muted)
                    Text(verbatim: ReviewSource.visible(name)).lineLimit(1).truncationMode(.middle)
                        .frame(maxWidth: compact ? 125 : 172)
                }
                .font((compact ? Font.footnote : .subheadline).weight(selected ? .semibold : .regular))
                .foregroundStyle(selected ? Color.primary : theme.muted)
                .padding(.leading, 10).padding(.trailing, selected ? 0 : 10)
                .frame(minWidth: 64, minHeight: 44).contentShape(.rect)
            }
            .accessibilityIdentifier("workspace-file-" + item.draft.file.path)
            .accessibilityLabel(Text(verbatim: ReviewSource.visible(item.draft.file.path)))
            .accessibilityValue(
                Text(
                    verbatim: [
                        fleet.computerName(host), item.terminal.facts.displayName,
                        item.draft.changed ? String(localized: "Unsaved draft") : "",
                    ].filter { !$0.isEmpty }.joined(separator: ", "))
            )
            .accessibilityAddTraits(selected ? .isSelected : [])
            if selected {
                Button {
                    host.closeDocument(item.draft, in: item.terminal)
                } label: {
                    Image(systemName: "xmark").font(.system(size: 11, weight: .semibold))
                        .foregroundStyle(.secondary).frame(width: 44, height: 44).contentShape(.rect)
                }
                .accessibilityIdentifier("close-workspace-file")
                .accessibilityLabel("Close file")
                .accessibilityValue(Text(verbatim: name))
                .accessibilityHint("Unsaved edits stay in Drafts.")
                .disabled(item.draft.busy)
            }
        }
        .buttonStyle(.plain)
        .background(selected ? theme.sheet : Color.clear, ignoresSafeAreaEdges: [])
        .overlay(alignment: .bottom) { if selected { Rectangle().fill(theme.tint).frame(height: 2) } }
    }

    var body: some View {
        HStack(spacing: 0) {
            let items = tabs
            let file = host.activeDocument?.id
            let selected = file == nil ? items.first { $0.target == host.selected }?.id : nil
            ScrollViewReader { reader in
                ScrollView(.horizontal) {
                    HStack(spacing: 0) {
                        ForEach(items) { item in tab(item).id(item.id) }
                        ForEach(files) { item in fileTab(item).id(item.id) }
                    }
                }
                .accessibilityIdentifier("workspace-tabs")
                .scrollIndicators(.hidden)
                .scrollBounceBehavior(.basedOnSize)
                .scrollEdgeEffectHidden(true, for: .all)
                .onChange(of: selected, initial: true) { _, id in
                    if let id { reader.scrollTo(id) }
                }
                .onChange(of: file, initial: true) { _, id in
                    if let id { reader.scrollTo(id) }
                }
            }
            if host.online {
                if host.selectedTerminal?.pendingOpen != nil {
                    ProgressView().controlSize(.small).frame(width: 44, height: 44)
                        .accessibilityLabel("Opening workspace")
                        .accessibilityIdentifier("terminal-opening")
                } else if let terminal = host.selectedTerminal, !terminal.raw {
                    newTabMenu(terminal)
                } else {
                    DeskButton(title: "New terminal", symbol: "plus", id: "workspace-new-terminal", action: newTerminal)
                        .disabled(!host.canInteract || host.workspaceOpening != nil)
                }
            }
        }
        .frame(height: 44)
    }

    private func newTabMenu(_ terminal: Terminal) -> some View {
        Menu {
            Button("Terminal", systemImage: "terminal", action: newTerminal)
            Button("Browser", systemImage: "globe") { fleet.panel = .browser(host.id) }
        } label: {
            Image(systemName: "plus").frame(width: 44, height: 44)
        }
        .buttonStyle(.plain).menuIndicator(.hidden)
        .accessibilityLabel("New tab")
        .accessibilityIdentifier("workspace-new-terminal")
        .disabled(!host.canInteract || terminal.isClosing || host.workspaceOpening != nil)
    }

    private func newTerminal() {
        fleet.newTerminal(on: host)
    }
}
