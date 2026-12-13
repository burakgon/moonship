import MoonshipBridge
import SwiftUI
import Testing

@testable import Moonship

struct DropTests {
    @Test func edgeAndPreviewUseTheSameCoordinates() {
        let size = CGSize(width: 234, height: 495)
        let points: [(CGPoint, Side)] = [
            (.init(x: 12, y: 246), .left), (.init(x: 226, y: 92), .right),
            (.init(x: 117, y: 4), .up), (.init(x: 117, y: 441), .down),
            (.init(x: 117, y: 247.5), .right),
        ]
        for (point, side) in points {
            #expect(Side.nearest(to: point, in: size) == side)
            #expect(side.preview(in: size).contains(point))
        }
        #expect(Side.nearest(to: .zero, in: .zero) == nil)
        #expect(Side.nearest(to: CGPoint(x: CGFloat.infinity, y: 1), in: size) == nil)
    }

    @Test func receivesARegularFileAndReleasesItsCopy() async throws {
        let files = FileManager.default
        let dir = URL.temporaryDirectory.appending(component: UUID().uuidString)
        try files.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? files.removeItem(at: dir) }
        let source = dir.appending(component: "Deneme ✓.md")
        let bytes = Data("private test".utf8)
        try bytes.write(to: source)
        var dropped: StagedDocument? = try await .receive(source)
        let staging = try #require(dropped?.directory)
        #expect(dropped?.file.name == source.lastPathComponent)
        #expect(dropped?.file.size == bytes.count)
        let orphan = staging.deletingLastPathComponent().appending(component: UUID().uuidString)
        try files.copyItem(at: source, to: orphan)
        try files.removeItem(at: source)
        #expect(try Data(contentsOf: staging.appending(component: source.lastPathComponent)) == bytes)
        dropped = nil
        #expect(!files.fileExists(atPath: staging.path))
        #expect(files.fileExists(atPath: orphan.path))
        StagedDocument.cleanPreviousLaunch()
        #expect(!files.fileExists(atPath: orphan.path))
        #expect(files.fileExists(atPath: dir.path))
        await #expect(throws: (any Error).self) { try await StagedDocument.receive(dir) }
        let link = dir.appending(component: "reference")
        try files.createSymbolicLink(at: link, withDestinationURL: dir)
        await #expect(throws: (any Error).self) { try await StagedDocument.receive(link) }
    }
}
