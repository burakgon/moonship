import AuthenticationServices
import Foundation
import MoonshipLink
import Observation
import UIKit

/// This phone in the person's Tailscale network, by the app itself: without
/// Tailscale's own app and without a VPN (ADR-0077). What the app connects to
/// goes this way where it is a computer of that network.
@MainActor @Observable
final class PhoneTailnet {
    static let shared = PhoneTailnet()

    /// How it stands, as the library tells it.
    struct Stand: Decodable, Equatable, Sendable {
        enum State: String, Decodable, Sendable {
            case off, starting, signIn, approval, locked, expired, on, failed
        }
        struct Computer: Decodable, Equatable, Identifiable, Sendable {
            let id: String
            let name: String
            /// Its name in the network; none where it has only an address.
            let host: String?
            let address: String
            let system: String?
            let online: Bool
        }

        var serial: UInt64 = 0
        var state = State.off
        /// Where a person signs in.
        var url: URL?
        var signedIn = false
        var account: String?
        var network: String?
        /// This phone's own in the network.
        var name: String?
        var address: String?
        var why: String?
        /// What lets this phone in where the network has Tailnet Lock.
        var command: String?
        var computers: [Computer]?
    }

    private(set) var stand = Stand()
    /// Switched off by a person, who stays signed in.
    private(set) var paused = UserDefaults.standard.bool(forKey: "tailnet-paused")
    /// A sign-in was asked for here and has not come to an end.
    private(set) var signingIn = false
    /// It could not begin at all.
    private(set) var failure: String?
    @ObservationIgnored private var begun = false
    @ObservationIgnored private var following: Task<Void, Never>?
    /// Tailscale's own page, where a person signs in.
    @ObservationIgnored private var page: ASWebAuthenticationSession?
    /// Ends a sign-in whose page does not come.
    @ObservationIgnored private var late: Task<Void, Never>?
    @ObservationIgnored private var window: SignInWindow?

    /// Signed in, whatever the network says of it now.
    var signedIn: Bool { stand.signedIn }
    /// It is, or will be in a moment, the way to computers of that network.
    var used: Bool { signedIn && !paused }

    /// As the app starts, before it connects to a computer. Who never signed
    /// in has nothing of it: nothing runs and nothing is kept.
    func begin() {
        guard !begun else { return }
        begun = true
        Departure.go(through: TailnetDoors())
        guard let key = try? Vault.read(Data.self, Self.vault) else { return }
        TailnetLibrary.known(setup(key))
        if !paused { TailnetLibrary.start(setup(key), signedInOnly: true) }
        follow()
    }

    /// Until `stand` is on, asks for approval or has an address to sign in at.
    func signIn() {
        failure = nil
        do {
            let key: Data
            if let kept = try Vault.read(Data.self, Self.vault) {
                key = kept
            } else {
                key = Data((0..<32).map { _ in UInt8.random(in: .min ... .max) })
                try Vault.save(key, Self.vault)
            }
            begin()
            pause(false)
            expectPage()
            TailnetLibrary.start(setup(key))
            follow()
            turnPage()
        } catch {
            failure = error.localizedDescription
        }
    }

    /// A sign-in begins, and its page is waited for so `long`: without the
    /// internet the address of it never comes.
    func expectPage(for long: Duration = .seconds(30)) {
        signingIn = true
        late?.cancel()
        late = Task { [weak self] in
            guard (try? await Task.sleep(for: long)) != nil, let self, signingIn, page == nil else { return }
            giveUp()
            failure = String(localized: "Tailscale could not be reached.")
        }
    }

    /// The page was closed before anybody had signed in, or never came.
    func giveUp() {
        guard signingIn else { return }
        signingIn = false
        turnPage()
        if !signedIn { TailnetLibrary.stop() }
    }

    /// Opens the page that signs in once there is one, and closes it as soon
    /// as it has done so.
    private func turnPage() {
        guard signingIn else {
            let open = page
            page = nil
            open?.cancel()
            return
        }
        guard page == nil, stand.state == .signIn || stand.state == .expired, let url = stand.url,
            let window = SignInWindow.front
        else { return }
        // It leads back to no address of the app: the network itself tells.
        let next = ASWebAuthenticationSession(url: url, callback: .customScheme("moonship-tailscale")) {
            [weak self] _, _ in
            Task { @MainActor in
                guard let self, self.page != nil else { return }
                self.page = nil
                self.giveUp()
            }
        }
        next.presentationContextProvider = window
        (page, self.window) = (next, window)
        if !next.start() {
            page = nil
            giveUp()
            failure = String(localized: "The page could not be opened.")
        }
    }

    func use(_ on: Bool) {
        guard signedIn, on == paused else { return }
        pause(!on)
        guard on else { return TailnetLibrary.stop() }
        if let key = try? Vault.read(Data.self, Self.vault) { TailnetLibrary.start(setup(key)) }
    }

    /// False where the network could not be told: it goes on listing this
    /// phone. Here nothing of it is left in either case.
    func signOut() async -> Bool {
        signingIn = false
        failure = nil
        turnPage()
        let told = await TailnetLibrary.signOut()
        pause(false)
        try? Vault.delete(Self.vault)
        return told
    }

    /// The app is back, or the phone is on another network.
    func woken() { if used || signingIn { TailnetLibrary.woken() } }

    /// Whether `host` is a computer that is reached in a Tailscale network.
    nonisolated static func leads(to host: String) -> Bool { TailnetLibrary.has(host) }

    /// A port of this phone that leads to one of that computer, for datagrams:
    /// it closes once nothing has gone through it for minutes.
    nonisolated static func door(to host: String, port: UInt16) async -> UInt16? {
        try? await TailnetLibrary.open(host, port: port, datagrams: true)
    }

    private static let vault = "tailnet"

    private func pause(_ paused: Bool) {
        self.paused = paused
        UserDefaults.standard.set(paused, forKey: "tailnet-paused")
    }

    private func setup(_ key: Data) -> TailnetLibrary.Setup {
        var folder = URL.applicationSupportDirectory.appending(path: "Tailscale", directoryHint: .isDirectory)
        try? FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try? folder.setResourceValues(values)
        var control = ""
        #if DEBUG && targetEnvironment(simulator)
            control = ProcessInfo.processInfo.environment["MS_TEST_TAILNET"] ?? ""
        #endif
        return .init(
            folder: folder.path(percentEncoded: false), key: key, name: "moonship-" + ThisPhone.shared.name,
            control: control)
    }

    private func follow() {
        guard following == nil else { return }
        following = Task { [weak self] in
            var after: UInt64 = 0
            while !Task.isCancelled {
                guard let told = await TailnetLibrary.wait(after: after) else { return }
                guard let self else { return }
                after = told.serial
                guard told != stand else { continue }
                let arrived = told.state == .on && stand.state != .on
                stand = told
                if signingIn, [.on, .approval, .locked, .failed].contains(told.state) { signingIn = false }
                turnPage()
                if arrived { ProfileWindows.shared.reached(where: Self.leads) }
            }
        }
    }
}

/// The window that the page which signs in stands over.
private final class SignInWindow: NSObject, ASWebAuthenticationPresentationContextProviding {
    private let window: UIWindow
    private init(_ window: UIWindow) { self.window = window }

    static var front: SignInWindow? {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        return (scenes.first { $0.activationState == .foregroundActive } ?? scenes.first)?.keyWindow.map(SignInWindow.init)
    }

    func presentationAnchor(for session: ASWebAuthenticationSession) -> ASPresentationAnchor { window }
}

/// The doors that the app's connections go through, for as long as it is in
/// the network.
private struct TailnetDoors: OwnNetwork {
    func door(to host: String, port: UInt16, datagrams: Bool) async throws -> UInt16? {
        try await TailnetLibrary.open(host, port: port, datagrams: datagrams)
    }
    func close(door: UInt16) { MSTailnetClose(Int32(door)) }
}

/// The library `tailnet`. What begins and ends it goes one after another, and
/// nothing of it runs on the main thread.
private enum TailnetLibrary {
    struct Setup: Sendable {
        let folder: String
        let key: Data
        let name: String
        let control: String

        func with(
            _ body: (UnsafePointer<CChar>, UnsafePointer<UInt8>, Int32, UnsafePointer<CChar>, UnsafePointer<CChar>)
                -> Void
        ) {
            key.withUnsafeBytes { bytes in
                guard let first = bytes.bindMemory(to: UInt8.self).baseAddress else { return }
                body(folder, first, Int32(key.count), name, control)
            }
        }
    }

    private static let steps = DispatchQueue(label: "com.bgnresearch.moonship.tailnet", qos: .userInitiated)
    private static let news = DispatchQueue(label: "com.bgnresearch.moonship.tailnet.news", qos: .userInitiated)
    private static let doors = DispatchQueue(
        label: "com.bgnresearch.moonship.tailnet.doors", qos: .userInitiated, attributes: .concurrent)

    static func known(_ setup: Setup) {
        steps.async { setup.with { free(MSTailnetKnown($0, $1, $2, $3, $4)) } }
    }

    static func start(_ setup: Setup, signedInOnly: Bool = false) {
        steps.async {
            if signedInOnly, stand(MSTailnetWait(0, 0))?.signedIn != true { return }
            setup.with { MSTailnetStart($0, $1, $2, $3, $4) }
        }
    }

    static func stop() { steps.async { MSTailnetStop() } }
    static func woken() { steps.async { MSTailnetWoken() } }
    static func has(_ host: String) -> Bool { MSTailnetHas(host) != 0 }

    static func signOut() async -> Bool {
        await withCheckedContinuation { done in
            steps.async { done.resume(returning: text(MSTailnetSignOut(8000)) == nil) }
        }
    }

    static func wait(after: UInt64) async -> PhoneTailnet.Stand? {
        await withCheckedContinuation { done in
            news.async { done.resume(returning: stand(MSTailnetWait(after, 600_000))) }
        }
    }

    static func open(_ host: String, port: UInt16, datagrams: Bool) async throws -> UInt16? {
        guard has(host) else { return nil }
        let door: Result<UInt16?, any Error> = await withCheckedContinuation { done in
            // Behind what begins it: the app has only just started.
            steps.async {
                doors.async {
                    var why: UnsafeMutablePointer<CChar>?
                    let door = MSTailnetOpen(host, Int32(port), datagrams ? 1 : 0, 10_000, &why)
                    let said = text(why)
                    switch said {
                    case nil: done.resume(returning: .success(UInt16(clamping: door)))
                    case "late": done.resume(returning: .failure(LinkFailure.timeout))
                    case "none": done.resume(returning: .success(nil))
                    case let said? where said.hasPrefix("state:"): done.resume(returning: .success(nil))
                    default: done.resume(returning: .failure(LinkFailure.disconnected))
                    }
                }
            }
        }
        if Task.isCancelled {
            if case .success(let door?) = door { MSTailnetClose(Int32(door)) }
            throw CancellationError()
        }
        return try door.get()
    }

    private static func free(_ told: UnsafeMutablePointer<CChar>?) { MSTailnetFree(told) }

    private static func text(_ told: UnsafeMutablePointer<CChar>?) -> String? {
        guard let told else { return nil }
        defer { free(told) }
        return String(cString: told)
    }

    private static func stand(_ told: UnsafeMutablePointer<CChar>?) -> PhoneTailnet.Stand? {
        text(told).flatMap { try? JSONDecoder().decode(PhoneTailnet.Stand.self, from: Data($0.utf8)) }
    }
}
