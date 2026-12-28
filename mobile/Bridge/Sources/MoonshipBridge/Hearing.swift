import Foundation

/// One who hears for the person at a computer (0.30): a model of that computer itself, or a service
/// whose key is kept there; and with which of its models, the one chosen there first.
public struct HearingOffer: Codable, Equatable, Sendable, Identifiable {
    public struct Model: Codable, Equatable, Sendable, Identifiable {
        public let id: String
        public let name: String

        public init(id: String, name: String) { (self.id, self.name) = (id, name) }
    }

    /// "openai", or "model" for the computer's own.
    public let id: String
    public let name: String
    public let models: [Model]
    /// It hears as one talks, on that computer. A service is given all of it at the end.
    public var isOwn: Bool { id == Self.own }
    public static let own = "model"

    public init(id: String, name: String, models: [Model]) { (self.id, self.name, self.models) = (id, name, models) }

    /// What a computer answers to "offers"; nil where that is no answer. `own`: what it tells of its own
    /// models, for their names.
    public static func all(_ json: String, own: String? = nil) -> [HearingOffer]? {
        struct Told: Decodable {
            struct Service: Decodable { let id, name: String, models: [String] }
            let services: [Service]
        }
        struct Models: Decodable {
            struct Row: Decodable { let id, name: String }
            let models: [Row]
        }
        guard let told = try? JSONDecoder().decode(Told.self, from: Data(json.utf8)) else { return nil }
        let rows = own.flatMap { try? JSONDecoder().decode(Models.self, from: Data($0.utf8)) }?.models ?? []
        let names = Dictionary(rows.map { ($0.id, $0.name) }) { first, _ in first }
        // What hears on the computer itself comes first: it is there as one talks, and nobody else hears.
        let services = told.services.filter { !$0.models.isEmpty }
        return (services.filter { $0.id == Self.own } + services.filter { $0.id != Self.own }).map { one in
            HearingOffer(
                id: one.id, name: one.name,
                models: one.models.map { Model(id: $0, name: one.id == Self.own ? names[$0] ?? $0 : $0) })
        }
    }
}

/// What a computer says while a model of its own hears somebody.
public enum HearingLine: Equatable, Sendable {
    /// The model is loaded. What was said before that is to be sent now.
    case listening
    /// `settled` comes to what stays; `open` stands in for the open words before.
    case words(settled: String, open: String)
    /// It cannot hear as fast as one talks: its words come later.
    case slow
    case done
    case failed(String)

    /// Any words of a computer are one of these.
    public init(_ json: String) {
        let told = (try? JSONSerialization.jsonObject(with: Data(json.utf8))) as? [String: Any] ?? [:]
        if told["listening"] != nil {
            self = .listening
        } else if let heard = told["heard"] {
            let words = heard as? [String: Any]
            self = .words(settled: words?["settled"] as? String ?? "", open: words?["tentative"] as? String ?? "")
        } else if told["slow"] != nil {
            self = .slow
        } else if told["done"] != nil {
            self = .done
        } else {
            self = .failed(told["error"] as? String ?? "")
        }
    }
}

extension Request {
    /// How long a computer may take for a recording: what it gives the service, and a little more.
    var hearsFor: Int? {
        guard case .voice(let words, let recording) = self else { return nil }
        return words.first == "hear" ? 40 + recording.count / 64_000 : 25
    }

    /// One is heard over its stream: no better connection is taken meanwhile.
    var hearsNow: Bool { if case .hear(let words) = self { words.first == "listen" } else { false } }
}

extension Bridge {
    /// Who hears at this computer. A computer that does not know the question refuses it.
    public func whoHears() async throws -> [HearingOffer] {
        guard case .text(let told) = try await request(.voice(["offers"], Data())), let offers = HearingOffer.all(told)
        else { throw BridgeFailure.malformed }
        guard offers.contains(where: \.isOwn), case .text(let own)? = try? await request(.hear(["models"])) else {
            return offers
        }
        return HearingOffer.all(told, own: own) ?? offers
    }

    /// Has a service hear a recording, a WAV of 16 kHz and one channel. `language` is a code of two letters.
    public func hear(_ recording: Data, by service: String, model: String, language: String) async throws -> String {
        guard case .text(let words) = try await request(.voice(["hear", service, model, language], recording)) else {
            throw BridgeFailure.malformed
        }
        return words
    }

    /// A model of the computer listens from here on, over the stream of this number. Sound is sent once it
    /// says that it is `listening`.
    public func listen(
        by model: String, language: String, _ told: @escaping @MainActor (Result<HearingLine, any Error>) -> Void
    ) throws -> UInt32 {
        try subscribe(.hear(["listen", model, language, "0"])) { reply in
            told(
                reply.flatMap { reply in
                    guard case .text(let line) = reply else { return .failure(BridgeFailure.malformed) }
                    return .success(HearingLine(line))
                })
        }
    }

    /// What was said, as the four bytes of a number for each moment, 16,000 a second. None: nothing more is
    /// said, and the last words are wanted.
    public func say(_ sound: Data, on id: UInt32) {
        guard sounds(on: id) else { return }
        for start in stride(from: 0, to: max(sound.count, 1), by: 256 << 10) {
            let part = sound.dropFirst(start).prefix(256 << 10)
            guard let frame = try? Request.sound(Data(part)).encode() else { return }
            more(frame, on: id)
        }
    }
}
