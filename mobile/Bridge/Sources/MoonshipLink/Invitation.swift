import CryptoKit
import Foundation
import Network

/// A short-lived, single-address invitation. Possession alone never
/// authorizes the phone. The Mac confirms the code for the signed key.
public struct LinkInvitation: Codable, Equatable, Sendable {
    public let version: Int
    public let name: String
    public let user: String
    public let host: String
    public let port: UInt16
    public let server: Data
    public let nonce: Data
    public let expires: Int64
    public let alternate: String?

    public init(name: String, user: String, host: String, port: UInt16, server: Data, alternate: String? = nil) {
        version = 2
        self.name = name
        self.user = user
        self.host = host
        self.port = port
        self.server = server
        self.alternate = alternate
        nonce = SymmetricKey(size: .bits256).withUnsafeBytes { Data($0) }
        expires = Int64(Date().timeIntervalSince1970) + 120
    }

    public func validate(now: Date = Date()) throws {
        func safe(_ value: String) -> Bool {
            !value.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && value.utf8.count <= 128
                && !value.unicodeScalars.contains {
                    $0.properties.isBidiControl || $0.properties.generalCategory == .control
                        || $0.properties.generalCategory == .lineSeparator
                        || $0.properties.generalCategory == .paragraphSeparator
                }
        }
        func unicast(_ address: String) -> Bool {
            guard !address.contains("%") else { return false }
            if let bytes = IPv4Address(address)?.rawValue {
                return bytes[0] != 0 && bytes[0] < 224
            }
            guard let ip = IPv6Address(address), !ip.isIPv4Mapped else { return false }
            return ip.rawValue.first != 255 && ip.rawValue.contains(where: { $0 != 0 })
        }
        guard version == 2, safe(name), safe(user), unicast(host), port > 0, server.count == 32,
            nonce.count == 32, alternate.map({ unicast($0) && $0 != host }) ?? true
        else { throw LinkFailure.invalid }
        let seconds = Int64(now.timeIntervalSince1970)
        guard expires > seconds, expires <= seconds + 180 else { throw LinkFailure.expired }
    }

    public var encoded: Data {
        get throws {
            let encoder = JSONEncoder()
            encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
            return try encoder.encode(self)
        }
    }

    // The entire invitation, including the account name and alternate
    // route, is bound to this proof. A fresh challenge makes replay and
    // precomputation of the six-digit comparison code impractical.
    private func transcript(_ challenge: Data, _ publicKey: Data) throws -> Data {
        try Data(LinkSecurity.pairingALPN.utf8) + encoded + challenge + publicKey
    }
    private func code(_ proof: Data) -> String {
        let number = SHA256.hash(data: proof).prefix(4).reduce(UInt32(0)) { ($0 << 8) | UInt32($1) }
        return String(format: "%06u", number % 1_000_000)
    }

    public struct Request: Sendable {
        public let publicKey: Data
        public let code: String
    }

    public func receive(on stream: DirectStream) async throws -> Request {
        try validate()
        return try await stream.limited(to: .seconds(6)) {
            try await stream.start(pairing: true)
            let offer = try await stream.read(count: 32 + 65)
            guard offer.prefix(32) == nonce else { throw LinkFailure.rejected }
            let key = try P256.Signing.PublicKey(x963Representation: offer.suffix(65))
            let challenge = SymmetricKey(size: .bits256).withUnsafeBytes { Data($0) }
            try await stream.send(challenge)
            let proof = try transcript(challenge, key.x963Representation)
            let signature = try P256.Signing.ECDSASignature(rawRepresentation: await stream.read(count: 64))
            guard key.isValidSignature(signature, for: proof) else { throw LinkFailure.rejected }
            try validate()
            stream.stayActive()
            return Request(publicKey: key.x963Representation, code: code(proof))
        }
    }

    public struct Response: Codable, Sendable {
        public let grant: LinkGrant
        public let installation: Data
        public init(grant: LinkGrant, installation: Data) {
            self.grant = grant
            self.installation = installation
        }
    }

    /// `key`: the one the phone has for all its computers.
    public func pair(
        with key: P256.Signing.PrivateKey = .init(), show: @escaping @Sendable (String) async -> Void
    ) async throws -> (LinkTicket, Data) {
        try validate()
        guard let port = NWEndpoint.Port(rawValue: port) else { throw LinkFailure.invalid }
        let stream = DirectStream(
            accepting: NWConnection(
                host: .init(host), port: port, using: LinkSecurity.invitation(server: server)))
        defer { stream.close() }
        let code = try await stream.limited(to: .seconds(7)) {
            try await stream.start(pairing: true)
            guard stream.peerPin == server else { throw LinkFailure.untrusted }
            let publicKey = key.publicKey.x963Representation
            try await stream.send(nonce + publicKey)
            let challenge = try await stream.read(count: 32)
            let proof = try transcript(challenge, publicKey)
            try await stream.send(key.signature(for: proof).rawRepresentation)
            stream.stayActive()
            return self.code(proof)
        }
        try Task.checkCancellation()
        await show(code)
        try validate()
        let remaining = max(1, expires - Int64(Date().timeIntervalSince1970))
        let response = try await stream.limited(to: .seconds(remaining)) {
            try await stream.message(Response.self, maximum: 14 << 10)
        }
        guard response.grant.server == server, response.installation.count == 16 else { throw LinkFailure.untrusted }
        let ticket = try LinkTicket(grant: response.grant, key: key)
        try await stream.limited(to: .seconds(4)) {
            try await stream.send(Data([1]))
            guard try await stream.read(count: 1) == Data([1]) else { throw LinkFailure.rejected }
        }
        return (ticket, response.installation)
    }
}
