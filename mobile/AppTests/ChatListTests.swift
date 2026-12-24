import SwiftUI
import Testing
import UIKit

@testable import Moonship
@testable import MoonshipBridge

@MainActor @Suite struct ChatListTests {
    private final class Heights { var of = [String: CGFloat]() }

    /// "Chats Show" is chosen while a chat is in sight: its list follows.
    @Test func theListShowsAsMuchOfTheWorkAsIsChosen() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.begin(with: [
            ["id": "u", "kind": "user", "text": "Fix it", "state": "sent"],
            ["id": "t", "kind": "turn", "began": 0, "ms": 72_000, "end": "done"],
            [
                "id": "s", "kind": "step", "turn": "t", "verb": "run", "title": "Ran", "what": "make check",
                "state": "done",
            ],
            ["id": "w", "kind": "text", "turn": "t", "text": "It is fixed."],
        ])
        talk.feed.shows = .hide
        try await talk.appear()
        try await talk.until { talk.reads("It is fixed.") && !talk.reads("make check") }
        talk.feed.shows = .everything
        try await talk.until { talk.reads("make check") }
        talk.feed.shows = .messages
        try await talk.until { talk.reads("It is fixed.") && !talk.reads("make check") }
    }

    /// All rows of the turn at work stand in one cell. In the largest text the
    /// time of a step was drawn over its command there.
    @Test func everyRowOfACellHasItsWholeHeight() async throws {
        let computer = try await ScriptedComputer([:])
        defer { computer.stop() }
        let host = computer.host
        let terminal = Terminal(id: 5, host: host)
        let feed = terminal.chatFeed()
        let began = Date().timeIntervalSince1970 * 1000 - 180_000
        func step(_ id: String, _ of: [String: Any]) -> ChatItem {
            ChatItem(json: ["id": id, "kind": "step", "turn": "t", "at": 1].merging(of) { $1 })!
        }
        let steps = [
            step("a", ["verb": "read", "title": "Read", "short": "rows.rs", "state": "done"]),
            step("b", ["verb": "run", "title": "Running", "short": "cargo test", "state": "doing", "began": began]),
            step("c", ["verb": "read", "title": "Read", "short": "list.rs", "state": "done"]),
        ]
        func row(_ item: ChatItem) -> some View {
            ChatStep(item: item, open: false, host: host, terminal: terminal, feed: feed) {}
        }
        func height(_ view: some View) -> CGFloat {
            UIHostingController(rootView: view).sizeThatFits(in: CGSize(width: 370, height: 10_000)).height
        }
        let scene = try #require(UIApplication.shared.connectedScenes.lazy.compactMap { $0 as? UIWindowScene }.first)
        for type in [DynamicTypeSize.large, .accessibility5] {
            let told = Heights()
            let cell = ChatListColumn {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(steps) { item in
                        row(item).onGeometryChange(for: CGFloat.self) {
                            $0.size.height
                        } action: {
                            told.of[item.id] = $0
                        }
                    }
                }
            }
            .dynamicTypeSize(type)
            let root = UIHostingController(rootView: cell)
            let window = UIWindow(windowScene: scene)
            root.safeAreaRegions = []
            window.rootViewController = root
            window.frame = CGRect(x: 0, y: 0, width: 370, height: height(cell))
            window.isHidden = false
            defer {
                window.isHidden = true
                window.rootViewController = nil
            }
            for _ in 0..<100 where told.of.count < steps.count { try await Task.sleep(for: .milliseconds(20)) }
            for item in steps {
                let whole = height(ChatListColumn { row(item) }.dynamicTypeSize(type))
                let own = try #require(told.of[item.id])
                #expect(abs(own - whole) < 1, "\(item.id) at \(type): \(own) of \(whole)")
            }
        }
    }
}
