import AVFoundation
import MoonshipBridge
import UniformTypeIdentifiers

/// The way of a film or a sound from its computer to this phone's player: that asks for the stretch it is at, and
/// nothing comes that nobody asked for. What came stays here for as long as it stands open, so that one goes back in
/// it at once.
@MainActor final class ChatMediaRoad: NSObject, @MainActor AVAssetResourceLoaderDelegate {
    typealias Ask = @MainActor (_ from: Int, _ most: Int, _ key: String) async throws -> ChatMediaPart

    /// How much one answer brings, and how many are waited for at once.
    static let stretch = 256 << 10
    static let atOnce = 3
    private static let scheme = "moonship-media"

    let media: ChatMedia
    let asset: AVURLAsset
    /// Why it stands still, in words, and whether the file was written anew meanwhile.
    private(set) var lost: String?
    private(set) var isAnother = false
    /// Something of it came, or did not.
    var told: (() -> Void)?

    private let ask: Ask
    private let give: @MainActor (String) -> Void
    private let file: URL
    private var handle: FileHandle?
    private var stamp: String?
    private var bytes: Int
    /// The stretches that are here, and those on their way.
    private var here = Set<Int>()
    private var coming: [Int: Task<Data, any Error>] = [:]
    private var keys = Set<String>()
    /// Those that wait for one of the others to be there.
    private var line: [CheckedContinuation<Void, Never>] = []
    private var under = 0
    private var served: [ObjectIdentifier: Task<Void, Never>] = [:]
    private var isOver = false

    /// `ask` brings a stretch, `give` gives one up by its key.
    init(_ media: ChatMedia, ask: @escaping Ask, give: @escaping @MainActor (String) -> Void) throws {
        (self.media, self.ask, self.give, bytes) = (media, ask, give, media.bytes)
        file = try PassingFile.place(named: "stretches")
        FileManager.default.createFile(atPath: file.path, contents: nil, attributes: [.protectionKey: FileProtectionType.completeUntilFirstUserAuthentication])
        handle = try FileHandle(forUpdating: file)
        var address = URLComponents()
        (address.scheme, address.host) = (Self.scheme, "chat")
        // The player looks at its ending, too.
        address.path = "/" + UUID().uuidString + "." + (media.name as NSString).pathExtension.lowercased()
        asset = AVURLAsset(url: address.url ?? file)
        super.init()
        asset.resourceLoader.setDelegate(self, queue: .main)
    }

    /// Nobody plays it any more: what is on its way is given up, and what came goes.
    func end() {
        guard !isOver else { return }
        isOver = true
        for one in served.values { one.cancel() }
        for one in coming.values { one.cancel() }
        keys.forEach(give)
        for one in line { one.resume() }
        (served, coming, keys, line) = ([:], [:], [], [])
        try? handle?.close()
        handle = nil
        PassingFile.remove(file)
    }

    // MARK: What the player asks for

    func resourceLoader(
        _ loader: AVAssetResourceLoader, shouldWaitForLoadingOfRequestedResource request: AVAssetResourceLoadingRequest
    ) -> Bool {
        guard !isOver else { return false }
        let id = ObjectIdentifier(request)
        served[id] = Task { [weak self] in
            await self?.serve(request)
            self?.served[id] = nil
        }
        return true
    }

    func resourceLoader(_ loader: AVAssetResourceLoader, didCancel request: AVAssetResourceLoadingRequest) {
        served.removeValue(forKey: ObjectIdentifier(request))?.cancel()
    }

    private func serve(_ request: AVAssetResourceLoadingRequest) async {
        do {
            if let about = request.contentInformationRequest {
                // How large it is now, its file says: it may have grown since it was named.
                _ = try await self.stretch(0)
                about.contentType = Self.kind(media)
                about.contentLength = Int64(bytes)
                about.isByteRangeAccessSupported = true
            }
            if let wanted = request.dataRequest {
                var at = Int(wanted.currentOffset)
                while true {
                    let end = wanted.requestsAllDataToEndOfResource ? bytes : min(bytes, Int(wanted.requestedOffset) + wanted.requestedLength)
                    guard at < end else { break }
                    try Task.checkCancellation()
                    let n = at / Self.stretch
                    let piece = try await self.stretch(n)
                    try Task.checkCancellation()
                    let skips = at - n * Self.stretch
                    guard skips < piece.count else { break }
                    let part = piece.dropFirst(skips).prefix(end - at)
                    wanted.respond(with: Data(part))
                    at += part.count
                }
            }
            request.finishLoading()
        } catch is CancellationError {
            if !request.isCancelled, !request.isFinished { request.finishLoading(with: URLError(.cancelled)) }
        } catch {
            if case ChatFailure.refused(let why) = error { lost = ChatWords.sentences(why) }
            told?()
            request.finishLoading(with: error)
        }
    }

    /// The type as the system names it.
    static func kind(_ media: ChatMedia) -> String? {
        (UTType(mimeType: media.type) ?? UTType(filenameExtension: (media.name as NSString).pathExtension))?.identifier
    }

    /// Whether this phone can play it; what it cannot stays a file.
    static func plays(_ media: ChatMedia) -> Bool { AVURLAsset.isPlayableExtendedMIMEType(media.type) }

    // MARK: Its stretches

    /// One of them, and the next two are asked for with it: over a long line one after the other would be slow.
    private func stretch(_ n: Int) async throws -> Data {
        for next in n + 1..<n + Self.atOnce where next * Self.stretch < bytes && !here.contains(next) && coming[next] == nil {
            begin(next)
        }
        if here.contains(n), let data = try read(n) { return data }
        return try await (coming[n] ?? begin(n)).value
    }

    @discardableResult private func begin(_ n: Int) -> Task<Data, any Error> {
        let work = Task { [weak self] () throws -> Data in
            guard let self else { throw CancellationError() }
            defer { coming[n] = nil }
            return try await bring(n)
        }
        coming[n] = work
        return work
    }

    private func bring(_ n: Int) async throws -> Data {
        while under >= Self.atOnce, !isOver { await withCheckedContinuation { line.append($0) } }
        guard !isOver else { throw CancellationError() }
        under += 1
        let key = "media-" + UUID().uuidString
        keys.insert(key)
        defer {
            under -= 1
            keys.remove(key)
            if !line.isEmpty { line.removeFirst().resume() }
        }
        let from = n * Self.stretch
        var data = Data()
        // An answer may bring less than was asked for.
        while data.count < Self.stretch {
            let part = try await ask(from + data.count, Self.stretch - data.count, key)
            guard !isOver else { throw CancellationError() }
            if let stamp, stamp != part.stamp {
                isAnother = true
                told?()
                throw ChatFailure.malformed
            }
            (stamp, bytes) = (part.stamp, part.bytes)
            data.append(part.data)
            if part.data.isEmpty || from + data.count >= part.bytes { break }
        }
        try keep(data, n)
        lost = nil
        return data
    }

    private func keep(_ data: Data, _ n: Int) throws {
        guard let handle else { return }
        try handle.seek(toOffset: UInt64(n * Self.stretch))
        try handle.write(contentsOf: data)
        here.insert(n)
    }

    private func read(_ n: Int) throws -> Data? {
        guard let handle else { return nil }
        try handle.seek(toOffset: UInt64(n * Self.stretch))
        return try handle.read(upToCount: min(Self.stretch, bytes - n * Self.stretch))
    }
}
