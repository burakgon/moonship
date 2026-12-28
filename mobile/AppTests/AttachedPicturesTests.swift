import ImageIO
import SwiftUI
import Testing
import UniformTypeIdentifiers

@testable import Moonship

/// A picture that goes along with a field's words: seen over them, large at a press.
@MainActor @Suite(.serialized) struct AttachedPicturesTests {
    /// A picture of these pixels, with the way it was held.
    static func picture(_ wide: Int, _ high: Int, held: Int = 1, name: String = "ring.jpg") throws
        -> Moonship.Attachment
    {
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        let drawn = UIGraphicsImageRenderer(size: CGSize(width: wide, height: high), format: format).image { page in
            UIColor.systemTeal.setFill()
            page.fill(CGRect(x: 0, y: 0, width: wide, height: high))
        }
        let data = NSMutableData()
        let type = UTType.jpeg.identifier as CFString
        let to = try #require(CGImageDestinationCreateWithData(data as CFMutableData, type, 1, nil))
        CGImageDestinationAddImage(
            to, try #require(drawn.cgImage), [kCGImagePropertyOrientation: held] as CFDictionary)
        #expect(CGImageDestinationFinalize(to))
        return Moonship.Attachment(bytes: data as Data, name: name)
    }

    @Test func itSaysHowLargeItIsAsItWasHeld() throws {
        #expect(try Self.picture(400, 300).size == CGSize(width: 400, height: 300))
        #expect(try Self.picture(400, 300, held: 6).size == CGSize(width: 300, height: 400))
        #expect(Moonship.Attachment(bytes: Data("notes".utf8), name: "ring.png").size == nil)
        #expect(Moonship.Attachment(bytes: Data(), name: "ring.png").size == nil)
        let page = UIGraphicsPDFRenderer(bounds: CGRect(x: 0, y: 0, width: 80, height: 80)).pdfData { $0.beginPage() }
        #expect(Moonship.Attachment(bytes: page, name: "ring.pdf").size == nil)
    }

    @Test func itsTileIsAsWideAsItIsBetweenATallOneAndOneThatLies() {
        #expect(AttachedPicture.wide(CGSize(width: 300, height: 300)) == 64)
        #expect(AttachedPicture.wide(CGSize(width: 300, height: 3000)) == 48)
        #expect(AttachedPicture.wide(CGSize(width: 3000, height: 300)) == 96)
        #expect(AttachedPicture.wide(CGSize(width: 400, height: 320)) == 80)
    }

    @Test func aPressShowsItLargeAndItsCrossTakesItOut() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let (ring, other) = (try Self.picture(400, 300), try Self.picture(300, 400, name: "other.jpg"))
        talk.feed.attached = [ring, Moonship.Attachment(bytes: Data("a".utf8), name: "notes.txt"), other]
        try await talk.until { talk.shows("attached-picture") }
        let frame = try #require(talk.frame("attached-picture"))
        #expect(abs(frame.height - 64) < 1 && abs(frame.width - 64 * 4 / 3) < 1)
        try await talk.press("attached-picture")
        let looked = try #require(talk.fleet.picker.looked)
        #expect(looked.first == ring.id && looked.files.map(\.name) == ["ring.jpg", "other.jpg"])
        talk.fleet.picker.looked = nil
        try await talk.press(label: String(localized: "Remove \("ring.jpg")"))
        try await talk.until { talk.feed.attached.map(\.name) == ["notes.txt", "other.jpg"] }
        #expect(AttachedLooked(talk.feed.attached, first: ring.id) == nil)
    }
}
