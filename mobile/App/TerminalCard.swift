import MoonshipBridge
import SwiftUI

struct TerminalCard: View {
    let host: Computer
    let id: TerminalID
    let selected: Bool
    let heading: Projects.Heading?
    @Environment(\.theme) private var theme
    @Environment(Preferences.self) private var preferences
    @Environment(\.dynamicTypeSize) private var textSize

    private var facts: Facts { host.facts[id] ?? Facts(id: id) }

    var body: some View {
        let accent = facts.attentionStatus.isEmpty ? theme.tint : facts.accent
        let name = facts.displayName
        VStack(alignment: .leading, spacing: 10) {
            HStack(spacing: 6) {
                if !textSize.isAccessibilitySize {
                    Image(systemName: facts.glyph).font(.subheadline).foregroundStyle(accent)
                }
                Text(verbatim: name).font(.subheadline.weight(.semibold)).lineLimit(
                    textSize.isAccessibilitySize ? nil : 1
                ).minimumScaleFactor(0.85).truncationMode(.middle)
                Spacer(minLength: 0)
                if host.layout.pins.contains(id) {
                    Image(systemName: "pin.fill").font(.caption2).foregroundStyle(theme.muted)
                }
            }.padding(.trailing, host.online ? 27 : 0)
            if let heading, !heading.detail.isEmpty,
                host.projects.groups.count > 1 || (host.projects.groups.first?.workspaces.count ?? 0) > 1
            {
                Label(heading.detail, systemImage: heading.symbol)
                    .font(.caption).foregroundStyle(theme.muted).lineLimit(textSize.isAccessibilitySize ? nil : 2)
                    .truncationMode(.middle).multilineTextAlignment(.leading)
            }
            if let t = host.terminals[id], let screen = t.visible, !textSize.isAccessibilitySize,
                Int(screen.rows) * Int(screen.columns) <= 24_000
            {
                TerminalMiniature(terminal: t, theme: theme, type: preferences.type)
                    .frame(height: 85).padding(.horizontal, 6)
                    .background(theme.sheet, in: .rect(cornerRadius: 9))
                    .clipShape(.rect(cornerRadius: 9))
                    .accessibilityHidden(true)
            } else {
                VStack(alignment: .leading, spacing: 8) {
                    if let parent = host.layout.parents[id], let original = host.facts[parent] {
                        Label(original.displayName, systemImage: "arrow.turn.down.right").lineLimit(
                            textSize.isAccessibilitySize ? nil : 1)
                    } else if !facts.message.isEmpty {
                        Text(verbatim: facts.message).lineLimit(textSize.isAccessibilitySize ? nil : 2)
                    } else if !facts.program.isEmpty && facts.program != name {
                        Label((facts.program as NSString).lastPathComponent, systemImage: "terminal").lineLimit(
                            textSize.isAccessibilitySize ? nil : 1)
                    }
                    if !facts.folder.isEmpty && (!facts.attentionStatus.isEmpty || facts.exitStatus != nil) {
                        Label((facts.folder as NSString).lastPathComponent, systemImage: "folder").lineLimit(
                            textSize.isAccessibilitySize ? nil : 1)
                    }
                    if !facts.attentionStatus.isEmpty && !facts.app.isEmpty && facts.program != facts.app {
                        Text(verbatim: facts.app).lineLimit(textSize.isAccessibilitySize ? nil : 1)
                    }
                }.font(.footnote.weight(.medium)).foregroundStyle(.primary)
                    .frame(maxWidth: .infinity, minHeight: 85, alignment: .leading)
            }
            HStack(spacing: 4) {
                TerminalStatusLine(
                    facts: facts, includeApp: host.terminals[id]?.visible != nil,
                    lines: textSize.isAccessibilitySize ? nil : 2
                )
                .foregroundStyle(facts.attentionStatus.isEmpty ? Color.primary : accent)
                Spacer(minLength: 0)
                Text(verbatim: "#\(id)").monospacedDigit().foregroundStyle(.primary).fixedSize()
            }.font(.caption.weight(.semibold))
        }.padding(12)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background {
                RoundedRectangle(cornerRadius: 18).fill(theme.backdrop)
                    .overlay {
                        RoundedRectangle(cornerRadius: 18)
                            .fill(
                                .linearGradient(
                                    colors: [accent.opacity(selected ? 0.13 : 0.065), .clear],
                                    startPoint: .topLeading, endPoint: .bottomTrailing))
                    }
            }.overlay {
                RoundedRectangle(cornerRadius: 18).strokeBorder(
                    selected ? theme.tint : theme.muted.opacity(0.16),
                    lineWidth: selected ? 1.4 : 0.6)
            }
            .contentShape(.rect(cornerRadius: 18))
    }
}

/// Reuse the active renderer with a small viewport. This read-only view
/// never attaches another viewer or offers a resize to the computer.
struct TerminalMiniature: UIViewRepresentable {
    let terminal: Terminal
    let theme: Theme
    var type: TypeSettings
    var followsLive = false
    var fit = false
    var snapshot: Screen?

    func makeUIView(context: Context) -> Miniature { Miniature() }
    func updateUIView(_ view: Miniature, context: Context) {
        var style = type
        if !fit {
            style.size = 10
            style.leading = 1
        }
        view.configure(terminal, theme: theme, style: style, followsLive: followsLive, fit: fit, snapshot: snapshot)
    }
    static func dismantleUIView(_ view: Miniature, coordinator: ()) { view.unbind() }

    final class Miniature: UIView {
        private weak var terminal: Terminal?
        private var snapshot: Screen?
        private var fit = false
        private var followsLive = false
        private var painter: GridPainter?
        private var redraw: Task<Void, Never>?
        private var scale: CGFloat { max(1, traitCollection.displayScale) }

        init() {
            super.init(frame: .zero)
            registerForTraitChanges([UITraitDisplayScale.self]) { (view: Miniature, _: UITraitCollection) in
                guard let old = view.painter else { return }
                view.painter = GridPainter(theme: old.theme, type: old.type, scale: view.scale)
                view.setNeedsDisplay()
            }
        }
        @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

        func unbind() {
            terminal?.observe(self, nil)
            terminal = nil
            snapshot = nil
            redraw?.cancel()
            redraw = nil
        }
        func configure(
            _ t: Terminal, theme: Theme, style: TypeSettings, followsLive: Bool, fit: Bool, snapshot: Screen?
        ) {
            if self.fit != fit {
                self.fit = fit
                setNeedsDisplay()
            }
            if self.followsLive != followsLive {
                self.followsLive = followsLive
                setNeedsDisplay()
            }
            if terminal !== t {
                unbind()
                terminal = t
                t.observe(self) { [weak self] in self?.changed() }
                setNeedsDisplay()
            }
            if self.snapshot !== snapshot {
                self.snapshot = snapshot
                setNeedsDisplay()
            }
            if painter?.theme != theme || painter?.type != style {
                contentMode = .redraw
                painter = GridPainter(theme: theme, type: style, scale: scale)
                setNeedsDisplay()
            }
        }
        private func changed() {
            guard redraw == nil else { return }
            redraw = Task { [weak self] in
                try? await Task.sleep(for: .milliseconds(250))
                guard !Task.isCancelled else { return }
                self?.setNeedsDisplay()
                self?.redraw = nil
            }
        }
        override func draw(_ rect: CGRect) {
            guard let painter, let live = snapshot ?? (followsLive ? terminal?.live : terminal?.visible),
                let context = UIGraphicsGetCurrentContext()
            else { return }
            if followsLive && Int(live.columns) * Int(live.rows) > 24_000 { return }
            if fit {
                guard Int(live.columns) * Int(live.rows) <= 24_000 else { return }
                let canvas = TerminalCrop(
                    bounds, cell: painter.cell, pointSize: painter.type.size,
                    columns: live.columns, rows: live.rows, row: live.frame.row, shelf: true
                ).canvas
                _ = painter.draw(
                    live, in: canvas, using: context, selection: nil, match: nil, cursor: true, scale: scale)
                return
            }
            let frame = live.frame
            let line = frame.row
            let top = max(0, (CGFloat(line) + 1) * painter.cell.height - bounds.height)
            context.saveGState()
            defer { context.restoreGState() }
            context.translateBy(x: 0, y: -top)
            let canvas = CGRect(
                x: 0, y: 0, width: max(bounds.width, CGFloat(frame.columns) * painter.cell.width),
                height: max(bounds.height, CGFloat(frame.rows) * painter.cell.height))
            _ = painter.draw(
                live, in: canvas, using: context, selection: nil,
                match: nil, cursor: true, scale: scale)
        }
    }
}
