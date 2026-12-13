import Foundation
import MoonshipLink

actor HostRuntime {
    private let media = MediaHub()
    private let store: HostStore
    private var current: HostStore.Settings?
    private var listeners = [String: LinkListener]()
    private var lastAddresses: Set<String> = []
    private var tailAddress: String?
    private var nextCheck = ContinuousClock.now
    private var stopped = false
    private let status: @Sendable ([String]) -> Void

    init(store: HostStore, status: @escaping @Sendable ([String]) -> Void = { _ in }) {
        self.store = store
        self.status = status
    }

    func stop() {
        stopped = true
        closeAll()
    }

    private func closeAll() {
        for listener in listeners.values { listener.stop() }
        listeners.removeAll()
        status([])
    }

    func serve() async throws {
        _ = try store.settings()
        _ = try store.identity()
        guard getuid() != 0 else { throw LinkFailure.rejected }
        defer { closeAll() }
        while !Task.isCancelled && !stopped {
            do {
                try await synchronize()
            } catch {
                closeAll()
            }
            try await Task.sleep(for: .seconds(1))
        }
    }

    func synchronize() async throws {
        let settings = try store.settings()
        let available = Set(HostInterface.available.map(\.address))
        if settings != current {
            closeAll()
            if settings.screens, current?.screens != true {
                Task.detached(priority: .utility) { await LiveEncoder.prepare() }
            }
            nextCheck = .now
            current = settings
        }
        if settings.addresses.contains("tailscale"), lastAddresses != available || nextCheck <= .now {
            tailAddress = await Tailscale.address()
            lastAddresses = available
            nextCheck = .now + .seconds(tailAddress == nil ? 8 : 90)
        }
        let requested = Set(settings.addresses.compactMap { $0 == "tailscale" ? tailAddress : $0 })
        let wanted = requested.intersection(available)
        for (address, listener) in listeners {
            if !wanted.contains(address) || listener.stopped {
                listener.stop()
                listeners[address] = nil
            } else {
                listener.revalidate()
            }
        }
        for address in wanted.sorted() where listeners[address] == nil {
            guard !Task.isCancelled, !stopped else { return }
            let store = store
            let media = media
            let listener = try LinkListener(
                store: store, address: address, port: settings.port,
                advertise: settings.advertise
                    && HostInterface.available.contains { $0.address == address && $0.privateLAN }
            ) { channel, stream, pin in
                guard try store.settings() == settings else { throw LinkFailure.rejected }
                if channel == .video || channel == .displays || channel == .input {
                    try await media.handle(channel, stream: stream, pin: pin, settings: settings)
                } else {
                    try await Self.handle(channel, stream: stream, pin: pin, settings: settings)
                }
            }
            do {
                let port = try await listener.start()
                guard !stopped, !Task.isCancelled, port == settings.port else {
                    listener.stop()
                    return
                }
                listeners[address] = listener
            } catch { listener.stop() }
        }
        status(listeners.keys.sorted())
    }

    private static func handle(
        _ channel: LinkChannel, stream: DirectStream, pin: Data,
        settings: HostStore.Settings
    ) async throws {
        switch channel {
        case .terminal, .resume:
            try await TerminalRelay.installed().serve(stream, resume: channel == .resume)
        case .latency:
            try await stream.confirm()
            while !Task.isCancelled {
                let packet = try await stream.read(count: 8)
                try await stream.send(packet)
            }
        case .servers where settings.web == true:
            try await stream.confirm()
            try await stream.reply(LinkMessage.encode(await WebApps.list()))
        case .openLink where settings.links == true:
            try await WebApps.launch(stream, using: WebApps.openPage)
        case .browser where settings.web == true:
            try await WebApps.open(stream)
        case .directory where settings.directory:
            try await stream.confirm()
            try await stream.reply(LinkMessage.encode(await Tailscale.online()))
        default:
            try await stream.reply(Data([0]))
        }
    }
}
