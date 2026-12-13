import AVFAudio
import Foundation
import Speech
import Synchronization

/// Local Apple dictation in both languages. Only bounded in-memory audio
/// buffers reach SpeechAnalyzer. There are no temporary voice files.
enum Transcription {
    typealias Buffers = AsyncThrowingStream<AVReadOnlyAudioPCMBuffer, Error>
    enum Failure: Error, LocalizedError {
        case unavailable, needsModel, input, overloaded, permission
        var errorDescription: String? {
            switch self {
            case .unavailable: String(localized: "On-device dictation isn’t available for this language.")
            case .needsModel: String(localized: "Download the language model to dictate on this device.")
            case .input: String(localized: "Audio input is unavailable.")
            case .overloaded: String(localized: "Dictation paused. Review the last words.")
            case .permission: String(localized: "Allow microphone access in Settings to dictate.")
            }
        }
    }

    static func module(for locale: Locale, install: Bool = false) async throws -> DictationTranscriber {
        guard let resolved = await DictationTranscriber.supportedLocale(equivalentTo: locale) else {
            throw Failure.unavailable
        }
        let module = DictationTranscriber(locale: resolved, preset: .progressiveLongDictation)
        let status = await AssetInventory.status(forModules: [module])
        guard status != .unsupported else { throw Failure.unavailable }
        // Creating a request checks which resources are missing. It
        // doesn't download any files until downloadAndInstall is called.
        if status != .installed, let request = try await AssetInventory.assetInstallationRequest(supporting: [module]) {
            guard install else { throw Failure.needsModel }
            try await request.downloadAndInstall()
        }
        return module
    }

    private final class Chunk: Sendable {
        let pending: Mutex<AVReadOnlyAudioPCMBuffer?>
        init(_ value: AVReadOnlyAudioPCMBuffer) { pending = Mutex(value) }
    }

    private static func converted(_ value: AVReadOnlyAudioPCMBuffer, using converter: AVAudioConverter) throws
        -> AnalyzerInput?
    {
        let destination = converter.outputFormat
        guard value.format == converter.inputFormat else { throw Failure.input }
        let frames = ceil(Double(value.frameLength) * destination.sampleRate / value.format.sampleRate) + 64
        guard frames.isFinite, frames > 0, frames < 1_000_000,
            let buffer = AVAudioPCMBuffer(pcmFormat: destination, frameCapacity: AVAudioFrameCount(frames))
        else {
            throw Failure.input
        }
        let input = Chunk(value)
        var error: NSError?
        let status = converter.convert(to: buffer, error: &error) { _, out in
            input.pending.withLock { source in
                guard let sample = source else {
                    out.pointee = .noDataNow
                    return nil
                }
                source = nil
                out.pointee = .haveData
                return AVAudioPCMBuffer(copying: sample)
            }
        }
        if let error { throw error }
        guard status != .error else { throw Failure.input }
        return buffer.frameLength > 0 ? AnalyzerInput(buffer: buffer) : nil
    }

    /// A partial result replaces the previous words for its time range.
    /// Committed phrases only appear once, even when dictation revises text.
    static func run(
        module: DictationTranscriber, input: Buffers, format: AVAudioFormat,
        update: @escaping @MainActor @Sendable (String) -> Void
    ) async throws {
        guard let output = await SpeechAnalyzer.bestAvailableAudioFormat(compatibleWith: [module], considering: format),
            let converter = AVAudioConverter(from: format, to: output)
        else { throw Failure.input }
        converter.primeMethod = .none
        let analyzer = SpeechAnalyzer(modules: [module])
        let results = module.results
        let reader = Task {
            var segments = [Double: String]()
            for try await result in results {
                try Task.checkCancellation()
                let stamp = result.range.start.seconds
                guard stamp.isFinite else { continue }
                segments = segments.filter { $0.key < stamp }
                segments[stamp] = String(result.text.characters)
                let text = segments.sorted { $0.key < $1.key }.map(\.value).joined()
                await update(text.trimmingCharacters(in: .whitespacesAndNewlines))
            }
        }
        do {
            let stream = input.compactMap { @Sendable buffer in try converted(buffer, using: converter) }
            if let last = try await analyzer.analyzeSequence(stream) {
                try await analyzer.finalizeAndFinish(through: last)
            } else {
                await analyzer.cancelAndFinishNow()
            }
            try await reader.value
        } catch {
            reader.cancel()
            await analyzer.cancelAndFinishNow()
            throw error
        }
    }
}
