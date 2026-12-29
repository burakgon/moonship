import ActivityKit
import CoreSpotlight
import MoonshipBridge
import SwiftUI
import WidgetKit

extension SystemRoster {
    /// How the computers of a window stand now. `isLocked`: without a name, a word or a way to any of them.
    @MainActor static func of(_ fleet: Fleet, isLocked: Bool, now: Date = .now) -> SystemRoster {
        let hosts = fleet.computers.filter { $0.profile.mode == .moonship }
        var found = [(row: Row, wrote: Double)]()
        var plans = [Plan]()
        for host in hosts {
            let computer = hosts.count > 1 ? fleet.computerName(host) : ""
            let ahead = host.clockOffset ?? 0
            let listing = host.listing
            for entry in listing.entries(now: host.clock(at: now)) {
                for agent in entry.agents where agent.talks {
                    guard let token = Destination.token(profile: host.profile, id: agent.id) else { continue }
                    let state = host.online ? State(agent.state) : .unknown
                    let time = entry.each ? agent.time : entry.time.or(later: agent.time)
                    let row = Row(
                        id: token, chat: host.layout.chats[agent.id] ?? host.layout.talks[agent.id],
                        title: String(agent.name.prefix(80)),
                        place: [entry.place == .loose ? "" : entry.project, computer].filter { !$0.isEmpty }
                            .joined(separator: " · "),
                        line: state == .unknown || state == .resting
                            ? "" : String((agent.said.isEmpty ? host.says(agent.id) : agent.said).prefix(120)),
                        state: state, since: agent.ago.map { now.addingTimeInterval(-Double($0)) })
                    found.append((row, Double(time.wrote) - ahead))
                }
            }
            for profile in UsageList.shown(host.agentProfiles ?? [], plans: host.plans) {
                guard let reading = host.plans[profile.id] else { continue }
                func date(_ time: UInt64?) -> Date? { time.map { Date(timeIntervalSince1970: Double($0) - ahead) } }
                plans.append(
                    Plan(
                        id: host.id.uuidString + profile.id, title: profile.title, place: computer,
                        windows: reading.windows.map {
                            .init(name: PlanWords.name($0), used: $0.used, resets: date($0.resets))
                        }, read: date(reading.read)))
            }
        }
        var rows = found.enumerated().sorted { ($1.element.wrote, $0.offset) < ($0.element.wrote, $1.offset) }
            .map(\.element.row)
        if isLocked {
            rows = rows.enumerated().map { Row(id: String($0.offset), state: $0.element.state, since: $0.element.since) }
            for at in plans.indices { (plans[at].place) = "" }
        }
        return SystemRoster(at: now, isLocked: isLocked, rows: rows, plans: plans)
    }
}

extension SystemRoster.State {
    init(_ state: WorkspaceState) {
        self =
            switch state {
            case .waiting, .planNeedsYou: .waiting
            case .failed: .failed
            case .working, .waking: .working
            case .done: .done
            case .asleep, .quiet, .plan: .resting
            }
    }
}

/// Tells the system what goes on, for what it shows outside of the app: the widgets, the Lock Screen and the Dynamic
/// Island, and the phone's search. It follows the window that began first, and does so for as long as the app is
/// awake: what it told last says when that was.
@MainActor final class SystemTeller {
    static let shared = SystemTeller()

    /// What it told last.
    private(set) var told: SystemRoster?
    /// Where the widgets read it. It is written beside the screen, one after the other.
    private let group: SystemGroup
    private let keeps = DispatchQueue(label: "moonship.roster", qos: .utility)
    private var kept = Date.distantPast
    private var waits: Task<Void, Never>?
    private var beats: Task<Void, Never>?
    private var drawn = Date.distantPast
    private var indexed: [[String]]?
    private let live = LiveAgents()

    init(group: SystemGroup = .shared) { self.group = group }

    /// Once, as the app starts.
    func begin() {
        guard beats == nil else { return }
        beats = Task { [weak self] in
            while !Task.isCancelled {
                try? await Task.sleep(for: .seconds(20))
                self?.look(drawing: false)
            }
        }
        look()
    }

    /// Something changed: at most once a second it is looked at.
    func soon(atOnce: Bool = false) {
        if atOnce {
            waits?.cancel()
            waits = nil
            return look()
        }
        guard waits == nil else { return }
        waits = Task { [weak self] in
            try? await Task.sleep(for: .seconds(1))
            guard !Task.isCancelled, let self else { return }
            waits = nil
            look()
        }
    }

    /// The app leaves the front: what the widgets show is as new as it can be.
    func leaves() {
        drawn = .distantPast
        look()
    }

    private func look(drawing: Bool = true) {
        guard beats != nil else { return }
        let roster: SystemRoster? = withObservationTracking {
            // Nothing is known before the first window has begun: what was told last stands, with its time.
            ProfileWindows.shared.active.map { SystemRoster.of($0, isLocked: Preferences.shared.lock) }
        } onChange: { [weak self] in
            Task { @MainActor in self?.soon() }
        }
        guard let roster else {
            if Preferences.shared.lock { forgetNames() }
            return
        }
        var before = told
        before?.at = roster.at
        let changed = before != roster
        told = roster
        let draws = drawing && (changed || drawn == .distantPast)
        // Where nothing changed, only the time of it is told, now and then.
        if changed || draws || roster.at.timeIntervalSince(kept) > 60 { keep(roster, drawing: draws) }
        index(roster)
        live.show(roster, wanted: Preferences.shared.atWork)
    }

    private func keep(_ roster: SystemRoster, drawing: Bool) {
        kept = roster.at
        keeps.async { [group] in
            guard roster.write(to: group), drawing else { return }
            Task { @MainActor in self.draw() }
        }
    }

    /// The app is locked before a window has begun: what an open one told before has names.
    private func forgetNames() {
        guard var last = SystemRoster.read(from: group), !last.isLocked else { return }
        last.isLocked = true
        last.rows = last.rows.enumerated().map { .init(id: String($0.offset), state: $0.element.state, since: $0.element.since) }
        for at in last.plans.indices { last.plans[at].place = "" }
        if last.write(to: group) { draw() }
        index(last)
    }

    /// The widgets are drawn anew, some seconds apart: the system counts how often.
    private func draw() {
        let wait = 5 - Date.now.timeIntervalSince(drawn)
        guard wait <= 0 else {
            Task { [weak self] in
                try? await Task.sleep(for: .seconds(wait))
                guard let self, Date.now.timeIntervalSince(drawn) >= 5 else { return }
                draw()
            }
            return
        }
        drawn = .now
        WidgetCenter.shared.reloadAllTimelines()
    }

    // MARK: The phone's search

    static let domain = "conversations"

    private func index(_ roster: SystemRoster) {
        let now = roster.isLocked ? [] : roster.rows.map { [$0.id, $0.title, $0.place] }
        guard now != indexed else { return }
        indexed = now
        let items = now.map { row in
            let about = CSSearchableItemAttributeSet(contentType: .message)
            (about.title, about.contentDescription) = (row[1], row[2])
            return CSSearchableItem(uniqueIdentifier: row[0], domainIdentifier: Self.domain, attributeSet: about)
        }
        Task {
            let index = CSSearchableIndex.default()
            try? await index.deleteSearchableItems(withDomainIdentifiers: [Self.domain])
            if !items.isEmpty { try? await index.indexSearchableItems(items) }
        }
    }
}

/// The one Live Activity: who is at work, what each does and for how long, and who asks. The app begins it, and keeps
/// it for as long as it is awake; once it has told nothing for a minute, it says how old it is instead.
@MainActor final class LiveAgents {
    static let fresh: TimeInterval = 60
    /// Who asked longer ago than this is no news for the Lock Screen.
    nonisolated static let recent: TimeInterval = 2 * 3600

    private var activity: Activity<AgentsActivity>?
    private var isAdopted = false
    private var last: AgentsActivity.ContentState?
    private var turn: Task<Void, Never>?

    /// What it shows of these; nil: nobody works and nobody asks.
    nonisolated static func content(_ roster: SystemRoster, begun: Bool) -> AgentsActivity.ContentState? {
        let working = roster.rows(.working)
        let asking = roster.rows(.waiting).filter { row in
            row.since.map { roster.at.timeIntervalSince($0) < recent } ?? false
        }
        // One that only asks begins none: its alert says it.
        guard !working.isEmpty || begun && !asking.isEmpty else { return nil }
        let rows = roster.isLocked
            ? []
            : (asking + working).prefix(3).map { row in
                AgentsActivity.ContentState.Row(
                    id: row.id, title: String(row.title.prefix(60)), line: String(row.line.prefix(80)),
                    asks: row.state == .waiting, since: row.since)
            }
        return .init(rows: Array(rows), working: working.count, asking: asking.count, at: roster.at)
    }

    func show(_ roster: SystemRoster, wanted: Bool) {
        if !isAdopted {
            isAdopted = true
            // What an earlier run of the app left is gone on with.
            let left = Activity<AgentsActivity>.activities
            activity = left.first
            for other in left.dropFirst() { end(other, nil) }
        }
        if let activity, activity.activityState == .dismissed || activity.activityState == .ended { self.activity = nil }
        guard wanted else {
            if let activity { end(activity, nil) }
            (activity, last) = (nil, nil)
            return
        }
        guard let content = Self.content(roster, begun: activity != nil) else {
            guard let activity else { return }
            // Of a computer that is not reached nobody knows: what stands there grows old by itself.
            if roster.rows.contains(where: { $0.state == .unknown }) || roster.rows.isEmpty { return }
            end(activity, .init(at: roster.at, isOver: true))
            (self.activity, last) = (nil, nil)
            return
        }
        let shown = ActivityContent(state: content, staleDate: content.at.addingTimeInterval(Self.fresh))
        if let activity {
            last = content
            let (before, id) = (turn, activity.id)
            turn = Task {
                await before?.value
                await Self.update(id, shown)
            }
        } else if UIApplication.shared.applicationState == .active, ActivityAuthorizationInfo().areActivitiesEnabled {
            activity = try? Activity.request(attributes: AgentsActivity(), content: shown)
            last = content
        }
    }

    private func end(_ activity: Activity<AgentsActivity>, _ state: AgentsActivity.ContentState?) {
        let (before, id) = (turn, activity.id)
        turn = Task {
            await before?.value
            await Self.end(id, state)
        }
    }

    // One is found again by its name: it is no value to hand to another thread.
    nonisolated private static func update(_ id: String, _ shown: ActivityContent<AgentsActivity.ContentState>) async {
        for one in Activity<AgentsActivity>.activities where one.id == id { await one.update(shown) }
    }

    nonisolated private static func end(_ id: String, _ state: AgentsActivity.ContentState?) async {
        for one in Activity<AgentsActivity>.activities where one.id == id {
            await one.end(
                state.map { ActivityContent(state: $0, staleDate: nil) },
                dismissalPolicy: state == nil ? .immediate : .after(.now + 15 * 60))
        }
    }
}
