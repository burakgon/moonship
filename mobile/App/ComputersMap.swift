import MoonshipBridge
import SwiftUI

/// How a device of the map stands to this phone.
enum MapStand: Equatable {
    case connected
    /// It is being connected, or put on this phone.
    case coming
    /// It is on this phone, and not connected now.
    case away
    /// Another computer has it, and this phone has not.
    case offered

    var dashed: Bool { self == .coming || self == .offered }

    /// The quiet line of a device that stands so.
    var words: String {
        switch self {
        case .connected: String(localized: "Connected")
        case .coming: String(localized: "Connecting")
        case .away: String(localized: "Not connected")
        case .offered: String(localized: "Add")
        }
    }

    var ink: Color {
        switch self {
        case .connected: Ink.done
        case .coming: Ink.waiting
        case .away: Ink.tertiary
        case .offered: Ink.tertiary.opacity(0.6)
        }
    }
}

/// A device as the map shows it.
struct MapDevice: Identifiable, Equatable {
    enum What: Equatable {
        case phone
        /// One that is on this phone.
        case computer(UUID)
        /// One that another computer has for it: which, and what it calls it.
        case offered(UUID, String)
    }

    let what: What
    /// All that it is told from the others by: its Moonship, and its number on
    /// this phone. One that is put on this phone has a second one from then on.
    let keys: [String]
    let name: String
    let symbol: String
    let stand: MapStand
    /// The quiet line with its name.
    let words: String
    /// What the tests find it by.
    let tag: String
    /// It is told from the others by this while the map is looked at.
    var id: String
    /// There is something that a press on it does.
    var acts = true

    init(
        _ what: What, keys: [String], name: String, symbol: String, stand: MapStand, words: String, tag: String,
        acts: Bool = true
    ) {
        (self.what, self.keys, self.name, self.symbol) = (what, keys, name, symbol)
        (self.stand, self.words, self.tag, self.acts) = (stand, words, tag, acts)
        id = keys.first ?? ""
    }
}

/// Where the devices stand while the map is looked at: nobody changes place,
/// whatever becomes of one meanwhile, and one that is new stands at the end.
struct MapPlaces: Equatable {
    private struct Place: Equatable {
        let id: String
        var keys: Set<String>
    }

    private var places = [Place]()

    /// These in their places, each with the name that it had there from the first.
    func order(_ devices: [MapDevice]) -> [MapDevice] {
        var left = devices
        var all = [MapDevice]()
        for place in places {
            guard let at = left.firstIndex(where: { !place.keys.isDisjoint(with: $0.keys) }) else { continue }
            var device = left.remove(at: at)
            device.id = place.id
            all.append(device)
        }
        return all + left
    }

    mutating func keep(_ devices: [MapDevice]) {
        for device in order(devices) {
            if let at = places.firstIndex(where: { $0.id == device.id }) {
                places[at].keys.formUnion(device.keys)
            } else {
                places.append(Place(id: device.id, keys: Set(device.keys)))
            }
        }
    }
}

extension Fleet {
    /// The computers of the map: those on this phone, as the list has them,
    /// and then those that they have for it.
    var mapped: [MapDevice] {
        var met = Set<Data>()
        let own = computers.map { host in
            let stand: MapStand = host.online ? .connected : host.coming ? .coming : .away
            // One that is saved twice stands here twice, as it does in the list.
            let installation = host.profile.installation.flatMap { met.insert($0).inserted ? $0.hex : nil }
            return MapDevice(
                .computer(host.id), keys: [installation, host.id.uuidString].compactMap { $0 },
                name: host.profile.name, symbol: host.profile.device.symbol, stand: stand, words: stand.words,
                tag: "map-" + host.profile.name)
        }
        let more = offers.flatMap { offer in
            offer.rows.compactMap { row -> MapDevice? in
                guard let installation = row.installation else { return nil }
                let comes = offer.host.neighbours.comes(row.name)
                let stand: MapStand = comes ? .coming : .offered
                return MapDevice(
                    .offered(offer.host.id, row.name), keys: [installation.hex], name: row.title,
                    symbol: row.kind.symbol, stand: stand,
                    words: comes || offer.ready ? stand.words : MapStand.away.words, tag: "map-add-" + row.name,
                    acts: offer.ready && !comes)
            }
        }
        return own + more
    }
}

extension Data {
    /// As two hexadecimal digits for each byte.
    fileprivate var hex: String { map { String(format: "%02x", $0) }.joined() }
}

/// The card with the map. At its foot everything that the computers have for
/// this phone is put on it with one press.
struct MapCard: View {
    @Environment(Fleet.self) private var fleet
    @Environment(\.morePages) private var pages
    @State private var places = MapPlaces()

    var body: some View {
        let devices = fleet.mapped
        let offers = fleet.offers.filter(\.ready)
        let rows = offers.flatMap(\.rows)
        VStack(spacing: 0) {
            ComputersMap(phone: phone, computers: places.order(devices), press: press)
            if let first = rows.first {
                MainAction(
                    rows.count == 1 ? "Add \(first.title)" : "Add All \(rows.count)",
                    busy: offers.contains(where: \.comes)
                ) {
                    for offer in offers { fleet.use(offer) }
                }
                .environment(\.footMargin, Measure.edge).environment(\.footDrop, Measure.edge)
                .accessibilityIdentifier("map-add-all")
            }
        }
        .onChange(of: devices, initial: true) { places.keep(devices) }
        .asksDeviceName(of: .phone)
    }

    private var phone: MapDevice {
        let own = ThisPhone.shared
        return MapDevice(
            .phone, keys: ["phone"], name: own.name, symbol: own.symbol, stand: .connected,
            words: own.kind == .tablet ? String(localized: "This iPad") : String(localized: "This iPhone"),
            tag: "map-phone")
    }

    private func press(_ device: MapDevice) {
        switch device.what {
        case .phone: fleet.askName(of: .phone)
        case .computer(let id): pages?.open(.computer(id))
        case .offered(let host, let name):
            guard let offer = fleet.offers.first(where: { $0.host.id == host }), offer.ready,
                let row = offer.rows.first(where: { $0.name == name })
            else { return }
            fleet.use(offer, only: row)
        }
    }
}

/// This phone at the foot, its computers over it, and a line to each. Green is
/// connected, amber and dashed is on its way, grey is not connected now; what
/// is pale and dashed is not on this phone, and a press puts it there.
///
/// A line that changes grows out of this phone, and one that goes fades.
/// Nothing moves as the map comes in sight, nor for whoever wants no movement.
/// VoiceOver reads the computers in the list under the map; here it finds only
/// what can be pressed for something else.
struct ComputersMap: View {
    let phone: MapDevice
    let computers: [MapDevice]
    let press: (MapDevice) -> Void
    @Environment(\.dynamicTypeSize) private var type
    @Environment(\.accessibilityReduceMotion) private var still
    /// It is in sight: what comes now moves in.
    @State private var seen = false

    fileprivate static let comes = Animation.easeInOut(duration: 0.24)
    private static let goes = AnyTransition.opacity.animation(.easeOut(duration: 0.16))
    /// Wider than this the lines would be long, and say no more.
    private static let widest: CGFloat = 480
    /// Two words of a line and two lines stand beside each other: larger than
    /// this they would not. The list says the same in any size.
    private static let largest = DynamicTypeSize.accessibility1

    var body: some View {
        let words = MapWords(type: min(type, Self.largest))
        let across = MapPlan.across(large: type.isAccessibilitySize)
        GeometryReader { room in
            let width = min(room.size.width, Self.widest)
            let plan = MapPlan(
                width: width, names: computers.map(words.width), own: words.width(phone), words: words.height,
                across: across)
            ZStack(alignment: .topLeading) {
                ForEach(Array(computers.enumerated()), id: \.element.id) { index, device in
                    MapLine(points: plan.lines[index], stand: device.stand, comes: seen, still: still)
                        .transition(.asymmetric(insertion: .identity, removal: Self.goes))
                    face(device, at: plan.computers[index], side: MapPlan.side(computers.count))
                        .transition(.asymmetric(insertion: .opacity, removal: Self.goes))
                }
                face(phone, at: plan.phone, side: MapPlan.side(computers.count))
            }
            .frame(width: width, height: plan.size.height, alignment: .topLeading)
            .frame(maxWidth: .infinity)
        }
        .frame(height: MapPlan.height(computers.count, words: words.height, across: across))
        .dynamicTypeSize(...Self.largest)
        .animation(still ? nil : Self.comes, value: computers)
        .onAppear { seen = true }
        .accessibilityElement(children: .contain).accessibilityIdentifier("computers-map")
    }

    private func face(_ device: MapDevice, at place: MapPlan.Place, side: CGFloat) -> some View {
        let own = device.what == .phone
        let whole = place.tile.union(place.words).insetBy(dx: -4, dy: 0)
        return Button {
            press(device)
        } label: {
            MapFace(device: device, side: side, own: own, words: place.words.size)
                .frame(width: whole.width, height: whole.height).contentShape(.rect)
        }
        .buttonStyle(.plain).allowsHitTesting(device.acts)
        .position(x: whole.midX, y: whole.midY)
        // The computers that are on this phone are read in the list.
        .accessibilityHidden(!own && !(device.stand == .offered && device.acts))
        .accessibilityLabel(own ? Text(verbatim: device.name) : Text("Add \(device.name)"))
        .accessibilityValue(own ? Text(verbatim: device.words) : Text(verbatim: ""))
        .accessibilityIdentifier(device.tag)
        .accessibilityShowsLargeContentViewer { Label(device.name, systemImage: device.symbol) }
    }
}

/// How much room the two lines of a device take.
private struct MapWords {
    private let name, quiet: UIFont

    init(type: DynamicTypeSize) {
        let traits = UITraitCollection(preferredContentSizeCategory: UIContentSizeCategory(type))
        let base = UIFont.preferredFont(forTextStyle: .footnote, compatibleWith: traits)
        name = .systemFont(ofSize: base.pointSize, weight: .semibold)
        quiet = .preferredFont(forTextStyle: .caption1, compatibleWith: traits)
    }

    var height: CGFloat { name.lineHeight.rounded(.up) + quiet.lineHeight.rounded(.up) }

    func width(_ device: MapDevice) -> CGFloat {
        func wide(_ words: String, _ font: UIFont) -> CGFloat {
            (words as NSString).size(withAttributes: [.font: font]).width.rounded(.up)
        }
        return max(wide(device.name, name), wide(device.words, quiet)) + 4
    }
}

/// A device: its words over its tile, and under it where it is this phone.
private struct MapFace: View {
    let device: MapDevice
    let side: CGFloat
    let own: Bool
    let words: CGSize
    @Environment(\.colorScheme) private var scheme

    private var pale: Bool { device.stand == .offered }

    var body: some View {
        VStack(spacing: 0) {
            if own { tile }
            if own { Spacer(minLength: 0) }
            VStack(spacing: 0) {
                Text(verbatim: device.name).font(.footnote.weight(.semibold)).truncationMode(.middle)
                    .foregroundStyle(pale ? AnyShapeStyle(Ink.secondary) : AnyShapeStyle(.primary))
                Text(verbatim: device.words).font(pale && device.acts ? .caption.weight(.semibold) : .caption)
                    .foregroundStyle(pale && device.acts ? Brand.blue : Ink.secondary)
            }
            .lineLimit(1).frame(width: words.width, height: words.height)
            if !own { Spacer(minLength: 0) }
            if !own { tile }
        }
    }

    private var tile: some View {
        let form = RoundedRectangle(cornerRadius: side * 0.28, style: .continuous)
        return Image(systemName: device.symbol).font(.system(size: side * 0.4)).foregroundStyle(sign)
            .frame(width: side, height: side)
            .background {
                if own {
                    form.fill(Brand.blue.opacity(scheme == .dark ? 0.26 : 0.13))
                } else if pale {
                    form.strokeBorder(
                        MapStand.offered.ink, style: StrokeStyle(lineWidth: 1.5, lineCap: .round, dash: [4, 5]))
                } else {
                    form.fill(Plane.raised.laid)
                }
            }
            .overlay(alignment: .topTrailing) { corner }
    }

    private var sign: Color {
        if own { return Brand.blue }
        return switch device.stand {
        case .connected, .coming: .primary
        case .away: Ink.secondary
        case .offered: Ink.tertiary
        }
    }

    /// How it stands, at the corner of its tile. The ring of the card's own
    /// ground keeps it apart from that.
    @ViewBuilder private var corner: some View {
        if pale {
            if device.acts {
                Image(systemName: "plus").font(.system(size: 10, weight: .bold)).foregroundStyle(.white)
                    .frame(width: 18, height: 18).background(Brand.blue, in: .circle)
                    .padding(2).background(ground, in: .circle).offset(x: 5, y: -5)
            }
        } else if !own {
            Circle().fill(device.stand.ink).frame(width: 10, height: 10)
                .padding(2.5).background(ground, in: .circle).offset(x: 4, y: -4)
        }
    }

    private var ground: Color { Color(uiColor: .secondarySystemGroupedBackground) }
}

/// The line between a computer and this phone. As it changes, the next look
/// grows over the one before it, out of this phone.
private struct MapLine: View {
    let points: [CGPoint]
    let stand: MapStand
    let still: Bool
    @State private var looks: [MapStand]
    /// How many of these have come whole.
    @State private var grown: CGFloat

    /// `comes`: its computer was put on the map while that is looked at.
    init(points: [CGPoint], stand: MapStand, comes: Bool, still: Bool) {
        self.points = points
        self.stand = stand
        self.still = still
        _looks = State(initialValue: [stand])
        _grown = State(initialValue: comes && !still ? 0 : 1)
    }

    var body: some View {
        Drawn(points: points, looks: looks, grown: grown)
            .allowsHitTesting(false).accessibilityHidden(true)
            .onAppear { if grown < 1 { withAnimation(ComputersMap.comes) { grown = 1 } } }
            .onChange(of: stand) { _, next in
                looks.append(next)
                withAnimation(still ? nil : ComputersMap.comes) { grown = CGFloat(looks.count) }
            }
    }

    private struct Drawn: View, Animatable {
        let points: [CGPoint]
        let looks: [MapStand]
        var grown: CGFloat
        nonisolated var animatableData: CGFloat {
            get { grown }
            set { grown = newValue }
        }

        var body: some View {
            let share = min(1, max(0, grown - CGFloat(looks.count - 1)))
            ZStack {
                if share < 1, looks.count > 1 { line(looks[looks.count - 2]).opacity(1 - share) }
                if let look = looks.last {
                    // The whole line under what is there of it: so its dashes
                    // stay where they are.
                    line(look).mask {
                        Curve(points).trim(from: 1 - share, to: 1)
                            .stroke(style: StrokeStyle(lineWidth: 8, lineCap: .round, lineJoin: .round))
                    }
                }
            }
        }

        private func line(_ look: MapStand) -> some View {
            Curve(points).stroke(
                look.ink,
                style: StrokeStyle(lineWidth: 2, lineCap: .round, lineJoin: .round, dash: look.dashed ? [4, 6] : []))
        }
    }

    /// The points of a line, which go to where they are next.
    private struct Curve: Shape {
        var animatableData: Points

        init(_ points: [CGPoint]) { animatableData = Points(points.flatMap { [$0.x, $0.y] }) }

        func path(in rect: CGRect) -> Path {
            Path { path in
                let all = animatableData.all
                path.addLines(
                    stride(from: 0, to: all.count - 1, by: 2).map { CGPoint(x: all[$0], y: all[$0 + 1]) })
            }
        }
    }

    /// Numbers that change together. None at all is each of them nothing.
    private struct Points: VectorArithmetic {
        var all: [CGFloat]

        init(_ all: [CGFloat]) { self.all = all }

        static var zero: Self { Self([]) }
        static func + (a: Self, b: Self) -> Self { a.with(b, +) }
        static func - (a: Self, b: Self) -> Self { a.with(b, -) }
        mutating func scale(by factor: Double) { all = all.map { $0 * CGFloat(factor) } }
        var magnitudeSquared: Double { all.reduce(0) { $0 + Double($1 * $1) } }

        private func with(_ other: Self, _ sum: (CGFloat, CGFloat) -> CGFloat) -> Self {
            let count = max(all.count, other.all.count)
            return Self(
                (0..<count).map { index in
                    sum(index < all.count ? all[index] : 0, index < other.all.count ? other.all[index] : 0)
                })
        }
    }
}
