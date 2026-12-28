import MoonshipBridge
import MoonshipLink
import SwiftUI
import WebKit

/// The one way out for the pages that agents draw: a door on this device's own loopback, which leads to the
/// places of `VisualRules` and lets nobody through to another.
///
/// The rules of a view stop what a page loads, and what it has the view do beforehand. But where a script
/// presses a link the view looks up its name and connects to it before it asks whether to go there, and a
/// name can hold what stands in the page. Behind the door no name is looked up and nothing is connected to
/// but by the door. While it stands every page is drawn by itself, whatever its script tries.
@MainActor @Observable final class VisualDoor {
    /// The one that all pages go by. A wall counts once it was tried where it is to stand, and this one was
    /// tried on a Mac alone (`docs/chat.md`, "A page in an answer"): so it is none yet, and a page in which a
    /// script runs waits for its person. `VisualDoor()` is the one that stands.
    static var shared = VisualDoor(nil)

    enum Way { case coming, stands, none }
    /// Whether it stands; none where this device gave it no port.
    private(set) var way = Way.coming { didSet { if way != oldValue { for one in goBy.allObjects { one.turns() } } } }
    @ObservationIgnored private let road: PageRoad?
    @ObservationIgnored private var proxy: (port: UInt16, way: ProxyConfiguration)?
    @ObservationIgnored private var opening: Task<Void, Never>?
    @ObservationIgnored private let stores = NSHashTable<WKWebsiteDataStore>.weakObjects()
    @ObservationIgnored private let goBy = NSHashTable<VisualPages>.weakObjects()

    /// Without a `road` it never stands.
    init(_ road: PageRoad? = PageRoad(seed: UUID(), way: { .here(VisualRules.places) })) {
        self.road = road
        if road == nil { way = .none }
        road?.moved = { [weak self] in Task { await self?.open() } }
        // The system takes its port away while the app sleeps.
        NotificationCenter.default.addObserver(
            forName: UIApplication.didBecomeActiveNotification, object: nil, queue: .main
        ) { [weak self] _ in MainActor.assumeIsolated { if self?.proxy != nil { Task { await self?.open() } } } }
    }

    /// The pages of a conversation stand otherwise once it stands, or no more.
    func knows(_ visuals: VisualPages) { goBy.add(visuals) }

    /// It stands from here on, or stands again, or it is known that it cannot.
    func open() async {
        if let opening { return await opening.value }
        guard let road else { return }
        let made = Task {
            do {
                let door = try await road.door()
                if proxy?.port != door.port {
                    proxy = (door.port, door.proxy)
                    for store in stores.allObjects { store.proxyConfigurations = [door.proxy] }
                }
                turns(.stands)
            } catch { turns(.none) }
            opening = nil
        }
        opening = made
        await made.value
    }

    /// What shows a page asks for the door each time, and is told of it only where it is another by now: else
    /// it would begin anew with every answer.
    private func turns(_ now: Way) { if way != now { way = now } }

    /// Where the pages of one conversation keep what they load: in memory alone, and by this door.
    func store() -> WKWebsiteDataStore {
        let store = WKWebsiteDataStore.nonPersistent()
        if let proxy { store.proxyConfigurations = [proxy.way] }
        stores.add(store)
        return store
    }
}
