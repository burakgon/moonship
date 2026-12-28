import MoonshipBridge
import SwiftUI

enum PendingUpload: Sendable {
    case image(Attachment)
    case file(FileUpload)
    case transferred(StagedDocument)

    var name: String {
        switch self {
        case .image(let value): value.name
        case .file(let value): value.name
        case .transferred(let value): value.file.name
        }
    }

    var size: Int {
        switch self {
        case .image(let value): value.bytes.count
        case .file(let value): value.size
        case .transferred(let value): value.file.size
        }
    }

    func send(over session: any FileSession, to folder: String?, progress: @escaping TransferProgress) async throws
        -> String
    {
        switch self {
        case .image(let attachment):
            try await session.upload(attachment.bytes, name: attachment.name, folder: folder, progress: progress)
        case .file(let file):
            try await session.upload(file, folder: folder, progress: progress)
        case .transferred(let value):
            try await session.upload(value.file, folder: folder, progress: progress)
        }
    }
}

/// A file on its way to or from the computer, and how far it is.
@MainActor @Observable
final class FileTransfer {
    enum Way { case up, down }
    let name: String
    let way: Way
    /// Its size in bytes; 0 where the computer did not tell.
    private(set) var total: Int
    private(set) var done = 0
    /// It has gone on long enough to be shown: most are over before.
    private(set) var shown = false
    @ObservationIgnored var stop: (() -> Void)?

    init(_ name: String, _ way: Way, total: Int) {
        self.name = name
        self.way = way
        self.total = total
        Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(way == .up ? 0 : 450))
            self?.shown = true
        }
    }

    func sized(_ total: Int) { self.total = total }
    func reached(_ done: Int) { self.done = done }
    func cancel() { stop?() }

    var part: Double? { total > 0 ? min(1, Double(done) / Double(total)) : nil }
}

/// A transfer at a page's foot: which file, how much of it is there, and
/// Cancel.
struct TransferPlane: View {
    let transfer: FileTransfer
    @Environment(\.dynamicTypeSize) private var size

    private var amount: Text {
        let done = FileWords.size(transfer.done)
        guard transfer.total > 0 else { return Text(verbatim: done) }
        return Text("\(done) of \(FileWords.size(transfer.total))")
    }

    private var bar: some View { ProgressView(value: transfer.part).progressViewStyle(.linear).tint(.primary) }

    private var cancel: some View {
        Button("Cancel") { transfer.cancel() }
            .buttonStyle(.plain).font(.subheadline.weight(.semibold)).foregroundStyle(Brand.blue)
            .accessibilityIdentifier("file-transfer-cancel")
    }

    var body: some View {
        // At the largest sizes what stands at a line's end goes under it.
        let large = size.isAccessibilitySize
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: large ? .firstTextBaseline : .center, spacing: Measure.gap) {
                Image(systemName: transfer.way == .up ? "arrow.up" : "arrow.down")
                    .font(.footnote.weight(.semibold)).foregroundStyle(.secondary)
                    .dynamicTypeSize(...DynamicTypeSize.xxxLarge).frame(width: large ? 28 : 20)
                    .accessibilityHidden(true)
                Text(transfer.way == .up ? "Uploading \(transfer.name)" : "Downloading \(transfer.name)")
                    .font(.subheadline.weight(.medium)).lineLimit(large ? 3 : 1).truncationMode(.middle)
                Spacer(minLength: large ? 0 : 6)
                if !large { cancel.fixedSize() }
            }
            if large {
                bar
                amount.font(.footnote.monospacedDigit()).foregroundStyle(Ink.secondary)
                cancel
            } else {
                HStack(spacing: 10) {
                    bar
                    amount.font(.footnote.monospacedDigit()).foregroundStyle(Ink.secondary).fixedSize()
                }
            }
        }
        .padding(.horizontal, Measure.inset).padding(.vertical, 10)
        .background(Plane.raised, in: .rect(cornerRadius: Measure.corner))
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("file-transfer")
    }
}

/// Files that only pass through this device, to be looked at, shared or
/// saved elsewhere: each in a folder of its own that no other app reads,
/// until it was used, or until the next launch.
enum PassingFile {
    private static let root: URL = {
        let root = URL.temporaryDirectory.appending(component: "Moonship-Files", directoryHint: .isDirectory)
        try? FileManager.default.removeItem(at: root)
        return root
    }()

    /// Where a file of this name goes.
    static func place(named name: String) throws -> URL {
        guard !name.isEmpty, !name.contains("/"), name != ".", name != ".." else { throw BridgeFailure.malformed }
        let folder = root.appending(component: UUID().uuidString, directoryHint: .isDirectory)
        try FileManager.default.createDirectory(
            at: folder, withIntermediateDirectories: true, attributes: [.protectionKey: FileProtectionType.complete])
        return folder.appending(component: name)
    }

    static func write(_ bytes: Data, named name: String) throws -> URL {
        let file = try place(named: name)
        try bytes.write(to: file, options: [.withoutOverwriting, .completeFileProtection])
        return file
    }

    static func remove(_ file: URL) { try? FileManager.default.removeItem(at: file.deletingLastPathComponent()) }
}

/// Use the system's file picker for the final copy. The file channel only
/// publishes to the app's private temporary directory.
struct FileExport: Identifiable {
    let id = UUID()
    let source: URL
}

struct DownloadPicker: UIViewControllerRepresentable {
    let item: FileExport
    let finished: () -> Void
    @MainActor final class Coordinator: NSObject, UIDocumentPickerDelegate {
        let finished: () -> Void
        init(_ finished: @escaping () -> Void) { self.finished = finished }
        func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) {
            finished()
        }
        func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) { finished() }
    }

    func makeCoordinator() -> Coordinator { Coordinator(finished) }
    func makeUIViewController(context: Context) -> UIDocumentPickerViewController {
        let picker = UIDocumentPickerViewController(forExporting: [item.source], asCopy: true)
        picker.delegate = context.coordinator
        return picker
    }
    func updateUIViewController(_ controller: UIDocumentPickerViewController, context: Context) {}
}
