import Foundation
import MoonshipBridge
import MoonshipLink
import Observation
import WebKit

/// The profiles of a computer's browser as this phone knows them: what the
/// computer told last, which stands while it is away, and which of them keep
/// something here. Sign-ins never leave the phone that they were made on.
@MainActor @Observable
final class PageProfiles {
    /// None of a computer that told none yet, or whose Moonship is of before them.
    private(set) var list: BrowserProfiles?
    /// Why what was changed last did not go through, in its words.
    var refusal: String?
    @ObservationIgnored private let computer: UUID
    @ObservationIgnored private let shelf: UserDefaults
    /// The person's own ones whose pages keep something on this phone.
    @ObservationIgnored private var kept: Set<String>
    @ObservationIgnored private var told: String?
    /// Counts the changes: a list that was asked for before one is older than
    /// the answer to that.
    @ObservationIgnored private(set) var changes = 0

    init(of computer: UUID, shelf: UserDefaults = .standard) {
        self.computer = computer
        self.shelf = shelf
        let known = shelf.dictionary(forKey: Self.key(computer))
        kept = Set(known?["kept"] as? [String] ?? [])
        told = known?["told"] as? String
        list = told.flatMap(BrowserProfiles.init(json:))
    }

    private static func key(_ computer: UUID) -> String { "browser-profiles." + computer.uuidString }

    private func save() {
        var known: [String: Any] = kept.isEmpty ? [:] : ["kept": kept.sorted()]
        known["told"] = told
        if known.isEmpty { shelf.removeObject(forKey: Self.key(computer)) } else { shelf.set(known, forKey: Self.key(computer)) }
    }

    // MARK: What its computer says

    /// Takes in the list, and gives back the profiles that are gone since:
    /// what their pages kept here goes.
    func take(_ text: String, changed: Bool = false) throws -> Set<String> {
        guard let next = BrowserProfiles(json: text) else { throw BridgeFailure.malformed }
        if changed { changes += 1 }
        let gone = kept.union(list?.profiles.map(\.id) ?? []).filter { next[$0] == nil }
        // An open menu is not built anew where nothing changed.
        if list != next { list = next }
        guard told != text || !gone.isEmpty else { return gone }
        told = text
        kept.subtract(gone)
        save()
        for profile in gone { Self.remove(BrowserProfiles.store(of: profile, on: computer)) }
        return gone
    }

    /// Its Moonship knows of none, as one that was put back to an earlier one.
    func knowsNone() {
        (list, told) = (nil, nil)
        save()
    }

    // MARK: What is kept here

    /// What keeps the sign-ins of a profile's pages on this phone.
    func store(of profile: String) -> WKWebsiteDataStore {
        guard profile != BrowserProfiles.secret else { return .nonPersistent() }
        if profile != BrowserProfiles.standard, kept.insert(profile).inserted { save() }
        return WKWebsiteDataStore(forIdentifier: BrowserProfiles.store(of: profile, on: computer))
    }

    /// Whether its pages may have left something here.
    func keeps(_ profile: String) -> Bool { profile == BrowserProfiles.standard || kept.contains(profile) }

    private static func empty(_ store: WKWebsiteDataStore) async {
        await store.removeData(ofTypes: WKWebsiteDataStore.allWebsiteDataTypes(), modifiedSince: .distantPast)
    }

    private static func remove(_ store: UUID) {
        Task {
            await empty(WKWebsiteDataStore(forIdentifier: store))
            // The system lets go of it once no page has it any more.
            try? await Task.sleep(for: .seconds(2))
            try? await WKWebsiteDataStore.remove(forIdentifier: store)
        }
    }

    /// Everything that the pages of one of them kept goes, or that of all.
    func clear(_ profile: String? = nil) {
        for profile in profile.map({ [$0] }) ?? [BrowserProfiles.standard] + kept {
            Task { await Self.empty(WKWebsiteDataStore(forIdentifier: BrowserProfiles.store(of: profile, on: computer))) }
        }
    }

    /// The computer is let go of: nothing of its browser stays here.
    func forget() {
        for profile in [BrowserProfiles.standard] + kept { Self.remove(BrowserProfiles.store(of: profile, on: computer)) }
        (kept, list, told) = ([], nil, nil)
        save()
    }
}

extension Computer {
    /// Asks which profiles its browser has: they are changed there and on
    /// other phones too.
    func readPageProfiles() async {
        guard profile.mode == .moonship, canInteract else { return }
        let before = pageProfiles.changes
        do {
            let text = try await words(of: .browser("list"))
            guard pageProfiles.changes == before else { return }
            leave(try pageProfiles.take(text))
        } catch BridgeFailure.remote { pageProfiles.knowsNone() } catch {}
    }

    /// Changes something of them there. The answer is the list as it is then;
    /// nil where that did not go through, which `refusal` tells.
    @discardableResult func changePageProfiles(_ request: Request) async -> BrowserProfiles? {
        pageProfiles.refusal = nil
        do {
            leave(try pageProfiles.take(try await words(of: request), changed: true))
            return pageProfiles.list
        } catch {
            pageProfiles.refusal = ChatWords.sentences(error.localizedDescription)
            // Another list may be there by now than the one it was asked by.
            await readPageProfiles()
            return nil
        }
    }

    /// The pages of profiles that are no more go with them.
    private func leave(_ gone: Set<String>) {
        guard !gone.isEmpty else { return }
        for browser in browsers { browser.leave(gone) }
        for profile in gone { pageHome.leave(profile) }
    }

    /// Everything goes that the pages of a profile kept on this phone.
    func clearPages(of profile: String) {
        for browser in browsers { browser.leave([profile]) }
        pageProfiles.clear(profile)
    }

    /// The folder of the project that a Terminal works on; nil for one in none.
    func pageProject(of terminal: TerminalID?) -> String? { projects.row(for: terminal)?.workspace?.root }

    /// The profile that a new page beside a Terminal opens in; nil where
    /// nothing is known of profiles.
    func pageProfile(beside terminal: TerminalID?) -> String? {
        pageProfiles.list?.opening(in: pageProject(of: terminal))
    }
}
