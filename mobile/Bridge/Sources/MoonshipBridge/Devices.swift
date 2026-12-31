import Foundation

/// A simulator or an emulator of a computer, as the Moonship there tells of it
/// (`crates/moonship/src/devices`).
public struct Device: Sendable, Equatable, Identifiable {
    public enum System: String, Sendable, CaseIterable { case ios, android }
    public enum Form: String, Sendable { case phone, foldable, tablet, watch, other }
    public enum State: String, Sendable {
        case on, starting, stopping, off
        /// Whether there is a screen to look at, or soon will be.
        public var runs: Bool { self == .on || self == .starting }
    }

    public let id: String
    public let system: System
    public let form: Form
    public let name: String
    /// "iPhone 17", "Pixel 9".
    public let model: String
    /// "iOS 27.2", "Android 17".
    public let version: String
    public let state: State
    /// When it was last used, in seconds since 1970; 0 for never.
    public let last: Double
    /// Its screen as it stands upright, in pixels.
    public let size: CGSize
    /// Why it cannot be started, where it cannot.
    public let broken: String?
    /// The Terminals whose agents use it now.
    public let users: [TerminalID]
    /// How far a foldable is open, in degrees, as far as that is known.
    public let hinge: Int?
    /// Why it can be looked at and not touched, where that is so.
    public let deaf: String?
    /// What `adb` calls an emulator that runs.
    public let serial: String?

    public init?(_ told: ChatValue) {
        guard let id = told["id"]?.string, !id.isEmpty,
            let system = told["system"]?.string.flatMap(System.init)
        else { return nil }
        self.id = id
        self.system = system
        form = told["form"]?.string.flatMap(Form.init) ?? .other
        name = told["name"]?.string ?? ""
        model = told["model"]?.string ?? ""
        version = told["version"]?.string ?? ""
        state = told["state"]?.string.flatMap(State.init) ?? .off
        last = told["last"]?.number ?? 0
        size = CGSize(width: max(0, told["width"]?.number ?? 0), height: max(0, told["height"]?.number ?? 0))
        broken = told["broken"]?.string
        users = told["users"]?.array?.compactMap { $0.int.flatMap(TerminalID.init(exactly:)) } ?? []
        hinge = told["hinge"]?.int
        deaf = told["deaf"]?.string
        serial = told["serial"]?.string
    }
}

/// Whether a computer has devices of one system, and what is missing where it
/// has none.
public struct DeviceMeans: Sendable, Equatable {
    public let able: Bool
    public let why: String

    public init(_ told: ChatValue? = nil) {
        able = told?["able"]?.bool ?? false
        why = told?["why"]?.string ?? ""
    }
}

/// All devices of a computer, as they are at a moment.
public struct DeviceList: Sendable, Equatable {
    public let devices: [Device]
    public let ios: DeviceMeans
    public let android: DeviceMeans

    public init(_ told: ChatValue) {
        devices = told["devices"]?.array?.compactMap(Device.init) ?? []
        ios = DeviceMeans(told["ios"])
        android = DeviceMeans(told["android"])
    }

    public func means(_ system: Device.System) -> DeviceMeans { system == .ios ? ios : android }

    /// Those that run, in the order they are listed.
    public var running: [Device] { devices.filter { $0.state != .off } }

    /// Those that are off: the ones used last are those that are looked for.
    public func off(_ system: Device.System) -> [Device] {
        devices.filter { $0.system == system && $0.state == .off }
            .sorted { $0.last != $1.last ? $0.last > $1.last : $0.name.localizedStandardCompare($1.name) == .orderedAscending }
    }
}

/// The screen of a device that is watched, as its pictures come: upright.
public struct DeviceScreen: Sendable, Equatable {
    /// Of its pictures, in their pixels.
    public let size: CGSize
    /// So many quarters clockwise it is turned from how it is built.
    public let quarter: Int
    /// How round its corners are, from the top left clockwise, in those pixels.
    public let corners: [CGFloat]
    /// How large it is to its apps.
    public let points: CGSize?

    public init?(_ told: ChatValue) {
        guard let width = told["width"]?.number, let height = told["height"]?.number,
            (16...4096).contains(width), (16...4096).contains(height)
        else { return nil }
        size = CGSize(width: width, height: height)
        quarter = (told["quarter"]?.int ?? 0) & 3
        let corners = told["corners"]?.array?.compactMap { $0.number.map { CGFloat($0) } } ?? []
        self.corners = corners.count == 4 ? corners.map { max(0, $0) } : [0, 0, 0, 0]
        let points = told["points"]?.array?.compactMap(\.number) ?? []
        self.points =
            points.count == 2 && points[0] > 0 && points[1] > 0 ? CGSize(width: points[0], height: points[1]) : nil
    }
}

/// Why the screen of a device that is watched shows nothing now.
public enum DeviceWait: Sendable, Equatable {
    case off, stopping, starting, dark
    /// With what is known of it.
    case fault(String?)

    public init(_ told: ChatValue) {
        switch told["why"]?.string {
        case "off": self = .off
        case "stopping": self = .stopping
        case "starting": self = .starting
        case "dark": self = .dark
        default: self = .fault(told["told"]?.string)
        }
    }
}

/// What a computer says when it is only asked whether there is something to
/// look at: nothing begins there for it.
public struct DeviceGlance: Sendable, Equatable {
    /// It has what devices need, or some that run.
    public let able: Bool
    public let running: [String]

    public init(able: Bool, running: [String]) {
        self.able = able
        self.running = running
    }

    public init?(text: String) {
        guard let told = (try? JSONSerialization.jsonObject(with: Data(text.utf8))).map(ChatValue.init),
            let able = told["able"]?.bool
        else { return nil }
        self.init(able: able, running: told["running"]?.strings ?? [])
    }
}

/// One app that is on a device.
public struct DeviceApp: Sendable, Equatable, Identifiable {
    public let id: String
    public let name: String
    /// It came with the system.
    public let system: Bool

    public static func all(_ told: ChatValue) -> [Self] {
        (told["apps"]?.array ?? []).compactMap { one in
            guard let id = one["id"]?.string, !id.isEmpty else { return nil }
            let name = one["name"]?.string ?? ""
            return Self(id: id, name: name.isEmpty ? id : name, system: one["system"]?.bool ?? false)
        }
    }
}

/// What a new device can be: for each version of a system the kinds that run
/// it.
public struct DeviceKinds: Sendable, Equatable {
    public struct Kind: Sendable, Equatable, Identifiable {
        public let id: String
        public let name: String
        public let family: String
        /// The version that this one runs, where only a part of the one it
        /// stands under is for it.
        let system: String?
    }
    public struct Version: Sendable, Equatable, Identifiable {
        public let id: String
        public let name: String
        public let kinds: [Kind]
    }
    let ios: [Version]
    let android: [Version]

    public init(_ told: ChatValue) {
        func versions(_ system: Device.System) -> [Version] {
            (told[system.rawValue]?.array ?? []).compactMap { one in
                guard let id = one["id"]?.string, let name = one["name"]?.string else { return nil }
                let kinds = (one["kinds"]?.array ?? []).compactMap { kind -> Kind? in
                    guard let id = kind["id"]?.string, let name = kind["name"]?.string else { return nil }
                    return Kind(id: id, name: name, family: kind["family"]?.string ?? "", system: kind["system"]?.string)
                }
                return Version(id: id, name: name, kinds: kinds)
            }
        }
        ios = versions(.ios)
        android = versions(.android)
    }

    public func versions(_ system: Device.System) -> [Version] { system == .ios ? ios : android }
}

/// A device that is to be made. What is not chosen yet is chosen for the
/// person: the newest system, the first phone that runs it, and that one's
/// name where it is free.
public struct DeviceDraft: Sendable, Equatable {
    public var system: Device.System
    public var version: String?
    public var kind: String?
    /// The person's own, once one was written.
    public var name = "" { didSet { named = named || name != given } }
    private var named = false
    private var given = ""

    public init(_ system: Device.System) { self.system = system }

    public func versions(_ all: DeviceKinds?) -> [DeviceKinds.Version] { all?.versions(system) ?? [] }

    public func kinds(_ all: DeviceKinds?) -> [DeviceKinds.Kind] {
        versions(all).first { $0.id == version }?.kinds ?? []
    }

    public mutating func settle(_ all: DeviceKinds?, taken: [String]) {
        let versions = versions(all)
        if !versions.contains(where: { $0.id == version }) {
            version = (versions.first { system == .android || $0.id.contains("iOS") } ?? versions.first)?.id
        }
        let kinds = kinds(all)
        if !kinds.contains(where: { $0.id == kind }) {
            kind = (kinds.first { $0.family == "iPhone" || $0.family == "phone" } ?? kinds.first)?.id
        }
        guard !named, let plain = kinds.first(where: { $0.id == kind })?.name else { return }
        func free(_ name: String) -> Bool { !taken.contains { $0.caseInsensitiveCompare(name) == .orderedSame } }
        given = free(plain) ? plain : (2...999).lazy.map { "\(plain) \($0)" }.first(where: free) ?? plain
        name = given
    }

    /// What makes it, or nothing as long as something is missing.
    public func asked(_ all: DeviceKinds?) -> [String: ChatValue]? {
        let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty, let kind = kinds(all).first(where: { $0.id == kind }) else { return nil }
        var told: [String: ChatValue] = ["name": .string(name), "kind": .string(kind.id)]
        if let system = kind.system ?? version { told["system"] = .string(system) }
        return told
    }
}

/// A finger on a device's screen, in parts of it as it stands upright.
public struct DeviceTouch: Sendable, Equatable {
    public enum Phase: Double, Sendable { case down = 0, moved, up }
    public let finger: Int
    public let phase: Phase
    public let x: Double
    public let y: Double

    public init(_ finger: Int, _ phase: Phase, x: Double, y: Double) {
        self.finger = finger
        self.phase = phase
        self.x = x
        self.y = y
    }

    var told: ChatValue {
        func part(_ n: Double) -> ChatValue { .number((min(1, max(0, n)) * 100_000).rounded() / 100_000) }
        return .array([.number(Double(finger)), .number(phase.rawValue), part(x), part(y)])
    }
}

/// What a person writes for a device, made into what it is told.
public enum DeviceWords {
    /// A site without its first word is one all the same, and what runs on
    /// the computer itself has no certificate.
    public static func link(_ words: String) -> String? {
        let word = words.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !word.isEmpty else { return nil }
        if word.contains("://") || ["tel:", "mailto:", "sms:"].contains(where: word.hasPrefix) { return word }
        let own = ["localhost", "127.", "10.", "192.168."].contains(where: word.hasPrefix)
        return "\(own ? "http" : "https")://\(word)"
    }

    /// Two numbers of a place, as every map gives them to be copied.
    public static func place(_ words: String) -> (north: Double, east: Double)? {
        let parts = words.split { ",; ".contains($0) || $0.isWhitespace }.map { $0.last == "°" ? $0.dropLast() : $0 }
        guard parts.count == 2, let north = Double(parts[0]), let east = Double(parts[1]),
            (-90...90).contains(north), (-180...180).contains(east)
        else { return nil }
        return (north, east)
    }

    /// A notification as Apple's own service writes one.
    public static func notification(title: String, text: String) -> ChatValue? {
        let words = [title, text].map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
        guard words.contains(where: { !$0.isEmpty }) else { return nil }
        return .object([
            "aps": .object([
                "alert": .object(["title": .string(words[0]), "body": .string(words[1])]), "sound": .string("default"),
            ])
        ])
    }
}
