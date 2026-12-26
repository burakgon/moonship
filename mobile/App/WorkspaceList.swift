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
            rows: rows, groups: projects.catalog?.groups ?? [], facts: facts, layout: layout, selected: selected,
            starts: projects.starts, names: names,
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

    /// How a Terminal goes, as a tab and a menu say it.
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

    /// Those of the projects a computer lists, given in the order in which
    /// they were added there: one that is moved in the list keeps its own.
    nonisolated static func hues(of rows: [Projects.Row]) -> [String: Int] {
        let added = rows.enumerated().sorted {
            ($0.element.workspace?.place ?? $0.offset, $0.offset) < ($1.element.workspace?.place ?? $1.offset, $1.offset)
        }
        return hues(added.map { ($0.element.workspace?.root ?? $0.element.folder, $0.element.project) })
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
    /// The colour itself, as a dot has it.
    static func dot(_ hue: Int) -> Color { Color(rgb: values[hue % count].base) }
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
        case .asleep: String(localized: "Asleep")
        case .waking: String(localized: "Waking…")
        case .quiet: nil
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
    var heading: CGFloat { 40 * scale }
    /// A group's heading: a plane over its projects, a little wider than the
    /// rows under it.
    var group: CGFloat { 42 * scale }
    let groupOutside: CGFloat = 10
    var dot: CGFloat { 11 * signs }
    var tile: CGFloat { 28 * signs }
    var project: CGFloat { 20 * scale }
    var branch: CGFloat { 15 * scale }
    /// Two lines, a name over what it says, as the system's lists have it.
    var tall: CGFloat { 54 * scale }
    var short: CGFloat { 44 * scale }
    /// One line by a name, a shell's or a session's, as the system's own rows stand.
    var single: CGFloat { 52 * scale }
    var mark: CGFloat { 20 * signs }
    var name: CGFloat { 17 * scale }
    var line: CGFloat { 15 * scale }
    var age: CGFloat { 12 * scale }
    var sign: CGFloat { 20 * signs }
    var helper: CGFloat { 34 * scale }
    var helperMark: CGFloat { 15 * signs }
    var helperWords: CGFloat { 15 * scale }
    var helperSign: CGFloat { 16 * signs }
    var step: CGFloat { (beside ? 24 : 30) * signs }
    /// Above a project after another one's rows, as sections stand apart.
    var between: CGFloat { 22 }
    /// The column of signs, and the room between it and the words.
    var column: CGFloat { 30 * signs }
    let gap: CGFloat = 10
    /// Between a row's words and the column of its state and age at its end.
    let aside: CGFloat = 32
    /// The narrowest that column stands: an age of two numbers.
    var ageColumn: CGFloat { 30 * scale }
    /// From the list's edge to the face of the row in front, and from that
    /// face to the row's signs: together the margin of the search above.
    let outside: CGFloat = 8
    let inside: CGFloat = 8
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

/// Two things on one line, as a name and what is said of it: the first takes
/// the room it needs, and the second keeps what a long one leaves of the row,
/// at most a bit less than half. Their words stand on one baseline.
struct HelperLine: Layout {
    let gap: CGFloat
    /// So much the second has in any case, where that is said, and no more
    /// than three fifths of the row.
    var keeps: CGFloat?

    private func bases(_ subviews: Subviews) -> [CGFloat] {
        subviews.map { $0.dimensions(in: .unspecified)[VerticalAlignment.firstTextBaseline] }
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let sizes = subviews.map { $0.sizeThatFits(.unspecified) }
        let wide = sizes.map(\.width).reduce(0, +) + gap * CGFloat(max(0, sizes.count - 1))
        let bases = bases(subviews)
        let under = zip(sizes, bases).map { $0.height - $1 }.max() ?? 0
        return CGSize(width: min(proposal.width ?? wide, wide), height: (bases.max() ?? 0) + under)
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        guard let name = subviews.first else { return }
        let says = subviews.dropFirst().first.map { $0.sizeThatFits(.unspecified).width + gap } ?? 0
        let room = bounds.width
        let kept = keeps.map { min($0 + gap, room * 0.6) } ?? room * 0.45
        let width = min(name.sizeThatFits(.unspecified).width, room - min(says, kept))
        let bases = bases(subviews)
        let base = bounds.minY + (bases.max() ?? 0)
        name.place(
            at: CGPoint(x: bounds.minX, y: base - bases[0]), anchor: .topLeading,
            proposal: ProposedViewSize(width: width, height: bounds.height))
        let x = bounds.minX + width + gap
        subviews.dropFirst().first?.place(
            at: CGPoint(x: x, y: base - bases[1]), anchor: .topLeading,
            proposal: ProposedViewSize(width: max(0, bounds.maxX - x), height: bounds.height))
    }
}

/// What the filter shows, by name: the rows it keeps, as a group.
extension ListShows {
    fileprivate var named: String {
        switch self {
        // "Working" alone says a row's state.
        case .working: String(localized: "list.shows.working", defaultValue: "Working")
        default: String(localized: title)
        }
    }
}

/// A question asked beside one row of the list: of which computer's row.
private struct RowAsk: Hashable {
    let host: UUID
    let row: MarkedRow
}

/// What the list shows of one computer.
private struct Listed {
    let host: Computer
    let name: String
    /// Its workspaces and agents; none for an SSH computer.
    let page: ListPage?
    var talks: [Conversation] = []
    /// An SSH computer's shells, and its multiplexer's sessions.
    var shells: [TerminalID] = []
    var sessions: [String] = []
    /// In the list at all: all of it is while nothing is typed; while
    /// something is, what that finds.
    let shown: Bool
    /// It has a row to show.
    var any: Bool { !(page?.rows.isEmpty ?? true) || !talks.isEmpty || !shells.isEmpty || !sessions.isEmpty }
}

struct WorkspaceList: View {
    /// In the column beside the work, not the phone's page.
    var beside = false
    @Environment(Fleet.self) private var fleet
    @Environment(\.dynamicTypeSize) private var type
    @Environment(\.scenePhase) private var phase
    @Environment(\.colorScheme) private var scheme
    @Environment(\.displayScale) private var pixels
    @Environment(\.wordsGround) private var ground
    @ScaledMetric(relativeTo: .body) private var scale: CGFloat = 1
    @State private var query = ""
    /// The search is in use: the system shows it over the list.
    @State private var searching = false
    /// Its field has the keyboard.
    @FocusState private var typing: Bool
    /// The projects and groups folded on this phone: a line for each, its
    /// computer and its folder there, or its id.
    @AppStorage("folded-projects") private var foldedLines = ""
    @State private var seen = false
    /// What the list shows, kept; Done rows hidden or shown at each project's foot.
    @AppStorage("list-filter") private var filterWord = ListShows.all.rawValue
    @AppStorage("list-hide-done") private var hideDone = false
    /// The Done and Snoozed lines opened on this phone.
    @State private var openedAway: Set<String> = []
    @State private var marking = ListMarking()
    /// Takes a row along with the finger.
    @State private var carrier = ListCarrier()
    private var filter: ListShows { ListShows(rawValue: filterWord) ?? .all }
    /// Ages go on once a minute while the list is seen.
    @State private var minute = Date.now
    @State private var width: CGFloat = 0
    /// The row asked, beside it, until when it is snoozed.
    @State private var snoozing: RowAsk?
    /// The workspace asked, beside its row, whether it is deleted.
    @State private var deleting: RowAsk?
    /// The multiplexer whose sessions each SSH computer shows.
    @State private var tools: [UUID: Multiplexer] = [:]
    /// What each SSH computer's multiplexer was last read to hold.
    @State private var sessions: [UUID: ShellSessions] = [:]
    /// Asks the multiplexers anew.
    @State private var sessionsAsked = UUID()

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

    /// What it says of the computers, at its top. It comes in there, and goes,
    /// while nobody has a hand on the list: all that stands under it moves then.
    @State private var line: NetworkLine?
    @State private var lineTall: CGFloat = 0

    /// The computers the list is of. Those that were just added come into it
    /// all at once, as the line about them goes.
    private var computers: [Computer] {
        let coming = [fleet.arrival, line?.arrival].compactMap { $0 }
        guard !coming.isEmpty else { return fleet.computers }
        return fleet.computers.filter { host in !coming.contains { $0.has(host) } }
    }

    /// The one computer the list is of, where it holds one: its name is the
    /// list's title.
    private var lone: Computer? { computers.count == 1 ? computers.first : nil }

    var body: some View {
        let search = CommandSearch(query)
        let folded = search.isEmpty ? folded : [:]
        let _ = minute
        let all = computers.map { contents(of: $0, search, folded) }
        let says = search.isEmpty ? line : nil
        List {
            if let says {
                NetworkRow(line: says) { withAnimation(.snappy) { line = NetworkLine(fleet) } }
                    .padding(.horizontal, size.outside + size.inside).padding(.vertical, Measure.gap)
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { lineTall = $0 }
                    .listLine()
            }
            ForEach(all, id: \.host.id) { item in
                if item.shown { rows(of: item, search) }
            }
        }
        .listStyle(.plain)
        .environment(\.defaultMinListRowHeight, 1)
        .overlay { emptiness(all, search).padding(.top, says == nil ? 0 : lineTall) }
        .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
        .sensoryFeedback(.selection, trigger: fleet.moving.places) { _, _ in Preferences.shared.haptics }
        .sensoryFeedback(.impact(weight: .medium), trigger: fleet.moving.hold?.joins == true) { _, joins in
            joins && Preferences.shared.haptics
        }
        .onAppear {
            seen = true
            line = NetworkLine(fleet)
            carrier.moving = fleet.moving
            carrier.arranger = { id in fleet.computers.first { $0.id == id }.map(arranger) }
            fleet.stepInFront = step
        }
        .onDisappear {
            seen = false
            fleet.stepInFront = nil
        }
        .task(id: NetworkLine(fleet)) { await say(NetworkLine(fleet)) }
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
        // The page of a pull request beside it knows better.
        .onChange(of: fleet.computers.map(\.projects.pullNews)) {
            guard seen else { return }
            for host in fleet.computers where host.canInteract && host.readsPulls {
                Task { await marking.readPulls(host) }
            }
        }
        // Each SSH computer's sessions: when the list comes into sight, when
        // another multiplexer is chosen, when another session comes to the
        // front, and when asked again.
        .task(id: SessionsAsking(seen: seen && phase == .active, asked: sessionsAsked, computers: shellKeys)) {
            guard seen && phase == .active else { return }
            for host in fleet.computers where host.profile.mode != .moonship && host.canInteract {
                let tool = tool(of: host)
                if sessions[host.id]?.tool != tool { sessions[host.id] = ShellSessions(tool: tool) }
                sessions[host.id]?.loading = true
                let read = await ShellSessions.read(host, tool: tool)
                guard !Task.isCancelled else { return }
                if let read { sessions[host.id] = read } else { sessions[host.id]?.loading = false }
            }
        }
        .scrollDismissesKeyboard(.interactively)
        .pageFoot { foot }
        .clearTop()
        // The title is the computer's name, a menu of the computers; of
        // several, the place's name, each computer named by its heading.
        .navigationTitle(Text(verbatim: lone.map { fleet.computerName($0) } ?? String(localized: "Agents")))
        .barSubtitle(subtitle, beside: 2)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItemGroup(placement: .topBarTrailing) {
                if fleet.computers.contains(where: \.keepsList) { filterMenu }
                newButton
            }
        }
        .searchable(
            text: $query, isPresented: $searching, placement: .navigationBarDrawer(displayMode: .always),
            prompt: Text("Search")
        )
        .searchFocused($typing)
        .background {
            SearchFieldName(id: "workspace-search").frame(width: 0, height: 0)
            // The one computer's name is the menu of the computers; several
            // stand in the list under their own names, and the title is plain.
            if lone != nil { Color.clear.frame(width: 0, height: 0).toolbarTitleMenu { computerMenu } }
        }
        .onChange(of: fleet.searchRequested) {
            searching = true
            typing = true
        }
        // The conversations of each computer are read when the search is
        // first used, and again when it is used anew after a minute; a
        // computer that comes while it is used is read as it comes.
        .onChange(of: searching ? fleet.computers.filter(\.resumes).map(\.id) : []) { _, ids in
            for host in fleet.computers where ids.contains(host.id) { host.conversations.freshen(on: host) }
        }
    }

    /// Shows what there is to say of the computers now. In the place of
    /// something else it stands at once.
    private func say(_ next: NetworkLine?) async {
        if (line == nil) != (next == nil), await !carrier.rests(coming: next != nil) { return }
        if line != next { withAnimation(.snappy) { line = next } }
    }

    /// What the list holds of a computer, with what is typed.
    private func contents(of host: Computer, _ search: CommandSearch, _ folded: [UUID: Set<String>]) -> Listed {
        let name = fleet.computerName(host)
        // Its name finds all of it.
        let whole = search.isEmpty || search.score(name) != nil
        if host.profile.mode != .moonship {
            let tool = tool(of: host)
            let names = sessions[host.id].flatMap { $0.tool == tool ? $0.names : nil } ?? []
            let shells = host.layout.ordered.filter { id in
                guard let target = host.shells.targets[id] else { return false }
                // A session listed is open in its own row.
                if target.program == tool, names.contains(target.session) { return false }
                return whole || found(host, id, search)
            }
            let matched = host.online ? names.filter { whole || search.score($0) != nil } : []
            return Listed(
                host: host, name: name, page: nil, shells: shells, sessions: matched,
                shown: whole || !shells.isEmpty || !matched.isEmpty)
        }
        let page = fleet.moving.page(of: host.id) {
            ListPage(
                host.listing.entries(now: host.clock()), folded: folded[host.id] ?? [], search: search, computer: name,
                found: { found(host, $0, search) }, put: { host.putAway($0) }, opened: openedAway,
                filter: host.keepsList ? filter : .all, hideDone: hideDone)
        }
        let talks = conversations(on: host, search)
        return Listed(
            host: host, name: name, page: page, talks: talks, shown: !page.rows.isEmpty || !talks.isEmpty || whole)
    }

    /// One computer's rows: its heading where the list holds several, then
    /// its projects, or an SSH computer's shells and sessions; then the
    /// conversations what is typed finds.
    @ViewBuilder private func rows(of item: Listed, _ search: CommandSearch) -> some View {
        let host = item.host
        if computers.count > 1 { heading(host, name: item.name).listLine() }
        if let page = item.page {
            ForEach(page.rows) { row in listed(row, of: page, on: host).listLine() }
            // An empty computer among several: the two ways to begin, under its name.
            if computers.count > 1, host.online, page.entries.isEmpty, search.isEmpty {
                Button("Open Folder…", systemImage: "folder.badge.plus") { fleet.panel = .addProject(host.id) }
                    .font(.subheadline).padding(.horizontal, size.outside + size.inside).frame(minHeight: 44)
                    .listLine()
                if host.resumes {
                    Button("Resume a Conversation…", systemImage: "clock.arrow.circlepath") {
                        fleet.panel = .resume(host.id)
                    }
                    .font(.subheadline).padding(.horizontal, size.outside + size.inside).frame(minHeight: 44)
                    .listLine()
                }
            }
            if !item.talks.isEmpty {
                HeadingWords("Conversations")
                    .padding(.horizontal, size.outside + size.inside).padding(.top, 12).frame(minHeight: 28)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .listLine()
                ForEach(item.talks, id: \.key) { conversation($0, on: host).listLine() }
            }
        } else {
            if !item.shells.isEmpty {
                HeadingWords("Shells")
                    .padding(.horizontal, size.outside + size.inside).padding(.top, 12).padding(.bottom, 5)
                    .frame(minHeight: 28)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .listLine()
                ForEach(item.shells, id: \.self) { shell($0, on: host).listLine() }
            }
            if host.online {
                SessionRows(
                    host: host, read: sessions[host.id], names: item.sessions,
                    tool: Binding(get: { tool(of: host) }, set: { tools[host.id] = $0 }), searching: !search.isEmpty,
                    size: size, apart: !item.shells.isEmpty
                ) {
                    sessionsAsked = UUID()
                }
            }
        }
    }

    /// What stands where the list has no row: what to do on an empty
    /// computer, that the search found nothing, or that the filter did.
    @ViewBuilder private func emptiness(_ all: [Listed], _ search: CommandSearch) -> some View {
        if !search.isEmpty {
            if !all.contains(where: { $0.shown && $0.any }) { ContentUnavailableView.search(text: query) }
        } else if let host = lone, host.online, host.profile.mode == .moonship, let page = all.first?.page {
            if page.entries.isEmpty, host.projects.catalog != nil {
                // A computer with no work yet: the two ways to begin.
                ContentUnavailableView {
                    Label("No work yet", systemImage: "sparkle")
                } actions: {
                    Button("Open Folder…") { fleet.panel = .addProject(host.id) }
                        .mainWay().accessibilityIdentifier("list-open-folder")
                    // Whoever closed everything yesterday starts here.
                    if host.resumes {
                        Button("Resume a Conversation…") { fleet.panel = .resume(host.id) }.quietWay()
                            .accessibilityIdentifier("list-resume")
                    }
                }
            } else if page.rows.isEmpty, filter != .all, host.keepsList {
                ContentUnavailableView {
                    Label("Nothing to show", systemImage: "line.3.horizontal.decrease.circle")
                } description: {
                    Text(verbatim: filter.named).foregroundStyle(Ink.secondary)
                } actions: {
                    Button("Show All") { filterWord = ListShows.all.rawValue }.quietWay()
                        .accessibilityIdentifier("list-filter-all")
                }
            }
        }
    }

    /// Under the title: where the one computer is not reached, the filter
    /// that holds, or how an SSH computer is reached.
    private var subtitle: String? {
        if let host = lone {
            if let stands = PlaceFoot.subtitle(host) { return stands }
            if host.profile.mode != .moonship { return host.profile.mode.rawValue }
        }
        return filter != .all && fleet.computers.contains(where: \.keepsList) ? filter.named : nil
    }

    /// The list's foot: a computer that was sent to this phone; what was done
    /// last, with Undo; where the one computer is not reached, the way to
    /// reach it, but where its work beside the list has that already.
    private var foot: some View {
        VStack(spacing: 0) {
            DeliveredLine().padding(.horizontal, Measure.margin).padding(.bottom, Measure.gap)
            ListSaid(marking: marking).padding(.horizontal, Measure.margin).padding(.bottom, Measure.gap)
            if let host = lone, !host.online, !fleet.workConnects(host) {
                // No heading of it is here to say why.
                if host.forgot {
                    Text("\(host.profile.name) no longer knows this phone").font(.subheadline)
                        .foregroundStyle(Ink.waitingText).multilineTextAlignment(.center)
                        .fixedSize(horizontal: false, vertical: true)
                        .padding(.horizontal, Measure.margin).padding(.bottom, Measure.gap)
                        .accessibilityIdentifier("list-forgotten")
                }
                MainAction(host.forgot ? "Connect Again" : "Connect", busy: host.returns) {
                    fleet.connect(host)
                }
                .accessibilityIdentifier("list-connect")
            }
        }
        .animation(.snappy, value: marking.said?.id)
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
            || t.projectDrafts.contains { search.score($0.file.path) != nil }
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
            // The search stays as it was typed; only its keyboard goes.
            typing = false
            fleet.resume(talk, on: host) { fleet.notice = $0 }
        } label: {
            let mark = ListMark(program: talk.agent, size: size.mark).foregroundStyle(Ink.secondary)
            let words = VStack(alignment: .leading, spacing: 1) {
                Text(verbatim: talk.title).font(.system(size: size.name, weight: .medium))
                    .foregroundStyle(talk.elsewhere ? Ink.secondary : .primary)
                Text(verbatim: detail).font(.system(size: size.line)).foregroundStyle(Ink.secondary)
            }
            .lineLimit(type.isAccessibilitySize ? 2 : 1)
            let stands = Group {
                if talk.terminal != nil {
                    Text(String(localized: "conversation.open", defaultValue: "Open"))
                } else if talk.running {
                    Text("Running")
                } else {
                    Text(verbatim: ConversationAge.words(used: talk.used)).monospacedDigit()
                }
            }
            .font(.system(size: size.line)).foregroundStyle(Ink.secondary)
            Group {
                if type.isAccessibilitySize {
                    // As the rows over it: the words under the signs.
                    VStack(alignment: .leading, spacing: 4) {
                        HStack(spacing: size.gap) {
                            mark
                            stands
                        }
                        words
                    }
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading).padding(.vertical, 8)
                } else {
                    HStack(spacing: 0) {
                        mark.frame(width: size.column)
                        words.padding(.leading, size.gap).frame(maxWidth: .infinity, alignment: .leading)
                        stands.fixedSize()
                    }
                }
            }
            .padding(.horizontal, size.inside).frame(minHeight: size.tall).contentShape(.rect)
        }
        .buttonStyle(.plain).padding(.horizontal, size.outside)
        .disabled(host.workspaceOpening != nil || !host.canInteract)
        .accessibilityLabel(Text(verbatim: talk.title + ", " + detail))
        .accessibilityIdentifier("listed-conversation-" + talk.title)
    }

    /// New: a workspace, as the field of a new one asks it; on the one
    /// computer reached by SSH, a shell or a session.
    @ViewBuilder private var newButton: some View {
        if let host = lone, host.profile.mode != .moonship {
            Menu {
                shellItems(host)
            } label: {
                Label("New", systemImage: "plus")
            }
            .disabled(!host.canInteract)
            .accessibilityIdentifier("new-workspace")
        } else {
            Button {
                fleet.startWorkspace()
            } label: {
                Label("New Work", systemImage: "plus")
            }
            .accessibilityIdentifier("new-workspace")
            .keyboardShortcut("n", modifiers: .command)
        }
    }

    /// What can be opened on an SSH computer: a shell, a session by its
    /// name, and a tab in the session in front.
    @ViewBuilder private func shellItems(_ host: Computer) -> some View {
        Button("New Shell", systemImage: "apple.terminal") {
            host.newShell(.init(program: nil, session: ""), create: true)
        }
        // Gone to where it is on the computer, made where it is not.
        Button("New Session…", systemImage: "rectangle.stack") {
            fleet.panel = .name(.session(host.id, tool(of: host)))
        }
        if let front = ShellSessions.front(host) {
            Section(front.session) {
                Button("New Tab", systemImage: "plus") {
                    Task {
                        do {
                            try await ShellSessions.select(nil, in: front, on: host)
                            sessionsAsked = UUID()
                        } catch {
                            fleet.notice = error.localizedDescription
                        }
                    }
                }
            }
        }
    }

    /// The multiplexer whose sessions a computer's list shows: the one
    /// chosen there, else the one it is reached with.
    private func tool(of host: Computer) -> Multiplexer {
        tools[host.id] ?? host.profile.mode.multiplexer ?? .tmux
    }

    /// When each SSH computer's sessions are read anew.
    private var shellKeys: [SessionsAsking.Key] {
        fleet.computers.filter { $0.profile.mode != .moonship }.map { host in
            SessionsAsking.Key(
                id: host.id, tool: tool(of: host), online: host.canInteract,
                front: ShellSessions.front(host)?.session, open: host.shells.targets.count)
        }
    }

    /// What the list shows: All, Needs You, Working, Archived, and Hide Done.
    /// Its sign is filled while any of it holds.
    private var filterMenu: some View {
        let on = filter != .all || hideDone
        return Menu {
            Picker("Show", selection: $filterWord) {
                ForEach(ListShows.allCases) { choice in Text(verbatim: choice.named).tag(choice.rawValue) }
            }
            .pickerStyle(.inline)
            Toggle("Hide Done", isOn: $hideDone)
        } label: {
            Label("Filter", systemImage: on ? "line.3.horizontal.decrease.circle.fill" : "line.3.horizontal.decrease")
        }
        .tint(on ? Brand.blue : nil)
        .accessibilityLabel(Text("Filter"))
        .accessibilityValue(Text(verbatim: filter.named))
        .accessibilityIdentifier("list-filter")
    }

    /// The computers to choose from, and adding one: the title's menu where
    /// the list is of one computer.
    @ViewBuilder private var computerMenu: some View {
        if let front = lone {
            Picker(
                "Computer",
                selection: Binding(
                    get: { front.id },
                    set: { id in if let host = fleet.computers.first(where: { $0.id == id }) { fleet.show(host) } })
            ) {
                ForEach(fleet.computers) { host in Text(verbatim: fleet.computerName(host)).tag(host.id) }
            }
            Divider()
            QuietSleepItem(host: front, say: marking.say)
            AddComputer()
        }
    }

    /// A computer's name over its rows, where the list holds several, and
    /// whether it is connected: one that is not says so, with the way to
    /// reach it.
    private func heading(_ host: Computer, name: String) -> some View {
        let stand = ComputerStand(host)
        return VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 8) {
                Text(verbatim: name).lineLimit(1).truncationMode(.middle)
                if host.online {
                    Circle().fill(Ink.done).frame(width: 7, height: 7).accessibilityLabel("Connected")
                    Spacer(minLength: 0)
                } else {
                    Group {
                        // Of one that waits for another only the way there is
                        // said: that one says what is the matter.
                        if stand.waits, let way = host.throughName {
                            Text(verbatim: way).lineLimit(1).truncationMode(.middle)
                        } else {
                            Text(host.updating ? "Updating…" : stand.comes ? "Connecting" : "Not connected")
                        }
                    }
                    .fontWeight(.regular)
                    Spacer(minLength: 0)
                    if let title = stand.need.title {
                        Button(title) { fleet.connect(host) }
                            .buttonStyle(.borderless).fixedSize()
                            .fontWeight(.semibold).foregroundStyle(Brand.blue).frame(minHeight: 34)
                    }
                }
            }
            if let words = fleet.waiting(on: host) ?? (host.online ? nil : stand.matter) {
                Text(verbatim: words).fontWeight(.regular).fixedSize(horizontal: false, vertical: true)
                    .padding(.bottom, 6)
            }
        }
        .font(.subheadline.weight(.semibold)).foregroundStyle(Ink.secondary)
        .frame(minHeight: 34).contentShape(.rect)
        .accessibilityElement(children: .combine).accessibilityAddTraits(.isHeader)
        .contextMenu {
            if host.online, host.profile.mode == .moonship {
                Button("New Work…", systemImage: "plus") {
                    fleet.startWork(on: host)
                }
                Button("Open Folder…", systemImage: "folder.badge.plus") { fleet.panel = .addProject(host.id) }
                if host.resumes {
                    Button("Resume a Conversation…", systemImage: "clock.arrow.circlepath") {
                        fleet.panel = .resume(host.id)
                    }
                }
            } else if host.online {
                shellItems(host)
            }
            QuietSleepItem(host: host, say: marking.say)
            if host.online {
                Button("Disconnect", systemImage: "bolt.horizontal.circle") { host.disconnect() }
            } else {
                Button("Connect", systemImage: "bolt.horizontal") { fleet.connect(host) }
            }
            Button("Computer Settings…", systemImage: "gearshape") { fleet.openMore(.computers, .computer(host.id)) }
        }
        .padding(.horizontal, size.outside + size.inside).padding(.top, 10)
    }

    /// A row where it stands in the list: apart from what is above it. One
    /// that is under the finger leaves its room there.
    private func listed(_ row: ListRow, of page: ListPage, on host: Computer) -> some View {
        let first = row.id == page.rows.first?.id && computers.count < 2
        let place = ListPlace(host: host.id, row: row.id)
        let grip = RowGrip(place: place, carrier: carrier) { lift(row, of: page, on: host) }
        let room: CGFloat =
            switch row.kind {
            // Its plane sets it apart from the rows above it by itself.
            case .group: first ? 0 : size.between / 2
            // Apart from the rows above it, or from its computer's name.
            case .project: first || row.close ? 0 : size.between
            // Of the whole computer, it stands apart from its last project.
            case .away(.archived, _): size.between / 2
            case .task, .agent, .helper, .away: 0
            }
        let away = fleet.moving.away == place
        return look(row, of: page, on: host, grip)
            // At once: nothing of it is seen behind the one in the hand.
            .opacity(away ? 0 : 1).animation(nil, value: away)
            .padding(.top, room)
            .overlay(alignment: .top) {
                if row.endsGroup {
                    Rectangle().fill(Ink.rule).frame(height: 1)
                        .padding(.horizontal, size.outside + size.inside).padding(.top, size.between / 2)
                }
            }
    }

    /// A row by itself. `grip`: what stands behind its face in the list.
    @ViewBuilder private func look(_ row: ListRow, of page: ListPage, on host: Computer, _ grip: RowGrip? = nil)
        -> some View
    {
        let entry = page.entries[row.entry]
        switch row.kind {
        case .group: if let group = row.group { self.group(group, row, of: page, on: host, grip) }
        case .project: project(row, of: page, on: host, grip).opacity(entry.archived ? 0.7 : 1)
        case .task: task(entry, row, of: page, on: host, grip)
        case .agent(let n): agent(entry.agents[n], row, of: page, on: host, grip)
        case .helper(let n): helper(entry.helpers[n], row, of: page, on: host, grip)
        case .away(let kind, let count): awayLine(kind, count, row: row, grip)
        }
    }

    /// What a person takes hold of with a row: what it is of, with all that is
    /// its own. Nothing goes to another place in a list that leaves something
    /// out, nor does a Helper, which stands under its agent.
    private func lift(_ row: ListRow, of page: ListPage, on host: Computer) -> ListLift? {
        if case .away = row.kind { return nil }
        let hold = page.whole ? page.thing(of: row).flatMap { ListHold($0, on: page) } : nil
        return ListLift(
            hold: hold, refused: hold.flatMap { arranger(host).refusal(of: $0.thing) },
            picture: { picture(row, of: hold?.home ?? page, on: host, $0) }, above: computers.count > 1,
            below: computers.last !== host)
    }

    /// A picture of a row, as large as its face.
    private func picture(_ row: ListRow, of page: ListPage, on host: Computer, _ face: RowGrip.Face) -> UIImage? {
        let renderer = ImageRenderer(
            content: look(row, of: page, on: host).frame(width: face.cell.width).environment(fleet)
                .environment(\.colorScheme, scheme).environment(\.dynamicTypeSize, type)
                .environment(\.wordsGround, ground).environment(\.pictured, true))
        renderer.scale = pixels
        guard let whole = renderer.cgImage else { return nil }
        // The row stands at the foot of its cell.
        let top = CGFloat(whole.height) / pixels - (face.cell.height - face.rect.minY)
        let rect = CGRect(x: face.rect.minX, y: top, width: face.rect.width, height: face.rect.height)
        return whole.cropping(to: rect.applying(CGAffineTransform(scaleX: pixels, y: pixels)))
            .map { UIImage(cgImage: $0, scale: pixels, orientation: .up) }
    }

    /// Moves what the lit row is of a step up or down. An agent alone in its
    /// folder stands for that, as the lit row of a Helper does for its agent.
    private func step(_ up: Bool) {
        for host in fleet.computers {
            let arranger = arranger(host)
            guard let page = arranger.page(), let thing = inFront(of: page, on: host) else { continue }
            if let refused = arranger.refusal(of: thing) { arranger.say(refused) } else { arranger.move(thing, up: up) }
        }
    }

    private func inFront(of page: ListPage, on host: Computer) -> ListThing? {
        guard let row = page.rows.last(where: { inFront($0, of: page, on: host) }) else { return nil }
        let entry = page.entries[row.entry]
        let agent: TerminalID? =
            switch row.kind {
            case .agent(let n): entry.agents[n].id
            case .helper(let n): entry.helpers[n].under
            default: nil
            }
        if let agent, page.steps(of: .agent(agent)) != (nil, nil) { return .agent(agent) }
        guard row.kind != .group, row.kind != .project else { return page.thing(of: row) }
        return entry.own ? .project(entry.root) : entry.row.workspace.map { .workspace($0.id.word) }
    }

    /// A project's Done or Snoozed rows, or a computer's archived projects,
    /// folded into one line with a count.
    private func awayLine(_ kind: PutAway, _ count: Int, row: ListRow, _ grip: RowGrip?) -> some View {
        let open = openedAway.contains(row.id)
        let (symbol, words, id) = switch kind {
        // Those done: "Done" alone says a row's state.
        case .done: ("checkmark.circle", String(localized: "list.away.done", defaultValue: "Done"), "list-done-line")
        case .snoozed: ("clock", String(localized: "Snoozed"), "list-snoozed-line")
        case .archived: ("archivebox", String(localized: "Archived"), "list-archived-line")
        }
        return Button {
            withAnimation(.snappy) {
                if open { openedAway.remove(row.id) } else { openedAway.insert(row.id) }
            }
        } label: {
            HStack(spacing: 0) {
                Image(systemName: symbol)
                    .font(.system(size: 15 * size.signs)).foregroundStyle(Ink.secondary).frame(width: size.column)
                HStack(spacing: 8) {
                    Text(verbatim: words)
                        .font(.system(size: size.name, weight: .medium)).foregroundStyle(Ink.secondary)
                    Text(verbatim: "\(count)").font(.system(size: size.name)).monospacedDigit()
                        .foregroundStyle(Ink.tertiary)
                }
                .padding(.leading, size.gap)
                Spacer(minLength: 0)
                Image(systemName: open ? "chevron.down" : "chevron.right")
                    .font(.system(size: 13 * size.signs, weight: .semibold)).foregroundStyle(.tertiary)
            }
            .padding(.horizontal, size.inside).frame(minHeight: size.short).contentShape(.rect).background { grip }
        }
        .buttonStyle(.plain).padding(.horizontal, size.outside)
        .accessibilityValue(open ? Text(String(localized: "fold.open", defaultValue: "Open")) : Text("Folded"))
        .accessibilityIdentifier(id)
    }

    /// The row the computer marks for a task's workspace or an agent of a
    /// project's own folder.
    private func marked(_ entry: ListEntry, agent: TerminalID? = nil) -> MarkedRow? {
        if let agent { return entry.own ? .terminal(agent) : nil }
        return entry.own ? nil : entry.row.workspace.map { .workspace($0.id.word) }
    }

    /// Until when a snoozed row is put away, in its line's place.
    private func until(_ host: Computer, _ row: MarkedRow?) -> String? {
        guard let row, case .snoozed(let until)? = host.mark(row)?.put else { return nil }
        return String(localized: "Snoozed until \(ProfileWords.when(until, now: host.clockNow))")
    }

    /// Whether a row is of what the work beside the list shows: an agent's
    /// or a Helper's for itself, a workspace's for all else there, and a
    /// folded project's for all of it; the page of new work is its project's,
    /// or of the work whose folder it goes on in. A folded group's is of
    /// what has no row under it. On the phone's page none is.
    private func inFront(_ row: ListRow, of page: ListPage, on host: Computer) -> Bool {
        guard beside, fleet.expanded else { return false }
        let entry = page.entries[row.entry]
        if row.kind == .group {
            guard let group = row.group, page.folded.contains(group.id) else { return false }
            return page.entries.contains { $0.under?.id == group.id && !$0.archived && holdsFront($0, on: host) }
                && !page.rows.contains { $0.kind != .group && inFront($0, of: page, on: host) }
        }
        let folded = row.kind == .project && page.folded.contains(entry.root)
        if fleet.newWork || entry.start != nil {
            let draft = fleet.startDraft
            guard fleet.newWork, draft.computer == host.id else { return false }
            if let start = entry.start, row.kind == .task { return start === draft.sent || start === draft.again }
            guard draft.sent == nil, draft.again == nil, draft.source?.root.utf8.elementsEqual(entry.root.utf8) == true
            else { return false }
            let work = draft.place == .row ? draft.row?.id : nil
            switch row.kind {
            case .project: return work == nil || folded
            case .task: return work != nil && entry.row.workspace?.id == work
            default: return false
            }
        }
        guard host === fleet.current, let focus = host.selected else { return false }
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

    /// Whether the work beside the list is anywhere in a workspace, or new
    /// work of its project.
    private func holdsFront(_ entry: ListEntry, on host: Computer) -> Bool {
        guard fleet.newWork || entry.start != nil else {
            return host === fleet.current && host.selected.map(entry.row.terminals.contains) == true
        }
        let draft = fleet.startDraft
        guard fleet.newWork, draft.computer == host.id else { return false }
        if let start = entry.start { return start === draft.sent || start === draft.again }
        return draft.sent == nil && draft.again == nil
            && draft.source?.root.utf8.elementsEqual(entry.root.utf8) == true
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

    /// The room a row's name has before its state and age, `deep` steps in;
    /// at the largest text sizes, on the two lines it has there.
    private func room(_ deep: Int) -> CGFloat {
        let row = width - 2 * (size.outside + size.inside) - CGFloat(deep) * size.step
        if type.isAccessibilitySize { return row * 2 }
        return row - size.column - size.gap - max(size.sign, size.ageColumn) - size.aside
    }

    /// `stopped`: its agent's shell holds it stopped with Ctrl-Z, more than
    /// at rest and no failure, as the window's list has it.
    private func lineInk(_ state: WorkspaceState, failed: Bool = false, stopped: Bool = false) -> Color {
        switch state {
        case .waiting, .planNeedsYou: Ink.waitingText
        case .failed: Ink.failedText
        case .quiet, .asleep: failed ? Ink.failedText : stopped ? Ink.secondary : Ink.tertiary
        default: Ink.secondary
        }
    }

    /// What arranges a computer's list, from its rows.
    private func arranger(_ host: Computer) -> ListArranger {
        ListArranger(host: host, fleet: fleet, marking: marking) {
            contents(of: host, CommandSearch(query), query.isEmpty ? folded : [:]).page
        }
    }

    /// A group's heading, over its projects: the arrow that folds them, its
    /// colour and its name. Folded it says how many agents are there and the
    /// state that asks most, as a project's does.
    private func group(
        _ group: ProjectGroup, _ row: ListRow, of page: ListPage, on host: Computer, _ grip: RowGrip?
    ) -> some View {
        let folded = page.folded.contains(group.id)
        let sum = folded ? page.sum(of: group) : nil
        let fold = { fold(group.id, on: host) }
        var told = [folded ? String(localized: "Folded") : String(localized: "fold.open", defaultValue: "Open")]
        if let sum, sum.agents > 0 { told.append(String(localized: "\(sum.agents) agents")) }
        if let sum, host.online { told.append(sum.state.spoken ?? "") }
        let signed = host.online && sum.map { $0.state != .quiet } == true
        return HStack(spacing: 0) {
            Button(action: fold) {
                HStack(spacing: 0) {
                    // Over the signs of the rows under it.
                    Image(systemName: folded ? "chevron.right" : "chevron.down")
                        .font(.system(size: 13 * size.signs, weight: .semibold)).foregroundStyle(Ink.tertiary)
                        .frame(width: size.column)
                    GroupDot(colour: group.colour, size: size.dot).padding(.leading, 2)
                    Text(verbatim: group.name).font(.system(size: size.name, weight: .semibold))
                        .lineLimit(type.isAccessibilitySize ? 2 : 1).padding(.leading, size.gap).padding(.vertical, 4)
                    Spacer(minLength: Measure.gap)
                    if let sum, sum.agents > 0 {
                        Text(verbatim: "\(sum.agents)").font(.system(size: size.line)).monospacedDigit()
                            .foregroundStyle(Ink.secondary)
                    }
                    if signed, let sum, sum.wants == nil {
                        StatusGlyph(state: .init(sum.state), size: size.helperSign).padding(.leading, Measure.gap)
                    }
                }
                .padding(.leading, size.outside + size.inside - size.groupOutside)
                .padding(.trailing, signed && sum?.wants != nil ? 0 : Measure.inset)
                .frame(minHeight: size.group).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(Text("Group \(group.name)"))
            .accessibilityValue(Text(verbatim: told.filter { !$0.isEmpty }.joined(separator: ", ")))
            .accessibilityAddTraits(.isHeader)
            .accessibilityIdentifier("group-" + group.name)
            .accessibilityActions { GroupItems(group: group, page: page, arranger: arranger(host), flat: true, fold: fold) }
            .rowMenu(row, on: host) { GroupItems(group: group, page: page, arranger: arranger(host), fold: fold) }
            if signed, let sum, let wants = sum.wants {
                sign(sum, wants, of: group.name, on: host, size: size.helperSign, tall: size.group)
                    .padding(.leading, Measure.gap).padding(.trailing, Measure.inset)
            }
        }
        .background {
            let plane = RoundedRectangle(cornerRadius: Measure.corner)
            // Fainter beside the work, where the row in front has a face.
            plane.fill(Plane.raised.laid).opacity(beside ? 0.6 : 1)
            if inFront(row, of: page, on: host) { plane.fill(Color.primary.opacity(0.12)) }
            // What is held goes in here.
            if fleet.moving.enters(group.id, of: host.id) { plane.fill(GroupDot.ink(group.colour).opacity(0.22)) }
            grip
        }
        .opacity(host.online ? 1 : 0.6)
        .padding(.horizontal, size.groupOutside)
    }

    /// A project's heading: its tile, name and branch, and the arrow that
    /// folds what is under it. Folded it says how many agents are there and
    /// the state that asks most.
    private func project(_ row: ListRow, of page: ListPage, on host: Computer, _ grip: RowGrip?) -> some View {
        let first = row.entry
        let entry = page.entries[first]
        let folded = page.folded.contains(entry.root)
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
        let acts = host.online && entry.start == nil
        return HStack(spacing: 0) {
            Button {
                // Its page, whatever of it is open and whatever is under it.
                if let item = host.projects.group(of: entry.root)?.primary ?? entry.start?.order.source {
                    fleet.openPage(of: item, on: host)
                } else {
                    go(on: host) {
                        if entry.row.terminals.isEmpty { fleet.show(host) } else { fleet.open(entry.row, on: host) }
                    }
                }
            } label: {
                HStack(spacing: 0) {
                    ProjectBadge(
                        letters: entry.letters, hue: entry.hue, dark: scheme == .dark, closed: closed, size: size.tile
                    )
                    .frame(width: size.column)
                    ViewThatFits(in: .horizontal) {
                        HStack(alignment: .firstTextBaseline, spacing: 12) {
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
                        if host.online, sum.wants == nil { StatusGlyph(state: .init(sum.state), size: size.sign) }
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
                if acts { actions(entry, of: page, host, heading: true, flat: true) }
            }
            .rowMenu(row, on: host) {
                if acts { actions(entry, of: page, host, heading: true) }
                if folds {
                    Section {
                        Button(
                            folded ? String(localized: "Show Project") : String(localized: "Fold Project"),
                            systemImage: folded ? "chevron.right" : "chevron.down", action: fold)
                    }
                }
            }
            if host.online, let sum, let wants = sum.wants {
                sign(sum, wants, of: entry.project, on: host, size: size.sign, tall: size.heading)
            }
            if folds {
                Button(action: fold) {
                    // At the end of the row, over the signs of the rows under it.
                    Image(systemName: folded ? "chevron.right" : "chevron.down")
                        .font(.system(size: 13 * size.signs, weight: .semibold)).foregroundStyle(.quaternary)
                        .frame(width: size.sign, alignment: .trailing).padding(.trailing, size.inside)
                        .frame(width: 44 + size.inside, height: size.heading, alignment: .trailing).contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(foldWord)
                .accessibilityIdentifier("fold-" + entry.project)
                // For VoiceOver it is an action of the heading.
                .accessibilityHidden(!Self.testing)
            }
        }
        .face(inFront(row, of: page, on: host), grip)
        .opacity(host.online ? 1 : 0.6)
        // More room above a project than under it, before its rows.
        .padding(.top, 6)
        .padding(.horizontal, size.outside)
        .modifier(DeletionQuestion(host: host, item: entry.own ? entry.row.workspace : nil, asked: asked(host, entry)))
    }

    /// The sign of a folded project or group that tells of one that wants
    /// the person, a button of its own to that one. It stands where the sign
    /// stands that is no button; what is around it that can be pressed is
    /// wider.
    private func sign(
        _ sum: ListSum, _ wants: ListSum.Wants, of heading: String, on host: Computer, size edge: CGFloat, tall: CGFloat
    ) -> some View {
        let wide = max(44, edge)
        let name = switch wants {
        case .tab(_, let name): name
        case .start(let start): ReviewSource.visible(start.name)
        }
        return Button {
            switch wants {
            case .tab(let id, _): fleet.select(host, id)
            case .start(let start): fleet.open(start)
            }
        } label: {
            StatusGlyph(state: .init(sum.state), size: edge)
                .frame(width: wide, height: tall, alignment: .trailing).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .padding(.leading, edge - wide)
        .accessibilityLabel("Go to \(name)")
        .accessibilityValue(Text(verbatim: sum.state.spoken ?? ""))
        .accessibilityIdentifier("sign-" + heading)
    }

    /// A row under a project: at the left who, at the right how it goes. One
    /// at rest steps back behind those with news; one snoozed is quiet until
    /// its time, its line saying until when, with no sign. Words at the
    /// largest text sizes have the row's whole width, under its signs, which
    /// stand nearer to them than to the row above.
    private func lines(
        mark: ListMark, name: String, shared: Int, apart: Bool, line: String, age: Int?, state: WorkspaceState,
        ink: Color, deep: Int, online: Bool, snoozed: Bool = false, pull: PullNote? = nil
    ) -> some View {
        let rests = state.rests || snoozed
        let large = type.isAccessibilitySize
        let room = room(deep) - (apart ? 18 : 0)
        let mode = cut(name, shared: shared, room: room, size: size.name, weight: .medium)
        let words = VStack(alignment: .leading, spacing: 2) {
            HStack(spacing: 5) {
                Text(verbatim: name).font(.system(size: size.name, weight: .medium))
                    .foregroundStyle(rests ? Ink.secondary : .primary).truncationMode(mode)
                if apart {
                    Image(systemName: "arrow.triangle.branch").font(.system(size: 12 * size.signs))
                        .foregroundStyle(.tertiary).accessibilityHidden(true)
                }
            }
            if !line.isEmpty {
                Text(verbatim: line).font(.system(size: size.line)).foregroundStyle(snoozed ? Ink.secondary : ink)
            }
        }
        .lineLimit(large ? 2 : 1)
        let since = age.map {
            Text(verbatim: ConversationAge.words(seconds: $0)).font(.system(size: size.age))
                .monospacedDigit().foregroundStyle(Ink.tertiary)
        }
        return Group {
            if large {
                VStack(alignment: .leading, spacing: 4) {
                    HStack(spacing: size.gap) {
                        mark.foregroundStyle(Ink.secondary)
                        if let pull { PullMark(note: pull, size: size.signs) }
                        if online && !snoozed { StatusGlyph(state: .init(state), size: size.sign) }
                        since
                    }
                    words
                }
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading).padding(.vertical, 8)
            } else {
                HStack(spacing: 0) {
                    mark.foregroundStyle(Ink.secondary).frame(width: size.column)
                    words.padding(.leading, size.gap)
                    Spacer(minLength: size.aside)
                    // How it goes over since when, a column of their own at the
                    // end, so that every row's words end at the same place.
                    VStack(alignment: .trailing, spacing: 3) {
                        if pull != nil || (online && !snoozed) {
                            HStack(spacing: 6) {
                                if let pull { PullMark(note: pull, size: size.signs) }
                                if online && !snoozed { StatusGlyph(state: .init(state), size: size.sign) }
                            }
                        }
                        since?.fixedSize()
                    }
                }
            }
        }
        .padding(.leading, size.inside + CGFloat(deep) * size.step).padding(.trailing, size.inside)
        .frame(minHeight: !line.isEmpty || age != nil ? size.tall : size.short)
    }

    /// What VoiceOver says of a row after its name: how it goes, what it
    /// says, and since when. The line of one that sleeps or wakes begins with
    /// that word, which is not said twice.
    private func told(_ state: WorkspaceState, _ line: String, _ age: Int?) -> Text {
        let goes = state.spoken.flatMap { line.hasPrefix($0) ? nil : $0 }
        let all = [goes, line, age.map(ConversationAge.spoken(seconds:))].compactMap { $0 }
        return Text(verbatim: all.filter { !$0.isEmpty }.joined(separator: ", "))
    }

    /// Where a row leads it leads on a computer that is away too, which is
    /// reached meanwhile.
    private func go(on host: Computer, _ lead: () -> Void) {
        lead()
        if !host.online { fleet.reconnect(host) }
    }

    /// A workspace made for a task: by its name, with what its one agent
    /// says, or its name over the rows of its agents.
    private func task(_ entry: ListEntry, _ row: ListRow, of page: ListPage, on host: Computer, _ grip: RowGrip?)
        -> some View
    {
        let one = entry.one
        let says = entry.says
        let state = entry.spreads ? WorkspaceState.quiet : entry.state
        let mark = entry.start == nil ? marked(entry) : nil
        let until = row.away == .snoozed ? until(host, mark) : nil
        let line = until ?? (says ? entry.line : "")
        let age = until == nil && says ? entry.ago : nil
        let request = entry.row.workspace.flatMap { marking.pull(of: $0, on: host.id) }
        let name = [entry.name, one?.maker ?? "", request.map(PullMark.spoken) ?? ""].filter { !$0.isEmpty }
        return Button {
            if let start = entry.start { fleet.open(start) } else { go(on: host) { fleet.open(entry, on: host) } }
        } label: {
            lines(
                mark: ListMark(program: one?.mark, branch: one == nil, size: size.mark), name: entry.name, shared: 0,
                apart: one != nil && entry.apart, line: line, age: age, state: state,
                ink: lineInk(state, failed: entry.start?.failure != nil, stopped: says && one?.stopped == true),
                deep: row.deep, online: host.online, snoozed: row.away == .snoozed, pull: request
            )
            .face(inFront(row, of: page, on: host), grip)
            .contentShape(.rect).opacity(host.online ? 1 : 0.6)
        }
        .buttonStyle(.plain).padding(.horizontal, size.outside)
        .accessibilityLabel(Text(verbatim: name.joined(separator: ", ")))
        .accessibilityValue(told(state, line, age))
        .accessibilityIdentifier("workspace-row-" + entry.name)
        .accessibilityActions { menu(entry, of: page, host, grouped: false) }
        .rowMenu(row, on: host) { menu(entry, of: page, host) }
        .opacity(row.away == nil ? 1 : 0.7)
        .modifier(rowMarks(host, mark))
        .modifier(
            DeletionQuestion(
                host: host, item: entry.start == nil ? entry.row.workspace : nil, asked: asked(host, entry)))
    }

    /// A workspace's menu: how to put it away, the row itself, what starts
    /// from it, and taking it away; one on its way, trying it again.
    @ViewBuilder private func menu(
        _ entry: ListEntry, of page: ListPage, _ host: Computer, grouped: Bool = true
    ) -> some View {
        if let start = entry.start {
            if start.failure != nil {
                Button("Try Again…", systemImage: "arrow.counterclockwise") { fleet.open(start) }
                Button("Dismiss", systemImage: "xmark", role: .destructive) { fleet.giveUp(start) }
            }
        } else if host.online {
            if let row = marked(entry) {
                RowMarkItems(host: host, row: row, marking: marking, grouped: grouped) { ask(host, row) }
            }
            actions(entry, of: page, host, mute: marked(entry), flat: !grouped)
        }
    }

    private func agent(_ agent: ListAgent, _ row: ListRow, of page: ListPage, on host: Computer, _ grip: RowGrip?)
        -> some View
    {
        let maker = agent.maker
        let mark = marked(page.entries[row.entry], agent: agent.id)
        let until = row.away == .snoozed ? until(host, mark) : nil
        return Button {
            go(on: host) { fleet.select(host, agent.id) }
        } label: {
            lines(
                mark: ListMark(program: agent.mark, size: size.mark), name: agent.name, shared: agent.shared,
                apart: false, line: until ?? agent.line, age: until == nil ? agent.ago : nil, state: agent.state,
                ink: lineInk(agent.state, stopped: agent.stopped),
                deep: row.deep, online: host.online, snoozed: row.away == .snoozed
            )
            .face(inFront(row, of: page, on: host), grip)
            .contentShape(.rect).opacity(host.online ? 1 : 0.6)
        }
        .buttonStyle(.plain).padding(.horizontal, size.outside)
        .accessibilityLabel(Text(verbatim: [agent.name, maker == agent.name ? nil : maker].compactMap { $0 }
            .joined(separator: ", ")))
        .accessibilityValue(told(agent.state, until ?? agent.line, until == nil ? agent.ago : nil))
        .accessibilityIdentifier("agent-row-\(agent.id)")
        .accessibilityActions {
            tabMenu(host, agent.id, mark: mark, grouped: false)
            StepItems(thing: .agent(agent.id), page: page, arranger: arranger(host))
        }
        .rowMenu(row, on: host) { tabMenu(host, agent.id, mark: mark) }
        .opacity(row.away == nil ? 1 : 0.7)
        .modifier(rowMarks(host, mark))
    }

    /// An agent's or a Helper's menu: how to put it away where it is a
    /// project's own, then its tab's name and closing it.
    @ViewBuilder private func tabMenu(_ host: Computer, _ id: TerminalID, mark: MarkedRow?, grouped: Bool = true)
        -> some View
    {
        if host.online {
            if let mark {
                RowMarkItems(host: host, row: mark, marking: marking, grouped: grouped) { ask(host, mark) }
            }
            if host.terminals[id] != nil {
                Section {
                    Button("Rename Tab…", systemImage: "pencil") { fleet.rename(id, on: host) }
                    CopyNumberItem(host: host, id: id, say: marking.say)
                    if let mark, host.keepsList { MuteItem(host: host, row: mark, marking: marking) }
                    SleepItem(host: host, terminals: [id], flat: !grouped, say: marking.say)
                }
                Section {
                    Button("Close Tab", systemImage: "xmark", role: .destructive) {
                        fleet.closeTab(host, id: id, file: false)
                    }
                }
            } else if let mark, host.keepsList {
                MuteItem(host: host, row: mark, marking: marking)
            }
        }
    }

    /// A Helper, one line under the agent that opened it.
    private func helper(_ helper: ListHelper, _ row: ListRow, of page: ListPage, on host: Computer, _ grip: RowGrip?)
        -> some View
    {
        let deep = CGFloat(row.deep)
        let large = type.isAccessibilitySize
        return Button {
            go(on: host) { fleet.select(host, helper.id) }
        } label: {
            let mark = ListMark(program: helper.mark, size: size.helperMark).foregroundStyle(Ink.secondary)
            let layout =
                large ? AnyLayout(VStackLayout(alignment: .leading, spacing: 2)) : AnyLayout(HelperLine(gap: 8))
            let words = layout {
                Text(verbatim: helper.name).fontWeight(.medium).foregroundStyle(.primary)
                if !helper.line.isEmpty {
                    Text(verbatim: helper.line).foregroundStyle(
                        helper.state == .waiting || helper.state == .planNeedsYou
                            ? Ink.waitingText : helper.state == .failed ? Ink.failedText : Ink.secondary)
                }
            }
            .font(.system(size: size.helperWords)).lineLimit(large ? 2 : 1)
            Group {
                if large {
                    // As the rows over it: the words under the signs.
                    VStack(alignment: .leading, spacing: 4) {
                        HStack(spacing: size.gap) {
                            mark
                            if host.online { StatusGlyph(state: .init(helper.state), size: size.helperSign) }
                        }
                        words
                    }
                    .fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading).padding(.vertical, 8)
                } else {
                    HStack(spacing: 0) {
                        mark.frame(width: size.helperMark).padding(.leading, (size.column - size.helperMark) / 2)
                        words.padding(.leading, size.gap)
                        Spacer(minLength: 8)
                        if host.online {
                            StatusGlyph(state: .init(helper.state), size: size.helperSign).frame(width: size.sign)
                        }
                    }
                }
            }
            .padding(.leading, size.inside + deep * size.step).padding(.trailing, size.inside)
            .frame(minHeight: size.helper)
            // A line down from the mark of the one that opened it, through
            // all its Helpers.
            .background(alignment: .leading) {
                Rectangle().fill(Ink.edge).frame(width: 1.5)
                    .padding(
                        .leading, size.inside + (deep - 1) * size.step + (large ? size.mark : size.column) / 2 - 0.75)
            }
            .face(inFront(row, of: page, on: host), grip)
            .contentShape(.rect).opacity(host.online ? 1 : 0.6)
        }
        .buttonStyle(.plain).padding(.horizontal, size.outside)
        .accessibilityLabel(Text(verbatim: helper.name))
        .accessibilityValue(told(helper.state, helper.line, nil))
        .accessibilityIdentifier("helper-\(helper.id)")
        .accessibilityActions { tabMenu(host, helper.id, mark: nil, grouped: false) }
        .rowMenu(row, on: host) { tabMenu(host, helper.id, mark: nil) }
    }

    /// A shell of an SSH computer, by the name of its tab.
    private func shell(_ id: TerminalID, on host: Computer) -> some View {
        let terminal = host.terminals[id]
        let name = terminal.map { $0.menuName.isEmpty ? $0.facts.displayName : $0.menuName } ?? "SSH"
        let state = host.state(of: id)
        let lit = beside && fleet.expanded && host === fleet.current && host.selected == id
        return Button {
            go(on: host) { fleet.select(host, id) }
        } label: {
            HStack(spacing: 0) {
                Image(systemName: "apple.terminal").font(.system(size: size.mark * 0.85)).foregroundStyle(Ink.secondary)
                    .frame(width: size.column)
                Text(verbatim: name).font(.system(size: size.name)).lineLimit(type.isAccessibilitySize ? 2 : 1)
                    .padding(.leading, size.gap)
                Spacer(minLength: 8)
                if host.online { StatusGlyph(state: .init(state), size: size.sign) }
            }
            .padding(.horizontal, size.inside).frame(minHeight: size.single)
            .face(lit)
            .contentShape(.rect).opacity(host.online ? 1 : 0.6)
        }
        .buttonStyle(.plain).padding(.horizontal, size.outside)
        .accessibilityLabel(Text(verbatim: name))
        .accessibilityValue(Text(verbatim: state.spoken ?? ""))
        .accessibilityIdentifier("shell-row-\(id)")
        .accessibilityActions { tabMenu(host, id, mark: nil, grouped: false) }
        .contextMenu { tabMenu(host, id, mark: nil) }
    }

    /// What a workspace's row offers past its marks: the row itself, its
    /// group, what starts from it, and taking it away. `heading`: of its
    /// project; one whose own folder is not in the list has no more than the
    /// first two. `flat`: as VoiceOver's actions, which have no menus.
    @ViewBuilder private func actions(
        _ entry: ListEntry, of page: ListPage, _ host: Computer, heading: Bool = false, mute: MarkedRow? = nil,
        flat: Bool = false
    ) -> some View {
        if let item = entry.row.workspace {
            let whole = !heading || entry.own
            Section {
                let pinned = heading && entry.lifted || whole && entry.pinned
                let pin = pinning(entry, host, heading: heading)
                if pinned || pin != nil {
                    Button(pinned ? "Unpin" : "Pin to Top", systemImage: pinned ? "pin.slash" : "pin") {
                        if pinned { unpin(entry, host, heading: heading) } else { pin?() }
                    }
                }
                if heading, entry.archived {
                    Button("Restore", systemImage: "tray.and.arrow.up") {
                        marking.flag(host, entry.root, .archived, false, done: String(localized: "Restored to the list."))
                    }
                } else if heading, host.projects.catalog?.arranges == true {
                    Button("Archive", systemImage: "archivebox") {
                        marking.flag(
                            host, entry.root, .archived, true,
                            done: String(localized: "Archived. Its folder and Terminals stay as they are."))
                    }
                }
                if whole, host.projects.catalog?.workspaceTasks == true {
                    Button("Rename Workspace…", systemImage: "pencil") {
                        fleet.panel = .name(.workspace(host.id, item.id.word))
                    }
                }
                if let mute, host.keepsList { MuteItem(host: host, row: mute, marking: marking) }
                if whole { SleepItem(host: host, terminals: entry.row.terminals, flat: flat, say: marking.say) }
            }
            Section {
                if heading, !entry.archived { GroupChoice(entry: entry, arranger: arranger(host), flat: flat) }
                if flat {
                    let thing = heading ? ListThing.project(entry.root) : .workspace(item.id.word)
                    StepItems(thing: thing, page: page, arranger: arranger(host))
                }
            }
            if whole {
                Section {
                    Button("New Tab", systemImage: "plus") { fleet.openProject(item, on: host) }
                    if host.projects.canStart(in: item) {
                        Button("New Workspace from Here…", systemImage: "arrow.triangle.branch") {
                            fleet.startBranch(from: item, on: host)
                        }
                    }
                    JoinItems(host: host, item: item, marking: marking, flat: flat)
                }
                Section {
                    // Asked beside the row, with what goes and what stays.
                    let delete = { deleting = RowAsk(host: host.id, row: .workspace(item.id.word)) }
                    if item.canDelete {
                        Button("Delete…", systemImage: "trash", role: .destructive, action: delete)
                    } else {
                        Button(
                            host.removesProject(item) ? "Remove from Moonship…" : "Remove from List…",
                            systemImage: "minus.circle", role: .destructive, action: delete)
                    }
                }
            }
        } else {
            Button("New Tab", systemImage: "plus") { fleet.newTerminal(on: host) }
        }
    }

    /// What puts a row before the others: a project itself, for every device
    /// of a computer that keeps that; else a Terminal that is open in it.
    private func pinning(_ entry: ListEntry, _ host: Computer, heading: Bool) -> (() -> Void)? {
        if heading, host.projects.catalog?.arranges == true {
            return { marking.flag(host, entry.root, .pinned, true) }
        }
        guard !heading || entry.own else { return nil }
        return entry.row.terminals.first { host.terminals[$0] != nil }.map { id in { host.perform(.pin(id, true)) } }
    }

    /// Takes away all that puts a row there.
    private func unpin(_ entry: ListEntry, _ host: Computer, heading: Bool) {
        if heading, entry.lifted { marking.flag(host, entry.root, .pinned, false) }
        guard !heading || entry.own else { return }
        for id in entry.row.terminals where host.layout.pins.contains(id) { host.perform(.pin(id, false)) }
    }

    /// Asks beside a row until when it is snoozed.
    private func ask(_ host: Computer, _ row: MarkedRow) {
        snoozing = RowAsk(host: host.id, row: row)
    }

    /// Whether a workspace's row is asked whether it is deleted.
    private func asked(_ host: Computer, _ entry: ListEntry) -> Binding<Bool> {
        let ask = entry.row.workspace.map { RowAsk(host: host.id, row: .workspace($0.id.word)) }
        return Binding(
            get: { ask != nil && deleting == ask },
            set: { if $0 { deleting = ask } else if deleting == ask { deleting = nil } })
    }

    /// A row's swipes and its question of when to snooze it.
    private func rowMarks(_ host: Computer, _ row: MarkedRow?) -> RowSwipes {
        RowSwipes(
            host: host, row: row, marking: marking,
            snoozing: Binding(
                get: { row.flatMap { snoozing == RowAsk(host: host.id, row: $0) ? $0 : nil } },
                set: { if $0 == nil, let row, snoozing == RowAsk(host: host.id, row: row) { snoozing = nil } }),
            ask: { ask(host, $0) })
    }
}

/// A row's swipes: Done on its leading side, the whole way across too;
/// Snooze, and for a workspace Archive, on its trailing one. Nothing asks
/// but Snooze, beside the row, until when.
private struct RowSwipes: ViewModifier {
    let host: Computer
    let row: MarkedRow?
    let marking: ListMarking
    @Binding var snoozing: MarkedRow?
    let ask: (MarkedRow) -> Void

    private var swipes: MarkedRow? {
        guard let row, host.keepsList, host.online, host.putAway(row) == nil else { return nil }
        return row
    }

    func body(content: Content) -> some View {
        content
            .swipeActions(edge: .leading, allowsFullSwipe: true) {
                if let row = swipes {
                    Button {
                        marking.done(host, row)
                    } label: {
                        Label("Done", systemImage: "checkmark")
                    }
                    .tint(Ink.done)
                    .accessibilityIdentifier("swipe-done")
                }
            }
            .swipeActions(edge: .trailing, allowsFullSwipe: false) {
                if let row = swipes {
                    if row.isWorkspace {
                        Button {
                            marking.archive(host, row)
                        } label: {
                            Label("Archive", systemImage: "archivebox")
                        }
                        .tint(Color(white: 0.42))
                        .accessibilityIdentifier("swipe-archive")
                    }
                    Button {
                        ask(row)
                    } label: {
                        Label("Snooze", systemImage: "clock")
                    }
                    .tint(.indigo)
                    .accessibilityIdentifier("swipe-snooze")
                }
            }
            .askBeside(Text("Snooze until"), item: $snoozing) { row in
                ForEach(SnoozeChoice.allCases) { choice in
                    if choice.until() != nil {
                        Button(choice.title) { marking.snooze(host, row, choice) }
                    }
                }
            }
    }
}

extension View {
    /// A row as the list draws it: edge to edge, with no line under it, on
    /// the list's own ground.
    fileprivate func listLine() -> some View {
        listRowInsets(EdgeInsets()).listRowSeparator(.hidden).listRowBackground(Color.clear)
    }
}

/// When the list asks what plans have left: anew each time it comes into
/// sight or a computer can be asked.
private struct PlanAsking: Equatable {
    let seen: Bool
    let computers: Set<UUID>
}

/// When the list reads the SSH computers' sessions anew.
private struct SessionsAsking: Equatable {
    struct Key: Equatable {
        let id: UUID
        let tool: Multiplexer
        let online: Bool
        /// The session in front, whose tabs are shown.
        let front: String?
        /// How many tabs are open on this phone: one more may be a new session.
        let open: Int
    }
    let seen: Bool
    let asked: UUID
    let computers: [Key]
}

/// Names the search field in the bar over a list, so the tests can find
/// it by name as they find every other control.
struct SearchFieldName: UIViewRepresentable {
    let id: String

    func makeUIView(context: Context) -> Probe { Probe(id: id) }
    func updateUIView(_ probe: Probe, context: Context) { probe.name() }

    final class Probe: UIView {
        let id: String

        init(id: String) {
            self.id = id
            super.init(frame: .zero)
            isHidden = true
            isUserInteractionEnabled = false
        }

        required init?(coder: NSCoder) { nil }

        override func didMoveToWindow() {
            super.didMoveToWindow()
            guard window != nil else { return }
            name()
            // The bar takes its field once it is laid out.
            Task { @MainActor [weak self] in
                try? await Task.sleep(for: .milliseconds(400))
                self?.name()
            }
        }

        func name() {
            var next: UIResponder? = self
            while let responder = next {
                if let controller = responder as? UIViewController {
                    let items = [controller.navigationItem, controller.parent?.navigationItem]
                    if let field = items.lazy.compactMap({ $0?.searchController?.searchBar.searchTextField }).first {
                        if field.accessibilityIdentifier != id { field.accessibilityIdentifier = id }
                        return
                    }
                }
                next = responder.next
            }
        }
    }
}

/// The menu of a row that a person can hold. A pointer's second button, the
/// keyboard and VoiceOver open it by the system's own way. For a finger, which
/// would lose the row to it, the list opens it once the row is let go of where
/// it was (`ListCarrier`): for that it stands at both edges of the row that is
/// held, from which it opens away from the row's words.
private struct RowMenu<Items: View>: ViewModifier {
    let place: ListPlace
    @ViewBuilder let items: () -> Items
    @Environment(Fleet.self) private var fleet
    @Environment(\.pictured) private var pictured

    func body(content: Content) -> some View {
        let held = fleet.moving.held == place && !pictured
        content.contextMenu(menuItems: items)
            .background(alignment: .top) { if held { door } }
            .background(alignment: .bottom) { if held { door } }
    }

    private var door: some View { RowDoor(items: items).equatable().id(fleet.moving.holds) }
}

/// What a row that is held opens its menu with. The menu stays as it was when
/// the row was taken hold of, whatever the list is told meanwhile: where a menu
/// is made anew while a finger is down on it, that press is lost. What of it
/// looks for itself is kept apart from the rest for the same reason, as in
/// `MuteItem`.
struct RowDoor<Items: View>: View, Equatable {
    @State private var items: Items

    init(@ViewBuilder items: () -> Items) { _items = State(initialValue: items()) }

    nonisolated static func == (a: Self, b: Self) -> Bool { true }

    /// On glass of its own, which nobody sees: the system has a menu grow out
    /// of the glass its button lies on, and takes that from sight while the menu
    /// is open. Beside the work the whole list lies on one.
    var body: some View {
        GlassEffectContainer {
            Menu {
                items
            } label: {
                Color.clear.frame(height: 1)
            }
            .glassEffect(.clear, in: .rect)
        }
        .opacity(0.02).allowsHitTesting(false).accessibilityHidden(true)
    }
}

extension View {
    /// The menu of a row that can be held.
    fileprivate func rowMenu<Items: View>(
        _ row: ListRow, on host: Computer, @ViewBuilder _ items: @escaping () -> Items
    ) -> some View {
        modifier(RowMenu(place: ListPlace(host: host.id, row: row.id), items: items))
    }

    /// The soft face under the row open beside the work, as a sidebar marks
    /// the one chosen, with the row's words in inks for it. `grip` stands
    /// behind it, as large.
    fileprivate func face(_ lit: Bool, _ grip: RowGrip? = nil) -> some View {
        background {
            RoundedRectangle(cornerRadius: 12).fill(lit ? Color.primary.opacity(0.12) : .clear)
            grip
        }
        .transformEnvironment(\.wordsGround) { if lit { $0 = .chosen } }
    }
}
