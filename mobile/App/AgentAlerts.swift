import MoonshipBridge
import SwiftUI
import UserNotifications

/// What a computer says of the phones it sends alerts to: its answer to each
/// request that begins with `alerts`. Its times are of its own clock.
struct AlertsState: Decodable, Equatable, Sendable {
    struct Quiet: Decodable, Equatable, Sendable { let from, to: String }

    /// A phone, as it is known there.
    struct Phone: Equatable, Sendable {
        var id = ""
        var kinds = Set<AlertKind>()
        /// Since when nothing goes out.
        var since: Double?
        /// How the last test went; nil: none came to an end yet.
        var test: String?
        /// Why it hears nothing more.
        var ended: String?
    }

    let now: Double
    /// It has what it sends with.
    let sends: Bool
    let quiet: Quiet?
    let phones: [Phone]

    private enum Key: String, CodingKey { case now, sends, quiet, phones }

    init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: Key.self)
        now = try c.decode(Double.self, forKey: .now)
        sends = (try? c.decode(String.self, forKey: .sends)) != "curl"
        quiet = try? c.decode(Quiet.self, forKey: .quiet)
        phones = (try? c.decode([Phone].self, forKey: .phones)) ?? []
    }
}

extension AlertsState.Phone: Decodable {
    private enum Key: String, CodingKey { case phone, kinds, since, test, ended }
    private struct Test: Decodable { let answer: String }

    init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: Key.self)
        id = (try? c.decode(String.self, forKey: .phone)) ?? ""
        kinds = AlertKind.reading((try? c.decode(String.self, forKey: .kinds)) ?? "")
        since = try? c.decode(Double.self, forKey: .since)
        test = (try? c.decode(Test.self, forKey: .test))?.answer
        ended = try? c.decode(String.self, forKey: .ended)
    }
}

extension AlertKind {
    static func reading(_ words: String) -> Set<AlertKind> {
        Set(words.split(separator: ",").compactMap { AlertKind(rawValue: String($0)) })
    }

    static func words(_ kinds: Set<AlertKind>) -> String {
        allCases.filter(kinds.contains).map(\.rawValue).joined(separator: ",")
    }
}

/// The news of the agents on this phone while Moonship is closed. Each
/// computer sends its own, locked with a key this phone made for it, to an
/// address the service between them gave. This keeps the keys and the
/// address, and tells them to each computer as it is reached. There is one
/// for the app, however many windows it has.
@MainActor @Observable
final class AgentAlerts {
    static let shared = AgentAlerts()

    /// What it takes of the system and of the service.
    struct Ways {
        var relay = AlertRelay.own
        var token: @MainActor () async throws -> String = { try await PushToken.shared.ask() }
        var forget: @MainActor () -> Void = { UIApplication.shared.unregisterForRemoteNotifications() }
        /// Whether the phone lets Moonship show any; nil: it was not asked yet.
        var allowed: @MainActor () async -> Bool? = {
            switch await UNUserNotificationCenter.current().notificationSettings().authorizationStatus {
            case .notDetermined: nil
            case .denied: false
            default: true
            }
        }
        var ask: @MainActor () async -> Bool = {
            (try? await UNUserNotificationCenter.current().requestAuthorization(options: [.sound, .alert, .badge]))
                == true
        }
        /// Where the keys lie that the extension reads, and by which name the
        /// app keeps its own part.
        var keychain = AlertKeychain()
        var name = "alerts"
    }

    /// How they stand at one computer.
    enum There: Equatable {
        case on(quiet: AlertsState.Quiet?, since: Date?)
        /// It has nothing to send with.
        case curl
        case older
        /// Until the person turns them on again: stopped in its window, or
        /// refused, in its words.
        case off(String?)
        /// It did not take them now. The next opening tries again.
        case failed(String)
    }

    enum Test: Equatable {
        case sending
        case offline
        /// As the service answered, or `none`.
        case answered(String)
    }

    /// How they stand on this phone.
    enum Stand: Equatable {
        case off
        /// Moonship's own alone, from before it could send any while closed.
        case whileOpen
        case turningOn
        /// The phone does not let them through.
        case refused
        case silent(Date)
        case on
    }

    /// What the app keeps beside the keys.
    private struct Book: Codable, Equatable {
        /// What a computer was told last: said again only where it changed.
        struct Told: Codable, Equatable {
            var address: AlertRelay.Address
            var kinds: Set<AlertKind>
            var name: String
            var mark: Data?
        }
        struct Refusal: Codable, Equatable {
            var words: String
            var mark: Data?
        }
        var address: AlertRelay.Address?
        /// One that is not here was not told since the person turned them on.
        var told = [UUID: Told]()
        /// Those still to be told that this phone wants none, by its name there.
        var leaving = [UUID: String]()
        var refused = [UUID: Refusal]()
        /// Those the person turned them on for, until it knows: what was stopped there begins anew by their word
        /// alone, and never as this phone renews by itself.
        var wished: Set<UUID>? = []
    }

    private let ways: Ways
    private let preferences: Preferences
    private(set) var there = [UUID: There]()
    private(set) var tests = [UUID: Test]()
    /// Whether the phone lets them through, as last read.
    private(set) var allowed: Bool?
    private var turningOn = false
    /// Since when the service gave this phone no address.
    private var silent: Date?

    private var keys = AlertKeys()
    private var book = Book()
    @ObservationIgnored private var loaded = false
    @ObservationIgnored private let windows = NSHashTable<Fleet>.weakObjects()
    /// The computers each window reached as it was last looked at; none for
    /// one that is not in front.
    @ObservationIgnored private var reached = [ObjectIdentifier: Set<UUID>]()
    @ObservationIgnored private var telling = [UUID: Task<Void, Never>]()
    @ObservationIgnored private var again = Set<UUID>()
    @ObservationIgnored private var renewing: Task<Void, Never>?
    @ObservationIgnored private var retry: Task<Void, any Error>?
    @ObservationIgnored private var tries = 0

    init(ways: Ways = Ways(), preferences: Preferences = .shared) {
        self.ways = ways
        self.preferences = preferences
    }

    /// This build can: else the settings are as they were, and no key is made.
    var offered: Bool { ways.relay != nil }
    var on: Bool { offered && preferences.agentAlerts }
    var kinds: Set<AlertKind> { preferences.alertKinds }

    var stand: Stand {
        guard on else { return preferences.alerts ? .whileOpen : .off }
        if allowed == false { return .refused }
        if turningOn { return .turningOn }
        if let since = silentSince { return .silent(since) }
        return .on
    }

    /// Nothing goes out: this phone has no answer from the service, or none
    /// of its computers has one.
    private var silentSince: Date? {
        if let silent { return silent }
        let sending = there.values.compactMap { if case .on(_, let since) = $0 { since } else { nil } }
        let on = there.values.count { if case .on = $0 { true } else { false } }
        return on > 0 && sending.count == on ? sending.min() : nil
    }

    /// This computer tells the phone by itself: the app says nothing of it.
    func sends(_ computer: UUID) -> Bool {
        guard on, allowed != false, book.told[computer] != nil else { return false }
        return switch there[computer] {
        case .on, nil: true
        case .curl, .older, .off, .failed: false
        }
    }

    /// It has what this phone wants now, whether or not it is reached.
    func knows(_ computer: UUID) -> Bool {
        guard let told = book.told[computer] else { return false }
        return told.kinds == kinds && told.address.token == book.address?.token
            && Double(told.address.until) > Date.now.timeIntervalSince1970
    }

    // MARK: The person's word

    /// Turned on or off, for every computer.
    func turn(_ on: Bool) {
        guard offered, on != preferences.agentAlerts || on && allowed == false else { return }
        load()
        guard loaded else { return }
        (preferences.agentAlerts, preferences.alerts) = (on, on)
        tests = [:]
        guard on else { return end() }
        turningOn = true
        book.wished = Set(windows.allObjects.flatMap(\.computers).filter { $0.profile.mode == .moonship }.map(\.id))
        save()
        Task {
            var may = await ways.allowed()
            if may == nil {
                may = await ways.ask()
                // Their own answer to the system: no.
                if may == false { (preferences.agentAlerts, preferences.alerts) = (false, false) }
            }
            allowed = may
            await renew()?.value
            for computer in reachedNow { await tell(computer)?.value }
            turningOn = false
        }
    }

    private func end() {
        turningOn = false
        silent = nil
        retry?.cancel()
        for computer in keys.computers { book.leaving[computer.id] = computer.phone }
        (book.address, book.told, book.refused, book.wished, there) = (nil, [:], [:], [], [:])
        keys.computers = []
        save()
        ways.forget()
        for computer in reachedNow { tell(computer) }
    }

    func choose(_ kind: AlertKind, _ on: Bool) {
        if on { preferences.alertKinds.insert(kind) } else { preferences.alertKinds.remove(kind) }
        for computer in reachedNow { tell(computer) }
    }

    /// Turned on again for one computer, which had stopped or refused them.
    func turnOn(at computer: UUID) {
        (book.told[computer], book.refused[computer], there[computer]) = (nil, nil, nil)
        book.wished = (book.wished ?? []).union([computer])
        save()
        tell(computer)
    }

    /// Sends one from every computer that has them.
    func test(of computers: [UUID]) {
        for id in computers where tests[id] != .sending {
            guard let phone = keys.computers.first(where: { $0.id == id })?.phone, book.told[id] != nil else { continue }
            guard let host = host(id) else {
                tests[id] = .offline
                continue
            }
            tests[id] = .sending
            Task {
                do {
                    let state = try await ask(host, "test", phone)
                    let mine = state.phones.first { $0.id == phone }
                    tests[id] = .answered(mine?.ended ?? mine?.test ?? "none")
                    take(state, of: host)
                    if mine?.ended != nil { tell(id) }
                } catch {
                    tests[id] = host.canInteract ? .answered("none") : .offline
                }
            }
        }
    }

    /// It is asked now whether the person wants to be told while Moonship is closed.
    var asking = false

    /// Work began there: once ever, and only of a computer that can, it is asked.
    func asks(after host: Computer) async {
        guard offered, !on, !preferences.askedOfAlerts, await ways.allowed() != false,
            (try? await ask(host)) != nil, !on, !preferences.askedOfAlerts
        else { return }
        (asking, preferences.askedOfAlerts) = (true, true)
    }

    // MARK: Windows and computers

    /// What a window has in front of the person now: `open` while it is in
    /// front and unlocked. Each computer is told as it is reached.
    func see(_ fleet: Fleet, open: Bool) {
        guard offered, fleet.started else { return }
        let window = ObjectIdentifier(fleet)
        windows.add(fleet)
        guard open, !fleet.finished else {
            reached[window] = nil
            if reached.isEmpty { retry?.cancel() }
            return
        }
        load()
        guard loaded else { return }
        let computers = fleet.computers.filter { $0.profile.mode == .moonship }
        var keys = keys
        keys.locked = preferences.lock
        keys.several = computers.count > 1
        keys.computers.removeAll { one in !computers.contains { $0.id == one.id } }
        for i in keys.computers.indices {
            if let host = computers.first(where: { $0.id == keys.computers[i].id }) {
                keys.computers[i].name = fleet.computerName(host)
            }
        }
        if keys != self.keys {
            self.keys = keys
            save()
        }
        let now = Set(computers.filter(\.canInteract).map(\.id))
        let before = reached.updateValue(now, forKey: window)
        // Opened, or come back to.
        if before == nil, on { renew() }
        for computer in now.subtracting(before ?? []) {
            tell(computer)
            if let host = host(computer) { Task { await refine(host) } }
        }
    }

    /// Its access was taken back, or let go of here: the key goes with it.
    func revoked(_ computer: UUID) {
        guard offered else { return }
        load()
        guard let phone = drop(computer) else { return }
        book.leaving[computer] = phone
        save()
        tell(computer)
    }

    /// The computer leaves this phone: where it is reached it is told first, over the connection it has still.
    func removed(_ host: Computer) {
        guard offered else { return }
        load()
        let phone = drop(host.id) ?? book.leaving[host.id]
        book.leaving[host.id] = nil
        save()
        guard let phone, let bridge = host.bridge, host.canInteract else { return }
        Task { _ = try? await bridge.request(.list(["alerts", "remove", phone])) }
    }

    /// Whether a computer that is not reached goes on sending once it is
    /// removed here.
    func outlives(_ computer: UUID) -> Bool { offered && book.told[computer] != nil }

    private func drop(_ computer: UUID) -> String? {
        let phone = keys.computers.first { $0.id == computer }?.phone
        keys.computers.removeAll { $0.id == computer }
        (book.told[computer], book.refused[computer], there[computer], tests[computer]) = (nil, nil, nil, nil)
        return phone
    }

    private var reachedNow: Set<UUID> { reached.values.reduce(into: []) { $0.formUnion($1) } }

    /// A window's own that answers now.
    private func host(_ computer: UUID) -> Computer? {
        windows.allObjects.lazy.filter { !$0.finished }.flatMap(\.computers)
            .first { $0.id == computer && $0.canInteract }
    }

    // MARK: Telling

    /// The address is made sure of anew at each opening: one that is younger
    /// than a day and of the same token is used again.
    @discardableResult
    private func renew() -> Task<Void, Never>? {
        guard let relay = ways.relay, on else { return nil }
        retry?.cancel()
        if let renewing { return renewing }
        let task = Task {
            defer { renewing = nil }
            if allowed != true { allowed = await ways.allowed() }
            guard on, allowed == true else { return }
            do {
                let token = try await ways.token()
                let now = Date.now
                if let address = book.address, address.token == token, address.asked <= now,
                    now.timeIntervalSince(address.asked) < 86_400,
                    Double(address.until) > now.timeIntervalSince1970
                {
                } else {
                    let address = try await relay.address(for: token)
                    guard on else { return }
                    book.address = address
                    save()
                }
                (silent, tries) = (nil, 0)
            } catch {
                guard on else { return }
                if silent == nil { silent = .now }
                var pause = [5, 30, 120].indices.contains(tries) ? [5.0, 30, 120][tries] : 600
                if case .busy(let seconds) = error as? AlertRelay.Failure { pause = max(pause, seconds) }
                tries += 1
                retry = Task {
                    try await Task.sleep(for: .seconds(pause))
                    await renew()?.value
                    for computer in reachedNow { tell(computer) }
                }
            }
        }
        renewing = task
        return task
    }

    /// Brings a computer to what is wanted here, one after another.
    @discardableResult
    private func tell(_ computer: UUID) -> Task<Void, Never>? {
        again.insert(computer)
        if let task = telling[computer] { return task }
        let task = Task {
            while again.remove(computer) != nil {
                await renewing?.value
                if let host = host(computer) { await settle(host) }
            }
            telling[computer] = nil
        }
        telling[computer] = task
        return task
    }

    private func settle(_ host: Computer) async {
        let id = host.id
        do {
            if let phone = book.leaving[id] {
                _ = try await ask(host, "remove", phone)
                book.leaving[id] = nil
                save()
            }
            guard let relay = ways.relay, on, allowed != false, let address = book.address else { return }
            var state = try await ask(host)
            guard on, let mine = try key(for: host) else { return }
            let mark = host.profile.activeDirect?.ticket.identity?.pin
            let entry = state.phones.first { $0.id == mine.phone }
            let told = book.told[id]
            // Only the person turns on again what was stopped there.
            let wished = book.wished?.contains(id) == true
            if entry?.ended == "stopped", !wished {
                there[id] = .off(nil)
                return
            }
            if let refused = book.refused[id], refused.mark == mark {
                there[id] = .off(ChatWords.sentences(refused.words))
                return
            }
            let wanted = Book.Told(address: address, kinds: kinds, name: UIDevice.current.name, mark: mark)
            if entry == nil || entry?.ended != nil || entry?.kinds != wanted.kinds || told != wanted {
                let asked = Asked(
                    phone: mine.phone, name: wanted.name, key: mine.key, relay: relay.place, address: address.address,
                    until: address.until, kinds: AlertKind.words(wanted.kinds), direct: mark,
                    anew: wished ? true : nil)
                do {
                    state = try await ask(host, "add", String(decoding: JSONEncoder().encode(asked), as: UTF8.self))
                } catch Refused.said(let words) where words.hasPrefix(Self.unpaired) {
                    guard on else { return }
                    book.refused[id] = .init(words: words, mark: mark)
                    save()
                    there[id] = .off(ChatWords.sentences(words))
                    return
                }
                guard on, keys.computers.contains(mine) || keys.computers.contains(where: { $0.phone == mine.phone })
                else { return }
                (book.told[id], book.refused[id]) = (wanted, nil)
                book.wished?.remove(id)
                save()
            }
            take(state, of: host)
        } catch Refused.older {
            // It never had any.
            book.leaving[id] = nil
            if on { there[id] = .older }
        } catch Refused.said(let words) {
            if on { there[id] = .failed(ChatWords.sentences(words)) }
        } catch {
            // It is told when it is reached next.
        }
    }

    /// What a computer refuses for good, until the phone is paired anew.
    private static let unpaired = "This phone is not paired with this computer any more"

    private struct Asked: Encodable {
        let phone, name: String
        let key: Data
        let relay, address: String
        let until: Int64
        let kinds: String
        /// The mark of the certificate it knows this phone by through Direct.
        let direct: Data?
        let anew: Bool?
    }

    /// The key of a computer, made once and kept while it has alerts: the
    /// extension has it before the computer does.
    private func key(for host: Computer) throws -> AlertKeys.Computer? {
        if let key = keys.computers.first(where: { $0.id == host.id }) { return key }
        guard let fleet = windows.allObjects.first(where: { $0.computers.contains { $0 === host } }) else { return nil }
        let key = AlertKeys.Computer(id: host.id, name: fleet.computerName(host))
        keys.computers.append(key)
        guard ways.keychain.save(keys) else {
            keys.computers.removeLast()
            throw Refused.said(String(localized: "Keychain unavailable."))
        }
        return key
    }

    // MARK: An alert that came

    /// While Moonship is in front: a test shows, what is in sight does not, and one that was answered elsewhere only
    /// takes its question away.
    func presents(_ target: AlertTarget, mark: String) -> UNNotificationPresentationOptions {
        switch target.what {
        case AlertNews.What.test.rawValue: return [.banner, .list, .sound]
        case AlertNews.What.answered.rawValue:
            UNUserNotificationCenter.current().removeDeliveredNotifications(withIdentifiers: [mark])
            return []
        default:
            if let id = target.terminal, ProfileWindows.shared.isViewing(target.computer, id) { return [] }
            return [.list]
        }
    }

    /// A press on one: its conversation, once the computer has told what is open there; with another Keeper there the
    /// number is another's, and the notifications say what it was.
    func follow(_ target: AlertTarget, in fleet: Fleet, as pending: Destination) async {
        func done() { if Incoming.shared.destination == pending { Incoming.shared.destination = nil } }
        guard let host = fleet.computers.first(where: { $0.id == target.computer }), target.number != nil || target.terminal != nil
        else { return done() }
        if !host.online, host.state != .dialing { fleet.reconnect(host) }
        let end = ContinuousClock.now + .seconds(20)
        while !Task.isCancelled, Incoming.shared.destination == pending, fleet.acceptsNavigation, .now < end {
            if host.online, !host.facts.isEmpty || host.layout.list != nil {
                done()
                fleet.panel = nil
                if let id = target.terminal, target.keeper == host.profile.keeper, host.terminals[id] != nil {
                    fleet.select(host, id)
                } else {
                    fleet.go(to: .inbox)
                    fleet.compactColumn = .sidebar
                }
                return
            }
            try? await Task.sleep(for: .milliseconds(100))
        }
        guard !Task.isCancelled else { return }
        done()
    }

    /// The computer is reached: a question it sent to this phone while Moonship was closed gets the buttons of its
    /// card, now that all of it can be shown; one that waits no more goes.
    func refine(_ host: Computer) async {
        guard on else { return }
        let center = UNUserNotificationCenter.current()
        for one in await center.deliveredNotifications() {
            let request = one.request
            guard let target = AlertTarget(request.content.userInfo), target.computer == host.id,
                target.what == AlertNews.What.notice.rawValue, request.content.categoryIdentifier == AlertKind.asks.rawValue,
                let id = target.terminal, target.keeper == host.profile.keeper
            else { continue }
            guard let facts = host.facts[id], facts.attentionStatus == "blocked" else {
                center.removeDeliveredNotifications(withIdentifiers: [request.identifier])
                continue
            }
            guard UIApplication.shared.applicationState != .active, let fleet = windows.allObjects.first(where: { $0.computers.contains { $0 === host } })
            else { continue }
            await fleet.tell(of: facts, on: host, as: request.identifier)
        }
    }

    private func take(_ state: AlertsState, of host: Computer) {
        guard on, let mine = keys.computers.firstIndex(where: { $0.id == host.id }) else { return }
        let ahead = state.now - Date.now.timeIntervalSince1970
        // A second or two is the way there, not the clock.
        if abs(ahead - keys.computers[mine].ahead) > 2 {
            keys.computers[mine].ahead = ahead
            save()
        }
        let entry = state.phones.first { $0.id == keys.computers[mine].phone }
        if entry?.ended == "stopped" {
            there[host.id] = .off(nil)
        } else if !state.sends {
            there[host.id] = .curl
        } else {
            there[host.id] = .on(
                quiet: state.quiet, since: entry?.since.map { Date(timeIntervalSince1970: $0 - ahead) })
        }
    }

    enum Refused: Error, Equatable {
        case older
        case said(String)
    }

    /// Asks a computer; every answer is its state as it is then.
    private func ask(_ host: Computer, _ words: String...) async throws -> AlertsState {
        let said: String
        do {
            guard let bridge = host.bridge else { throw BridgeFailure.disconnected }
            guard case .text(let text) = try await bridge.request(.list(["alerts"] + words)) else {
                throw BridgeFailure.malformed
            }
            said = text
        } catch BridgeFailure.remote(let why) {
            throw ListKinds.refusesKinds(why) ? Refused.older : Refused.said(why)
        }
        return try JSONDecoder().decode(AlertsState.self, from: Data(said.utf8))
    }

    // MARK: Kept

    /// Read once the phone is unlocked, never before: what cannot be read
    /// then would be taken for nothing.
    private func load() {
        guard !loaded, let kept = try? ways.keychain.read() ?? AlertKeys() else { return }
        do { book = try Vault.read(Book.self, ways.name) ?? Book() } catch is DecodingError {
            // Written by another version: each computer is told once more, by the same keys.
            book = Book()
        } catch { return }
        (loaded, keys) = (true, kept)
        // Turned off, or installed anew: what is left of before goes.
        if !preferences.agentAlerts, !keys.computers.isEmpty { end() }
    }

    private func save() {
        guard loaded else { return }
        if keys.computers.isEmpty { ways.keychain.delete() } else { _ = ways.keychain.save(keys) }
        if book == Book() { try? Vault.delete(ways.name) } else { try? Vault.save(book, ways.name) }
    }
}
