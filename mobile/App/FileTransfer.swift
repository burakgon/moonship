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
