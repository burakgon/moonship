import MoonshipBridge
import MoonshipLink
import SwiftUI

struct CommandSearch {
    private let query: String
    private let terms: [String]

    init(_ text: String) {
        query = Self.normalize(text.trimmingCharacters(in: .whitespacesAndNewlines))
        terms = query.split(whereSeparator: \.isWhitespace).map(String.init)
    }
    static func normalize(_ text: String) -> String {
        text.folding(
            options: [.diacriticInsensitive, .widthInsensitive, .caseInsensitive],
            locale: Locale(identifier: "en_US_POSIX")
        )
        .replacingOccurrences(of: "ı", with: "i")
    }

    func score(_ title: String, _ extra: String = "") -> Int? {
        guard !terms.isEmpty else { return 0 }
        let label = Self.normalize(title)
        if label == query { return 0 }
        if label.hasPrefix(query) { return 1 }
        if label.contains(query) { return 2 }
        let tokens = label + " " + Self.normalize(extra)
        if terms.allSatisfy({ tokens.contains($0) }) { return 3 }
        return nil
    }

    var isEmpty: Bool { terms.isEmpty }

    func matches(_ profile: Profile, status: String = "") -> Bool {
        guard !isEmpty else { return true }
        // Only the display name, visible account (including a nonstandard
        // port), terminal mode and public status belong in the index.
        let label = Self.normalize(profile.name + " " + profile.accountLabel + " " + profile.mode.rawValue)
        let words = Self.normalize(status).split(separator: " ")
        return terms.allSatisfy { term in label.contains(term) || words.contains { $0 == term } }
    }

    @MainActor func matches(_ host: Computer) -> Bool {
        // Whole status words keep "connected" from matching "disconnected".
        // Never index identity prompts, failure details or hidden routes.
        let state: String =
            switch host.state {
            case .online: "online connected bağlı çevrimiçi"
            case .idle: "offline disconnected bağlantı kesildi çevrimdışı"
            case .dialing: "connecting bağlanıyor"
            case .suspended: "offline çevrimdışı"
            case .verify: "verify identity kimliği doğrula"
            case .login: "sign in giriş yap"
            case .stopped: "stopped durduruldu"
            case .replaced: "review terminals terminalleri incele"
            }
        return matches(host.profile, status: state)
    }

    func matches(_ computer: TailComputer) -> Bool {
        isEmpty
            || score(computer.name, [computer.address, computer.system, computer.dns ?? ""].joined(separator: " "))
                != nil
    }

    func matches(_ server: DevelopmentServer, on computer: String) -> Bool {
        isEmpty || score(server.runtime, server.endpoint + " " + computer) != nil
    }

    // Match only the sidebar metadata already on this device. No transcript,
    // input buffer or remote request is needed to find a waiting agent.
    @MainActor func score(_ facts: Facts, on host: Computer, title: String? = nil) -> Int? {
        guard !isEmpty else { return 0 }
        let number = String(facts.id)
        for term in terms where term.hasPrefix("#") && term.count > 1 && term.dropFirst().allSatisfy(\.isNumber) {
            guard term.dropFirst() == number else { return nil }
        }
        let status: String
        if !host.online {
            status = "offline disconnected çevrimdışı bağlantı kesildi"
        } else if facts.exitStatus != nil {
            status = "exited stopped sonlandı durdu"
        } else {
            status =
                switch facts.attentionStatus {
                case "blocked": "blocked waiting attention yanıtını bekliyor"
                case "working": "working running çalışıyor"
                case "done": "done finished completed bitti tamamlandı"
                case "error": "error failed attention hata başarısız"
                case "idle": "idle boşta"
                default: facts.status
                }
        }
        let unread = host.layout.unseen.contains(facts.id) ? "unread okunmamış" : ""
        let pinned = host.layout.pins.contains(facts.id) ? "pinned sabitlenmiş" : ""
        let reason: String =
            switch facts.attentionKind {
            case "question": "question reply soru yanıt"
            case "permission": "permission approval izin onay"
            case "auth": "auth sign in giriş"
            default: facts.kind
            }
        // A shared parent like ~/Developer shouldn't match every terminal
        // when looking for "dev". A slash opts into matching the full path.
        let folder = query.contains("/") ? facts.folder : (facts.folder as NSString).lastPathComponent
        let row = host.projects.row(for: facts.id)
        let details = [
            host.profile.name, "#" + number, folder, facts.app, facts.program, facts.message,
            status, host.online && facts.exitStatus == nil && facts.attentionStatus == "blocked" ? reason : "", unread,
            pinned, row?.project ?? "", row?.branch ?? "", title == nil ? "" : facts.displayName,
        ]
        return score(title ?? facts.displayName, details.joined(separator: " "))
    }

    static func next(_ index: Int, by delta: Int, count: Int) -> Int {
        guard count > 0 else { return 0 }
        if abs(delta) == 1 { return (index + delta + count) % count }
        return min(count - 1, max(0, index + delta))
    }
}
