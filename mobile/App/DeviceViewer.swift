import MoonshipBridge
import MoonshipLink
import SwiftUI

extension Device {
    /// What it looks like.
    var sign: String {
        switch form {
        case .phone: system == .ios ? "iphone" : "smartphone"
        case .foldable: "book"
        case .tablet: "ipad"
        case .watch: "applewatch"
        case .other: "display"
        }
    }

    /// Its kind and its system's version; its kind only where its own name
    /// does not say it.
    var about: String {
        [name.localizedCaseInsensitiveContains(model) ? "" : model, version].filter { !$0.isEmpty }
            .joined(separator: " · ")
    }
}

/// What stands on the glass of a device that shows nothing now, and what
/// helps.
enum DeviceSilence: Equatable {
    case broken(String), off, stopping, starting, dark, fault(String?), coming

    /// None while its picture is live.
    @MainActor init?(_ device: Device, _ playback: DevicePlayback) {
        if let why = device.broken { self = .broken(why) } else if device.state == .off { self = .off } else if device.state == .stopping {
            self = .stopping
        } else {
            switch playback.wait {
            case .off: self = .off
            case .stopping: self = .stopping
            case .starting: self = .starting
            case .dark: self = .dark
            case .fault(let told): self = .fault(told)
            case nil:
                if playback.live { return nil }
                self = device.state == .starting && playback.renderer == nil ? .starting : .coming
            }
        }
    }

    /// How dark its last picture is made.
    var dim: CGFloat {
        switch self {
        case .coming: 0.55
        case .dark: 0
        default: 1
        }
    }
}

/// What is measured, under the device's name. Only this reads it, so a menu
/// open on the page stays open as the numbers change.
private struct DeviceFacts: ViewModifier {
    let model: DevicesModel
    let device: Device
    @Environment(\.dynamicTypeSize) private var type

    func body(content: Content) -> some View {
        content.navigationSubtitle(Text(verbatim: type.isAccessibilitySize || model.bare ? "" : facts))
    }

    private var facts: String {
        var facts = [device.version]
        // A picture that stands still sends none.
        if model.playback.live, let rate = model.playback.framesPerSecond, rate > 0 { facts.append("\(rate) fps") }
        if model.playback.live, let trip = model.trip { facts.append("\(max(1, Int(trip.rounded()))) ms") }
        return facts.filter { !$0.isEmpty }.joined(separator: " · ")
    }
}

/// Where the picture of a device and its buttons stand. The buttons are under
/// it, beside it where the room is wide and low, as on a phone on its side,
/// and on the other half of a device that stands half folded: nothing lies
/// across the hinge.
struct DeviceFrames: Equatable {
    let picture: CGRect
    let foot: CGRect
    static let column: CGFloat = 84

    static func aside(_ size: CGSize) -> Bool { size.height < 460 && size.width > size.height * 1.2 }

    /// `foot`: the height the buttons take.
    init(size: CGSize, division: DisplayDivision?, foot height: CGFloat) {
        if let division {
            if division.horizontal {
                picture = CGRect(x: 0, y: 0, width: division.firstEnd, height: size.height)
                foot = CGRect(
                    x: division.secondStart, y: max(0, size.height - height), width: division.length(first: false),
                    height: height)
            } else {
                picture = CGRect(x: 0, y: 0, width: size.width, height: division.firstEnd)
                foot = CGRect(
                    x: 0, y: division.secondStart + max(0, (division.length(first: false) - height) / 2),
                    width: size.width, height: height)
            }
        } else if Self.aside(size) {
            let x = size.width - Self.column
            picture = CGRect(x: 0, y: 0, width: x, height: size.height)
            foot = CGRect(x: x, y: max(0, (size.height - height) / 2), width: Self.column, height: min(height, size.height))
        } else {
            let above = max(0, size.height - height)
            picture = CGRect(x: 0, y: 0, width: size.width, height: above)
            foot = CGRect(x: 0, y: above, width: size.width, height: height)
        }
    }

    static func footWidth(_ size: CGSize, division: DisplayDivision?) -> CGFloat {
        if let division { return division.horizontal ? division.length(first: false) : size.width }
        return aside(size) ? column : size.width
    }
}

/// Lays the page out by `DeviceFrames`. The picture keeps its identity
/// wherever it stands, and with it the keyboard and every finger on it.
private struct DeviceDeck: Layout {
    let division: DisplayDivision?

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        proposal.replacingUnspecifiedDimensions()
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let width = DeviceFrames.footWidth(bounds.size, division: division)
        let height = subviews.count > 1 ? subviews[1].sizeThatFits(ProposedViewSize(width: width, height: nil)).height : 0
        let frames =
            subviews.count > 1 || division != nil
            ? DeviceFrames(size: bounds.size, division: division, foot: height) : nil
        let all = frames.map { [$0.picture, $0.foot] } ?? [CGRect(origin: .zero, size: bounds.size)]
        for (view, frame) in zip(subviews, all) {
            view.place(
                at: CGPoint(x: bounds.minX + frame.minX, y: bounds.minY + frame.minY), anchor: .topLeading,
                proposal: ProposedViewSize(frame.size))
        }
    }
}

/// One device, looked at and used. It stands on black in every look, as a
/// picture does.
struct DeviceViewer: View {
    @Bindable var model: DevicesModel
    let device: Device
    /// The list stands beside it: another one is a tap away.
    let beside: Bool
    /// Back to where it was opened from; none where that is the list.
    var leaves: (() -> Void)?
    /// To the list.
    let all: () -> Void
    @Environment(\.scenePhase) private var phase
    /// What comes has been waited for a while: until then nothing says so.
    @State private var late = false

    private var playback: DevicePlayback { model.playback }
    private var silence: DeviceSilence? { DeviceSilence(device, playback) }
    /// An iPhone has its camera where this one has it.
    private var whole: Bool { device.system == .ios && device.form == .phone && (playback.screen?.corners.first ?? 0) > 0 }

    var body: some View {
        ZStack(alignment: .bottom) {
            deck
                .fullScreenSurface(model.bare, source: playback.screen?.size ?? device.size, whole: whole)
                .ignoresSafeArea(.keyboard)
            if model.typing { DeviceKeys(model: model) }
            if model.bare, !model.typing {
                FloatingControls(
                    start: .bottomTrailing,
                    room: EdgeInsets(top: 108, leading: Measure.edge, bottom: Measure.edge, trailing: Measure.edge)
                ) {
                    GlassCircle("Show Controls", systemImage: "arrow.down.right.and.arrow.up.left") {
                        withAnimation(.snappy) { model.bare = false }
                    }
                    .accessibilityIdentifier("device-show")
                }
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .background { Color.black.ignoresSafeArea() }
        .environment(\.colorScheme, .dark).environment(\.theme, .oled)
        .environment(\.footMargin, Measure.edge).environment(\.overPicture, true)
        .navigationTitle(Text(verbatim: model.bare ? "" : device.name))
        .navigationBarTitleDisplayMode(.inline)
        .modifier(DeviceFacts(model: model, device: device))
        // The system's own way back answers a finger that moves anywhere on
        // the page, which is the device's.
        .navigationBarBackButtonHidden()
        .toolbar {
            if !beside {
                ToolbarItem(placement: .topBarLeading) {
                    // An Android has a Back of its own, at the foot.
                    Button(leaves == nil ? "All Devices" : "Back", systemImage: "chevron.backward", action: leaves ?? all)
                        .accessibilityIdentifier("devices-back")
                }
            }
            PageMenu { DeviceMenu(model: model, device: device) }
        }
        .toolbarTitleMenu { others }
        .toolbarColorScheme(.dark, for: .navigationBar)
        .toolbarVisibility(model.bare ? .hidden : .automatic, for: .navigationBar)
        .onChange(of: device.id) { late = false }
        .task(id: silence == .coming) {
            guard silence == .coming, (try? await Task.sleep(for: .milliseconds(400))) != nil else { return late = false }
            late = true
        }
    }

    // MARK: The parts

    private var deck: some View {
        GeometryReader { proxy in
            let division =
                model.bare ? nil : DisplayDivision.active(in: proxy, minimum: CGSize(width: 228, height: 170))
            let aside = division == nil && DeviceFrames.aside(proxy.size)
            VStack(spacing: 0) {
                if !model.bare, !aside, running.count > 1 { chips }
                DeviceDeck(division: division) {
                    picture
                    if !model.bare { DeviceFoot(model: model, device: device, column: aside, live: silence == nil) }
                }
            }
        }
    }

    private var picture: some View {
        DeviceCanvas(
            model: model, device: device, renderer: playback.renderer, screen: playback.screen,
            dim: silence?.dim ?? 0, bare: model.bare, typing: model.typing
        )
        .overlay { if let silence { DeviceSilent(model: model, device: device, silence: silence, late: late) } }
        // Not in the picture the system keeps of the app.
        .overlay { if phase == .background { Color.black } }
        .overlay(alignment: .bottom) { said }
        .padding(.top, model.bare ? 0 : 4)
    }

    private var said: some View {
        VStack(spacing: 0) {
            SaidLine(said: $model.said)
            Group {
                if model.cut {
                    // The list beside it says so itself.
                    if !beside { DevicesCut(model: model) }
                } else if silence == nil, let deaf = device.deaf {
                    NetLine(.noted, text: Text(verbatim: ChatWords.sentences(deaf)), textID: "device-deaf")
                }
            }
            .padding(.horizontal, Measure.edge).padding(.bottom, Measure.gap)
        }
        .frame(maxWidth: 480)
    }

    // MARK: Those that run

    private var running: [Device] {
        guard let list = model.list else { return [] }
        // The one in front keeps its place while it is off.
        return list.devices.filter { $0.state != .off || $0.id == device.id }
    }

    private var chips: some View {
        TabChips(
            tabs: running.map { one in
                let called = model.called.contains(one.id)
                return TabChips<Device.ID>.Item(
                    id: one.id, title: one.name, testID: "device-chip-" + one.name, symbol: one.sign,
                    value: called ? String(localized: "An agent shows it") : nil, news: called)
            },
            selected: Binding(get: { device.id }, set: { model.show($0) })
        )
        .padding(.horizontal, Measure.gap)
    }

    @ViewBuilder private var others: some View {
        Section {
            // With its system: an iPhone and an Android phone often bear one name.
            ForEach(running) { one in
                Toggle(isOn: Binding(get: { one.id == device.id }, set: { _ in model.show(one.id) })) {
                    Text(verbatim: one.name)
                    Text(verbatim: one.version)
                    Image(systemName: one.sign)
                }
            }
        }
        if !beside { Button("All Devices", systemImage: "square.grid.2x2", action: all) }
    }
}

/// What a device says that shows nothing, over the middle of its glass.
private struct DeviceSilent: View {
    let model: DevicesModel
    let device: Device
    let silence: DeviceSilence
    let late: Bool

    var body: some View {
        VStack(spacing: 14) {
            switch silence {
            case .broken(let why): words(Text("It cannot be started."), Text(verbatim: ChatWords.sentences(why)))
            case .off:
                words(Text("It is off."))
                way("Start", "device-start") { model.show(device.id) }
            case .stopping: waits(Text("Shutting down…"))
            case .starting: waits(Text("Starting…"))
            case .dark:
                words(Text("The screen is off."))
                way("Wake", "device-wake") { model.press("lock") }
            case .fault(let why):
                words(why.map { Text(verbatim: ChatWords.sentences($0)) } ?? Text("Its screen does not come."))
                way("Try Again", "device-again") { model.again() }
            // Where the line is broken for a while, that is said at the foot.
            case .coming: if late, !model.cut { waits(nil) }
            }
        }
        .multilineTextAlignment(.center)
        .padding(20)
        .frame(maxWidth: 300)
        .dynamicTypeSize(...DynamicTypeSize.accessibility2)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("device-silent")
    }

    @ViewBuilder private func words(_ first: Text, _ second: Text? = nil) -> some View {
        first.font(.headline)
        second?.font(.subheadline).foregroundStyle(Ink.secondary)
    }

    @ViewBuilder private func waits(_ words: Text?) -> some View {
        ProgressView().controlSize(.large).accessibilityLabel(words ?? Text("Connecting"))
        words?.font(.subheadline.weight(.medium)).foregroundStyle(Ink.secondary)
    }

    private func way(_ name: LocalizedStringKey, _ id: String, _ action: @escaping () -> Void) -> some View {
        Button(name, action: action).buttonStyle(.borderedProminent).buttonBorderShape(.capsule).tint(Brand.blue)
            .accessibilityIdentifier(id)
    }
}

// MARK: - The buttons

/// The buttons of a device, each by its name: under its picture, or beside it.
/// Over them how long its screen is recorded by now.
private struct DeviceFoot: View {
    let model: DevicesModel
    let device: Device
    let column: Bool
    let live: Bool

    private struct Act: Identifiable {
        let name: LocalizedStringKey
        let symbol: String
        let id: String
        let press: () -> Void
    }

    private var acts: [Act] {
        func press(_ name: LocalizedStringKey, _ symbol: String, _ button: String) -> Act {
            Act(name: name, symbol: symbol, id: button) { model.press(button) }
        }
        let home = press("Home Screen", "house", "home")
        let whole = Act(name: "Full Screen", symbol: "arrow.up.left.and.arrow.down.right", id: "bare") {
            withAnimation(.snappy) { model.bare = true }
        }
        if device.form == .watch { return [home, whole] }
        let rotate = Act(name: "Rotate", symbol: "rotate.right", id: "rotate") { model.turn("rotate") }
        let keyboard = Act(name: "Keyboard", symbol: "keyboard", id: "keyboard") { model.typing = true }
        return device.system == .android
            ? [
                press("Back", "arrowtriangle.backward", "back"), home, press("Recents", "square.on.square", "switcher"),
                rotate, keyboard, whole,
            ] : [home, press("Lock", "lock", "lock"), rotate, keyboard, whole]
    }

    var body: some View {
        let layout = column ? AnyLayout(VStackLayout(spacing: 0)) : AnyLayout(HStackLayout(spacing: 0))
        VStack(spacing: 6) {
            if let film = model.film { DeviceFilming(film: film, narrow: column) { model.finishFilm() } }
            layout {
                ForEach(acts) { act in
                    Button(action: act.press) { DeviceButton(name: Text(act.name), symbol: act.symbol, low: column) }
                        .buttonStyle(DevicePress())
                        .disabled(!live && act.id != "bare")
                        .accessibilityIdentifier("device-" + act.id)
                }
                if device.form == .foldable { fold }
            }
            .frame(maxWidth: column ? DeviceFrames.column : 520)
        }
        .frame(maxWidth: .infinity)
        .padding(.horizontal, column ? 0 : Measure.gap)
        .padding(.top, column ? 0 : 6)
    }

    private var fold: some View {
        Menu {
            Button("Unfolded") { model.fold("open") }
            Button("Half Folded") { model.fold("half") }
            Button("Folded") { model.fold("closed") }
        } label: {
            DeviceButton(name: Text("Fold"), symbol: "book", low: column)
        }
        .buttonStyle(DevicePress())
        .disabled(!live)
        .accessibilityIdentifier("device-fold")
    }
}

private struct DeviceButton: View {
    let name: Text
    let symbol: String
    /// In a column there may be six of them in the height of a phone's side.
    let low: Bool

    var body: some View {
        VStack(spacing: low ? 1 : 3) {
            Image(systemName: symbol).font(.system(size: low ? 17 : 19, weight: .medium)).frame(height: low ? 20 : 24)
                .accessibilityHidden(true)
            name.font(.caption2).lineLimit(1).minimumScaleFactor(0.75)
        }
        .foregroundStyle(.white)
        .frame(maxWidth: .infinity, minHeight: low ? 42 : 48)
        .contentShape(.rect)
        // As the names under a phone's places: held down each is shown large.
        .dynamicTypeSize(...DynamicTypeSize.xLarge)
        .accessibilityShowsLargeContentViewer { Label { name } icon: { Image(systemName: symbol) } }
    }
}

private struct DevicePress: ButtonStyle {
    @Environment(\.isEnabled) private var enabled

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .background(.white.opacity(configuration.isPressed ? 0.16 : 0), in: .rect(cornerRadius: 12))
            .opacity(enabled ? 1 : 0.35)
    }
}

/// How long the screen is recorded by now, and its end.
private struct DeviceFilming: View {
    let film: DeviceFilm
    let narrow: Bool
    let stop: () -> Void

    var body: some View {
        Button(action: stop) {
            let layout = narrow ? AnyLayout(VStackLayout(spacing: 1)) : AnyLayout(HStackLayout(spacing: 8))
            layout {
                Text(film.began, style: .timer).monospacedDigit().fixedSize()
                Text("Stop Recording").lineLimit(narrow ? 2 : 1)
            }
            .multilineTextAlignment(.center)
            .font(narrow ? .caption2.weight(.semibold) : .footnote.weight(.semibold)).foregroundStyle(.white)
            .padding(.horizontal, narrow ? 6 : 14).frame(minHeight: 34)
            .background(.red, in: .rect(cornerRadius: narrow ? 12 : 17))
            .contentShape(.rect.inset(by: -5))
        }
        .buttonStyle(.plain)
        .dynamicTypeSize(...DynamicTypeSize.xxLarge)
        .accessibilityIdentifier("device-film-stop")
    }
}

/// What stands on this phone's keyboard while it types on a device, or at the
/// foot where one is connected: the keys it does not have itself, what was
/// copied here, and the way out.
private struct DeviceKeys: View {
    let model: DevicesModel

    var body: some View {
        HStack(spacing: 4) {
            ScrollView(.horizontal) {
                HStack(spacing: 4) {
                    key(Text(Image(systemName: "arrow.left")), "Left", DeviceKey.left)
                    key(Text(Image(systemName: "arrow.down")), "Down", DeviceKey.down)
                    key(Text(Image(systemName: "arrow.up")), "Up", DeviceKey.up)
                    key(Text(Image(systemName: "arrow.right")), "Right", DeviceKey.right)
                    PasteButton(payloadType: String.self) { if let text = $0.first { model.paste(text) } }
                        .labelStyle(.titleOnly).buttonBorderShape(.capsule).tint(Color(white: 0.25))
                        .accessibilityIdentifier("device-paste")
                    key(Text(verbatim: "tab"), "Tab", DeviceKey.tab)
                    key(Text(verbatim: "esc"), "Escape", DeviceKey.escape)
                }
            }
            .scrollIndicators(.hidden).scrollBounceBehavior(.basedOnSize, axes: .horizontal)
            Button("Done") { model.typing = false }
                .font(.subheadline.weight(.semibold)).buttonStyle(.plain).foregroundStyle(Brand.blue)
                .padding(.horizontal, 10).frame(minHeight: Measure.target).contentShape(.rect)
                .accessibilityIdentifier("device-keys-done")
        }
        .padding(.horizontal, Measure.gap)
        .frame(height: DevicePad.keys)
        .background(Color(white: 0.09))
        .dynamicTypeSize(...DynamicTypeSize.xxLarge)
    }

    private func key(_ face: Text, _ name: LocalizedStringKey, _ usage: Int) -> some View {
        Button { model.strike(usage) } label: {
            face.font(.subheadline.weight(.medium)).foregroundStyle(.white)
                .frame(minWidth: 35, minHeight: 36).background(Color(white: 0.2), in: .rect(cornerRadius: 9))
                .frame(minHeight: Measure.target).contentShape(.rect)
        }
        .buttonStyle(.plain).buttonRepeatBehavior(.enabled)
        .accessibilityLabel(name)
    }
}

// MARK: - The menu

/// All that a device can do, in the words of the window's own menu.
struct DeviceMenu: View {
    @Bindable var model: DevicesModel
    let device: Device
    @Environment(Fleet.self) private var fleet

    private var on: Bool { device.state == .on }
    private var ios: Bool { device.system == .ios }

    var body: some View {
        if on {
            Section {
                Button("Paste", systemImage: "doc.on.clipboard") {
                    if let text = UIPasteboard.general.string { model.paste(text) }
                }
                Button("Open a Link…", systemImage: "link") { model.asked = DeviceAsk(.link, device) }
                Button("Apps…", systemImage: "square.grid.2x2") { model.opened = .apps(device.id) }
                Button("Install an App…", systemImage: "square.and.arrow.down") {
                    model.asked = DeviceAsk(.install, device)
                }
                if !ios {
                    Button("Send a Notification…", systemImage: "app.badge") {
                        model.asked = DeviceAsk(.push(app: nil, name: device.name), device)
                    }
                }
            }
            Section {
                Button("Share Picture…", systemImage: "square.and.arrow.up") { model.sharePicture() }
                Button("Copy Picture", systemImage: "doc.on.doc") { model.copyPicture() }
                if model.film != nil {
                    Button("Stop Recording", systemImage: "stop.circle") { model.finishFilm() }
                } else {
                    Button("Record the Screen", systemImage: "record.circle") { model.startFilm() }
                }
                Button("Logs in a Terminal", systemImage: "apple.terminal") { fleet.openDeviceLogs(device.id, on: model.host) }
            }
            Section {
                if device.form != .watch {
                    presses
                    display
                }
                places
                if device.form != .watch {
                    faces
                    toggle("On-Screen Keyboard", "keyboard", "keyboard")
                }
                Button("Memory Warning", systemImage: "memorychip") {
                    model.does(
                        "memory", of: device.id, then: String(localized: "The device was told that it is short of memory"))
                }
            }
            Section {
                Menu("Picture Quality", systemImage: "dial.medium") {
                    Picker("Picture Quality", selection: $model.quality) {
                        Text("Adaptive").tag(LiveQuality.adaptive)
                        Text("High Detail").tag(LiveQuality.sharp)
                        Text("Low Data").tag(LiveQuality.lowData)
                    }
                    .pickerStyle(.inline).labelsHidden()
                }
            }
        }
        DeviceEnds(model: model, device: device)
    }

    private var presses: some View {
        Menu("Press", systemImage: "hand.tap") {
            Section {
                Button(ios ? "App Switcher" : "Recent Apps", systemImage: "square.on.square") { model.press("switcher") }
                Button("Lock", systemImage: "lock") { model.press("lock") }
                Button("Volume Up", systemImage: "speaker.plus") { model.press("volumeup") }
                Button("Volume Down", systemImage: "speaker.minus") { model.press("volumedown") }
            }
            Section {
                Button("Rotate Left", systemImage: "rotate.left") { model.turn("left") }
                Button("Rotate Right", systemImage: "rotate.right") { model.turn("right") }
                Button("Shake", systemImage: "iphone.gen3.motion") { model.does("shake", of: device.id) }
            }
        }
    }

    private var display: some View {
        Menu("Display", systemImage: "sun.max") {
            Picker("Appearance", selection: choice("appearance")) {
                Text("Light").tag("light")
                Text("Dark").tag("dark")
            }
            .pickerStyle(.inline).labelsHidden()
            Section {
                Picker("Text Size", selection: choice("text")) {
                    ForEach(ios ? DeviceChoices.sizes : DeviceChoices.androidSizes, id: \.value) { Text($0.name).tag($0.value) }
                }
                .pickerStyle(.menu)
                if ios {
                    toggle("Increase Contrast", "contrast")
                } else {
                    toggle("High Contrast Text", "contrast")
                    toggle("Bold Text", "bold")
                    toggle("No Animations", "motion")
                    toggle("Slow Animations", "slow")
                    toggle("Show Touches", "touches")
                    toggle("Layout Bounds", "layout")
                    toggle("Airplane Mode", "airplane")
                }
            }
            Section { toggle("Clean Status Bar (9:41)", "clock") }
        }
    }

    private var places: some View {
        Menu("Location", systemImage: "location") {
            Section {
                ForEach(DeviceChoices.places, id: \.north) { place in
                    Button(place.name) {
                        model.does(
                            "location", of: device.id, ["north": .number(place.north), "east": .number(place.east)],
                            then: String(localized: "The location is set"))
                    }
                }
            }
            Section {
                Button("Another Place…", systemImage: "mappin.and.ellipse") { model.asked = DeviceAsk(.place, device) }
                Button("Back to Its Own", systemImage: "location.slash") { model.does("location", of: device.id) }
            }
        }
    }

    private var faces: some View {
        Menu(ios ? "Face ID" : "Fingerprint", systemImage: ios ? "faceid" : "touchid") {
            Button(ios ? "Matching Face" : "Known Finger", systemImage: "checkmark") {
                model.does("face", of: device.id, ["fits": .string("yes")])
            }
            Button(ios ? "Another Face" : "Unknown Finger", systemImage: "xmark") {
                model.does("face", of: device.id, ["fits": .string("no")])
            }
        }
    }

    private func choice(_ what: String) -> Binding<String> {
        Binding(get: { model.setting(what)?.string ?? "" }, set: { model.set(what, .string($0)) })
    }

    @ViewBuilder private func toggle(_ name: LocalizedStringKey, _ what: String, _ symbol: String? = nil) -> some View {
        let on = Binding(get: { model.isOn(what) }, set: { model.set(what, .bool($0)) })
        if let symbol { Toggle(name, systemImage: symbol, isOn: on) } else { Toggle(name, isOn: on) }
    }
}

/// How a device begins and ends, and what empties it.
struct DeviceEnds: View {
    let model: DevicesModel
    let device: Device

    var body: some View {
        Section {
            if device.state == .off {
                Button("Start", systemImage: "play") { model.show(device.id) }.disabled(device.broken != nil)
            } else {
                Button("Restart", systemImage: "arrow.clockwise") { model.does("restart", of: device.id) }
                Button("Shut Down", systemImage: "power") { model.does("stop", of: device.id) }
            }
            Button(
                device.system == .ios ? "Erase All Content…" : "Wipe Data…", systemImage: "eraser", role: .destructive
            ) { model.grave = .erase(device) }
        }
    }
}

/// What the menus offer to choose from, as the window's have it
/// (`crates/moonship/src/app/window/devices/menus.rs`).
enum DeviceChoices {
    struct Choice {
        let name: LocalizedStringKey
        let value: String
        init(_ name: LocalizedStringKey, _ value: String) { (self.name, self.value) = (name, value) }
    }
    struct Place {
        let name: LocalizedStringKey
        let north, east: Double
        init(_ name: LocalizedStringKey, _ north: Double, _ east: Double) {
            (self.name, self.north, self.east) = (name, north, east)
        }
    }

    static var places: [Place] {
        [
            Place("Istanbul", 41.0082, 28.9784), Place("London", 51.5074, -0.1278), Place("Berlin", 52.52, 13.405),
            Place("New York", 40.7128, -74.006), Place("San Francisco", 37.7749, -122.4194),
            Place("Tokyo", 35.6762, 139.6503), Place("Sydney", -33.8688, 151.2093),
        ]
    }

    static var sizes: [Choice] {
        [
            Choice("Small", "small"), Choice("Medium", "medium"), Choice("Large", "large"),
            Choice("Extra Large", "extra-large"), Choice("2× Extra Large", "extra-extra-large"),
            Choice("3× Extra Large", "extra-extra-extra-large"), Choice("Accessibility Medium", "accessibility-medium"),
            Choice("Accessibility Extra Large", "accessibility-extra-large"),
            Choice("Largest", "accessibility-extra-extra-extra-large"),
        ]
    }

    /// Of these an Android has one step each.
    static var androidSizes: [Choice] {
        [
            Choice("Small", "small"), Choice("Default", "large"), Choice("Large", "extra-large"),
            Choice("Larger", "extra-extra-large"), Choice("Very Large", "extra-extra-extra-large"),
            Choice("Huge", "accessibility-extra-large"), Choice("Largest", "accessibility-extra-extra-extra-large"),
        ]
    }

    static func permissions(_ system: Device.System) -> [Choice] {
        system == .ios
            ? [
                Choice("Photos", "photos"), Choice("Add to Photos", "photos-add"), Choice("Microphone", "microphone"),
                Choice("Location While Using", "location"), Choice("Location Always", "location-always"),
                Choice("Contacts", "contacts"), Choice("Calendar", "calendar"), Choice("Reminders", "reminders"),
                Choice("Motion & Fitness", "motion"),
            ]
            : [
                Choice("Notifications", "notifications"), Choice("Camera", "camera"), Choice("Microphone", "microphone"),
                Choice("Location While Using", "location"), Choice("Location Always", "location-always"),
                Choice("Photos and Videos", "photos"), Choice("Contacts", "contacts"), Choice("Calendar", "calendar"),
                Choice("Phone", "phone"),
            ]
    }
}
