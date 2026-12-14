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

/// Only use Bonjour advertisements. Resolving a row fills in an address
/// and port. Never start a login or probe a range of local addresses.
@MainActor @Observable
final class Nearby: NSObject, @preconcurrency NetServiceBrowserDelegate, @preconcurrency NetServiceDelegate {
    struct Offer: Identifiable {
        let name, kind, domain: String
        var id: String { [name, kind, domain].joined(separator: "\0") }
        var direct: Bool { kind.hasPrefix("_moonship.") }
        init(_ service: NetService) {
            name = service.name
            kind = service.type
            domain = service.domain
        }
    }
    private(set) var offers = [Offer]()
    private(set) var busy = false
    private(set) var resolving: String?
    var error: String?
    @ObservationIgnored private var browsers = [NetServiceBrowser]()
    @ObservationIgnored private var services = [String: NetService]()
    @ObservationIgnored private var onSelect: ((ComputerHint) -> Void)?

    func start(forScreen: Bool = false) {
        stop()
        error = nil
        busy = true
        for type in forScreen ? ["_rfb._tcp."] : ["_moonship._udp.", "_ssh._tcp."] {
            let browser = NetServiceBrowser()
            browser.delegate = self
            browsers.append(browser)
            browser.searchForServices(ofType: type, inDomain: "local.")
        }
    }

    func stop() {
        for browser in browsers {
            browser.delegate = nil
            browser.stop()
        }
        browsers.removeAll()
        for service in services.values {
            service.delegate = nil
            service.stop()
        }
        services.removeAll()
        offers.removeAll()
        resolving = nil
        onSelect = nil
        busy = false
    }

    func resolve(_ offer: Offer, select: @escaping (ComputerHint) -> Void) {
        guard resolving == nil, let service = services[offer.id] else { return }
        error = nil
        resolving = offer.id
        onSelect = select
        service.delegate = self
        service.resolve(withTimeout: 4)
    }

    func netServiceBrowser(_ browser: NetServiceBrowser, didFind service: NetService, moreComing: Bool) {
        let offer = Offer(service)
        guard services.count < 256, services[offer.id] == nil,
            !offer.name.unicodeScalars.contains(where: {
                CharacterSet.controlCharacters.contains($0) || $0.properties.isBidiControl
            })
        else { return }
        services[offer.id] = service
        offers.append(offer)
        offers.sort { a, b in
            a.direct == b.direct ? a.name.localizedStandardCompare(b.name) == .orderedAscending : a.direct
        }
    }

    func netServiceBrowser(_ browser: NetServiceBrowser, didRemove service: NetService, moreComing: Bool) {
        let id = Offer(service).id
        if resolving == id {
            resolving = nil
            onSelect = nil
        }
        services[id]?.delegate = nil
        services[id]?.stop()
        services[id] = nil
        offers.removeAll { $0.id == id }
    }

    func netServiceBrowser(_ browser: NetServiceBrowser, didNotSearch errorDict: [String: NSNumber]) {
        error = String(
            localized: "Local discovery is unavailable. Check Local Network access in Settings, or enter an address.")
        stop()
    }

    func netServiceDidResolveAddress(_ sender: NetService) {
        let offer = Offer(sender)
        guard offer.id == resolving else { return }
        let selected = onSelect
        resolving = nil
        onSelect = nil
        sender.delegate = nil
        defer { sender.stop() }
        let port = offer.direct ? 22 : sender.port
        guard var address = sender.hostName, address.lowercased().hasSuffix(".local."),
            Endpoint(host: address, port: port, user: "local").valid
        else {
            error = String(localized: "Couldn’t resolve this address. Try again or add it manually.")
            return
        }
        address.removeLast()
        selected?(ComputerHint(name: offer.name, address: address, port: port, shell: !offer.direct))
    }

    func netService(_ sender: NetService, didNotResolve errorDict: [String: NSNumber]) {
        guard Offer(sender).id == resolving else { return }
        resolving = nil
        onSelect = nil
        sender.delegate = nil
        sender.stop()
        error = String(localized: "Couldn’t resolve this address. Try again or add it manually.")
    }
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

    @MainActor static func online(through host: Computer) async throws -> [TailComputer] {
        guard host.canInspectServices else { throw LinkFailure.untrusted }
        let id = host.connectionID
        let peers: [TailComputer]
        if let service = host.ssh, service.active {
            let status = try await service.run(readStatus, limit: 4 << 20, seconds: 7)
            peers = try await parse(status)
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
