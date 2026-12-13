import ImageIO
import MoonshipBridge
import UIKit

enum RemotePicture {
    @concurrent static func decode(_ data: Data) async throws -> CGImage {
        try Task.checkCancellation()
        guard let source = CGImageSourceCreateWithData(data as CFData, nil),
            let properties = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
            let width = properties[kCGImagePropertyPixelWidth] as? Int,
            let height = properties[kCGImagePropertyPixelHeight] as? Int,
            width > 0, height > 0, height <= 64_000_000 / width,
            let cg = CGImageSourceCreateThumbnailAtIndex(
                source, 0,
                [
                    kCGImageSourceCreateThumbnailFromImageAlways: true,
                    kCGImageSourceCreateThumbnailWithTransform: true,
                    kCGImageSourceThumbnailMaxPixelSize: 3072,
                ] as CFDictionary)
        else { throw BridgeFailure.malformed }
        try Task.checkCancellation()
        return cg
    }
}

enum Simulation: Identifiable, Hashable {
    case apple(RemoteSimulator)
    case android(AndroidEmulator)

    var id: String {
        switch self {
        case .apple(let device): device.id.uuidString
        case .android(let device): device.id
        }
    }

    var name: String {
        switch self {
        case .apple(let device): device.name
        case .android(let device): device.model.replacingOccurrences(of: "_", with: " ")
        }
    }

    var symbol: String {
        guard case .apple(let device) = self else { return "smartphone" }
        if device.hasHinge { return "rectangle.split.2x1" }
        if device.runtime.hasPrefix("watchOS") { return "applewatch" }
        if device.deviceType.localizedCaseInsensitiveContains("ipad") { return "ipad" }
        if device.runtime.hasPrefix("tvOS") { return "appletv" }
        if !device.runtime.hasPrefix("iOS") { return "display" }
        return "iphone"
    }

    var canRotate: Bool {
        if case .apple(let device) = self { return device.runtime.hasPrefix("iOS") }
        return true
    }

    var duo: Bool {
        if case .apple(let device) = self { return device.hasHinge }
        return false
    }

    var android: Bool {
        if case .android = self { return true }
        return false
    }

    struct Picture {
        let panel: RemoteSimulator.Display?
        let emulator: AndroidEmulator.Frame?
        let photo: UIImage
        let byteCount: Int
        let received = Date()
        let timestamp = ContinuousClock.now
        let connection: UUID

        init(
            connection: UUID, panel: RemoteSimulator.Display? = nil, emulator: AndroidEmulator.Frame? = nil, data: Data
        ) async throws {
            self.connection = connection
            self.panel = panel
            self.emulator = emulator
            photo = try await UIImage(cgImage: RemotePicture.decode(data))
            byteCount = data.count
        }

        func sameDisplay(as other: Self) -> Bool {
            guard connection == other.connection, photo.size == other.photo.size else { return false }
            if let emulator, let next = other.emulator { return emulator.sameDisplay(as: next) }
            return panel != nil && panel == other.panel
        }
    }

    func capture(on ssh: SSHSession, connection: UUID, display: Int?) async throws -> (
        Picture, [RemoteSimulator.Display]
    ) {
        switch self {
        case .apple(let device):
            var screens = [RemoteSimulator.Display]()
            do { screens = try await device.displays(on: ssh) } catch {
                // Older Xcode versions can still take a single screenshot.
                if device.hasHinge || display != nil { throw error }
            }
            try Task.checkCancellation()
            let selected = screens.first { display == nil ? $0.active : $0.id == display }
            let data = try await device.frame(on: ssh, display: selected?.id ?? display)
            return (try await .init(connection: connection, panel: selected, data: data), screens)
        case .android(let device):
            let frame = try await device.frame(on: ssh)
            return (try await .init(connection: connection, emulator: frame, data: frame.image), [])
        }
    }

    func send(_ action: SimulatorAction, picture: Picture, on ssh: SSHSession) async throws {
        try Task.checkCancellation()
        switch self {
        case .apple(let device):
            guard let panel = picture.panel, panel.active else { throw BridgeFailure.disconnected }
            try await device.send(action, display: panel, on: ssh)
        case .android(let device):
            guard let frame = picture.emulator else { throw BridgeFailure.disconnected }
            try await device.send(action, frame: frame, on: ssh)
        }
    }
}
