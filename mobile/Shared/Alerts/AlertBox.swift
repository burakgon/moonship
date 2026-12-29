import CryptoKit
import Foundation

/// The box an alert travels in. The computer locks it with a key this phone
/// made for it alone: the service between them reads nothing of it.
enum AlertBox {
    struct Opened: Equatable, Sendable {
        let text: Data
        /// The microseconds since 1970 as it was locked, by that computer's
        /// clock. For a key it only ever rises.
        let count: UInt64
    }

    static func open(_ box: String, with key: Data) -> Opened? {
        guard key.count == 32, let bytes = Data(base64Encoded: box), bytes.first == 1,
            let sealed = try? ChaChaPoly.SealedBox(combined: bytes.dropFirst()),
            let text = try? ChaChaPoly.open(sealed, using: SymmetricKey(data: key), authenticating: Data([1]))
        else { return nil }
        return Opened(text: text, count: bytes.dropFirst().prefix(8).reduce(0) { $0 << 8 | UInt64($1) })
    }

    /// The name an alert has on this phone, by what it is of: a newer one
    /// with it takes its place.
    static func mark(of subject: String, with key: Data) -> String {
        HMAC<SHA256>.authenticationCode(for: Data(subject.utf8), using: SymmetricKey(data: key)).prefix(16)
            .map { String(format: "%02x", $0) }.joined()
    }

    /// The mark of whatever is told of one conversation.
    static func mark(ofTerminal id: UInt32, keeper: Data, with key: Data) -> String {
        mark(of: "terminal \(id) \(keeper.base64EncodedString())", with: key)
    }
}
