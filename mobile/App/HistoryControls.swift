import SwiftUI

/// The viewer can retain a small window into a much longer history. Bounds
/// are absolute line numbers and may move as the computer drops old output.
struct ScrollbackPosition: Equatable {
    let start, top, end: UInt64

    init?(start: UInt64, top: UInt64, end: UInt64) {
        guard start <= top, top <= end else { return nil }
        self.start = start
        self.top = top
        self.end = end
    }

    static func shifted(_ base: UInt64, by lines: Int) -> UInt64 {
        let magnitude = UInt64(lines.magnitude)
        if lines < 0 { return base - min(base, magnitude) }
        return base + min(UInt64.max - base, magnitude)
    }

    var fraction: Double {
        end > start ? Double(top - start) / Double(end - start) : 1
    }

    func row(at position: Double) -> UInt64 {
        guard position.isFinite else { return top }
        if position <= 0 { return start }
        if position >= 1 { return end }
        let offset = (position * Double(end - start)).rounded()
        // Double(UInt64.max) rounds up to 2^64. Clamp before conversion.
        return offset < Double(end - start) ? start + UInt64(offset) : end
    }
}

/// Reading the history, in the keys' place: to the prompt before or after,
/// or a page where the program marks none, anywhere at once on the slider,
/// and back to what comes in live.
struct HistoryControls: View {
    let terminal: Terminal
    let position: ScrollbackPosition
    /// Over the work's own lines, where the slider needs a ground too.
    var over = false
    @State private var tracking: ScrollbackPosition?
    @State private var progress: Double?

    private var fraction: Double { progress ?? position.fraction }
    private var offset: UInt64 {
        let range = tracking ?? position
        return range.end - range.row(at: fraction)
    }
    private var prompts: Bool { terminal.previousPrompt(before: position.end) != nil }

    var body: some View {
        GeometryReader { proxy in
            if let hinge = DisplayDivision.active(in: proxy, minimum: CGSize(width: 100, height: 100)),
                hinge.horizontal
            {
                // The slider in the longer half, the steps in the other.
                let leading = hinge.firstEnd >= hinge.length(first: false)
                HStack(spacing: 0) {
                    Group { if leading { timeline } else { steps } }
                        .frame(width: hinge.firstEnd, alignment: .leading)
                    Color.clear.frame(width: hinge.secondStart - hinge.firstEnd).allowsHitTesting(false)
                    Group { if leading { steps } else { timeline } }
                        .frame(width: hinge.length(first: false), alignment: .trailing)
                }
            } else {
                HStack(spacing: Measure.gap) {
                    steps
                    timeline
                }
            }
        }
        .frame(height: Measure.target)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
    }

    private var steps: some View {
        HStack(spacing: 0) {
            step(forward: false)
            step(forward: true)
        }
        .buttonStyle(.plain)
        .padding(.horizontal, 4)
        .glassEffect(.regular.interactive(), in: .capsule)
    }

    private func step(forward: Bool) -> some View {
        let symbol = forward ? "chevron.down.2" : "chevron.up.2"
        let name: LocalizedStringKey =
            prompts ? (forward ? "Next prompt" : "Previous prompt") : (forward ? "Next page" : "Previous page")
        let ended = prompts ? terminal.previousPrompt(before: position.top) == nil : position.top <= position.start
        return Button {
            if prompts { terminal.jumpPrompt(forward: forward) } else { terminal.historyPage(forward: forward) }
        } label: {
            Image(systemName: symbol).font(.callout.weight(.medium))
                .frame(width: 42, height: Measure.target).contentShape(.rect)
        }
        .disabled(!forward && ended)
        .accessibilityLabel(name)
        .accessibilityIdentifier("history-" + (forward ? "next" : "previous") + (prompts ? "-prompt" : ""))
        .accessibilityShowsLargeContentViewer { Label(name, systemImage: symbol) }
    }

    private var timeline: some View {
        HStack(spacing: Measure.gap) {
            slider
            Button {
                terminal.bottom()
            } label: {
                HStack(spacing: 6) {
                    Text("Live").font(.subheadline.weight(.semibold)).lineLimit(1)
                    Image(systemName: "arrow.down").font(.footnote.weight(.bold))
                }
                .fixedSize()
                .padding(.horizontal, Measure.margin).frame(height: Measure.target)
                .contentShape(.capsule)
                .glassEffect(.regular.interactive(), in: .capsule)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Live")
            .accessibilityIdentifier("history-live")
            .accessibilityShowsLargeContentViewer { Label("Live", systemImage: "arrow.down") }
        }
    }

    private var slider: some View {
        Slider(
            value: Binding(
                get: { fraction },
                set: { progress = $0 }
            ),
            onEditingChanged: { editing in
                if editing {
                    terminal.stopMomentum()
                    tracking = position
                } else {
                    if let progress { terminal.seek(progress, within: tracking ?? position) }
                    progress = nil
                    tracking = nil
                }
            }
        )
        // Where it stands, not something chosen: grey, as a page's own scroll bar.
        .tint(Color(white: 0.55))
        .frame(minWidth: 64, minHeight: Measure.target)
        .padding(.horizontal, over ? 14 : 0)
        .glassEffect(over ? .regular : .identity, in: .capsule)
        .accessibilityLabel("Terminal history")
        .accessibilityValue(Text("\(Int(clamping: offset)) lines back"))
        .accessibilityIdentifier("history-position")
        .accessibilityAdjustableAction { direction in
            switch direction {
            case .increment: terminal.historyPage(forward: true)
            case .decrement: terminal.historyPage(forward: false)
            @unknown default: break
            }
        }
        .overlay(alignment: .top) {
            if tracking != nil {
                Text("\(Int(clamping: offset)) lines back")
                    .font(.caption.weight(.medium)).monospacedDigit()
                    .fixedSize().padding(.horizontal, 10).padding(.vertical, 6)
                    .background(.regularMaterial, in: .capsule).offset(y: -36)
                    .allowsHitTesting(false).accessibilityHidden(true)
            }
        }
    }
}
