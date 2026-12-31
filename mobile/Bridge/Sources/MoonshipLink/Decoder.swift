import CoreMedia
import CoreVideo
import Foundation
import VideoToolbox

// The VT callback transfers a retained image. Its pixels are immutable;
// clients may put the same buffer on the display without a bitmap copy.
public final class DecodedImage: @unchecked Sendable {
    public let image: CVPixelBuffer
    public let number: UInt64
    init(_ image: CVPixelBuffer, number: UInt64) {
        self.image = image
        self.number = number
    }

    public func displaySample() throws -> CMSampleBuffer {
        let timing = CMSampleTimingInfo(
            duration: .invalid, presentationTimeStamp: CMClockGetTime(CMClockGetHostTimeClock()),
            decodeTimeStamp: .invalid)
        let sample = try CMSampleBuffer(
            imageBuffer: image, formatDescription: CMVideoFormatDescription(imageBuffer: image),
            sampleTiming: timing)
        sample.sampleAttachments[0][.displayImmediately] = true
        return sample
    }
}

/// A single ordered decoder per live view. Decode each reference frame,
/// but allow the UI to skip a late paint without losing H.264 state.
public actor LiveDecoder {
    /// What the pictures are said to be; none for those of a simulator or an
    /// emulator, which say it themselves and change as it is turned.
    private let header: VideoHeader?
    private var format: CMVideoFormatDescription?
    private var parameters = [Data]()
    private var session: VTDecompressionSession?
    /// The number of the next picture. Without a header it begins with any
    /// that has all a decoder needs.
    private var next: UInt64?
    public init(_ header: VideoHeader) throws {
        guard header.valid else { throw LinkFailure.invalid }
        self.header = header
        next = 1
    }
    public init() { header = nil }

    private func configure(_ setup: [Data]) throws {
        if setup.isEmpty || setup == parameters { return }
        let description = try CMVideoFormatDescription(h264ParameterSets: setup, nalUnitHeaderLength: 4)
        let dimensions = CMVideoFormatDescriptionGetDimensions(description)
        let (width, height) = (Int(dimensions.width), Int(dimensions.height))
        guard header.map({ width == $0.width && height == $0.height }) ?? (max(width, height) <= 4096) else {
            throw LinkFailure.invalid
        }
        // Let Core Image sample the decoder's NV12 planes directly. Without
        // this, repeated 1600 × 1000 frames can accumulate hundreds of
        // temporary IOSurfaces on the Duo simulator.
        let options: [CFString: Any] = [
            kCVPixelBufferPixelFormatTypeKey: kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange,
            kCVPixelBufferMetalCompatibilityKey: true,
        ]
        var created: VTDecompressionSession?
        let status = VTDecompressionSessionCreate(
            allocator: nil, formatDescription: description, decoderSpecification: nil,
            imageBufferAttributes: options as CFDictionary, outputCallback: nil, decompressionSessionOut: &created)
        guard status == noErr, let created else { throw LinkFailure.unavailable }
        VTSessionSetProperty(created, key: kVTDecompressionPropertyKey_RealTime, value: kCFBooleanTrue)
        if let session { VTDecompressionSessionInvalidate(session) }
        format = description
        session = created
        parameters = setup
    }

    public func decode(_ frame: VideoFrame) async throws -> DecodedImage {
        let follows = next.map { frame.number == $0 || header == nil && frame.number > $0 && !frame.setup.isEmpty }
        guard follows ?? !frame.setup.isEmpty, frame.payload.count <= VideoFrame.maximum,
            frame.micros < UInt64(Int64.max)
        else { throw LinkFailure.invalid }
        try configure(frame.setup)
        guard let format, let session else { throw LinkFailure.invalid }
        let block = try CMBlockBuffer(length: frame.payload.count)
        try frame.payload.withUnsafeBytes { try block.replaceDataBytes(with: $0) }
        let timing = CMSampleTimingInfo(
            duration: CMTime(value: 1, timescale: Int32(header?.rate ?? 60)),
            presentationTimeStamp: CMTime(value: Int64(frame.micros), timescale: 1_000_000), decodeTimeStamp: .invalid)
        let sample = try CMSampleBuffer(
            dataBuffer: block, formatDescription: format, numSamples: 1, sampleTimings: [timing],
            sampleSizes: [frame.payload.count])
        if frame.setup.isEmpty { sample.sampleAttachments[0][.notSync] = true }
        next = frame.number &+ 1
        return try await withCheckedThrowingContinuation { result in
            let status = VTDecompressionSessionDecodeFrame(
                session, sampleBuffer: sample,
                flags: [._EnableAsynchronousDecompression],
                infoFlagsOut: nil
            ) { code, _, image, _, _, _ in
                guard code == noErr, let image else {
                    result.resume(throwing: LinkFailure.invalid)
                    return
                }
                result.resume(returning: DecodedImage(image, number: frame.number))
            }
            if status != noErr { result.resume(throwing: LinkFailure.invalid) }
        }
    }

    public func stop() {
        if let session { VTDecompressionSessionInvalidate(session) }
        session = nil
        format = nil
        parameters = []
    }
}
