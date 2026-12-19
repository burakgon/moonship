import MoonshipBridge
import SwiftUI

struct Rename: View {
    let host: Computer
    let id: TerminalID
    @State private var text = ""
    @Environment(\.dismiss) private var dismiss
    @FocusState private var focused: Bool

    var body: some View {
        Form {
            Section {
                TextField("Tab name", text: $text).focused($focused).onSubmit(save)
            } footer: {
                Text("Leave it empty to follow the program title.")
            }
            Button("Save", action: save).disabled(!host.online)
        }
        .sheetTitle("Rename tab")
        .presentationDetents([.medium, .large])
        .onAppear {
            text = host.facts[id]?.name ?? ""
            focused = true
        }
    }

    private func save() {
        host.perform(.rename(id, text))
        dismiss()
    }
}

struct Close: View {
    @Environment(\.dynamicTypeSize) private var type
    @Environment(Fleet.self) private var fleet
    let host: Computer
    let id: TerminalID
    @State private var helpers = [TerminalID]()
    @State private var include = false
    @State private var foreground = ""
    @State private var busy = true
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let drafts = ([id] + (include ? helpers : [])).flatMap { target in
            host.terminals[target]?.projectDrafts.filter(\.retained) ?? []
        }
        Form {
            Section {
                ClosingTab(host: host, id: id).accessibilityIdentifier("closing-terminal-\(id)")
                if host.shells.targets[id]?.program != nil {
                    Label(
                        "This detaches the client. The session stays on the computer.",
                        systemImage: "rectangle.portrait.and.arrow.right")
                } else if busy {
                    Label("Closing this terminal may end running work.", systemImage: "exclamationmark.triangle")
                        .foregroundStyle(StatusInk.waiting.color)
                }
                if !foreground.isEmpty { LabeledContent("Program", value: foreground) }
            }
            if !helpers.isEmpty {
                Section {
                    Toggle("Also close helpers", isOn: $include).toggleStyle(GreenSwitch())
                    if include {
                        ForEach(helpers, id: \.self) { child in ClosingTab(host: host, id: child) }
                    }
                }
            }
            if !drafts.isEmpty {
                Section {
                    Text("Closing will discard local drafts for these files.")
                        .foregroundStyle(StatusInk.waiting.color)
                        .accessibilityIdentifier("closing-file-warning")
                    ForEach(drafts) { draft in
                        Text(verbatim: ReviewSource.visible(draft.file.path))
                            .font(.subheadline.monospaced())
                    }
                }
            }
        }
        .safeAreaInset(edge: .bottom, spacing: 0) {
            Button(role: .destructive) {
                if fleet.prepareClose(host, id: id, helpers: include ? helpers : []) { dismiss() }
            } label: {
                Text("Close tab").fontWeight(.semibold).frame(maxWidth: .infinity, minHeight: 34)
            }
            .buttonStyle(.bordered).controlSize(.large)
            .disabled(!host.canInteract || host.terminals[id] == nil || drafts.contains(where: \.busy))
            .accessibilityIdentifier("confirm-close")
            .padding(.horizontal, 18).padding(.vertical, 8).background(.bar)
        }
        .navigationTitle("Close tab?").navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) {
                Button("Cancel", role: .cancel) { fleet.cancelCloseConfirmation() }
                    .accessibilityIdentifier("cancel-close").keyboardShortcut(.cancelAction)
            }
        }
        .presentationDetents(helpers.isEmpty && !type.isAccessibilitySize ? [.medium, .large] : [.large])
        .task {
            guard host.profile.mode == .moonship else { return }
            var tree: Set<TerminalID> = [id]
            for child in host.layout.ordered {
                if let parent = host.layout.parents[child], tree.contains(parent) {
                    tree.insert(child)
                    helpers.append(child)
                }
            }
            if case .foreground(let name, let running) = try? await host.request(.foreground(id)) {
                foreground = name
                busy = running
            }
        }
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

private struct ClosingTab: View {
    let host: Computer
    let id: TerminalID

    var body: some View {
        let facts = host.facts[id] ?? Facts(id: id)
        Label {
            VStack(alignment: .leading, spacing: 2) {
                Text(verbatim: facts.displayName).lineLimit(2)
                Text(verbatim: host.subtitle(of: id)).font(.caption).foregroundStyle(.secondary).lineLimit(1)
            }
        } icon: {
            Image(systemName: host.glyph(of: id)).foregroundStyle(host.waitsForPlan(id) ? Ink.waiting : facts.accent)
        }
    }
}
