import Foundation
import MoonshipLink

/// Generate owned test patterns using the actual Mac host encoder and wire
/// types. This executable has no screen capture or event injection code.
@main
private enum VideoFixture {
    static func main() async throws {
        guard CommandLine.arguments.count == 2 else { throw LinkFailure.invalid }
        let root = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
        let sources: [SharedSurface] = [
            .init(id: "demo-screen", kind: .display, name: "Studio Display", title: "", width: 2048, height: 1152),
            .init(id: "demo-window", kind: .window, name: "Orbit", title: "Build status", width: 2048, height: 1152),
            .init(id: "demo-web", kind: .browser, name: "Browser", title: "Dashboard", width: 2048, height: 1152),
            .init(id: "demo-sim", kind: .simulator, name: "Simulator", title: "Tablet", width: 2048, height: 1152),
        ]
        let catalog = ScreenCatalog(state: .available, allowsInput: true, sources: sources)
        try LinkMessage.encode(catalog).write(to: root.appendingPathComponent("catalog.bin"))
        for quality in LiveQuality.allCases {
            let header = VideoHeader(
                width: quality.edge, height: quality.edge * 9 / 16,
                rate: quality.rate, allowsInput: true)
            let encoder = try LiveEncoder(header: header, bits: quality.bits)
            var wire = try LinkMessage.encode(header)
            let count = quality.rate * 2
            for index in 1...count {
                let image = try TestPattern.sample(header, index: index)
                guard let encoded = try await encoder.encode(image, number: UInt64(index), bits: quality.bits) else {
                    throw LinkFailure.unavailable
                }
                let record = try encoded.encode()
                let parsed = try VideoFrame.decode(record.dropFirst(4))
                guard encoded == parsed, index != 1 || !parsed.setup.isEmpty else { throw LinkFailure.invalid }
                wire.append(record)
            }
            await encoder.stop()
            try wire.write(to: root.appendingPathComponent(quality.rawValue + ".bin"))
            print(quality.rawValue, header.width, header.height, count, wire.count)
        }
    }
}
