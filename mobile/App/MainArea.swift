import MoonshipBridge
import SwiftUI

struct MainArea: View {
    @Environment(\.dynamicTypeSize) private var type
    @Bindable var host: Computer
    let titleAtLeadingEdge: Bool
    var desktop = false
    private var zoom: TerminalZoom { host.overview }
    private var immersive: Bool { host.fullScreen && host.selectedTerminal != nil && !zoom.open }
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(Preferences.self) private var settings

    var body: some View {
        VStack(spacing: 0) {
            if !desktop && !immersive && !zoom.open && host.selectedTerminal != nil {
                WorkspaceTabs(host: host, compact: true)
                Divider()
            }
            if !host.online, let terminal = host.selectedTerminal, !terminal.keepsControls {
                ConnectionBar(host: host)
            }
            if let document = host.activeDocument, let terminal = host.selectedTerminal {
                ProjectEditor(terminal: terminal, host: host, draft: document, inTab: true)
                    .id(document.id)
            } else if let node = host.group, let terminal = host.selectedTerminal {
                if terminal.isFinding { FindBar(terminal: terminal).id(terminal.id) }
                TerminalStage(host: host, zoom: zoom) {
                    VStack(spacing: 0) {
                        Workspace(node: node, host: host)
                            .frame(maxWidth: .infinity, maxHeight: .infinity)
                            .overlay {
                                if let item = host.floatingPreview {
                                    FloatingOverlay(host: host, item: item).id(ObjectIdentifier(item))
                                }
                            }
                            .modifier(TerminalControlsReveal(zoom: zoom))
                        if let message = terminal.clipboard {
                            HStack {
                                Image(systemName: "doc.on.clipboard")
                                Text("Copy text from computer?").font(.subheadline)
                                Spacer()
                                Button("Copy") {
                                    UIPasteboard.general.string = message
                                    terminal.clipboard = nil
                                }
                                Button("Dismiss", systemImage: "xmark") { terminal.clipboard = nil }.labelStyle(
                                    .iconOnly
                                )
                                .buttonStyle(IconAction())
                            }.padding(12).background(.bar)
                        }
                        if terminal.keepsControls && !terminal.isFinding && !terminal.showingChat
                            && (!host.fullScreen || terminal.keyboard || terminal.inputRejected
                                || terminal.showingHistory || terminal.needsScreenRefresh)
                        {
                            InputBar(host: host, terminal: terminal).id(ObjectIdentifier(terminal))
                                .modifier(TerminalControlsReveal(zoom: zoom))
                        }
                    }
                }
            } else {
                ComputerState(host: host)
            }
        }
        .fullScreenSurface(immersive)
        .overlay {
            if immersive, let terminal = host.selectedTerminal, !terminal.drawing {
                ExitTerminalFullScreen(host: host, terminal: terminal)
                    .modifier(TerminalControlsReveal(zoom: zoom))
            }
        }
        .overlay {
            if let terminal = host.selectedTerminal, terminal.drawing {
                GestureOverlay(terminal: terminal).id(terminal.id)
            }
        }
        .background(theme.sheet)
        .navigationTitle("").navigationBarTitleDisplayMode(.inline)
        .toolbar(immersive ? .hidden : .automatic, for: .navigationBar)
        .statusBarHidden(immersive)
        .persistentSystemOverlays(immersive ? .hidden : .automatic)
        .toolbar {
            if zoom.open {
                ToolbarItem(placement: .principal) {
                    Text("Terminals").font(.headline).lineLimit(1).padding(.trailing, titleAtLeadingEdge ? 268 : 0)
                }
                ToolbarItemGroup(placement: .primaryAction) {
                    Button("All terminals", systemImage: "magnifyingglass") {
                        fleet.panel = .overview
                    }.accessibilityIdentifier("zoom-search")
                    if host.online {
                        Button("New terminal", systemImage: "plus") {
                            zoom.interrupt(host: host)
                            fleet.newTerminal(on: host)
                        }.accessibilityIdentifier("zoom-new")
                    }
                    Button("Done", systemImage: "checkmark") {
                        zoom.dismiss(on: host, reduce: reduceMotion)
                    }.accessibilityIdentifier("zoom-done")
                }
            } else if let t = host.selectedTerminal {
                if host.group?.ids.count == 1 && (host.expanded || !t.keepsControls) {
                    ToolbarItem(placement: .topBarLeading) { PaneFullScreenButton(terminal: t, host: host) }
                }
                ToolbarItem(placement: .principal) {
                    let heading = host.projects.heading(for: t.id)
                    let computer = fleet.computerName(host)
                    Button {
                        fleet.panel = .overview
                    } label: {
                        if type.isAccessibilitySize {
                            HStack(spacing: 4) {
                                StatusDot(color: host.online ? host.statusColor : StatusInk.waiting.color)
                                Image(systemName: "rectangle.stack").font(.title3)
                                    .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                            }.frame(minWidth: 44, minHeight: 44).contentShape(.rect)
                        } else {
                            workspaceHeading(heading, fallback: t.facts.displayName, computer: computer)
                        }
                    }.buttonStyle(.plain).padding(.trailing, titleAtLeadingEdge ? 268 : 0).accessibilityIdentifier(
                        "terminal-overview"
                    )
                    .accessibilityLabel(Text(verbatim: t.facts.displayName + ", " + computer))
                    .accessibilityValue(Text(verbatim: heading?.title ?? ""))
                    .accessibilityHint("Terminals")
                    .accessibilityShowsLargeContentViewer {
                        Label(
                            (heading?.title ?? t.facts.displayName) + " · " + computer,
                            systemImage: "rectangle.stack"
                        )
                    }
                }
                ToolbarItemGroup(placement: .primaryAction) {
                    if t.supportsChat {
                        ConversationSwitch(terminal: t)
                    } else if host.profile.mode == .moonship {
                        Button("Agents", systemImage: "bubble.left.and.bubble.right") {
                            fleet.panel = .agents(host.id, t.id)
                        }.accessibilityIdentifier("agents")
                    }
                    if !t.raw {
                        Button("Open file", systemImage: "folder") {
                            t.keyboard = false
                            fleet.panel = .project(host.id, t.id)
                        }
                        .disabled(!host.canInteract)
                        .accessibilityIdentifier("workspace-files")
                    }
                    Button("Terminal options", systemImage: "ellipsis") {
                        t.keyboard = false
                        fleet.panel = .tools(host.id, t.id)
                    }
                    .accessibilityIdentifier("terminal-menu")
                }
            } else {
                ToolbarItem(placement: .primaryAction) {
                    Button("Computers", systemImage: "laptopcomputer") { fleet.panel = .connections }
                }
            }
        }
        .onChange(of: host.selected) { _, _ in host.reconcile() }
        .onAppear { host.reconcile() }
    }

    private func workspaceHeading(_ heading: Projects.Heading?, fallback: String, computer: String) -> some View {
        let location = HStack(spacing: 4) {
            Circle().fill(host.online ? host.statusColor : StatusInk.waiting.color).frame(width: 5, height: 5)
            Text(verbatim: computer).font(.caption2).foregroundStyle(theme.muted)
        }
        // Give the branch its own line. The computer name can be longer
        // than the entire space between Back and the toolbar actions.
        return VStack(alignment: .leading, spacing: 1) {
            HStack(spacing: 4) {
                Text(verbatim: heading?.project ?? fallback).font(.subheadline.weight(.semibold))
                if let heading, !heading.detail.isEmpty { location }
            }
            HStack(spacing: 3) {
                if let heading, !heading.detail.isEmpty {
                    Image(systemName: heading.symbol).imageScale(.small)
                    Text(verbatim: heading.detail)
                } else {
                    location
                }
                Image(systemName: "chevron.down").font(.caption2.weight(.semibold)).imageScale(.small)
            }.font(.caption2).foregroundStyle(theme.muted)
        }
        .foregroundStyle(.primary).lineLimit(1).truncationMode(.middle).minimumScaleFactor(0.85)
        .frame(minWidth: 44, maxWidth: titleAtLeadingEdge ? 148 : 196, minHeight: 44, alignment: .leading)
        .contentShape(.rect)
    }
}

/// One workspace sheet stays on screen when an action opens another tool.
/// Keep everyday destinations visible together even on the cover display.
struct WorkspaceTools: View {
    let host: Computer
    let terminal: Terminal
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var type
    @ScaledMetric(relativeTo: .subheadline) private var target: CGFloat = 66

    private var labelRows: Bool { type.isAccessibilitySize }
    private func tile(_ title: LocalizedStringKey, _ icon: String, accent: Color? = nil) -> some View {
        let layout =
            labelRows
            ? AnyLayout(HStackLayout(spacing: 14))
            : AnyLayout(VStackLayout(spacing: 6))
        return layout {
            if type < .accessibility3 {
                Image(systemName: icon)
                    .font(.body.weight(.medium)).dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                    .foregroundStyle(accent ?? theme.tint)
                    .symbolRenderingMode(.monochrome)
                    .accessibilityHidden(true)
            }
            Text(title)
                .font(labelRows ? .body : .footnote.weight(.medium))
                .foregroundStyle(.primary)
                .fixedSize(horizontal: false, vertical: true)
                .multilineTextAlignment(labelRows ? .leading : .center)
        }
        .padding(.horizontal, labelRows ? 16 : 4).padding(.vertical, labelRows ? 10 : 6)
        .frame(
            maxWidth: .infinity, minHeight: labelRows ? 58 : target, maxHeight: .infinity,
            alignment: labelRows ? .leading : .center
        )
        .contentShape(.rect)
    }

    private func launch(
        _ title: LocalizedStringKey, _ symbol: String, shortcut: String, wide: Bool, action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            HStack(spacing: 8) {
                if !labelRows {
                    Image(systemName: symbol).dynamicTypeSize(...DynamicTypeSize.xxxLarge).accessibilityHidden(true)
                }
                Text(title).font(labelRows ? .body : .subheadline.weight(.semibold)).fixedSize(
                    horizontal: false, vertical: true)
                if wide && !labelRows {
                    Spacer(minLength: 0)
                    Text(verbatim: shortcut).font(.callout).foregroundStyle(theme.muted).accessibilityHidden(true)
                }
            }
            .padding(.horizontal, wide ? 15 : 7).padding(.vertical, 8)
            .frame(maxWidth: .infinity, minHeight: 48, alignment: labelRows ? .leading : .center)
            .background(theme.tint.opacity(0.10), in: .rect(cornerRadius: 10))
            .contentShape(.rect)
        }.accessibilityLabel(title)
    }

    private var paneTools: some View {
        Menu {
            if host.canShowPanes && !host.fullScreen
                && host.layout.rows.contains(where: {
                    $0.ids.contains(terminal.id) && $0.ids.count > 1
                })
            {
                if host.group?.ids.count == 1 {
                    Button("Show all panes", systemImage: "rectangle.split.2x1") {
                        fleet.panel = nil
                        host.presentPane(terminal.id, split: true)
                    }
                } else {
                    Button("Focus this pane", systemImage: "rectangle.inset.filled") {
                        fleet.panel = nil
                        host.presentPane(terminal.id, split: false)
                    }
                }
            }
            Divider()
            TerminalMenu(host: host, id: terminal.id)
        } label: {
            tile("Terminal", "terminal")
        }
        .menuIndicator(.hidden)
        .accessibilityIdentifier("terminal-actions")
    }

    @ViewBuilder private var projectTools: some View {
        if !terminal.raw {
            Button {
                fleet.panel = .board(host.id)
            } label: {
                tile("Board", "rectangle.split.3x1")
            }
            .accessibilityLabel("Workspace board")
            .accessibilityIdentifier("workspace-board")
            Button {
                fleet.panel = .githubTasks(host.id)
            } label: {
                tile("GitHub tasks", "checklist")
            }
            .accessibilityIdentifier("workspace-tasks")
            Button {
                fleet.panel = .bots(host.id)
            } label: {
                tile("Bots", "cpu")
            }
            .accessibilityIdentifier("workspace-bots")
        }
        Button {
            fleet.panel = nil
            fleet.newTerminal(on: host, from: terminal)
        } label: {
            tile("New terminal", "plus.rectangle")
        }
        .accessibilityIdentifier("terminal-new").disabled(!host.canInteract)
        paneTools
        Button {
            fleet.panel = .floating(host.id)
        } label: {
            tile("Floating terminal", "pip")
        }
        .accessibilityIdentifier("floating-picker")
    }

    @ViewBuilder private var fileTools: some View {
        if !terminal.raw {
            Button {
                fleet.panel = .project(host.id, terminal.id)
            } label: {
                tile("Open file", "doc.text.magnifyingglass")
            }.accessibilityIdentifier("project-open")
        }
        Button {
            fleet.panel = .files(host.id, terminal.id)
        } label: {
            tile("Files", "folder")
        }
        Button {
            fleet.panel = .changes(host.id, terminal.id)
        } label: {
            tile("Changes", "arrow.triangle.branch")
        }
        Button {
            fleet.panel = .browser(host.id)
        } label: {
            tile("Browser", "globe")
        }
        Button {
            fleet.panel = .servers([host.id])
        } label: {
            tile("Servers", "server.rack")
        }
        .accessibilityLabel("Development servers")
        .accessibilityIdentifier("workspace-servers")
        .disabled(!host.canInspectServices)
        Button {
            fleet.panel = .forwards(host.id)
        } label: {
            tile("Ports", "point.3.connected.trianglepath.dotted")
        }
        .accessibilityLabel("Port forwarding")
        .accessibilityIdentifier("workspace-ports")
    }

    @ViewBuilder private var computerTools: some View {
        Button {
            fleet.panel = .desktop(host.id)
        } label: {
            tile("Remote desktop", "display", accent: StatusInk.finished.color)
        }.accessibilityIdentifier("remote-desktop")
        if terminal.raw {
            Button {
                fleet.panel = .sessions(host.id, nil, nil)
            } label: {
                tile("Sessions and tabs", "rectangle.stack", accent: StatusInk.finished.color)
            }
        } else if host.profile.mode == .moonship && host.profile.route == nil {
            Button {
                fleet.panel = .live(host.id, nil)
            } label: {
                tile("Live screens", "rectangle.on.rectangle", accent: StatusInk.finished.color)
            }.accessibilityIdentifier("live-screens")
        } else {
            Button {
                fleet.panel = .overview
            } label: {
                tile("All terminals", "rectangle.stack", accent: StatusInk.finished.color)
            }
        }
        Button {
            fleet.panel = .simulators(host.id)
        } label: {
            tile("Simulators", "iphone", accent: StatusInk.finished.color)
        }
        Button {
            fleet.panel = .activity
        } label: {
            tile("Activity", "waveform.path")
        }
        .accessibilityIdentifier("activity")
        Button {
            fleet.panel = .connections
        } label: {
            tile("Computers", "laptopcomputer")
        }
        .accessibilityIdentifier("workspace-computers")
        Button {
            fleet.panel = .settings
        } label: {
            tile("Settings", "gearshape")
        }
        .accessibilityIdentifier("terminal-settings")
    }

    // Keep related actions together as the sheet changes from a single
    // VoiceOver group of rows to a grid or a landscape strip.
    private func toolGroup(_ id: String, columns: Int, @ViewBuilder content: () -> some View) -> some View {
        Group(subviews: content()) { actions in
            Grid(horizontalSpacing: 0, verticalSpacing: 3) {
                ForEach(0..<((actions.count + columns - 1) / columns), id: \.self) { row in
                    if row > 0 {
                        Divider().gridCellUnsizedAxes(.horizontal)
                    }
                    GridRow {
                        ForEach(actions.dropFirst(row * columns).prefix(columns)) { action in
                            action
                        }
                    }
                }
            }
        }
        .background(Color.primary.opacity(theme.isDark ? 0.045 : 0.035), in: .rect(cornerRadius: 13))
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier(id)
    }

    var body: some View {
        GeometryReader { space in
            let wide = space.size.height < 380 && space.size.width >= 640 && type <= .large
            let count = labelRows ? 1 : type > .xLarge ? 2 : wide ? 6 : 3
            ScrollView {
                VStack(spacing: 10) {
                    if !wide {
                        let context =
                            labelRows
                            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4))
                            : AnyLayout(HStackLayout())
                        context {
                            Label(fleet.computerName(host), systemImage: "laptopcomputer")
                            if !labelRows { Spacer(minLength: 0) }
                            if let row = host.projects.row(for: terminal.id) {
                                Label(ReviewSource.visible(host.projects.projectName(row)), systemImage: "folder")
                            }
                        }
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .font(.subheadline.weight(.medium)).foregroundStyle(.secondary)
                        .lineLimit(labelRows ? nil : 1).truncationMode(.middle)
                        .padding(.horizontal, 4)
                    }
                    let top =
                        labelRows || type > .xLarge || space.size.width < 334
                        ? AnyLayout(VStackLayout(spacing: 9))
                        : AnyLayout(HStackLayout(spacing: 9))
                    top {
                        launch(
                            "Commands", "magnifyingglass", shortcut: "⇧⌘P", wide: space.size.width > 560 || terminal.raw
                        ) {
                            fleet.panel = .commands
                        }.accessibilityIdentifier("workspace-commands")
                        if !terminal.raw {
                            launch("Workspaces", "square.stack.3d.up", shortcut: "⌥⌘J", wide: space.size.width > 560) {
                                fleet.panel = .workspaces(host.id, terminal.id)
                            }.accessibilityIdentifier("workspace-list")
                        }
                    }
                    VStack(spacing: wide ? 8 : 14) {
                        toolGroup("workspace-project-tools", columns: count) { projectTools }
                        toolGroup("workspace-file-tools", columns: count) { fileTools }
                        toolGroup("workspace-computer-tools", columns: count) { computerTools }
                    }
                }
                .buttonStyle(.plain)
                .padding(.horizontal, 14).padding(.vertical, 12)
                .frame(maxWidth: wide ? 890 : 590, minHeight: space.size.height, alignment: .top)
                .frame(maxWidth: .infinity)
            }
            .scrollBounceBehavior(.basedOnSize)
        }
        .sheetTitle("Workspace tools")
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Button("Close terminal", systemImage: "trash", role: .destructive) {
                    fleet.panel = .close(host.id, terminal.id)
                }.disabled(!host.canInteract || terminal.isClosing)
                    .accessibilityValue(Text(verbatim: terminal.facts.displayName)).accessibilityIdentifier(
                        "tools-close-terminal")
            }
        }
        .presentationDetents([.large])
    }
}

/// Keep a stable height through a short interruption. When the computer
/// is unavailable, offer a local draft without storing keystrokes.
private struct InputBar: View {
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

struct ConnectionBar: View {
    let host: Computer
    @Environment(Fleet.self) private var fleet
    var body: some View {
        Button {
            if host.state == .login { fleet.panel = .login(host.id) } else { fleet.panel = .connections }
        } label: {
            HStack {
                StatusDot(color: host.statusColor)
                Text(host.statusLabel)
                Spacer()
                Image(systemName: "chevron.right")
            }.font(.subheadline).foregroundStyle(.primary).padding(.horizontal, 12).frame(minHeight: 44).contentShape(
                .rect)
        }
        .accessibilityHint("Shows connection details")
    }
}

struct ComputerState: View {
    let host: Computer
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    var body: some View {
        ZStack {
            Horizon()
            ScrollView {
                VStack(spacing: 14) {
                    MoonMark().frame(width: 116)
                    Text(verbatim: host.profile.name).font(.title2.weight(.bold))
                        .multilineTextAlignment(.center).lineLimit(2)
                    HStack(spacing: 5) {
                        StatusDot(color: host.statusColor)
                        Text(host.statusLabel).foregroundStyle(theme.muted)
                    }.font(.subheadline)
                    switch host.state {
                    case .verify(let key):
                        Verification(host: host, key: key)
                    case .dialing: ProgressView()
                    case .online:
                        if host.profile.mode == .moonship && (!fleet.expanded || fleet.visibility == .detailOnly),
                            let catalog = host.projects.catalog
                        {
                            if catalog.workspaces.isEmpty {
                                Button("Add project", systemImage: "folder.badge.plus") {
                                    fleet.panel = .addProject(host.id)
                                }
                            } else {
                                Button("Projects", systemImage: "folder") {
                                    if fleet.expanded {
                                        fleet.visibility = .all
                                    } else {
                                        fleet.compactColumn = .sidebar
                                    }
                                }
                                .accessibilityIdentifier("empty-projects")
                                .accessibilityValue(Text(verbatim: host.profile.name))
                            }
                        }
                        Button("New terminal", systemImage: "plus") { host.openDefault() }
                            .prominentAction()
                            .accessibilityIdentifier("first-terminal")
                        if host.profile.mode == .moonship {
                            Button("Restore saved layout") { host.perform(.restore) }
                        } else {
                            Button("Sessions and tabs") { fleet.panel = .sessions(host.id, nil, nil) }
                        }
                    case .login:
                        Button("Sign in with SSH") { fleet.panel = .login(host.id) }.prominentAction()
                    case .replaced:
                        Text("The computer restarted. Select its new terminals before typing.").foregroundStyle(
                            theme.muted)
                        Button("Review new terminals") { host.resumeNewKeeper() }.prominentAction()
                    case .idle, .suspended, .stopped:
                        if case .stopped(let error) = host.state {
                            Text(verbatim: error).font(.footnote).foregroundStyle(theme.muted).textSelection(.enabled)
                        }
                        Button("Connect") { fleet.connect(host) }.prominentAction()
                        Button("Edit computer") { fleet.panel = .computer(host.id) }
                    }
                }
                .controlSize(.large).multilineTextAlignment(.center).padding(28)
                .frame(maxWidth: 386).frame(maxWidth: .infinity)
            }.defaultScrollAnchor(.center, for: .alignment).scrollBounceBehavior(.basedOnSize)
        }
    }
}

struct PaneGroup: View {
    @Environment(Preferences.self) private var preferences
    let node: Pane
    let host: Computer
    let multiple: Bool
    @Environment(\.theme) private var theme

    var body: some View {
        switch node {
        case .terminal(let id):
            if let terminal = host.terminals[id] {
                PaneView(terminal: terminal, host: host, multiple: multiple)
                    // A single slot keeps the input responder through
                    // pane changes, including a page turn with the keyboard up.
                    .id(multiple ? id : nil)
            }
        case .split(let horizontal, let parts, let weights):
            GeometryReader { geometry in
                let size = geometry.size
                let length = horizontal ? size.width : size.height
                let division = DisplayDivision.active(in: geometry, minimum: PaneFrames.minimum)
                if let compact = CompactPanes(node, in: size, division: division, advance: preferences.type.cellAdvance)
                {
                    CompactPaneGroup(plan: compact, host: host)
                } else {
                    let layout = PaneFrames(
                        horizontal: horizontal, weights: weights, in: size,
                        division: division,
                        advance: preferences.type.cellAdvance)
                    ZStack(alignment: .topLeading) {
                        ForEach(parts.indices, id: \.self) { i in
                            let rect = layout.frames[i]
                            PaneGroup(node: parts[i], host: host, multiple: true)
                                .frame(width: rect.width, height: rect.height)
                                .offset(x: rect.minX, y: rect.minY)
                            if i < layout.handles.count, let id = parts[i].ids.last {
                                let edge = layout.handles[i]
                                SplitHandle(
                                    horizontal: horizontal, host: host, id: id,
                                    share: edge / max(1, length), length: length
                                )
                                .frame(width: horizontal ? 24 : size.width, height: horizontal ? size.height : 24)
                                .offset(x: horizontal ? edge - 12 : 0, y: horizontal ? 0 : edge - 12)
                                .zIndex(1)
                            }
                        }
                    }
                    .frame(width: size.width, height: size.height, alignment: .topLeading)
                    .background(theme.backdrop)
                }
            }
        }
    }
}

/// A drag can start on the narrow divider while the second finger rests
/// on a neighboring grid. The pan sees one touch in its own view, so check
/// the event as well before moving or committing a desktop divider.
struct DividerDrag: UIGestureRecognizerRepresentable {
    let horizontal: Bool
    @Binding var movement: CGFloat
    let commit: (CGFloat) -> Void

    final class Pan: UIPanGestureRecognizer {
        override func canPrevent(_ other: UIGestureRecognizer) -> Bool {
            !(other is UIPinchGestureRecognizer) && super.canPrevent(other)
        }

        private func owns(_ event: UIEvent) -> Bool {
            guard let touches = event.allTouches, touches.count > 1 else { return true }
            state = state == .possible ? .failed : .cancelled
            return false
        }

        override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent) {
            if owns(event) { super.touchesBegan(touches, with: event) }
        }
        override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent) {
            if owns(event) { super.touchesMoved(touches, with: event) }
        }
        override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent) {
            if owns(event) { super.touchesEnded(touches, with: event) }
        }
    }

    func makeUIGestureRecognizer(context: Context) -> UIPanGestureRecognizer {
        let pan = Pan()
        pan.maximumNumberOfTouches = 1
        return pan
    }

    func handleUIGestureRecognizerAction(_ pan: UIPanGestureRecognizer, context: Context) {
        let delta = pan.translation(in: pan.view?.window)
        let distance = horizontal ? delta.x : delta.y
        switch pan.state {
        case .began, .changed: movement = distance
        case .ended:
            movement = 0
            if abs(distance) >= 3 { commit(distance) }
        default: movement = 0
        }
    }
}

struct SplitHandle: View {
    let horizontal: Bool
    let host: Computer
    let id: TerminalID
    let share: Double
    let length: CGFloat
    @State private var movement = CGFloat.zero
    @Environment(\.theme) private var theme

    var body: some View {
        ZStack {
            Color.clear
            Capsule().fill(movement == 0 ? theme.muted.opacity(0.7) : theme.tint)
                .frame(width: horizontal ? 3 : 36, height: horizontal ? 36 : 3)
                .offset(x: horizontal ? movement : 0, y: horizontal ? 0 : movement)
        }
        .contentShape(.rect)
        .gesture(
            DividerDrag(horizontal: horizontal, movement: $movement) { delta in
                divide(at: share + delta / max(1, length))
            }
        )
        .onDisappear { movement = 0 }
        .onTapGesture(count: 2) { host.perform(.balance(id)) }
        .accessibilityElement().accessibilityLabel("Resize split")
        .accessibilityAdjustableAction { direction in divide(at: share + (direction == .increment ? 0.05 : -0.05)) }
    }

    private func divide(at ratio: Double) {
        host.perform(.divide(id, horizontal ? .right : .down, UInt32(max(0.05, min(0.95, ratio)) * 1_000_000)))
    }
}

struct PaneView: View {
    private struct Measured: Equatable {
        let identity: ObjectIdentifier
        let frame: CGRect
    }
    let terminal: Terminal
    let host: Computer
    let multiple: Bool
    @State private var pasted: String?
    @State private var webLink: WebInvitation?
    @Environment(Fleet.self) private var fleet
    @Environment(Preferences.self) private var preferences
    @Environment(\.theme) private var theme
    var active: Bool { host.selected == terminal.id }

    var body: some View {
        VStack(spacing: 0) {
            if multiple {
                HStack(spacing: 0) {
                    Button {
                        host.select(terminal.id)
                    } label: {
                        ViewThatFits(in: .horizontal) {
                            Label(terminal.facts.displayName, systemImage: terminal.facts.glyph).fixedSize()
                            Text(verbatim: terminal.facts.displayName).minimumScaleFactor(0.8).truncationMode(.middle)
                        }.lineLimit(1)
                            .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
                            .contentShape(.rect)
                    }.buttonStyle(.plain)
                        .draggablePane(terminal.id, on: host)
                    PaneFullScreenButton(terminal: terminal, host: host).buttonStyle(IconAction())
                    PaneOptions(terminal: terminal, host: host).equatable()
                }
                .font(.caption.weight(.semibold)).padding(.leading, 10)
                .foregroundStyle(active ? theme.tint : theme.muted)
            }
            if terminal.raw, host.online, let message = terminal.shellIssue {
                HStack {
                    Text(verbatim: message).font(.caption).foregroundStyle(theme.muted)
                    Spacer()
                    if host.shells.targets[terminal.id]?.program == nil {
                        Button("New shell") { host.startShell(terminal.id, create: true) }
                    } else {
                        Button("Attach") { host.startShell(terminal.id, create: false) }
                    }
                }.font(.subheadline).padding(.horizontal, 12).frame(minHeight: 44).background(.bar)
            }
            if terminal.showingChat {
                AgentsView(host: host, terminal: terminal, mode: .tab)
                    .id(ObjectIdentifier(terminal))
            } else {
                grid
            }
        }
        .background(theme.sheet)
        .modifier(PaneDestination(terminal: terminal, host: host))
        .webDestinations($webLink)
        .clipShape(.rect(cornerRadius: multiple ? 16 : 0))
        .onGeometryChange(for: Measured.self) {
            Measured(identity: ObjectIdentifier(terminal), frame: $0.frame(in: .global))
        } action: {
            terminal.outerFrame = $0.frame
        }
        .onChange(of: ObjectIdentifier(terminal)) {
            pasted = nil
            webLink = nil
        }
        .overlay {
            if multiple && active {
                RoundedRectangle(cornerRadius: 16).strokeBorder(theme.tint.opacity(0.65), lineWidth: 1.3)
                    .allowsHitTesting(false)
            }
        }
        .confirmationDialog(
            "Paste multiple lines?", isPresented: Binding(get: { pasted != nil }, set: { if !$0 { pasted = nil } }),
            titleVisibility: .visible, presenting: pasted
        ) { value in
            Button("Paste") { terminal.paste(value) }
            Button("Review") {
                terminal.draft = value
                fleet.panel = .compose(host.id, terminal.id)
            }
        } message: { _ in
            Text("A shell may execute pasted lines immediately.")
        }
    }

    private var grid: some View {
        ZStack(alignment: .bottom) {
            TerminalCanvas(
                terminal: terminal, active: active, type: preferences.type,
                openURL: { url in
                    webLink = WebInvitation(url, host: host, terminal: terminal)
                }, activate: { host.select(terminal.id) }, overview: { fleet.panel = .overview },
                paste: { text in
                    if text.contains(where: \.isNewline) { pasted = text } else { terminal.paste(text) }
                }
            )
            .accessibilityIdentifier("terminal-canvas-\(terminal.id)")
            .onGeometryChange(for: Measured.self) {
                Measured(identity: ObjectIdentifier(terminal), frame: $0.frame(in: .global))
            } action: {
                terminal.paneFrame = $0.frame
            }
            if terminal.selection != nil {
                HStack(spacing: 16) {
                    Button("Copy", systemImage: "doc.on.doc") {
                        if let (a, b) = terminal.selection {
                            UIPasteboard.general.string = terminal.visible?.copy(a, b)
                        }
                        terminal.selection = nil
                    }
                    if let (a, b) = terminal.selection, let text = terminal.visible?.copy(a, b), !text.isEmpty {
                        ShareLink(item: text)
                    }
                    Button("Cancel", systemImage: "xmark") { terminal.selection = nil }.labelStyle(.iconOnly)
                }
                .font(.subheadline).padding(14).glassEffect().padding(.bottom, 8)
            } else if terminal.historyPosition != nil,
                !active || !terminal.canType || terminal.inputRejected || terminal.isFinding
            {
                HStack {
                    Spacer()
                    Button("Live output", systemImage: "arrow.down.to.line") {
                        terminal.bottom()
                    }
                    .labelStyle(.iconOnly).buttonStyle(.glass).controlSize(.large)
                }.padding(8)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

struct FindBar: View {
    @Bindable var terminal: Terminal
    @FocusState private var focused: Bool
    var body: some View {
        HStack(spacing: 4) {
            Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
            TextField("Find", text: $terminal.query)
                .literalInput().focused($focused).onSubmit { terminal.find() }
            if !terminal.query.isEmpty {
                Text(verbatim: terminal.match.map { "\($0.index)/\($0.total)" } ?? "0/0")
                    .monospacedDigit().font(.caption).foregroundStyle(.secondary)
            }
            Button {
                terminal.find()
            } label: {
                ToolIcon(name: "chevron.up", label: "Older")
            }
            Button {
                terminal.find(backwards: false)
            } label: {
                ToolIcon(name: "chevron.down", label: "Newer")
            }
            Button {
                terminal.endFind()
            } label: {
                ToolIcon(name: "xmark", label: "Close find")
            }
        }
        .padding(.horizontal, 10)
        .onChange(of: terminal.query) { _, _ in terminal.find(fresh: true) }
        .onAppear { focused = true }
    }
}
