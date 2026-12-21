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

/// Keep the three controls mounted during rotation. Moving the editor or the
/// attachment picker between branches would interrupt text entry or an upload.
private struct DraftLayout: Layout {
    let inline: Bool

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        proposal.replacingUnspecifiedDimensions(by: CGSize(width: 340, height: 320))
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        guard subviews.count == 3 else { return }
        let header = subviews[0]
        let editor = subviews[1]
        let controls = subviews[2]
        let gap: CGFloat = inline ? 5 : 10
        let actionsWidth = inline ? min(bounds.width * 0.61, controls.sizeThatFits(.unspecified).width) : bounds.width
        let actionsSize = controls.sizeThatFits(.init(width: actionsWidth, height: nil))
        let headerWidth = inline ? max(0, bounds.width - actionsWidth - 10) : bounds.width
        let headerHeight = header.sizeThatFits(.init(width: headerWidth, height: nil)).height
        let bar = inline ? max(headerHeight, actionsSize.height) : headerHeight
        header.place(
            at: CGPoint(x: bounds.minX, y: bounds.minY + (bar - headerHeight) / 2),
            proposal: .init(width: headerWidth, height: headerHeight))
        let actionsY = inline ? bounds.minY + (bar - actionsSize.height) / 2 : bounds.maxY - actionsSize.height
        controls.place(
            at: CGPoint(x: bounds.maxX - actionsWidth, y: actionsY),
            proposal: .init(width: actionsWidth, height: actionsSize.height))
        let top = bounds.minY + bar + gap
        let bottom = inline ? bounds.maxY : actionsY - gap
        editor.place(
            at: CGPoint(x: bounds.minX, y: top),
            proposal: .init(width: bounds.width, height: max(0, bottom - top)))
    }
}

/// Keep both actions legible and the same size as a draft becomes sendable.
private struct DraftButton: ButtonStyle {
    @Environment(\.isEnabled) private var enabled
    @Environment(\.theme) private var theme
    let send: Bool
    let inline: Bool

    func makeBody(configuration: Configuration) -> some View {
        let ink = enabled ? (send ? Color.white : theme.tint) : theme.muted
        configuration.label
            .font(.body.weight(send ? .semibold : .medium))
            .foregroundStyle(ink)
            .padding(.horizontal, inline ? 10 : 16)
            .frame(minWidth: 44, minHeight: inline ? 44 : 48)
            .background {
                if enabled {
                    Capsule().fill(send ? Color.commandAccent : theme.tint.opacity(0.13))
                } else {
                    Capsule().strokeBorder(theme.muted.opacity(0.3))
                }
            }
            .contentShape(.capsule)
            .opacity(configuration.isPressed ? 0.65 : enabled ? 1 : 0.82)
    }
}

struct Composer: View {
    @Environment(\.dynamicTypeSize) private var type
    @Bindable var terminal: Terminal
    @Environment(\.theme) private var theme
    @State private var uploading = false
    @Environment(\.dismiss) private var dismiss
    @FocusState private var focused: Bool
    var body: some View {
        GeometryReader { space in
            let inline = space.size.height < 248 && space.size.width >= 455
            DraftLayout(inline: inline) {
                HStack(spacing: 8) {
                    Button("Close", systemImage: "xmark") { dismiss() }
                        .labelStyle(.iconOnly).buttonStyle(IconAction()).glassEffect()
                        .keyboardShortcut(.cancelAction)
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Compose").font(.headline).accessibilityAddTraits(.isHeader)
                        Text(verbatim: terminal.facts.displayName)
                            .font(.subheadline).foregroundStyle(theme.muted)
                            .lineLimit(1).truncationMode(.middle)
                    }
                    .dynamicTypeSize(...DynamicTypeSize.xxLarge)
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
                TextEditor(text: $terminal.draft).font(.body).literalInput().focused($focused)
                    .scrollContentBackground(.hidden)
                    .overlay(alignment: .topLeading) {
                        if terminal.draft.isEmpty {
                            ViewThatFits(in: .vertical) {
                                Text("Write a command or paste text").fixedSize(horizontal: false, vertical: true)
                                Text("Command").lineLimit(1).minimumScaleFactor(0.75)
                            }
                            .foregroundStyle(theme.muted)
                            .padding(.horizontal, 5).padding(.vertical, 8)
                            .allowsHitTesting(false).accessibilityHidden(true)
                        }
                    }
                    .padding(.horizontal, 10).padding(.vertical, inline ? 1 : 10).background(
                        .primary.opacity(0.065), in: .rect(cornerRadius: 18)
                    )
                    .overlay {
                        RoundedRectangle(cornerRadius: 18).strokeBorder(theme.tint.opacity(focused ? 0.38 : 0.1))
                            .allowsHitTesting(false)
                    }
                    .accessibilityLabel("Message").accessibilityIdentifier("compose-message")
                HStack(spacing: 8) {
                    if let host = terminal.host {
                        DraftAttachmentButton(host: host, terminal: terminal, busy: $uploading) { reference in
                            terminal.draft = reference.appending(to: terminal.draft)
                            focused = true
                        }
                    }
                    if !type.isAccessibilitySize && !inline {
                        Text(verbatim: "\(terminal.draft.count)").font(.caption.monospacedDigit()).foregroundStyle(
                            .secondary
                        ).lineLimit(1)
                    }
                    Spacer(minLength: 0)
                    Button {
                        commit(false)
                    } label: {
                        ViewThatFits(in: .horizontal) {
                            Text("Insert").fixedSize()
                            Image(systemName: "text.insert").accessibilityLabel("Insert").frame(
                                minWidth: 28, minHeight: 36)
                        }
                    }.buttonStyle(DraftButton(send: false, inline: inline))
                        .accessibilityIdentifier("insert-command")
                        .accessibilityHint("Paste into the terminal without pressing Return.")
                        .disabled(uploading || terminal.draft.isEmpty || !terminal.canType)
                    Button {
                        commit(true)
                    } label: {
                        ViewThatFits(in: .horizontal) {
                            Label("Send", systemImage: "arrow.up").fixedSize()
                            Image(systemName: "arrow.up").accessibilityLabel("Send").frame(minWidth: 28, minHeight: 36)
                        }
                    }.buttonStyle(DraftButton(send: true, inline: inline))
                        .accessibilityHint("Paste into the terminal and press Return.")
                        .keyboardShortcut(.return, modifiers: .command).accessibilityIdentifier("send-command")
                        .disabled(uploading || terminal.draft.isEmpty || !terminal.canType)
                }
                .dynamicTypeSize(...DynamicTypeSize.xxLarge)
            }
            .padding(.horizontal, 14).padding(.top, inline ? 6 : 19).padding(.bottom, inline ? 4 : 9)
        }
        .onAppear { focused = true }
        .onDisappear { terminal.recovery.flush() }
        .presentationDetents(type.isAccessibilitySize ? [.large] : [.medium, .large])
        .modifier(PasteConfirmation(terminal: terminal, source: .draft, sent: sent))
    }
    private func commit(_ enter: Bool) {
        if terminal.paste(terminal.draft, enter: enter, source: .draft) { sent() }
    }
    private func sent() {
        terminal.draft = ""
        dismiss()
    }
}
