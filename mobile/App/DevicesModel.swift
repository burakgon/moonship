import MoonshipBridge
import MoonshipLink
import Observation
import SwiftUI

extension Computer {
    /// The first Moonship that shows its simulators and emulators to a phone.
    nonisolated static let devicesSince = "0.61.0"

    /// How its devices are reached by now. One that is being connected has a
    /// while to be there.
    func deviceWay() async throws -> DeviceWay {
        switch try await pageWay() {
        case .itself(let passage): return .itself(passage)
        case .through(let computer): return .through(computer)
        case .here: throw PageTrouble.away
        }
    }

    /// It has what simulators or emulators need, or some that run.
    var hasDevices: Bool { devices?.able == true }

    /// Asks whether there are any. Nothing begins on the computer for that.
    func lookForDevices() async {
        let connection = connectionID
        guard online, doesWork, await knowsDevices(), let text = await text(of: .devices),
            let glance = DeviceGlance(text: text), connection == connectionID, devices != glance
        else { return }
        devices = glance
    }

    /// Whether its Moonship can say so. One from before this does not know
    /// the question.
    private func knowsDevices() async -> Bool {
        #if DEBUG && targetEnvironment(simulator)
            if ProcessInfo.processInfo.arguments.contains("-MoonshipTestHost") { return true }
        #endif
        if let deviceSaid, deviceSaid.connection == connectionID { return deviceSaid.able }
        let connection = connectionID
        guard let version = await coreVersion() else { return false }
        let able = !ComputerVersion.older(version, than: Self.devicesSince)
        deviceSaid = (connection, able)
        return able
    }
}

/// The simulators and emulators of one computer, for as long as their page is
/// open: the list as the computer last gave it, the one in front, and what was
/// asked of them. The line to them is opened anew by itself where it breaks.
@MainActor @Observable
final class DevicesModel {
    enum Standing: Equatable {
        /// Asked for, and nothing has come yet.
        case asking
        case open
        /// The computer cannot be reached.
        case away
        /// Its Moonship is from before this, or that of the one `between`.
        case older(between: Bool)
        case failed(String)
    }

    /// Why something was not done, in the computer's own words.
    struct Refused: LocalizedError {
        let words: String
        var errorDescription: String? { words }
    }

    /// A picture or a film that was made, to be kept or sent.
    struct Made: Identifiable {
        let file: URL
        var id: URL { file }
    }

    let host: Computer
    let playback = DevicePlayback()
    private(set) var standing = Standing.asking
    private(set) var list: DeviceList?
    private(set) var front: Device.ID?
    /// Those that an agent asked to be looked at, and nobody has yet.
    private(set) var called = Set<Device.ID>()
    /// What a new device can be, once that is known; or why it is not.
    private(set) var kinds: Result<DeviceKinds, Refused>?
    private(set) var settings = [Device.ID: [String: ChatValue]]()
    /// How long the way to the computer and back takes, in milliseconds.
    private(set) var trip: Double?
    private(set) var film: DeviceFilm?
    var made: Made?
    /// What was just done, or why it was not.
    var said: Said?
    /// Only the picture: the bar and the buttons are put away.
    var bare = false
    /// The keyboard of this phone types on the device.
    var typing = false
    var quality = LiveQuality.adaptive { didSet { if quality != oldValue { watch() } } }

    /// How often an app was uninstalled: its list is another one then.
    private(set) var uninstalled = 0

    // What the page asks its person, and the pages over it.
    var asked: DeviceAsk?
    var grave: DeviceGrave?
    var opened: DeviceSheet?

    @ObservationIgnored private var line: DeviceLine?
    @ObservationIgnored private var asks = [Int: CheckedContinuation<ChatValue, any Error>]()
    @ObservationIgnored private var count = 0
    /// The room for its picture, in the pixels of this phone.
    @ObservationIgnored private var room = CGSize.zero
    @ObservationIgnored private var watched: (device: Device.ID, how: DeviceWatching)?
    @ObservationIgnored private var fits: Task<Void, Never>?

    /// It only shows one, no larger than a stamp.
    private let small: Bool

    init(host: Computer, small: Bool = false) {
        self.host = host
        self.small = small
    }

    /// The line to them is broken for longer than a moment.
    var cut: Bool { standing != .asking && standing != .open }

    var device: Device? { front.flatMap(device) }
    func device(_ id: Device.ID) -> Device? { list?.devices.first { $0.id == id } }

    // MARK: The line

    /// Has a line to them for as long as the page is in front.
    func run() async {
        let shortest = Duration.milliseconds(200)
        var pause = shortest
        while !Task.isCancelled {
            var fault: (any Error)?
            var stood: ContinuousClock.Instant?
            do {
                let line = try await DeviceLine.open(host.deviceWay())
                defer { line.close() }
                try Task.checkCancellation()
                (self.line, standing, stood) = (line, .open, .now)
                line.say("follow")
                if front != nil { watch(again: true) }
                try await hear(line)
            } catch { fault = error }
            lost()
            guard !Task.isCancelled else { return }
            if let stood {
                // It comes back by itself, mostly at once: after an update
                // there, or as this phone goes into another network.
                if .now - stood > .seconds(5) { pause = shortest }
            } else if let fault {
                standing = await stands(after: fault)
            }
            guard (try? await Task.sleep(for: pause)) != nil else { return }
            pause = min(pause * 2, .seconds(4))
        }
    }

    private func stands(after fault: any Error) async -> Standing {
        if fault as? PageTrouble == .away || !host.online { return .away }
        let words = (fault as? WayRefused)?.why ?? ""
        guard words.isEmpty else { return .failed(words) }
        // What said nothing did not know what it was asked for.
        if fault is WayRefused {
            guard let version = await host.coreVersion() else { return .older(between: false) }
            let own = ComputerVersion.older(version, than: Computer.devicesSince)
            if own || host.hop != nil { return .older(between: !own) }
        }
        return .failed(String(localized: "Its simulators and emulators did not answer."))
    }

    private func lost() {
        (line, watched, trip) = (nil, nil, nil)
        // What was recorded so far is not lost with it.
        finishFilm()
        playback.lost()
        let waiting = asks
        asks = [:]
        for waits in waiting.values {
            waits.resume(throwing: Refused(words: String(localized: "The connection broke before it was done.")))
        }
    }

    private func hear(_ line: DeviceLine) async throws {
        while true {
            let said = try await line.next()
            guard !said.isEmpty else { return }
            for one in said {
                switch one {
                case .picture(let watch, let frame): playback.takes(frame, of: watch)
                case .trip(let took):
                    let parts = took.components
                    trip = Double(parts.seconds) * 1000 + Double(parts.attoseconds) / 1e15
                case .told(let told): hears(told)
                }
            }
        }
    }

    private func hears(_ told: ChatValue) {
        if let number = told["answer"]?.int {
            guard let waits = asks.removeValue(forKey: number) else { return }
            if let why = told["failed"]?.string {
                waits.resume(throwing: Refused(words: ChatWords.sentences(why)))
            } else {
                waits.resume(returning: told)
            }
            return
        }
        switch told["is"]?.string {
        case "devices":
            let before = device
            let list = DeviceList(told)
            self.list = list
            host.devices = DeviceGlance(
                able: list.ios.able || list.android.able || !list.running.isEmpty, running: list.running.map(\.id))
            called.formIntersection(list.running.map(\.id))
            if front != nil, device == nil { leave() }
            // Once it runs it says how it is set.
            if !small, let device, device.state == .on, before?.state != .on { Task { await readSettings(device) } }
        case "show":
            guard let id = told["device"]?.string, id != front, let device = device(id) else { return }
            called.insert(id)
            // It never takes the place of what is being used here.
            withAnimation(.snappy) {
                said = Said(
                    String(localized: "An agent shows \(device.name)"),
                    way: Said.Way(name: Text("Show"), id: "device-called") { [weak self] in self?.show(id) })
            }
        default: playback.hears(told)
        }
    }

    // MARK: What is asked

    func ask(_ what: String, of device: Device.ID? = nil, _ told: [String: ChatValue] = [:]) async throws -> ChatValue {
        guard let line else { throw Refused(words: String(localized: "The computer is not connected.")) }
        count += 1
        let number = count
        var told = told
        told["ask"] = .number(Double(number))
        if let device { told["device"] = .string(device) }
        return try await withCheckedThrowingContinuation { waits in
            asks[number] = waits
            line.say(what, told)
        }
    }

    /// The same where only its end is told: `words`, or why it was not done.
    /// `busy` is said until then of what may take a while.
    func does(
        _ what: String, of device: Device.ID, _ told: [String: ChatValue] = [:], busy: String? = nil,
        then words: String? = nil
    ) {
        if let busy { withAnimation(.snappy) { said = Said(busy, busy: true) } }
        Task {
            do {
                _ = try await ask(what, of: device, told)
                if let words { say(words) }
            } catch { say(error.localizedDescription) }
        }
    }

    func say(_ words: String) { withAnimation(.snappy) { said = Said(words) } }

    // MARK: The one in front

    /// The one a person most likely comes for: the one looked at here before,
    /// else one that an agent uses, else the one that runs.
    func chosen() -> Device.ID? {
        guard let running = list?.running, !running.isEmpty else { return nil }
        if let before = host.deviceInFront, running.contains(where: { $0.id == before }) { return before }
        return (running.first { !$0.users.isEmpty } ?? running.max { $0.last < $1.last })?.id
    }

    /// The one that `words` name, as an agent names it in a command.
    func named(_ words: String) -> Device.ID? {
        guard let all = list?.devices, !words.isEmpty else { return nil }
        let exact = all.first { $0.id == words || $0.id == "avd:" + words || $0.serial == words }
        let alike = all.filter { $0.name.localizedCaseInsensitiveCompare(words) == .orderedSame }
        return (exact ?? alike.first { $0.state.runs } ?? alike.first)?.id
    }

    /// Brings it to the front, and starts it where it is off.
    func show(_ id: Device.ID) {
        guard let device = device(id) else { return }
        called.remove(id)
        if front != id {
            finishFilm()
            (typing, front) = (false, id)
            host.deviceInFront = id
        }
        if device.state == .off, device.broken == nil { does("start", of: id) }
        watch()
        if device.state == .on { Task { await readSettings(device) } }
    }

    /// Brings the one that an agent works with into sight, as its command names it, and else by the Terminal it runs
    /// in. Nothing is started for that, and nothing is there while it is off.
    func follow(_ words: String?, of terminal: TerminalID) {
        guard let list else { return }
        let id = words.flatMap(named) ?? list.running.first { $0.users.contains(terminal) }?.id ?? chosen()
        guard let id, device(id)?.state.runs == true else { return leave() }
        guard front != id else { return }
        front = id
        watch()
    }

    /// Nothing is watched while the list alone is in sight.
    func leave() {
        finishFilm()
        playback.stop(line)
        (front, watched, typing, bare) = (nil, nil, false, false)
    }

    /// How much room its picture has here.
    func fills(_ pixels: CGSize) {
        guard pixels.width > 0, pixels.height > 0, pixels != room else { return }
        let first = room == .zero
        room = pixels
        fits?.cancel()
        fits = Task {
            // Not for each step of a turn or of a fold.
            if !first { guard (try? await Task.sleep(for: .milliseconds(400))) != nil else { return } }
            watch()
        }
    }

    /// How many of those pixels its longer side fills, whichever way it is
    /// turned: a turn asks for no other picture.
    private func needed(_ device: Device) -> CGFloat {
        let size = (playback.device == device.id ? playback.screen?.size : nil) ?? device.size
        guard size.width > 0, size.height > 0 else { return max(room.width, room.height) }
        let long = max(size.width, size.height)
        let short = min(size.width, size.height)
        return [(short, long), (long, short)].map { long * min(room.width / $0, room.height / $1) }.max() ?? long
    }

    private func watch(again: Bool = false) {
        guard let line, let device, small || room != .zero else { return }
        // The person asked for less where the phone's settings say so.
        let quality = quality == .adaptive && host.constrainedPath ? .lowData : quality
        let how = small ? DeviceWatching(smallOver: host.constrainedPath) : DeviceWatching(quality, needed: needed(device))
        guard again || watched?.device != device.id || watched?.how != how else { return }
        watched = (device.id, how)
        playback.watch(device.id, how, on: line)
    }

    /// A device whose screen did not come is asked for it once more.
    func again() { watch(again: true) }

    // MARK: A hand

    func touch(_ fingers: [DeviceTouch], at time: TimeInterval) {
        if let front { line?.touch(front, fingers, when: time * 1000) }
    }

    /// `place`: where; `by`: how far, all in parts of its screen.
    func scroll(at place: CGPoint, by: CGVector, ends: Bool) {
        tell(
            "scroll",
            [
                "x": .number(place.x), "y": .number(place.y), "dx": .number(by.dx), "dy": .number(by.dy),
                "end": .bool(ends),
            ])
    }

    /// One key, by its number in USB HID.
    func key(_ usage: Int, down: Bool) { tell("key", ["usage": .number(Double(usage)), "down": .bool(down)]) }

    func strike(_ usage: Int, with held: [Int] = []) {
        for one in held { key(one, down: true) }
        key(usage, down: true)
        key(usage, down: false)
        for one in held.reversed() { key(one, down: false) }
    }

    func type(_ text: String) { tell("text", ["text": .string(text)]) }
    func press(_ button: String) { tell("press", ["button": .string(button)]) }
    func fold(_ to: String) { tell("fold", ["to": .string(to)]) }

    /// Not everything turns with its device: a button that seems to do nothing
    /// is explained.
    func turn(_ to: String) {
        guard let front else { return }
        Task {
            do {
                guard try await ask("turn", of: front, ["to": .string(to)])["stays"]?.bool == true else { return }
                say(String(localized: "What is open on the device does not turn with it"))
            } catch { say(error.localizedDescription) }
        }
    }

    private func tell(_ what: String, _ told: [String: ChatValue]) {
        guard let front else { return }
        line?.say(what, told.merging(["device": .string(front)]) { one, _ in one })
    }

    /// The key that Copy and Paste are pressed with on the device in front.
    var command: Int { device?.system == .ios ? 0xE3 : 0xE0 }

    /// Puts a text into the device's own clipboard, and pastes it where it
    /// types.
    func paste(_ text: String) {
        guard let device, !text.isEmpty else { return }
        Task {
            do {
                _ = try await ask("paste", of: device.id, ["text": .string(text)])
                strike(25, with: [command])
            } catch { say(error.localizedDescription) }
        }
    }

    /// What was just copied there is on this phone's clipboard then.
    func takeCopied() {
        guard let device else { return }
        Task {
            try? await Task.sleep(for: .milliseconds(250))
            guard let text = try? await ask("copied", of: device.id)["text"]?.string, !text.isEmpty else { return }
            UIPasteboard.general.string = text
            say(String(localized: "Copied"))
        }
    }

    // MARK: Its settings

    private func readSettings(_ device: Device) async {
        guard device.form != .watch, let told = try? await ask("settings", of: device.id).object else { return }
        settings[device.id, default: [:]].merge(told.filter { !["answer", "ask", "is"].contains($0.key) }) { _, new in new }
    }

    func setting(_ what: String) -> ChatValue? { front.flatMap { settings[$0]?[what] } }
    func isOn(_ what: String) -> Bool { setting(what)?.bool ?? false }

    /// It is ticked at once, and as the device says a moment later.
    func set(_ what: String, _ value: ChatValue) {
        guard let device else { return }
        settings[device.id, default: [:]][what] = value
        let told: ChatValue =
            switch (what, value) {
            case ("clock", .bool(let on)): .string(on ? "demo" : "real")
            case (_, .bool(let on)): .string(on ? "on" : "off")
            default: value
            }
        Task {
            do {
                _ =
                    what == "keyboard"
                    ? try await ask("keyboard", of: device.id, ["on": value])
                    : try await ask("set", of: device.id, ["what": .string(what), "value": told])
            } catch { say(error.localizedDescription) }
            await readSettings(device)
        }
    }

    // MARK: New ones

    func readKinds() async {
        if case .success = kinds { return }
        kinds = nil
        do { kinds = .success(DeviceKinds(try await ask("kinds"))) } catch {
            kinds = .failure(error as? Refused ?? Refused(words: error.localizedDescription))
        }
    }

    /// Makes one, starts it and brings it to the front.
    func make(_ told: [String: ChatValue]) async throws {
        guard let id = try await ask("create", told)["id"]?.string else {
            throw Refused(words: String(localized: "It was made, and its name did not come back."))
        }
        // The list has it a moment later.
        for _ in 0..<50 where device(id) == nil { try? await Task.sleep(for: .milliseconds(100)) }
        show(id)
    }

    func uninstall(_ app: String, from device: Device.ID) {
        Task {
            do {
                _ = try await ask("uninstall", of: device, ["app": .string(app)])
                uninstalled += 1
            } catch { say(error.localizedDescription) }
        }
    }

    // MARK: Pictures

    /// A picture of its screen, in its own pixels.
    private func picture(_ device: Device) async throws -> Data {
        let told = try await ask("picture", of: device.id, ["type": .string("png"), "bytes": .bool(true)])
        guard let data = told["bytes"]?.string.flatMap({ Data(base64Encoded: $0) }) else {
            throw Refused(words: String(localized: "The picture came broken."))
        }
        return data
    }

    func sharePicture() {
        guard let device else { return }
        Task {
            do {
                let data = try await picture(device)
                let folder = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
                try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
                let file = folder.appending(path: Self.name(device) + ".png")
                try data.write(to: file)
                made = Made(file: file)
            } catch { say(error.localizedDescription) }
        }
    }

    func copyPicture() {
        guard let device else { return }
        Task {
            do {
                UIPasteboard.general.setData(try await picture(device), forPasteboardType: "public.png")
                say(String(localized: "Copied"))
            } catch { say(error.localizedDescription) }
        }
    }

    func startFilm() {
        guard let device, film == nil else { return }
        let film = DeviceFilm(Self.name(device))
        (self.film, playback.film) = (film, film)
        // A screen that stands still sends nothing: it says once more how it is.
        watch(again: true)
    }

    /// It is written to its end, and offered then.
    func finishFilm() {
        guard let film else { return }
        (self.film, playback.film) = (nil, nil)
        let awake = Awake()
        Task {
            defer { awake.end() }
            do { made = Made(file: try await film.end()) } catch { say(error.localizedDescription) }
        }
    }

    /// Its name and when, as the system names its own pictures of the screen.
    static func name(_ device: Device, at time: Date = .now) -> String {
        let plain = device.name.components(separatedBy: CharacterSet(charactersIn: "/:\\").union(.controlCharacters))
        let when = Calendar.current.dateComponents([.year, .month, .day, .hour, .minute, .second], from: time)
        return plain.joined(separator: " ")
            + String(
                format: " %d-%02d-%02d %02d.%02d.%02d", when.year ?? 0, when.month ?? 0, when.day ?? 0,
                when.hour ?? 0, when.minute ?? 0, when.second ?? 0)
    }
}
