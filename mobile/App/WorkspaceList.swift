import MoonshipBridge
import SwiftUI
import UIKit

extension Computer {
    /// What the list is made from: this computer's workspaces, Terminals and
    /// Sidebar, and what this phone remembers of them.
    var listing: ListComputer {
        var rows: [Projects.Row]
        var plain: (name: String, aside: String)?
        if profile.mode != .moonship {
            rows = [Projects.Row(workspace: nil, folder: profile.name, terminals: layout.ordered)]
            plain = (profile.mode.rawValue, profile.mode.multiplexer != nil ? profile.defaultSession : "")
        } else {
            rows = projects.rows
            if !projects.ungrouped.isEmpty && (projects.failure != nil || projects.catalog != nil) {
                rows.append(Projects.Row(workspace: nil, folder: profile.name, terminals: projects.ungrouped))
            }
        }
        var names = [String: String]()
        var last = [Data: TerminalID]()
        for row in rows {
            names[row.workspace?.root ?? row.folder] = projects.projectName(row)
            last[row.id] = projects.preferred(in: row)
        }
        var titles = [TerminalID: String]()
        for id in layout.profiles.keys { titles[id] = profileTitle(of: id) }
        return ListComputer(
            rows: rows, facts: facts, layout: layout, selected: selected, starts: projects.starts, names: names,
            last: last, user: profile.endpoint.user, plain: plain, profiles: titles, now: clock())
    }

    /// This computer's clock at `date`, where it told how far it is from
    /// this phone's.
    func clock(at date: Date = .now) -> UInt64? {
        clockOffset.map { UInt64(max(0, date.timeIntervalSince1970 + $0)) }
    }

    /// This computer's workspaces, as the list shows them.
    var entries: [ListEntry] { listing.entries(now: clock()) }

    func state(of id: TerminalID) -> WorkspaceState {
        let plan = facts[id].flatMap { $0.attentionStatus == "error" ? layout.list?.plans[id] : nil }
        return ListComputer.state(facts[id], unseen: layout.unseen, plan: plan, now: clock())
    }

    /// Whether a Terminal's conversation waits for its plan: its Status is
    /// the error a reader of before shows, which is no failure.
    func waitsForPlan(_ id: TerminalID) -> Bool { [.plan, .planNeedsYou].contains(state(of: id)) }

    /// A Terminal's sign and how it goes, as a tab and a menu say it.
    func glyph(of id: TerminalID) -> String {
        waitsForPlan(id) ? "clock" : (facts[id] ?? Facts(id: id)).glyph
    }
    func subtitle(of id: TerminalID) -> String {
        waitsForPlan(id) ? says(id) : (facts[id] ?? Facts(id: id)).subtitle
    }

    /// The home folder of the account as `~`, where it can be told.
    func abbreviate(_ path: String) -> String {
        ListComputer(rows: [], facts: [:], layout: Sidebar(), user: profile.endpoint.user).abbreviate(path)
    }

    /// One line of what a Terminal's program or agent says. `words`: the
    /// engine's, for a chat's line, which the engine writes.
    func says(_ id: TerminalID, words: ChatWords = .shared) -> String {
        var listing = ListComputer(
            rows: [], facts: facts, layout: layout, selected: selected, user: profile.endpoint.user, now: clock())
        listing.words = words
        return listing.says(id)
    }

    /// The first letters of a project's name: of its first two words, or the
    /// first two of its only one.
    nonisolated static func letters(_ name: String) -> String {
        let last = name.split(separator: "/").last.map(String.init) ?? name
        let words = last.split { !$0.isLetter && !$0.isNumber }
        guard let first = words.first else { return "·" }
        if words.count > 1, let second = words[1].first {
            return String(first.first!).uppercased() + String(second).uppercased()
        }
        let one = first.first!
        // A wide character fills the tile alone.
        if one.unicodeScalars.contains(where: {
            $0.properties.isEmojiPresentation || $0.value >= 0x1100 && $0.value < 0xD7A4
                || $0.value >= 0x2E80 && $0.value < 0xFFEF
        }) {
            return String(one)
        }
        return String(one).uppercased() + first.dropFirst().prefix(1)
    }

    /// A colour for each project that stays with its name, the next free one
    /// where two would look the same.
    nonisolated static func hues(_ projects: [(root: String, name: String)]) -> [String: Int] {
        var taken = [Int]()
        var found = [String: Int]()
        for (root, name) in projects where found[root] == nil {
            let hash = name.utf8.reduce(UInt32(2_166_136_261)) { ($0 ^ UInt32($1)) &* 16_777_619 }
            let first = Int(hash >> 8) % ProjectHue.count
            let uses = { (hue: Int) in taken.filter { $0 == hue }.count }
            let hue =
                (0..<ProjectHue.count).map { (first + $0) % ProjectHue.count }.min { uses($0) < uses($1) } ?? first
            taken.append(hue)
            found[root] = hue
        }
        return found
    }
}

/// A project's colour, for the letters of its name and the tile under them.
/// The desktop's eight (`theme.rs`), so a project looks the same on both.
enum ProjectHue {
    static let count = 8
    private static let values: [(dark: UInt32, light: UInt32, base: UInt32)] = [
        (0x91b2ff, 0x2452d6, 0x4f7dff), (0xffb86b, 0x9d5600, 0xff9f0a), (0xd7a6ff, 0x764bb8, 0xbf5af2),
        (0x8fe0ff, 0x0b6f96, 0x4cbef0), (0xff9d95, 0xb4342b, 0xff453a), (0x8be3a4, 0x1c7539, 0x30d158),
        (0xff9ccf, 0xb22e6b, 0xff5fa8), (0xeed472, 0x785f00, 0xffcc00),
    ]
    static func ink(_ hue: Int, dark: Bool) -> Color {
        let value = values[hue % count]
        return Color(rgb: dark ? value.dark : value.light)
    }
    static func fill(_ hue: Int, dark: Bool) -> Color {
        Color(rgb: values[hue % count].base).opacity(dark ? 0x2b / 255.0 : 0x22 / 255.0)
    }
    /// The hue of a colour a project chose (0.29): the same eight, in the
    /// same order, as a profile's.
    nonisolated static func index(_ colour: String) -> Int? { AgentProfile.colours.firstIndex(of: colour) }

    /// A project's tile as a picture, for a menu's line, which draws no
    /// view of its own: in its colours, as the list draws it.
    @MainActor static func picture(letters: String, hue: Int, dark: Bool, edge: CGFloat = 22) -> UIImage {
        let tile = ProjectTile(letters: letters, hue: hue, edge: edge)
            .environment(\.colorScheme, dark ? .dark : .light)
        let renderer = ImageRenderer(content: tile)
        renderer.scale = UITraitCollection.current.displayScale
        return (renderer.uiImage ?? UIImage()).withRenderingMode(.alwaysOriginal)
    }
}

struct ProjectTile: View {
    let letters: String
    let hue: Int
    var closed = false
    var edge: CGFloat = 38
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        let dark = scheme == .dark
        Text(verbatim: letters)
            .font(.system(size: edge * 0.4, weight: .semibold)).minimumScaleFactor(0.6).lineLimit(1)
            .foregroundStyle(closed ? Ink.secondary : ProjectHue.ink(hue, dark: dark))
            .frame(width: edge, height: edge)
            .background(closed ? Ink.hover : ProjectHue.fill(hue, dark: dark), in: .rect(cornerRadius: edge * 0.29))
            .accessibilityHidden(true)
    }
}

extension WorkspaceState {
    /// What its sign says to VoiceOver; nothing for one at rest.
    var spoken: String? {
        switch self {
        case .working: String(localized: "Working")
        case .waiting: String(localized: "Waiting for you")
        case .done: String(localized: "Done")
        case .failed: String(localized: "Failed")
        case .plan: String(localized: "Waiting for its plan")
        case .planNeedsYou: String(localized: "Its plan stopped it")
        case .quiet: nil
        }
    }
}

/// The one status icon at the end of a row: a turning ring, a question, a
/// check, or a failure.
struct WorkspaceSignal: View {
    let state: WorkspaceState
    var size: CGFloat = 20
    @Environment(\.accessibilityReduceMotion) private var still

    var body: some View {
        switch state {
        case .working:
            ZStack {
                Circle().stroke(Ink.rule, lineWidth: size * 0.085)
                TimelineView(.animation(paused: still)) { time in
                    let turn = time.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 1.1) / 1.1
                    Circle().trim(from: 0, to: 0.25)
                        .stroke(Ink.working, style: .init(lineWidth: size * 0.085, lineCap: .round))
                        .rotationEffect(.degrees(still ? -90 : turn * 360 - 90))
                }
            }
            .frame(width: size * 0.7, height: size * 0.7).frame(width: size, height: size)
            .accessibilityLabel("Working")
        case .waiting:
            Image(systemName: "questionmark.circle.fill").symbolRenderingMode(.palette)
                .foregroundStyle(.black, Ink.waiting).font(.system(size: size * 0.9))
                .frame(width: size, height: size).accessibilityLabel("Waiting for you")
        case .done:
            Image(systemName: "checkmark.circle").foregroundStyle(Ink.done).font(.system(size: size * 0.9))
                .frame(width: size, height: size).accessibilityLabel("Done")
        case .failed:
            Image(systemName: "exclamationmark.circle").foregroundStyle(Ink.failed).font(.system(size: size * 0.9))
                .frame(width: size, height: size).accessibilityLabel("Failed")
        case .plan, .planNeedsYou:
            // A plan's stop is no failure: a clock, in the warning colour.
            Image(systemName: "clock").foregroundStyle(Ink.waiting).font(.system(size: size * 0.85))
                .frame(width: size, height: size).accessibilityLabel(Text(state.spoken ?? ""))
        case .quiet: EmptyView()
        }
    }
}


/// The list's sizes: on the phone's page, or in the column beside the work
/// (an iPad, an open Duo). Words grow with the person's text size, signs
/// less.
struct ListMetrics {
    let beside: Bool
    /// The person's text size: 1 at the standard one.
    let scale: CGFloat
    var signs: CGFloat { min(scale, 1.5) }
    var heading: CGFloat { (beside ? 36 : 40) * scale }
    var tile: CGFloat { (beside ? 22 : 26) * signs }
    var project: CGFloat { (beside ? 15 : 17) * scale }
    var branch: CGFloat { (beside ? 13 : 14) * scale }
    /// Two lines, as dense as a mail app's.
    var tall: CGFloat { (beside ? 48 : 52) * scale }
    var short: CGFloat { (beside ? 36 : 44) * scale }
    var mark: CGFloat { (beside ? 17 : 20) * signs }
    var name: CGFloat { (beside ? 15 : 16) * scale }
    var line: CGFloat { (beside ? 13 : 14) * scale }
    var age: CGFloat { (beside ? 12 : 13) * scale }
    var sign: CGFloat { (beside ? 18 : 20) * signs }
    var helper: CGFloat { (beside ? 32 : 36) * scale }
    var helperMark: CGFloat { (beside ? 13 : 14) * signs }
    var helperWords: CGFloat { (beside ? 13 : 14) * scale }
    var helperSign: CGFloat { (beside ? 14 : 16) * signs }
    var step: CGFloat { (beside ? 24 : 30) * signs }
    var between: CGFloat { beside ? 4 : 8 }
    /// The column of signs, and the room between it and the words.
    var column: CGFloat { 30 * signs }
    let gap: CGFloat = 12
    let outside: CGFloat = 8
    let inside: CGFloat = 12
}

/// The sign at the start of a row: the agent's maker's mark, in one ink,
/// the app's spark for any other program, or a branch.
struct ListMark: View {
    /// The program the mark goes by: "claude", "codex", "opencode", "pi" or
    /// "agy"; none for the spark.
    let program: String?
    var branch = false
    let size: CGFloat

    var body: some View {
        Group {
            if branch {
                Image(systemName: "arrow.triangle.branch").font(.system(size: size * 0.8))
            } else if let program, UIImage(named: "agent-" + (program == "agy" ? "antigravity" : program)) != nil {
                Image("agent-" + (program == "agy" ? "antigravity" : program)).renderingMode(.template).resizable()
                    .scaledToFit()
            } else if let program, let first = program.first {
                // An agent the app has no mark of: its first letter.
                Text(verbatim: String(first).uppercased())
                    .font(.system(size: size * 0.8, weight: .semibold, design: .rounded))
            } else {
                Image(systemName: "sparkle").font(.system(size: size * 0.75))
            }
        }
        .frame(width: size, height: size).accessibilityHidden(true)
    }
}

/// A Helper's name and what it says, on one line: the name takes the room
/// it needs, and what it says keeps what a long name leaves of the row, at
/// most a bit less than half.
struct HelperLine: Layout {
    let gap: CGFloat

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let sizes = subviews.map { $0.sizeThatFits(.unspecified) }
        let wide = sizes.map(\.width).reduce(0, +) + gap * CGFloat(max(0, sizes.count - 1))
        return CGSize(width: min(proposal.width ?? wide, wide), height: sizes.map(\.height).max() ?? 0)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        guard let name = subviews.first else { return }
        let says = subviews.dropFirst().first.map { $0.sizeThatFits(.unspecified).width + gap } ?? 0
        let room = bounds.width
        let width = min(name.sizeThatFits(.unspecified).width, max(room - says, room * 0.55))
        name.place(
            at: CGPoint(x: bounds.minX, y: bounds.midY), anchor: .leading,
            proposal: ProposedViewSize(width: width, height: bounds.height))
        let x = bounds.minX + width + gap
        subviews.dropFirst().first?.place(
            at: CGPoint(x: x, y: bounds.midY), anchor: .leading,
            proposal: ProposedViewSize(width: max(0, bounds.maxX - x), height: bounds.height))
    }
}

struct WorkspaceList: View {
    /// In the column beside the work, not the phone's page.
    var beside = false
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var type
    @Environment(\.scenePhase) private var phase
    @ScaledMetric(relativeTo: .body) private var scale: CGFloat = 1
    @State private var query = ""
    @FocusState private var searching: Bool
    @State private var renaming: (Computer, ProjectWorkspace)?
    @State private var title = ""
    /// The projects folded on this phone: a line for each, its computer and
    /// its folder there.
    @AppStorage("folded-projects") private var foldedLines = ""
    @State private var seen = false
    /// What the list shows, kept; Done rows hidden or shown at each project's foot.
    @AppStorage("list-filter") private var filterWord = ListShows.all.rawValue
    @AppStorage("list-hide-done") private var hideDone = false
    /// The list said once that a row swipes away (0.31).
    @AppStorage("list-swipe-told") private var swipeTold = false
    /// The Done and Snoozed lines opened on this phone.
    @State private var openedAway: Set<String> = []
    @State private var marking = ListMarking()
    private var filter: ListShows { ListShows(rawValue: filterWord) ?? .all }
    /// Ages go on once a minute while the list is seen.
    @State private var minute = Date.now
    @State private var width: CGFloat = 0

    private var size: ListMetrics { ListMetrics(beside: beside, scale: scale) }
    /// The computers whose plans can be asked now.
    private var plannable: Set<UUID> {
        Set(fleet.computers.filter { $0.canInteract && $0.agentProfiles != nil }.map(\.id))
    }

    /// Run by the UI tests: the arrows that fold are elements of their own
    /// there, and only actions of their headings for VoiceOver.
    private static let testing = ProcessInfo.processInfo.arguments.contains("-MoonshipTestHost")

    private var folded: [UUID: Set<String>] {
        var folded = [UUID: Set<String>]()
        for line in foldedLines.split(separator: "\n") {
            guard let tab = line.firstIndex(of: "\t"), let id = UUID(uuidString: String(line[..<tab])) else { continue }
            folded[id, default: []].insert(String(line[line.index(after: tab)...]))
        }
        return folded
    }

    var body: some View {
        let search = CommandSearch(query)
        let folded = search.isEmpty ? folded : [:]
        let _ = minute
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                head
                ForEach(fleet.computers) { host in
                    let name = fleet.computerName(host)
                    let page = ListPage(
                        host.listing.entries(now: host.clock()), folded: folded[host.id] ?? [], search: search,
                        computer: name, found: { found(host, $0, search) }, put: { host.putAway($0) },
                        opened: openedAway, filter: host.keepsList ? filter : .all, hideDone: hideDone)
                    let talks = conversations(on: host, search)
                    if !page.rows.isEmpty || !talks.isEmpty || search.isEmpty || search.score(name) != nil {
                        // One computer is named by the head; several each by its heading.
                        if fleet.computers.count > 1 || !host.online { heading(host, name: name) }
                        ForEach(page.rows) { row in
                            listed(row, of: page, on: host, folded: folded[host.id]?.contains(page.entries[row.entry].root) == true)
                        }
                        if host.online, host.profile.mode == .moonship, page.entries.isEmpty, search.isEmpty {
                            Button("Open folder…", systemImage: "folder.badge.plus") {
                                fleet.panel = .addProject(host.id)
                            }
                            .font(.subheadline).padding(.horizontal, beside ? 12 : 20).frame(minHeight: 44)
                            // Whoever closed everything yesterday starts here.
                            if host.resumes {
                                Button("Resume a conversation…", systemImage: "clock.arrow.circlepath") {
                                    fleet.panel = .resume(host.id)
                                }
                                .font(.subheadline).padding(.horizontal, beside ? 12 : 20).frame(minHeight: 44)
                            }
                        }
                        if !talks.isEmpty {
                            Text("Conversations").font(.footnote.weight(.semibold)).foregroundStyle(Ink.secondary)
                                .padding(.horizontal, beside ? 12 : 20).padding(.top, 8).frame(minHeight: 28)
                                .accessibilityAddTraits(.isHeader)
                            ForEach(talks, id: \.key) { conversation($0, on: host) }
                        }
                    }
                }
            }
            .padding(.bottom, 12)
        }
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
        .onAppear { seen = true }
        .onDisappear { seen = false }
        // Nothing runs while the list is not seen.
        .task(id: seen && phase == .active) {
            guard seen && phase == .active else { return }
            while !Task.isCancelled {
                minute = .now
                let rest = 60 - Date.now.timeIntervalSince1970.truncatingRemainder(dividingBy: 60)
                try? await Task.sleep(for: .seconds(rest))
            }
        }
        // What each connected computer's plans have left: when the list comes
        // into sight, when the app comes to the front, when a computer
        // connects, and every five minutes while it is seen; never behind.
        .task(id: PlanAsking(seen: seen && phase == .active, computers: plannable)) {
            guard seen && phase == .active else { return }
            while !Task.isCancelled {
                await withDiscardingTaskGroup { group in
                    for host in fleet.computers where host.canInteract && host.agentProfiles != nil {
                        group.addTask { await host.readPlans() }
                    }
                }
                for host in fleet.computers where host.canInteract && host.readsPulls {
                    await marking.readPulls(host)
                }
                try? await Task.sleep(for: .seconds(300))
            }
        }
        .scrollDismissesKeyboard(.interactively)
        .background(theme.backdrop)
        // No large title: the rows have the height. On a short screen no
        // title at all, the computer's heading says where; the bar goes away
        // as the list is read down.
        .navigationTitle("")
        .navigationBarTitleDisplayMode(.inline)
        // The head is the list's own first line (0.31): the computer's name
        // and Filter, in sight on every screen, with no empty bar over them.
        .toolbar(.hidden, for: .navigationBar)
        .toolbarMinimizationBehavior(.onScrollDown, for: .navigationBar)
        // A short screen with a side bar: no bar over the list, its buttons
        // in the first computer's heading.

        .safeAreaInset(edge: .bottom) {
            VStack(spacing: 0) {
                ListSaid(marking: marking)
                if !swipeTold, fleet.computers.contains(where: { !$0.listing.entries(now: $0.clock()).isEmpty }) {
                    Button {
                        swipeTold = true
                    } label: {
                        HStack(spacing: 8) {
                            Image(systemName: "hand.draw")
                            Text("Swipe a row to put it away").frame(maxWidth: .infinity, alignment: .leading)
                            Image(systemName: "xmark").font(.caption.weight(.semibold))
                        }
                        .font(.subheadline).foregroundStyle(Ink.secondary)
                        .padding(.horizontal, beside ? 12 : 20).frame(minHeight: 34).contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    .background(theme.backdrop)
                    .accessibilityHint(Text("Hides this line"))
                    .accessibilityIdentifier("list-swipe-told")
                }
                if filter != .all, fleet.computers.contains(where: \.keepsList) { filterLine }
                searchBar
            }
            .animation(.snappy, value: marking.said?.id)
            .onChange(of: marking.said?.id) { if marking.said != nil { swipeTold = true } }
        }
        .tint(.primary)
        .onChange(of: fleet.searchRequested) { searching = true }
        // The conversations of each computer are read when the search is
        // first used, and again when it is used anew after a minute; a
        // computer that comes while it is used is read as it comes.
        .onChange(of: searching ? fleet.computers.filter(\.resumes).map(\.id) : []) { _, ids in
            for host in fleet.computers where ids.contains(host.id) { host.conversations.freshen(on: host) }
        }
        .alert(
            "Rename workspace", isPresented: Binding(get: { renaming != nil }, set: { if !$0 { renaming = nil } })
        ) {
            TextField("Name", text: $title)
            Button("Rename") {
                guard let (host, item) = renaming else { return }
                let value = title.trimmingCharacters(in: .whitespacesAndNewlines)
                update(host) { try await $0.renameProject(item.id, name: value) }
            }
            .disabled(title.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || title.utf8.count > 512)
            Button("Cancel", role: .cancel) {}
        }
    }

    /// Folds a project on this phone, or shows what is under it again.
    private func fold(_ root: String, on host: Computer) {
        var lines = Set(foldedLines.split(separator: "\n").map(String.init))
        let line = host.id.uuidString + "\t" + root
        if lines.remove(line) == nil { lines.insert(line) }
        foldedLines = lines.sorted().joined(separator: "\n")
    }

    /// Whether what is typed finds a Terminal by its own words, or a file
    /// open in its tab.
    private func found(_ host: Computer, _ id: TerminalID, _ search: CommandSearch) -> Bool {
        guard let t = host.terminals[id] else { return search.score(host.facts[id]?.displayName ?? "") != nil }
        return search.score(t.facts.displayName, t.facts.message) != nil
            || t.projectDrafts.contains { $0.inTab && search.score($0.file.path) != nil }
    }

    /// The newest conversations of a computer that what is typed finds, at
    /// most four. Read quietly: none until they came, and nothing said when
    /// they could not be read.
    private func conversations(on host: Computer, _ search: CommandSearch) -> [Conversation] {
        guard !search.isEmpty, host.resumes, let all = host.conversations.rows else { return [] }
        return Array(ResumeRows.found(all, places: ConversationPlaces(host), query: query).prefix(4))
    }

    /// With no heading of other projects here, each says its project.
    private func conversation(_ talk: Conversation, on host: Computer) -> some View {
        let detail = AgentName.title(talk.agent) + " · " + ConversationPlaces(host).name(of: talk.folder)
        return Button {
            searching = false
            fleet.resume(talk, on: host) { fleet.notice = $0 }
        } label: {
            HStack(spacing: beside ? 10 : 13) {
                Image(systemName: "clock.arrow.circlepath").font(.system(size: beside ? 15 : 17))
                    .foregroundStyle(Ink.secondary).frame(width: beside ? 30 : 38)
                VStack(alignment: .leading, spacing: 2) {
                    Text(verbatim: talk.title).font(.callout.weight(.semibold))
                        .foregroundStyle(talk.elsewhere ? Ink.secondary : .primary)
                    Text(verbatim: detail).font(.subheadline).foregroundStyle(Ink.secondary)
                }
                .lineLimit(type.isAccessibilitySize ? 2 : 1)
                .frame(maxWidth: .infinity, alignment: .leading)
                Group {
                    if talk.terminal != nil {
                        Text(String(localized: "conversation.open", defaultValue: "Open")).foregroundStyle(theme.interfaceTint)
                    } else if talk.running {
                        Text("Running").foregroundStyle(Ink.secondary)
                    } else {
                        Text(verbatim: ConversationAge.words(used: talk.used)).monospacedDigit()
                            .foregroundStyle(Ink.secondary)
                    }
                }
                .font(.footnote).fixedSize()
            }
            .padding(.horizontal, beside ? 8 : 12).frame(minHeight: beside ? 52 : 64).contentShape(.rect)
        }
        .buttonStyle(.plain).padding(.horizontal, 8)
        .disabled(host.workspaceOpening != nil || !host.canInteract)
        .accessibilityLabel(Text(verbatim: talk.title + ", " + detail))
        .accessibilityIdentifier("listed-conversation-" + talk.title)
    }

    private func update(_ host: Computer, action: @escaping (Bridge) async throws -> ProjectCatalog) {
        Task {
            do { try await host.projects.update(on: host, action) } catch { fleet.notice = error.localizedDescription }
        }
    }

    private var searchBar: some View {
        HStack(spacing: 12) {
            HStack(spacing: 9) {
                Image(systemName: "magnifyingglass").font(.system(size: 18)).foregroundStyle(Ink.secondary)
                TextField("Search", text: $query).focused($searching).autocorrectionDisabled()
                    .textInputAutocapitalization(.never).submitLabel(.search)
                    .accessibilityIdentifier("workspace-search")
                if !query.isEmpty {
                    Button("Clear", systemImage: "xmark.circle.fill") { query = "" }.labelStyle(.iconOnly)
                        .foregroundStyle(Ink.secondary)
                }
            }
            .font(.body).padding(.horizontal, 16).frame(minHeight: 48)
            .background(Ink.field, in: .capsule)
            Button {
                if fleet.canStartWorkspace { fleet.startWorkspace() } else { fleet.panel = .connections }
            } label: {
                Label("New", systemImage: "plus").labelStyle(.titleAndIcon)
                    .font(.body.weight(.semibold)).foregroundStyle(Ink.buttonLabel)
                    .padding(.horizontal, 16).frame(height: 48).background(Ink.button, in: .capsule)
            }
            .accessibilityLabel("New workspace").accessibilityIdentifier("new-workspace")
            .keyboardShortcut("n", modifiers: .command)
        }
        .buttonStyle(.plain).padding(.horizontal, beside ? 12 : 20).padding(.top, 8).padding(.bottom, 4)
        .background(theme.backdrop)
    }

    /// The filter's name while it holds, with the way back to All.
    private var filterLine: some View {
        HStack(spacing: 8) {
            Image(systemName: "line.3.horizontal.decrease.circle.fill").foregroundStyle(Ink.working)
            Text(filter.title).font(.subheadline.weight(.semibold))
            Spacer()
            Button("Show All") { filterWord = ListShows.all.rawValue }.font(.subheadline)
                .accessibilityIdentifier("list-filter-all")
        }
        .padding(.horizontal, beside ? 12 : 20).frame(minHeight: 36)
    }

    /// What the list shows: All, Needs You, Working, Archived, and Hide Done.
    private var filterMenu: some View {
        Menu {
            Picker("Show", selection: $filterWord) {
                ForEach(ListShows.allCases) { choice in Text(choice.title).tag(choice.rawValue) }
            }
            Toggle("Hide Done", isOn: $hideDone)
        } label: {
            Label {
                Text(filter == .all ? "Filter" : filter.title)
            } icon: {
                Image(systemName: filter == .all ? "line.3.horizontal.decrease" : "line.3.horizontal.decrease.circle.fill")
            }
            .labelStyle(.titleAndIcon).font(.subheadline.weight(.medium)).foregroundStyle(.primary)
            .frame(minHeight: 34).contentShape(.rect)
        }
        .accessibilityLabel(Text("Filter"))
        .accessibilityValue(Text(filter.title))
        .accessibilityIdentifier("list-filter")
    }

    /// The list's head: the computer's name, its usage rings where there is
    /// one computer, and Filter.
    private var head: some View {
        HStack(spacing: 8) {
            computerMenu
            if fleet.computers.count == 1, let host = fleet.computers.first {
                HeadingRings(host: host, name: fleet.computerName(host))
            }
            Spacer(minLength: 8)
            if fleet.computers.contains(where: \.keepsList) { filterMenu }
            if beside {
                headButton("Hide list", "sidebar.left", "hide-list") { fleet.visibility = .detailOnly }
            }
        }
        .padding(.horizontal, beside ? 12 : 20).frame(minHeight: 44).padding(.top, 4)
    }

    /// The computer in front, by its name: a press chooses another, or
    /// adds one. Its name is never put away to make room.
    private var computerMenu: some View {
        let front = fleet.current ?? fleet.computers.first
        return Menu {
            Picker("Computer", selection: Binding(
                get: { front?.id }, set: { id in if let host = fleet.computers.first(where: { $0.id == id }) { fleet.show(host) } }
            )) {
                ForEach(fleet.computers) { host in Text(verbatim: fleet.computerName(host)).tag(Optional(host.id)) }
            }
            Divider()
            Button("Add a Computer…", systemImage: "plus") { fleet.panel = .pairing }
        } label: {
            HStack(spacing: 6) {
                Text(verbatim: front.map { fleet.computerName($0) } ?? String(localized: "Moonship"))
                    .font(.headline).lineLimit(1)
                if let front {
                    Circle().fill(front.online ? Ink.done : Ink.tertiary).frame(width: 7, height: 7)
                }
                Image(systemName: "chevron.down").font(.caption.weight(.semibold)).foregroundStyle(Ink.secondary)
            }
            .foregroundStyle(.primary).frame(minHeight: 34).contentShape(.rect)
        }
        .accessibilityLabel(Text("Computer"))
        .accessibilityValue(Text(verbatim: front.map { fleet.computerName($0) } ?? ""))
        .accessibilityIdentifier("list-computer")
    }

    private func headButton(
        _ title: LocalizedStringKey, _ image: String, _ id: String, action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            Image(systemName: image).font(.system(size: 17)).foregroundStyle(.primary)
                .frame(width: 36, height: 34).contentShape(.rect)
        }
        .buttonStyle(.plain).accessibilityLabel(Text(title)).accessibilityIdentifier(id)
    }

    /// A computer's name and whether it is connected; at its end, the rings
    /// of what its accounts have left, a button of their own. The first
    /// carries the list's buttons where no bar stands over the list.
    private func heading(_ host: Computer, name: String) -> some View {
        let buttons = fleet.listBarHidden && host.id == fleet.computers.first?.id
        return HStack(spacing: buttons ? 4 : 8) {
            // The name first: the rings and the buttons have their own size.
            title(host, name: name).layoutPriority(1)
            HeadingRings(host: host, name: name)

        }
        .font(.subheadline.weight(.semibold)).foregroundStyle(Ink.secondary)
        .padding(.horizontal, beside ? 12 : 20).frame(minHeight: 32).padding(.top, 8)
    }

    private func title(_ host: Computer, name: String) -> some View {
        HStack(spacing: 8) {
            Text(verbatim: name).lineLimit(1).truncationMode(.middle)
            if host.online {
                Circle().fill(Ink.done).frame(width: 7, height: 7).accessibilityLabel("Connected")
                Spacer(minLength: 0)
            } else {
                Text(host.state == .dialing ? "Connecting" : "Offline").fontWeight(.regular)
                Spacer(minLength: 0)
                if host.state != .dialing {
                    Button("Connect") { fleet.connect(host) }.fontWeight(.semibold).foregroundStyle(theme.tint)
                        .frame(minHeight: 34)
                }
            }
        }
        .frame(minHeight: 34).contentShape(.rect)
        .accessibilityElement(children: .combine).accessibilityAddTraits(.isHeader)
        .contextMenu {
            if host.online, host.profile.mode == .moonship {
                Button("New workspace…", systemImage: "plus") {
                    fleet.panel = .newWorkspace(host.id, host.projects.start())
                }
                Button("Open folder…", systemImage: "folder.badge.plus") { fleet.panel = .addProject(host.id) }
                if host.resumes {
                    Button("Resume a conversation…", systemImage: "clock.arrow.circlepath") {
                        fleet.panel = .resume(host.id)
                    }
                }
            }
            if host.online {
                Button("Disconnect", systemImage: "bolt.horizontal.circle") { host.disconnect() }
            } else {
                Button("Connect", systemImage: "bolt.horizontal") { fleet.connect(host) }
            }
            Button("Computer settings…", systemImage: "gearshape") { fleet.panel = .computer(host.id) }
        }
    }

    @ViewBuilder private func listed(_ row: ListRow, of page: ListPage, on host: Computer, folded: Bool) -> some View {
        let entry = page.entries[row.entry]
        switch row.kind {
        case .project:
            project(row.entry, of: page, on: host, folded: folded).padding(.top, row.entry == 0 ? 0 : size.between)
        case .task: task(entry, row, of: page, on: host)
        case .agent(let n): agent(entry.agents[n], row, of: page, on: host)
        case .helper(let n): helper(entry.helpers[n], row, of: page, on: host)
        case .away(let kind, let count): awayLine(kind, count, row: row)
        }
    }

    /// A project's Done or Snoozed rows, folded into one line with a count.
    private func awayLine(_ kind: PutAway, _ count: Int, row: ListRow) -> some View {
        let open = openedAway.contains(row.id)
        return Button {
            withAnimation(.snappy) {
                if open { openedAway.remove(row.id) } else { openedAway.insert(row.id) }
            }
        } label: {
            HStack(spacing: 8) {
                Image(systemName: kind == .done ? "checkmark.circle" : "moon.zzz")
                    .font(.system(size: 14 * size.signs)).frame(width: size.column)
                Text(kind == .done ? "Done" : "Snoozed").font(.system(size: size.line, weight: .medium))
                Text(verbatim: "\(count)").font(.system(size: size.line)).monospacedDigit()
                Image(systemName: "chevron.right").font(.system(size: 11 * size.signs, weight: .semibold))
                    .rotationEffect(.degrees(open ? 90 : 0))
                Spacer(minLength: 0)
            }
            .foregroundStyle(Ink.secondary)
            .padding(.horizontal, size.inside).frame(minHeight: size.short).contentShape(.rect)
        }
        .buttonStyle(.plain).padding(.horizontal, size.outside)
        .accessibilityValue(open ? Text("Open") : Text("Folded"))
        .accessibilityIdentifier(kind == .done ? "list-done-line" : "list-snoozed-line")
    }

    /// The row the computer marks for a task's workspace or an agent of a
    /// project's own folder.
    private func marked(_ entry: ListEntry, agent: TerminalID? = nil) -> MarkedRow? {
        if let agent { return entry.own ? .terminal(agent) : nil }
        return entry.own ? nil : entry.row.workspace.map { .workspace($0.id.word) }
    }

    /// Whether a row is of what the work beside the list shows: an agent's
    /// or a Helper's for itself, a workspace's for all else there, and a
    /// folded project's for all of it. On the phone's page none is.
    private func inFront(_ row: ListRow, of page: ListPage, on host: Computer, folded: Bool = false) -> Bool {
        guard beside, fleet.expanded, host === fleet.current, let focus = host.selected else { return false }
        let entry = page.entries[row.entry]
        let own = { (entry: ListEntry) in
            entry.helpers.contains { $0.id == focus } || entry.spreads && entry.agents.contains { $0.id == focus }
        }
        switch row.kind {
        case .agent(let n): return entry.agents[n].id == focus
        case .helper(let n): return entry.helpers[n].id == focus
        case .project where folded: return page.project(row.entry).contains { $0.row.terminals.contains(focus) }
        case .project where !entry.own: return false
        default: return !own(entry) && entry.row.terminals.contains(focus)
        }
    }

    /// The soft face under the row open beside the work.
    private func face(_ lit: Bool) -> some View {
        RoundedRectangle(cornerRadius: beside ? 11 : 18).fill(lit ? Ink.focus : .clear)
    }

    /// How a name is cut where it has no room: in its middle where another
    /// one under the project begins alike for so long that both would be
    /// cut to the same text.
    private func cut(_ name: String, shared: Int, room: CGFloat, size: CGFloat, weight: UIFont.Weight) -> Text.TruncationMode {
        guard shared > 0, room > 0 else { return .tail }
        let alike = (String(name.prefix(shared)) + "…") as NSString
        return alike.size(withAttributes: [.font: UIFont.systemFont(ofSize: size, weight: weight)]).width >= room
            ? .middle : .tail
    }

    /// The room a row's name has before its sign, `deep` steps in.
    private func room(_ deep: Int) -> CGFloat {
        width - 2 * (size.outside + size.inside) - CGFloat(deep) * size.step - size.column - size.gap - size.sign - 8
    }

    /// `stopped`: its agent's shell holds it stopped with Ctrl-Z, more than
    /// at rest and no failure, as the window's list has it.
    private func lineInk(_ state: WorkspaceState, failed: Bool = false, stopped: Bool = false) -> Color {
        switch state {
        case .waiting, .planNeedsYou: Ink.waitingText
        case .failed: Ink.failed
        case .quiet: failed ? Ink.failed : stopped ? Ink.secondary : Ink.tertiary
        default: Ink.secondary
        }
    }

    /// A project's heading: its tile, name and branch, and the arrow that
    /// folds what is under it. Folded it says how many agents are there and
    /// the state that asks most.
    private func project(_ first: Int, of page: ListPage, on host: Computer, folded: Bool) -> some View {
        let entry = page.entries[first]
        let folds = page.folds(first)
        let sum = folded ? page.sum(first) : nil
        let branch = entry.own ? entry.aside : ""
        let closed = entry.own && entry.closed && entry.agents.isEmpty
        let name = Text(verbatim: entry.project).font(.system(size: size.project, weight: .semibold))
            .foregroundStyle(closed ? Ink.secondary : .primary)
        let fold = { fold(entry.root, on: host) }
        let foldWord = folded ? String(localized: "Show") : String(localized: "Fold")
        var told = [branch]
        if let sum {
            told += [String(localized: "\(sum.agents) agents"), sum.state.spoken ?? ""]
        }
        return HStack(spacing: 0) {
            Button {
                if !host.online {
                    fleet.connect(host)
                } else if let wants = sum?.wants {
                    fleet.select(host, wants)
                } else if !entry.own {
                    fold()
                } else if entry.row.terminals.isEmpty && entry.row.workspace == nil {
                    fleet.show(host)
                } else {
                    fleet.open(entry.row, on: host)
                }
            } label: {
                HStack(spacing: 0) {
                    ProjectTile(letters: entry.letters, hue: entry.hue, closed: closed, edge: size.tile)
                        .frame(width: size.column)
                    ViewThatFits(in: .horizontal) {
                        HStack(alignment: .firstTextBaseline, spacing: 7) {
                            name.fixedSize()
                            Text(verbatim: branch).font(.system(size: size.branch)).foregroundStyle(Ink.tertiary)
                                .fixedSize()
                        }
                        name
                    }
                    .lineLimit(type.isAccessibilitySize ? 2 : 1)
                    .padding(.leading, size.gap)
                    Spacer(minLength: 8)
                    if let sum {
                        if sum.agents > 0 {
                            Text(verbatim: "\(sum.agents)").font(.system(size: 12 * size.scale, weight: .medium))
                                .monospacedDigit().foregroundStyle(Ink.secondary).padding(.horizontal, 6)
                                .frame(minWidth: 20 * size.signs, minHeight: 18 * size.signs)
                                .background(Ink.chip, in: .capsule).padding(.trailing, 8)
                        }
                        if host.online { WorkspaceSignal(state: sum.state, size: size.sign) }
                    }
                }
                .padding(.leading, size.inside).padding(.trailing, folds ? 0 : size.inside)
                .frame(minHeight: size.heading).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(Text(verbatim: entry.project))
            .accessibilityValue(Text(verbatim: told.filter { !$0.isEmpty }.joined(separator: ", ")))
            .accessibilityIdentifier("workspace-row-" + entry.project)
            .accessibilityActions {
                if folds { Button(foldWord, action: fold) }
                if host.online, entry.own, entry.start == nil { actions(entry, host) }
            }
            .contextMenu {
                if host.online, entry.own, entry.start == nil {
                    actions(entry, host)
                    if folds { Divider() }
                }
                if folds {
                    Button(
                        folded ? String(localized: "Show project") : String(localized: "Fold project"),
                        systemImage: folded ? "chevron.right" : "chevron.down", action: fold)
                }
            }
            if folds {
                Button(action: fold) {
                    Image(systemName: folded ? "chevron.right" : "chevron.down")
                        .font(.system(size: 13 * size.signs, weight: .semibold)).foregroundStyle(Ink.tertiary)
                        .frame(width: 44, height: size.heading).contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(foldWord)
                .accessibilityIdentifier("fold-" + entry.project)
                // For VoiceOver it is an action of the heading.
                .accessibilityHidden(!Self.testing)
            }
        }
        .background(face(inFront(ListRow(kind: .project, entry: first, deep: 0, id: ""), of: page, on: host, folded: folded)))
        .opacity(host.online ? 1 : 0.6)
        .padding(.horizontal, size.outside)
    }

    /// A row under a project: at the left who, at the right how it goes. One
    /// at rest steps back behind those with news.
    private func lines(
        mark: ListMark, name: String, shared: Int, apart: Bool, line: String, age: Int?, state: WorkspaceState,
        ink: Color, deep: Int, online: Bool, pull: PullNote? = nil
    ) -> some View {
        let rests = state == .quiet
        let room = room(deep) - (apart ? 18 : 0)
        let mode = cut(name, shared: shared, room: room, size: size.name, weight: .medium)
        let limit = type.isAccessibilitySize ? 2 : 1
        return VStack(alignment: .leading, spacing: 1) {
            HStack(spacing: 0) {
                mark.foregroundStyle(Ink.secondary).frame(width: size.column)
                HStack(spacing: 5) {
                    Text(verbatim: name).font(.system(size: size.name, weight: .medium))
                        .foregroundStyle(rests ? Ink.secondary : .primary).truncationMode(mode)
                    if apart {
                        Image(systemName: "arrow.triangle.branch").font(.system(size: 12 * size.signs))
                            .foregroundStyle(Ink.tertiary).accessibilityHidden(true)
                    }
                }
                .lineLimit(limit).padding(.leading, size.gap)
                Spacer(minLength: 8)
                if let pull { PullMark(note: pull, size: size.signs) }
                if online { WorkspaceSignal(state: state, size: size.sign) }
            }
            if !line.isEmpty || age != nil {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Text(verbatim: line).font(.system(size: size.line)).foregroundStyle(ink).lineLimit(limit)
                    Spacer(minLength: 0)
                    if let age {
                        Text(verbatim: ConversationAge.words(seconds: age)).font(.system(size: size.age))
                            .monospacedDigit().foregroundStyle(Ink.tertiary).fixedSize()
                    }
                }
                .padding(.leading, size.column + size.gap)
            }
        }
        .padding(.leading, size.inside + CGFloat(deep) * size.step).padding(.trailing, size.inside)
        .frame(minHeight: !line.isEmpty || age != nil ? size.tall : size.short)
    }

    /// What VoiceOver says of a row after its name: how it goes, what it
    /// says, and since when.
    private func told(_ state: WorkspaceState, _ line: String, _ age: Int?) -> Text {
        Text(verbatim: [state.spoken, line, age.map(ConversationAge.spoken(seconds:))].compactMap { $0 }
            .filter { !$0.isEmpty }.joined(separator: ", "))
    }

    /// A workspace made for a task: by its name, with what its one agent
    /// says, or its name over the rows of its agents.
    private func task(_ entry: ListEntry, _ row: ListRow, of page: ListPage, on host: Computer) -> some View {
        let one = entry.one
        let says = entry.says
        let state = entry.spreads ? WorkspaceState.quiet : entry.state
        let line = says ? entry.line : ""
        let age = says ? entry.ago : nil
        return Button {
            guard marking.takesTap() else { return }
            if let start = entry.start {
                if start.failure != nil { fleet.reopen(start, on: host) }
            } else if !host.online {
                fleet.connect(host)
            } else {
                fleet.open(entry.row, on: host)
            }
        } label: {
            lines(
                mark: ListMark(program: one?.mark, branch: one == nil, size: size.mark), name: entry.name, shared: 0,
                apart: one != nil, line: line, age: age, state: state,
                ink: lineInk(state, failed: entry.start?.failure != nil, stopped: says && one?.stopped == true),
                deep: row.deep, online: host.online,
                pull: entry.row.workspace.flatMap { marking.pulls[host.id]?[$0.id.word] }
            )
            .background(face(inFront(row, of: page, on: host)))
            .contentShape(.rect).opacity(host.online ? 1 : 0.6)
        }
        .buttonStyle(.plain).padding(.horizontal, size.outside)
        .accessibilityLabel(Text(verbatim: [
            entry.name, one?.maker ?? "",
            entry.row.workspace.flatMap { marking.pulls[host.id]?[$0.id.word] }.map(PullMark.spoken) ?? "",
        ]
        .filter { !$0.isEmpty }.joined(separator: ", ")))
        .accessibilityValue(told(state, line, age))
        .accessibilityIdentifier("workspace-row-" + entry.name)
        .accessibilityActions { menu(entry, host) }
        .contextMenu { menu(entry, host) }
        .opacity(row.away == nil ? 1 : 0.7)
        .modifier(SwipeMarks(host: host, row: entry.start == nil ? marked(entry) : nil, marking: marking))
    }

    @ViewBuilder private func menu(_ entry: ListEntry, _ host: Computer) -> some View {
        if entry.start == nil, host.online, let row = marked(entry) {
            RowMarkItems(host: host, row: row, marking: marking)
        }
        if entry.start == nil, host.online, host.readsPulls, let workspace = entry.row.workspace,
            let pull = marking.pulls[host.id]?[workspace.id.word], let tab = workspace.terminals.first
        {
            Button {
                fleet.panel = .pull(host.id, tab)
            } label: {
                Label {
                    Text("Pull Request #\(pull.number)")
                    Text(verbatim: PullMark.spoken(pull))
                } icon: {
                    Image(systemName: "arrow.triangle.pull")
                }
            }
        }
        if let start = entry.start {
            if start.failure != nil {
                Button("Try again…", systemImage: "arrow.counterclockwise") { fleet.reopen(start, on: host) }
                Button("Dismiss", systemImage: "xmark", role: .destructive) {
                    host.projects.starts.removeAll { $0 === start }
                }
            }
        } else if host.online {
            actions(entry, host)
        }
    }

    private func agent(_ agent: ListAgent, _ row: ListRow, of page: ListPage, on host: Computer) -> some View {
        let maker = agent.maker
        return Button {
            guard marking.takesTap() else { return }
            if host.online { fleet.select(host, agent.id) } else { fleet.connect(host) }
        } label: {
            lines(
                mark: ListMark(program: agent.mark, size: size.mark), name: agent.name, shared: agent.shared,
                apart: false, line: agent.line, age: agent.ago, state: agent.state,
                ink: lineInk(agent.state, stopped: agent.stopped),
                deep: row.deep, online: host.online
            )
            .background(face(inFront(row, of: page, on: host)))
            .contentShape(.rect).opacity(host.online ? 1 : 0.6)
        }
        .buttonStyle(.plain).padding(.horizontal, size.outside)
        .accessibilityLabel(Text(verbatim: [agent.name, maker == agent.name ? nil : maker].compactMap { $0 }
            .joined(separator: ", ")))
        .accessibilityValue(told(agent.state, agent.line, agent.ago))
        .accessibilityIdentifier("agent-row-\(agent.id)")
        .accessibilityActions {
            if let marked = marked(page.entries[row.entry], agent: agent.id) {
                RowMarkItems(host: host, row: marked, marking: marking)
            }
            if host.terminals[agent.id] != nil { TerminalMenu(host: host, id: agent.id) }
        }
        .contextMenu {
            if host.online, let marked = marked(page.entries[row.entry], agent: agent.id) {
                RowMarkItems(host: host, row: marked, marking: marking)
            }
            if host.online, host.terminals[agent.id] != nil { TerminalMenu(host: host, id: agent.id) }
        }
        .opacity(row.away == nil ? 1 : 0.7)
        .modifier(
            SwipeMarks(host: host, row: marked(page.entries[row.entry], agent: agent.id), marking: marking, archives: false))
    }

    /// A Helper, one line under the agent that opened it.
    private func helper(_ helper: ListHelper, _ row: ListRow, of page: ListPage, on host: Computer) -> some View {
        let deep = CGFloat(row.deep)
        return Button {
            if host.online { fleet.select(host, helper.id) } else { fleet.connect(host) }
        } label: {
            HStack(spacing: 0) {
                ListMark(program: helper.mark, size: size.helperMark).foregroundStyle(Ink.secondary)
                    .frame(width: size.column)
                HelperLine(gap: 8) {
                    Text(verbatim: helper.name).fontWeight(.medium).foregroundStyle(.primary)
                    if !helper.line.isEmpty {
                        Text(verbatim: helper.line).foregroundStyle(
                            helper.state == .waiting || helper.state == .planNeedsYou
                                ? Ink.waitingText : helper.state == .failed ? Ink.failed : Ink.secondary)
                    }
                }
                .font(.system(size: size.helperWords)).lineLimit(1).padding(.leading, size.gap)
                Spacer(minLength: 8)
                if host.online { WorkspaceSignal(state: helper.state, size: size.helperSign).frame(width: size.sign) }
            }
            .padding(.leading, size.inside + deep * size.step).padding(.trailing, size.inside)
            .frame(minHeight: size.helper)
            // A line down from the mark of the one that opened it, through
            // all its Helpers.
            .background(alignment: .leading) {
                Rectangle().fill(Ink.edge).frame(width: 1.5)
                    .padding(.leading, size.inside + (deep - 1) * size.step + size.column / 2 - 0.75)
            }
            .background(face(inFront(row, of: page, on: host)))
            .contentShape(.rect).opacity(host.online ? 1 : 0.6)
        }
        .buttonStyle(.plain).padding(.horizontal, size.outside)
        .accessibilityLabel(Text(verbatim: helper.name))
        .accessibilityValue(told(helper.state, helper.line, nil))
        .accessibilityIdentifier("helper-\(helper.id)")
        .accessibilityActions { if host.terminals[helper.id] != nil { TerminalMenu(host: host, id: helper.id) } }
        .contextMenu { if host.online, host.terminals[helper.id] != nil { TerminalMenu(host: host, id: helper.id) } }
    }

    @ViewBuilder private func actions(_ entry: ListEntry, _ host: Computer) -> some View {
        let row = entry.row
        if let item = row.workspace {
            Button("New tab", systemImage: "plus") { fleet.openProject(item, on: host) }
            if host.projects.canStart(in: item) {
                Button("New workspace from here…", systemImage: "arrow.triangle.branch") {
                    fleet.panel = .newWorkspace(host.id, item)
                }
            }
            if host.doesWork, item.isGit {
                Button("Issues", systemImage: "smallcircle.filled.circle") { fleet.panel = .issues(host.id, item.root) }
            }
            Divider()
            if host.projects.catalog?.workspaceTasks == true {
                Button("Rename…", systemImage: "pencil") {
                    title = item.name
                    renaming = (host, item)
                }
            }
            if let id = row.terminals.first(where: { host.terminals[$0] != nil }) {
                let pinned = entry.pinned
                Button(pinned ? "Unpin" : "Pin", systemImage: pinned ? "pin.slash" : "pin") {
                    for target in row.terminals where host.layout.pins.contains(target) || (!pinned && target == id) {
                        host.perform(.pin(target, !pinned))
                    }
                }
            }
            Divider()
            if item.canDelete {
                Button("Delete…", systemImage: "trash", role: .destructive) { fleet.panel = .delete(host.id, item) }
            } else {
                Button("Remove from list…", systemImage: "minus.circle", role: .destructive) {
                    fleet.panel = .delete(host.id, item)
                }
            }
        } else {
            Button("New tab", systemImage: "plus") { fleet.newTerminal(on: host) }
        }
    }
}

/// When the list asks what plans have left: anew each time it comes into
/// sight or a computer can be asked.
private struct PlanAsking: Equatable {
    let seen: Bool
    let computers: Set<UUID>
}
