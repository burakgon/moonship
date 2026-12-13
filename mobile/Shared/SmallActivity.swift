import SwiftUI

/// Apple Watch and CarPlay share this family. Keep it glanceable with
/// the same count-only privacy boundary as the phone's lock screen.
struct SmallActivity: View {
    let state: FleetActivity.ContentState
    let stale: Bool
    private var delayed: Bool { stale || state.online == 0 }

    var body: some View {
        ViewThatFits {
            VStack(alignment: .leading, spacing: 3) {
                HStack(spacing: 5) {
                    Image(systemName: delayed ? "clock" : "moon.stars.fill")
                    if delayed { Text("Last update") } else { Text("Moonship") }
                }.font(.caption.weight(.semibold)).foregroundStyle(.secondary)
                counts
            }.fixedSize()
            HStack(spacing: 6) {
                if delayed { Image(systemName: "clock").foregroundStyle(.secondary) }
                counts
            }.fixedSize()
            HStack(spacing: 4) {
                if delayed { Image(systemName: "clock").foregroundStyle(.secondary) }
                counts
            }.dynamicTypeSize(...DynamicTypeSize.large).fixedSize()
            // Even with a single counter, a stale result must still say
            // what the number represents. The clock is a separate badge.
            HStack(spacing: 5) {
                if delayed { Image(systemName: "clock").foregroundStyle(.secondary) }
                if state.waiting > 0 {
                    metric("hand.raised.fill", state.waiting, .orange)
                } else if state.working > 0 {
                    metric("waveform", state.working, .mint)
                } else {
                    metric("checkmark.circle.fill", state.finished, .primary)
                }
            }.font(.subheadline.weight(.semibold))
                .lineLimit(1).minimumScaleFactor(0.6)
        }
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .frame(maxWidth: .infinity, alignment: .leading)
        .monospacedDigit()
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Working \(state.working), waiting \(state.waiting), done \(state.finished)")
        .accessibilityValue(delayed ? Text("Last update") : Text("Moonship"))
    }

    private var counts: some View {
        HStack(spacing: 11) {
            metric("hand.raised.fill", state.waiting, state.waiting == 0 ? .secondary : .orange)
            metric("waveform", state.working, .mint)
            metric("checkmark.circle.fill", state.finished, .secondary)
        }.font(.subheadline.weight(.semibold)).lineLimit(1).fixedSize()
    }

    private func metric(_ symbol: String, _ count: Int, _ color: Color) -> some View {
        HStack(spacing: 3) {
            Image(systemName: symbol).imageScale(.small).foregroundStyle(delayed ? Color.secondary : color)
            Text(verbatim: String(count))
        }
    }
}
