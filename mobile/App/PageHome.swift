import Foundation
import MoonshipBridge
import MoonshipLink
import WebKit

/// What all pages of a computer's browser share: the way by which they load,
/// which goes out from that computer, and what they keep on this phone, such
/// as sign-ins: one set for each computer, apart from every other one's and
/// from the phone's own browser.
@MainActor
final class PageHome {
    let road: PageRoad
    let store: WKWebsiteDataStore
    /// The other servers that run on the computer.
    private let servers: @MainActor () async -> [DevelopmentServer]
    /// The port that the store goes by now.
    private var stands: UInt16?
    private var pages = 0
    private var asked: ContinuousClock.Instant?

    init(
        store: WKWebsiteDataStore, road: PageRoad, servers: @escaping @MainActor () async -> [DevelopmentServer] = { [] }
    ) {
        self.store = store
        self.road = road
        self.servers = servers
        road.moved = { [weak self] in Task { try? await self?.open() } }
    }

    /// The way stands, and the store goes by it.
    private func open() async throws {
        let door = try await road.door()
        guard stands != door.port else { return }
        store.proxyConfigurations = [door.proxy]
        stands = door.port
    }

    /// Where a web view asks for an address as it is on the computer. Nothing
    /// is asked for before the way there stands: it would go over this phone.
    ///
    /// By its door a web view asks for every address but those of the phone
    /// itself, which on the computer are the computer's own: for these there
    /// is a port here that leads to the one there.
    func leads(_ url: URL) async throws -> URL {
        try await open()
        guard let own = Site.own(url) else { return url }
        let port = try await road.port(own)
        leadToTheOthers()
        return Site.at(port, url)
    }

    /// Where a web view goes that is on its way to an address: on to it, where
    /// it leads to the computer as it stands.
    func leadsOn(_ url: URL) async throws -> URL {
        if let own = Site.own(url), road.own(own.port) != nil { return url }
        return try await leads(url)
    }

    /// An address of a web view as it is on the computer.
    func shown(_ url: URL) -> URL {
        guard let port = Site.own(url).flatMap({ road.own($0.port) })?.port else { return url }
        return Site.at(port, url)
    }

    /// Whether a web view gets this address from the computer as it stands.
    func has(_ url: URL) -> Bool { Site.own(url).map { road.own($0.port) != nil } ?? (stands != nil) }

    /// Why an address did not come from the computer, where that is known.
    func trouble(at url: URL) -> PageTrouble? {
        let port = UInt16(exactly: url.port ?? (url.scheme?.lowercased() == "https" ? 443 : 80)) ?? 0
        return road.trouble(Site.own(url) == nil ? url.host() ?? "" : "localhost", port)
    }

    /// A page of the computer asks its other servers by the addresses that
    /// they have there: these lead there too, where their ports are free here.
    private func leadToTheOthers() {
        guard asked.map({ $0.duration(to: .now) > .seconds(10) }) ?? true else { return }
        asked = .now
        Task {
            for server in await servers().prefix(32) {
                _ = try? await road.port(OwnPort(server.port, ipv6: server.ipv6), exactly: true)
            }
        }
    }

    /// A page is there, and after the last one the way is closed.
    func opened() { pages += 1 }
    func closed() {
        pages -= 1
        if pages <= 0 { close() }
    }

    func close() {
        road.close()
        (stands, asked) = (nil, nil)
    }

    /// Everything that its pages keep here goes: the sign-ins too.
    func clear() async {
        await store.removeData(ofTypes: WKWebsiteDataStore.allWebsiteDataTypes(), modifiedSince: .distantPast)
    }
}

extension Computer {
    /// The words of a page, or of a link, that did not come from this
    /// computer: what is wrong, and what helps.
    func says(_ trouble: PageTrouble, at place: String, name: (Computer) -> String) -> String {
        let own = name(self)
        switch trouble {
        case .away: return String(localized: "\(own) is not connected.")
        case .older:
            // Where another computer leads there it is that one's Moonship.
            return String(localized: "Update Moonship on \(hop.map(name) ?? own) to open pages through it.")
        case .refused:
            return String(
                localized: "\(own) does not let this phone open web pages. Allow it there in Settings › Computers and Phones.")
        case .closed: return String(localized: "SSH on \(own) lets no web pages through.")
        case .unknown: return String(localized: "\(own) can’t find \(place).")
        case .silent:
            return Site.isLocal(place.split(separator: ":").first.map(String.init) ?? place)
                ? String(localized: "\(place) did not answer.") : String(localized: "\(place) does not answer \(own).")
        case .said(let words): return words.isEmpty ? String(localized: "\(place) did not answer.") : words
        }
    }

    /// The way to it that its pages load by now. One that is being connected
    /// has a while to be there.
    func pageWay() async throws -> PageWay {
        let limit = ContinuousClock.now + .seconds(20)
        while true {
            if online && !checking {
                if directDestination?.byRoad != true, let ssh, ssh.active { return .itself(.ssh(ssh)) }
                if let crossing { return .through(crossing.way) }
                if let directDestination {
                    return .itself(.direct(host: directDestination.host, ticket: directDestination.ticket))
                }
            }
            switch state {
            case .online, .dialing, .suspended: break
            case .idle, .login, .verify, .stopped, .replaced: throw PageTrouble.away
            }
            guard .now < limit else { throw PageTrouble.away }
            try await Task.sleep(for: .milliseconds(100))
        }
    }

    /// Whether the Moonship of a Mac that is reached directly opens pages of
    /// other places for a phone. One that does not say is asked for them.
    func reachesPages() async -> Bool {
        #if DEBUG && targetEnvironment(simulator)
            if ProcessInfo.processInfo.arguments.contains("-MoonshipTestHost") { return true }
        #endif
        if let reaching, reaching.connection == connectionID { return reaching.able }
        let connection = connectionID
        guard let version = await coreVersion() else { return true }
        let able = !ComputerVersion.older(version, than: "0.46.0")
        reaching = (connection, able)
        return able
    }

    func makePageHome() -> PageHome {
        PageHome(
            store: WKWebsiteDataStore(forIdentifier: id),
            road: PageRoad(
                seed: id,
                way: { [weak self] in
                    guard let self else { throw PageTrouble.away }
                    return try await pageWay()
                }, reaches: { [weak self] in await self?.reachesPages() ?? false }),
            servers: { [weak self] in
                guard let self else { return [] }
                return (try? await AppInventory.servers(self).rows) ?? []
            })
    }

    /// Its browser begins anew: no page is open, and none knows the person.
    func clearPages() {
        for browser in browsers { browser.reset() }
        Task { await pageHome.clear() }
    }

    /// Nothing that its pages kept stays on this phone.
    static func forgetPages(of id: UUID) {
        Task {
            await WKWebsiteDataStore(forIdentifier: id).removeData(
                ofTypes: WKWebsiteDataStore.allWebsiteDataTypes(), modifiedSince: .distantPast)
            // The system lets go of it once no page has it any more.
            try? await Task.sleep(for: .seconds(2))
            try? await WKWebsiteDataStore.remove(forIdentifier: id)
        }
    }
}
