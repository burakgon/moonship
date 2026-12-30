import CryptoKit
import Foundation
import Network
import Security

public enum LinkFailure: Error, Sendable, Equatable {
    case untrusted, rejected, changedKeeper, changedHost, expired, invalid, disconnected, timeout, overflow, unavailable

    /// Whether the computer turned this device's key away, by what
    /// `DirectStream.dial` threw. A handshake ends here first, so a key that
    /// was revoked there is a connection closed before its first answer. One
    /// that closes as the computer stops looks the same: ask once more before
    /// saying so. A silence is never a refusal.
    public static func refusesKey(_ error: any Error) -> Bool {
        switch error {
        case LinkFailure.untrusted, LinkFailure.expired, NWError.tls, NWError.posix(.ENOTCONN): true
        default: false
        }
    }
}

public struct DeviceIdentity: Codable, Sendable, Equatable {
    // This value belongs in a device-only Keychain item on iOS.
    public let certificate: Data
    private let key: Data

    public init(certificate: Data, key: P256.Signing.PrivateKey) throws {
        self.certificate = certificate
        self.key = key.rawRepresentation
        _ = try securityIdentity()
    }

    public var pin: Data { Data(SHA256.hash(data: certificate)) }

    func securityIdentity() throws -> sec_identity_t {
        let privateKey = try P256.Signing.PrivateKey(rawRepresentation: key)
        let attributes =
            [
                kSecAttrKeyType as String: kSecAttrKeyTypeECSECPrimeRandom,
                kSecAttrKeyClass as String: kSecAttrKeyClassPrivate,
            ] as CFDictionary
        guard certificate.count <= 8192,
            let cert = SecCertificateCreateWithData(nil, certificate as CFData),
            let publicKey = SecCertificateCopyKey(cert),
            SecKeyCopyExternalRepresentation(publicKey, nil) as Data? == privateKey.publicKey.x963Representation,
            let sec = SecKeyCreateWithData(privateKey.x963Representation as CFData, attributes, nil),
            let identity = SecIdentityCreate(nil, cert, sec),
            let result = sec_identity_create(identity)
        else { throw LinkFailure.untrusted }
        return result
    }
}

/// Only public material crosses the already authenticated pairing channel.
public struct LinkGrant: Codable, Sendable {
    public static let version = 1
    public let version: Int
    public let certificate: Data
    public let server: Data
    public let port: UInt16
    public let expires: Int64

    public init(certificate: Data, server: Data, port: UInt16, expires: Int64) {
        version = Self.version
        self.certificate = certificate
        self.server = server
        self.port = port
        self.expires = expires
    }
}

/// What lets this device in at a computer: what Moonship Direct gave it, for a
/// time, or that the computer knows its key, where the road leads there.
public struct LinkTicket: Codable, Sendable, Equatable {
    /// None where it was never connected by Moonship Direct.
    public let identity: DeviceIdentity?
    public let server: Data
    public let port: UInt16
    public let expires: Int64
    public var road: RoadWay?

    public init(grant: LinkGrant, key: P256.Signing.PrivateKey) throws {
        guard grant.version == LinkGrant.version, grant.server.count == 32, grant.port > 0 else {
            throw LinkFailure.invalid
        }
        guard grant.expires > Int64(Date().timeIntervalSince1970) else { throw LinkFailure.expired }
        identity = try DeviceIdentity(certificate: grant.certificate, key: key)
        server = grant.server
        port = grant.port
        expires = grant.expires
    }

    public init(road: RoadWay) {
        (identity, server, port, expires) = (nil, Data(), 0, 0)
        self.road = road
    }

    /// Moonship Direct lets it in at an address of the computer.
    public var direct: Bool {
        identity != nil && expires > Int64(Date().timeIntervalSince1970) && server.count == 32 && port > 0
    }

    public var valid: Bool { road != nil || direct }

    /// By which the computer knows whom Moonship Direct let in: nothing where
    /// it let nobody in.
    public var pin: Data { identity?.pin ?? Data() }

    /// Where the computer is now says nothing of who it is.
    public static func == (a: Self, b: Self) -> Bool {
        a.identity == b.identity && a.server == b.server && a.port == b.port && a.expires == b.expires
            && a.road?.id == b.road?.id
    }
}

public enum LinkSecurity {
    public typealias Verifier = @Sendable (Data) -> Bool
    public static let alpn = "moonship-direct-1"
    static let terminalALPN = "moonship-terminal-lz4-1"
    // Same terminal framing, with the host also providing file and Git streams.
    static let workspaceALPN = "moonship-terminal-lz4-2"
    static let handshakes = DispatchQueue(label: "Moonship identities", qos: .userInitiated, attributes: .concurrent)

    /// Both ends require a pinned leaf certificate. Never accept early
    /// application data, including input that a network could replay.
    public static func parameters(
        identity: DeviceIdentity, terminalBlocks: Bool = false, workspace: Bool = true, trust: @escaping Verifier
    ) throws -> NWParameters {
        var protocols = terminalBlocks ? [terminalALPN, alpn] : [alpn]
        if terminalBlocks && workspace { protocols.insert(workspaceALPN, at: 0) }
        let quic = NWProtocolQUIC.Options(alpn: protocols)
        // A stream can move from a large LAN path to a tunnel which
        // silently loses bigger packets. Advertise the QUIC minimum
        // (RFC 9000 §14) before the peer sizes its first burst.
        quic.maxUDPPayloadSize = 1200
        quic.idleTimeout = 45_000
        quic.initialMaxStreamsBidirectional = 16
        quic.initialMaxStreamDataBidirectionalLocal = 4 << 20
        quic.initialMaxStreamDataBidirectionalRemote = 4 << 20
        quic.initialMaxData = 8 << 20
        let tls = quic.securityProtocolOptions
        sec_protocol_options_set_min_tls_protocol_version(tls, .TLSv13)
        sec_protocol_options_set_tls_resumption_enabled(tls, false)
        sec_protocol_options_set_tls_tickets_enabled(tls, false)
        sec_protocol_options_set_peer_authentication_required(tls, true)
        sec_protocol_options_set_local_identity(tls, try identity.securityIdentity())
        verifyCertificate(tls, trust: trust)
        return NWParameters(quic: quic)
    }

    private static func verifyCertificate(_ tls: sec_protocol_options_t, trust: @escaping Verifier) {
        sec_protocol_options_set_verify_block(
            tls,
            { _, peer, complete in
                let chain =
                    SecTrustCopyCertificateChain(sec_trust_copy_ref(peer).takeRetainedValue()) as? [SecCertificate]
                guard let leaf = chain?.first else {
                    complete(false)
                    return
                }
                complete(trust(Data(SHA256.hash(data: SecCertificateCopyData(leaf) as Data))))
            }, handshakes)
    }

    // Pairing lives on a separate, temporary socket with its own ALPN.
    // A new phone has no certificate yet. The QR pins the Mac. Only the
    // signed device key confirmed on that Mac can obtain a certificate.
    static let pairingALPN = "moonship-pair-1"
    // The same, and the phone says behind its signature what it is. An older
    // end of either kind goes on without that.
    static let namedPairingALPN = "moonship-pair-2"
    private static func pairing() -> NWProtocolQUIC.Options {
        let options = NWProtocolQUIC.Options(alpn: [namedPairingALPN, pairingALPN])
        options.idleTimeout = 125_000
        options.initialMaxStreamsBidirectional = 1
        options.initialMaxData = 32 << 10
        options.initialMaxStreamDataBidirectionalLocal = 16 << 10
        options.initialMaxStreamDataBidirectionalRemote = 16 << 10
        let tls = options.securityProtocolOptions
        sec_protocol_options_set_min_tls_protocol_version(tls, .TLSv13)
        sec_protocol_options_set_tls_resumption_enabled(tls, false)
        sec_protocol_options_set_tls_tickets_enabled(tls, false)
        return options
    }

    public static func invitation(identity: DeviceIdentity) throws -> NWParameters {
        let options = pairing()
        sec_protocol_options_set_local_identity(options.securityProtocolOptions, try identity.securityIdentity())
        return NWParameters(quic: options)
    }

    static func invitation(server: Data) -> NWParameters {
        let options = pairing()
        sec_protocol_options_set_peer_authentication_required(options.securityProtocolOptions, true)
        verifyCertificate(options.securityProtocolOptions) { $0 == server }
        return NWParameters(quic: options)
    }
}
