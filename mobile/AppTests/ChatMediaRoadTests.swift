import AVFoundation
import Foundation
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// A sound of a chat comes to the player stretch by stretch. It is read and never played here.
@MainActor @Suite struct ChatMediaRoadTests {
    /// Eight thousand still moments a second, sixteen bits each, for so many seconds.
    private static func sound(seconds: Int) -> Data {
        var all = Data("RIFF".utf8)
        func put(_ number: Int, _ bytes: Int) { all.append(contentsOf: (0..<bytes).map { UInt8(truncatingIfNeeded: number >> ($0 * 8)) }) }
        let size = seconds * 16_000
        put(36 + size, 4)
        all.append(Data("WAVEfmt ".utf8))
        for (number, bytes) in [(16, 4), (1, 2), (1, 2), (8000, 4), (16_000, 4), (2, 2), (16, 2)] { put(number, bytes) }
        all.append(Data("data".utf8))
        put(size, 4)
        return all + Data(count: size)
    }

    /// The computer's side: it brings no more than `most` in one answer.
    @MainActor private final class There {
        var all: Data
        var stamp = "one", most = Int.max
        private(set) var asked = [(from: Int, most: Int)]()
        private(set) var under = 0, highest = 0
        var refuses: String?

        init(_ all: Data) { self.all = all }

        func ask(_ from: Int, _ most: Int, _ key: String) async throws -> ChatMediaPart {
            asked.append((from, most))
            under += 1
            highest = max(highest, under)
            defer { under -= 1 }
            try await Task.sleep(for: .milliseconds(5))
            if let refuses { throw ChatFailure.refused(refuses) }
            return ChatMediaPart(data: all.dropFirst(from).prefix(min(most, self.most)), bytes: all.count, from: from, stamp: stamp)
        }
    }

    private func media(_ bytes: Int) throws -> ChatMedia {
        let item = ChatItem(json: [
            "id": "x", "kind": "text", "at": 1, "text": "Hear it.",
            "media": [["n": 0, "file": "/orbit/a.wav", "type": "audio/wav", "play": "sound", "bytes": bytes]],
        ])
        return try #require(item?.media.first)
    }

    @Test func thePlayerHasItWholeAndNoMoreThanThreeAreUnderWay() async throws {
        let there = There(Self.sound(seconds: 90))
        there.most = 100_000
        let road = try ChatMediaRoad(media(there.all.count), ask: there.ask) { _ in }
        defer { road.end() }
        let length = try await road.asset.load(.duration)
        #expect(abs(length.seconds - 90) < 0.1 && there.highest <= ChatMediaRoad.atOnce && road.lost == nil)
        #expect(there.asked.allSatisfy { $0.most <= ChatMediaRoad.stretch })
        // All of it as a player reads it.
        let track = try #require(try await road.asset.loadTracks(withMediaType: .audio).first)
        #expect(try await track.load(.timeRange).duration.seconds > 89)
    }

    @Test func whyNothingCameIsSaid() async throws {
        let there = There(Self.sound(seconds: 2))
        there.refuses = "The file is no longer there."
        let road = try ChatMediaRoad(media(there.all.count), ask: there.ask) { _ in }
        defer { road.end() }
        await #expect(throws: (any Error).self) { try await road.asset.load(.duration) }
        #expect(road.lost != nil)
    }
}
