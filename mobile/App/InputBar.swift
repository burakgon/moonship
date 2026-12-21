import MoonshipBridge
import SwiftUI

/// Keep a stable height through a short interruption. When the computer
/// is unavailable, offer a local draft without storing keystrokes.
struct InputBar: View {
    let host: Computer
    let terminal: Terminal
    @Environment(Fleet.self) private var fleet
    @State private var showStatus = false
    @Environment(\.dynamicTypeSize) private var type

    @ViewBuilder
    private var warning: some View {
        if let issue = terminal.inputIssue {
            let title: LocalizedStringKey = issue == .unconfirmed ? "Check the last line" : "Input wasn’t sent"
            let detail: LocalizedStringKey =
                issue == .unconfirmed
                ? "Input may have arrived. Check the terminal." : "Input wasn’t sent"
            Text(title).font(.subheadline.weight(.medium))
                .foregroundStyle(StatusInk.waiting.color)
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityLabel(Text(detail))
                .accessibilityIdentifier("input-status")
        }
    }

    @ViewBuilder
    private var waiting: some View {
        if terminal.pendingOpen != nil {
            Text("Opening workspace").font(.subheadline.weight(.medium))
        } else if host.online && !terminal.raw && !host.checking {
            Button {
                terminal.refreshScreen()
            } label: {
                Label(
                    terminal.needsScreenRefresh ? "Refresh terminal" : "Updating terminal…",
                    systemImage: "arrow.clockwise"
                )
                .font(.subheadline.weight(.medium))
                .lineLimit(2).minimumScaleFactor(0.8)
                .frame(minHeight: 44)
            }.accessibilityIdentifier("refresh-terminal-screen")
                .accessibilityHint("Request a fresh screen without sending keys.")
        } else {
            Button {
                fleet.panel = .connections
            } label: {
                Label(host.checking ? "Checking connection…" : "Waiting for connection", systemImage: "wifi")
                    .font(.subheadline).lineLimit(2).minimumScaleFactor(0.8).frame(minHeight: 44)
            }.accessibilityIdentifier("terminal-connection")
        }
    }

    private var status: some View {
        VStack(alignment: .leading, spacing: 4) {
            if type >= .xLarge { warning }
            HStack(spacing: 8) {
                if terminal.inputRejected {
                    if type < .xLarge { warning }
                    if terminal.inputReady {
                        Button("Resume typing", action: terminal.resumeTyping)
                            .font(.subheadline.weight(.semibold))
                            .lineLimit(1).minimumScaleFactor(0.7)
                            .buttonStyle(.bordered).frame(minHeight: 44).layoutPriority(1)
                            .accessibilityIdentifier("resume-typing")
                    } else if terminal.needsScreenRefresh {
                        Button("Refresh terminal", systemImage: "arrow.clockwise") {
                            terminal.refreshScreen()
                        }.labelStyle(.iconOnly).buttonStyle(IconAction())
                            .accessibilityIdentifier("refresh-terminal-screen")
                    }
                } else {
                    waiting
                }
                Spacer(minLength: 0)
                Button("Compose", systemImage: "square.and.pencil") {
                    terminal.inputIssue = nil
                    terminal.keyboard = false
                    fleet.panel = .compose(host.id, terminal.id)
                }.labelStyle(.iconOnly).buttonStyle(IconAction()).accessibilityIdentifier("compose")
                if terminal.keyboard {
                    Button("Hide keyboard", systemImage: "keyboard.chevron.compact.down") {
                        terminal.keyboard = false
                    }.labelStyle(.iconOnly).buttonStyle(IconAction()).accessibilityIdentifier("keyboard")
                }
            }
        }
        .padding(.horizontal, 12).padding(.vertical, 5)
        .frame(minHeight: 54).background(.bar)
    }

    var body: some View {
        Group {
            if terminal.inputRejected || (showStatus || terminal.needsScreenRefresh) && !terminal.canType {
                status
            } else {
                KeyStrip(terminal: terminal, session: terminal.keyBarSession)
                    .disabled(!terminal.canType)
            }
        }
        .task(id: terminal.canType) {
            showStatus = false
            guard !terminal.canType else { return }
            try? await Task.sleep(for: .milliseconds(450))
            if !Task.isCancelled { showStatus = true }
        }
    }
}
