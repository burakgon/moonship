import AppKit
import ApplicationServices
import Foundation
import MoonshipLink
import Observation
import SwiftUI

@MainActor @Observable
final class HostConsole {
    private let store: HostStore
    private(set) var local = [HostInterface]()
    private(set) var members = [HostStore.Member]()
    private(set) var bound = [String]()
    private(set) var running = false
    private(set) var permitted = false
    private(set) var accessible = false
    private(set) var available = false
    var addresses = Set<String>()
    var port = 47761
    var advertise = false
    var screens = false
    var input = false
    var directory = false
    var web = false
    var links = false
    var failure = false
    @ObservationIgnored private var task: Task<Void, Never>?
    @ObservationIgnored private var monitor: Task<Void, Never>?
    @ObservationIgnored private var installation = Data()
    @ObservationIgnored private var lease: HostLease?
    private(set) var pairing: HostPairing?
    var preferredNetwork: String?
    var anotherWindow = false
    @ObservationIgnored private var runtime: HostRuntime?
    @ObservationIgnored private var generation = UUID()
    /// The networks this Mac is on now.
    @ObservationIgnored private var interfaces = { HostInterface.available }

    #if DEBUG
        init(
            preview store: HostStore, interfaces: [HostInterface], bound: [String] = [], pairing: HostPairing? = nil,
            installation: Data = Data()
        ) {
            self.store = store
            self.installation = installation
            self.interfaces = { interfaces }
            local = interfaces
            available = true
            self.bound = bound
            self.running = !bound.isEmpty
            self.pairing = pairing
            self.preferredNetwork = bound.first
            members = (try? store.members()) ?? []
        }
    #endif

    init(store: HostStore, installation: Data = Data()) {
        self.store = store
        self.installation = installation
        if let saved = try? store.settings() { apply(saved) }
        refresh()
        monitor = Task { [weak self] in
            while !Task.isCancelled {
                do { try await Task.sleep(for: .seconds(2)) } catch { return }
                guard let self else { return }
                refresh()
            }
        }
    }

    // The local command line may update permissions while the service
    // is on. Reflect its last committed settings, including revoked access.
    // Once stopped, preserve changes being edited in the settings window.
    @ObservationIgnored private var applied: HostStore.Settings?
    func apply(_ saved: HostStore.Settings) {
        guard applied != saved else { return }
        applied = saved
        addresses = Set(saved.addresses)
        port = Int(saved.port)
        advertise = saved.advertise
        screens = saved.screens
        input = saved.input
        directory = saved.directory
        web = saved.web == true
        links = saved.links == true
    }

    private var settings: HostStore.Settings {
        .init(
            addresses: addresses.sorted(), port: UInt16(clamping: port), advertise: advertise && localSelected,
            screens: screens, input: screens && input, directory: directory, web: web, links: links, enabled: true)
    }

    /// As they are kept, whatever is being edited.
    var saved: HostStore.Settings { (try? store.settings()) ?? applied ?? settings }

    /// Changes what is kept, at once: Direct goes by it from the next second
    /// on, and a code that stands goes on standing.
    func change(_ edit: (inout HostStore.Settings) throws -> Void) throws {
        guard !anotherWindow else { throw HostRefusal.elsewhere }
        let current = try store.settings()
        var updated = current
        try edit(&updated)
        guard updated != current else { return }
        guard (1...12).contains(updated.addresses.count) else { throw HostRefusal.networks }
        guard updated.port >= 1024 else { throw HostRefusal.port }
        try store.configure(updated, replacing: current)
        apply(updated)
        endStaleCode()
    }

    /// Off, or on again with what was chosen before.
    func turn(on: Bool) throws {
        guard on != running else { return }
        guard !anotherWindow else { throw HostRefusal.elsewhere }
        try store.setEnabled(on)
        if on { try open() } else { shutdown() }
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

    var hasEdits: Bool {
        guard let applied, running else { return false }
        var saved = applied
        saved.addresses.sort()
        saved.enabled = true
        saved.web = saved.web == true
        saved.links = saved.links == true
        return settings != saved
    }

    func saveEdits() {
        guard running, hasEdits, canStart, let applied else { return }
        do {
            let updated = settings
            try store.configure(updated, replacing: applied)
            apply(updated)
            endPairing()
        } catch {
            if let saved = try? store.settings() { apply(saved) }
            failure = true
        }
    }

    func discardEdits() {
        if let saved = applied {
            applied = nil
            apply(saved)
        }
    }

    var partial: Bool {
        if bound.isEmpty { return true }
        return addresses.contains { address in
            switch address {
            case "local": !local.contains { $0.privateLAN && bound.contains($0.address) }
            case "tailscale": !bound.contains(where: TailComputer.isTailAddress)
            default: !bound.contains(address)
            }
        }
    }
    var canStart: Bool { available && !addresses.isEmpty && addresses.count <= 12 && (1024...65535).contains(port) }
    var localSelected: Bool {
        addresses.contains("local") || local.contains(where: { $0.privateLAN && addresses.contains($0.address) })
    }
    var extraAddresses: [String] {
        addresses.filter { item in
            item != "tailscale" && item != "local" && !local.contains(where: { $0.address == item })
        }.sorted()
    }
    var other: [HostInterface] { local.filter { !$0.privateLAN && !$0.loopback } }
    var options: [HostInterface] { local.filter { $0.privateLAN || $0.address == "127.0.0.1" } }

    func refresh() {
        if running, let saved = try? store.settings() {
            apply(saved)
            if saved.enabled == false { shutdown() }
        }
        let current = interfaces()
        if local != current { local = current }
        available = (try? TerminalRelay.installed()) != nil
        if anotherWindow && !running { launch() }
        let grants = (try? store.members()) ?? []
        if members.map(\.pin) != grants.map(\.pin) { members = grants }
        if screens { permitted = CGPreflightScreenCaptureAccess() }
        if input { accessible = AXIsProcessTrusted() }
        endStaleCode()
    }

    func askForScreen() { ask(for: .screens) }
    func askForControl() { ask(for: .input) }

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
        refresh()
    }

    func allowed(_ access: HostAccess) -> SettingsReply.Allowed {
        let yes = access == .screens ? CGPreflightScreenCaptureAccess() : AXIsProcessTrusted()
        return yes ? .yes : store.asked().contains(access) ? .asked : .unasked
    }

    func launch() {
        do {
            let saved = try store.prepare()
            if lease == nil { lease = try HostLease.acquire(store: store) }
            anotherWindow = lease == nil
            guard lease != nil else { return }
            apply(saved)
            if saved.enabled != false { try open() }
        } catch { failure = true }
    }

    func start() {
        guard canStart, !anotherWindow else { return }
        do {
            let value = settings
            try store.configure(value)
            try open()
        } catch { failure = true }
    }

    func open() throws {
        let saved = try store.settings()
        _ = try store.identity()
        _ = try TerminalRelay.installed()
        guard saved.enabled != false else { throw LinkFailure.rejected }
        shutdown()
        applied = nil
        apply(saved)
        let token = generation
        let runtime = HostRuntime(store: store) { [weak self] hosts in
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
                failure = true
                shutdown()
            }
        }
    }

    func stop() {
        do { try store.setEnabled(false) } catch { failure = true }
        shutdown()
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

    func networkName(_ host: String) -> String {
        if local.contains(where: { $0.privateLAN && $0.address == host }) { return String(localized: "Local network") }
        if TailComputer.isTailAddress(host) && addresses.contains("tailscale") { return "Tailscale" }
        return local.first(where: { $0.address == host })?.name ?? String(localized: "Network")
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
        let alternate = networks.first { candidate in
            guard candidate != host, addresses.contains("tailscale") else { return false }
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

    func forget(_ member: HostStore.Member) {
        do {
            try store.revoke(member.pin)
            refresh()
        } catch { failure = true }
    }

    func set(_ address: String, _ enabled: Bool) {
        if enabled {
            if address == "local" {
                addresses.subtract(local.filter(\.privateLAN).map(\.address))
            } else if local.contains(where: { $0.privateLAN && $0.address == address }) {
                addresses.remove("local")
            }
            addresses.insert(address)
        } else {
            addresses.remove(address)
        }
    }
}
