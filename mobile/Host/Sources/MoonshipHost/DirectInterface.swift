import Foundation
import MoonshipLink

/// What Moonship's own window asks of Direct and is answered, one JSON object
/// each way (`moonship_direct_ask_v1`): the code that a phone reads and what
/// became of it, for the card that connects one, and Direct's settings, which
/// are rows on a page of that window. What may be done is decided here; every
/// word for a person is the window's.
struct DirectRequest: Decodable {
    enum Wish: String, Decodable {
        /// Begins anew with a code, for the network with the address `over`
        /// where it names one, and turns Direct on for it.
        case begin
        case look
        /// The person's word on the digits that both show.
        case answer
        case end
        case settings
        /// Of the settings only what is said is to be another.
        case set
        /// Has macOS ask the person for `access`.
        case allow
        /// Moonship's helper for the road hands on at the socket `at` what a
        /// phone wants of the screens.
        case road
    }

    let wish: Wish
    var over: String?
    var digits: String?
    var yes: Bool?
    var access: HostAccess?
    var at: String?
    var on: Bool?
    /// `local`, `tailscale` or an address, and whether it is chosen: `yes`.
    var network: String?
    var port: UInt16?
    var announce: Bool?
    var screens: Bool?
    var input: Bool?
    var web: Bool?
    var directory: Bool?

    private enum CodingKeys: String, CodingKey {
        case wish = "do"
        case over, digits, yes, access, at, on, network, port, announce, screens, input, web
        case directory = "tailscale_list"
    }
}

/// What macOS has to let Moonship do before a phone can.
enum HostAccess: String, Codable, CaseIterable { case screens, input }

/// Why a change was not made: all is as it was.
enum HostRefusal: String, Error, Encodable {
    /// Another Moonship of this account has the phones.
    case elsewhere
    /// None would be left, or more than Direct listens on.
    case networks
    case port
    /// Nobody controls what they do not see.
    case unseen
    /// It could not be written down, or Direct did not begin.
    case kept
}

struct NetworkReply: Encodable, Equatable {
    enum Kind: String, Encodable { case local, tailscale, mac, other }
    /// `local` and `tailscale` stand for whichever address that is now.
    let address: String
    let kind: Kind
    /// As macOS calls what it goes by: "en0". Empty where it is not there.
    var interface = ""
    var on = true
    /// This Mac has it now.
    var here = true
}

/// How far a phone that is being connected has come.
struct JoiningReply: Encodable, Equatable {
    enum Stage: String, Encodable {
        /// Nobody asked for a code.
        case none
        case preparing
        /// The code stands, until `until`.
        case shows
        /// A phone has read it, and both show `digits`.
        case compares
        /// It gets what it comes in by.
        case joins
        /// `phone` gets in from now on.
        case done
        /// Nobody read the code in time, or the phone broke off.
        case expired
        case failed
        /// Direct is off, and could not be turned on.
        case off
        /// Another Moonship of this account has it.
        case elsewhere
        /// This Mac is on none of the networks that were chosen.
        case unreachable
    }
    var stage: Stage
    var code: String?
    var until: Int64?
    var over: String?
    var networks: [NetworkReply] = []
    var digits: String?
    var who: LinkInvitation.Who?
    /// The hash of its certificate, in hexadecimal digits.
    var phone: String?
}

struct SettingsReply: Encodable, Equatable {
    enum Allowed: String, Encodable {
        case yes
        /// Moonship never had macOS ask.
        case unasked
        /// It had, and macOS does not say whether it would ask again.
        case asked
    }
    let on: Bool
    let elsewhere: Bool
    let screens: Bool
    let input: Bool
    let web: Bool
    let directory: Bool
    /// What macOS lets Moonship do, whether or not a phone may.
    let screensAllowed: Allowed
    let inputAllowed: Allowed
    let networks: [NetworkReply]
    let port: UInt16
    let announce: Bool
    let failed: HostRefusal?

    private enum CodingKeys: String, CodingKey {
        case on, elsewhere, screens, input, web, networks, port, announce, failed
        case directory = "tailscale_list"
        case screensAllowed = "screens_allowed"
        case inputAllowed = "input_allowed"
    }
}

/// One card at a time, in the one window that has it open.
@MainActor
final class DirectInterface {
    private let console: HostConsole
    /// Since when a code is wanted, and for which network.
    private var wanted: (since: ContinuousClock.Instant, over: String?)?
    /// How long the networks have to come up, as after Direct has begun.
    static let patience = Duration.seconds(3)

    init(_ console: HostConsole) { self.console = console }

    /// None where that is nothing the window says.
    func answer(_ said: Data) -> Data? {
        guard let request = try? JSONDecoder().decode(DirectRequest.self, from: said) else { return nil }
        switch request.wish {
        case .begin:
            console.endPairing()
            wanted = (.now, request.over)
            // Whoever opens the card wants phones to get in. Where it cannot
            // be turned on, the stage says so.
            try? console.turn(on: true)
        case .look: break
        case .answer:
            if request.yes == true, let digits = request.digits {
                console.pairing?.approve(code: digits)
            } else {
                end()
            }
        case .end: end()
        case .settings: return written(settings())
        case .set:
            do { try set(request) } catch { return written(settings(failed: error as? HostRefusal ?? .kept)) }
            return written(settings())
        case .allow:
            guard let access = request.access else { return nil }
            console.ask(for: access)
            return written(settings())
        case .road:
            // What a socket's name has room for.
            guard let at = request.at, at.hasPrefix("/"), at.utf8.count < 104 else { return nil }
            console.listen(at: at)
            return written(settings())
        }
        return written(joining())
    }

    private func written(_ reply: some Encodable) -> Data? {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        return try? encoder.encode(reply)
    }

    private func end() {
        wanted = nil
        console.endPairing()
    }

    func joining() -> JoiningReply {
        guard let wanted else { return JoiningReply(stage: .none) }
        guard console.running else { return JoiningReply(stage: console.elsewhere ? .elsewhere : .off) }
        let networks = console.networks.map { host in
            NetworkReply(
                address: host, kind: console.kind(of: host),
                interface: console.local.first { $0.address == host }?.name ?? "")
        }
        // Also where the network of a code went: another one is begun for
        // what is there now.
        console.endStaleCode()
        if console.pairing == nil {
            guard !networks.isEmpty else {
                return JoiningReply(stage: wanted.since + Self.patience > .now ? .preparing : .unreachable)
            }
            console.beginPairing(on: wanted.over.flatMap { console.networks.contains($0) ? $0 : nil })
        }
        guard let pairing = console.pairing else { return JoiningReply(stage: .failed) }
        var reply = JoiningReply(stage: .preparing, over: console.preferredNetwork, networks: networks)
        reply.who = pairing.who
        switch pairing.phase {
        case .idle, .preparing: break
        case .scan(let invitation):
            guard let code = try? invitation.encoded else { return JoiningReply(stage: .failed) }
            reply.stage = .shows
            reply.code = String(decoding: code, as: UTF8.self)
            reply.until = invitation.expires
        case .confirm(let digits):
            reply.stage = .compares
            reply.digits = digits
        case .authorizing: reply.stage = .joins
        case .paired:
            reply.stage = .done
            reply.phone = pairing.phone.map { $0.map { String(format: "%02x", $0) }.joined() }
        case .expired: reply.stage = .expired
        case .failed: reply.stage = .failed
        }
        return reply
    }

    private func set(_ request: DirectRequest) throws {
        if let on = request.on { try console.turn(on: on) }
        try console.change { saved in
            if let port = request.port { saved.port = port }
            if let announce = request.announce { saved.advertise = announce }
            if let web = request.web { saved.web = web }
            if let directory = request.directory { saved.directory = directory }
            if let screens = request.screens {
                saved.screens = screens
                // Nobody controls what they do not see.
                if !screens { saved.input = false }
            }
            if let input = request.input {
                guard saved.screens || !input else { throw HostRefusal.unseen }
                saved.input = input
            }
            if let network = request.network, let yes = request.yes { console.choose(network, yes, in: &saved.addresses) }
        }
    }

    func settings(failed: HostRefusal? = nil) -> SettingsReply {
        console.refresh()
        let saved = console.saved
        func chosen(_ address: String) -> Bool { saved.addresses.contains(address) }
        // The two that follow this Mac about, then each address it has, and
        // those that were chosen and are not there.
        let local = NetworkReply(
            address: "local", kind: .local, on: chosen("local"), here: console.local.contains(where: \.privateLAN))
        let tail = NetworkReply(
            address: "tailscale", kind: .tailscale, on: chosen("tailscale"),
            here: console.local.contains { TailComputer.isTailAddress($0.address) })
        let there = console.addresses.map { item in
            NetworkReply(
                address: item.address, kind: item.loopback ? .mac : .other, interface: item.name,
                on: chosen(item.address))
        }
        let gone = saved.addresses.filter { address in
            !["local", "tailscale"].contains(address) && !there.contains { $0.address == address }
        }.sorted().map { NetworkReply(address: $0, kind: .other, here: false) }
        return SettingsReply(
            on: console.running, elsewhere: console.elsewhere, screens: saved.screens, input: saved.input,
            web: saved.opensPages, directory: saved.directory,
            screensAllowed: console.allowed(.screens), inputAllowed: console.allowed(.input),
            networks: [local, tail] + there + gone, port: saved.port, announce: saved.advertise, failed: failed)
    }
}

/// One object in and one out, both UTF-8 with no zero behind: how long the
/// answer is, or -1 where Direct does not run, what was said is none of this
/// or the answer has no room. It never waits. Only on Moonship's AppKit
/// thread.
@_cdecl("moonship_direct_ask_v1")
public func moonshipDirectAsk(
    _ said: UnsafePointer<UInt8>?, _ length: Int, _ answer: UnsafeMutablePointer<UInt8>?, _ room: Int
) -> Int {
    guard Thread.isMainThread, let said, let answer, (1...(64 << 10)).contains(length) else { return -1 }
    let request = Data(bytes: said, count: length)
    guard let reply = MainActor.assumeIsolated({ IntegratedDirect.ask(request) }), reply.count <= room else { return -1 }
    reply.copyBytes(to: answer, count: reply.count)
    return reply.count
}
