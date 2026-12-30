import CryptoKit
import Foundation
import MoonshipBridge
import Observation
import UIKit

/// Who this phone is to its computers: made once for this installation of the
/// app and kept with its other secrets, so that every one of them, on every
/// connection, is told the same.
@MainActor @Observable
final class ThisPhone {
    static let shared = ThisPhone()

    struct Record: Codable {
        /// 32 random hexadecimal digits: they say nothing of the phone.
        let id: String
        /// What a person called it, here or on a computer; nil while it goes
        /// by its model's name.
        var name: String?
        /// One key for every computer that is signed in to over SSH, and one
        /// for those that are reached by Moonship Direct.
        let key: Credential
        let direct: Data
        /// Another for all of them, by which it is known on the road
        /// (ADR-0087): an app that was here before that makes it then.
        var link: Data?

        static func made() throws -> Self {
            let id = (0..<16).map { _ in String(format: "%02x", UInt8.random(in: .min ... .max)) }.joined()
            return Self(
                id: id, name: nil, key: try Credential.generate(), direct: P256.Signing.PrivateKey().rawRepresentation,
                link: PhoneRoad.key())
        }
    }

    /// Where it is kept.
    struct Store {
        var read: () throws -> Record?
        var save: (Record) throws -> Void

        static var vault: Self {
            Self(read: { try Vault.read(Record.self, "phone") }, save: { try Vault.save($0, "phone") })
        }
    }

    @ObservationIgnored private let store: Store
    let model: String
    let kind: NetworkQuestion.Phone.Kind
    private var record: Record?

    init(store: Store = .vault, identifier: String = PhoneModel.identifier) {
        self.store = store
        let known = PhoneModel.known(identifier)
        model = known?.name ?? (UIDevice.current.userInterfaceIdiom == .pad ? "iPad" : "iPhone")
        kind = known?.kind ?? (UIDevice.current.userInterfaceIdiom == .pad ? .tablet : .phone)
    }

    /// As it is kept, and made where there is none yet. One that cannot be
    /// read now is an error and never "none": with a new one this would be
    /// another phone to all its computers.
    @discardableResult
    func known() throws -> Record {
        if let record { return record }
        if let kept = try store.read() {
            record = kept
            return kept
        }
        let made = try Record.made()
        try store.save(made)
        record = made
        return made
    }

    var id: String? { try? known().id }
    /// What it is drawn as. A folding one has a sign of its own only in a
    /// system that knows of those.
    var symbol: String {
        switch kind {
        case .phone: "iphone"
        case .fold: UIImage(systemName: "iphone.duo") == nil ? "iphone" : "iphone.duo"
        case .tablet: "ipad"
        }
    }
    /// What it is called: the name that a person gave it, else its model's.
    var name: String { given ?? model }
    var given: String? { (try? known())?.name }
    /// The key by which computers that are reached by Moonship Direct know it.
    func directKey() throws -> P256.Signing.PrivateKey {
        try P256.Signing.PrivateKey(rawRepresentation: known().direct)
    }

    /// The key of the road, by which every computer lets it in wherever it is.
    func linkKey() throws -> Data {
        var next = try known()
        if let link = next.link, link.count == 32 { return link }
        let made = PhoneRoad.key()
        next.link = made
        try store.save(next)
        record = next
        return made
    }

    /// The most characters that a computer keeps of a name.
    static let longest = 64

    /// Calls it this from now on; with nothing written it goes by its model's
    /// name again.
    func call(_ name: String) throws {
        var next = try known()
        let plain = String(name.split(whereSeparator: \.isWhitespace).joined(separator: " ").prefix(Self.longest))
        next.name = plain.isEmpty || plain == model ? nil : plain
        guard next.name != record?.name else { return }
        try store.save(next)
        record = next
    }

    /// What a computer is told of it.
    func told() throws -> NetworkQuestion.Phone {
        let record = try known()
        guard let key = record.key.publicKey else { throw BridgeFailure.malformed }
        let direct = try directKey().publicKey.x963Representation
        return .init(
            id: record.id, name: name, model: model, kind: kind,
            system: UIDevice.current.systemName + " " + UIDevice.current.systemVersion, app: ComputerStand.phone,
            key: key, direct: direct.base64EncodedString(), link: (try? linkKey()).flatMap(PhoneRoad.id))
    }

    /// Whether a computer has it under this name, or under it with the number
    /// that tells two phones of one name apart.
    nonisolated static func same(_ kept: String, as name: String) -> Bool {
        guard kept.hasPrefix(name) else { return false }
        let rest = kept.dropFirst(name.count)
        return rest.isEmpty || rest.first == " " && rest.count > 1 && rest.dropFirst().allSatisfy { $0.isNumber }
    }
}

/// Apple's own names for its phones and tablets, by the identifier that each
/// tells of itself. An app is told no other name of the device it runs on.
enum PhoneModel {
    static var identifier: String {
        #if targetEnvironment(simulator)
            return ProcessInfo.processInfo.environment["SIMULATOR_MODEL_IDENTIFIER"] ?? ""
        #else
            var system = utsname()
            uname(&system)
            return withUnsafeBytes(of: &system.machine) { bytes in
                String(decoding: bytes.prefix { $0 != 0 }, as: UTF8.self)
            }
        #endif
    }

    static func known(_ identifier: String) -> (name: String, kind: NetworkQuestion.Phone.Kind)? {
        guard let name = names[identifier] else { return nil }
        return (name, name.hasPrefix("iPad") ? .tablet : name.hasSuffix("Duo") ? .fold : .phone)
    }

    private static let names: [String: String] = {
        var names = [String: String]()
        for (name, identifiers) in table {
            for identifier in identifiers.split(separator: " ") { names[String(identifier)] = name }
        }
        return names
    }()

    static let table = [
        ("iPhone 11", "iPhone12,1"), ("iPhone 11 Pro", "iPhone12,3"), ("iPhone 11 Pro Max", "iPhone12,5"),
        ("iPhone SE (2nd generation)", "iPhone12,8"), ("iPhone 12 mini", "iPhone13,1"), ("iPhone 12", "iPhone13,2"),
        ("iPhone 12 Pro", "iPhone13,3"), ("iPhone 12 Pro Max", "iPhone13,4"), ("iPhone 13 Pro", "iPhone14,2"),
        ("iPhone 13 Pro Max", "iPhone14,3"), ("iPhone 13 mini", "iPhone14,4"), ("iPhone 13", "iPhone14,5"),
        ("iPhone SE (3rd generation)", "iPhone14,6"), ("iPhone 14", "iPhone14,7"), ("iPhone 14 Plus", "iPhone14,8"),
        ("iPhone 14 Pro", "iPhone15,2"), ("iPhone 14 Pro Max", "iPhone15,3"), ("iPhone 15", "iPhone15,4"),
        ("iPhone 15 Plus", "iPhone15,5"), ("iPhone 15 Pro", "iPhone16,1"), ("iPhone 15 Pro Max", "iPhone16,2"),
        ("iPhone 16 Pro", "iPhone17,1"), ("iPhone 16 Pro Max", "iPhone17,2"), ("iPhone 16", "iPhone17,3"),
        ("iPhone 16 Plus", "iPhone17,4"), ("iPhone 16e", "iPhone17,5"), ("iPhone 17 Pro", "iPhone18,1"),
        ("iPhone 17 Pro Max", "iPhone18,2"), ("iPhone 17", "iPhone18,3"), ("iPhone Air", "iPhone18,4"),
        ("iPhone 17e", "iPhone18,5"), ("iPhone 18 Pro", "iPhone19,2"), ("iPhone 18 Pro Max", "iPhone19,3 iPhone19,7"),
        ("iPhone Duo", "iPhone19,4"),
        ("iPad Pro (11-inch)", "iPad8,1 iPad8,2 iPad8,3 iPad8,4"),
        ("iPad Pro (12.9-inch) (3rd generation)", "iPad8,5 iPad8,6 iPad8,7 iPad8,8"),
        ("iPad Pro (11-inch) (2nd generation)", "iPad8,9 iPad8,10"),
        ("iPad Pro (12.9-inch) (4th generation)", "iPad8,11 iPad8,12"),
        ("iPad mini (5th generation)", "iPad11,1 iPad11,2"), ("iPad Air (3rd generation)", "iPad11,3 iPad11,4"),
        ("iPad (8th generation)", "iPad11,6 iPad11,7"), ("iPad (9th generation)", "iPad12,1 iPad12,2"),
        ("iPad Air (4th generation)", "iPad13,1 iPad13,2"),
        ("iPad Pro (11-inch) (3rd generation)", "iPad13,4 iPad13,5 iPad13,6 iPad13,7"),
        ("iPad Pro (12.9-inch) (5th generation)", "iPad13,8 iPad13,9 iPad13,10 iPad13,11"),
        ("iPad Air (5th generation)", "iPad13,16 iPad13,17"), ("iPad (10th generation)", "iPad13,18 iPad13,19"),
        ("iPad mini (6th generation)", "iPad14,1 iPad14,2"),
        ("iPad Pro (11-inch) (4th generation)", "iPad14,3 iPad14,4"),
        ("iPad Pro (12.9-inch) (6th generation)", "iPad14,5 iPad14,6"),
        ("iPad Air 11-inch (M2)", "iPad14,8 iPad14,9"), ("iPad Air 13-inch (M2)", "iPad14,10 iPad14,11"),
        ("iPad Air 11-inch (M3)", "iPad15,3 iPad15,4"), ("iPad Air 13-inch (M3)", "iPad15,5 iPad15,6"),
        ("iPad (A16)", "iPad15,7 iPad15,8"), ("iPad mini (A17 Pro)", "iPad16,1 iPad16,2"),
        ("iPad Pro 11-inch (M4)", "iPad16,3 iPad16,4"), ("iPad Pro 13-inch (M4)", "iPad16,5 iPad16,6"),
        ("iPad Air 11-inch (M4)", "iPad16,8 iPad16,9"), ("iPad Air 13-inch (M4)", "iPad16,10 iPad16,11"),
        ("iPad Pro 11-inch (M5)", "iPad17,1 iPad17,2"), ("iPad Pro 13-inch (M5)", "iPad17,3 iPad17,4"),
        ("iPad mini (A20 Pro)", "iPad19,1 iPad19,2"),
    ]
}
