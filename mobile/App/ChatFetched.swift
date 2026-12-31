import MoonshipBridge
import QuickLook
import SwiftUI
import UniformTypeIdentifiers

/// A file that was sent with a message and is no picture to be seen in it.
struct ChatSentFile: Hashable, Identifiable, Sendable {
    let name: String
    let bytes: Int?
    /// Where it is on its computer. A program of before does not say.
    let path: String?
    var id: String { path ?? name }

    static func of(_ item: ChatItem) -> [ChatSentFile] {
        (item["files"]?.array ?? []).compactMap { one in
            guard one["w"] == nil || one["h"] == nil, let name = one["name"]?.string, !name.isEmpty else { return nil }
            return ChatSentFile(name: name, bytes: one["bytes"]?.int, path: one["path"]?.string.flatMap { $0.isEmpty ? nil : $0 })
        }
    }

    /// What it is and how large: "PDF · 1.2 MB".
    var about: String {
        let ending = (name as NSString).pathExtension
        let kind = (1...5).contains(ending.count) && ending.allSatisfy { $0.isASCII && ($0.isLetter || $0.isNumber) }
        return [kind ? ending.uppercased() : nil, bytes.map(FileWords.size)].compactMap(\.self).joined(separator: " · ")
    }

    var symbol: String { FolderRow(path: name, kind: .file).symbol }
}

/// Files of its computer that a chat brings here, each at a press: one that was sent with a message, or one that an
/// answer names and that is no text to change here. The system shows it then, plays it, and gives it to other apps.
@MainActor @Observable final class ChatFetched {
    /// The most that is brought here.
    static let most = 64 << 20
    /// What stays here of all that was.
    private static let kept = 256 << 20
    enum Use { case look, share }

    /// Those on their way, by their paths.
    private(set) var coming: [String: FileTransfer] = [:]
    /// Why one is not here, in words.
    private(set) var lost: [String: String] = [:]
    /// What the system shows of them, or hands on.
    var looking: URL?
    var sharing: FileExport?
    /// The one on its way that a link in an answer led to: nothing else says how far it is.
    private(set) var pressed: FileTransfer?

    /// The way to its computer's files.
    @ObservationIgnored var line: () -> (any FileSession)? = { nil }
    /// So many pages show the chat. What comes once none does stays behind what is in front by then.
    @ObservationIgnored var pages = 0
    /// Those that are here.
    @ObservationIgnored private var here: [(path: String, file: URL, bytes: Int)] = []
    /// Those that were asked for while their computer was away.
    @ObservationIgnored private var unreached = Set<String>()

    isolated deinit {
        for one in here { PassingFile.remove(one.file) }
    }

    /// Its chat is gone, or another stands in its place: nothing more comes.
    func end() {
        for one in coming.values { one.cancel() }
    }

    /// Its computer is there again: that it was not is no longer said.
    func back() {
        for path in unreached { lost[path] = nil }
        unreached = []
    }

    /// A press on the card of one: it opens, or no longer comes.
    func press(_ file: ChatSentFile, _ use: Use = .look) {
        guard let path = file.path else { return }
        if let transfer = coming[path] { return transfer.cancel() }
        // It stays as it was sent: brought once, it is there until the chat goes.
        if let one = here.first(where: { $0.path == path }), FileManager.default.fileExists(atPath: one.file.path) {
            return show(one.file, use)
        }
        lost[path] = nil
        Task {
            do {
                show(try await bring(path, as: file.name, bytes: file.bytes), use)
            } catch is CancellationError {
                // It was stopped: its card is as it was.
            } catch {
                lost[path] = Self.why(error)
                if case ProjectFileIssue.offline = error { unreached.insert(path) }
            }
        }
    }

    /// Brings one for what plays it in its place, unless it is on its way or here already.
    func bring(_ file: ChatSentFile, then: @escaping (URL) -> Void) {
        guard let path = file.path, coming[path] == nil else { return }
        if let one = here.first(where: { $0.path == path }), FileManager.default.fileExists(atPath: one.file.path) {
            return then(one.file)
        }
        lost[path] = nil
        Task {
            do {
                then(try await bring(path, as: file.name, bytes: file.bytes))
            } catch is CancellationError {
            } catch {
                lost[path] = Self.why(error)
                if case ProjectFileIssue.offline = error { unreached.insert(path) }
            }
        }
    }

    /// A press on a link that leads to one: it is brought as it is now, also where it was here before.
    func open(_ path: String) async throws {
        // The same on its way already gives way to the later press.
        coming[path]?.cancel()
        do {
            show(try await bring(path, as: (path as NSString).lastPathComponent, linked: true), .look)
        } catch is CancellationError {
            // Another link was pressed since, or Cancel.
        } catch {
            throw ChatFailure.refused(Self.why(error, linked: true))
        }
    }

    /// The same, to be sent on from here. Why it did not come is told to `failed`.
    func share(_ path: String, failed: @escaping (String) -> Void) {
        coming[path]?.cancel()
        Task {
            do {
                show(try await bring(path, as: (path as NSString).lastPathComponent, linked: true), .share)
            } catch is CancellationError {
            } catch { failed(Self.why(error, linked: true)) }
        }
    }

    private func bring(_ path: String, as name: String, bytes: Int? = nil, linked: Bool = false) async throws -> URL {
        let size = bytes ?? 0
        guard size <= Self.most else { throw BridgeFailure.overflow }
        guard let session = line() else { throw ProjectFileIssue.offline }
        let transfer = FileTransfer(name, .down, total: size)
        // What is written from the home folder is found from there.
        let asked = path.hasPrefix("~/") ? String(path.dropFirst(2)) : path
        let work = Task {
            try await session.download(asked, limit: Self.most, progress: { transfer.reached($0) }, sized: { transfer.sized($0) })
        }
        transfer.stop = { work.cancel() }
        coming[path] = transfer
        if linked { pressed = transfer }
        defer {
            if coming[path] === transfer { coming[path] = nil }
            if pressed === transfer { pressed = nil }
        }
        let data: Data
        do {
            data = try await withTaskCancellationHandler { try await work.value } onCancel: { work.cancel() }
        } catch {
            // The line may say it in words of its own.
            throw work.isCancelled ? CancellationError() : error
        }
        let file = try await Self.write(data, name)
        if let old = here.firstIndex(where: { $0.path == path }) { PassingFile.remove(here.remove(at: old).file) }
        here.append((path, file, data.count))
        letGo()
        return file
    }

    private func show(_ file: URL, _ use: Use) {
        guard pages > 0 else { return }
        if use == .share { sharing = FileExport(source: file) } else { looking = Self.seen(file) }
    }

    @concurrent nonisolated private static func write(_ data: Data, _ name: String) async throws -> URL {
        try PassingFile.write(data, named: name)
    }

    /// As the system shows it: words of a kind that it does not know, or takes for a film as it does TypeScript, under
    /// a name that says they are words.
    nonisolated static func seen(_ file: URL) -> URL {
        let ending = file.pathExtension.lowercased()
        let type = UTType(filenameExtension: ending)
        guard type?.isDynamic != false || ["ts", "mts", "exs"].contains(ending) else { return file }
        let begins = (try? FileHandle(forReadingFrom: file)).flatMap { try? $0.read(upToCount: 8192) } ?? Data()
        guard !begins.contains(0) else { return file }
        let words = file.appendingPathExtension("txt")
        try? FileManager.default.linkItem(at: file, to: words)
        return FileManager.default.fileExists(atPath: words.path) ? words : file
    }

    /// `linked`: an answer names it, and it may never have been there.
    static func why(_ error: any Error, linked: Bool = false) -> String {
        switch error {
        case BridgeFailure.overflow: return String(localized: "This file is too large to open here.")
        case ProjectFileIssue.offline: return String(localized: "The computer is not connected.")
        case BridgeFailure.remote(let words) where words.lowercased().contains("no such file"):
            return linked ? String(localized: "There is no file at this path.") : String(localized: "This file is no longer there.")
        // All that a computer says of a folder, for one.
        case BridgeFailure.remote(let words) where words.lowercased() == "failure": return ProjectCopy.message(ProjectFileIssue.access)
        default: return ProjectCopy.message(error)
        }
    }

    /// The oldest go once there are too many.
    private func letGo() {
        var bytes = here.reduce(0) { $0 + $1.bytes }
        while bytes > Self.kept, here.count > 1 {
            let old = here.removeFirst()
            bytes -= old.bytes
            PassingFile.remove(old.file)
        }
    }
}

/// A file sent with a message: what it is called, its kind and size. A press opens it, as the system shows it.
struct ChatFileCard: View {
    let file: ChatSentFile
    let feed: ChatFeed
    /// The most of the column it may take, once that is known.
    let widest: CGFloat?
    @ScaledMetric(relativeTo: .body) private var width: CGFloat = 280
    @ScaledMetric(relativeTo: .body) private var mark: CGFloat = 24

    var body: some View {
        let files = feed.fetched
        let transfer = file.path.flatMap { files.coming[$0] }
        let lost = file.path.flatMap { files.lost[$0] }
        Button {
            files.press(file)
        } label: {
            HStack(spacing: 10) {
                Group {
                    if transfer == nil {
                        Image(systemName: file.symbol).chatFont(size: ChatType.text).foregroundStyle(Ink.secondary)
                    } else {
                        ProgressView()
                    }
                }
                .frame(width: mark, height: mark)
                VStack(alignment: .leading, spacing: 2) {
                    Text(verbatim: ChatVisible.text(file.name)).chatFont(size: ChatType.line).lineLimit(2)
                        .truncationMode(.middle)
                    under(transfer, lost)
                }
                .multilineTextAlignment(.leading)
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 12).padding(.vertical, 8).frame(minHeight: 52)
            .frame(width: min(width, widest ?? width))
            .background(Plane.field, in: .rect(cornerRadius: 12)).contentShape(.rect(cornerRadius: 12))
        }
        .buttonStyle(.plain).disabled(file.path == nil)
        .contentShape(.contextMenuPreview, .rect(cornerRadius: 12))
        .contextMenu {
            if let path = file.path {
                Button("Open", systemImage: "eye") { files.press(file) }.disabled(transfer != nil)
                Button("Share…", systemImage: "square.and.arrow.up") { files.press(file, .share) }.disabled(transfer != nil)
                Button("Copy Path", systemImage: "doc.on.doc") { UIPasteboard.general.string = path }
            }
        }
        .accessibilityElement(children: .combine)
        .accessibilityHint(transfer == nil ? Text("") : Text("Stops the download"))
        .accessibilityIdentifier("chat-file")
    }

    private func under(_ transfer: FileTransfer?, _ lost: String?) -> some View {
        Group {
            if let transfer, transfer.done > 0 {
                let done = FileWords.size(transfer.done)
                if transfer.total > 0 {
                    Text("\(done) of \(FileWords.size(transfer.total))")
                } else {
                    Text(verbatim: done)
                }
            } else {
                Text(verbatim: lost ?? file.about)
            }
        }
        .chatFont(size: ChatType.small, digits: true).foregroundStyle(Ink.secondary)
        .lineLimit(lost == nil ? 1 : 3)
    }
}

/// What the system shows of the files a chat brought here, and its sheet for giving one to another app.
struct ChatFetchedShown: ViewModifier {
    let files: ChatFetched
    let host: Computer
    /// Those of the chat that this page shows, for as long as it is in sight.
    @State private var mine: ChatFetched?

    func body(content: Content) -> some View {
        content
            .onAppear { shows(files) }
            // Another conversation may begin in the page of one that ended.
            .onChange(of: ObjectIdentifier(files)) { if mine != nil { shows(files) } }
            .onDisappear { shows(nil) }
            .quickLookPreview(Binding(get: { files.looking }, set: { files.looking = $0 }))
            .sheet(item: Binding(get: { files.sharing }, set: { files.sharing = $0 })) { item in
                ShareSheet(file: item.source).presentationDetents([.medium, .large]).ignoresSafeArea()
            }
    }

    private func shows(_ those: ChatFetched?) {
        guard mine !== those else { return }
        mine?.pages -= 1
        those?.pages += 1
        those?.line = { [weak host] in host?.fileSession }
        mine = those
    }
}

/// What stands over the end of a chat's words: the way to the last of them, and how far a file is that a link led to,
/// where it does not come at once.
struct ChatListFoot: View {
    let list: ChatListControl
    let files: ChatFetched
    @ScaledMetric(relativeTo: .body) private var measure = ChatType.measure

    var body: some View {
        VStack(spacing: 10) {
            if !list.atEnd { ChatToEnd(new: list.unseen) { list.toEnd?(true) } }
            if let transfer = files.pressed, transfer.shown {
                TransferPlane(transfer: transfer).frame(maxWidth: measure).padding(.horizontal, Measure.edge)
            }
        }
        .padding(.bottom, 10)
    }
}

/// The system's own page to keep a file, or to send it.
struct ShareSheet: UIViewControllerRepresentable {
    let file: URL

    func makeUIViewController(context: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: [file], applicationActivities: nil)
    }
    func updateUIViewController(_ sheet: UIActivityViewController, context: Context) {}
}
