import SwiftUI
import UIKit

struct StripKeyLabel: View {
    let key: StripKey
    let symbols: Bool

    var body: some View {
        Group {
            if let icon = key.icon(symbols: symbols) {
                Image(systemName: icon).font(.body.weight(.medium))
                    .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
            } else {
                Text(verbatim: key.cap(symbols: symbols))
                    .font(.system(.subheadline, design: .monospaced, weight: .medium))
                    .lineLimit(1).minimumScaleFactor(0.72)
            }
        }
        .accessibilityLabel(Text(verbatim: key.name))
    }
}

struct KeyStrip: View {
    let terminal: Terminal
    let session: UInt64
    @Environment(\.theme) private var theme
    @Environment(Fleet.self) private var fleet
    @Environment(Preferences.self) private var preferences
    @ScaledMetric(relativeTo: .subheadline) private var scaledHeight: CGFloat = 44
    private var keyHeight: CGFloat { min(74, scaledHeight) }
    @State private var lastModifier: (UInt8, ContinuousClock.Instant)?

    var body: some View {
        Group {
            if terminal.showsArrowKeys && terminal.historyPosition == nil {
                arrowKeys
            } else {
                controls
            }
        }
        .onChange(of: terminal.historyPosition != nil) { _, reading in
            if reading { terminal.showsArrowKeys = false }
        }
        .buttonStyle(.plain)
        .padding(.horizontal, 5).padding(.vertical, 3)
        .background(theme.sheet)
        .overlay(alignment: .top) { Divider().opacity(0.7) }
        .onChange(of: preferences.keyBar) {
            terminal.modifiers = 0
            terminal.locked = 0
            lastModifier = nil
        }
    }

    private var controls: some View {
        HStack(spacing: 2) {
            if let host = terminal.host {
                Menu {
                    Button("Draw shortcut", systemImage: "scribble.variable") { terminal.drawing = true }
                        .accessibilityIdentifier("draw-shortcut")
                    Button("Compose", systemImage: "square.and.pencil") { fleet.panel = .compose(host.id, terminal.id) }
                    Button("Insert file or photo", systemImage: "paperclip") {
                        fleet.panel = .files(host.id, terminal.id)
                    }
                    if !terminal.raw {
                        Button("Open file", systemImage: "doc.text.magnifyingglass") {
                            fleet.panel = .project(host.id, terminal.id)
                        }
                        Button("Workspaces", systemImage: "square.stack.3d.up") {
                            fleet.panel = .workspaces(host.id, terminal.id)
                        }
                    }
                    Button("Browse changes", systemImage: "arrow.triangle.branch") {
                        fleet.panel = .changes(host.id, terminal.id)
                    }
                    Button("Preview a site", systemImage: "globe") { fleet.panel = .browser(host.id) }
                    Divider()
                    ForEach(preferences.shortcuts) { shortcut in
                        Button(shortcut.label) { terminal.run(shortcut) }
                    }
                    Button("Edit shortcuts", systemImage: "slider.horizontal.3") { fleet.panel = .shortcuts }
                    Button("Key bar", systemImage: "keyboard") { fleet.panel = .keyBar }
                        .accessibilityIdentifier("edit-key-bar")
                    Menu("Terminal history") {
                        Button("Earliest output", systemImage: "arrow.up.to.line") { terminal.earliestOutput() }
                            .accessibilityIdentifier("earliest-output")
                        Button("Previous prompt", systemImage: "chevron.up.2") {
                            terminal.jumpPrompt(forward: false)
                        }.accessibilityIdentifier("previous-prompt")
                        Button("Previous page", systemImage: "chevron.up") { terminal.historyPage(forward: false) }
                        Button("Next page", systemImage: "chevron.down") { terminal.historyPage(forward: true) }
                        Button("Live output", systemImage: "arrow.down.to.line") { terminal.bottom() }
                        Divider()
                        Button("Select visible text", systemImage: "text.cursor") { terminal.selectVisibleText() }
                        Button("Copy terminal ID", systemImage: "number") {
                            UIPasteboard.general.string = String(terminal.id)
                        }
                    }.accessibilityIdentifier("history-tools")
                    Menu("Navigation") {
                        Button("Home") { terminal.key(13) }
                        Button("End") { terminal.key(14) }
                        Button("Page Up") { terminal.key(11) }
                        Button("Page Down") { terminal.key(12) }
                        Button("Delete") { terminal.key(6) }
                        Button("Insert") { terminal.key(5) }
                    }
                    Menu("Function keys") {
                        ForEach(1...12, id: \.self) { i in Button("F\(i)") { terminal.key(UInt16(20 + i)) } }
                    }
                } label: {
                    ToolIcon(name: "plus", label: "More keys and files")
                }.accessibilityIdentifier("more-keys")
            }
            if let position = terminal.historyPosition, terminal.canType {
                HistoryControls(terminal: terminal, position: position)
                    .id(ObjectIdentifier(terminal))
                    .frame(height: max(52, keyHeight + 8))
            } else {
                ScrollViewReader { scroll in
                    GeometryReader { proxy in
                        if let hinge = DisplayDivision.active(in: proxy, minimum: CGSize(width: 84, height: 100)),
                            hinge.horizontal
                        {
                            HStack(spacing: 0) {
                                KeyBand(minimum: keyHeight, keys: primary).frame(width: hinge.firstEnd)
                                Color.clear.frame(width: hinge.secondStart - hinge.firstEnd).allowsHitTesting(false)
                                KeyBand(minimum: keyHeight, keys: secondary).frame(width: hinge.length(first: false))
                            }
                        } else {
                            KeyBand(minimum: keyHeight) { width in
                                primary(width)
                                secondary(width)
                            }
                        }
                    }.frame(height: max(52, keyHeight + 8))
                        .onChange(of: preferences.keyBar) { previous, layout in
                            if let key = layout.reveal(after: previous) { scroll.scrollTo(key) }
                        }
                }
                ArrowPad(terminal: terminal, session: session) {
                    haptic()
                    terminal.showsArrowKeys = true
                }.id(ObjectIdentifier(terminal))
                if let host = terminal.host {
                    Button {
                        terminal.keyboard = false
                        fleet.panel = .compose(host.id, terminal.id)
                    } label: {
                        ToolIcon(name: "square.and.pencil", label: "Compose")
                    }.accessibilityIdentifier("compose")
                }
            }
            if let host = terminal.host, !host.expanded && !host.fullScreen {
                PaneFullScreenButton(terminal: terminal, host: host)
                    .buttonStyle(IconAction()).font(.system(size: 16, weight: .medium))
            }
            Button {
                terminal.reclaimSize()
                terminal.keyboard.toggle()
            } label: {
                ToolIcon(
                    name: terminal.keyboard ? "keyboard.chevron.compact.down" : "keyboard",
                    label: terminal.keyboard ? "Hide keyboard" : "Show keyboard")
            }.accessibilityIdentifier("keyboard")
        }
    }

    /// A tap in the middle of the pad opens full-size buttons. Keep Return
    /// next to the arrows for choice lists without the software keyboard.
    private var arrowKeys: some View {
        ViewThatFits(in: .horizontal) {
            GeometryReader { proxy in
                if let hinge = DisplayDivision.active(in: proxy, minimum: CGSize(width: 140, height: 100)),
                    hinge.horizontal
                {
                    HStack(spacing: 0) {
                        HStack(spacing: 4) {
                            closeArrows
                            arrows([7, 9])
                        }.frame(width: hinge.firstEnd)
                        Color.clear.frame(width: hinge.secondStart - hinge.firstEnd).allowsHitTesting(false)
                        HStack(spacing: 4) {
                            arrows([10, 8, 2])
                        }.frame(width: hinge.length(first: false))
                    }.frame(height: proxy.size.height)
                } else {
                    HStack(spacing: 4) {
                        closeArrows
                        arrows([7, 9, 10, 8, 2])
                    }.frame(maxWidth: .infinity, maxHeight: .infinity)
                }
            }.frame(minWidth: 284, idealWidth: 284, maxWidth: .infinity)
                .frame(height: max(52, keyHeight + 8))
            VStack(spacing: 4) {
                HStack(spacing: 4) { arrows([7, 9, 8]) }
                HStack(spacing: 4) {
                    closeArrows
                    arrows([10, 2])
                }
            }
        }.frame(maxWidth: .infinity, minHeight: max(52, keyHeight + 8))
    }

    private var closeArrows: some View {
        Button {
            terminal.showsArrowKeys = false
        } label: {
            Image(systemName: "chevron.backward").font(.body.weight(.semibold))
                .frame(minWidth: 44, maxWidth: 66, minHeight: max(44, keyHeight - 5)).contentShape(.rect)
        }
        .accessibilityLabel("Show key bar").accessibilityIdentifier("close-arrow-keys")
    }

    private func arrows(_ keys: [UInt16]) -> some View {
        ForEach(keys, id: \.self) { code in
            Button {
                guard terminal.acceptsKeyBar(in: fleet, session: session) else { return }
                terminal.key(code)
                haptic()
            } label: {
                StripKeyLabel(key: .code(code), symbols: true)
                    .frame(minWidth: 44, maxWidth: 72, minHeight: max(44, keyHeight - 5))
                    .foregroundStyle(code == 2 ? theme.interfaceTint : .primary)
                    .background(
                        code == 2 ? theme.tint.opacity(0.16) : Color.primary.opacity(0.07), in: .rect(cornerRadius: 11)
                    )
                    .contentShape(.rect)
            }.buttonRepeatBehavior(code == 2 ? .disabled : .enabled)
                .id(session)
                .accessibilityIdentifier("arrow-key-\(code)")
        }
    }

    @ViewBuilder private func primary(_ width: CGFloat) -> some View {
        ForEach(preferences.shortcuts.filter { $0.pinned == true }) { shortcut in
            Button {
                terminal.run(shortcut)
                haptic()
            } label: {
                tile(
                    Text(verbatim: shortcut.label).font(.system(.subheadline, design: .monospaced, weight: .medium)),
                    active: true)
            }.accessibilityHint(shortcut.description)
        }
        keyList(left: true, width: width)
    }
    private func secondary(_ width: CGFloat) -> some View {
        keyList(left: false, width: width)
    }
    private func keyList(left: Bool, width: CGFloat) -> some View {
        let layout = preferences.keyBar
        return ForEach(layout.keys(leftSide: left)) { key in
            let label = StripKeyLabel(key: key, symbols: layout.symbols)
            Group {
                switch key {
                case .draw:
                    Button {
                        terminal.drawing = true
                    } label: {
                        label.frame(width: width, height: max(44, keyHeight - 5)).contentShape(.rect)
                    }
                case .code(let code):
                    Button {
                        guard terminal.acceptsKeyBar(in: fleet, session: session) else { return }
                        terminal.key(code)
                        haptic()
                    } label: {
                        tile(label, width: width)
                    }.buttonRepeatBehavior(key.repeats ? .enabled : .disabled)
                        .id(session)
                case .modifier(let bit):
                    modifier(label, bit: bit, width: width)
                case .control(let letter):
                    Button {
                        terminal.key(0, text: letter.lowercased(), extra: 4)
                        haptic()
                    } label: {
                        tile(label, width: width)
                    }
                case .character(let text):
                    Button {
                        terminal.type(text)
                        haptic()
                    } label: {
                        tile(label, width: width)
                    }
                }
            }
            .id(key.id)
            .accessibilityLabel(Text(verbatim: key.name))
            .accessibilityIdentifier("strip-" + key.id)
            .accessibilityShowsLargeContentViewer { Text(verbatim: key.name) }
        }
    }

    private func tile(_ label: some View, width: CGFloat? = nil, active: Bool = false, locked: Bool = false)
        -> some View
    {
        label
            .dynamicTypeSize(...DynamicTypeSize.accessibility2)
            .lineLimit(1).minimumScaleFactor(0.72)
            .foregroundStyle(active ? theme.tint : .primary)
            .padding(.horizontal, width == nil ? 8 : 4).frame(width: width)
            .frame(minWidth: 44, minHeight: max(39, keyHeight - 5))
            .background(active ? theme.tint.opacity(0.2) : Color.primary.opacity(0.07), in: .rect(cornerRadius: 11))
            .overlay(alignment: .bottom) {
                if locked { Capsule().fill(theme.tint).frame(width: 14, height: 2).padding(4) }
            }
            .frame(minHeight: 44).contentShape(.rect)
    }

    private func modifier(_ label: StripKeyLabel, bit: UInt8, width: CGFloat) -> some View {
        let selected = terminal.modifiers & bit != 0
        let locked = terminal.locked & bit != 0
        return Button {
            if let (last, stamp) = lastModifier,
                last == bit && ContinuousClock.now - stamp < .milliseconds(310) && selected && !locked
            {
                terminal.locked |= bit
                lastModifier = nil
            } else {
                terminal.locked &= ~bit
                terminal.modifiers ^= bit
                lastModifier = (bit, .now)
            }
            haptic()
        } label: {
            tile(label, width: width, active: selected, locked: locked)
        }
        .accessibilityValue(locked ? "Locked" : selected ? "On" : "Off")
        .accessibilityHint("Double tap to lock")
    }

    private func haptic() {
        if preferences.haptics { UISelectionFeedbackGenerator().selectionChanged() }
    }
}

/// Show an integral number of keys at rest. The position indicator
/// remains visible between swipes, including with a hardware keyboard.
struct KeyBandMetrics: Equatable {
    static let gap: CGFloat = 4
    let visible: Int
    let width: CGFloat

    init(available: CGFloat, minimum: CGFloat) {
        let span = max(44, available) + Self.gap
        visible = max(1, Int(span / (max(44, minimum) + Self.gap)))
        width = span / CGFloat(visible) - Self.gap
    }
}

struct KeyBand<Keys: View>: View {
    let minimum: CGFloat
    @ViewBuilder let keys: (CGFloat) -> Keys

    fileprivate struct Position: Equatable {
        let width: CGFloat
        let offset: CGFloat

        init(_ scroll: ScrollGeometry) {
            let viewport = scroll.containerSize.width
            let full = scroll.contentSize.width
            guard viewport > 0, full > viewport + 1 else {
                width = 0
                offset = 0
                return
            }
            let progress = min(1, max(0, scroll.contentOffset.x / (full - viewport)))
            width = min(viewport, max(25, viewport * viewport / full))
            offset = ((viewport - width) * progress).rounded()
        }
    }
    // Only the thumb changes while panning. Keep frame updates out of
    // the scroll content so they cannot trigger another geometry pass.
    @Observable fileprivate final class Indicator {
        var position: Position?
    }
    @State private var indicator = Indicator()

    private struct Track: View {
        let indicator: Indicator
        var body: some View {
            if let position = indicator.position, position.width > 0 {
                Canvas { context, size in
                    let track = CGRect(origin: .zero, size: size)
                    let thumb = CGRect(x: position.offset, y: 0, width: position.width, height: size.height)
                    context.fill(Capsule().path(in: track), with: .color(.primary.opacity(0.1)))
                    context.fill(Capsule().path(in: thumb), with: .color(.secondary))
                }
                .frame(height: 2.5)
                .allowsHitTesting(false)
            }
        }
    }

    var body: some View {
        GeometryReader { proxy in
            let metrics = KeyBandMetrics(available: proxy.size.width, minimum: minimum)
            ScrollView(.horizontal) {
                HStack(spacing: KeyBandMetrics.gap) {
                    keys(metrics.width)
                }
                .scrollTargetLayout()
                .padding(.vertical, 4)
            }
            .frame(maxHeight: .infinity)
            .scrollIndicators(.hidden)
            .scrollBounceBehavior(.basedOnSize)
            // A flick on a narrow cover should not skip multiple screens of keys.
            .scrollTargetBehavior(.viewAligned(limitBehavior: .alwaysByFew, anchor: .leading))
            .onScrollGeometryChange(for: Position.self, of: Position.init) { _, value in indicator.position = value }
            .background(alignment: .bottomLeading) { Track(indicator: indicator) }
        }
    }
}

struct ArrowPad: View {
    let terminal: Terminal
    let session: UInt64
    let expand: () -> Void
    @Environment(Fleet.self) private var fleet
    @State private var moved = false
    @State private var repeating: Task<Void, Never>?
    @State private var direction: UInt16?
    @Environment(\.theme) private var theme
    private var available: Bool {
        terminal.acceptsKeyBar(in: fleet, session: session)
    }

    var body: some View {
        ZStack {
            Circle().fill(theme.tint.opacity(0.12))
            Image(systemName: "arrow.up.and.down.and.arrow.left.and.right")
                .font(.body.weight(.medium)).foregroundStyle(theme.tint)
                .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                .offset(
                    x: direction == 7 ? -4 : direction == 8 ? 4 : 0, y: direction == 9 ? -4 : direction == 10 ? 4 : 0)
        }
        .frame(width: 44, height: 44).contentShape(.circle)
        .modifier(
            TouchDrag(
                enabled: available,
                changed: { value in
                    let x = value.translation.width
                    let y = value.translation.height
                    guard max(abs(x), abs(y)) >= 6 else {
                        stop(reset: false)
                        return
                    }
                    moved = true
                    let d: UInt16 = abs(x) > abs(y) ? (x < 0 ? 7 : 8) : (y < 0 ? 9 : 10)
                    guard d != direction else { return }
                    stop(reset: false)
                    direction = d
                    terminal.key(d)
                    let epoch = terminal.scrollGeneration
                    let settings = Preferences.shared.keyBar
                    let interval = d < 9 ? settings.horizontal : settings.vertical
                    repeating = Task {
                        try? await Task.sleep(for: .milliseconds(settings.delay))
                        while !Task.isCancelled && available && terminal.scrollGeneration == epoch {
                            terminal.key(d, action: 1)
                            try? await Task.sleep(for: .milliseconds(interval))
                        }
                    }
                },
                ended: { value in
                    if available && !moved && direction == nil
                        && max(abs(value.translation.width), abs(value.translation.height)) < 6
                    {
                        let dx = value.startLocation.x - 22
                        let dy = value.startLocation.y - 22
                        if max(abs(dx), abs(dy)) > 10 {
                            terminal.key(abs(dx) > abs(dy) ? (dx < 0 ? 7 : 8) : (dy < 0 ? 9 : 10))
                        } else {
                            expand()
                        }
                    }
                    stop()
                }, cancelled: { stop() })
        )
        .onDisappear { stop() }
        .onChange(of: session) { stop() }
        .accessibilityElement().accessibilityLabel("Arrow keys").accessibilityAddTraits(.isButton)
        .accessibilityIdentifier("arrow-pad")
        .accessibilityHint("Tap for separate keys or drag to repeat.")
        .accessibilityAction { expand() }
        .accessibilityShowsLargeContentViewer {
            Label("Arrow keys", systemImage: "arrow.up.and.down.and.arrow.left.and.right")
        }
        .accessibilityAction(named: "Left") { terminal.key(7) }
        .accessibilityAction(named: "Right") { terminal.key(8) }
        .accessibilityAction(named: "Up") { terminal.key(9) }
        .accessibilityAction(named: "Down") { terminal.key(10) }
    }

    private func stop(reset: Bool = true) {
        if reset { moved = false }
        repeating?.cancel()
        repeating = nil
        direction = nil
    }
}
