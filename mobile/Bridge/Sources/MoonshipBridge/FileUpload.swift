import Foundation

/// Metadata only, retained between choosing a file in Files and confirming the destination.
/// Re-open the security scope for the transfer and check the identity again before rename.
public struct FileUpload: Sendable, Equatable {
    let location: URL
    public var name: String { location.lastPathComponent }
    public let size: Int
    private let modified: Date
    private let fileNumber: UInt64
    private let volume: UInt64

    private init(_ url: URL) throws {
        guard url.isFileURL else { throw CocoaError(.fileReadUnsupportedScheme) }
        let attributes = try FileManager.default.attributesOfItem(atPath: url.path)
        guard attributes[.type] as? FileAttributeType == .typeRegular,
            let size = attributes[.size] as? NSNumber, size.intValue >= 0,
            let modified = attributes[.modificationDate] as? Date,
            let number = attributes[.systemFileNumber] as? NSNumber,
            let device = attributes[.systemNumber] as? NSNumber
        else { throw CocoaError(.fileReadUnknown) }
        self.location = url
        self.size = size.intValue
        self.modified = modified
        self.fileNumber = number.uint64Value
        self.volume = device.uint64Value
    }

    @concurrent public static func inspect(_ url: URL) async throws -> Self {
        let scoped = url.startAccessingSecurityScopedResource()
        defer { if scoped { url.stopAccessingSecurityScopedResource() } }
        return try Self(url)
    }

    func validate() throws {
        guard try FileUpload(location) == self else { throw UploadSource.changed }
    }
}

/// Reads are sequential. The upload owns the handle on a single task,
/// with at most one window of SFTP requests in flight.
enum UploadSource {
    case memory(Data)
    case file(FileUpload, FileHandle)

    static var changed: BridgeFailure {
        .remote(String(localized: "The selected file changed during upload. Choose it again."))
    }

    var size: Int {
        switch self {
        case .memory(let bytes): bytes.count
        case .file(let file, _): file.size
        }
    }

    func read(at offset: Int, count: Int) throws -> Data {
        switch self {
        case .memory(let bytes): return bytes.dropFirst(offset).prefix(count)
        case .file(_, let input):
            var result = Data()
            while result.count < count {
                guard let part = try input.read(upToCount: count - result.count), !part.isEmpty else {
                    throw Self.changed
                }
                result.append(part)
            }
            return result
        }
    }

    func validate() throws {
        if case .file(let file, let input) = self {
            guard try input.read(upToCount: 1)?.isEmpty != false else { throw Self.changed }
            try file.validate()
        }
    }
}
