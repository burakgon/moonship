import MoonshipLink
import SwiftUI

/// Under the window's name: the size of its picture, how many arrive each
/// second, and the time to the Mac. Only this reads what is measured, so a
/// menu open on the page stays open as the numbers change.
private struct LiveFacts: ViewModifier {
    let model: LiveScreensModel

    func body(content: Content) -> some View { content.navigationSubtitle(Text(verbatim: words)) }

    private var words: String {
        let playback = model.playback
        guard model.ended == nil, !model.isBare else { return "" }
        guard playback.live, let header = playback.header else { return String(localized: "Connecting") }
        var facts = ["\(header.width) × \(header.height)"]
        // A picture that stands still sends none.
        if let rate = playback.framesPerSecond, rate > 0 { facts.append("\(rate) fps") }
        let host = model.host
        if let time = playback.controlMs ?? (host.directDestination == nil ? nil : host.latency) {
            facts.append("\(max(1, Int(time.rounded()))) ms")
        }
        return facts.joined(separator: " · ")
    }
}

/// One screen or window, watched, and worked from the foot once control is
/// taken. It stands on black in every look, as a picture does.
struct LiveViewer: View {
    @Bindable var model: LiveScreensModel
    /// The list stands beside it: another one is a tap away.
    let beside: Bool
    let back: () -> Void
    /// Where this device is paired anew.
    let pair: () -> Void
    @Environment(\.scenePhase) private var phase
    @FocusState private var focused: Bool

    private var playback: LivePlayback { model.playback }

    /// The size of what is shown; until it arrives, of what was listed.
    private var source: CGSize {
        if let header = playback.header { return CGSize(width: header.width, height: header.height) }
        guard let surface = model.choice?.surface else { return CGSize(width: 16, height: 10) }
        return CGSize(width: surface.width, height: surface.height)
    }

    var body: some View {
        ZStack {
            deck.fullScreenSurface(model.isBare, source: source)
            if model.isBare {
                FloatingControls(
                    start: .bottomTrailing,
                    room: EdgeInsets(top: 108, leading: Measure.edge, bottom: Measure.edge, trailing: Measure.edge)
                ) {
                    GlassCircle("Show Controls", systemImage: "arrow.down.right.and.arrow.up.left") {
                        model.bare = false
                    }
                    .accessibilityIdentifier("live-show")
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background { Color.black.ignoresSafeArea() }
        .environment(\.colorScheme, .dark).environment(\.theme, .oled)
        .environment(\.footMargin, Measure.edge)
        .navigationTitle(Text(verbatim: model.isBare ? "" : model.choice?.surface.name ?? ""))
        .navigationBarTitleDisplayMode(.inline)
        .modifier(LiveFacts(model: model))
        // The system's own way back answers a finger that moves anywhere on
        // the page, which is the Mac's while it is controlled.
        .navigationBarBackButtonHidden(playback.controlling)
        .toolbar {
            if playback.controlling {
                ToolbarItem(placement: .topBarLeading) {
                    Button("Back", systemImage: "chevron.backward", action: back).accessibilityIdentifier("live-back")
                }
            }
            PageMenu { options }
        }
        .toolbarColorScheme(.dark, for: .navigationBar)
        .toolbarVisibility(model.isBare ? .hidden : .automatic, for: .navigationBar)
        .defersSystemGestures(on: model.isBare && playback.controlling ? .vertical : [])
        .onChange(of: playback.controlling) { _, controlling in
            guard !controlling else { return }
            focused = false
            model.controlEnded()
        }
        // What it says must be seen.
        .onChange(of: playback.controlNotice) { _, notice in if notice != nil { model.bare = false } }
    }

    // MARK: The parts

    private var deck: some View {
        GeometryReader { proxy in
            let bare = model.isBare
            let ended = model.ended
            let controlling = playback.controlling && ended == nil && !bare
            let typing = controlling && model.typing
            let division =
                bare ? nil : DisplayDivision.active(in: proxy, minimum: CGSize(width: 228, height: 170))
            let room = typing && division == nil ? above(the: proxy) : proxy.size
            let pad =
                controlling
                && LiveFrames.hasPad(size: room, division: division, wanted: model.pad, typing: typing)
            LiveDeck(division: division, source: source, typing: typing) {
                Group {
                    if let ended { self.ended(ended) } else { picture(pad: pad) }
                }
                .frame(maxWidth: .infinity, maxHeight: .infinity)
                .livePart(.picture)
                if pad, let header = playback.header {
                    LivePad(pointer: model.pointer, header: header, send: playback.send).livePart(.pad)
                }
                if !bare {
                    if let notice = playback.controlNotice, ended == nil {
                        LiveNoticeLine(notice: notice) { playback.controlNotice = nil }
                            .id(notice).livePart(.notice)
                    }
                    foot(pad: pad, low: typing && division == nil && room.height < 130, ended: ended)
                        .livePart(.foot)
                }
            }
            .frame(width: room.width, height: room.height)
        }
    }

    /// All of the room, or what is above the hinge of a device that stands
    /// half folded while its keyboard leaves too little below for a half.
    private func above(the proxy: GeometryProxy) -> CGSize {
        guard
            let hinge = proxy.reservedRegions(kind: .division).first(where: {
                $0.isActive && $0.frame.width > $0.frame.height
            })
        else { return proxy.size }
        let top = hinge.frame.minY - max(4, hinge.margins.top)
        guard top >= 170, top < proxy.size.height else { return proxy.size }
        return CGSize(width: proxy.size.width, height: top)
    }

    @ViewBuilder private func picture(pad: Bool) -> some View {
        if let renderer = playback.renderer, let header = playback.header {
            LiveCanvas(
                renderer: renderer, header: header, controlling: playback.controlling, drag: model.drags,
                fit: model.framing, pointer: pad ? model.pointer : nil, send: playback.send,
                tapped: { model.bare.toggle() }
            )
            // Its last picture stays, dimmed, while the next is on its way.
            .opacity(playback.live ? 1 : 0.4)
            .overlay { if !playback.live { waiting } }
            // Not in the picture the system keeps of the app.
            .overlay { if phase == .background { Color.black } }
        } else {
            waiting
        }
    }

    private var waiting: some View {
        ProgressView().controlSize(.large).accessibilityLabel("Connecting").accessibilityIdentifier("live-waiting")
    }

    @ViewBuilder private func foot(pad: Bool, low: Bool, ended: LiveEnd?) -> some View {
        if let ended {
            if ended == .away {
                AwayLine(host: model.host)
                    .padding(.horizontal, Measure.edge).padding(.top, 6).padding(.bottom, Measure.gap)
            }
        } else if playback.controlling {
            LiveControls(model: model, focused: $focused, pad: pad, low: low)
        } else if playback.header?.allowsInput ?? model.catalog?.allowsInput ?? false {
            MainAction("Take Control", busy: playback.requesting) { model.takeControl() }
                .disabled(!playback.live)
                .accessibilityIdentifier("live-control")
        } else {
            // Where it is allowed: the switch's own words on the Mac.
            FootLine(
                text: Text("View only. On the Mac: Moonship Direct › Allow keyboard and pointer control"),
                id: "live-view-only"
            )
            .padding(.bottom, Measure.gap)
        }
    }

    @ViewBuilder private func ended(_ end: LiveEnd) -> some View {
        if end == .away, model.host.state == .dialing {
            // On the way to the computer the line at the foot says so.
            Color.clear
        } else {
            LiveSign(LiveReason(end), computer: model.host) {
                switch end {
                case .stopped:
                    Button("Resume") { model.resume() }.mainWay().accessibilityIdentifier("live-resume")
                    another
                case .gone: another
                case .refused: LivePair(action: pair)
                case .off, .permission, .away: EmptyView()
                }
            }
        }
    }

    @ViewBuilder private var another: some View {
        if !beside {
            Button("Choose Another Window", action: back)
                .buttonStyle(.bordered).buttonBorderShape(.capsule).controlSize(.large)
                .accessibilityIdentifier("live-another")
        }
    }

    // MARK: The menu

    @ViewBuilder private var options: some View {
        Menu {
            Picker("Picture Quality", selection: $model.quality) {
                Text("Adaptive").tag(LiveQuality.adaptive)
                Text("High Detail").tag(LiveQuality.sharp)
                Text("Low Data").tag(LiveQuality.lowData)
            }
        } label: {
            Label("Picture Quality", systemImage: "dial.medium")
        }
        Toggle(
            "Fill Screen", systemImage: "arrow.up.left.and.arrow.down.right",
            isOn: Binding(get: { model.framing.fill }, set: { model.framing = LiveFraming(fill: $0) }))
        Button("Hide Controls", systemImage: "rectangle") {
            focused = false
            model.typing = false
            model.bare = true
        }
        .disabled(model.ended != nil || playback.header == nil)
        #if DEBUG && targetEnvironment(simulator)
            if ProcessInfo.processInfo.arguments.contains("-MoonshipCutVideo") {
                Button("Interrupt Test Video") { playback.interruptFixture() }
                    .accessibilityIdentifier("cut-fixture-video")
            }
        #endif
    }
}

/// Why there is nothing to list, or to see.
enum LiveReason: Equatable {
    case unpaired, refused, away, silent, off, permission, nothing, stopped, gone

    init(_ end: LiveEnd) {
        switch end {
        case .stopped: self = .stopped
        case .gone: self = .gone
        case .off: self = .off
        case .permission: self = .permission
        case .refused: self = .refused
        case .away: self = .away
        }
    }
}

/// The page that says so, with what brings it back.
struct LiveSign<Ways: View>: View {
    private let reason: LiveReason
    private let computer: Computer
    private let ways: Ways
    @Environment(Fleet.self) private var fleet

    init(_ reason: LiveReason, computer: Computer, @ViewBuilder ways: () -> Ways = { EmptyView() }) {
        self.reason = reason
        self.computer = computer
        self.ways = ways()
    }

    var body: some View {
        let name = fleet.computerName(computer)
        ContentUnavailableView {
            Group {
                switch reason {
                case .unpaired: Label("Screens come with Moonship Direct", systemImage: "display")
                case .refused: Label("\(name) no longer accepts this device", systemImage: "key.slash")
                case .away: Label("\(name) is offline", systemImage: "wifi.slash")
                case .silent: Label("\(name) did not answer", systemImage: "display.trianglebadge.exclamationmark")
                case .off: Label("Screens are not shared", systemImage: "display")
                case .permission: Label("Screen permission needed", systemImage: "lock.display")
                case .nothing: Label("Nothing to show", systemImage: "display")
                case .stopped: Label("Live view stopped", systemImage: "pause.circle")
                case .gone: Label("No longer open on the Mac", systemImage: "macwindow")
                }
            }
            // On the whole page it would be the name of its buttons too.
            .accessibilityIdentifier("live-sign")
        } description: {
            switch reason {
            case .refused: Text("Pair it again with Moonship Direct.")
            // The words of the Mac's own windows, one after the other.
            case .off: Text("On the Mac: Moonship Direct › Share displays and windows")
            case .permission: Text("On the Mac: Privacy & Security › Screen & System Audio Recording › Moonship")
            case .gone: Text("It is shown here again once it is back.")
            default: EmptyView()
            }
        } actions: {
            ways
        }
    }
}

/// Opens where this device gets its key.
struct LivePair: View {
    let action: () -> Void
    var body: some View {
        Button("Moonship Direct…", action: action).mainWay().accessibilityIdentifier("live-pair")
    }
}

extension View {
    /// The one way on from a page with nothing on it.
    func mainWay() -> some View {
        buttonStyle(.borderedProminent).buttonBorderShape(.capsule).tint(Brand.blue).controlSize(.large)
            .padding(.top, 10)
    }
}
