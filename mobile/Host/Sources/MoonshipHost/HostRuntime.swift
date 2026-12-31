import Foundation
import MoonshipLink

extension HostStore.Settings {
    func allows(_ channel: LinkChannel) -> Bool {
        guard enabled != false else { return false }
        switch channel {
        // Which computers a phone reaches through this Mac is not for all
        // phones alike: it stands in what Moonship keeps of each.
        case .terminal, .resume, .latency, .files, .network, .through, .devices: return true
        case .servers, .browser, .reach: return opensPages
        // An older phone asks for it.
        case .openLink: return false
        case .directory: return directory
        case .displays, .video: return screens
        case .input: return input && screens
        }
    }
}

actor HostRuntime {
    private let media = MediaHub()
    private let store: HostStore
    private var current: HostStore.Settings?
    private var listeners = [String: LinkListener]()
    /// Where what carries the road hands on what is for the window, and what
    /// listens there.
    private var road: String?
    private var handedOn: LinkListener?
    private var lastAddresses: Set<String> = []
    private var tailAddress: String?
    private var nextCheck = ContinuousClock.now
    private var stopped = false
    private let status: @Sendable ([String]) -> Void

    init(store: HostStore, road: String? = nil, status: @escaping @Sendable ([String]) -> Void = { _ in }) {
        self.store = store
        self.road = road
        self.status = status
    }

    func listen(at road: String) { self.road = road }

    func stop() {
        stopped = true
        closeAll()
    }

    private func closeAll() {
        for listener in listeners.values { listener.stop() }
        listeners.removeAll()
        handedOn?.stop()
        handedOn = nil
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
        let interfaces = HostInterface.available
        let available = Set(interfaces.map(\.address))
        if settings != current {
            if settings.enabled == false || settings.port != current?.port || settings.advertise != current?.advertise {
                closeAll()
            }
            if settings.screens, current?.screens != true {
                Task.detached(priority: .utility) { await LiveEncoder.prepare() }
            }
            nextCheck = .now
            current = settings
        }
        guard settings.enabled != false else { return }
        await takeHandedOn(settings)
        if settings.addresses.contains("tailscale"), lastAddresses != available || nextCheck <= .now {
            tailAddress = await Tailscale.address()
            lastAddresses = available
            nextCheck = .now + .seconds(tailAddress == nil ? 8 : 90)
        }
        let wanted = settings.endpoints(on: interfaces, tailscale: tailAddress)
        for (address, listener) in listeners {
            if !wanted.contains(address) || listener.stopped {
                listener.stop()
                listeners[address] = nil
            } else {
                listener.revalidate(settings: settings)
            }
        }
        for address in wanted.sorted() where listeners[address] == nil {
            guard !Task.isCancelled, !stopped else { return }
            let store = store
            let media = media
            // Tailscale may be enabled after a listener was bound by IP.
            // Use the last validated address at connection time.
            let listener = try LinkListener(
                store: store, address: address, port: settings.port,
                advertise: settings.advertise
                    && interfaces.contains { $0.address == address && $0.privateLAN }
            ) { [weak self] channel, stream, pin in
                let tail = await self?.tailAddress
                let effective = try store.settings()
                guard effective.enabled != false, effective.port == settings.port,
                    effective.endpoints(on: HostInterface.available, tailscale: tail).contains(address)
                else { throw LinkFailure.rejected }
                guard effective.allows(channel) else {
                    try await stream.reply(Data([0]))
                    return
                }
                if channel == .video || channel == .displays || channel == .input {
                    try await media.handle(channel, stream: stream, pin: pin, settings: effective)
                } else {
                    try await Self.handle(channel, stream: stream, pin: pin, settings: effective)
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

    /// Of the road only the screens are for this process: all else is done by
    /// what carries it.
    private func takeHandedOn(_ settings: HostStore.Settings) async {
        if let handedOn, !handedOn.stopped { return handedOn.revalidate(settings: settings) }
        handedOn = nil
        guard let road else { return }
        let store = store
        let media = media
        let listener = try? LinkListener(store: store, path: road) { channel, stream, pin in
            let effective = try store.settings()
            guard [.displays, .video, .input].contains(channel), effective.allows(channel) else {
                try await stream.reply(Data([0]))
                return
            }
            try await media.handle(channel, stream: stream, pin: pin, settings: effective)
        }
        guard let listener, (try? await listener.start()) != nil else { return }
        guard !stopped, !Task.isCancelled, handedOn == nil else { return listener.stop() }
        handedOn = listener
    }

    private static func handle(
        _ channel: LinkChannel, stream: DirectStream, pin: Data,
        settings: HostStore.Settings
    ) async throws {
        switch channel {
        case .terminal, .resume:
            try await TerminalRelay.installed().serving(pin).serve(stream, resume: channel == .resume)
        case .files:
            try await TerminalRelay.installed().files(stream)
        case .network:
            try await TerminalRelay.installed().serving(pin).network(stream)
        case .through:
            try await TerminalRelay.installed().serving(pin).through(stream)
        case .devices:
            try await TerminalRelay.installed().devices(stream)
        case .latency:
            try await stream.confirm()
            while !Task.isCancelled {
                let packet = try await stream.read(count: 8)
                try await stream.send(packet)
            }
        case .servers where settings.web == true:
            try await stream.confirm()
            try await stream.reply(LinkMessage.encode(await WebApps.list()))
        case .browser where settings.opensPages:
            try await WebApps.open(stream)
        case .reach where settings.opensPages:
            try await WebApps.reach(stream)
        case .directory where settings.directory:
            try await stream.confirm()
            try await stream.reply(LinkMessage.encode(await Tailscale.online()))
        default:
            try await stream.reply(Data([0]))
        }
    }
}
