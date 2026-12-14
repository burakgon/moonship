import MoonshipBridge
import SwiftUI

/// Bind the source and all access choices to the same visible terminal.
/// Even canonically equivalent folder names can be different on Linux.
struct AgentTabSelection {
    let target: InboxTarget
    let terminal: TerminalID
    let identity: ObjectIdentifier
    let folder: String
    private(set) var chosen: AgentSetup.Program?
    var browser = false
    var review = false
    var questions = false
    var command: String {
        "moonship mcp" + (browser ? " --browser" : "") + (review ? " --review" : "")
    }
    private(set) var pending: AgentTab?

    @MainActor init(_ host: Computer, _ terminal: Terminal) {
        target = InboxTarget(host)
        self.terminal = terminal.id
        identity = ObjectIdentifier(terminal)
        folder = terminal.facts.folder
    }

    @MainActor func current(_ fleet: Fleet) -> Bool {
        guard let host = target.resolve(fleet), host === fleet.current, host.selected == terminal,
            let item = host.terminals[terminal], ObjectIdentifier(item) == identity,
            !item.isClosing, folder.hasPrefix("/")
        else { return false }
        return item.facts.folder.utf8.elementsEqual(folder.utf8)
    }

    mutating func choose(_ value: AgentSetup.Program?) {
        guard pending == nil else { return }
        chosen = value
        browser = false
        review = false
        questions = false
    }

    mutating func clear() {
        pending = nil
        choose(nil)
    }

    @MainActor mutating func begin(in fleet: Fleet) -> AgentTab? {
        guard current(fleet), let chosen else { return nil }
        if let pending { return pending }
        let tab = AgentTab(
            parent: terminal, folder: folder, agent: chosen, browser: browser,
            questions: questions && chosen != .opencode, review: review)
        pending = tab
        return tab
    }
    mutating func rejected() { pending = nil }
}

struct AgentTabLink: View {
    let host: Computer
    let terminal: Terminal
    var body: some View {
        NavigationLink {
            NewAgentTab(host: host, terminal: terminal, pushed: true)
        } label: {
            Label("New agent tab", systemImage: "plus.bubble")
        }
        .disabled(!host.canInteract || host.agentOpening != nil || terminal.facts.folder.isEmpty)
        .accessibilityIdentifier("new-agent-tab")
    }
}

/// Keep the reader's last scroll across intermediate window sizes during a fold.
/// Layout changes can briefly show the entire form. Only a new gesture should
/// replace the saved position, including an intentional return to the top.
struct AgentFormScroll {
    struct Layout: Equatable {
        let width: CGFloat
        let height: CGFloat
        let content: CGFloat
        var travel: CGFloat { max(0, content - height) }

        init(width: CGFloat, height: CGFloat, content: CGFloat) {
            self.width = width
            self.height = height
            self.content = content
        }

        init(_ g: ScrollGeometry) {
            self.init(
                width: g.containerSize.width,
                height: g.containerSize.height - g.contentInsets.top - g.contentInsets.bottom,
                content: g.contentSize.height)
        }
    }
    private var progress: CGFloat?

    mutating func remember(y: CGFloat, in layout: Layout) {
        guard y.isFinite, layout.travel > 1 else { return }
        progress = min(1, max(0, y / layout.travel))
    }

    func offset(in layout: Layout) -> CGFloat? {
        guard let progress, layout.width > 0, layout.height > 0, layout.travel > 1 else { return nil }
        return progress * layout.travel
    }
}

struct NewAgentTab: View {
    typealias Program = AgentSetup.Program
    let host: Computer
    let terminal: Terminal
    let pushed: Bool
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.dismiss) private var dismiss
    @Environment(\.scenePhase) private var phase
    @Environment(\.dynamicTypeSize) private var size
    @Environment(\.verticalSizeClass) private var vertical
    @State private var source: AgentTabSelection
    @State private var programs: [Program]?
    @State private var issue: String?
    @State private var reload = UUID()
    @State private var owner: UUID?
    @State private var copied = false
    @State private var stale = false

    init(host: Computer, terminal: Terminal, pushed: Bool) {
        self.host = host
        self.terminal = terminal
        self.pushed = pushed
        _source = State(initialValue: AgentTabSelection(host, terminal))
    }

    private var current: Bool { !stale && source.current(fleet) }
    private var busy: Bool { host.agentOpening != nil }
    private var locked: Bool { busy || !current || source.pending != nil || phase != .active }
    private var scrollAction: Bool { size.isAccessibilitySize || vertical == .compact }
    private var summary: String {
        var items = [String]()
        if source.questions { items.append(String(localized: "Questions")) }
        if source.review { items.append(String(localized: "Git")) }
        if source.browser { items.append(String(localized: "Browser")) }
        return items.isEmpty ? String(localized: "No extra access") : items.joined(separator: " + ")
    }
    private enum Row: Hashable { case destination, programs, questions, review, browser, command, action }
    @State private var scroll = AgentFormScroll()
    @State private var position = ScrollPosition(edge: .top)
    @State private var scrolling = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        VStack(spacing: 0) {
            ScrollView {
                VStack(alignment: .leading, spacing: size.isAccessibilitySize ? 14 : 8) {
                    destination.id(Row.destination)
                    if !current {
                        Label(
                            "The computer or folder changed. Check your tabs before starting again.",
                            systemImage: "exclamationmark.triangle")
                        Button("Go back") { dismiss() }.frame(minHeight: 44)
                    } else if let programs {
                        picker(programs).id(Row.programs).disabled(locked)
                        if let agent = source.chosen, agent != .opencode {
                            permission {
                                grant("Show questions in Inbox", $source.questions, "agent-tab-questions")
                            } note: {
                                questionNote(agent)
                            }.id(Row.questions)
                        }
                        permission {
                            grant("Share Git changes", $source.review, "agent-tab-review")
                        } note: {
                            Text(
                                "Read-only access to this project’s diffs, history, branches and worktree names."
                            )
                        }.id(Row.review)
                        permission {
                            grant("Share browser tools", $source.browser, "agent-tab-browser")
                        } note: {
                            Text("View and control this tab’s pages, including signed-in sites.")
                        }.id(Row.browser)
                        if source.chosen == nil {
                            other.id(Row.command)
                        }
                    } else if issue == nil {
                        ProgressView("Checking installed agents…")
                    }
                    if current && (scrollAction || source.chosen == nil), issue != nil || source.chosen != nil {
                        action.id(Row.action)
                    }
                }
                .padding(.horizontal, 16)
                .padding(.top, 8)
                .padding(.bottom, 16)
                .frame(maxWidth: 660, alignment: .leading)
                .frame(maxWidth: .infinity)
            }
            .scrollPosition($position)
            .scrollBounceBehavior(.basedOnSize)
            .onScrollPhaseChange { old, phase, context in
                scrolling = phase == .interacting || phase == .decelerating || phase == .tracking
                guard phase == .idle, old == .interacting || old == .decelerating else { return }
                let g = context.geometry
                scroll.remember(y: g.contentOffset.y + g.contentInsets.top, in: .init(g))
            }
            .onScrollGeometryChange(for: AgentFormScroll.Layout.self, of: AgentFormScroll.Layout.init) { old, layout in
                guard !scrolling, old.width != layout.width || old.height != layout.height,
                    let y = scroll.offset(in: layout)
                else { return }
                position.scrollTo(y: y)
            }
            if current && !scrollAction && source.chosen != nil {
                Divider()
                action.padding(.vertical, 8).padding(.horizontal)
                    .frame(maxWidth: 660)
            }
        }
        .navigationTitle("New agent tab").navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if !pushed {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Close", systemImage: "xmark") { dismiss() }.keyboardShortcut(.cancelAction)
                }
            }
            ToolbarItem(placement: .primaryAction) {
                Button("Refresh", systemImage: "arrow.clockwise") {
                    issue = nil
                    programs = nil
                    source.clear()
                    copied = false
                    reload = UUID()
                }.disabled(locked)
            }
        }
        .task(id: reload) { await discover(reload) }
        .onChange(of: source.command) { _, _ in copied = false }
        .onChange(of: source.chosen) { _, _ in scroll = AgentFormScroll() }
        .onAppear { owner = UUID() }
        .onDisappear { owner = nil }
        .onChange(of: current) { _, value in
            if !value {
                stale = true
                source.clear()
            }
        }
    }

    private var destination: some View {
        DisclosureGroup {
            Text(verbatim: source.folder).font(.subheadline)
                .textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading).padding(.vertical, 8)
        } label: {
            HStack(spacing: 12) {
                if !size.isAccessibilitySize {
                    Image(systemName: "folder").foregroundStyle(theme.interfaceTint)
                        .accessibilityHidden(true)
                }
                VStack(alignment: .leading, spacing: 2) {
                    Text(verbatim: source.folder.split(separator: "/").last.map(String.init) ?? "/")
                        .font(.headline).lineLimit(2).truncationMode(.middle)
                    Text(verbatim: host.profile.name).font(.subheadline).foregroundStyle(.secondary)
                }.accessibilityElement(children: .combine)
            }.frame(minHeight: 44)
        }.padding(.horizontal, 12).padding(.vertical, 3)
            .background(.quaternary.opacity(0.55), in: .rect(cornerRadius: 16))
            .accessibilityIdentifier("agent-tab-target")
    }

    private func picker(_ programs: [Program]) -> some View {
        VStack(alignment: .leading, spacing: 7) {
            if size.isAccessibilitySize {
                Text("Choose an agent").font(.subheadline.weight(.semibold)).accessibilityAddTraits(.isHeader)
                ForEach(programs) { program in option(program, program.name) }
                option(nil, String(localized: "Other"))
            } else {
                LazyVGrid(
                    columns: [GridItem(.adaptive(minimum: size > .large ? 140 : 104, maximum: 260), spacing: 7)],
                    spacing: 7
                ) {
                    ForEach(programs) { program in option(program, program.name) }
                    option(nil, String(localized: "Other"))
                }
            }
            if programs.isEmpty {
                Text("No supported program was found on this computer.")
                    .font(.footnote).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    private func permission<Control: View, Note: View>(
        @ViewBuilder _ control: () -> Control,
        @ViewBuilder note: () -> Note
    ) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            control().disabled(locked)
            note().font(.footnote).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
        .padding(.horizontal, 12).padding(.bottom, 8)
        .background(.quaternary.opacity(0.55), in: .rect(cornerRadius: 16))
    }

    /// In very large type, wrap at complete argument boundaries. The
    /// clipboard and VoiceOver always use the single-line command.
    private var displayedCommand: String {
        if size.isAccessibilitySize {
            return source.command.split(separator: " ").joined(separator: "\n")
        }
        return source.command
    }

    private var other: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text("Connect with MCP").font(.headline).accessibilityAddTraits(.isHeader)
            Text("Choose stdio. Enter moonship as the command and each following word as a separate argument.")
            HStack(spacing: 8) {
                Text(verbatim: displayedCommand).font(.callout.monospaced())
                    .accessibilityLabel(Text(verbatim: source.command))
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("agent-tab-command")
                Spacer(minLength: 0)
                Button {
                    guard !locked else { return }
                    UIPasteboard.general.setItems(
                        [["public.utf8-plain-text": source.command]],
                        options: [.localOnly: true, .expirationDate: Date().addingTimeInterval(120)])
                    copied = true
                } label: {
                    Label(
                        copied ? String(localized: "Copied") : String(localized: "Copy command"),
                        systemImage: copied ? "checkmark" : "doc.on.doc"
                    )
                    .labelStyle(.iconOnly).frame(width: 44, height: 44).contentShape(.rect)
                }.disabled(locked)
                    .accessibilityIdentifier("agent-tab-copy")
            }.padding(.leading, 12)
                .background(.quaternary.opacity(0.55), in: .rect(cornerRadius: 14))
            Text("Start your client in a Moonship terminal. If you save this command, these options apply each time.")
        }.font(.subheadline).fixedSize(horizontal: false, vertical: true)
    }

    @ViewBuilder private func questionNote(_ agent: Program) -> some View {
        switch agent {
        case .codex: Text("Codex sends prompts to a local hook. Moonship discards the text.")
        case .pi: Text("Report requests from supported question tools in Pi.")
        case .claude: Text("Answer Claude’s questions in its terminal.")
        case .opencode: EmptyView()
        }
    }

    private func grant(_ title: LocalizedStringKey, _ isOn: Binding<Bool>, _ key: String) -> some View {
        Button {
            withAnimation(reduceMotion ? nil : .snappy(duration: 0.18)) { isOn.wrappedValue.toggle() }
        } label: {
            HStack(spacing: 12) {
                Text(title).fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 0)
                Toggle(title, isOn: .constant(isOn.wrappedValue)).labelsHidden().fixedSize().allowsHitTesting(false)
            }.frame(minHeight: 44).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityRepresentation {
            Toggle(title, isOn: isOn).accessibilityIdentifier(key)
        }
    }

    private func option(_ value: Program?, _ label: String) -> some View {
        Button {
            if source.chosen != value {
                source.choose(value)
                copied = false
                issue = nil
            }
        } label: {
            HStack(spacing: 4) {
                Text(verbatim: label)
                    .font(size.isAccessibilitySize ? .body : .subheadline.weight(.medium))
                    .minimumScaleFactor(size.isAccessibilitySize ? 1 : 0.90)
                    .foregroundStyle(value == source.chosen ? theme.interfaceTint : Color.primary)
                    .fixedSize(horizontal: false, vertical: true).multilineTextAlignment(.leading)
                Spacer(minLength: 0)
                if value == source.chosen {
                    Image(systemName: "checkmark").font(.footnote.bold()).foregroundStyle(theme.interfaceTint)
                        .accessibilityHidden(true)
                }
            }.padding(.horizontal, size.isAccessibilitySize ? 0 : 7)
                .frame(maxWidth: .infinity, minHeight: 46)
                .background {
                    if !size.isAccessibilitySize {
                        RoundedRectangle(cornerRadius: 14, style: .continuous)
                            .fill(
                                value == source.chosen
                                    ? theme.interfaceTint.opacity(0.14) : Color.secondary.opacity(0.11)
                            )
                            .stroke(value == source.chosen ? theme.interfaceTint.opacity(0.65) : .clear, lineWidth: 1)
                    }
                }.contentShape(.rect)
        }.buttonStyle(.plain)
            .accessibilityAddTraits(source.chosen == value ? .isSelected : [])
            .accessibilityIdentifier("agent-tab-\(value?.rawValue ?? "other")")
    }

    private var action: some View {
        VStack(spacing: 7) {
            if let issue {
                Text(verbatim: issue).font(.callout).fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("agent-tab-issue")
            }
            if let program = source.chosen {
                Text(verbatim: host.profile.name + "  ·  " + summary)
                    .font(.footnote).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("agent-tab-summary")
                Button(action: start) {
                    Group {
                        if busy {
                            ProgressView()
                        } else if source.pending != nil {
                            Text("Retry this tab")
                        } else {
                            Text("Open \(program.name)")
                        }
                    }.frame(maxWidth: .infinity, minHeight: 34)
                }.prominentAction().controlSize(.large)
                    .disabled(busy || !current || phase != .active)
                    .accessibilityIdentifier("agent-tab-open")
                    .keyboardShortcut(.defaultAction)
            }
        }
    }

    private func discover(_ id: UUID) async {
        guard current else { return }
        do {
            guard case .text(let raw) = try await host.request(.programs) else { throw BridgeFailure.malformed }
            let list = try AgentTab.installed(raw)
            guard !Task.isCancelled, id == reload, current else { return }
            source.choose(list.first)
            programs = list
        } catch {
            guard !Task.isCancelled, id == reload, current else { return }
            issue = error.localizedDescription
        }
    }

    private func start() {
        guard !busy, phase == .active, let owner, let tab = source.begin(in: fleet) else { return }
        let id = UUID()
        host.agentOpening = id
        issue = nil
        Task { @MainActor in
            defer { if host.agentOpening == id { host.agentOpening = nil } }
            do {
                guard case .opened(let opened) = try await host.request(.agentTab(tab)), opened > 0 else {
                    throw BridgeFailure.malformed
                }
                guard host.agentOpening == id, self.owner == owner, current, phase == .active,
                    source.pending?.key == tab.key
                else { return }
                fleet.panel = nil
                host.selectOpened(opened)
            } catch {
                guard host.agentOpening == id, self.owner == owner, current, source.pending?.key == tab.key else {
                    return
                }
                if case BridgeFailure.remote(let detail) = error {
                    source.rejected()
                    if detail == "malformed request" {
                        issue =
                            tab.review
                            ? String(localized: "Update Moonship on the selected computer to use Git review.")
                            : String(localized: "Update Moonship on this computer to open agent tabs.")
                    } else {
                        issue = String(detail.prefix(256))
                    }
                } else {
                    issue = String(localized: "No confirmation. Retry to check this exact tab.")
                }
            }
        }
    }
}
