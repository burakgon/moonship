import SwiftUI

extension Fleet {
    func canTrigger(_ terminal: Terminal) -> Bool {
        started && !finished && !locked && !suspended && showsDetail && currentTerminal === terminal
            && !terminal.drawing && !terminal.isFinding && terminal.canType && terminal.live != nil && notice == nil
            && current?.notice == nil
    }

    /// Never infer permission to send input from a command palette match.
    /// Only a hardware trigger with an explicitly opted-in binding can do so.
    func trigger(_ value: Shortcut, on terminal: Terminal, fromKey: Bool) {
        guard panel == nil, canTrigger(terminal), let current, value.valid,
            Preferences.shared.shortcuts.contains(value)
        else { return }
        if fromKey {
            guard value.digit != nil, !value.conflicts(in: Preferences.shared.shortcuts) else { return }
            if value.runOnKey == true {
                terminal.run(value)
                return
            }
        }
        panel = .reviewShortcut(current.id, terminal.id, value.id)
    }
}

struct ShortcutReview: View {
    let terminal: Terminal
    let value: Shortcut
    @Environment(Fleet.self) private var fleet
    @Environment(\.dismiss) private var dismiss
    @Environment(\.dynamicTypeSize) private var type

    private var ready: Bool {
        fleet.canTrigger(terminal) && Preferences.shared.shortcuts.contains(value) && value.valid
    }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 12) {
                Text(verbatim: value.label).font(.title3.weight(.semibold))
                Label {
                    Text(
                        verbatim: [terminal.host?.profile.name, terminal.facts.displayName].compactMap { $0 }.joined(
                            separator: " · "))
                } icon: {
                    Image(systemName: terminal.facts.glyph)
                }.foregroundStyle(.secondary)
                Text(verbatim: value.description).font(.system(.body, design: .monospaced))
                    .textSelection(.enabled).padding(14).frame(maxWidth: .infinity, alignment: .leading)
                    .background(.quinary, in: .rect(cornerRadius: 16))
                if value.enter { Label("Press Return", systemImage: "return").font(.callout) }
            }.frame(maxWidth: .infinity, alignment: .leading).padding()
        }
        .safeAreaInset(edge: .bottom) {
            Button {
                guard ready else { return }
                if terminal.run(value, source: .shortcut) { dismiss() }
            } label: {
                Label("Send to terminal", systemImage: "arrow.up").frame(maxWidth: .infinity)
            }
            .prominentAction().controlSize(.large).disabled(!ready)
            .accessibilityIdentifier("send-shortcut")
            .padding()
        }
        .modifier(PasteConfirmation(terminal: terminal, source: .shortcut) { dismiss() })
        .sheetTitle("Review shortcut")
        .presentationDetents(type.isAccessibilitySize ? [.large] : [.medium, .large])
    }
}
