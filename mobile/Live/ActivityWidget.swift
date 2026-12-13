import ActivityKit
import SwiftUI
import WidgetKit

@main
struct MoonshipWidgets: WidgetBundle {
    var body: some Widget {
        ActivityWidget()
        ShortcutWidget()
        OpenControl()
    }
}

struct ActivityWidget: Widget {
    var body: some WidgetConfiguration {
        ActivityConfiguration(for: FleetActivity.self) { context in
            ActivityCard(context: context)
                .widgetURL(LaunchScreen.activity.link)
        } dynamicIsland: { context in
            island(context)
        }
        .supplementalActivityFamilies([.small, .medium])
    }

    private struct ActivityCard: View {
        let context: ActivityViewContext<FleetActivity>
        @Environment(\.activityFamily) private var family
        var body: some View {
            if family == .small {
                SmallActivity(state: context.state, stale: context.isStale)
            } else {
                HStack(spacing: 16) {
                    OrbitGauge().frame(width: 48, height: 48)
                    VStack(alignment: .leading, spacing: 6) {
                        HStack {
                            Text("Moonship").font(.headline)
                            Spacer()
                            if context.isStale || context.state.online == 0 {
                                Label("Last update", systemImage: "clock").font(.caption)
                            } else {
                                Image(systemName: "waveform.path").foregroundStyle(.mint)
                            }
                        }
                        Counts(state: context.state)
                    }
                }
                .foregroundStyle(.white)
                .padding(.horizontal, 18).padding(.vertical, 16)
                .activityBackgroundTint(Color(red: 0.054, green: 0.063, blue: 0.115))
                .activitySystemActionForegroundColor(.white)
            }
        }
    }

    private func island(_ context: ActivityViewContext<FleetActivity>) -> DynamicIsland {
        DynamicIsland {
            DynamicIslandExpandedRegion(.leading) {
                HStack(spacing: 6) {
                    OrbitGauge().frame(width: 28, height: 28)
                    Text("Moonship").font(.headline)
                }.padding(.leading, 6)
            }
            DynamicIslandExpandedRegion(.trailing) {
                if context.isStale || context.state.online == 0 {
                    Image(systemName: "clock").foregroundStyle(.secondary).padding(6)
                } else {
                    Image(systemName: "waveform").foregroundStyle(.mint).padding(6)
                }
            }
            DynamicIslandExpandedRegion(.bottom) {
                Counts(state: context.state).padding(.horizontal, 12).padding(.top, 4)
            }
        } compactLeading: {
            OrbitGauge().frame(width: 23, height: 22)
        } compactTrailing: {
            if context.isStale || context.state.online == 0 {
                Image(systemName: "clock")
            } else {
                let needs = context.state.waiting != 0
                HStack(spacing: 3) {
                    Image(systemName: needs ? "hand.raised.fill" : "waveform")
                    Text(verbatim: String(needs ? context.state.waiting : context.state.working))
                        .monospacedDigit()
                }
                .foregroundStyle(needs ? Color.orange : Color.mint)
            }
        } minimal: {
            if context.state.waiting > 0 && !context.isStale {
                Image(systemName: "hand.raised.fill").foregroundStyle(.orange)
            } else {
                OrbitGauge().frame(width: 22, height: 22)
            }
        }
        .widgetURL(LaunchScreen.activity.link)
        .keylineTint(Color(red: 0.66, green: 0.72, blue: 1))
    }
}

private struct Counts: View {
    let state: FleetActivity.ContentState
    var body: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 14) {
                metric("Working", state.working, .mint)
                metric("Waiting", state.waiting, .orange)
                metric("Done", state.finished, Color(red: 0.75, green: 0.8, blue: 1))
            }.fixedSize(horizontal: true, vertical: false)
            HStack(spacing: 14) {
                Label("\(state.working)", systemImage: "waveform").foregroundStyle(.mint)
                Label("\(state.waiting)", systemImage: "hand.raised.fill").foregroundStyle(.orange)
                Label("\(state.finished)", systemImage: "checkmark.circle")
            }
        }.monospacedDigit()
    }
    private func metric(_ title: LocalizedStringKey, _ value: Int, _ color: Color) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(verbatim: String(value)).font(.title3.bold()).foregroundStyle(color)
            Text(title).font(.caption.weight(.medium))
        }
    }
}

private struct OrbitGauge: View {
    var body: some View {
        GeometryReader { geo in
            let side = min(geo.size.width, geo.size.height)
            ZStack {
                Circle().fill(
                    LinearGradient(
                        colors: [.white, Color(red: 0.49, green: 0.56, blue: 0.92)],
                        startPoint: .topLeading, endPoint: .bottomTrailing)
                )
                .frame(width: side * 0.69, height: side * 0.69)
                Ellipse().stroke(.white.opacity(0.91), lineWidth: max(1, side * 0.054))
                    .frame(width: side * 0.97, height: side * 0.28).rotationEffect(.degrees(-22))
                Circle().fill(.orange).frame(width: side / 7, height: side / 7).offset(x: -side * 0.3, y: side * 0.22)
            }.frame(width: geo.size.width, height: geo.size.height)
        }.accessibilityHidden(true)
    }
}
