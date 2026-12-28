import Foundation
import MoonshipLink

public struct RemoteFile: Identifiable, Sendable, Hashable {
    public let name, path: String
    public let size: UInt64?
    public let modified: Date?
    public let permissions: UInt32?
    let owner, group: UInt32?
    public var id: String { path }
    public var isRegular: Bool { (permissions ?? 0) & 0o170000 == 0o100000 }
    public var isDirectory: Bool { (permissions ?? 0) & 0o170000 == 0o040000 }
    public var isLink: Bool { (permissions ?? 0) & 0o170000 == 0o120000 }
}

public enum Shell {
    /// POSIX shell quoting. Newlines are safe in a quoted command string but
    /// not at a Terminal prompt. Check the latter before inserting a path.
    public static func quote(_ value: String) -> String {
        "'" + value.replacingOccurrences(of: "'", with: "'\\''") + "'"
    }

    public static func pathForPaste(_ value: String) throws -> String {
        guard !value.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains) else {
            throw BridgeFailure.remote(String(localized: "This path contains control characters."))
        }
        return quote(value)
    }
}

extension Data {
    fileprivate mutating func put(_ v: UInt32) { append(Data(little: v.byteSwapped)) }
    fileprivate mutating func offset(_ v: UInt64) { append(Data(little: v.byteSwapped)) }
    fileprivate mutating func field(_ data: Data) {
        put(UInt32(data.count))
        append(data)
    }
    fileprivate mutating func path(_ text: String) throws {
        guard text.utf8.count <= 32 << 10, !text.utf8.contains(0) else { throw BridgeFailure.malformed }
        field(Data(text.utf8))
    }
}

extension SSHFields {
    fileprivate mutating func text() throws -> String {
        guard let result = String(data: try field(), encoding: .utf8), !result.utf8.contains(0) else {
            throw BridgeFailure.malformed
        }
        return result
    }
    fileprivate mutating func file(_ name: String, in directory: String) throws -> RemoteFile {
        let flags = try number()
        let size = flags & 1 == 0 ? nil : try (UInt64(number()) << 32) | UInt64(number())
        let owner = flags & 2 == 0 ? nil : try number()
        let group = flags & 2 == 0 ? nil : try number()
        let permissions = flags & 4 == 0 ? nil : try number()
        var date: Date?
        if flags & 8 != 0 {
            _ = try number()
            date = Date(timeIntervalSince1970: TimeInterval(try number()))
        }
        if flags & 0x8000_0000 != 0 {
            let count = try number()
            guard count <= 1024 else { throw BridgeFailure.malformed }
            for _ in 0..<count {
                _ = try field()
                _ = try field()
            }
        }
        let full = directory == "/" ? "/" + name : directory + "/" + name
        return RemoteFile(
            name: name, path: full, size: size, modified: date, permissions: permissions, owner: owner, group: group)
    }
}

/// A separate SFTP channel per operation keeps file transfers off
/// the terminal stream. A single task owns the iterator, request numbers,
/// and file handle for its entire lifetime.
private final class SFTP {
    let session: any FileSession
    let pipe: any FilePipe
    var reader: AsyncThrowingStream<SSHOutput, Error>.Iterator
    var next: UInt32 = 1
    var input = Data()
    /// What was said in the place of the files, before their first byte.
    private var instead: Data? = Data()
    var extensions = [String: String]()

    init(session: any FileSession) async throws {
        self.session = session
        pipe = try await session.openFilePipe()
        reader = pipe.output.makeAsyncIterator()
        var hello = Data([1])
        hello.put(3)
        try await send(hello)
        let (kind, raw) = try await read()
        var version = SSHFields(data: raw)
        guard kind == 2, try version.number() == 3 else {
            throw BridgeFailure.remote(String(localized: "Requires SFTP v3."))
        }
        while version.offset < version.data.count {
            guard extensions.count < 128 else { throw BridgeFailure.malformed }
            let name = try version.text()
            let value = try version.field()
            if let text = String(data: value, encoding: .utf8) { extensions[name] = text }
        }
    }

    func send(_ data: Data) async throws {
        try Task.checkCancellation()
        var packet = Data()
        packet.field(data)
        let timeout = pipe.armTimeout()
        defer { timeout() }
        try await pipe.send(packet)
    }

    func read() async throws -> (UInt8, Data) {
        let timeout = pipe.armTimeout()
        defer { timeout() }
        while true {
            try Task.checkCancellation()
            if input.count >= 4 {
                let size = Int(input.little(UInt32.self, at: 0).byteSwapped)
                guard size > 0, size <= 2 << 20 else { throw BridgeFailure.malformed }
                if input.count >= size + 4 {
                    let type = input[input.startIndex + 4]
                    let body = Data(input.dropFirst(5).prefix(size - 1))
                    input.removeFirst(4 + size)
                    return (type, body)
                }
            }
            guard let output = try await reader.next() else {
                try Task.checkCancellation()
                if let instead, !instead.isEmpty { throw WayRefused(String(decoding: instead, as: UTF8.self)) }
                throw BridgeFailure.ended
            }
            switch output {
            case .bytes(let more):
                instead = nil
                input.append(more)
            case .stderr(let words): if let said = instead?.count, said < 4096 { instead?.append(words.prefix(4096)) }
            case .status: break
            }
        }
    }

    func issue(_ kind: UInt8, _ args: Data) async throws -> UInt32 {
        let id = next
        next &+= 1
        var packet = Data([kind])
        packet.put(id)
        packet.append(args)
        try await send(packet)
        return id
    }

    private func receive(_ type: UInt8, eof: Bool) async throws -> (UInt32, SSHFields?) {
        let (kind, data) = try await read()
        var fields = SSHFields(data: data)
        let id = try fields.number()
        if kind == 101 {
            let code = try fields.number()
            if code == 1 && eof { return (id, nil) }
            guard code == 0 else { throw BridgeFailure.remote(try fields.text()) }
        }
        guard kind == type else { throw BridgeFailure.malformed }
        return (id, fields)
    }

    func response(_ id: UInt32, _ type: UInt8, eof: Bool = false) async throws -> SSHFields? {
        let (number, fields) = try await receive(type, eof: eof)
        guard number == id else { throw BridgeFailure.malformed }
        return fields
    }

    func request(_ kind: UInt8, _ args: Data, expecting: UInt8, eof: Bool = false) async throws -> SSHFields? {
        let id = try await issue(kind, args)
        return try await response(id, expecting, eof: eof)
    }

    func resolve(_ path: String) async throws -> String {
        var args = Data()
        try args.path(path.isEmpty ? "." : path)
        guard var names = try await request(16, args, expecting: 104),
            try names.number() == 1
        else { throw BridgeFailure.malformed }
        let result = try names.text()
        guard result.hasPrefix("/") else { throw BridgeFailure.malformed }
        return result
    }

    func open(_ path: String, directory: Bool, create: Bool = false) async throws -> Data {
        var args = Data()
        try args.path(path)
        if !directory {
            // CREATE | WRITE | EXCL never replaces a host file, even on a race.
            args.put(create ? 0x2a : 1)
            args.put(create ? 4 : 0)
            if create { args.put(0o600) }
        }
        guard var result = try await request(directory ? 11 : 3, args, expecting: 102) else {
            throw BridgeFailure.malformed
        }
        var handle = Data()
        handle.field(try result.field())
        return handle
    }

    func list(_ path: String) async throws -> (String, [RemoteFile]) {
        let root = try await resolve(path)
        let handle = try await open(root, directory: true)
        var result: [RemoteFile] = []
        while var entries = try await request(12, handle, expecting: 104, eof: true) {
            let count = try entries.number()
            guard count > 0, count <= 20_000 - result.count else { throw BridgeFailure.overflow }
            for _ in 0..<count {
                let name = try entries.text()
                _ = try entries.field()  // v3 longname is display-only
                let file = try entries.file(name, in: root)
                if name != "." && name != ".." && !name.contains("/") && !name.isEmpty { result.append(file) }
            }
        }
        _ = try await request(4, handle, expecting: 101)
        result.sort {
            if $0.isDirectory != $1.isDirectory { return $0.isDirectory }
            return $0.name.localizedStandardCompare($1.name) == .orderedAscending
        }
        return (root, result)
    }

    /// Ask for one extra byte at the limit so oversized files are rejected
    /// even if the directory entry is missing or changes during the read.
    func readFile(_ path: String, limit: Int, progress: TransferProgress?) async throws -> Data {
        var result = Data()
        _ = try await receiveFile(path, limit: limit, progress: progress) { result.append($0) }
        return result
    }

    private func receiveFile(
        _ path: String, limit: Int, progress: TransferProgress?,
        consume: (Data) throws -> Void
    ) async throws -> Int {
        var window = try FileReadWindow(limit: limit)
        let handle = try await open(path, directory: false)
        var pending = [UInt32: Range<Int>]()
        var reported = 0
        while true {
            try Task.checkCancellation()
            while let range = window.next(outstanding: pending.count) {
                var args = handle
                args.offset(UInt64(range.lowerBound))
                args.put(UInt32(range.count))
                pending[try await issue(5, args)] = range
            }
            if pending.isEmpty { break }
            var (id, fields) = try await receive(103, eof: true)
            guard let range = pending.removeValue(forKey: id) else { throw BridgeFailure.malformed }
            try window.accept(range, bytes: fields?.field(), consume: consume)
            if window.received - reported >= TransferWindow.reportingInterval {
                reported = window.received
                await progress?(reported)
            }
        }
        try window.verifyComplete()
        if reported != window.received || reported == 0 { await progress?(window.received) }
        try Task.checkCancellation()
        _ = try await request(4, handle, expecting: 101)
        return window.received
    }

    func copyFile(_ source: RemoteFile, to output: FileHandle, progress: TransferProgress?) async throws {
        guard source.isRegular, let size = source.size, let count = Int(exactly: size), count < Int.max else {
            throw FileEditIssue.notRegular
        }
        guard try await attributes(source.path) == source else { throw FileEditIssue.changed }
        let total = try await receiveFile(source.path, limit: count, progress: progress) {
            try output.write(contentsOf: $0)
        }
        guard total == count, try await attributes(source.path) == source else {
            throw BridgeFailure.remote(String(localized: "The file changed while downloading."))
        }
    }

    func attributes(_ path: String) async throws -> RemoteFile {
        let directory = (path as NSString).deletingLastPathComponent
        let name = (path as NSString).lastPathComponent
        var args = Data()
        try args.path(path)
        guard var body = try await request(7, args, expecting: 105) else { throw BridgeFailure.malformed }
        return try body.file(name, in: directory)
    }

    private func child(_ name: String, of folder: String) async throws -> String {
        guard !name.isEmpty, name != ".", name != "..", !name.contains("/"), name.utf8.count < 240 else {
            throw BridgeFailure.remote(String(localized: "Choose a valid filename."))
        }
        _ = try Shell.pathForPaste(name)
        let root = try await resolve(folder)
        return root + (root == "/" ? "" : "/") + name
    }

    func createFolder(_ name: String, in folder: String) async throws -> String {
        let path = try await child(name, of: folder)
        var args = Data()
        try args.path(path)
        args.put(4)
        args.put(0o700)
        _ = try await request(14, args, expecting: 101)
        return path
    }

    func revision(_ path: String) async throws -> RemoteRevision {
        guard path.hasPrefix("/"), try await resolve(path).utf8.elementsEqual(path.utf8) else {
            throw FileEditIssue.notRegular
        }
        let file = try await attributes(path)
        guard file.isRegular, let size = file.size, size <= RemoteRevision.limit else {
            throw file.isRegular ? FileEditIssue.tooLarge : FileEditIssue.notRegular
        }
        let bytes = try await readFile(path, limit: RemoteRevision.limit, progress: nil)
        guard bytes.count == size, try await attributes(path) == file else { throw FileEditIssue.changed }
        return RemoteRevision(file: file, bytes: bytes, account: session.account)
    }

    /// The only replacement path. Normal uploads always use v3 RENAME.
    /// Stage a new inode next to the file, check bytes and attributes again
    /// just before the atomic rename, and reject anything other than a
    /// regular file belonging to the same verified account. SFTP has no CAS:
    /// an unrelated writer can still win the interval before the rename.
    func replace(_ original: RemoteRevision, with bytes: Data) async throws {
        guard session.account == original.account else { throw BridgeFailure.changedDevice }
        guard extensions["posix-rename@openssh.com"] == "1" else { throw FileEditIssue.unsupported }
        guard bytes.count <= RemoteRevision.limit else { throw FileEditIssue.tooLarge }
        let file = original.file
        guard let mode = file.permissions, mode & 0o7000 == 0, mode & 0o200 != 0, file.owner != nil, file.group != nil
        else {
            throw FileEditIssue.permissions
        }
        let root = (file.path as NSString).deletingLastPathComponent
        let name = ".moonship-" + UUID().uuidString + ".part"
        let temporary = try await child(name, of: root)
        guard (temporary as NSString).deletingLastPathComponent.utf8.elementsEqual(root.utf8) else {
            throw FileEditIssue.changed
        }
        let handle = try await open(temporary, directory: false, create: true)
        do {
            let target = try await attributes(temporary)
            guard target.isRegular, target.owner == file.owner, target.group == file.group else {
                throw FileEditIssue.permissions
            }
            try await write(.memory(bytes), to: handle, progress: nil, restoring: mode & 0o777)
            guard try await attributes(file.path) == file else { throw FileEditIssue.changed }
            let latest = try await revision(file.path)
            guard latest.file == file, latest.bytes == original.bytes else { throw FileEditIssue.changed }
            var args = Data()
            try args.path("posix-rename@openssh.com")
            try args.path(temporary)
            try args.path(file.path)
            _ = try await request(200, args, expecting: 101)
        } catch {
            await cleanup(temporary)
            throw error
        }
    }

    private func cleanup(_ temporary: String) async {
        pipe.close()
        guard session.active else { return }
        // Use a clean channel after cancellation. Outstanding replies
        // on the old channel cannot be mistaken for this REMOVE.
        await Task.detached(priority: .utility) { [session] in
            guard let cleanup = try? await SFTP(session: session) else { return }
            defer { cleanup.pipe.close() }
            try? await cleanup.removeStaging(temporary)
        }.value
    }

    private func removeStaging(_ path: String) async throws {
        var args = Data()
        try args.path(path)
        _ = try await request(13, args, expecting: 101)
    }

    func upload(_ source: UploadSource, name: String, folder: String?, progress: TransferProgress?) async throws
        -> String
    {
        guard !name.isEmpty, name != ".", name != "..", !name.contains("/"), name.utf8.count < 240 else {
            throw BridgeFailure.remote(String(localized: "Choose a valid filename."))
        }
        _ = try Shell.pathForPaste(name)
        let root: String
        if let folder {
            root = try await resolve(folder)
        } else {
            let home = try await resolve(".")
            root = home + "/.moonship-uploads"
            var args = Data()
            try args.path(root)
            args.put(4)
            args.put(0o700)
            // MKDIR reports a failure for existing directories.
            do { _ = try await request(14, args, expecting: 101) } catch BridgeFailure.remote {
                guard try await resolve(root) == root else {
                    throw BridgeFailure.remote(String(localized: "Check the uploads folder."))
                }
            }
        }
        let prefix = folder == nil ? String(UUID().uuidString.prefix(8)) + "-" : ""
        let path = root + (root == "/" ? "" : "/") + prefix + name
        let temporary = root + (root == "/" ? "" : "/") + ".moonship-\(UUID().uuidString).part"
        let handle = try await open(temporary, directory: false, create: true)
        do {
            try await write(source, to: handle, progress: progress)
            try Task.checkCancellation()
            try source.validate()
            var args = Data()
            try args.path(temporary)
            try args.path(path)
            // Standard SFTP v3 RENAME fails if the destination exists.
            // A normal upload can never request replacement.
            _ = try await request(18, args, expecting: 101)
            return path
        } catch {
            await cleanup(temporary)
            throw error
        }
    }

    private func write(
        _ source: UploadSource, to handle: Data, progress: TransferProgress?, restoring mode: UInt32? = nil
    ) async throws {
        var offset = 0
        var pending = [UInt32: Int]()
        var acknowledged = 0
        var reported = 0
        while acknowledged < source.size {
            try Task.checkCancellation()
            while pending.count < TransferWindow.slots(acknowledged) && offset < source.size {
                var args = handle
                args.offset(UInt64(offset))
                let count = min(TransferWindow.block, source.size - offset)
                args.field(try source.read(at: offset, count: count))
                pending[try await issue(6, args)] = count
                offset += count
            }
            let (id, _) = try await receive(101, eof: false)
            guard let count = pending.removeValue(forKey: id) else { throw BridgeFailure.malformed }
            acknowledged += count
            if acknowledged == source.size || acknowledged - reported >= TransferWindow.reportingInterval {
                reported = acknowledged
                await progress?(acknowledged)
            }
        }
        try Task.checkCancellation()
        if let mode {
            var attrs = handle
            attrs.put(4)
            attrs.put(mode)
            _ = try await request(10, attrs, expecting: 101)
            if extensions["fsync@openssh.com"] == "1" {
                var args = Data()
                try args.path("fsync@openssh.com")
                args.append(handle)
                _ = try await request(200, args, expecting: 101)
            }
        }
        _ = try await request(4, handle, expecting: 101)
    }
}

public typealias TransferProgress = @MainActor @Sendable (Int) -> Void

extension FileSession {
    public func makeFolder(_ name: String, in directory: String) async throws -> String {
        let sftp = try await SFTP(session: self)
        defer { sftp.pipe.close() }
        return try await sftp.createFolder(name, in: directory)
    }
    public func revision(of path: String) async throws -> RemoteRevision {
        let sftp = try await SFTP(session: self)
        defer { sftp.pipe.close() }
        return try await sftp.revision(path)
    }
    public func replace(_ original: RemoteRevision, with bytes: Data) async throws {
        let sftp = try await SFTP(session: self)
        defer { sftp.pipe.close() }
        try await sftp.replace(original, with: bytes)
    }
    public func files(in path: String) async throws -> (String, [RemoteFile]) {
        let sftp = try await SFTP(session: self)
        defer { sftp.pipe.close() }
        return try await sftp.list(path)
    }
    /// `sized` hears how large a file is before the first of it comes, where its computer tells. One that is larger
    /// than `limit` is not begun then.
    public func download(
        _ path: String, limit: Int = 32 << 20, progress: TransferProgress? = nil, sized: TransferProgress? = nil
    ) async throws -> Data {
        let sftp = try await SFTP(session: self)
        defer { sftp.pipe.close() }
        if let sized, let file = try? await sftp.attributes(path), file.isRegular, let size = file.size {
            guard Int(clamping: size) <= limit else { throw BridgeFailure.overflow }
            await sized(Int(clamping: size))
        }
        return try await sftp.readFile(path, limit: limit, progress: progress)
    }
    public func upload(_ bytes: Data, name: String, folder: String? = nil, progress: TransferProgress? = nil)
        async throws -> String
    {
        guard bytes.count <= 64 << 20 else { throw BridgeFailure.overflow }
        let sftp = try await SFTP(session: self)
        defer { sftp.pipe.close() }
        return try await sftp.upload(.memory(bytes), name: name, folder: folder, progress: progress)
    }

    public func upload(_ selected: FileUpload, folder: String? = nil, progress: TransferProgress? = nil) async throws
        -> String
    {
        let scoped = selected.location.startAccessingSecurityScopedResource()
        defer { if scoped { selected.location.stopAccessingSecurityScopedResource() } }
        try selected.validate()
        let file = try FileHandle(forReadingFrom: selected.location)
        defer { try? file.close() }
        let sftp = try await SFTP(session: self)
        defer { sftp.pipe.close() }
        return try await sftp.upload(.file(selected, file), name: selected.name, folder: folder, progress: progress)
    }

    /// Publish only a complete file inside a caller-owned private directory.
    /// The destination must be new. Never delete a caller's existing copy.
    public func download(_ source: RemoteFile, to destination: URL, progress: TransferProgress? = nil) async throws {
        guard destination.isFileURL else { throw CocoaError(.fileWriteUnsupportedScheme) }
        let folder = destination.deletingLastPathComponent()
        let temporary = folder.appending(component: "." + UUID().uuidString + ".part")
        try Data().write(to: temporary, options: [.withoutOverwriting, .completeFileProtection])
        var published = false
        defer { if !published { try? FileManager.default.removeItem(at: temporary) } }
        let output = try FileHandle(forWritingTo: temporary)
        do {
            let sftp = try await SFTP(session: self)
            defer { sftp.pipe.close() }
            try await sftp.copyFile(source, to: output, progress: progress)
            try output.close()
        } catch {
            try? output.close()
            throw error
        }
        try Task.checkCancellation()
        try FileManager.default.moveItem(at: temporary, to: destination)
        published = true
    }
}
