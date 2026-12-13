import MoonshipBridge
import SwiftUI

struct AgentSetupView: View {
    let host: Computer
    @Environment(\.theme) private var theme
    @State private var records = [AgentSetup.Status]()
    @State private var issue: String?
    @State private var revision = UUID()
    @State private var selection: AgentSetup.Program?

    var body: some View {
        List {
            Section {
                Label {
                    VStack(alignment: .leading, spacing: 5) {
                        Text(verbatim: host.profile.name).font(.headline)
                        Text("Give an agent Moonship commands and conversation context on this computer.")
                            .font(.subheadline).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    }
                } icon: {
                    Image(systemName: "terminal.fill").foregroundStyle(theme.tint)
                }
                .padding(.vertical, 5)
            }
            Section {
                if let issue {
                    Text(verbatim: issue).foregroundStyle(.secondary)
                    Button("Try again") { revision = UUID() }
                } else if records.isEmpty {
                    ProgressView()
                } else {
                    ForEach(records) { status in
                        Button {
                            selection = status.program
                        } label: {
                            AgentStatusRow(status: status)
                        }
                        .buttonStyle(.plain)
                        .accessibilityIdentifier("setup-" + status.program.rawValue)
                    }
                }
            } footer: {
                Text("Choose an agent to review changes. Moonship won’t install the agent itself.")
            }
        }
        .sheetTitle("Set up agents")
        .navigationDestination(item: $selection) { program in
            if let status = records.first(where: { $0.program == program }) {
                AgentSetupReview(host: host, status: status)
            }
        }
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Button("Refresh", systemImage: "arrow.clockwise") { revision = UUID() }
                    .disabled(!host.canInteract)
            }
        }
        .task(id: revision) {
            guard selection == nil else { return }
            issue = nil
            records = []
            do {
                guard let ssh = host.ssh, host.canInteract else { throw BridgeFailure.disconnected }
                let rows = try await AgentSetup.status(on: ssh)
                if !Task.isCancelled, ssh === host.ssh { records = rows }
            } catch {
                if !Task.isCancelled { issue = error.localizedDescription }
            }
        }
        .onChange(of: selection) { _, next in if next == nil { revision = UUID() } }
        .onChange(of: host.canInteract) { _, _ in revision = UUID() }
        .onChange(of: host.connectionID) { _, _ in revision = UUID() }
    }
}

private struct AgentStatusRow: View {
    let status: AgentSetup.Status

    private var ready: Bool {
        status.skill == .current && (status.hook == .current || status.hook == .unsupported)
    }
    private var needsReview: Bool {
        [status.skill, status.hook].contains { [.outdated, .foreign, .unreadable].contains($0) }
    }
    private var color: Color {
        if needsReview { return StatusInk.waiting.color }
        if ready { return StatusInk.finished.color }
        return status.found ? StatusInk.working.color : .secondary
    }

    var body: some View {
        HStack(spacing: 14) {
            Image(systemName: needsReview ? "exclamationmark.circle" : ready ? "checkmark" : "puzzlepiece.extension")
                .font(.headline).foregroundStyle(color).frame(width: 38, height: 38)
                .background(color.opacity(0.11), in: .rect(cornerRadius: 12))
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 3) {
                Text(verbatim: status.program.name).font(.headline)
                Group {
                    if needsReview {
                        Text("Review integration")
                    } else if ready {
                        Text("Integration ready")
                    } else if status.found {
                        Text("Set up Moonship")
                    } else {
                        Text("Agent not detected")
                    }
                }
                .font(.subheadline).foregroundStyle(.secondary)
            }
            Spacer(minLength: 0)
            Image(systemName: "chevron.right").font(.footnote.weight(.semibold)).foregroundStyle(.tertiary)
        }
        .padding(.vertical, 5).contentShape(.rect).accessibilityElement(children: .combine)
    }
}

private struct AgentSetupReview: View {
    let host: Computer
    let status: AgentSetup.Status
    @Environment(\.scenePhase) private var phase
    @State private var action = AgentSetup.Action.setup
    @State private var plan: AgentSetup.Preview?
    @State private var issue: String?
    @State private var confirming = false
    @State private var result: String?
    @State private var busy = false
    @State private var revision = UUID()
    @State private var attempt: Task<Void, Never>?

    private var connected: Bool { host.canInteract && phase == .active }
    private var canRemove: Bool {
        [status.skill, status.hook].contains { $0 == .current || $0 == .outdated }
    }

    var body: some View {
        List {
            if let result {
                Section {
                    Label("Integration updated", systemImage: "checkmark.circle.fill")
                        .foregroundStyle(StatusInk.finished.color)
                    if !result.isEmpty { Text(verbatim: result).font(.callout) }
                }
            } else {
                if canRemove {
                    Picker("Changes", selection: $action) {
                        Text("Set up").tag(AgentSetup.Action.setup)
                        Text("Remove").tag(AgentSetup.Action.remove)
                    }.pickerStyle(.segmented).disabled(busy)
                }
                Section {
                    if let issue {
                        Text(verbatim: issue).font(.callout)
                        Button("Review again") { reload() }
                    } else if let plan {
                        ForEach(plan.steps) { step in
                            DisclosureGroup {
                                Text(verbatim: step.path).font(.system(.footnote, design: .monospaced))
                                    .textSelection(.enabled)
                            } label: {
                                VStack(alignment: .leading, spacing: 5) {
                                    Text(
                                        step.component == .skill ? LocalizedStringKey("Moonship skill") : "Session hook"
                                    ).font(.headline)
                                    Text(step.change.title).font(.subheadline)
                                        .foregroundStyle(step.change.modifiesFile ? Color.accentColor : Color.secondary)
                                }.padding(.vertical, 4)
                            }
                        }
                    } else {
                        ProgressView()
                    }
                } header: {
                    Text(verbatim: host.profile.name)
                } footer: {
                    VStack(alignment: .leading, spacing: 8) {
                        if !status.found { Text("The agent was not detected. You can prepare its settings now.") }
                        if status.program != .claude { Text("Codex, OpenCode and Pi share this skill file.") }
                        if status.program.hasHook {
                            Text("A hook tells new conversations they are running in Moonship.")
                        }
                    }
                }
                if let plan, plan.steps.contains(where: { $0.change.modifiesFile }) {
                    Section {
                        Button(role: action == .remove ? .destructive : nil) {
                            confirming = true
                        } label: {
                            if busy { ProgressView() } else { Text("Review changes").fontWeight(.semibold) }
                        }
                        .accessibilityIdentifier("review-agent-changes")
                        .disabled(busy || !connected || plan.action != action)
                    }
                }
            }
        }
        .navigationTitle(status.program.name)
        .navigationBarBackButtonHidden(busy)
        .interactiveDismissDisabled(busy)
        .task(id: revision) {
            guard result == nil, !busy else { return }
            do {
                guard connected, let ssh = host.ssh else { throw BridgeFailure.disconnected }
                let steps = try await AgentSetup.preview(status.program, action, on: ssh)
                if connected, host.ssh === ssh, !Task.isCancelled { plan = steps }
            } catch {
                if !Task.isCancelled { issue = error.localizedDescription }
            }
        }
        .onChange(of: action) { _, _ in reload() }
        .onChange(of: host.connectionID) { _, _ in reload() }
        .onChange(of: connected) { _, _ in reload() }
        .onDisappear { attempt?.cancel() }
        .alert("Apply these changes on the computer?", isPresented: $confirming) {
            if let plan, let ssh = host.ssh, !busy, connected, plan.action == action {
                Button(role: action == .remove ? .destructive : nil) {
                    apply(plan, on: ssh)
                } label: {
                    Text(action == .remove ? LocalizedStringKey("Remove integration") : "Set up Moonship")
                }
            }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text(verbatim: status.program.name + " · " + host.profile.name)
        }
    }

    private func reload() {
        confirming = false
        guard !busy, result == nil else { return }
        issue = nil
        plan = nil
        revision = UUID()
    }

    private func apply(_ preview: AgentSetup.Preview, on ssh: SSHSession) {
        guard !busy, connected else { return }
        busy = true
        let connection = host.connectionID
        attempt = Task {
            defer { busy = false }
            do {
                let notes = try await preview.apply(on: ssh) {
                    !Task.isCancelled && connected && ssh === host.ssh && host.connectionID == connection
                }
                if !Task.isCancelled { result = notes }
            } catch {
                plan = nil
                issue = String(localized: "Check the files before trying again.") + "\n" + error.localizedDescription
            }
        }
    }
}

extension AgentSetup.Change {
    fileprivate var title: LocalizedStringKey {
        switch self {
        case .add: "Add hook"
        case .create: "Create file"
        case .update: "Update file"
        case .remove: "Remove integration"
        case .unchanged: "Up to date"
        case .missing: "Not installed"
        case .untouched: "Keep your existing file"
        }
    }
}
