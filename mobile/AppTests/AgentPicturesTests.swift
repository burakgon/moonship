import CoreGraphics
import ImageIO
import Testing
import UIKit
import UniformTypeIdentifiers

@testable import Moonship

/// What leaves the phone of a picture that no model is shown as it is (0.48).
@MainActor @Suite struct AgentPicturesTests {
    /// Pixels whose upper half is red and whose lower one is blue.
    private func drawn(_ width: Int, _ height: Int) throws -> CGImage {
        let paper = try #require(
            CGContext(
                data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0,
                space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue))
        for (color, y) in [
            (CGColor(srgbRed: 1, green: 0, blue: 0, alpha: 1), height / 2),
            (CGColor(srgbRed: 0, green: 0, blue: 1, alpha: 1), 0),
        ] {
            paper.setFillColor(color)
            paper.fill(CGRect(x: 0, y: y, width: width, height: height / 2))
        }
        return try #require(paper.makeImage())
    }

    private func file(_ image: CGImage, _ type: UTType, pages: Int = 1, orientation: Int = 1) throws -> Data {
        let made = NSMutableData()
        let file = try #require(CGImageDestinationCreateWithData(made, type.identifier as CFString, pages, nil))
        for _ in 0..<pages {
            CGImageDestinationAddImage(file, image, [kCGImagePropertyOrientation: orientation] as CFDictionary)
        }
        try #require(CGImageDestinationFinalize(file))
        return made as Data
    }

    /// The color of a picture at a part of its width and height.
    private func color(_ image: CGImage, _ x: Double, _ y: Double) throws -> [Int] {
        let pixel = try #require(
            image.cropping(
                to: CGRect(x: Int(Double(image.width) * x), y: Int(Double(image.height) * y), width: 1, height: 1)))
        var told = [UInt8](repeating: 0, count: 4)
        let paper = CGContext(
            data: &told, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4,
            space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)
        paper?.draw(pixel, in: CGRect(x: 0, y: 0, width: 1, height: 1))
        return told.prefix(3).map { $0 > 200 ? 1 : $0 < 55 ? 0 : -1 }
    }

    @Test func aPhotoAsAnIPhoneKeepsItLeavesItAsAJPEGUprightAndNoLargerThanAModelLooksAtOne() async throws {
        // Its first row is at the right as it is seen.
        let image = try drawn(3000, 1000)
        let kept = Attachment(bytes: try file(image, .heic, orientation: 6), name: "IMG_0001.HEIC")
        #expect(kept.type == "application/octet-stream")
        for photo in [
            await kept.forAgent().file,
            try await Attachment.taken(UIImage(cgImage: image, scale: 1, orientation: .right)),
        ] {
            #expect(["IMG_0001.jpg", "Photo.jpg"].contains(photo.name) && photo.type == "image/jpeg")
            let source = try #require(CGImageSourceCreateWithData(photo.bytes as CFData, nil))
            let facts = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any]
            #expect((facts?[kCGImagePropertyOrientation] as? Int ?? 1) == 1)
            let seen = try #require(CGImageSourceCreateImageAtIndex(source, 0, nil))
            #expect(seen.height == 2000 && abs(seen.width - 667) <= 1)
            #expect(try color(seen, 0.9, 0.5) == [1, 0, 0] && color(seen, 0.1, 0.5) == [0, 0, 1])
        }
    }

    @Test func whatAModelIsShownGoesAsItIsAndWhatNoJPEGCanBeMadeOfGoesAsAFile() async throws {
        let image = try drawn(2000, 40)
        // By what it is, and not by its name.
        let shot = Attachment(bytes: try file(image, .png), name: "shot.heic")
        let notes = Attachment(bytes: Data("BM is no picture".utf8), name: "notes.txt")
        for (one, type) in [(shot, "image/png"), (notes, "text/plain")] {
            let goes = await one.forAgent()
            #expect(goes.file.bytes == one.bytes && goes.file.name == one.name && goes.why == nil)
            #expect(goes.file.type == type)
        }
        let scan = Attachment(bytes: try file(image, .tiff, pages: 2), name: "scan.tiff")
        let goes = await scan.forAgent()
        #expect(goes.file.bytes == scan.bytes && goes.file.type == "application/octet-stream")
        #expect(goes.why == String(localized: "\("scan.tiff") goes as a file: no JPEG could be made of it."))
        #expect(await Attachment(bytes: try file(image, .tiff), name: "scan.tiff").forAgent().file.type == "image/jpeg")
    }

    /// A conversation with many pictures is refused whole for one that is larger.
    @Test func aScreenshotAndAPhotoGoNoLargerThanAConversationMayHoldMany() async throws {
        let image = try drawn(1290, 2796)
        for (type, name) in [(UTType.png, "IMG_2.PNG"), (.jpeg, "IMG_3.JPG")] {
            let shot = Attachment(bytes: try file(image, type), name: name)
            let goes = await shot.forAgent()
            #expect(goes.file.id == shot.id && goes.file.name == name && goes.why == nil)
            #expect(goes.file.type == type.preferredMIMEType && goes.file.size == CGSize(width: 923, height: 2000))
            let seen = try #require(
                CGImageSourceCreateWithData(goes.file.bytes as CFData, nil).flatMap {
                    CGImageSourceCreateImageAtIndex($0, 0, nil)
                })
            #expect(try color(seen, 0.5, 0.1) == [1, 0, 0] && color(seen, 0.5, 0.9) == [0, 0, 1])
        }
        // One that lay as it was taken stands as it was held, and a thin one keeps a pixel.
        let held = Attachment(bytes: try file(image, .jpeg, orientation: 6), name: "IMG_4.JPG")
        #expect(await held.forAgent().file.size == CGSize(width: 2000, height: 923))
        let line = Attachment(bytes: try file(try drawn(4001, 2), .png), name: "line.png")
        #expect(await line.forAgent().file.size == CGSize(width: 2000, height: 1))
        // What moves stays as it is, however large.
        let moves = Attachment(bytes: try file(image, .gif, pages: 2), name: "moves.gif")
        #expect(await moves.forAgent().file.bytes == moves.bytes)
    }

    /// Through what one saw through one sees still.
    @Test func aPNGOneSeesThroughStaysOne() async throws {
        let paper = try #require(
            CGContext(
                data: nil, width: 3000, height: 1500, bitsPerComponent: 8, bytesPerRow: 0,
                space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
        paper.setFillColor(CGColor(srgbRed: 1, green: 0, blue: 0, alpha: 1))
        paper.fill(CGRect(x: 0, y: 0, width: 1500, height: 1500))
        let mark = Attachment(bytes: try file(try #require(paper.makeImage()), .png), name: "mark.png")
        let goes = await mark.forAgent().file
        #expect(goes.type == "image/png" && goes.size == CGSize(width: 2000, height: 1000))
        let seen = try #require(UIImage(data: goes.bytes)?.cgImage)
        var told = [UInt8](repeating: 0, count: 8)
        let two = CGContext(
            data: &told, width: 2, height: 1, bitsPerComponent: 8, bytesPerRow: 8,
            space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
        // Each of the two is one pixel of its half, not what the halves make together.
        two?.interpolationQuality = .none
        two?.draw(seen, in: CGRect(x: 0, y: 0, width: 2, height: 1))
        #expect(told[3] > 250 && told[7] < 5)
    }
}
