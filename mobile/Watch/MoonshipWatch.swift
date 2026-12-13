import SwiftUI

@main
struct MoonshipWatch: App {
    @State private var client = WatchClient()
    @Environment(\.scenePhase) private var phase

    var body: some Scene {
        WindowGroup {
            Group {
                if phase == .active {
                    NavigationStack { WatchActivity(client: client) }.privacySensitive()
                } else {
                    Image(systemName: "moon.stars.fill").font(.title).foregroundStyle(.indigo)
                }
            }.onAppear { client.activate() }
        }
    }
}

extension WatchResult.Status {
    fileprivate var label: LocalizedStringKey {
        switch self {
        case .off: "Enable Apple Watch in Moonship settings on iPhone."
        case .phone: "Open Moonship on iPhone and enable Apple Watch in Settings."
        case .offline: "Connect on your iPhone."
        case .changed: "Conversation changed. Open it again."
        case .busy: "Another reply is in progress."
        case .sent: "Reply sent"
        case .unknown: "Delivery uncertain. Check your iPhone before sending again."
        case .unavailable: "Open this terminal on iPhone for details."
        case .ok: "No activity"
        }
    }
}

extension WristActivity.Phase {
    fileprivate var symbol: String {
        switch self {
        case .waiting: "hand.raised.fill"
        case .working: "waveform"
        case .done: "checkmark.circle.fill"
        case .failed: "exclamationmark.triangle.fill"
        case .idle: "bubble.left"
        }
    }
    fileprivate var color: Color {
        switch self {
        case .waiting: .orange
        case .working: Color(red: 0.67, green: 0.72, blue: 1)
        case .done: .mint
        case .failed: .red
        case .idle: .secondary
        }
    }
    fileprivate var label: LocalizedStringKey {
        switch self {
        case .waiting: "Waiting"
        case .working: "Working"
        case .done: "Done"
        case .failed: "Failed"
        case .idle: "Idle"
        }
    }
}

private struct WatchActivity: View {
    let client: WatchClient
    @State private var result: WatchResult?
    @State private var reload = UUID()

    var body: some View {
        List {
            if let result {
                if result.rows.isEmpty {
                    Text(result.status.label).foregroundStyle(.secondary).listRowBackground(Color.clear)
                }
                ForEach(result.rows) { row in
                    NavigationLink {
                        WatchConversation(client: client, row: row)
                    } label: {
                        HStack(spacing: 9) {
                            Image(systemName: row.phase.symbol).foregroundStyle(row.phase.color)
                                .font(.body).frame(width: 23)
                            VStack(alignment: .leading, spacing: 3) {
                                Text(verbatim: row.label).font(.headline).lineLimit(1)
                                Text(verbatim: row.host).foregroundStyle(.secondary).font(.caption2).lineLimit(1)
                            }
                        }.frame(minHeight: 41)
                    }
                    .accessibilityValue(row.phase.label)
                }
                if result.more { Text("More on iPhone").font(.caption) }
                Button("Refresh", systemImage: "arrow.clockwise") {
                    self.result = nil
                    reload = UUID()
                }
            } else {
                ProgressView().frame(maxWidth: .infinity).listRowBackground(Color.clear)
            }
        }
        .navigationTitle("Moonship")
        .task(id: !client.ready ? "starting" : client.reachable ? reload.uuidString : "waiting-" + reload.uuidString) {
            if !client.ready { return }
            while !Task.isCancelled {
                let value = await client.call(.init(action: .list))
                guard !Task.isCancelled else { return }
                result = value
                guard value.status == .ok else { return }
                do { try await Task.sleep(for: .seconds(12)) } catch { return }
            }
        }
    }
}

private struct WatchConversation: View {
    let client: WatchClient
    let row: WristActivity
    @State private var reply: WatchResult?
    @State private var text = ""
    @State private var sending = false
    @State private var confirming = false
    @State private var reload = UUID()
    @State private var attempt: UUID?
    @State private var outcome: WatchResult.Status?

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 9) {
                if outcome == nil {
                    let state = reply?.detail?.phase ?? row.phase
                    Label(state.label, systemImage: state.symbol).foregroundStyle(state.color).font(.caption)
                }
                if let outcome {
                    Text(outcome.label).font(.headline)
                    if outcome == .sent || outcome == .changed {
                        Button("Refresh", systemImage: "arrow.clockwise") {
                            self.outcome = nil
                            reload = UUID()
                            reply = nil
                        }
                    }
                } else if let detail = reply?.detail {
                    if !detail.message.isEmpty { Text(verbatim: detail.message).font(.body) }
                    if detail.shortened { Text("Continue reading on iPhone.").foregroundStyle(.secondary) }
                    if detail.action != .readOnly {
                        if detail.action == .clarifyTask {
                            Label("The task can edit files.", systemImage: "pencil").font(.caption).foregroundStyle(
                                .orange)
                        }
                        TextField("Reply", text: $text).accessibilityIdentifier("wrist-message")
                        if text.utf8.count > WatchMessage.textLimit {
                            Text("Shorten your reply.").foregroundStyle(.orange)
                        }
                        Button("Review", systemImage: "arrow.up") { confirming = true }
                            .disabled(!valid || sending).accessibilityIdentifier("wrist-review")
                    } else if !detail.shortened {
                        Button("Refresh", systemImage: "arrow.clockwise") { reload = UUID() }
                    }
                } else if let reply {
                    Text(reply.status.label)
                    Button("Refresh", systemImage: "arrow.clockwise") { reload = UUID() }
                } else {
                    ProgressView().frame(maxWidth: .infinity)
                }
            }.frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal, 6)
        }
        .navigationTitle(row.label)
        .task(id: reload) {
            while !Task.isCancelled {
                let value = await client.call(.init(action: .read, target: row.id))
                guard !Task.isCancelled else { return }
                reply = value
                guard value.detail?.phase == .working else { return }
                do { try await Task.sleep(for: .seconds(4)) } catch { return }
            }
        }
        .sheet(isPresented: $confirming) {
            ScrollView {
                VStack(alignment: .leading, spacing: 10) {
                    Text(verbatim: row.label + " · " + row.host).font(.footnote).foregroundStyle(.secondary)
                    Text(verbatim: text)
                    if reply?.detail?.action == .clarifyTask {
                        Text("Continues a task that can edit files.").foregroundStyle(.orange).font(.caption)
                    }
                    Button(action: send) {
                        if sending { ProgressView() } else { Label("Send reply", systemImage: "arrow.up") }
                    }.tint(Color(red: 0.267, green: 0.294, blue: 0.722)).buttonStyle(.borderedProminent)
                        .disabled(sending || !valid).accessibilityIdentifier("wrist-send")
                    Button("Cancel") { confirming = false }.disabled(sending)
                }
            }.interactiveDismissDisabled(sending)
        }
    }

    private var valid: Bool {
        !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && text.utf8.count <= WatchMessage.textLimit
    }

    private func send() {
        guard valid, !sending, outcome == nil, let detail = reply?.detail, detail.action != .readOnly else { return }
        let key = attempt ?? UUID()
        attempt = key
        sending = true
        let message = WatchMessage(action: .respond, target: row.id, revision: detail.revision, body: text, key: key)
        Task {
            let result = await client.call(message)
            sending = false
            confirming = false
            outcome = result.status
            if result.status == .sent {
                text = ""
                attempt = nil
            }
            if result.status == .changed { attempt = nil }
        }
    }
}
