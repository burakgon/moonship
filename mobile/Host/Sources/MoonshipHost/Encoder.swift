import CoreMedia
import CoreVideo
import Foundation
import MoonshipLink
import VideoToolbox

/// CVPixelBuffer is retained until VideoToolbox consumes it. The stream
/// delivers read-only IOSurfaces and never mutates an in-flight frame.
struct CaptureSample: @unchecked Sendable {
    let image: CVPixelBuffer
    let micros: UInt64
    init(_ image: CVPixelBuffer) {
        self.image = image
        micros = DispatchTime.now().uptimeNanoseconds / 1000
    }
}

actor LiveEncoder {
    private let session: VTCompressionSession
    private let rate: Int
    private var bitRate: Int
    private var keyRequired = true
    init(header: VideoHeader, bits: Int) throws {
        guard header.valid else { throw LinkFailure.invalid }
        rate = header.rate
        bitRate = bits
        var built: VTCompressionSession?
        for hardware in [true, false] {
            let options =
                hardware
                ? [
                    kVTVideoEncoderSpecification_EnableLowLatencyRateControl: true,
                    kVTVideoEncoderSpecification_EnableHardwareAcceleratedVideoEncoder: true,
                ] as CFDictionary : nil
            let status = VTCompressionSessionCreate(
                allocator: nil, width: Int32(header.width), height: Int32(header.height),
                codecType: kCMVideoCodecType_H264, encoderSpecification: options, imageBufferAttributes: nil,
                compressedDataAllocator: nil, outputCallback: nil, refcon: nil, compressionSessionOut: &built)
            if status == noErr, built != nil { break }
        }
        guard let built else { throw LinkFailure.unavailable }
        session = built
        guard VTSessionSetProperty(built, key: kVTCompressionPropertyKey_RealTime, value: kCFBooleanTrue) == noErr,
            VTSessionSetProperty(built, key: kVTCompressionPropertyKey_AllowFrameReordering, value: kCFBooleanFalse)
                == noErr
        else { throw LinkFailure.unavailable }
        VTSessionSetProperty(built, key: kVTCompressionPropertyKey_ExpectedFrameRate, value: NSNumber(value: rate))
        VTSessionSetProperty(built, key: kVTCompressionPropertyKey_AverageBitRate, value: NSNumber(value: bits))
        VTSessionSetProperty(built, key: kVTCompressionPropertyKey_MaxFrameDelayCount, value: 0 as NSNumber)
        VTSessionSetProperty(
            built, key: kVTCompressionPropertyKey_MaxKeyFrameInterval, value: NSNumber(value: rate * 2))
        VTSessionSetProperty(built, key: kVTCompressionPropertyKey_MaxKeyFrameIntervalDuration, value: 2 as NSNumber)
        VTSessionSetProperty(
            built, key: kVTCompressionPropertyKey_ProfileLevel, value: kVTProfileLevel_H264_High_AutoLevel)
        guard VTCompressionSessionPrepareToEncodeFrames(built) == noErr else { throw LinkFailure.unavailable }
    }
    /// Pay the one-time VideoToolbox registration cost when sharing
    /// is enabled, with no display access, capture buffers or network I/O.
    static func prepare() async {
        let small = VideoHeader(width: 320, height: 180, rate: 30, allowsInput: false)
        guard let encoder = try? LiveEncoder(header: small, bits: 500_000) else { return }
        await encoder.stop()
    }
    func stop() { VTCompressionSessionInvalidate(session) }

    func encode(_ frame: CaptureSample, number: UInt64, bits: Int) async throws -> VideoFrame? {
        if bits != bitRate {
            VTSessionSetProperty(session, key: kVTCompressionPropertyKey_AverageBitRate, value: NSNumber(value: bits))
            bitRate = bits
        }
        let time = CMTime(value: Int64(frame.micros), timescale: 1_000_000)
        let props = keyRequired ? [kVTEncodeFrameOptionKey_ForceKeyFrame: true] as CFDictionary : nil
        let answer: VideoFrame? = try await withCheckedThrowingContinuation { result in
            let status = VTCompressionSessionEncodeFrame(
                session, imageBuffer: frame.image, presentationTimeStamp: time,
                duration: CMTime(value: 1, timescale: Int32(rate)), frameProperties: props, infoFlagsOut: nil
            ) { status, _, sample in
                guard status == noErr else {
                    result.resume(throwing: LinkFailure.unavailable)
                    return
                }
                guard let sample else {
                    result.resume(returning: nil)
                    return
                }
                result.resume(with: Result { try Self.accessUnit(sample, number: number, micros: frame.micros) })
            }
            if status != noErr { result.resume(throwing: LinkFailure.unavailable) }
        }
        if let answer, keyRequired {
            guard !answer.setup.isEmpty else { throw LinkFailure.invalid }
            keyRequired = false
        }
        return answer
    }

    private static func accessUnit(_ sample: CMSampleBuffer, number: UInt64, micros: UInt64) throws -> VideoFrame {
        guard let format = sample.formatDescription, let block = sample.dataBuffer,
            (5...VideoFrame.maximum).contains(block.dataLength), sample.numSamples == 1
        else { throw LinkFailure.invalid }
        let sync = sample.sampleAttachments[0][.notSync] as? Bool != true
        let setup: [Data] = sync ? Array(format.parameterSets) : []
        var payload = Data(count: block.dataLength)
        try payload.withUnsafeMutableBytes { try block.copyDataBytes(to: $0) }
        return VideoFrame(number: number, micros: micros, setup: setup, payload: payload)
    }
}
