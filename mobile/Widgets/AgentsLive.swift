import ActivityKit
import SwiftUI
import WidgetKit

/// The agents at work, on the Lock Screen and in the Dynamic Island. What it shows is as old as it says once the app
/// has not told anything new: then nobody is called at work any more.
struct AgentsLive: Widget {
    var body: some WidgetConfiguration {
        ActivityConfiguration(for: AgentsActivity.self) { context in
            AgentsFace(state: context.state, isOld: context.isStale)
                .padding(16)
                .activityBackgroundTint(nil)
                .widgetURL(Self.url(context.state))
        } dynamicIsland: { context in
            let state = context.state, old = context.isStale
            return DynamicIsland {
                DynamicIslandExpandedRegion(.leading) { MoonMark().frame(width: 36, height: 27).padding(.leading, 4) }
                DynamicIslandExpandedRegion(.trailing) {
                    if state.more > 0, !state.rows.isEmpty {
                        Text(verbatim: SystemWords.more(state.more)).font(.caption).foregroundStyle(.secondary)
                    }
                }
                DynamicIslandExpandedRegion(.bottom) {
                    AgentsFace(state: state, isOld: old, room: 2).padding(.horizontal, 4)
                }
            } compactLeading: {
                Image(systemName: Self.symbol(state, old)).foregroundStyle(Self.color(state, old))
                    .accessibilityLabel(Text(verbatim: AgentsFace.line(state, old)))
            } compactTrailing: {
                if state.isOver || old {
                    EmptyView()
                } else {
                    Text(verbatim: "\(state.asking > 0 ? state.asking : state.working)").monospacedDigit()
                }
            } minimal: {
                Image(systemName: Self.symbol(state, old)).foregroundStyle(Self.color(state, old))
                    .accessibilityLabel(Text(verbatim: AgentsFace.line(state, old)))
            }
            .widgetURL(Self.url(state))
        }
    }

    static func url(_ state: AgentsActivity.ContentState) -> URL? { state.first.map { SystemLink.open($0.id).url } }

    static func symbol(_ state: AgentsActivity.ContentState, _ old: Bool) -> String {
        if state.isOver { return "checkmark.circle.fill" }
        if old { return "clock" }
        return state.asking > 0 ? "hand.raised.fill" : "circle.dotted"
    }

    static func color(_ state: AgentsActivity.ContentState, _ old: Bool) -> Color {
        if state.isOver { return WidgetInk.done }
        if old { return .secondary }
        return state.asking > 0 ? WidgetInk.waiting : WidgetInk.working
    }
}

struct AgentsFace: View {
    let state: AgentsActivity.ContentState
    let isOld: Bool
    var room = 3

    /// How it stands, in a sentence.
    static func line(_ state: AgentsActivity.ContentState, _ old: Bool) -> String {
        if state.isOver { return String(localized: "Your agents are done.", table: "System") }
        if old { return SystemWords.asOf(state.at) }
        if state.asking > 0 { return SystemWords.waiting(state.asking) }
        return SystemWords.working(state.working)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            if state.rows.isEmpty || state.isOver {
                HStack(spacing: 8) {
                    Image(systemName: AgentsLive.symbol(state, isOld)).foregroundStyle(AgentsLive.color(state, isOld))
                    Text(verbatim: Self.line(state, isOld)).font(.headline)
                }
            } else {
                ForEach(state.rows.prefix(room)) { row($0) }
                if isOld {
                    Text(verbatim: SystemWords.asOf(state.at)).font(.caption).foregroundStyle(.secondary)
                } else if state.more > 0 {
                    Text(verbatim: SystemWords.more(state.more)).font(.caption).foregroundStyle(.secondary)
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func row(_ row: AgentsActivity.ContentState.Row) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Image(systemName: isOld ? "clock" : row.asks ? "hand.raised.fill" : "circle.dotted")
                .foregroundStyle(isOld ? .secondary : row.asks ? WidgetInk.waiting : WidgetInk.working)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 1) {
                Text(verbatim: row.title).font(.subheadline.weight(.semibold)).lineLimit(1).privacySensitive()
                Text(verbatim: said(row)).font(.caption).foregroundStyle(.secondary).lineLimit(1).privacySensitive()
            }
            Spacer(minLength: 4)
            if !isOld, let since = row.since {
                Text(timerInterval: since...since.addingTimeInterval(24 * 3600), countsDown: false)
                    .font(.caption).monospacedDigit().foregroundStyle(.secondary)
                    .multilineTextAlignment(.trailing).frame(maxWidth: 64, alignment: .trailing)
            }
        }
        .accessibilityElement(children: .combine)
    }

    private func said(_ row: AgentsActivity.ContentState.Row) -> String {
        let word = isOld ? "" : SystemWords.state(row.asks ? .waiting : .working)
        return row.line.isEmpty ? word : row.asks && !isOld ? word + ": " + row.line : row.line
    }
}
