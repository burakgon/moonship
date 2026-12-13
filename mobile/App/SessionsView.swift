import MoonshipBridge
import SwiftUI

struct SessionsView: View {
    let host: Computer
    let beside: TerminalID?
    let side: Side?
    @Environment(\.dismiss) private var dismiss
    @State private var tool: Multiplexer
    @State private var names = [String]()
    @State private var tabs = [Multiplexer.Tab]()
    @State private var name = ""
    @State private var loading = false
    @State private var failure: String?
    @State private var issue: String?
    @State private var revision = UUID()

    init(host: Computer, beside: TerminalID?, side: Side?) {
        self.host = host
        self.beside = beside
        self.side = side
        let focused = host.selected.flatMap { host.shells.targets[$0] }
        _tool = State(initialValue: focused?.program ?? host.profile.mode.multiplexer ?? .tmux)
    }

    private var current: ShellLayout.Target? {
        guard beside == nil, let id = host.selected, let target = host.shells.targets[id],
            target.program == tool
        else { return nil }
        return target
    }

    var body: some View {
        List {
            Section {
                Button(host.profile.usesMosh ? "New Mosh shell" : "New SSH shell", systemImage: "terminal") {
                    open(nil, session: "", create: true)
                }
            }
            Section {
                Picker("Multiplexer", selection: $tool) {
                    ForEach(Multiplexer.allCases) { value in Text(verbatim: value.title).tag(value) }
                }.pickerStyle(.segmented)
            }
            if let current {
                Section {
                    ForEach(tabs) { tab in
                        Button {
                            switchTab(tab, current)
                        } label: {
                            HStack {
                                Text(verbatim: String(tab.index)).font(.caption.monospacedDigit()).foregroundStyle(
                                    .secondary)
                                Text(verbatim: tab.title)
                                Spacer()
                                if tab.active { Image(systemName: "checkmark").accessibilityLabel("Current") }
                            }
                        }
                    }
                    Button("New tab", systemImage: "plus.rectangle") { switchTab(nil, current) }
                } header: {
                    Text(verbatim: current.session)
                }
            }
            Section {
                ForEach(names, id: \.self) { n in
                    Button {
                        open(tool, session: n, create: false)
                    } label: {
                        HStack {
                            Label(n, systemImage: "rectangle.stack")
                            Spacer()
                            if host.shells.duplicate(.init(program: tool, session: n)) != nil {
                                Text("Open").font(.caption).foregroundStyle(.secondary)
                            }
                        }
                    }
                }
                if let failure {
                    Text(verbatim: failure).font(.footnote).foregroundStyle(.secondary)
                    Button("Try again") { revision = UUID() }
                } else if names.isEmpty && !loading {
                    Text("No sessions found").foregroundStyle(.secondary)
                }
            } header: {
                HStack {
                    Text("Sessions")
                    Spacer()
                    if loading { ProgressView().controlSize(.small) }
                }
            }
            Section {
                TextField("Session name", text: $name).literalInput()
                Button("Create or attach", systemImage: "plus") { open(tool, session: name, create: true) }
                    .disabled(!Multiplexer.valid(name))
            } footer: {
                Text(
                    "Named sessions stay on the computer after you close the tab. The selected program must be installed there."
                )
            }
        }
        .disabled(!host.canInteract)
        .sheetTitle(beside == nil ? "Sessions and tabs" : "Open in split")
        .onChange(of: tool) { _, _ in
            names = []
            tabs = []
            revision = UUID()
        }
        .onChange(of: host.canInteract) { _, connected in if connected { revision = UUID() } }
        .task(id: revision) { await reload() }
        .refreshable { await reload() }
        .alert("Sessions", isPresented: Binding(get: { issue != nil }, set: { if !$0 { issue = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(verbatim: issue ?? "")
        }
    }

    private func open(_ program: Multiplexer?, session: String, create: Bool) {
        host.newShell(.init(program: program, session: session), create: create, beside: beside, side: side)
        dismiss()
    }

    private func reload() async {
        guard let session = host.ssh, host.canInteract else { return }
        let token = revision
        let program = tool
        loading = true
        failure = nil
        defer { if token == revision { loading = false } }
        do {
            let result = try await session.sessions(program)
            guard !Task.isCancelled, token == revision, session === host.ssh else { return }
            names = result
            if let current {
                let fresh = try await session.tabs(program, in: current.session)
                if !Task.isCancelled, token == revision, session === host.ssh { tabs = fresh }
            }
        } catch {
            if !Task.isCancelled, token == revision { failure = error.localizedDescription }
        }
    }
    private func switchTab(_ tab: Multiplexer.Tab?, _ target: ShellLayout.Target) {
        guard let session = host.ssh, host.canInteract, let program = target.program else { return }
        Task {
            do {
                try await session.select(tab, program: program, in: target.session)
                if session === host.ssh { dismiss() }
            } catch { issue = error.localizedDescription }
        }
    }
}
