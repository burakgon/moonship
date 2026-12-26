import MoonshipBridge
import PhotosUI
import SwiftUI
import UIKit

/// What a key is called on the strip and in the strip's settings: its name,
/// or the sign that stands for it.
struct StripKeyLabel: View {
    let key: StripKey
    let symbols: Bool

    var body: some View {
        Group {
            if let icon = key.icon(symbols: symbols) {
                Image(systemName: icon).font(.callout)
            } else {
                Text(verbatim: key.cap(symbols: symbols)).font(.callout).lineLimit(1).fixedSize()
            }
        }
        // The row keeps its height; beyond this a held finger shows the key's name large.
        .dynamicTypeSize(...DynamicTypeSize.accessibility1)
        .accessibilityLabel(Text(verbatim: key.name))
    }
}

/// How a key of the strip answers a finger: nothing around its name at rest,
/// a lit capsule while it is pressed, while a modifier holds for the next key,
/// and with a line under the name while that modifier is locked.
struct StripKeyStyle: ButtonStyle {
    /// The least a key measures; without it the keys share the room there is.
    var width: CGFloat?
    var held = false
    var locked = false
    /// Told when a finger comes down on the key and when it leaves.
    var pressed: (Bool) -> Void = { _ in }

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .padding(.horizontal, 2)
            .frame(minWidth: width ?? 36, maxWidth: width == nil ? .infinity : nil, minHeight: 34)
            .background(Color.primary.opacity(held || configuration.isPressed ? 0.16 : 0), in: .capsule)
            .overlay(alignment: .bottom) {
                if locked { Capsule().fill(.secondary).frame(width: 16, height: 2).padding(.bottom, 4) }
            }
            .frame(height: Measure.target)
            .contentShape(.rect)
            .onChange(of: configuration.isPressed) { _, now in pressed(now) }
    }
}

/// A key that is pressed once as the finger leaves it. One that repeats goes
/// on for as long as the finger stays, after the pause and at the speed that
/// settings give the arrow pad too, and the finger's leaving adds nothing.
private struct StripButton<Face: View>: View {
    let key: StripKey
    /// The least it measures; without it the keys share the room there is.
    var width: CGFloat?
    /// The key goes down, or goes on while it is held; false when it cannot be taken.
    let press: (_ again: Bool) -> Bool
    @ViewBuilder let face: Face
    @Environment(Preferences.self) private var preferences
    @State private var down = false
    @State private var went = false

    var body: some View {
        Button { if !went { _ = press(false) } } label: { face }
            .buttonStyle(StripKeyStyle(width: width) { down = $0 })
            .task(id: down) {
                went = false
                guard down, key.repeats else { return }
                let chosen = preferences.keyBar
                try? await Task.sleep(for: .milliseconds(chosen.delay))
                while !Task.isCancelled, press(went) {
                    went = true
                    try? await Task.sleep(for: .milliseconds(key.vertical ? chosen.vertical : chosen.horizontal))
                }
            }
    }
}

/// The keys a phone's keyboard lacks, by their names. Add comes first and the
/// arrow pad and the keyboard's key stand last, always in sight; between them
/// the keys scroll in one capsule. The pad's middle puts the four arrows in
/// the keys' place, so no second row opens.
struct KeyStrip: View {
    let host: Computer
    let terminal: Terminal
    let session: UInt64
    let upload: LineUpload
    /// The keyboard's key stands here, not in the column of a Duo's cover.
    let keyboardKey: Bool
    /// Nothing can be typed, and it has been so for a moment: the keys show it.
    let resting: Bool
    @Environment(Fleet.self) private var fleet
    @Environment(Preferences.self) private var preferences
    @State private var lastModifier: (UInt8, ContinuousClock.Instant)?

    private var arrowsOpen: Bool { terminal.showsArrowKeys && terminal.historyPosition == nil }

    var body: some View {
        GeometryReader { proxy in
            if let hinge = DisplayDivision.active(in: proxy, minimum: CGSize(width: 148, height: 100)),
                hinge.horizontal
            {
                // Folded in the middle: the two halves of the keys stand on
                // either side of the hinge, and no key under it.
                HStack(spacing: 0) {
                    HStack(spacing: Measure.gap) {
                        add
                        if arrowsOpen { arrows(ways.prefix(2)) } else { keys(left: true, right: false) }
                    }
                    .frame(width: hinge.firstEnd)
                    Color.clear.frame(width: hinge.secondStart - hinge.firstEnd).allowsHitTesting(false)
                    HStack(spacing: Measure.gap) {
                        if arrowsOpen { arrows(ways.suffix(2) + answer) } else { keys(left: false, right: true) }
                        fixed
                    }
                    .frame(width: hinge.length(first: false))
                }
            } else {
                HStack(spacing: Measure.gap) {
                    if arrowsOpen {
                        ViewThatFits(in: .horizontal) {
                            HStack(spacing: Measure.gap) {
                                add
                                arrows(ways + answer, least: Measure.target)
                            }
                            // Beside the switch of an iPhone they need Add's room too.
                            arrows(ways + answer)
                        }
                    } else {
                        add
                        keys(left: true, right: true)
                    }
                    fixed
                }
            }
        }
        .frame(height: Measure.target)
        .onChange(of: terminal.historyPosition != nil) { _, reading in
            if reading { terminal.showsArrowKeys = false }
        }
        .onChange(of: preferences.keyBar) {
            terminal.modifiers = 0
            terminal.locked = 0
            lastModifier = nil
        }
    }

    private var add: some View { KeyBarAdd(host: host, terminal: terminal, upload: upload) }

    // MARK: The keys

    private func keys(left: Bool, right: Bool) -> some View {
        ScrollViewReader { scroll in
            KeyCapsule { width in
                if left { keyList(left: true, width: width) }
                if right { keyList(left: false, width: width) }
            }
            .onChange(of: preferences.keyBar) { previous, layout in
                if let key = layout.reveal(after: previous) { scroll.scrollTo(key) }
            }
        }
        .opacity(resting ? 0.4 : 1)
        .disabled(!terminal.canType)
    }

    private func keyList(left: Bool, width: CGFloat) -> some View {
        let layout = preferences.keyBar
        return ForEach(layout.keys(leftSide: left)) { key in
            Group {
                if case .modifier(let bit) = key {
                    modifier(key, bit: bit, width: width)
                } else {
                    StripButton(key: key, width: width) { press(key, again: $0) } face: {
                        StripKeyLabel(key: key, symbols: layout.symbols)
                    }
                    // A held key ends with the connection it began on.
                    .id(session)
                }
            }
            .id(key.id)
            .accessibilityLabel(Text(verbatim: key.name))
            .accessibilityIdentifier("strip-" + key.id)
            .accessibilityShowsLargeContentViewer { Text(verbatim: key.name) }
        }
    }

    private func press(_ key: StripKey, again: Bool) -> Bool {
        guard terminal.acceptsKeyBar(in: fleet, session: session) else { return false }
        switch key {
        case .code(let code): terminal.key(code, action: again ? 1 : 0)
        case .backTab: terminal.key(3, extra: 1)
        case .control(let letter): terminal.key(0, text: letter.lowercased(), extra: 4)
        case .character(let text): terminal.type(text)
        case .modifier: return false
        }
        if !again { haptic() }
        return true
    }

    /// Once for the next key, twice in a row until it is pressed again.
    private func modifier(_ key: StripKey, bit: UInt8, width: CGFloat) -> some View {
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
            StripKeyLabel(key: key, symbols: preferences.keyBar.symbols)
        }
        .buttonStyle(StripKeyStyle(width: width, held: selected, locked: locked))
        .accessibilityValue(locked ? "Locked" : selected ? "On" : "Off")
        .accessibilityAddTraits(selected ? .isSelected : [])
        .accessibilityHint("Double tap to lock")
    }

    // MARK: The arrows

    /// A question asked with a list is answered with the keyboard down, so
    /// Return stands beside the arrows then. With the keyboard up it has its own.
    private var answer: [UInt16] { terminal.keyboard ? [] : [2] }

    private var ways: [UInt16] { DirectionKey.Way.allCases.map(\.rawValue) }

    /// The arrows in the keys' place: left, down, up, right.
    private func arrows(_ codes: some Collection<UInt16>, least: CGFloat = 36) -> some View {
        HStack(spacing: 0) {
            ForEach(Array(codes), id: \.self) { code in
                let key = StripKey.code(code)
                StripButton(key: key) { press(key, again: $0) } face: {
                    Image(systemName: key.icon(symbols: true) ?? "").font(.body.weight(.medium))
                        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                        .frame(minWidth: least - 4)
                }
                .id(session)
                .accessibilityLabel(Text(verbatim: key.name))
                .accessibilityIdentifier("arrow-key-\(code)")
                .accessibilityShowsLargeContentViewer {
                    Label { Text(verbatim: key.name) } icon: { Image(systemName: key.icon(symbols: true) ?? "") }
                }
            }
        }
        .opacity(resting ? 0.4 : 1)
        .disabled(!terminal.canType)
        .padding(.horizontal, 4)
        .glassEffect(.regular, in: .capsule)
        .frame(maxWidth: 560).frame(maxWidth: .infinity, alignment: .trailing)
    }

    // MARK: What never leaves the row

    private var fixed: some View {
        HStack(spacing: 0) {
            DirectionKey(terminal: terminal, session: session, height: Measure.target, open: arrowsOpen) {
                haptic()
                terminal.showsArrowKeys.toggle()
            }
            .id(ObjectIdentifier(terminal))
            .opacity(resting ? 0.4 : 1)
            if keyboardKey { KeyboardKey(terminal: terminal) }
        }
        .padding(.horizontal, keyboardKey ? 4 : 0)
        .glassEffect(.regular.interactive(), in: .capsule)
    }

    private func haptic() {
        if preferences.haptics { UISelectionFeedbackGenerator().selectionChanged() }
    }
}

/// The keyboard's own key: it raises the keyboard, or puts it away.
struct KeyboardKey: View {
    let terminal: Terminal

    var body: some View {
        let name: LocalizedStringKey = terminal.keyboard ? "Hide Keyboard" : "Show Keyboard"
        let symbol = terminal.keyboard ? "keyboard.chevron.compact.down" : "keyboard"
        Button {
            terminal.toggleKeyboard()
        } label: {
            Image(systemName: symbol).font(.body).imageScale(.large).dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                .frame(width: Measure.target + 4, height: Measure.target).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .disabled(!terminal.keyboard && !terminal.keepsControls)
        .accessibilityLabel(name)
        .accessibilityIdentifier("keyboard")
        .accessibilityShowsLargeContentViewer { Label(name, systemImage: symbol) }
    }
}

/// One scrolling row of keys in a capsule of the system's glass. At rest a
/// whole number of them is in sight, and one that is on its way out fades at
/// the edge instead of being cut.
struct KeyCapsule<Keys: View>: View {
    /// The keys, each at least as wide as it is told.
    @ViewBuilder let keys: (CGFloat) -> Keys
    @State private var cut = Cut()
    /// All the keys together; a wide window's capsule is no longer than they are.
    @State private var length = CGFloat.infinity

    /// The edges a key stands across. A key that is whole there, lit or not,
    /// is never dimmed.
    private struct Cut: Equatable {
        var before = false
        var after = false
    }
    private struct Extent: Equatable {
        let cut: Cut
        let length: CGFloat
    }
    /// Between the capsule's end and the first key.
    private static var inset: CGFloat { 4 }

    var body: some View {
        GeometryReader { proxy in
            let room = KeyBandMetrics(available: proxy.size.width - 2 * Self.inset, minimum: Measure.target, gap: 0)
            ScrollView(.horizontal) {
                HStack(spacing: 0) { keys(room.width) }.scrollTargetLayout()
                    .background { PromptTouches() }
            }
            .contentMargins(.horizontal, Self.inset, for: .scrollContent)
            .scrollIndicators(.hidden)
            .scrollBounceBehavior(.basedOnSize)
            // A flick on a narrow cover should not skip multiple screens of keys.
            .scrollTargetBehavior(.viewAligned(limitBehavior: .alwaysByFew, anchor: .leading))
            .onScrollGeometryChange(for: Extent.self) { scroll in
                let start = scroll.contentOffset.x + scroll.contentInsets.leading
                let whole = scroll.contentSize.width + scroll.contentInsets.leading + scroll.contentInsets.trailing
                let between = abs(start - (start / room.width).rounded() * room.width) > 1
                return Extent(
                    cut: Cut(
                        before: between && start > 1,
                        after: between && start + scroll.containerSize.width < whole - 1),
                    length: whole.rounded(.up))
            } action: { _, now in
                cut = now.cut
                if now.length > 2 * Self.inset { length = now.length }
            }
            .mask {
                HStack(spacing: 0) {
                    fade(cut.before, from: .leading)
                    Rectangle()
                    fade(cut.after, from: .trailing)
                }
                .animation(.easeOut(duration: 0.15), value: cut)
            }
        }
        .frame(height: Measure.target)
        .clipShape(.capsule)
        .glassEffect(.regular, in: .capsule)
        .frame(maxWidth: length).frame(maxWidth: .infinity, alignment: .leading)
    }

    private func fade(_ on: Bool, from edge: UnitPoint) -> some View {
        LinearGradient(
            colors: [.clear, .black], startPoint: edge, endPoint: edge == .leading ? .trailing : .leading
        )
        .overlay { Rectangle().opacity(on ? 0 : 1) }
        .frame(width: 16)
    }
}

/// A scroll view holds each touch back until it knows that it is no swipe,
/// and loses the second of two quick taps meanwhile. On a row of keys every
/// tap counts: the scroll view around this one passes them on at once. A
/// swipe still takes the touch from the key it began on.
private struct PromptTouches: UIViewRepresentable {
    final class Finder: UIView {
        override func didMoveToWindow() {
            super.didMoveToWindow()
            var above = superview
            while let view = above, !(view is UIScrollView) { above = view.superview }
            (above as? UIScrollView)?.delaysContentTouches = false
        }
    }

    func makeUIView(context: Context) -> Finder {
        let view = Finder()
        view.isUserInteractionEnabled = false
        return view
    }

    func updateUIView(_ view: Finder, context: Context) {}
}

/// Show an integral number of keys at rest. The position indicator
/// remains visible between swipes, including with a hardware keyboard.
struct KeyBandMetrics: Equatable {
    static let gap: CGFloat = 4
    let visible: Int
    let width: CGFloat

    init(available: CGFloat, minimum: CGFloat, gap: CGFloat = Self.gap) {
        let span = max(44, available) + gap
        visible = max(1, Int(span / (max(44, minimum) + gap)))
        width = span / CGFloat(visible) - gap
    }
}

struct KeyBand<Keys: View>: View {
    let minimum: CGFloat
    @ViewBuilder let keys: (CGFloat) -> Keys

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
        }
    }
}

/// A photo or a file on its way from Add to the computer. The foot holds it,
/// so it goes on while the row shows something else than the keys.
@MainActor @Observable
final class LineUpload {
    var photos = false
    var files = false
    var photo: PhotosPickerItem?
    fileprivate(set) var pending: ReviewedUpload?
    fileprivate(set) var issue: String?
    fileprivate(set) var busy = false
    @ObservationIgnored private var task: Task<Void, Never>?
    @ObservationIgnored private var turn = 0

    fileprivate func review(on host: Computer, terminal: Terminal, _ read: @escaping @MainActor () async throws -> Attachment) {
        run { [self] in pending = try ReviewedUpload(try await read(), on: host, terminal: terminal) }
    }

    fileprivate func send(_ upload: ReviewedUpload, on host: Computer) {
        run {
            guard upload.canInsert(on: host) else { throw BridgeFailure.disconnected }
            let path = try await upload.send(on: host)
            guard let terminal = upload.terminal, upload.canInsert(on: host) else { throw BridgeFailure.disconnected }
            let reference = try AttachmentReference(name: upload.file.name, path: path)
            if terminal.composing {
                terminal.draft = reference.appending(to: terminal.draft)
            } else {
                terminal.paste(reference.quoted + " ")
            }
        }
    }

    /// The last one asked for counts; one that it ends leaves its state alone.
    private func run(_ work: @escaping @MainActor () async throws -> Void) {
        task?.cancel()
        turn += 1
        let mine = turn
        busy = true
        task = Task {
            defer { if turn == mine { busy = false } }
            do { try await work() } catch is CancellationError {} catch { issue = error.localizedDescription }
        }
    }

    fileprivate func forgetPending() { pending = nil }
    fileprivate func forgetIssue() { issue = nil }
}

/// Add, first in the row: write a longer command, send a photo or a file to
/// the computer and put its path in the line, or paste.
struct KeyBarAdd: View {
    let host: Computer
    let terminal: Terminal
    let upload: LineUpload
    @Environment(\.scenePhase) private var phase
    /// The clipboard has words. It changes in other apps too, so it is read
    /// again when this one comes back.
    @State private var words = UIPasteboard.general.hasStrings
    /// The first line of what waits in the closed field.
    private var unsent: String? { terminal.draft.split(whereSeparator: \.isNewline).first.map(String.init) }

    var body: some View {
        GlassCircleMenu("Add", systemImage: "plus", busy: upload.busy) {
            Section {
                Button {
                    terminal.openCompose()
                } label: {
                    Label("Compose…", systemImage: "square.and.pencil")
                    if let unsent { Text(verbatim: unsent) }
                }
                .accessibilityIdentifier("compose-from-key-bar")
            }
            Section {
                Button("Photo…", systemImage: "photo") { upload.photos = true }.disabled(!host.canInteract)
                Button("File…", systemImage: "doc") { upload.files = true }.disabled(!host.canInteract)
                Button("Paste", systemImage: "doc.on.clipboard") {
                    if let text = UIPasteboard.general.string { terminal.paste(text, source: .clipboard) }
                }
                .disabled(!words || !terminal.canType)
            }
        }
        .menuIndicator(.hidden)
        .accessibilityIdentifier("key-bar-add")
        .onReceive(NotificationCenter.default.publisher(for: UIPasteboard.changedNotification)) { _ in
            words = UIPasteboard.general.hasStrings
        }
        .onChange(of: phase) { _, now in if now == .active { words = UIPasteboard.general.hasStrings } }
    }
}

/// What Add asks: which photo or file, and whether it may go to the computer.
struct LineUploadQuestions: ViewModifier {
    @Bindable var upload: LineUpload
    let host: Computer
    let terminal: Terminal

    func body(content: Content) -> some View {
        content
            .photosPicker(
                isPresented: $upload.photos, selection: $upload.photo, matching: .images,
                preferredItemEncoding: .current
            )
            .onChange(of: upload.photo) { _, item in
                guard let item else { return }
                upload.review(on: host, terminal: terminal) {
                    defer { upload.photo = nil }
                    // Its path is for an agent to look at, more often than not.
                    return try await Attachment.photo(item).forAgent().file
                }
            }
            .fileImporter(isPresented: $upload.files, allowedContentTypes: [.data]) { selection in
                guard case .success(let url) = selection else { return }
                upload.review(on: host, terminal: terminal) { try await Attachment.read(url) }
            }
            .askInMiddle(
                Text("Upload to private folder?"),
                item: Binding(get: { upload.pending }, set: { if $0 == nil { upload.forgetPending() } }),
                message: upload.pending?.description
            ) { pending in
                Button("Upload and Add Path") { upload.send(pending, on: host) }.disabled(!pending.canInsert(on: host))
            }
            .alert(
                "The file was not uploaded",
                isPresented: Binding(get: { upload.issue != nil }, set: { if !$0 { upload.forgetIssue() } })
            ) {
                Button("OK", role: .cancel) {}
            } message: {
                Text(verbatim: upload.issue ?? "")
            }
    }
}
