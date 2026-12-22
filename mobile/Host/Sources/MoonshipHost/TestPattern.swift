#if DEBUG
    import CoreGraphics
    import CoreText
    import CoreVideo
    import Foundation
    import MoonshipLink
    import Synchronization

    final class TestPointer: Sendable {
        private let point = Mutex<CGPoint?>(nil)
        var value: CGPoint? { point.withLock { $0 } }
        func set(_ value: CGPoint) { point.withLock { $0 = value } }
    }

    /// An owned test pattern. All loopback UI and performance tests use
    /// this path, even on a Mac with a screen capture grant.
    enum TestPattern {
        static func ink(_ value: UInt32) -> CGColor {
            CGColor(
                red: CGFloat((value >> 16) & 255) / 255, green: CGFloat((value >> 8) & 255) / 255,
                blue: CGFloat(value & 255) / 255, alpha: 1)
        }

        /// One picture of a header's size, drawn from the bottom left up.
        static func draw(_ header: VideoHeader, _ paint: (CGContext, CGSize) -> Void) throws -> CaptureSample {
            let w = header.width
            let h = header.height
            var buffer: CVPixelBuffer?
            let attributes: [CFString: Any] = [
                kCVPixelBufferIOSurfacePropertiesKey: [:], kCVPixelBufferCGImageCompatibilityKey: true,
            ]
            guard header.valid,
                CVPixelBufferCreate(nil, w, h, kCVPixelFormatType_32BGRA, attributes as CFDictionary, &buffer)
                    == kCVReturnSuccess,
                let buffer
            else { throw LinkFailure.unavailable }
            CVPixelBufferLockBaseAddress(buffer, [])
            defer { CVPixelBufferUnlockBaseAddress(buffer, []) }
            guard
                let context = CGContext(
                    data: CVPixelBufferGetBaseAddress(buffer), width: w, height: h, bitsPerComponent: 8,
                    bytesPerRow: CVPixelBufferGetBytesPerRow(buffer), space: CGColorSpaceCreateDeviceRGB(),
                    bitmapInfo: CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue)
            else { throw LinkFailure.unavailable }
            paint(context, CGSize(width: w, height: h))
            return CaptureSample(buffer)
        }

        static func sample(_ header: VideoHeader, index: Int, pointer: CGPoint? = nil) throws -> CaptureSample {
            try draw(header) { context, whole in
                let width = whole.width
                let height = whole.height
                let size = min(width, height)
                func label(_ value: String, at x: CGFloat, _ y: CGFloat, scale: CGFloat, color: UInt32) {
                    let attributes =
                        [
                            kCTFontAttributeName: CTFontCreateWithName("Menlo-Bold" as CFString, scale * size, nil),
                            kCTForegroundColorAttributeName: ink(color),
                        ] as CFDictionary
                    let text = CFAttributedStringCreate(nil, value as CFString, attributes)!
                    context.textPosition = CGPoint(x: x * width, y: y * height)
                    CTLineDraw(CTLineCreateWithAttributedString(text), context)
                }
                context.setFillColor(ink(0x0c1423))
                context.fill(CGRect(x: 0, y: 0, width: width, height: height))
                let colors: [UInt32] = [0x9ab7ff, 0x6de3ca, 0xd9c4ff, 0xf0a971]
                label("MOONSHIP    /    LIVE", at: 0.09, 0.83, scale: 0.037, color: 0x9ab7ff)
                label("Orbit", at: 0.085, 0.65, scale: 0.124, color: 0xf7fbff)
                label(
                    String(format: "%06d   •   H.264   /   QUIC", index), at: 0.09, 0.55, scale: 0.040,
                    color: 0xc6d6e9)
                for row in 0..<4 {
                    let y = height * (0.39 - CGFloat(row) * 0.09)
                    let inset = width * 0.09
                    let segment = CGRect(x: inset, y: y, width: width * 0.82, height: size * 0.041)
                    context.setFillColor(ink(0x1d2b41))
                    context.fill(segment)
                    let progress = (sin(CGFloat(index) * 0.052 + CGFloat(row)) + 1) * 0.37 + 0.18
                    context.setFillColor(ink(colors[row]))
                    context.fill(CGRect(x: inset, y: y, width: segment.width * progress, height: segment.height))
                }
                if let pointer {
                    context.setStrokeColor(ink(0xfbf4ab))
                    context.setLineWidth(4)
                    context.strokeEllipse(
                        in: CGRect(
                            x: pointer.x * width - size * 0.04, y: (1 - pointer.y) * height - size * 0.04,
                            width: size * 0.08, height: size * 0.08))
                }
            }
        }
    }
#endif
