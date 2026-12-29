import Foundation
import UniformTypeIdentifiers

/// Takes what another app hands over, and leaves it for Moonship. Files are copied and never read into memory: an
/// extension has little of that, and a film is large.
@MainActor struct ShareTaking {
    enum Failure: Error, Equatable { case large(String), unreadable }

    /// What a thing that was handed over comes as.
    enum Kind: Equatable { case file(String), link, words }

    /// A file is one before it is words: a text file says both. A web page is its address, and not the page.
    static func kind(_ types: [String]) -> Kind? {
        let known = types.compactMap { UTType($0) }
        if known.contains(where: { $0.conforms(to: .fileURL) }) {
            let named = types.first { UTType($0).map { !$0.conforms(to: .url) && $0.conforms(to: .data) } == true }
            return .file(named ?? UTType.data.identifier)
        }
        if known.contains(where: { $0.conforms(to: .url) }) { return .link }
        if let type = types.first(where: { type in
            UTType(type).map { ($0.conforms(to: .data) || $0.conforms(to: .package)) && !$0.conforms(to: .text) } == true
        }) {
            return .file(type)
        }
        if known.contains(where: { $0.conforms(to: .text) }) { return .words }
        return types.first.map { .file($0) }
    }

    /// The words of a link: its address, under the title that came with it.
    static func link(_ address: String, titled title: String?) -> String {
        let title = (title ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        return title.isEmpty || title == address || title.contains(address) ? (title.isEmpty ? address : title) : title + "\n" + address
    }

    let folder: URL

    /// All of it as one, with its files in their place.
    func take(_ items: [NSExtensionItem]) async throws -> SystemIntake {
        var intake = SystemIntake()
        guard intake.makePlace(in: folder) else { throw Failure.unreadable }
        var words = [String](), left = SystemIntake.largest
        do {
            for item in items {
                let said = item.attributedContentText?.string ?? item.attributedTitle?.string
                var used = false
                for provider in item.attachments ?? [] {
                    switch Self.kind(provider.registeredTypeIdentifiers) {
                    case .file(let type):
                        guard intake.files.count < SystemIntake.most else { continue }
                        let file = try await copy(provider, type, to: intake.file(intake.files.count, in: folder), most: left)
                        intake.files.append(file.name)
                        left -= file.size
                    case .link:
                        guard let address = await Self.address(provider) else { continue }
                        words.append(Self.link(address, titled: used ? nil : said))
                        used = true
                    case .words:
                        guard let text = await Self.text(provider), !words.contains(text) else { continue }
                        words.append(text)
                        used = true
                    case nil: continue
                    }
                }
                // What was written beside a picture goes along.
                if !used, let said, !said.allSatisfy(\.isWhitespace) { words.append(said) }
            }
        } catch {
            intake.remove(from: folder)
            throw error
        }
        intake.text = words.joined(separator: "\n\n")
        return intake
    }

    private func copy(
        _ provider: NSItemProvider, _ type: String, to place: URL, most: Int
    ) async throws -> (name: String, size: Int) {
        let given = await Self.called(provider)
        return try await withCheckedThrowingContinuation { done in
            // The file is there only while this is run.
            provider.loadFileRepresentation(forTypeIdentifier: type) { url, _ in
                done.resume(
                    with: Result {
                        guard let url else { throw Failure.unreadable }
                        let name = Self.name(given, of: url)
                        let facts = try url.resourceValues(forKeys: [.fileSizeKey, .isDirectoryKey])
                        guard facts.isDirectory != true else { throw Failure.unreadable }
                        let size = facts.fileSize ?? 0
                        guard size <= most else { throw Failure.large(name) }
                        try FileManager.default.copyItem(at: url, to: place)
                        return (name, size)
                    })
            }
        }
    }

    /// What its app calls it; or, where that says nothing, the file it hands over. The copy that the system makes has
    /// the name of its kind then, as "PDF document".
    private static func called(_ provider: NSItemProvider) async -> String? {
        if let name = provider.suggestedName, !name.isEmpty { return name }
        guard provider.hasItemConformingToTypeIdentifier(UTType.fileURL.identifier) else { return nil }
        return await withCheckedContinuation { done in
            _ = provider.loadObject(ofClass: URL.self) { url, _ in
                done.resume(returning: url.flatMap { $0.isFileURL ? $0.lastPathComponent : nil })
            }
        }
    }

    /// As its app calls it, with the ending of what it is.
    nonisolated static func name(_ given: String?, of url: URL) -> String {
        let ending = url.pathExtension
        guard let given, !given.isEmpty else { return url.lastPathComponent }
        let named = (given as NSString).lastPathComponent
        return ending.isEmpty || (named as NSString).pathExtension.lowercased() == ending.lowercased() ? named : named + "." + ending
    }

    private static func address(_ provider: NSItemProvider) async -> String? {
        await withCheckedContinuation { done in
            _ = provider.loadObject(ofClass: URL.self) { url, _ in done.resume(returning: url?.absoluteString) }
        }
    }

    private static func text(_ provider: NSItemProvider) async -> String? {
        await withCheckedContinuation { done in
            _ = provider.loadObject(ofClass: String.self) { text, _ in done.resume(returning: text) }
        }
    }
}
