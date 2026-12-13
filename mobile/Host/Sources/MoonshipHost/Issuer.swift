import CryptoKit
import Foundation
import MoonshipLink
import Security
import X509

enum Issuer {
    static func certificate(
        for publicKey: P256.Signing.PublicKey, signedBy key: P256.Signing.PrivateKey,
        expires: Date, server: Bool = false
    ) throws -> Data {
        let issuer = try DistinguishedName { CommonName("Moonship Direct") }
        let subject = try DistinguishedName { CommonName(server ? "Moonship Direct" : "Moonship Client") }
        let usages: ExtendedKeyUsage = try .init([server ? .serverAuth : .clientAuth])
        let extensions = try Certificate.Extensions {
            Critical(BasicConstraints.notCertificateAuthority)
            Critical(KeyUsage(digitalSignature: true))
            usages
        }
        let leaf = try Certificate(
            version: .v3, serialNumber: .init(), publicKey: .init(publicKey),
            notValidBefore: Date().addingTimeInterval(-300), notValidAfter: expires,
            issuer: issuer, subject: subject, signatureAlgorithm: .ecdsaWithSHA256,
            extensions: extensions, issuerPrivateKey: .init(key))
        return try SecCertificateCopyData(SecCertificate.makeWithCertificate(leaf)) as Data
    }
}
