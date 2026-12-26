// Ed25519 update signatures. Only the public key belongs in this repository.
// Build and sign this small tool with the same team identity on each release.
import CryptoKit
import Foundation
import Security

func fail(_ message: String) -> Never {
    FileHandle.standardError.write(Data(("linux-sign: " + message + "\n").utf8))
    exit(1)
}

let args = CommandLine.arguments
guard args.count == 2 else { fail("expected --init or a manifest path") }
let query: [String: Any] = [
    kSecClass as String: kSecClassGenericPassword,
    kSecAttrService as String: "com.bgnresearch.moonship.linux-release",
    kSecAttrAccount as String: "ed25519-v1"
]
var item: CFTypeRef?
var lookup = query
lookup[kSecReturnData as String] = true
let status = SecItemCopyMatching(lookup as CFDictionary, &item)
let key: Curve25519.Signing.PrivateKey
if status == errSecItemNotFound && args[1] == "--init" {
    key = Curve25519.Signing.PrivateKey()
    var entry = query
    entry[kSecAttrAccessible as String] = kSecAttrAccessibleWhenUnlockedThisDeviceOnly
    entry[kSecValueData as String] = key.rawRepresentation
    let result = SecItemAdd(entry as CFDictionary, nil)
    guard result == errSecSuccess else { fail("cannot store signing key (\(result))") }
} else {
    guard status == errSecSuccess, let data = item as? Data else { fail("cannot retrieve signing key (\(status))") }
    key = try Curve25519.Signing.PrivateKey(rawRepresentation: data)
}
if args[1] == "--init" || args[1] == "--public" {
    // RFC 8410 SubjectPublicKeyInfo for Ed25519.
    var der = Data([0x30,0x2a,0x30,0x05,0x06,0x03,0x2b,0x65,0x70,0x03,0x21,0x00])
    der.append(key.publicKey.rawRepresentation)
    print("-----BEGIN PUBLIC KEY-----\n\(der.base64EncodedString())\n-----END PUBLIC KEY-----")
} else {
    let manifest = try Data(contentsOf: URL(fileURLWithPath: args[1]))
    let purposes = ["moonship-linux-x86_64-v1 ", "moonship-linux-client-x86_64-v1 ", "moonship-servers-v1 "]
    guard purposes.contains(where: { manifest.starts(with: Data($0.utf8)) }), manifest.count < 1024 else {
        fail("expected a release manifest")
    }
    FileHandle.standardOutput.write(try key.signature(for: manifest))
}
