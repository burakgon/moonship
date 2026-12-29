import SwiftUI
import WidgetKit

@main
struct MoonshipWidgets: WidgetBundle {
    var body: some Widget {
        ConversationsWidget()
        PlansWidget()
        AgentsLive()
    }
}

struct RosterEntry: TimelineEntry {
    let date: Date
    let roster: SystemRoster?
}

/// The app writes what is shown and has the widgets drawn anew. In between they show it once more as it grows old.
struct RosterProvider: TimelineProvider {
    var read: @Sendable () -> SystemRoster? = { .read(in: SystemGroup.folder(SystemRoster.folder)) }

    func placeholder(in context: Context) -> RosterEntry { RosterEntry(date: .now, roster: .sample) }

    func getSnapshot(in context: Context, completion: @escaping (RosterEntry) -> Void) {
        completion(RosterEntry(date: .now, roster: context.isPreview ? read() ?? .sample : read()))
    }

    func getTimeline(in context: Context, completion: @escaping (Timeline<RosterEntry>) -> Void) {
        let roster = read()
        completion(Timeline(entries: Self.entries(roster, now: .now), policy: .never))
    }

    static func entries(_ roster: SystemRoster?, now: Date) -> [RosterEntry] {
        guard let roster, !roster.isOld(now) else { return [RosterEntry(date: now, roster: roster)] }
        return [
            RosterEntry(date: now, roster: roster),
            RosterEntry(date: roster.at.addingTimeInterval(SystemRoster.fresh + 1), roster: roster),
        ]
    }
}

extension SystemRoster {
    /// For the gallery of widgets, before Moonship was opened.
    static var sample: SystemRoster {
        SystemRoster(
            at: .now,
            rows: [
                Row(id: "1", title: "Fix the login page", place: "orbit", state: .waiting),
                Row(id: "2", title: "Write the notes", place: "notes", state: .working),
                Row(id: "3", title: "Update the tests", place: "orbit", state: .done),
            ],
            plans: [
                Plan(id: "1", title: "Claude Code", windows: [.init(name: "5h", used: 38), .init(name: "7d", used: 61)])
            ])
    }
}

/// The colours that the app gives a state.
enum WidgetInk {
    static let waiting = Color.orange, working = Color(rgb: 0x4f7dff), done = Color.green, failed = Color.red

    static func color(_ state: SystemRoster.State) -> Color {
        switch state {
        case .waiting: waiting
        case .failed: failed
        case .working: working
        case .done: done
        case .resting, .unknown: .secondary
        }
    }

    static func symbol(_ state: SystemRoster.State) -> String {
        switch state {
        case .waiting: "hand.raised.fill"
        case .failed: "exclamationmark.triangle.fill"
        case .working: "circle.dotted"
        case .done: "checkmark.circle.fill"
        case .resting, .unknown: "circle"
        }
    }
}

/// How true it is: the time it was so, and nothing newer.
private struct AsOf: View {
    let date: Date
    let now: Date
    var body: some View {
        Text(verbatim: SystemWords.asOf(date, now: now)).font(.caption2).foregroundStyle(.secondary).lineLimit(1)
            .minimumScaleFactor(0.8)
    }
}

/// Before the app has told anything.
private struct Nothing: View {
    var body: some View {
        VStack(spacing: 6) {
            MoonMark().frame(width: 40, height: 30)
            Text("Open Moonship to see your agents here.", tableName: "System").font(.caption)
                .multilineTextAlignment(.center).foregroundStyle(.secondary)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

// MARK: Conversations

struct ConversationsWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "conversations", provider: RosterProvider()) { entry in
            ConversationsFace(entry: entry).containerBackground(.background, for: .widget)
        }
        .configurationDisplayName(Text("Conversations", tableName: "System"))
        .description(Text("Which agents wait for you, are at work or are done.", tableName: "System"))
        .supportedFamilies([
            .systemSmall, .systemMedium, .systemLarge, .accessoryCircular, .accessoryRectangular, .accessoryInline,
        ])
    }
}

struct ConversationsFace: View {
    let entry: RosterEntry
    @Environment(\.widgetFamily) private var family

    var body: some View {
        if let roster = entry.roster {
            let waiting = roster.rows(.waiting, .failed).count, working = roster.rows(.working).count
            switch family {
            case .accessoryInline: Text(verbatim: Self.line(roster))
            case .accessoryCircular:
                VStack(spacing: 0) {
                    Image(systemName: waiting > 0 ? "hand.raised.fill" : "circle.dotted").font(.caption)
                    Text(verbatim: "\(waiting > 0 ? waiting : working)").font(.title3.weight(.semibold)).monospacedDigit()
                }
                .widgetAccentable()
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(Text(verbatim: Self.line(roster)))
            case .accessoryRectangular: rectangular(roster)
            case .systemSmall: small(roster)
            default: list(roster, room: family == .systemLarge ? 8 : 3)
            }
        } else {
            Nothing()
        }
    }

    /// The one sentence there is room for.
    static func line(_ roster: SystemRoster) -> String {
        let waiting = roster.rows(.waiting, .failed).count, working = roster.rows(.working).count
        let done = roster.rows(.done).count
        if waiting > 0 { return SystemWords.waiting(waiting) }
        if working > 0 { return SystemWords.working(working) }
        if done > 0 { return SystemWords.done(done) }
        return String(localized: "Nothing goes on.", table: "System")
    }

    private func rectangular(_ roster: SystemRoster) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(verbatim: Self.line(roster)).font(.headline).widgetAccentable().lineLimit(1).minimumScaleFactor(0.7)
            if let first = roster.inOrder.first, !first.title.isEmpty {
                Text(verbatim: first.title).lineLimit(1).privacySensitive()
            }
            AsOf(date: roster.at, now: entry.date)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .widgetURL(roster.inOrder.first.flatMap { roster.isLocked ? nil : SystemLink.open($0.id).url })
    }

    private func small(_ roster: SystemRoster) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            count(roster.rows(.waiting, .failed).count, String(localized: "Waiting for You", table: "System"), .waiting)
            count(roster.rows(.working).count, String(localized: "At Work", table: "System"), .working)
            count(roster.rows(.done).count, String(localized: "Done", table: "System"), .done)
            Spacer(minLength: 0)
            AsOf(date: roster.at, now: entry.date)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func count(_ number: Int, _ name: String, _ state: SystemRoster.State) -> some View {
        HStack(spacing: 6) {
            Image(systemName: WidgetInk.symbol(state)).foregroundStyle(number > 0 ? WidgetInk.color(state) : .secondary)
                .frame(width: 18)
            Text(verbatim: name).lineLimit(1).minimumScaleFactor(0.7)
            Spacer(minLength: 2)
            Text(verbatim: "\(number)").monospacedDigit().fontWeight(.semibold)
        }
        .font(.subheadline).foregroundStyle(number > 0 ? .primary : .secondary)
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder private func list(_ roster: SystemRoster, room: Int) -> some View {
        let rows = roster.inOrder
        VStack(alignment: .leading, spacing: 8) {
            if rows.isEmpty {
                Text("Nothing goes on.", tableName: "System").foregroundStyle(.secondary)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
            } else if roster.isLocked {
                count(roster.rows(.waiting, .failed).count, String(localized: "Waiting for You", table: "System"), .waiting)
                count(roster.rows(.working).count, String(localized: "At Work", table: "System"), .working)
                count(roster.rows(.done).count, String(localized: "Done", table: "System"), .done)
                Text("Unlock Moonship to see names.", tableName: "System").font(.caption).foregroundStyle(.secondary)
                Spacer(minLength: 0)
            } else {
                ForEach(rows.prefix(room)) { row in
                    Link(destination: SystemLink.open(row.id).url) { self.row(row) }
                }
                Spacer(minLength: 0)
            }
            HStack {
                AsOf(date: roster.at, now: entry.date)
                Spacer()
                if !roster.isLocked, rows.count > room {
                    Text(verbatim: SystemWords.more(rows.count - room)).font(.caption2).foregroundStyle(.secondary)
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    private func row(_ row: SystemRoster.Row) -> some View {
        HStack(spacing: 8) {
            Image(systemName: WidgetInk.symbol(row.state)).foregroundStyle(WidgetInk.color(row.state)).frame(width: 18)
                .accessibilityLabel(Text(verbatim: SystemWords.state(row.state)))
            Text(verbatim: row.title).lineLimit(1).privacySensitive()
            Spacer(minLength: 4)
            Text(verbatim: row.place).font(.caption).foregroundStyle(.secondary).lineLimit(1).privacySensitive()
                .layoutPriority(-1)
        }
        .font(.subheadline)
        .accessibilityElement(children: .combine)
    }
}

// MARK: Plans

struct PlansWidget: Widget {
    var body: some WidgetConfiguration {
        StaticConfiguration(kind: "plans", provider: RosterProvider()) { entry in
            PlansFace(entry: entry).containerBackground(.background, for: .widget)
                .widgetURL(SystemLink.plans.url)
        }
        .configurationDisplayName(Text("Plan Limits", tableName: "System"))
        .description(Text("What your agents’ plans have left, and when they start anew.", tableName: "System"))
        .supportedFamilies([.systemSmall, .systemMedium, .systemLarge, .accessoryRectangular, .accessoryCircular])
    }
}

struct PlansFace: View {
    let entry: RosterEntry
    @Environment(\.widgetFamily) private var family

    var body: some View {
        if let roster = entry.roster {
            if let first = roster.plans.first, let window = first.windows.max(by: { $0.used < $1.used }) {
                switch family {
                case .accessoryCircular:
                    Gauge(value: Double(left(window)), in: 0...100) {
                        Text(verbatim: window.name)
                    } currentValueLabel: {
                        Text(verbatim: "\(left(window))")
                    }
                    .gaugeStyle(.accessoryCircular)
                    .accessibilityLabel(Text(verbatim: first.title + " " + window.name))
                case .accessoryRectangular:
                    VStack(alignment: .leading, spacing: 1) {
                        Text(verbatim: first.title).font(.headline).widgetAccentable().lineLimit(1)
                        ForEach(Array(first.windows.prefix(2).enumerated()), id: \.offset) { _, window in
                            Text(verbatim: "\(window.name) · \(left(window))%").monospacedDigit().lineLimit(1)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                case .systemSmall: list(Array(roster.plans.prefix(1)), room: 3)
                case .systemMedium: list(Array(roster.plans.prefix(2)), room: 2)
                default: list(Array(roster.plans.prefix(4)), room: 3)
                }
            } else {
                VStack(spacing: 6) {
                    Text("No plan told what it has left.", tableName: "System").font(.caption)
                        .multilineTextAlignment(.center).foregroundStyle(.secondary)
                    AsOf(date: roster.at, now: entry.date)
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        } else {
            Nothing()
        }
    }

    /// One whose time came since it was read has begun anew.
    private func left(_ window: SystemRoster.Plan.Window) -> Int {
        window.resets.map { $0 <= entry.date } == true ? 100 : window.left
    }

    private func list(_ plans: [SystemRoster.Plan], room: Int) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            ForEach(plans) { plan in
                VStack(alignment: .leading, spacing: 4) {
                    HStack {
                        Text(verbatim: plan.title).font(.subheadline.weight(.semibold)).lineLimit(1)
                        Spacer(minLength: 2)
                        Text(verbatim: plan.place).font(.caption2).foregroundStyle(.secondary).lineLimit(1)
                            .privacySensitive()
                    }
                    ForEach(Array(plan.windows.prefix(room).enumerated()), id: \.offset) { _, window in bar(window) }
                }
            }
            Spacer(minLength: 0)
            if let read = plans.compactMap(\.read).min() { AsOf(date: read, now: entry.date) }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
    }

    private func bar(_ window: SystemRoster.Plan.Window) -> some View {
        let left = left(window)
        return VStack(alignment: .leading, spacing: 2) {
            HStack {
                Text(verbatim: window.name).lineLimit(1).minimumScaleFactor(0.8)
                Spacer(minLength: 2)
                Text("\(left)% left", tableName: "System").monospacedDigit().layoutPriority(1)
            }
            .font(.caption)
            ProgressView(value: Double(left), total: 100).tint(left < 1 ? .red : left < 25 ? .orange : .accentColor)
                .accessibilityHidden(true)
            if family != .systemMedium, let resets = window.resets, resets > entry.date {
                HStack(spacing: 3) {
                    Text("Renews", tableName: "System")
                    Text(resets, format: .dateTime.weekday(.abbreviated).hour(.twoDigits(amPM: .omitted)).minute())
                }
                .font(.caption2).foregroundStyle(.secondary)
            }
        }
        .accessibilityElement(children: .combine)
    }
}
