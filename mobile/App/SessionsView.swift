import MoonshipBridge
import SwiftUI

/// What an SSH computer's multiplexer holds: its sessions by name, and the
/// tabs of the session in front.
struct ShellSessions: Equatable {
    var tool: Multiplexer
    var names = [String]()
    /// The session in front, where it is one of `tool`'s, and its tabs.
    var session: String?
    var tabs = [Multiplexer.Tab]()
    var failure: String?
    var loading = false

    /// The session the tab in front is attached to.
    @MainActor static func front(_ host: Computer) -> ShellLayout.Target? {
        guard let id = host.selected, let target = host.shells.targets[id], target.program != nil else { return nil }
        return target
    }

    /// Reads `tool`'s sessions, and the tabs of the one in front where it
    /// is one of them; nil where the computer cannot be asked now.
    @MainActor static func read(_ host: Computer, tool: Multiplexer) async -> ShellSessions? {
        guard let session = host.ssh, host.canInteract else { return nil }
        var read = ShellSessions(tool: tool)
        do {
            read.names = try await session.sessions(tool)
            if let front = front(host), front.program == tool {
                read.tabs = try await session.tabs(tool, in: front.session)
                read.session = front.session
            }
        } catch {
            read.failure = error.localizedDescription
        }
        return session === host.ssh ? read : nil
    }

    /// Brings a tab of `target`'s session to the front; a new one where
    /// `tab` is none.
    @MainActor static func select(_ tab: Multiplexer.Tab?, in target: ShellLayout.Target, on host: Computer)
        async throws
    {
        guard let session = host.ssh, host.canInteract, let program = target.program else { return }
        try await session.select(tab, program: program, in: target.session)
    }
}

/// An SSH computer's sessions in the list: which multiplexer's, each
/// session by its name, and under the one in front its tabs. A press
/// attaches to a session, or brings it to the front where it is open.
struct SessionRows: View {
    let host: Computer
    let read: ShellSessions?
    /// The sessions shown: those what is typed finds.
    let names: [String]
    @Binding var tool: Multiplexer
    /// Something is typed: a session it does not find is no news.
    let searching: Bool
    let size: ListMetrics
    /// How far in they stand.
    let deep: Int
    /// Shells stand above: the sessions stand apart from them.
    var apart = false
    /// Asks the multiplexer again.
    let again: () -> Void
    @Environment(Fleet.self) private var fleet

    var body: some View {
        let read = self.read?.tool == tool ? self.read : nil
        if !searching || !names.isEmpty {
            header(loading: read?.loading ?? true).sessionLine()
        }
        ForEach(names, id: \.self) { name in
            row(name).sessionLine()
            if let read, read.session == name, let front = ShellSessions.front(host), front.session == name {
                ForEach(read.tabs) { tab($0, in: front).sessionLine() }
            }
        }
        if !searching, let read, !read.loading {
            if let failure = read.failure {
                VStack(alignment: .leading, spacing: 4) {
                    Text(verbatim: failure).font(.system(size: size.line)).foregroundStyle(Ink.secondary)
                    Button("Try Again", action: again).buttonStyle(.borderless).font(.system(size: size.line))
                        .foregroundStyle(Brand.blue)
                }
                .padding(.leading, size.start(deep)).padding(.trailing, size.outside + size.inside)
                .padding(.vertical, 6).frame(maxWidth: .infinity, alignment: .leading)
                .sessionLine()
            } else if read.names.isEmpty {
                Text("No sessions found").font(.system(size: size.line)).foregroundStyle(Ink.secondary)
                    .padding(.leading, size.start(deep)).padding(.trailing, size.outside + size.inside)
                    .frame(minHeight: size.short).frame(maxWidth: .infinity, alignment: .leading)
                    .sessionLine()
            }
        }
    }

    /// "Sessions", and the multiplexer whose sessions they are.
    private func header(loading: Bool) -> some View {
        HStack(spacing: 8) {
            HeadingWords("Sessions")
            if loading { ProgressView().controlSize(.small) }
            Spacer(minLength: 0)
            Picker("Multiplexer", selection: $tool) {
                ForEach(Multiplexer.allCases) { value in Text(verbatim: value.title).tag(value) }
            }
            .pickerStyle(.menu).labelsHidden().fixedSize().tint(Ink.secondary)
            .accessibilityIdentifier("sessions-multiplexer")
        }
        // The multiplexer's name ends where the rows' signs end.
        .padding(.leading, size.start(deep)).padding(.trailing, size.outside + size.inside)
        .padding(.top, apart ? 6 + size.between : 12).frame(minHeight: 32)
    }

    private func row(_ name: String) -> some View {
        let open = host.shells.duplicate(.init(program: tool, session: name)) != nil
        return Button {
            host.newShell(.init(program: tool, session: name), create: false)
        } label: {
            HStack(spacing: 0) {
                Image(systemName: "rectangle.stack").font(.system(size: size.mark * 0.85))
                    .foregroundStyle(Ink.secondary)
                    .frame(width: size.column(deep), alignment: deep > 0 ? .leading : .center)
                Text(verbatim: name).font(.system(size: size.name)).lineLimit(1)
                    .padding(.leading, size.gap)
                Spacer(minLength: 8)
                if open {
                    Text(String(localized: "conversation.open", defaultValue: "Open"))
                        .font(.system(size: size.line)).foregroundStyle(Ink.secondary)
                }
            }
            .padding(.leading, size.start(deep)).padding(.trailing, size.outside + size.inside)
            .frame(minHeight: size.single).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .disabled(!host.canInteract)
        .accessibilityValue(
            open ? Text(String(localized: "conversation.open", defaultValue: "Open")) : Text(verbatim: ""))
        .accessibilityIdentifier("session-row-" + name)
    }

    /// One tab of the session in front: its number there, its name, and a
    /// mark on the one in front, under a line down from the session.
    private func tab(_ tab: Multiplexer.Tab, in target: ShellLayout.Target) -> some View {
        Button {
            Task {
                do {
                    try await ShellSessions.select(tab, in: target, on: host)
                    if let id = host.shells.duplicate(target) { fleet.select(host, id) }
                    again()
                } catch {
                    fleet.notice = error.localizedDescription
                }
            }
        } label: {
            HStack(spacing: 8) {
                Text(verbatim: String(tab.index)).font(.system(size: size.line).monospacedDigit())
                    .foregroundStyle(Ink.secondary)
                Text(verbatim: tab.title).font(.system(size: size.helperWords, weight: .medium)).lineLimit(1)
                Spacer(minLength: 8)
                if tab.active {
                    Image(systemName: "checkmark").font(.system(size: size.line, weight: .semibold))
                        .foregroundStyle(Ink.secondary).accessibilityLabel("Current")
                }
            }
            .padding(.leading, size.words(deep)).padding(.trailing, size.outside + size.inside)
            .frame(minHeight: size.helper)
            .background(alignment: .leading) {
                Rectangle().fill(Ink.edge).frame(width: 1.5)
                    .padding(.leading, size.start(deep) + size.column(deep) / 2 - 0.75)
            }
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .disabled(!host.canInteract)
        .accessibilityIdentifier("session-tab-" + tab.id)
    }
}

extension View {
    /// A row of the sessions as the list draws its rows.
    fileprivate func sessionLine() -> some View {
        listRowInsets(EdgeInsets()).listRowSeparator(.hidden).listRowBackground(Color.clear)
    }
}

/// The sessions of an SSH computer and the tabs of the one in front, for
/// the tab's own place; the list has the same in its rows.
struct SessionsView: View {
    let host: Computer
    @Environment(Fleet.self) private var fleet
    @Environment(\.dismiss) private var dismiss
    @State private var tool: Multiplexer
    @State private var read: ShellSessions?
    @State private var issue: String?
    @State private var revision = UUID()

    init(host: Computer) {
        self.host = host
        let focused = host.selected.flatMap { host.shells.targets[$0] }
        _tool = State(initialValue: focused?.program ?? host.profile.mode.multiplexer ?? .tmux)
    }

    private var name: String { fleet.forms[.session(host.id)] ?? "" }
    private var current: ShellLayout.Target? {
        guard let front = ShellSessions.front(host), front.program == tool else { return nil }
        return front
    }

    var body: some View {
        let read = self.read?.tool == tool ? self.read : nil
        List {
            Section {
                Button("New Shell", systemImage: "apple.terminal") { open(nil, session: "", create: true) }
            }
            Section {
                Picker("Multiplexer", selection: $tool) {
                    ForEach(Multiplexer.allCases) { value in Text(verbatim: value.title).tag(value) }
                }.pickerStyle(.segmented)
            }
            if let current, let read, read.session == current.session {
                Section {
                    ForEach(read.tabs) { tab in
                        Button {
                            switchTab(tab, current)
                        } label: {
                            HStack {
                                Text(verbatim: String(tab.index)).font(.caption.monospacedDigit())
                                    .foregroundStyle(Ink.secondary)
                                Text(verbatim: tab.title)
                                Spacer()
                                if tab.active { Image(systemName: "checkmark").accessibilityLabel("Current") }
                            }
                        }
                    }
                    Button("New Tab", systemImage: "plus") { switchTab(nil, current) }
                } header: {
                    CardTitle(Text(verbatim: current.session))
                }
            }
            Section {
                ForEach(read?.names ?? [], id: \.self) { n in
                    Button {
                        open(tool, session: n, create: false)
                    } label: {
                        HStack {
                            Label(n, systemImage: "rectangle.stack")
                            Spacer()
                            if host.shells.duplicate(.init(program: tool, session: n)) != nil {
                                Text(String(localized: "conversation.open", defaultValue: "Open"))
                                    .font(.caption).foregroundStyle(Ink.secondary)
                            }
                        }
                    }
                }
                if let failure = read?.failure {
                    Text(verbatim: failure).font(.footnote).foregroundStyle(Ink.secondary)
                    Button("Try Again") { revision = UUID() }
                } else if let read, read.names.isEmpty, !read.loading {
                    Text("No sessions found").foregroundStyle(Ink.secondary)
                }
            } header: {
                HStack {
                    CardTitle("Sessions")
                    Spacer()
                    if read?.loading ?? true { ProgressView().controlSize(.small) }
                }
            }
            Section {
                TextField(
                    "Session name", text: fleet.forms.binding(.session(host.id)),
                    prompt: Text("Session name").foregroundStyle(Ink.tertiary)
                )
                .literalInput()
                Button("Create or Attach", systemImage: "plus") { open(tool, session: name, create: true) }
                    .disabled(!Multiplexer.valid(name))
            } footer: {
                Text(
                    "Named sessions stay on the computer after you close the tab. The selected program must be installed there."
                )
                .foregroundStyle(Ink.secondary)
            }
        }
        .disabled(!host.canInteract)
        .sheetTitle("Sessions and Tabs") { fleet.forms[.session(host.id)] = nil }
        .onChange(of: tool) { _, _ in revision = UUID() }
        .onChange(of: host.canInteract) { _, connected in if connected { revision = UUID() } }
        .task(id: revision) { await reload() }
        .refreshable { await reload() }
        .alert("That did not work", isPresented: Binding(get: { issue != nil }, set: { if !$0 { issue = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(verbatim: issue ?? "")
        }
    }

    /// Opens a shell or a session as a tab of its own.
    private func open(_ program: Multiplexer?, session: String, create: Bool) {
        fleet.forms[.session(host.id)] = nil
        host.newShell(.init(program: program, session: session), create: create)
        dismiss()
    }

    private func reload() async {
        let token = revision
        if read?.tool != tool { read = ShellSessions(tool: tool) }
        read?.loading = true
        let fresh = await ShellSessions.read(host, tool: tool)
        guard !Task.isCancelled, token == revision else { return }
        if let fresh { read = fresh } else { read?.loading = false }
    }

    private func switchTab(_ tab: Multiplexer.Tab?, _ target: ShellLayout.Target) {
        Task {
            do {
                try await ShellSessions.select(tab, in: target, on: host)
                dismiss()
            } catch { issue = error.localizedDescription }
        }
    }
}
