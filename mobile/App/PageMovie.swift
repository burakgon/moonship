import AVFoundation
import CoreGraphics
import CoreVideo
import Foundation

/// Only the web view supplies pixels. There is no screen recording
/// session or audio track. Keep the video canvas stable through a fold.
actor PageMovie {
    private let writer: AVAssetWriter
    private let receiver: AVAssetWriterInput.PixelBufferReceiver
    private let pool: CVMutablePixelBuffer.Pool
    private let width, height: Int
    private var count = 0
    private var last = CMTime.zero

    init(url: URL, width: Int, height: Int) throws {
        guard width >= 2, height >= 2, width <= 1920, height <= 1920,
            width % 2 == 0, height % 2 == 0
        else { throw CocoaError(.fileWriteUnknown) }
        self.width = width
        self.height = height
        let format = CVPixelBufferCreationAttributes(
            pixelFormatType: .init(rawValue: kCVPixelFormatType_32BGRA),
            size: .init(width: width, height: height))
        pool = try CVMutablePixelBuffer.Pool(pixelBufferAttributes: format)
        let media = try AVAssetWriter(outputURL: url, fileType: .mp4)
        let settings: [String: Any] = [
            AVVideoCodecKey: AVVideoCodecType.h264,
            AVVideoWidthKey: width, AVVideoHeightKey: height,
            AVVideoCompressionPropertiesKey: [
                AVVideoExpectedSourceFrameRateKey: 12, AVVideoAverageBitRateKey: 2_400_000,
                AVVideoMaxKeyFrameIntervalKey: 24, AVVideoAllowFrameReorderingKey: false,
            ],
        ]
        let input = AVAssetWriterInput(mediaType: .video, outputSettings: settings)
        guard media.canAdd(input) else { throw CocoaError(.fileWriteUnknown) }
        receiver = media.inputPixelBufferReceiver(for: input, pixelBufferAttributes: format)
        try media.start()
        media.startSession(atSourceTime: .zero)
        writer = media
    }

    func append(_ image: CGImage, at interval: Double) async throws {
        try Task.checkCancellation()
        let time = count == 0 ? .zero : CMTime(seconds: min(60, interval), preferredTimescale: 600)
        guard count == 0 || time > last else { return }
        var buffer = try pool.makeMutablePixelBuffer()
        let width = self.width
        let height = self.height
        try buffer.accessUnsafeMutableRawPlaneBytes { planes in
            let alpha = CGImageAlphaInfo.premultipliedFirst.rawValue | CGBitmapInfo.byteOrder32Little.rawValue
            guard let plane = planes.first, let address = plane.bytes.baseAddress,
                let context = CGContext(
                    data: address, width: width, height: height, bitsPerComponent: 8,
                    bytesPerRow: plane.properties.bytesPerRow, space: CGColorSpaceCreateDeviceRGB(),
                    bitmapInfo: alpha)
            else { throw CocoaError(.fileWriteUnknown) }
            let bounds = CGRect(x: 0, y: 0, width: width, height: height)
            context.setFillColor(CGColor(gray: 0.06, alpha: 1))
            context.fill(bounds)
            let ratio = min(bounds.width / CGFloat(image.width), bounds.height / CGFloat(image.height))
            let w = CGFloat(image.width) * ratio
            let h = CGFloat(image.height) * ratio
            context.interpolationQuality = .medium
            context.draw(image, in: CGRect(x: (bounds.width - w) / 2, y: (bounds.height - h) / 2, width: w, height: h))
        }
        // The producer captures one page at a time. Suspend it while the
        // encoder is busy so even a final portrait frame survives a fold.
        try await receiver.append(CVReadOnlyPixelBuffer(buffer), with: time)
        last = time
        count += 1
    }

    func finish(at interval: Double) async throws -> Int {
        guard count > 0 else {
            writer.cancelWriting()
            throw CocoaError(.fileWriteUnknown)
        }
        writer.endSession(
            atSourceTime: CMTime(seconds: min(60, max(last.seconds + 1.0 / 60, interval)), preferredTimescale: 600))
        receiver.finish()
        await writer.finishWriting()
        guard writer.status == .completed else { throw writer.error ?? CocoaError(.fileWriteUnknown) }
        return count
    }

    func cancel() {
        if writer.status == .writing { writer.cancelWriting() }
    }
}
