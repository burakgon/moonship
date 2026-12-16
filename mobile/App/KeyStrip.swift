import MoonshipBridge
import PhotosUI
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
        controls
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
            }
            if let host = terminal.host { KeyBarAttach(host: host, terminal: terminal) }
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

    @ViewBuilder private func primary(_ width: CGFloat) -> some View {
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
            .background(active ? theme.tint.opacity(0.2) : Color.primary.opacity(0.1), in: .rect(cornerRadius: 11))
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

/// "+" on the key bar: write a longer text, send a photo or a file to the
/// computer and put its path in the line, or paste.
struct KeyBarAttach: View {
    let host: Computer
    let terminal: Terminal
    @Environment(Fleet.self) private var fleet
    @State private var photos = false
    @State private var files = false
    @State private var photo: PhotosPickerItem?
    @State private var pending: ReviewedUpload?
    @State private var task: Task<Void, Never>?
    @State private var issue: String?

    var body: some View {
        Menu {
            Button("Compose", systemImage: "square.and.pencil") {
                terminal.keyboard = false
                fleet.panel = .compose(host.id, terminal.id)
            }
            Button("Photo", systemImage: "photo") { photos = true }.disabled(!host.canInteract)
            Button("File", systemImage: "doc") { files = true }.disabled(!host.canInteract)
            Button("Paste", systemImage: "doc.on.clipboard") {
                if let text = UIPasteboard.general.string { terminal.paste(text, source: .clipboard) }
            }
            .disabled(!UIPasteboard.general.hasStrings || !terminal.canType)
        } label: {
            if task != nil {
                ProgressView().controlSize(.small).frame(width: 44, height: 44)
            } else {
                ToolIcon(name: "plus", label: "Add")
            }
        }
        .menuIndicator(.hidden)
        .accessibilityIdentifier("key-bar-add")
        .photosPicker(isPresented: $photos, selection: $photo, matching: .images, preferredItemEncoding: .current)
        .onChange(of: photo) { _, item in
            guard let item else { return }
            run {
                defer { photo = nil }
                pending = try ReviewedUpload(try await Attachment.photo(item), on: host, terminal: terminal)
            }
        }
        .fileImporter(isPresented: $files, allowedContentTypes: [.data]) { selection in
            guard case .success(let url) = selection else { return }
            run { pending = try ReviewedUpload(try await Attachment.read(url), on: host, terminal: terminal) }
        }
        .confirmationDialog(
            "Upload to private folder?",
            isPresented: Binding(get: { pending != nil }, set: { if !$0 { pending = nil } }),
            titleVisibility: .visible, presenting: pending
        ) { upload in
            Button("Upload and add path") { send(upload) }.disabled(!upload.canInsert(on: host))
            Button("Cancel", role: .cancel) {}
        } message: { upload in
            upload.description
        }
        .alert("Upload", isPresented: Binding(get: { issue != nil }, set: { if !$0 { issue = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(verbatim: issue ?? "")
        }
    }

    private func send(_ upload: ReviewedUpload) {
        run {
            guard upload.canInsert(on: host) else { throw BridgeFailure.disconnected }
            let path = try await upload.send(on: host)
            guard upload.canInsert(on: host) else { throw BridgeFailure.disconnected }
            let reference = try AttachmentReference(name: upload.file.name, path: path)
            terminal.paste(reference.quoted + " ")
        }
    }

    private func run(_ work: @escaping @MainActor () async throws -> Void) {
        task?.cancel()
        task = Task {
            defer { task = nil }
            do { try await work() } catch is CancellationError {} catch { issue = error.localizedDescription }
        }
    }
}
