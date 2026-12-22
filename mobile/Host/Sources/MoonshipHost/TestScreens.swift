#if DEBUG
    import CoreGraphics
    import CoreText
    import CoreVideo
    import Foundation
    import MoonshipLink

    /// The screens and windows of a disposable test computer. Three stand-ins,
    /// or those a test has written into its folder as a `ScreenCatalog`
    /// (`screens.json`), which it may change while one of them is shown: one
    /// that closes, one of another shape, screen permission that is missing.
    /// None of them is this Mac's: no picture here is of a real screen.
    enum TestScreens {
        private static let samples: [SharedSurface] = [
            .init(id: "sample-mac", kind: .display, name: "Studio", title: "", width: 1600, height: 1000),
            .init(id: "sample-web", kind: .browser, name: "Browser", title: "Orbit", width: 1280, height: 720),
            .init(id: "sample-sim", kind: .simulator, name: "Simulator", title: "Duo", width: 720, height: 1248),
        ]

        private static var written: ScreenCatalog? {
            guard let folder = HostStore.fixtureDirectory,
                let data = try? Data(contentsOf: folder.appending(path: "screens.json")), data.count <= 1 << 16,
                let catalog = try? JSONDecoder().decode(ScreenCatalog.self, from: data), catalog.valid
            else { return nil }
            return catalog
        }

        /// What a test has it do wrong for a while, by the word in
        /// `screens.fault`: `silent`, it answers nobody, as a Mac that is just
        /// going to sleep; `broken`, it hands over no picture.
        private static var fault: String? {
            HostStore.fixtureDirectory.flatMap {
                try? String(contentsOf: $0.appending(path: "screens.fault"), encoding: .utf8)
            }
        }

        static func hush() async throws {
            if fault == "silent" { try await Task.sleep(for: .seconds(30)) }
        }

        /// Whether macOS lists this one and does not hand it over.
        static func isBroken(_ id: String) -> Bool { id.hasSuffix("-broken") || fault == "broken" }

        static func catalog(_ settings: HostStore.Settings) -> ScreenCatalog {
            guard let written else { return .init(state: .available, allowsInput: settings.input, sources: samples) }
            return .init(
                state: written.state, allowsInput: settings.input && written.allowsInput, sources: written.sources)
        }

        static func surface(_ id: String) -> SharedSurface? {
            (written?.sources ?? samples).first { $0.id == id }
        }

        /// What `MacControl` asks of a real window before it moves anything on
        /// it: that it is there, not covered, and of the shape of its picture.
        static func check(_ id: String, header: VideoHeader) throws {
            guard let surface = surface(id), !id.hasSuffix("-covered") else { throw LinkFailure.rejected }
            let shape = Double(surface.width) / Double(surface.height)
            guard abs(shape * Double(header.height) / Double(header.width) - 1) < 0.02 else {
                throw LinkFailure.invalid
            }
        }

        /// What reached the test computer, one message a line, for a test to read.
        static func note(_ packet: ControlPacket) {
            guard let folder = HostStore.fixtureDirectory, let line = try? JSONEncoder().encode(packet) else { return }
            let file = folder.appending(path: "screens.log")
            if let log = try? FileHandle(forWritingTo: file) {
                defer { try? log.close() }
                _ = try? log.seekToEnd()
                try? log.write(contentsOf: line + Data("\n".utf8))
            } else {
                try? (line + Data("\n".utf8)).write(to: file)
            }
        }

        static func picture(of id: String, _ header: VideoHeader, index: Int, pointer: CGPoint?) throws
            -> CaptureSample
        {
            guard !id.hasPrefix("sample-"), let surface = surface(id) else {
                return try TestPattern.sample(header, index: index, pointer: pointer)
            }
            return try TestPattern.window(header, of: surface, index: index, pointer: pointer)
        }
    }

    extension TestPattern {
        /// A window as a Mac draws one, light, with a page of words and one
        /// thing that moves: what a person watches, in no one's likeness.
        static func window(_ header: VideoHeader, of surface: SharedSurface, index: Int, pointer: CGPoint?) throws
            -> CaptureSample
        {
            try draw(header) { context, size in
                let unit = min(size.width, size.height) / 100
                func fill(_ color: UInt32, _ rect: CGRect, corner: CGFloat = 0) {
                    context.setFillColor(ink(color))
                    context.addPath(
                        CGPath(roundedRect: rect, cornerWidth: corner, cornerHeight: corner, transform: nil))
                    context.fillPath()
                }
                func words(_ text: String, _ x: CGFloat, _ y: CGFloat, _ height: CGFloat, _ color: UInt32) {
                    let attributes =
                        [
                            kCTFontAttributeName: CTFontCreateWithName("Helvetica Neue" as CFString, height, nil),
                            kCTForegroundColorAttributeName: ink(color),
                        ] as CFDictionary
                    guard let made = CFAttributedStringCreate(nil, text as CFString, attributes) else { return }
                    context.textPosition = CGPoint(x: x, y: y)
                    CTLineDraw(CTLineCreateWithAttributedString(made), context)
                }
                fill(0xffffff, CGRect(origin: .zero, size: size))
                let bar = unit * 8
                fill(0xe9e9ee, CGRect(x: 0, y: size.height - bar, width: size.width, height: bar))
                for (at, color) in [UInt32(0xff5f57), 0xfebc2e, 0x28c840].enumerated() {
                    let dot = unit * 2.4
                    fill(
                        color,
                        CGRect(
                            x: unit * (3 + CGFloat(at) * 4), y: size.height - bar / 2 - dot / 2, width: dot,
                            height: dot), corner: dot / 2)
                }
                words(
                    surface.title.isEmpty ? surface.name : surface.title, unit * 18, size.height - bar / 2 - unit * 1.2,
                    unit * 3.4, 0x3c3c43)
                let side = size.width > size.height ? size.width * 0.22 : 0
                if side > 0 {
                    fill(0xf4f4f7, CGRect(x: 0, y: 0, width: side, height: size.height - bar))
                    for row in 0..<7 {
                        let y = size.height - bar - unit * CGFloat(9 + row * 8)
                        if row == 1 {
                            fill(
                                0x2f62f0,
                                CGRect(x: unit * 1.5, y: y - unit * 2.2, width: side - unit * 3, height: unit * 6.4),
                                corner: unit * 1.4)
                        }
                        fill(
                            row == 1 ? 0xffffff : 0xb7b8c0,
                            CGRect(
                                x: unit * 4, y: y, width: (side - unit * 8) * (0.5 + 0.09 * CGFloat((row * 3) % 5)),
                                height: unit * 1.9), corner: unit)
                    }
                }
                let left = side + unit * 6
                let room = size.width - left - unit * 6
                words(surface.name, left, size.height - bar - unit * 13, unit * 7, 0x1d1d1f)
                words(
                    "Orbit   \u{b7}   \(String(format: "%05d", index))", left, size.height - bar - unit * 19,
                    unit * 3.2, 0x6e6e73)
                let along = (sin(CGFloat(index) * 0.04) + 1) / 2 * 0.8 + 0.1
                for (color, part) in [(UInt32(0xe5e8f5), 1), (0x2f62f0, along)] {
                    let line = CGRect(
                        x: left, y: size.height - bar - unit * 26, width: room * part, height: unit * 2.6)
                    fill(color, line, corner: unit * 1.3)
                }
                var y = size.height - bar - unit * 34
                var row = 0
                while y > unit * 6 {
                    let part = 0.62 + 0.09 * CGFloat((row * 7) % 5)
                    let line = CGRect(x: left, y: y, width: room * part, height: unit * 2)
                    fill(row % 6 == 5 ? 0xffffff : 0xd3d4da, line, corner: unit)
                    y -= unit * 4.6
                    row += 1
                }
                if let pointer {
                    let at = CGPoint(x: pointer.x * size.width, y: (1 - pointer.y) * size.height)
                    context.setFillColor(ink(0x000000))
                    context.setStrokeColor(ink(0xffffff))
                    context.setLineWidth(unit * 0.4)
                    context.addLines(between: [
                        at, CGPoint(x: at.x, y: at.y - unit * 5), CGPoint(x: at.x + unit * 1.3, y: at.y - unit * 3.8),
                        CGPoint(x: at.x + unit * 3.5, y: at.y - unit * 3.6),
                    ])
                    context.closePath()
                    context.drawPath(using: .fillStroke)
                }
            }
        }
    }
#endif
