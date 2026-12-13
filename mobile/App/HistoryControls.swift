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

struct HistoryControls: View {
    let terminal: Terminal
    let position: ScrollbackPosition
    @Environment(\.theme) private var theme
    @State private var tracking: ScrollbackPosition?
    @State private var progress: Double?

    private var fraction: Double { progress ?? position.fraction }
    private var offset: UInt64 {
        let range = tracking ?? position
        return range.end - range.row(at: fraction)
    }

    var body: some View {
        GeometryReader { proxy in
            if let hinge = DisplayDivision.active(in: proxy, minimum: CGSize(width: 88, height: 100)),
                hinge.horizontal
            {
                let leading = hinge.firstEnd >= hinge.length(first: false)
                HStack(spacing: 0) {
                    if leading {
                        timeline.frame(width: hinge.firstEnd)
                    } else {
                        steps.frame(width: hinge.firstEnd)
                    }
                    Color.clear.frame(width: hinge.secondStart - hinge.firstEnd).allowsHitTesting(false)
                    if leading {
                        steps.frame(width: hinge.length(first: false))
                    } else {
                        timeline.frame(width: hinge.length(first: false))
                    }
                }
            } else {
                timeline.frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
    }

    private var steps: some View {
        HStack(spacing: 0) {
            Button {
                terminal.historyPage(forward: false)
            } label: {
                ToolIcon(name: "chevron.up", label: "Previous page")
            }.accessibilityIdentifier("history-previous")
            ViewThatFits(in: .horizontal) {
                Text("\(Int(clamping: offset)) lines back").font(.caption).monospacedDigit().fixedSize()
                EmptyView()
            }
            Button {
                terminal.historyPage(forward: true)
            } label: {
                ToolIcon(name: "chevron.down", label: "Next page")
            }.accessibilityIdentifier("history-next")
        }
        .glassEffect()
    }

    private var timeline: some View {
        ViewThatFits(in: .horizontal) {
            if terminal.previousPrompt(before: position.end) != nil {
                bar(compact: false, prompts: true)
                bar(compact: true, prompts: true)
            }
            bar(compact: false)
            bar(compact: true)
            liveButton.labelStyle(.iconOnly).buttonStyle(.glass)
        }
        .padding(.horizontal, 4)
    }

    private func promptButton(forward: Bool) -> some View {
        Button {
            terminal.jumpPrompt(forward: forward)
        } label: {
            ToolIcon(
                name: forward ? "chevron.down.2" : "chevron.up.2",
                label: forward ? "Next prompt" : "Previous prompt")
        }.disabled(!forward && terminal.previousPrompt(before: position.top) == nil)
            .accessibilityIdentifier(forward ? "history-next-prompt" : "history-previous-prompt")
    }

    private func bar(compact: Bool, prompts: Bool = false) -> some View {
        HStack(spacing: compact && prompts ? 0 : 4) {
            if !compact {
                Button {
                    terminal.earliestOutput()
                } label: {
                    ToolIcon(name: "arrow.up.to.line", label: "Earliest output")
                }.accessibilityIdentifier("history-first")
            }
            if prompts { promptButton(forward: false) }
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
            .tint(theme.tint)
            .frame(
                minWidth: compact ? 70 : 106, idealWidth: compact ? 72 : 124,
                maxWidth: 258, minHeight: 44
            )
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
            if prompts { promptButton(forward: true) }
            if compact { liveButton.labelStyle(.iconOnly) } else { liveButton }
        }
        .buttonStyle(.plain).font(.subheadline.weight(.medium))
        .padding(.leading, compact && !prompts ? 14 : 3)
        .padding(.trailing, compact ? 4 : 13)
        .glassEffect()
    }

    private var liveButton: some View {
        Button {
            terminal.bottom()
        } label: {
            Label("Live", systemImage: "arrow.down").fixedSize()
                .frame(minWidth: 44, minHeight: 44).contentShape(.rect)
        }.accessibilityIdentifier("history-live")
    }
}
