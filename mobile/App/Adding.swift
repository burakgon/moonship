import MoonshipBridge
import MoonshipLink
import SwiftUI

/// The four ways to add a computer, under the same words in every place: the
/// first page, the "+" of the computers, and the name of the step each opens.
enum AddWay: String, CaseIterable, Identifiable {
    case scan, code, nearby, address
    var id: Self { self }

    var title: LocalizedStringKey {
        switch self {
        case .scan: "Scan a Code"
        case .code: "Enter a Code"
        case .nearby: "Find One Nearby"
        case .address: "Enter an Address"
        }
    }

    /// What it takes, or where that is found: under its name on the first page.
    var takes: LocalizedStringKey {
        switch self {
        case .scan: "In Moonship on your computer: Settings › Computers and Phones"
        case .code: "The code you copied on the computer"
        case .nearby: "On this network or Tailscale"
        case .address: "With its address and your password there"
        }
    }

    var symbol: String {
        switch self {
        case .scan: "qrcode.viewfinder"
        case .code: "keyboard"
        case .nearby: "dot.radiowaves.left.and.right"
        case .address: "network"
        }
    }

    /// What the tests find it by: its row on the first page, and in a menu.
    var row: String {
        switch self {
        case .scan: "welcome-pair"
        case .code: "welcome-code"
        case .nearby: "discover-computers"
        case .address: "add-first-computer"
        }
    }
    var item: String {
        switch self {
        case .scan: "computer-pair"
        case .code: "computer-code"
        case .nearby: "discover-computers"
        case .address: "computer-by-address"
        }
    }
}

/// What a code says of a computer. It is read and nothing more: only what the
/// person agrees to on the review goes any further, however it came here.
enum FoundCode: Equatable {
    /// How it is reached over SSH, with the keys it is known by.
    case card(Pairing)
    /// An invitation to Moonship Direct: good once, and for two minutes.
    case offer(LinkInvitation)

    init(_ data: Data) throws {
        if data.count < Pairing.byteLimit, let offer = try? JSONDecoder().decode(LinkInvitation.self, from: data) {
            try offer.validate()
            self = .offer(offer)
        } else {
            self = .card(try Pairing.decode(data))
        }
    }

    var name: String {
        switch self {
        case .card(let card): card.name
        case .offer(let offer): offer.name
        }
    }

    var account: String {
        switch self {
        case .card(let card): card.endpoint.user + "@" + card.endpoint.host
        case .offer(let offer): offer.user + "@" + offer.host
        }
    }

    var alternate: String? {
        switch self {
        case .card(let card): card.alternate?.isEmpty == false ? card.alternate : nil
        case .offer(let offer): offer.alternate
        }
    }

    /// Where it is reached.
    var hosts: [String] {
        let first = switch self {
        case .card(let card): card.endpoint.host
        case .offer(let offer): offer.host
        }
        return [first] + (alternate.map { [$0] } ?? [])
    }

    /// Whether it can still be used: a card always can.
    func good(at now: Date = .now) -> Bool {
        guard case .offer(let offer) = self else { return true }
        return offer.expires > Int64(now.timeIntervalSince1970)
    }
}

/// Adding a computer, as far as it has come: the way that was taken, the steps
/// open over its first one, and what was read and written on them. It is the
/// window's, so all of it is there again after the app lock, an alert, a fold
/// and another app. None of it touches the computers before the person has
/// agreed on the step that asks.
@MainActor @Observable
final class Adding {
    /// The steps that open over the first one of a way.
    enum Step: Hashable {
        /// What a code says, to be agreed to.
        case review
        /// The digits that both sides show.
        case confirm
        case address, advanced
        case signIn(UUID)
        /// Whose Tailscale network it is, and the way out of it.
        case tailscale
    }

    /// How far a pairing has come.
    enum Joining: Equatable {
        case reaching
        /// It answered: both sides show these digits.
        case asks(String)
        /// Why it did not come about; `again`: with the same code, once more.
        /// `silent`: nothing answered at all.
        case failed(String, again: Bool, silent: Bool = false)
    }

    private(set) var way = AddWay.scan
    /// The sheet that it was opened with; it can go on in another way.
    @ObservationIgnored private var opened = Panel.add(.scan)
    var path = [Step]() {
        didSet {
            if oldValue.contains(.confirm), !path.contains(.confirm) { unconfirmed() }
            // What was wrong on a step is not said of the one before it.
            if path.count < oldValue.count { problem = nil }
        }
    }
    /// It stands over the page it was asked for on, which is itself in a sheet.
    var over = false {
        didSet { if !over { stop() } }
    }

    // What a code said.
    /// The words in the code's field. What was wrong with others is not said
    /// of them; more than a code can hold is not kept, and slows no field.
    var code = "" {
        didSet {
            guard code != oldValue else { return }
            problem = nil
            guard code.utf8.count >= Pairing.byteLimit else { return }
            let size = code.utf8.count
            code = ""
            problem = Self.problem(LinkFailure.overflow, size: size, from: .text)
        }
    }
    private(set) var found: FoundCode?
    /// It was not read from a code: it was sent to this phone.
    private(set) var sent = false
    /// Why what was read is no code, or was not taken.
    private(set) var problem: String?
    /// The code that was read is used up, or has run out: another is needed.
    private(set) var spent = false
    /// Where a computer that is there gets a second address from its code.
    var alternate: Fleet.PairingRoute?

    /// Nearby, the computers of a Tailscale network are looked at, not those
    /// of this one.
    var tailscale = false

    // What was written of an address.
    var profile = Adding.blank
    var port = "22"
    /// It was tried as it stood: what is missing is said now, too.
    private(set) var asked = false
    /// The computer that was added from here, while its sign-in is open.
    private(set) var added: UUID?
    /// The address is that of a computer which this phone reaches through
    /// another one so far. It stays the computer it is: the one that is added
    /// for the address goes as soon as it has answered there, or this is left.
    private(set) var wanted: UUID?
    /// The name of one that was found, where it announces Moonship and no SSH:
    /// its address alone hardly reaches it, its code does.
    private(set) var coded: String?

    // The pairing.
    private(set) var joining: Joining?
    @ObservationIgnored private var task: Task<Void, Never>?
    /// The pairing that is going on: one that was left has no say any more.
    @ObservationIgnored private var attempt = UUID()
    /// The app is in front; and it was not for a while of this pairing, as
    /// while the system asks whether it may use the network.
    @ObservationIgnored private var active = true
    @ObservationIgnored private var interrupted = false
    /// Goes on once the app is in front again.
    @ObservationIgnored private var resume: (() -> Void)?
    /// What was written is used, or put away: the next one begins empty.
    @ObservationIgnored private var done = false

    /// Reaches a computer by its invitation, and says which digits it shows.
    typealias Pair = @Sendable (LinkInvitation, @escaping @Sendable (String) async -> Void) async throws -> (
        LinkTicket, Data
    )
    @ObservationIgnored var pair: Pair = { offer, show in
        try await offer.pair(with: ThisPhone.shared.directKey(), show: show)
    }

    static var blank: Profile { Profile(name: "", endpoint: Endpoint(host: "", user: "")) }

    // MARK: Opening and leaving

    /// The first step of a way, as it is chosen. What was written before is
    /// there again, unless it was used or put away, or was of another computer.
    func begin(_ way: AddWay, for wanted: UUID? = nil) {
        let other = self.wanted != wanted
        opened = .add(way, of: wanted)
        turn(to: way)
        self.wanted = wanted
        guard done || added != nil || other else { return }
        (code, profile, port) = ("", Self.blank, "22")
        (asked, added, coded, done) = (false, nil, nil, false)
    }

    /// Goes on in another way, in the same sheet, from its first step.
    func turn(to way: AddWay) {
        stop()
        self.way = way
        path = []
        (found, sent, problem, alternate, spent, joining) = (nil, false, nil, nil, false, nil)
        if way != .address { wanted = nil }
    }

    /// Closed by its own button: nothing is kept of it. Its fields are emptied
    /// as it is opened anew, not in sight.
    func putAway(in fleet: Fleet) {
        stop()
        done = true
        dropTrial(in: fleet)
    }

    /// This one is there only to try the address of another.
    func tries(_ host: Computer) -> Bool { wanted != nil && host.id == added && added != wanted }

    private func dropTrial(in fleet: Fleet) {
        guard let host = fleet.computers.first(where: { tries($0) }) else { return }
        added = nil
        fleet.discard(host)
    }

    /// Something was written, or a later step is open: it does not go by a
    /// slip of the finger.
    var holds: Bool { !path.isEmpty || written || !code.isEmpty }

    // MARK: A code

    /// Where some data came from.
    enum Source { case camera, text, file }

    /// Reads what a camera, the clipboard or a file brought. A code opens the
    /// review; what is none stays where it is, with why.
    func read(_ data: Data, from source: Source) {
        do {
            let code = try FoundCode(data)
            (found, sent, problem, alternate, spent) = (code, false, nil, nil, false)
            path = [.review]
        } catch {
            problem = Self.problem(error, size: data.count, from: source)
        }
    }

    func read(_ text: String, from source: Source) {
        read(Data(text.utf8.prefix(Pairing.byteLimit)), from: source)
    }

    func read(_ file: Result<URL, any Error>) {
        do {
            let url = try file.get()
            let scoped = url.startAccessingSecurityScopedResource()
            defer { if scoped { url.stopAccessingSecurityScopedResource() } }
            let file = try FileHandle(forReadingFrom: url)
            defer { try? file.close() }
            read(try file.read(upToCount: Pairing.byteLimit) ?? Data(), from: .file)
        } catch {
            guard (error as? CocoaError)?.code != .userCancelled else { return }
            problem = String(localized: "The file could not be read. Choose the one Moonship saved.")
        }
    }

    /// Why this is no code, and what to do about it.
    static func problem(_ error: any Error, size: Int, from source: Source) -> String {
        if case LinkFailure.expired = error { return runOut }
        return switch source {
        case .file: String(localized: "There is no code of Moonship’s in this file.")
        case .camera: String(localized: "This is not Moonship’s code. Scan the one it shows on your computer.")
        case .text where size >= Pairing.byteLimit:
            String(localized: "This is too long to be a code. Copy it again on the computer.")
        case .text: String(localized: "This is not Moonship’s code. Copy it again on the computer.")
        }
    }

    static var runOut: String {
        String(localized: "This code has run out: it is good for two minutes. Take a new one on the computer.")
    }

    /// Why what was read is of no use any more: its time is over, or it was
    /// tried, and the computer that had it gives it up with that.
    var useless: String? {
        guard spent, let found else { return nil }
        return found.good()
            ? String(localized: "A code works only once. Take a new one on the computer.") : Self.runOut
    }

    /// The clipboard's words are the field's, and are read at once.
    func paste(_ text: String) {
        code = text
        if !code.isEmpty { read(code, from: .text) }
    }

    /// Shows a computer that was sent to this phone. There is no code to go
    /// back to: the review is the first step.
    func look(at card: Pairing) {
        (found, sent, problem, alternate, spent) = (.card(card), true, nil, nil, false)
        path = []
    }

    /// Looks at what was read again, after the way back.
    func review() { if found != nil { path = [.review] } }

    /// Back at the first step, for another code.
    func anew() {
        stop()
        (found, sent, problem, alternate, spent, code) = (nil, false, nil, nil, false, "")
        path = []
    }

    /// Says that a code runs out while it is being looked at.
    func watch() async {
        guard let found, case .offer(let offer) = found else { return }
        let left = Double(offer.expires) - Date.now.timeIntervalSince1970
        if left > 0 { try? await Task.sleep(for: .seconds(left)) }
        guard !Task.isCancelled, self.found == found, joining == nil else { return }
        spent = true
    }

    /// The person has read what the code says, and wants this computer.
    func agree(in fleet: Fleet) {
        problem = nil
        switch found {
        case .card(let card):
            let new = if case .new = fleet.pairingMatch(card) { true } else { false }
            do {
                let host = try fleet.acceptPairing(card, adding: alternate)
                if new { added = host.id }
                alternate = nil
                goOn(with: host, in: fleet)
            } catch { problem = error.localizedDescription }
        case .offer(let offer): join(offer, in: fleet)
        case nil: break
        }
    }

    /// What follows for a computer that is there now: its sign-in, or, where
    /// it needs none, the end. One that was added here has it open still.
    private func goOn(with host: Computer, in fleet: Fleet) {
        switch host.state {
        case .idle, .suspended, .stopped: host.connect()
        case .dialing, .online, .login, .verify, .replaced: break
        }
        if host.state == .login || host.id == added && !host.online {
            path.append(.signIn(host.id))
        } else {
            end(with: host, in: fleet)
        }
    }

    /// Another computer than the one that is wanted answers at the address.
    /// That is said where the address stands, and it is not added.
    func mistakes(_ host: Computer, in fleet: Fleet) -> Bool {
        guard tries(host), let answered = host.profile.installation,
            let one = fleet.computers.first(where: { $0.id == wanted }), one.profile.installation != answered
        else { return false }
        dropTrial(in: fleet)
        path = []
        problem = String(localized: "Another computer answers at this address. Look the address up on your computer.")
        return true
    }

    /// The computer is reached, or on its way: the sheet has done its work.
    func end(with host: Computer, in fleet: Fleet) {
        guard fleet.computers.contains(where: { $0 === host }), !mistakes(host, in: fleet) else { return }
        done = true
        close(in: fleet)
        fleet.bring(host)
    }

    /// The computer that was added is one that is here already: the steps
    /// that are open for it go on with that one.
    func goOn(as old: UUID, for new: UUID) {
        if added == new { added = old }
        if path.contains(.signIn(new)) { path = path.map { $0 == .signIn(new) ? .signIn(old) : $0 } }
    }

    /// Takes its sheet away, wherever it stands.
    func close(in fleet: Fleet) { if over { over = false } else { fleet.close(opened) } }

    // MARK: The pairing

    /// Once more with the same code.
    func again(in fleet: Fleet) {
        guard case .offer(let offer) = found else { return }
        join(offer, in: fleet)
    }

    private func join(_ offer: LinkInvitation, in fleet: Fleet) {
        let saved: UUID?
        do { saved = try fleet.invitationTarget(offer)?.id } catch LinkFailure.expired {
            spent = true
            if path.last == .confirm { path.removeLast() }
            return
        } catch {
            problem = error.localizedDescription
            return
        }
        if path.last != .confirm { path.append(.confirm) }
        reach(offer, as: saved, in: fleet)
    }

    private func reach(_ offer: LinkInvitation, as saved: UUID?, in fleet: Fleet) {
        stop()
        let this = attempt
        interrupted = !active
        joining = .reaching
        let pair = pair
        task = Task { [weak self, weak fleet] in
            do {
                let (ticket, device) = try await pair(offer) { [weak self] digits in
                    await self?.show(digits, of: this)
                }
                try Task.checkCancellation()
                guard let self, let fleet, attempt == this else { return }
                let host = try fleet.acceptDirect(offer, ticket: ticket, installation: device, expected: saved)
                end(with: host, in: fleet)
                host.connect()
            } catch {
                guard let self, let fleet, attempt == this else { return }
                failed(error, offer, as: saved, in: fleet)
            }
        }
    }

    private func show(_ digits: String, of this: UUID) {
        guard attempt == this, joining == .reaching else { return }
        joining = .asks(digits)
    }

    private var answered: Bool { if case .asks = joining { true } else { false } }

    private func failed(_ error: any Error, _ offer: LinkInvitation, as saved: UUID?, in fleet: Fleet) {
        task = nil
        let outcome = Self.failure(error, of: offer.name, answered: answered, good: FoundCode.offer(offer).good())
        if interrupted, case .failed(_, again: true, silent: true) = outcome {
            // The system stood before it with a question of its own, as whether
            // it may use the network: once that is answered it goes on by itself.
            let next = { [weak self, weak fleet] in
                guard let self, let fleet else { return }
                reach(offer, as: saved, in: fleet)
            }
            if active { next() } else { resume = next }
            return
        }
        joining = outcome
        if case .failed(_, again: false, silent: _) = outcome { spent = true }
    }

    /// What a pairing says that did not come about. Once the computer has
    /// answered it gives its code up with the connection.
    static func failure(_ error: any Error, of name: String, answered: Bool, good: Bool) -> Joining {
        switch error {
        case BridgeFailure.changedDevice:
            return .failed(error.localizedDescription, again: false)
        case BridgeFailure.remote(let reason): return .failed(reason, again: false)
        case LinkFailure.untrusted:
            return .failed(String(localized: "What answered there is not \(name)."), again: false)
        case LinkFailure.expired: return .failed(runOut, again: false)
        default: break
        }
        guard good else { return .failed(runOut, again: false) }
        if answered {
            return .failed(String(localized: "\(name) did not allow it, or was cut off."), again: false)
        }
        if case LinkFailure.rejected = error {
            return .failed(String(localized: "\(name) did not take this code."), again: false)
        }
        return .failed(String(localized: "\(name) did not answer."), again: true, silent: true)
    }

    /// The way back from the digits: the computer is not kept waiting, and one
    /// that had answered has given its code up.
    private func unconfirmed() {
        if answered { spent = true }
        if let found, !found.good() { spent = true }
        stop()
        joining = nil
    }

    /// Lets go of a pairing that is going on. As it is done, its digits stay
    /// while the sheet goes.
    func stop() {
        attempt = UUID()
        task?.cancel()
        (task, resume) = (nil, nil)
        switch joining {
        case .reaching, .asks: if !done { joining = nil }
        case .failed, nil: break
        }
    }

    /// How the app stands for the system. Behind another, it does not keep a
    /// computer waiting; what was read stays.
    func scene(_ phase: ScenePhase) {
        active = phase == .active
        if !active { interrupted = true }
        if phase == .background, joining == .reaching || answered {
            let given = answered
            let name = found?.name ?? ""
            stop()
            let again = !given && found?.good() == true
            joining = .failed(String(localized: "Moonship was left before \(name) had answered."), again: again)
            if !again { spent = true }
        }
        if active, let next = resume {
            resume = nil
            next()
        }
    }

    // MARK: An address

    /// What was written, as it is kept.
    var edited: Profile { profile.edited(port: port) }

    /// Something was written of an address.
    var written: Bool {
        profile.route != nil
            || [
                profile.name, profile.endpoint.host, profile.endpoint.user, profile.alternate,
                profile.firstSession ?? "",
            ].contains { !$0.isEmpty }
    }

    /// One that was found: its address is filled in, and the account is asked for.
    func choose(_ hint: ComputerHint) {
        if added != nil {
            // Gone back to from the sign-in of another, which was added.
            let user = profile.endpoint.user
            (profile, port, added) = (Self.blank, "22", nil)
            profile.endpoint.user = user
        }
        hint.fill(&profile)
        port = String(profile.endpoint.port)
        (problem, asked, coded) = (nil, false, hint.coded ? hint.name : nil)
        path = [.address]
    }

    /// The computer that is reached in this very way already.
    func known(in fleet: Fleet) -> Computer? {
        let wanted = edited
        return fleet.computers.first { $0.id != added && wanted.sameWay(as: $0.profile) }
    }

    /// Adds the computer as it was written, or changes the one that was added
    /// from here a moment ago, and asks for its sign-in. What is wrong with
    /// what was written comes back instead; one that is there already in this
    /// very way is not added twice.
    @discardableResult
    func add(in fleet: Fleet) -> Profile.SaveIssue? {
        asked = true
        problem = nil
        var draft = edited
        if let issue = draft.saveIssue { return issue }
        guard known(in: fleet) == nil else { return nil }
        draft.name = draft.name.trimmingCharacters(in: .whitespacesAndNewlines)
        if draft.name.isEmpty { draft.name = draft.endpoint.host }
        if !draft.usesMosh { draft.mosh = nil }
        if !draft.supportsStandby { draft.standby = nil }
        let host: Computer
        if let there = fleet.computers.first(where: { $0.id == added }) {
            let (old, new) = (there.profile.endpoint, draft.endpoint)
            if there.profile.installation == nil, old.host != new.host || old.port != new.port {
                // It was never signed in to: what answered at the address
                // before is not known to be this computer.
                there.disconnect()
                there.profile.endpoint.fingerprints = []
            }
            do { try there.take(draft) } catch {
                problem = error.localizedDescription
                return nil
            }
            there.setStandby(draft.standby == true)
            host = there
        } else {
            // Another window may have removed it: then it is a new one again.
            if added != nil { draft.id = UUID() }
            host = fleet.add(draft)
            added = host.id
            fleet.join(host)
            fleet.bring(host)
        }
        fleet.scheduleSave()
        goOn(with: host, in: fleet)
        return nil
    }
}

extension Fleet {
    /// Adds a computer in one of the four ways: in a sheet of its own, or over
    /// the page it is asked for on where that stands in a sheet already. That
    /// page is there again behind it.
    func addComputer(by way: AddWay) {
        if panel == nil {
            panel = .add(way)
        } else {
            adding.begin(way)
            adding.over = true
        }
    }

    /// Asks for the address of a computer that is reached through another one
    /// so far, over its own page. That way goes on meanwhile.
    func enterAddress(of host: Computer) {
        if panel == nil {
            panel = .add(.address, of: host.id)
        } else {
            adding.begin(.address, for: host.id)
            adding.over = true
        }
    }
}

/// The four ways, as the rows of a menu.
struct AddWays: View {
    @Environment(Fleet.self) private var fleet

    var body: some View {
        ForEach(AddWay.allCases) { way in
            Button(way.title, systemImage: way.symbol) { fleet.addComputer(by: way) }
                .accessibilityIdentifier(way.item)
        }
    }
}
