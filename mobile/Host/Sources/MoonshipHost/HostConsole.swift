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
    @ObservationIgnored private var runtime: HostRuntime?
    @ObservationIgnored private var generation = UUID()
    @ObservationIgnored var stateChanged: (() -> Void)?

    #if DEBUG
        init(preview store: HostStore, interfaces: [HostInterface]) {
            self.store = store
            local = interfaces
            available = true
            members = (try? store.members()) ?? []
        }
    #endif

    init(store: HostStore) {
        self.store = store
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
            screens: screens, input: screens && input, directory: directory, web: web, links: links)
    }

    var partial: Bool { bound.count < addresses.count }
    var canStart: Bool { available && !addresses.isEmpty && addresses.count <= 12 && (1024...65535).contains(port) }
    var localSelected: Bool { local.contains(where: { $0.privateLAN && addresses.contains($0.address) }) }
    var extraAddresses: [String] {
        addresses.filter { item in
            item != "tailscale" && !local.contains(where: { $0.address == item })
        }.sorted()
    }
    var other: [HostInterface] { local.filter { !$0.privateLAN && !$0.loopback } }
    var options: [HostInterface] { local.filter { $0.privateLAN || $0.address == "127.0.0.1" } }

    func refresh() {
        if running, let saved = try? store.settings() { apply(saved) }
        let current = HostInterface.available
        if local != current { local = current }
        available = (try? TerminalRelay.installed()) != nil
        let grants = (try? store.members()) ?? []
        if members.map(\.pin) != grants.map(\.pin) { members = grants }
        if screens { permitted = CGPreflightScreenCaptureAccess() }
        if input { accessible = AXIsProcessTrusted() }
    }

    func askForScreen() {
        _ = CGRequestScreenCaptureAccess()
        refresh()
    }
    func askForControl() {
        // kAXTrustedCheckOptionPrompt is imported as a mutable C global.
        let key = "AXTrustedCheckOptionPrompt"
        _ = AXIsProcessTrustedWithOptions([key: true] as CFDictionary)
        refresh()
    }

    func start() {
        guard canStart else { return }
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
        stop()
        applied = nil
        apply(saved)
        let token = generation
        let runtime = HostRuntime(store: store) { [weak self] hosts in
            Task { @MainActor in
                guard let self, token == self.generation else { return }
                if self.bound != hosts {
                    self.bound = hosts
                    self.stateChanged?()
                }
            }
        }
        self.runtime = runtime
        running = true
        stateChanged?()
        task = Task { [weak self] in
            do { try await runtime.serve() } catch {
                guard let self, token == generation, !Task.isCancelled else { return }
                failure = true
                stop()
            }
        }
    }

    func stop() {
        if running, let saved = try? store.settings() { apply(saved) }
        generation = UUID()
        task?.cancel()
        task = nil
        if let runtime { Task { await runtime.stop() } }
        runtime = nil
        bound = []
        running = false
        stateChanged?()
    }

    func forget(_ member: HostStore.Member) {
        do {
            try store.revoke(member.pin)
            refresh()
        } catch { failure = true }
    }

    func set(_ address: String, _ enabled: Bool) {
        if enabled { addresses.insert(address) } else { addresses.remove(address) }
    }
}

@MainActor
final class HostApplication: NSObject, NSApplicationDelegate {
    private let manager: HostConsole
    private let autostart: Bool
    private var item: NSStatusItem?
    private var window: NSWindow?
    private init(_ manager: HostConsole, autostart: Bool) {
        self.manager = manager
        self.autostart = autostart
    }
    static func run(_ store: HostStore, autostart: Bool) {
        let app = NSApplication.shared
        let delegate = HostApplication(HostConsole(store: store), autostart: autostart)
        app.setActivationPolicy(.accessory)
        app.delegate = delegate
        withExtendedLifetime(delegate) { app.run() }
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        self.item = item
        item.button?.target = self
        item.button?.action = #selector(show)
        manager.stateChanged = { [weak self] in self?.updateItem() }
        if autostart {
            do { try manager.open() } catch { manager.failure = true }
        }
        updateItem()
        if !autostart || manager.failure { show() }
    }

    private func updateItem() {
        let icon = manager.bound.isEmpty ? "bolt.horizontal.circle" : "bolt.horizontal.circle.fill"
        item?.button?.image = NSImage(systemSymbolName: icon, accessibilityDescription: "Moonship Direct")
        item?.button?.toolTip =
            manager.running ? String(localized: "Moonship Direct is on") : String(localized: "Moonship Direct is off")
    }

    @objc private func show() {
        if window == nil {
            let view = NSHostingView(rootView: HostSettings(console: manager))
            let panel = NSWindow(
                contentRect: NSRect(x: 0, y: 0, width: 512, height: 668),
                styleMask: [.titled, .closable, .resizable, .miniaturizable], backing: .buffered, defer: false)
            panel.title = "Moonship Direct"
            panel.contentView = view
            panel.isReleasedWhenClosed = false
            panel.center()
            window = panel
        }
        NSApp.activate(ignoringOtherApps: true)
        window?.makeKeyAndOrderFront(nil)
    }
    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        show()
        return true
    }
    func applicationWillTerminate(_ notification: Notification) { manager.stop() }
}
