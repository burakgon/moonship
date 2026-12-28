import ImageIO
import MoonshipBridge
import UIKit
import UniformTypeIdentifiers

/// Pictures as an agent is shown them (0.48). No model is shown a photo as an iPhone keeps
/// it, HEIC, nor an AVIF, a TIFF or a BMP, and a provider refuses the whole message that has
/// one: a JPEG of it leaves the phone, upright. PNG, JPEG, GIF and WebP stay what they are.
/// A conversation sends all its pictures again with each request, and once it holds many of
/// them a provider refuses every request that has a larger one than these: a photo or a
/// screenshot leaves the phone no larger (0.52).
enum AgentPictures {
    /// The longest edge of one, in pixels. A smaller picture is not made larger.
    static let longest = 2000
    /// None is made of a picture with more pixels.
    static let most = 64 << 20

    enum Kind: Equatable {
        /// One that a model is shown, by what its bytes are.
        case shown(UTType)
        case unshown
    }

    private static let unshown: Set = [
        "public.heic", "public.heif", "public.heics", "public.heifs", "public.avci", "public.avif", "public.avis",
        "public.tiff", "com.microsoft.bmp",
    ]

    /// What a picture is by its own header, whatever its name says; nil of any other file.
    static func kind(of bytes: Data) -> Kind? {
        guard let source = CGImageSourceCreateWithData(bytes as CFData, nil),
            let told = CGImageSourceGetType(source), let type = UTType(told as String)
        else { return nil }
        if [.png, .jpeg, .gif, .webP].contains(type) { return .shown(type) }
        return unshown.contains(type.identifier) || type.conforms(to: .rawImage) ? .unshown : nil
    }

    /// The JPEG or PNG of a picture, no larger than they go: a JPEG on white where one can see
    /// through it. Of a photo with several pictures in it, a spatial one, the main one; none of
    /// a TIFF with several pages, nor of a picture that moves.
    static func made(_ type: UTType, of bytes: Data) -> Data? {
        guard let source = CGImageSourceCreateWithData(bytes as CFData, nil),
            let told = CGImageSourceGetType(source) as String?
        else { return nil }
        let one = [UTType.tiff, .png, .webP, .gif].map(\.identifier)
        if CGImageSourceGetCount(source) > 1, one.contains(told) { return nil }
        let main = CGImageSourceGetPrimaryImageIndex(source)
        guard let facts = CGImageSourceCopyPropertiesAtIndex(source, main, nil) as? [CFString: Any],
            let width = facts[kCGImagePropertyPixelWidth] as? Int,
            let height = facts[kCGImagePropertyPixelHeight] as? Int, width * height <= most
        else { return nil }
        let size: [CFString: Any] = [
            kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: longest,
        ]
        guard let seen = CGImageSourceCreateThumbnailAtIndex(source, main, size as CFDictionary),
            let space = CGColorSpace(name: CGColorSpace.sRGB),
            let paper = CGContext(
                data: nil, width: seen.width, height: seen.height, bitsPerComponent: 8, bytesPerRow: 0, space: space,
                bitmapInfo: (type == .png ? CGImageAlphaInfo.premultipliedLast : .noneSkipLast).rawValue)
        else { return nil }
        let whole = CGRect(x: 0, y: 0, width: seen.width, height: seen.height)
        if type != .png {
            paper.setFillColor(gray: 1, alpha: 1)
            paper.fill(whole)
        }
        paper.draw(seen, in: whole)
        let made = NSMutableData()
        guard let flat = paper.makeImage(),
            let file = CGImageDestinationCreateWithData(made, type.identifier as CFString, 1, nil)
        else { return nil }
        CGImageDestinationAddImage(file, flat, [kCGImageDestinationLossyCompressionQuality: 0.85] as CFDictionary)
        return CGImageDestinationFinalize(file) ? made as Data : nil
    }
}

/// Makes them beside the screen's own work, one at a time.
private actor Darkroom {
    static let own = Darkroom()

    func made(_ type: UTType, of bytes: Data) -> Data? {
        autoreleasepool { AgentPictures.made(type, of: bytes) }
    }
    func jpeg(of photo: UIImage) -> Data? {
        autoreleasepool { photo.jpegData(compressionQuality: 1).flatMap { AgentPictures.made(.jpeg, of: $0) } }
    }
}

extension Attachment {
    /// As it goes to an agent: itself, no larger than pictures go, or the JPEG of a picture that no model is
    /// shown. `why`: none could be made of it, and it goes as a file.
    func forAgent() async -> (file: Attachment, why: String?) {
        let jpeg = (name as NSString).deletingPathExtension + ".jpg"
        switch AgentPictures.kind(of: bytes) {
        case .shown(let type):
            // A PNG stays one: one may see through it.
            guard let size, max(size.width, size.height) > CGFloat(AgentPictures.longest),
                let made = await Darkroom.own.made(type == .png ? .png : .jpeg, of: bytes)
            else { return (self, nil) }
            return (Attachment(id: id, bytes: made, name: type == .png || type == .jpeg ? name : jpeg), nil)
        case .unshown:
            guard let made = await Darkroom.own.made(.jpeg, of: bytes) else {
                return (self, String(localized: "\(name) goes as a file: no JPEG could be made of it."))
            }
            return (Attachment(id: id, bytes: made, name: jpeg), nil)
        case nil: return (self, nil)
        }
    }

    /// What the camera took. The app has only its pixels.
    static func taken(_ photo: UIImage) async throws -> Attachment {
        guard let made = await Darkroom.own.jpeg(of: photo) else { throw CocoaError(.fileWriteUnknown) }
        return Attachment(bytes: made, name: "Photo.jpg")
    }

    /// The picture that was copied, as it was copied.
    @MainActor static func pasted() -> Attachment? {
        let board = UIPasteboard.general
        let kinds: Set = [UTType.png, .jpeg, .gif, .webP, .heic, .heif, .tiff, .bmp]
        // Looking at the kinds alone asks nobody whether Moonship may paste.
        let kind = board.types.first { UTType($0).map(kinds.contains) == true }
        let bytes = kind.flatMap { board.data(forPasteboardType: $0) } ?? board.image?.pngData()
        return bytes.flatMap { try? image($0, named: "Pasted") }
    }

    /// What it is said to be on the way to a chat: a picture that no model is shown is a file
    /// like any other.
    var type: String {
        switch AgentPictures.kind(of: bytes) {
        case .shown(let type): type.preferredMIMEType ?? "application/octet-stream"
        case .unshown: "application/octet-stream"
        case nil:
            UTType(filenameExtension: (name as NSString).pathExtension)?.preferredMIMEType ?? "application/octet-stream"
        }
    }
}
