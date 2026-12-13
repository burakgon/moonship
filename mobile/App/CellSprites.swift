import CoreText
import UIKit

/// The same box and block rasterizer as the desktop. There are 160 masks
/// at most per font and scale. Color, dimming and inverse video are applied
/// by the painter so an ANSI color change needs no new bitmap.
final class CellSprites {
    private let width, height: Int
    private let thickness: UInt16
    private var masks: [UInt32: CGImage] = [:]

    init(cell: CGSize, font: UIFont, scale: CGFloat) {
        width = max(1, Int((cell.width * scale).rounded()))
        height = max(1, Int((cell.height * scale).rounded()))
        thickness = UInt16(clamping: max(1, Int(ceil(CTFontGetUnderlineThickness(font as CTFont) * scale))))
    }

    func mask(_ code: UInt32) -> CGImage? {
        guard (0x2500...0x259F).contains(code), width <= 256, height <= 512 else { return nil }
        if let cached = masks[code] { return cached }
        var pixels = Data(count: width * height)
        let drawn = pixels.withUnsafeMutableBytes { bytes in
            ms_sprite(
                code, UInt16(width), UInt16(height), thickness, bytes.bindMemory(to: UInt8.self).baseAddress,
                bytes.count)
        }
        // An image mask uses 0 for fully painted and 1 for clear.
        guard drawn != 0, let provider = CGDataProvider(data: pixels as CFData),
            let mask = CGImage(
                maskWidth: width, height: height, bitsPerComponent: 8, bitsPerPixel: 8,
                bytesPerRow: width, provider: provider, decode: [1, 0], shouldInterpolate: false)
        else { return nil }
        masks[code] = mask
        return mask
    }

    func draw(_ mask: CGImage, in rect: CGRect, using context: CGContext) {
        context.saveGState()
        context.setShouldAntialias(false)
        context.interpolationQuality = .none
        context.scaleBy(x: 1, y: -1)
        context.draw(mask, in: CGRect(x: rect.minX, y: -rect.maxY, width: rect.width, height: rect.height))
        context.restoreGState()
    }
}
