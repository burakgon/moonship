import MoonshipBridge
import SwiftUI
import UIKit
import UniformTypeIdentifiers

// What is pasted into a field whose words go to an agent: a picture or a file goes with the words, words with pictures
// among them bring those along, and words copied out of a chat bring what stood with them there.

/// What one thing on the clipboard is to such a field.
enum FieldPasted: Equatable {
    /// As the field takes them itself.
    case words
    /// Words with their pictures, as notes, mails and pages are copied.
    case mixed
    case file(UTType)

    /// `kinds`: as what the app it was copied in offers it, the best first; `named`: the name of a file. Cells of a table
    /// come as a picture, too, and are words.
    init(_ kinds: [String], named: String?) {
        let kinds = kinds.compactMap { UTType($0) }
        func has(_ those: UTType...) -> Bool { kinds.contains { kind in those.contains { kind.conforms(to: $0) } } }
        let ending = UTType(filenameExtension: ((named ?? "") as NSString).pathExtension)
        if let ending, !ending.isDynamic, let file = kinds.first(where: { $0.conforms(to: ending) }) {
            self = .file(file)
        } else if kinds.contains(.flatRTFD) {
            self = .mixed
        } else if !has(.plainText, .rtf), let file = kinds.first(where: { $0.conforms(to: .image) }) {
            self = .file(file)
        } else if !has(.text, .url), let file = kinds.first(where: { $0.conforms(to: .data) }) {
            self = .file(file)
        } else {
            self = .words
        }
    }

    /// Of words with pictures: the words, and each picture with its name.
    static func parts(_ data: Data) -> (words: String, pictures: [(name: String, bytes: Data)])? {
        guard let text = try? NSAttributedString(
            data: data, options: [.documentType: NSAttributedString.DocumentType.rtfd], documentAttributes: nil)
        else { return nil }
        var pictures = [(name: String, bytes: Data)]()
        text.enumerateAttribute(.attachment, in: NSRange(location: 0, length: text.length)) { value, _, _ in
            guard let one = value as? NSTextAttachment, let bytes = one.fileWrapper?.regularFileContents ?? one.contents else { return }
            let name = (one.fileWrapper?.preferredFilename as NSString?)?.deletingPathExtension
            pictures.append((name?.nilIfEmpty ?? "Image", bytes))
        }
        return (text.string.replacing("\u{fffc}", with: "").trimmingCharacters(in: .whitespacesAndNewlines), pictures)
    }

    /// Reads one as a file of its own. How large it is, is looked at before.
    @MainActor static func file(_ provider: NSItemProvider, as type: UTType) async throws -> Attachment {
        let (bytes, called) = try await withCheckedThrowingContinuation { (next: CheckedContinuation<(Data, String), any Error>) in
            // What it is handed is gone once it is through.
            _ = provider.loadFileRepresentation(for: type) { url, _, why in
                next.resume(
                    with: Result {
                        guard let url else { throw why ?? CocoaError(.fileReadUnknown) }
                        return (try read(url, as: type), url.lastPathComponent)
                    })
            }
        }
        return try file(bytes, as: type, named: provider.suggestedName?.nilIfEmpty, called: called)
    }

    /// Its bytes, where they are not too many.
    fileprivate static func read(_ url: URL, as type: UTType) throws -> Data {
        let isFilm = type.conforms(to: .movie)
        let size = try url.resourceValues(forKeys: [.fileSizeKey]).fileSize ?? 0
        guard size <= (isFilm ? PickedFilm.most : Attachment.limit) else {
            throw isFilm ? PickedFilm.TooLarge() : CocoaError(.fileReadTooLarge) as any Error
        }
        return try Data(contentsOf: url)
    }

    /// `named` by whoever copied it, `called` as it lies here for the moment.
    fileprivate static func file(_ bytes: Data, as type: UTType, named: String?, called: String) throws -> Attachment {
        if type.conforms(to: .image), named.map({ ($0 as NSString).pathExtension.isEmpty }) ?? true {
            return try Attachment.image(bytes, named: named ?? "Image")
        }
        var name = named ?? called
        if (name as NSString).pathExtension.isEmpty, let ending = type.preferredFilenameExtension { name += "." + ending }
        return Attachment(bytes: bytes, name: name)
    }
}

/// A picture or a file on the clipboard, and no words. SwiftUI's field offers no Paste for it, however its view is set
/// up: the command goes on to what stands around the field.
private struct PastedFile: Transferable {
    let file: Result<Attachment, any Error>

    static var transferRepresentation: some TransferRepresentation {
        FileRepresentation(importedContentType: .data) { received in
            let url = received.file
            let type = UTType(filenameExtension: url.pathExtension) ?? .data
            // What has no name of its own is called what its kind is called.
            let isNamed = url.deletingPathExtension().lastPathComponent != type.localizedDescription
            let called = url.lastPathComponent
            return Self(
                file: Result {
                    try FieldPasted.file(FieldPasted.read(url, as: type), as: type, named: isNamed ? called : nil, called: called)
                })
        }
    }
}

/// Takes what is pasted into one field.
@MainActor
final class FieldPaste: NSObject, UITextPasteDelegate {
    /// Where files go from here; nil while the field's words are for nothing that takes any.
    var target: () -> FileTarget? = { nil }
    /// These words were copied out of a chat: brings along what they had with them. The words that stay to be pasted, or
    /// nil where nothing came of it.
    var brings: (FieldOver) -> String? = { _ in nil }
    /// Words of the field were copied or cut; whether they are all it has.
    var copied: (_ words: String, _ all: Bool) -> Void = { _, _ in }

    private static let kinds = [UTType.text, .url, .rtf, .flatRTFD, .image, .audiovisualContent, .pdf, .archive, .data].map(\.identifier)

    func takes(_ field: UITextView) {
        guard field.pasteDelegate !== self else { return }
        field.pasteDelegate = self
        field.pasteConfiguration = UIPasteConfiguration(acceptableTypeIdentifiers: Self.kinds)
    }

    func textPasteConfigurationSupporting(
        _ field: any UITextPasteConfigurationSupporting, transform item: any UITextPasteItem
    ) {
        let provider = item.itemProvider
        if provider.registeredTypeIdentifiers.contains(FieldOver.mark), let words = FieldOver.last.flatMap(brings) {
            return item.setResult(string: words)
        }
        switch FieldPasted(provider.registeredTypeIdentifiers, named: provider.suggestedName) {
        case .words: item.setDefaultResult()
        case .file(let type):
            guard let target = target() else { return item.setDefaultResult() }
            item.setNoResult()
            target.take([{ try await FieldPasted.file(provider, as: type) }])
        case .mixed:
            guard let target = target() else { return item.setDefaultResult() }
            Task {
                guard let parts = await Self.mixed(provider), !parts.pictures.isEmpty else { return item.setDefaultResult() }
                if parts.words.isEmpty { item.setNoResult() } else { item.setResult(string: parts.words) }
                target.take(parts.pictures.map { one in { try Attachment.image(one.bytes, named: one.name) } })
            }
        }
    }

    private static func mixed(_ provider: NSItemProvider) async -> (words: String, pictures: [(name: String, bytes: Data)])? {
        let data: Data? = await withCheckedContinuation { next in
            _ = provider.loadDataRepresentation(for: .flatRTFD) { data, _ in next.resume(returning: data) }
        }
        return data.flatMap(FieldPasted.parts)
    }
}

/// What words that were copied out of a chat have with them. The clipboard has the words, for every app, and a mark
/// beside them; the rest is remembered here for as long as the mark is there.
@MainActor
struct FieldOver {
    /// Those that were put there last.
    private(set) static var last: FieldOver?
    static let mark = "com.bgnresearch.moonship.message"

    /// As the clipboard has them, and those that are pasted where the rest comes along: without what a message quotes.
    let words, own: String
    var quotes: [ChatValue] = []
    /// Files on the computer of their chat, and those that stand on this phone.
    var files: [ChatValue] = []
    var attached: [Attachment] = []
    let computer: UUID?
    let place: String

    init(
        words: String, own: String, quotes: [ChatValue], files: [ChatValue], attached: [Attachment] = [], on host: Computer?
    ) {
        (self.words, self.own, self.quotes, self.files, self.attached) = (words, own, quotes, files, attached)
        (computer, place) = (host?.id, host?.profile.name ?? "")
    }

    /// Nothing else was copied since. This reads nothing of it, so that nobody is asked. How often the clipboard has
    /// changed would not tell: it is counted anew without anything having been copied.
    static var stands: Bool { UIPasteboard.general.contains(pasteboardTypes: [mark]) }

    /// Puts the words there; without a mark where they have nothing with them.
    func put() {
        let isAlone = quotes.isEmpty && files.isEmpty && attached.isEmpty
        Self.last = isAlone ? nil : self
        var item: [String: Any] = [UTType.utf8PlainText.identifier: words]
        if !isAlone { item[Self.mark] = Data([1]) }
        UIPasteboard.general.setItems([item])
    }

    /// Copies a message, which can be pasted whole into another chat.
    static func copy(_ item: ChatItem, on host: Computer?) {
        let quoted = item.quoted
        let quotes = (quoted?.quotes ?? []).map { quote in
            var told: [String: ChatValue] = ["from": .string(quote.from), "text": .string(quote.text)]
            told["code"] = quote.code.map(ChatValue.string)
            told["remark"] = quote.remark.map(ChatValue.string)
            return ChatValue.object(told)
        }
        let files = (item["files"]?.array ?? []).filter { $0["path"]?.string?.isEmpty == false }
        FieldOver(words: item.text, own: quoted?.words ?? item.text, quotes: quotes, files: files, on: host).put()
    }

    /// Why files do not come: they are on the computer of the chat they were copied in.
    static func stays(_ files: [ChatValue], on place: String) -> String? {
        guard let first = files.first else { return nil }
        let path = first["path"]?.string ?? ""
        let name = ReviewSource.visible(first["name"]?.string?.nilIfEmpty ?? (path as NSString).lastPathComponent)
        return files.count == 1
            ? String(localized: "\(name) does not come along: it lies on \(place), with the other chat.")
            : String(localized: "\(name) and \(files.count - 1) more do not come along: they lie on \(place), with the other chat.")
    }
}

extension ChatFeed {
    /// Words of the field were copied, all of them: what stands with them goes along where they are pasted next.
    func copied(_ words: String, all: Bool, on host: Computer) {
        // A message's own Copy was it, or this put them there itself.
        guard !FieldOver.stands, all, editing == nil, !isLine, !(extras.empty && attached.isEmpty) else { return }
        FieldOver(words: words, own: words, quotes: extras.quotes, files: extras.files, attached: attached, on: host).put()
    }

    /// Words are pasted that were copied out of a chat: what they had there comes into this field. Not into one's answer,
    /// a line to run or a waiting message; and what stands here already stays the one it is.
    func brings(_ over: FieldOver, on host: Computer) -> String? {
        guard !isLine, editing == nil, asked == nil, writing.chat != nil else { return nil }
        let quotes = over.quotes.filter { quote in !extras.quotes.contains { $0["text"] == quote["text"] && $0["from"] == quote["from"] } }
        let files = over.files.filter { file in !extras.files.contains { $0["path"] == file["path"] } }
        let own = over.attached.filter { file in !attached.contains { $0.id == file.id || $0.name == file.name && $0.bytes == file.bytes } }
        guard !quotes.isEmpty || !files.isEmpty || !own.isEmpty else { return nil }
        let isHere = over.computer == host.id
        extras.quotes += quotes
        if isHere { extras.files += files }
        let target = target()
        for file in own { target.add(Attachment(bytes: file.bytes, name: file.name)) }
        if !isHere, let why = FieldOver.stays(files, on: over.place) { problemWithSend = why }
        typed()
        return over.own
    }
}

extension View {
    /// What is pasted into this field goes there with its words.
    func pastes(
        _ pieces: FieldPieces, to target: @escaping () -> FileTarget?, brings: @escaping (FieldOver) -> String? = { _ in nil },
        copied: @escaping (String, Bool) -> Void = { _, _ in }
    ) -> some View {
        onAppear {
            (pieces.paste.target, pieces.paste.brings, pieces.paste.copied) = (target, brings, copied)
        }
        .pasteDestination(for: PastedFile.self) { pasted in
            target()?.take(pasted.map { one in { try one.file.get() } })
        } validator: {
            target() == nil ? [] : $0
        }
    }
}
