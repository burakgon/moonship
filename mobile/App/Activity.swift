import ActivityKit
import MoonshipBridge
import SwiftUI
import UserNotifications

struct ActivityRow: Identifiable {
    enum Section: Int, CaseIterable {
        case waiting, working, finished, offline
        var title: LocalizedStringKey {
            switch self {
            case .waiting: "Attention"
            case .working: "Working"
            case .finished: "Done"
            case .offline: "Offline"
            }
        }
    }
    let host: Computer
    let facts: Facts
    let section: Section
    let id: String
    let terminal: Terminal?
    let connection: UUID

    @MainActor init?(host: Computer, facts: Facts) {
        guard facts.exitStatus == nil else { return nil }
        let status: Section
        switch facts.attentionStatus {
        case "blocked", "error": status = .waiting
        case "working": status = .working
        case "done": status = .finished
        default: return nil
        }
        section = host.online ? status : .offline
        self.host = host
        self.facts = facts
        terminal = host.terminals[facts.id]
        connection = host.connectionID
        id = host.id.uuidString + "-" + connection.uuidString + "-" + String(facts.id)
    }
}

extension Fleet {
    var activityRows: [ActivityRow] {
        computers.flatMap { host in
            host.layout.ordered.compactMap { id in
                host.facts[id].flatMap { ActivityRow(host: host, facts: $0) }
            }
        }
    }

    // Questions come first, even when a completed job appeared earlier in
    // the sidebar. Preserve the sidebar's order within each group.
    var attention: [ActivityRow] {
        var waiting = [ActivityRow]()
        var unread = [ActivityRow]()
        for host in computers where host.online {
            for id in host.layout.ordered {
                guard let facts = host.facts[id], facts.needsAttention,
                    facts.attentionStatus == "blocked" || host.layout.unseen.contains(id),
                    let row = ActivityRow(host: host, facts: facts), row.terminal != nil
                else { continue }
                if row.section == .waiting { waiting.append(row) } else { unread.append(row) }
            }
        }
        return waiting + unread
    }

    // Recheck the target when a finger lifts. A connection or a terminal
    // could have been replaced since SwiftUI drew the button.
    @discardableResult
    func openActivity(_ entry: ActivityRow) -> Bool {
        let host = entry.host
        guard started, !finished, !locked, !suspended, computers.contains(where: { $0 === host }),
            entry.connection == host.connectionID, let terminal = entry.terminal,
            host.terminals[entry.facts.id] === terminal, let facts = host.facts[entry.facts.id],
            facts.exitStatus == nil, facts.attentionStatus == entry.facts.attentionStatus,
            facts.attentionKind == entry.facts.attentionKind, facts.questionRevision == entry.facts.questionRevision,
            host.online == (entry.section != .offline)
        else { return false }
        select(host, facts.id)
        return true
    }

    func nextWaitingAgent() {
        let entries = attention.filter { $0.section == .waiting }
        guard !entries.isEmpty else {
            panel = .activity
            return
        }
        let index = entries.firstIndex { $0.host === current && $0.facts.id == current?.selected }
        let entry = entries[index.map { ($0 + 1) % entries.count } ?? 0]
        let keyboard = currentTerminal?.keyboard == true
        if openActivity(entry), keyboard { currentTerminal?.keyboard = true }
    }

    var snapshot: FleetActivity.ContentState {
        var counts = FleetActivity.ContentState()
        let sources = windows.liveHosts(for: self)
        counts.online = sources.count
        for host in sources {
            for id in host.layout.ordered {
                guard let facts = host.facts[id], let row = ActivityRow(host: host, facts: facts) else { continue }
                switch row.section {
                case .waiting: counts.waiting += 1
                case .working: counts.working += 1
                case .finished: counts.finished += 1
                case .offline: break
                }
            }
        }
        return counts
    }
}

@MainActor @Observable
final class LiveStatus {
    static let shared = LiveStatus()
    typealias SystemActivity = Activity<FleetActivity>
    private(set) var activityID: String?
    @ObservationIgnored private var monitor: Task<Void, Never>?
    var issue: String?

    private init() {
        if let previous = SystemActivity.activities.first { watch(previous) }
    }

    private func watch(_ item: SystemActivity) {
        activityID = item.id
        monitor?.cancel()
        monitor = Task { [weak self] in
            for await state in item.activityStateUpdates {
                guard !Task.isCancelled else { break }
                if state == .ended || state == .dismissed {
                    if self?.activityID == item.id { self?.activityID = nil }
                    break
                }
            }
        }
    }

    private func content(_ snapshot: FleetActivity.ContentState) -> ActivityContent<FleetActivity.ContentState> {
        ActivityContent(
            state: snapshot, staleDate: Date().addingTimeInterval(90),
            relevanceScore: snapshot.waiting > 0 ? 90 : 40)
    }

    func start(_ snapshot: FleetActivity.ContentState) {
        guard activityID == nil else { return }
        guard ActivityAuthorizationInfo().areActivitiesEnabled else {
            issue = String(localized: "Allow Live Activities for Moonship in Settings.")
            return
        }
        do {
            watch(try SystemActivity.request(attributes: FleetActivity(), content: content(snapshot)))
        } catch { issue = error.localizedDescription }
    }

    func stop() {
        guard let id = activityID else { return }
        activityID = nil
        monitor?.cancel()
        monitor = nil
        Task { await Self.end(id) }
    }

    private nonisolated static func end(_ id: String) async {
        let item = SystemActivity.activities.first { $0.id == id }
        await item?.end(nil, dismissalPolicy: .immediate)
    }

    private nonisolated static func update(_ id: String, _ content: ActivityContent<FleetActivity.ContentState>) async {
        let item = SystemActivity.activities.first { $0.id == id }
        await item?.update(content)
    }

    func refresh(_ state: FleetActivity.ContentState) async {
        guard let current = activityID else { return }
        // Coalesce the individual Facts packets of a Sidebar snapshot.
        try? await Task.sleep(for: .milliseconds(280))
        guard !Task.isCancelled, activityID == current else { return }
        await Self.update(current, content(state))
    }
}

struct LiveStatusUpdates: View {
    let fleet: Fleet
    @Environment(\.scenePhase) private var phase
    private let live = LiveStatus.shared

    var body: some View {
        if fleet.started, let id = live.activityID, fleet.windows.leads(fleet) {
            let state = fleet.snapshot
            Color.clear.frame(width: 0, height: 0)
                .task(id: state) { await live.refresh(state) }
                .task(id: phase) {
                    while !Task.isCancelled, phase == .active, live.activityID == id {
                        try? await Task.sleep(for: .seconds(60))
                        if !Task.isCancelled { await live.refresh(fleet.snapshot) }
                    }
                }
                .id(id)
        }
    }
}

struct ActivityList: View {
    @Environment(\.dynamicTypeSize) private var type
    private var stacked: Bool { type >= .xxLarge }
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.dismiss) private var dismiss
    @State private var query = ""
    @State private var filter: ActivityRow.Section?
    @State private var live = LiveStatus.shared

    var body: some View {
        let all = fleet.activityRows
        let search = CommandSearch(query)
        let rows = all.filter { entry in
            (filter == nil || entry.section == filter) && search.score(entry.facts, on: entry.host) != nil
        }
        List {
            if search.isEmpty || filter != nil {
                Section {
                    let layout =
                        stacked
                        ? AnyLayout(VStackLayout(spacing: 8))
                        : AnyLayout(HStackLayout(spacing: 8))
                    layout {
                        metric(
                            .waiting, count: all.filter { $0.section == .waiting }.count,
                            color: StatusInk.waiting.color,
                            icon: "hand.raised.fill")
                        metric(
                            .working, count: all.filter { $0.section == .working }.count, color: theme.tint,
                            icon: "waveform")
                        metric(
                            .finished, count: all.filter { $0.section == .finished }.count,
                            color: StatusInk.finished.color,
                            icon: "checkmark")
                    }.padding(.vertical, 4)
                }.listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
            }
            if search.isEmpty && filter == nil {
                Section {
                    NavigationLink {
                        AgentInboxView(pushed: true)
                    } label: {
                        Label("Agent Inbox", systemImage: "tray").font(.body.weight(.medium))
                            .frame(minHeight: 40)
                    }.accessibilityIdentifier("activity-inbox")
                }
            }
            ForEach(ActivityRow.Section.allCases, id: \.rawValue) { section in
                let entries = rows.filter { $0.section == section }
                if !entries.isEmpty {
                    Section(section.title) {
                        ForEach(entries) { entry in
                            Button {
                                if fleet.openActivity(entry) { dismiss() }
                            } label: {
                                HStack(spacing: 14) {
                                    if !type.isAccessibilitySize {
                                        Image(systemName: entry.facts.glyph).foregroundStyle(entry.facts.accent)
                                            .font(.body.weight(.medium)).frame(width: 26)
                                    }
                                    VStack(alignment: .leading, spacing: 3) {
                                        Text(verbatim: entry.facts.displayName).font(.headline).lineLimit(
                                            stacked ? nil : 1)
                                        Text(verbatim: entry.host.profile.name + " · " + entry.facts.subtitle)
                                            .font(.caption).foregroundStyle(theme.muted).lineLimit(stacked ? nil : 2)
                                        if !entry.facts.message.isEmpty {
                                            Text(verbatim: entry.facts.message).font(.subheadline).lineLimit(
                                                stacked ? nil : 3)
                                        }
                                    }
                                    Spacer(minLength: 0)
                                    if !entry.host.online {
                                        Image(systemName: "wifi.slash").accessibilityLabel("Offline")
                                    }
                                    if !type.isAccessibilitySize {
                                        Image(systemName: "arrow.up.right").font(.caption).foregroundStyle(theme.muted)
                                    }
                                }.frame(minHeight: 48).contentShape(.rect)
                            }.buttonStyle(.plain).accessibilityIdentifier("activity-entry-\(entry.id)")
                        }
                    }
                }
            }
            if rows.isEmpty {
                if query.isEmpty {
                    ContentUnavailableView("No activity", systemImage: "waveform.path")
                } else {
                    EmptySearch("No matching activity", text: $query, id: "activity")
                }
            }
            Section {
                if live.activityID == nil {
                    Button {
                        live.start(fleet.snapshot)
                    } label: {
                        activityLabel("Start Live Activity", icon: "dot.radiowaves.left.and.right")
                    }
                    .disabled(fleet.snapshot.online == 0).accessibilityIdentifier("start-activity")
                } else {
                    Button(role: .destructive) {
                        live.stop()
                    } label: {
                        activityLabel("End Live Activity", icon: "stop.circle")
                    }
                    .accessibilityIdentifier("end-activity")
                }
            } footer: {
                Text("The Lock Screen shows counts only. If iOS pauses Moonship, open the app for an update.")
                    .foregroundStyle(theme.muted)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }.sheetTitle("Activity")
            .toolbar {
                if let current = fleet.current {
                    ToolbarItemGroup(placement: .primaryAction) {
                        Button("Saved chats", systemImage: "clock.arrow.circlepath") {
                            fleet.panel = .savedChats(current.id)
                        }.accessibilityIdentifier("saved-chats")
                        Button("Agent usage", systemImage: "chart.bar.xaxis") {
                            fleet.panel = .usage(current.id)
                        }.accessibilityIdentifier("agent-usage")
                    }
                }
            }
            .listFilter("Name, agent or folder", text: $query, id: "activity")
            .scrollDismissesKeyboard(.immediately)
            .alert(
                "Live Activity", isPresented: Binding(get: { live.issue != nil }, set: { if !$0 { live.issue = nil } })
            ) {
                Button("OK", role: .cancel) {}
            } message: {
                Text(verbatim: live.issue ?? "")
            }
    }

    private func activityLabel(_ title: LocalizedStringKey, icon: String) -> some View {
        HStack {
            if !type.isAccessibilitySize { Image(systemName: icon) }
            Text(title).fixedSize(horizontal: false, vertical: true)
        }.font(.body)
    }

    private func metric(_ section: ActivityRow.Section, count: Int, color: Color, icon: String) -> some View {
        Button {
            filter = filter == section ? nil : section
        } label: {
            VStack(alignment: .leading, spacing: 8) {
                let title = Text(section.title).font(.caption.weight(.medium))
                HStack {
                    Image(systemName: icon).font(.subheadline).foregroundStyle(color)
                    if stacked { title.fixedSize(horizontal: false, vertical: true) }
                    Spacer(minLength: 0)
                    Text(verbatim: count.formatted()).font(.title3.weight(.bold).monospacedDigit())
                        .foregroundStyle(color).fixedSize()
                }
                if !stacked { title.lineLimit(2).minimumScaleFactor(0.85) }
            }.padding(12).frame(maxWidth: .infinity, minHeight: stacked ? 54 : 86, alignment: .leading)
                .background(color.opacity(0.1), in: .rect(cornerRadius: 18))
                .overlay { if filter == section { RoundedRectangle(cornerRadius: 18).stroke(color, lineWidth: 1.6) } }
        }.buttonStyle(.plain).accessibilityAddTraits(filter == section ? .isSelected : [])
            .accessibilityIdentifier("activity-section-\(section)")
    }
}
