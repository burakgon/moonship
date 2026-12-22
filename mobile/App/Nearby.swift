import Foundation
import MoonshipBridge
import MoonshipLink
import Observation

struct ComputerHint: Equatable, Sendable {
    let name: String
    let address: String
    var port = 22
    var shell = false
    var system = ""
    /// It announces Moonship and no SSH, which its address is for.
    var coded = false

    func fill(_ profile: inout Profile) {
        guard profile.endpoint.fingerprints.isEmpty, profile.direct == nil else { return }
        let address = address.trimmingCharacters(in: .whitespacesAndNewlines)
        guard Endpoint(host: address, port: port, user: "local").valid else { return }
        profile.name = name
        profile.endpoint.host = address
        profile.endpoint.port = port
        profile.alternate = ""
        profile.mode = shell ? .shell : .moonship
    }
}

/// The computers that announce themselves on this network. Only what they
/// announce is used: choosing one fills in its address and port. Nothing is
/// signed in to, and no range of addresses is tried.
@MainActor @Observable
final class Nearby: NSObject, @preconcurrency NetServiceBrowserDelegate, @preconcurrency NetServiceDelegate {
    /// One computer, under the name it goes by. A Mac that runs Moonship and
    /// allows SSH announces both: it is one row, and Moonship's.
    struct Offer: Identifiable, Equatable {
        enum Kind: String, CaseIterable {
            case moonship = "_moonship._udp."
            case ssh = "_ssh._tcp."
        }

        let name, domain: String
        /// What it announces now; nothing once it said that it goes.
        var kinds: Set<Kind>
        var id: String { name + "\0" + domain }
        var direct: Bool { kinds.contains(.moonship) }
        var coded: Bool { kinds == [.moonship] }
        var gone: Bool { kinds.isEmpty }
    }

    /// In the order they were found. A row stays where it is, whatever comes
    /// or goes: a finger may be on its way to it.
    private(set) var offers = [Offer]()
    private(set) var busy = false
    /// Nothing was found for a while.
    private(set) var silent = false
    private(set) var resolving: String?
    var error: String?
    @ObservationIgnored private var browsers = [NetServiceBrowser]()
    @ObservationIgnored private var service: NetService?
    @ObservationIgnored private var onSelect: ((ComputerHint) -> Void)?
    @ObservationIgnored private var wait: Task<Void, Never>?
    /// What was heard since it looks around: of what was found before, nobody
    /// told meanwhile whether it went.
    @ObservationIgnored private var heard = [String: Set<Offer.Kind>]()

    /// Looks around, until it is stopped. What was found before stays, apart
    /// from what has gone since.
    func start() {
        stop()
        error = nil
        busy = true
        heard = [:]
        offers.removeAll(where: \.gone)
        #if DEBUG && targetEnvironment(simulator)
            if let sample = Self.sample {
                for offer in sample {
                    for kind in offer.kinds { add(kind, offer.name, offer.domain) }
                }
                silent = sample.isEmpty
                return
            }
        #endif
        for kind in Offer.Kind.allCases {
            let browser = NetServiceBrowser()
            browser.delegate = self
            browsers.append(browser)
            browser.searchForServices(ofType: kind.rawValue, inDomain: "local.")
        }
        wait = Task { [weak self] in
            guard (try? await Task.sleep(for: .seconds(8))) != nil, let self else { return }
            settle()
        }
    }

    /// It has looked long enough to tell: what was not heard of again is gone.
    func settle() {
        for at in offers.indices { offers[at].kinds.formIntersection(heard[offers[at].id] ?? []) }
        silent = offers.allSatisfy(\.gone)
    }

    func stop() {
        for browser in browsers {
            browser.delegate = nil
            browser.stop()
        }
        browsers.removeAll()
        wait?.cancel()
        leave()
        (busy, silent) = (false, false)
    }

    /// Lets go of the one whose address is asked for.
    private func leave() {
        service?.delegate = nil
        service?.stop()
        (service, resolving, onSelect) = (nil, nil, nil)
    }

    func resolve(_ offer: Offer, select: @escaping (ComputerHint) -> Void) {
        guard resolving == nil, !offer.gone else { return }
        error = nil
        #if DEBUG && targetEnvironment(simulator)
            if Self.sample != nil {
                select(Self.hint(offer))
                return
            }
        #endif
        // The address is what SSH is for: where that is announced, so is its port.
        let kind: Offer.Kind = offer.kinds.contains(.ssh) ? .ssh : .moonship
        let service = NetService(domain: offer.domain, type: kind.rawValue, name: offer.name)
        (self.service, resolving, onSelect) = (service, offer.id, select)
        service.delegate = self
        service.resolve(withTimeout: 4)
    }

    /// One announces something, under a name that can be read for what it is.
    func add(_ kind: Offer.Kind, _ name: String, _ domain: String) {
        let found = Offer(name: name, domain: domain, kinds: [kind])
        heard[found.id, default: []].insert(kind)
        if let at = offers.firstIndex(where: { $0.id == found.id }) {
            offers[at].kinds.insert(kind)
        } else if offers.count < 256,
            !name.unicodeScalars.contains(where: {
                CharacterSet.controlCharacters.contains($0) || $0.properties.isBidiControl
            })
        {
            offers.append(found)
        }
        silent = false
    }

    func remove(_ kind: Offer.Kind, _ name: String, _ domain: String) {
        let id = Offer(name: name, domain: domain, kinds: []).id
        heard[id]?.remove(kind)
        guard let at = offers.firstIndex(where: { $0.id == id }) else { return }
        offers[at].kinds.remove(kind)
        if offers[at].gone, resolving == id { leave() }
    }

    func netServiceBrowser(_ browser: NetServiceBrowser, didFind service: NetService, moreComing: Bool) {
        if let kind = Offer.Kind(service) { add(kind, service.name, service.domain) }
    }

    func netServiceBrowser(_ browser: NetServiceBrowser, didRemove service: NetService, moreComing: Bool) {
        if let kind = Offer.Kind(service) { remove(kind, service.name, service.domain) }
    }

    func netServiceBrowser(_ browser: NetServiceBrowser, didNotSearch errorDict: [String: NSNumber]) {
        stop()
        error = String(localized: "This network could not be searched. Allow Moonship the local network in Settings.")
    }

    func netServiceDidResolveAddress(_ sender: NetService) {
        guard sender === service, let kind = Offer.Kind(sender) else { return }
        let (selected, offer) = (onSelect, offers.first { $0.id == resolving })
        let port = kind == .ssh ? sender.port : 22
        let (name, host) = (sender.name, sender.hostName)
        leave()
        guard var address = host, address.lowercased().hasSuffix(".local."),
            Endpoint(host: address, port: port, user: "local").valid
        else { return unresolved() }
        address.removeLast()
        selected?(
            ComputerHint(
                name: name, address: address, port: port, shell: offer?.direct != true, coded: offer?.coded == true))
    }

    func netService(_ sender: NetService, didNotResolve errorDict: [String: NSNumber]) {
        guard sender === service else { return }
        leave()
        unresolved()
    }

    private func unresolved() {
        error = String(localized: "It did not say its address. Try it again, or go back and enter its address.")
    }

    #if DEBUG && targetEnvironment(simulator)
        /// `-MoonshipTestNearby [NAMES]`: computers that are not there, for
        /// pictures and tests, which never look around. NAMES, apart by
        /// commas; `+` before one that runs Moonship and announces SSH too,
        /// `*` before one that runs Moonship alone. None: nothing is found.
        static let names: [Substring]? = {
            let arguments = ProcessInfo.processInfo.arguments
            guard let at = arguments.firstIndex(of: "-MoonshipTestNearby") else { return nil }
            let names = arguments.dropFirst(at + 1).first.flatMap { $0.hasPrefix("-") ? nil : $0 } ?? ""
            return names.split(separator: ",")
        }()

        /// They as this network has them. The lab never looks around.
        static let sample: [Offer]? = {
            guard let names else {
                return ProcessInfo.processInfo.arguments.contains("-MoonshipTestHost") ? [] : nil
            }
            return names.map { name in
                let kinds: Set<Offer.Kind> =
                    name.hasPrefix("+") ? [.moonship, .ssh] : name.hasPrefix("*") ? [.moonship] : [.ssh]
                return Offer(
                    name: name.trimmingCharacters(in: CharacterSet(charactersIn: "+*")), domain: "local.", kinds: kinds)
            }
        }()

        private static func hint(_ offer: Offer) -> ComputerHint {
            let host = offer.name.lowercased().replacingOccurrences(of: " ", with: "-") + ".local"
            return ComputerHint(name: offer.name, address: host, shell: !offer.direct, coded: offer.coded)
        }
    #endif
}

extension Nearby.Offer.Kind {
    init?(_ service: NetService) { self.init(rawValue: service.type) }
}

enum ComputerDirectory {
    /// No host name, peer address or other user text is interpolated into
    /// this command. Only a connection the user chose may supply a list.
    static let readStatus = #"""
        for tool in "$HOME/.local/bin/tailscale" /opt/homebrew/bin/tailscale /usr/local/bin/tailscale /usr/bin/tailscale /Applications/Tailscale.app/Contents/MacOS/Tailscale; do
            if test -x "$tool"; then exec "$tool" status --json; fi
        done
        exit 127
        """#
    #if DEBUG && targetEnvironment(simulator)
        /// The computer of the lab is the Mac it runs on, whose own Tailscale
        /// would tell of a real network: only what the lab put there is asked.
        static let readLabStatus = #"exec "$HOME/.local/bin/tailscale" status --json"#
    #endif

    private static var status: String {
        #if DEBUG && targetEnvironment(simulator)
            if ProcessInfo.processInfo.arguments.contains("-MoonshipTestHost") { return readLabStatus }
        #endif
        return readStatus
    }

    @MainActor static func online(through host: Computer) async throws -> [TailComputer] {
        guard host.canInspectServices else { throw LinkFailure.untrusted }
        let id = host.connectionID
        let peers: [TailComputer]
        if let service = host.ssh, service.active {
            peers = try await parse(service.run(status, limit: 4 << 20, seconds: 7))
        } else {
            (peers, _) = try await host.readPairedService { direct in
                let stream = try await direct.open(.directory)
                defer { stream.close() }
                return try await stream.limited(to: .seconds(6)) { try await stream.message([TailComputer].self) }
            }
        }
        try Task.checkCancellation()
        guard host.connectionID == id, host.canInspectServices, peers.count <= 2048,
            peers.lazy.filter(\.source).prefix(2).count <= 1, peers.allSatisfy(\.valid),
            Set(peers.map(\.id)).count == peers.count
        else { throw LinkFailure.invalid }
        return peers
    }

    @concurrent static func parse(_ data: Data) async throws -> [TailComputer] {
        try TailComputer.online(in: data)
    }
    @concurrent static func load(_ url: URL) async throws -> [TailComputer] {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        guard try url.resourceValues(forKeys: [.fileSizeKey]).fileSize ?? .max <= 4 << 20
        else { throw LinkFailure.overflow }
        let input = try FileHandle(forReadingFrom: url)
        defer { try? input.close() }
        return try TailComputer.online(in: input.read(upToCount: (4 << 20) + 1) ?? Data())
    }
}
