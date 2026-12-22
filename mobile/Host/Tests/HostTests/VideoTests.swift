import CoreVideo
import Foundation
import Metal
import MoonshipLink
import Testing

@testable import MoonshipHost

#if DEBUG
    @Suite(.serialized)
    struct VideoTests {
        @Test func lowLatencyH264WithRealPixelBuffers() async throws {
            let header = VideoHeader(width: 1280, height: 720, rate: 60, allowsInput: false)
            let quality = LiveQuality.adaptive
            let encoder = try LiveEncoder(header: header, bits: quality.bits)
            let decoder = try LiveDecoder(header)
            var times = [Double]()
            var bytes = 0
            for number in 1...120 {
                let source = try TestPattern.sample(header, index: number)
                let start = DispatchTime.now().uptimeNanoseconds
                let result = try await encoder.encode(source, number: UInt64(number), bits: quality.bits)
                let encoded = try #require(result)
                let wire = try encoded.encode()
                #expect(try LinkMessage.size(wire.prefix(4), maximum: VideoFrame.maximum) == wire.count - 4)
                let parsed = try VideoFrame.decode(wire.dropFirst(4))
                #expect(encoded == parsed)
                let image = try await decoder.decode(parsed)
                times.append(Double(DispatchTime.now().uptimeNanoseconds - start) / 1e6)
                #expect(CVPixelBufferGetWidth(image.image) == header.width)
                #expect(CVPixelBufferGetHeight(image.image) == header.height)
                #expect(try image.displaySample().isValid)
                if number == 1 { try verifyMetalPlanes(image.image) }
                CVPixelBufferLockBaseAddress(image.image, .readOnly)
                let ptr = try #require(CVPixelBufferGetBaseAddressOfPlane(image.image, 0))
                let pitch = CVPixelBufferGetBytesPerRowOfPlane(image.image, 0)
                let dark = ptr.load(fromByteOffset: pitch * 10 + 10, as: UInt8.self)
                let bright = ptr.load(fromByteOffset: pitch * 424 + 136, as: UInt8.self)
                CVPixelBufferUnlockBaseAddress(image.image, .readOnly)
                #expect(Int(bright) > Int(dark) + 80)
                bytes += wire.count
            }
            let sorted = times.sorted()
            print(
                "CHECK codec frames \(times.count) bytes \(bytes) ms p50 \(sorted[59]) p95 \(sorted[113]) max \(sorted[119]) first \(times[0])"
            )
            await decoder.stop()
            await encoder.stop()
        }

        private func verifyMetalPlanes(_ image: CVPixelBuffer) throws {
            guard let device = MTLCreateSystemDefaultDevice() else { return }
            try #require(CVPixelBufferGetIOSurface(image) != nil)
            try #require(CVPixelBufferGetPlaneCount(image) == 2)
            var created: CVMetalTextureCache?
            try #require(CVMetalTextureCacheCreate(nil, nil, device, nil, &created) == kCVReturnSuccess)
            let cache = try #require(created)
            for (plane, format) in [MTLPixelFormat.r8Unorm, .rg8Unorm].enumerated() {
                var texture: CVMetalTexture?
                let status = CVMetalTextureCacheCreateTextureFromImage(
                    nil, cache, image, nil, format, CVPixelBufferGetWidthOfPlane(image, plane),
                    CVPixelBufferGetHeightOfPlane(image, plane), plane, &texture)
                try #require(status == kCVReturnSuccess)
                let planeTexture = try #require(texture)
                #expect(CVMetalTextureGetTexture(planeTexture)?.pixelFormat == format)
            }
        }

        @Test func rejectMalformedFramesAndUnboundedInput() throws {
            let valid = VideoFrame(
                number: 1, micros: 0, setup: [Data([7]), Data([8])], payload: Data([0, 0, 0, 1, 5]))
            let body = try valid.encode().dropFirst(4)
            for length in 0..<body.count {
                #expect(throws: (any Error).self) { try VideoFrame.decode(body.prefix(length)) }
            }
            #expect(throws: LinkFailure.invalid) { try VideoFrame.decode(body + Data([0xff, 0xff, 0xff, 0xff])) }
            #expect(!ControlPacket(.click, x: -1).valid)
            #expect(!ControlPacket(.type, text: String(repeating: "👋", count: 257)).valid)
            #expect(!ControlPacket(.scroll, dy: .infinity).valid)
            #expect(!ControlPacket(.key).valid)
            #expect(ControlPacket(.drag, x: 0.1, y: 0.1, dx: 0.9, dy: 0.2).valid)
        }

        @Test func aLongTextIsTypedInPartsAndKeepsItsCharacters() {
            let family = "👨‍👩‍👧‍👦"
            #expect("".parts(atMost: 20).isEmpty)
            #expect("bir\r\niki".parts(atMost: 20) == ["bir\r\niki"])
            for text in [
                String(repeating: "ağaç ", count: 300), String(repeating: family, count: 90),
                "a" + String(repeating: "\u{301}", count: 700) + " b", " ", "\n\n",
            ] {
                for limit in [20, 512] {
                    let parts = text.parts(atMost: limit)
                    #expect(parts.joined().unicodeScalars.elementsEqual(text.unicodeScalars))
                    #expect(parts.allSatisfy { !$0.isEmpty && $0.utf16.count <= limit })
                    #expect(parts.allSatisfy { ControlPacket(.type, text: $0).valid })
                }
            }
            // No character is cut in two where it fits.
            #expect(String(repeating: family, count: 90).parts(atMost: 20).allSatisfy { $0 == family })
        }
    }
#endif
