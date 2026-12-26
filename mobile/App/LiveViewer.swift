import MoonshipLink
import SwiftUI

extension LiveScreensModel {
    /// The size of the picture, how many arrive each second, and the time to
    /// the Mac. `longest`: as long as these words ever are for this picture.
    fileprivate func facts(longest: Bool = false) -> String {
        guard ended == nil, !isBare else { return "" }
        let measured = playback.live ? playback.header : nil
        guard longest || measured != nil else { return String(localized: "Connecting") }
        let width = playback.header?.width ?? choice?.surface.width ?? 0
        let height = playback.header?.height ?? choice?.surface.height ?? 0
        var facts = ["\(width) × \(height)"]
        // A picture that stands still sends none.
        if let rate = longest ? 888 : playback.framesPerSecond, rate > 0 { facts.append("\(rate) fps") }
        if let time = longest ? 888 : playback.controlMs ?? (host.directDestination == nil ? nil : host.latency) {
            facts.append("\(max(1, Int(time.rounded()))) ms")
        }
        return facts.joined(separator: " · ")
    }
}

/// What is measured, under the window's name. Only this reads it, so a menu
/// open on the page stays open as the numbers change.
private struct LiveFacts: ViewModifier {
    let model: LiveScreensModel
    @Environment(\.dynamicTypeSize) private var type

    func body(content: Content) -> some View {
        content.navigationSubtitle(Text(verbatim: type.isAccessibilitySize ? "" : model.facts()))
    }
}

/// The same at the accessibility sizes. The bar gives that place one line,
/// and cuts its own words there: these come at a size that fits.
private struct LargeFacts: ViewModifier {
    let model: LiveScreensModel
    @Environment(Fleet.self) private var fleet
    @Environment(\.dynamicTypeSize) private var type
    @State private var width: CGFloat = 0

    func body(content: Content) -> some View {
        content
            .toolbar {
                if type.isAccessibilitySize, model.ended == nil, !model.isBare {
                    ToolbarItem(placement: .subtitle) {
                        LiveNumbers(model: model, size: size, leading: fleet.sideBar)
                    }
                }
            }
            .onGeometryChange(for: CGFloat.self) {
                $0.size.width
            } action: {
                width = $0
            }
    }

    /// As large as the bar's title, larger beside a Duo's column, where the
    /// line has no buttons at its ends; and never too large for the longest
    /// numbers, so that they keep their size as they change.
    private var size: CGFloat {
        let most: CGFloat = fleet.sideBar ? 22 : 17
        let ends = Measure.margin + (fleet.sideBar ? 0 : Measure.target + Measure.gap)
        let font = UIFont.monospacedDigitSystemFont(ofSize: most, weight: .regular)
        let longest = (model.facts(longest: true) as NSString).size(withAttributes: [.font: font]).width
        guard width > 0, longest > width - 2 * ends else { return most }
        return max(10, (most * (width - 2 * ends) / longest).rounded(.down))
    }
}

/// They have the room of the longest, so the bar does not lay itself out anew
/// with every digit.
private struct LiveNumbers: View {
    let model: LiveScreensModel
    let size: CGFloat
    let leading: Bool

    var body: some View {
        Text(verbatim: model.facts(longest: true)).hidden()
            .overlay(alignment: leading ? .leading : .center) {
                Text(verbatim: model.facts()).fixedSize().accessibilityIdentifier("live-numbers")
            }
            .font(.system(size: size)).monospacedDigit().lineLimit(1).fixedSize()
            .foregroundStyle(Ink.secondary)
    }
}

/// One screen or window, watched, and worked from the foot once control is
/// taken. It stands on black in every look, as a picture does.
struct LiveViewer: View {
    @Bindable var model: LiveScreensModel
    /// The list stands beside it: another one is a tap away.
    let beside: Bool
    let back: () -> Void
    @Environment(Fleet.self) private var fleet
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
        .modifier(LiveFacts(model: model)).modifier(LargeFacts(model: model))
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
            // Where it is allowed: the page of the Mac's settings.
            Group {
                if model.host.neighbours.older {
                    FootLine(
                        text: Text("View only. Update Moonship on the Mac to allow more there."), id: "live-view-only",
                        title: "Update…", undoID: "open-updates"
                    ) { fleet.openUpdates(of: model.host) }
                } else {
                    FootLine(
                        text: Text("View only. Allow control on the Mac: Settings › Computers and Phones"),
                        id: "live-view-only")
                }
            }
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
                case .refused: LiveScan()
                case .off, .permission, .away: EmptyView()
                }
            }
        }
    }

    @ViewBuilder private var another: some View {
        if !beside {
            Button("Choose Another Window", action: back)
                .quietWay().accessibilityIdentifier("live-another")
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
                case .unpaired: Label("Scan its code to see its screens", systemImage: "qrcode.viewfinder")
                case .refused: Label("\(name) no longer knows this phone", systemImage: "iphone.slash")
                case .away: Label("\(name) is not connected", systemImage: "wifi.slash")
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
            case .unpaired: Text("Screens come only to a phone that was connected by the code this computer shows.")
            // An older one has the switch elsewhere, under another name.
            case .off:
                computer.neighbours.older
                    ? Text(
                        "Update Moonship on \(name). You then turn its screens on there, in Settings › Computers and Phones."
                    )
                    : Text("On the Mac, turn on screen sharing in Moonship: Settings › Computers and Phones.")
            case .permission: Text("On the Mac: Privacy & Security › Screen & System Audio Recording › Moonship")
            case .gone: Text("It is shown here again once it is back.")
            default: EmptyView()
            }
        } actions: {
            if reason == .off, computer.neighbours.older { UpdateWay(host: computer) }
            ways
        }
    }
}

/// By the code that the Mac shows it knows this phone, or knows it again.
struct LiveScan: View {
    @Environment(Fleet.self) private var fleet
    var body: some View {
        Button("Scan a Code") { fleet.addComputer(by: .scan) }.mainWay().accessibilityIdentifier("live-scan")
    }
}
