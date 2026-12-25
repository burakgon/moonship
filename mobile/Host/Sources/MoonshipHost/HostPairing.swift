import CryptoKit
import Foundation
import MoonshipLink
import Network
import Observation

extension LinkInvitation {
    /// What the code holds that Moonship's window draws, in bytes.
    static let room = 331

    /// One that can be drawn. Of a long name the code holds the beginning, as
    /// the phone has the whole of it with the first answer; and where even
    /// that is too much, one way to this Mac and not two.
    static func drawable(
        name: String, user: String, host: String, port: UInt16, server: Data, alternate: String?
    ) -> Self {
        func made(_ most: Int, _ alternate: String?) -> Self {
            Self(
                name: name.beginning(of: most), user: user, host: host, port: port, server: server,
                alternate: alternate)
        }
        func fits(_ invitation: Self) -> Bool { (try? invitation.encoded.count).map { $0 <= room } ?? false }
        let ways: [String?] = alternate == nil ? [nil] : [alternate, nil]
        for way in ways {
            for most in [40, 30, 20] {
                let invitation = made(most, way)
                if fits(invitation) { return invitation }
            }
        }
        return made(20, nil)
    }
}

extension String {
    /// Its first letters, whole ones, in at most so many bytes.
    func beginning(of most: Int) -> String {
        var end = startIndex
        while end < endIndex, self[...end].utf8.count <= most { formIndex(after: &end) }
        return self[..<end].trimmingCharacters(in: .whitespacesAndNewlines)
    }
}

/// Short-lived pairing socket. Never shares the terminal listener, even
/// during start-up. Only a local confirmation of a specific pending key
/// can mutate the access list. Closing the window invalidates its nonce.
@MainActor @Observable
final class HostPairing {
    enum Phase: Equatable {
        case idle, preparing
        case scan(LinkInvitation)
        case confirm(String)
        case authorizing, paired, expired, failed
    }

    private(set) var phase = Phase.idle
    /// What the phone says it is that asks, where its app says so; and the
    /// hash of the certificate by which it gets in, once it is connected.
    private(set) var who: LinkInvitation.Who?
    private(set) var phone: Data?
    private let store: HostStore
    private let installation: Data
    @ObservationIgnored private var invitation: LinkInvitation?
    @ObservationIgnored private var listener: NWListener?
    @ObservationIgnored private var attempts = [ObjectIdentifier: DirectStream]()
    @ObservationIgnored private var pending: (DirectStream, LinkInvitation.Request)?
    @ObservationIgnored private var provisional: LinkGrant?
    @ObservationIgnored private var timer: Task<Void, Never>?
    @ObservationIgnored private var delivery: Task<Void, Never>?
    @ObservationIgnored private var generation = UUID()

    init(store: HostStore, installation: Data) {
        self.store = store
        self.installation = installation
    }

    func cancel() { finish(.idle) }
    func expire() { finish(.expired) }

    private func finish(_ next: Phase) {
        generation = UUID()
        timer?.cancel()
        timer = nil
        delivery?.cancel()
        delivery = nil
        listener?.cancel()
        listener = nil
        invitation = nil
        pending = nil
        provisional = nil
        for stream in attempts.values { stream.close() }
        attempts.removeAll()
        if next != .paired { (who, phone) = (nil, nil) }
        phase = next
    }

    func begin(host: String, alternate: String?, name: String, user: String) {
        finish(.preparing)
        let token = generation
        do {
            let identity = try store.identity()
            guard try store.settings().enabled != false, installation.count == 16,
                HostStore.Settings.isUnicast(host)
            else { throw LinkFailure.invalid }
            let parameters = try LinkSecurity.invitation(identity: identity)
            parameters.requiredLocalEndpoint = .hostPort(host: NWEndpoint.Host(host), port: .any)
            let listener = try NWListener(using: parameters)
            self.listener = listener
            listener.newConnectionLimit = 12
            listener.stateUpdateHandler = { [weak self, weak listener] state in
                Task { @MainActor in
                    guard let self, token == self.generation else { return }
                    switch state {
                    case .ready:
                        guard self.phase == .preparing, let port = listener?.port?.rawValue else { return }
                        let invitation = LinkInvitation.drawable(
                            name: name, user: user, host: host, port: port, server: identity.pin, alternate: alternate)
                        do { try invitation.validate() } catch {
                            self.finish(.failed)
                            return
                        }
                        self.invitation = invitation
                        self.phase = .scan(invitation)
                    case .failed, .cancelled:
                        if self.pending == nil { self.finish(.failed) }
                    default: break
                    }
                }
            }
            listener.newConnectionHandler = { [weak self] connection in
                Task { @MainActor in
                    guard let self, token == self.generation else {
                        connection.forceCancel()
                        return
                    }
                    await self.receive(connection, token: token)
                }
            }
            listener.start(queue: DispatchQueue(label: "Moonship invitation", qos: .userInitiated))
            timer = Task { [weak self] in
                do { try await Task.sleep(for: .seconds(7)) } catch { return }
                guard token == self?.generation else { return }
                if self?.phase == .preparing {
                    self?.finish(.failed)
                    return
                }
                do { try await Task.sleep(for: .seconds(113)) } catch { return }
                if token == self?.generation { self?.expire() }
            }
        } catch { finish(.failed) }
    }

    private func receive(_ connection: NWConnection, token: UUID) async {
        guard let invitation, case .scan = phase, attempts.count < 3 else {
            connection.forceCancel()
            return
        }
        let stream = DirectStream(accepting: connection)
        let id = ObjectIdentifier(stream)
        attempts[id] = stream
        do {
            let request = try await invitation.receive(on: stream)
            guard token == generation, case .scan = phase, pending == nil, stream.active else {
                throw LinkFailure.rejected
            }
            pending = (stream, request)
            who = request.who
            for (other, attempt) in attempts where other != id { attempt.close() }
            phase = .confirm(request.code)
            // Continue to observe a cancellation on the phone while the
            // Mac user is reading. No approval survives a disconnect.
            let reply = try? await stream.read(count: 1)
            guard token == generation else { return }
            guard reply == Data([1]), phase == .authorizing, let provisional else {
                finish(.expired)
                return
            }
            do {
                try invitation.validate()
                try store.accept(provisional)
                phone = Data(SHA256.hash(data: provisional.certificate))
                await complete(token, stream)
            } catch { finish(.failed) }
        } catch {
            attempts[id] = nil
            stream.close()
        }
    }

    private func complete(_ token: UUID, _ stream: DirectStream) async {
        // Retain the approved key even if the final confirmation packet
        // is lost. It can be revoked from the same window.
        try? await stream.reply(Data([1]))
        if token == generation { finish(.paired) }
    }

    func approve(code: String) {
        guard phase == .confirm(code), let (stream, request) = pending, request.code == code,
            let invitation, stream.active
        else { return }
        let token = generation
        do {
            try invitation.validate()
            guard try store.identity().pin == invitation.server else { throw LinkFailure.untrusted }
            let grant = try store.grant(request.publicKey, pending: true)
            provisional = grant
            let response = LinkInvitation.Response(grant: grant, installation: installation)
            phase = .authorizing
            listener?.cancel()
            listener = nil
            delivery = Task { [weak self] in
                do {
                    try await stream.limited(to: .seconds(4)) {
                        try await stream.send(LinkMessage.encode(response))
                    }
                } catch {
                    if self?.generation == token { self?.finish(.failed) }
                }
            }
        } catch { finish(.failed) }
    }
}
