import ApplicationServices
import Foundation
import MoonshipLink

/// Direct as this Mac's window has it: whether it runs and on which networks,
/// what of it is kept, and the one code that stands. What it lets a phone do
/// is read from what is kept, each time anew: the command line changes that
/// as well.
@MainActor
final class HostConsole {
    private let store: HostStore
    private let installation: Data
    /// The addresses of this Mac, and those of them that a phone may come by.
    private(set) var local = [HostInterface]()
    private(set) var bound = [String]()
    private(set) var running = false
    /// Another Moonship of this account has the phones.
    private(set) var elsewhere = false
    private(set) var pairing: HostPairing?
    /// The address in the code that stands.
    private(set) var preferredNetwork: String?
    private var interfaces = { HostInterface.available }
    private var task: Task<Void, Never>?
    private var monitor: Task<Void, Never>?
    private var lease: HostLease?
    private var runtime: HostRuntime?
    /// Where what carries the road hands on what is for this window.
    private var road: String?
    private var generation = UUID()

    #if DEBUG
        init(
            preview store: HostStore, interfaces: [HostInterface], bound: [String] = [], installation: Data = Data()
        ) {
            self.store = store
            self.installation = installation
            self.interfaces = { interfaces }
            local = interfaces
            self.bound = bound
            running = !bound.isEmpty
        }
    #endif

    init(store: HostStore, installation: Data) {
        self.store = store
        self.installation = installation
        refresh()
        monitor = Task { [weak self] in
            while !Task.isCancelled {
                do { try await Task.sleep(for: .seconds(2)) } catch { return }
                guard let self else { return }
                refresh()
                resume()
            }
        }
    }

    /// Where it cannot be read, as where it was damaged, Direct is off, and
    /// nothing is told as allowed.
    var saved: HostStore.Settings { (try? store.settings()) ?? .initial }

    /// Changes what is kept, at once: Direct goes by it from the next second
    /// on, and a code that stands goes on standing.
    func change(_ edit: (inout HostStore.Settings) throws -> Void) throws {
        guard !elsewhere else { throw HostRefusal.elsewhere }
        let current = try store.settings()
        var updated = current
        try edit(&updated)
        guard updated != current else { return }
        guard (1...12).contains(updated.addresses.count) else { throw HostRefusal.networks }
        guard updated.port >= 1024 else { throw HostRefusal.port }
        try store.configure(updated, replacing: current)
        endStaleCode()
    }

    /// Off, or on again with what was chosen before. Off is kept also where it
    /// does not run at the moment, as it would begin again by itself.
    func turn(on: Bool) throws {
        if on && running { return }
        guard !elsewhere else { throw HostRefusal.elsewhere }
        guard on else {
            try store.setEnabled(false)
            return shutdown()
        }
        try store.turnOn()
        guard try leases() else { throw HostRefusal.elsewhere }
        try open()
    }

    /// Private addresses are chosen together or one by one, never both.
    func choose(_ address: String, _ yes: Bool, in addresses: inout [String]) {
        addresses.removeAll { $0 == address }
        guard yes else { return }
        let lan = local.filter(\.privateLAN).map(\.address)
        if address == "local" { addresses.removeAll(where: lan.contains) }
        if lan.contains(address) { addresses.removeAll { $0 == "local" } }
        addresses.append(address)
    }

    /// The addresses that are chosen one by one, those at home first.
    var addresses: [HostInterface] {
        local.filter { $0.privateLAN || $0.address == "127.0.0.1" } + local.filter { !$0.privateLAN && !$0.loopback }
    }

    /// A code has a socket of its own. It holds as long as this Mac has the
    /// network it is for and phones may come by that, also while Direct
    /// begins anew, as for another port. Once a phone has read it there is
    /// nothing left that could be stale: it is there, or breaks off.
    func endStaleCode() {
        guard let pairing, let host = preferredNetwork else { return }
        switch pairing.phase {
        case .idle, .preparing, .scan: break
        case .confirm, .authorizing, .paired, .expired, .failed: return
        }
        let tail = local.first { TailComputer.isTailAddress($0.address) }?.address
        if !saved.endpoints(on: local, tailscale: tail).contains(host) { endPairing() }
    }

    func refresh() {
        if running, let saved = try? store.settings(), saved.enabled == false { shutdown() }
        local = interfaces()
        endStaleCode()
    }

    /// Has macOS ask the person. It says nothing of whether it did, nor
    /// whether it would once more: that Moonship had it ask is all that is
    /// known from then on.
    func ask(for access: HostAccess) {
        try? store.asks(for: access)
        switch access {
        case .screens: _ = CGRequestScreenCaptureAccess()
        case .input:
            // kAXTrustedCheckOptionPrompt is imported as a mutable C global.
            let key = "AXTrustedCheckOptionPrompt"
            _ = AXIsProcessTrustedWithOptions([key: true] as CFDictionary)
        }
    }

    func allowed(_ access: HostAccess) -> SettingsReply.Allowed {
        let yes = access == .screens ? CGPreflightScreenCaptureAccess() : AXIsProcessTrusted()
        return yes ? .yes : store.asked().contains(access) ? .asked : .unasked
    }

    /// As it was left. Where that cannot be it is off for now, and whoever
    /// turns it on is told so.
    func launch() {
        _ = try? store.prepare()
        resume()
    }

    /// It is on until a person turns it off: what kept it from beginning, or
    /// ended it, or the other Moonship that had the phones, may be gone by now.
    private func resume() {
        guard !running, let saved = try? store.settings(), (try? leases()) == true, saved.enabled != false
        else { return }
        try? open()
    }

    /// Whether the phones are this Moonship's. One of an account has them, and
    /// keeps them until it ends.
    private func leases() throws -> Bool {
        if lease == nil { lease = try HostLease.acquire(store: store) }
        elsewhere = lease == nil
        return !elsewhere
    }

    private func open() throws {
        guard try store.settings().enabled != false else { throw LinkFailure.rejected }
        _ = try store.identity()
        _ = try TerminalRelay.installed()
        shutdown()
        let token = generation
        let runtime = HostRuntime(store: store, road: road) { [weak self] hosts in
            Task { @MainActor in
                guard let self, token == self.generation else { return }
                if self.bound != hosts {
                    self.bound = hosts
                    self.endStaleCode()
                }
            }
        }
        self.runtime = runtime
        running = true
        task = Task { [weak self] in
            do { try await runtime.serve() } catch {
                guard let self, token == generation, !Task.isCancelled else { return }
                shutdown()
            }
        }
    }

    func listen(at road: String) {
        guard self.road != road else { return }
        self.road = road
        if let runtime { Task { await runtime.listen(at: road) } }
    }

    func shutdown() {
        endPairing()
        generation = UUID()
        task?.cancel()
        task = nil
        if let runtime { Task { await runtime.stop() } }
        runtime = nil
        bound = []
        running = false
    }

    var networks: [String] {
        bound.filter { ip in !local.contains(where: { $0.loopback && $0.address == ip }) }.sorted { a, b in
            let aLocal = local.contains { $0.privateLAN && $0.address == a }
            let bLocal = local.contains { $0.privateLAN && $0.address == b }
            return aLocal == bLocal ? a < b : aLocal
        }
    }

    func kind(of host: String) -> NetworkReply.Kind {
        if local.contains(where: { $0.privateLAN && $0.address == host }) { return .local }
        return TailComputer.isTailAddress(host) ? .tailscale : .other
    }

    func beginPairing(on address: String? = nil) {
        guard running, installation.count == 16, let host = address ?? networks.first,
            networks.contains(host)
        else { return }
        endPairing()
        preferredNetwork = host
        let controller = HostPairing(store: store, installation: installation)
        pairing = controller
        // Include only an explicitly enabled Tailscale/LAN counterpart.
        let tail = saved.addresses.contains("tailscale")
        let alternate = networks.first { candidate in
            guard candidate != host, tail else { return false }
            let lan = local.filter(\.privateLAN).map(\.address)
            return (lan.contains(host) && TailComputer.isTailAddress(candidate))
                || (TailComputer.isTailAddress(host) && lan.contains(candidate))
        }
        controller.begin(
            host: host, alternate: alternate, name: Host.current().localizedName ?? host, user: NSUserName())
    }

    func endPairing() {
        pairing?.cancel()
        pairing = nil
    }
}
