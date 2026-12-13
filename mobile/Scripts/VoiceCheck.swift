import AVFAudio
import Foundation
import Speech

/// Feed a short, synthesized fixture through the exact same converter,
/// on-device recognition and partial-result handling as the iPhone.
@main
struct VoiceCheck {
    @MainActor static func main() async {
        do {
            let locale = Locale(identifier: CommandLine.arguments[1])
            let input = URL(filePath: CommandLine.arguments[2])
            let module = try await Transcription.module(for: locale)
            let file = try AVAudioFile(forReading: input)
            let format = file.processingFormat
            let (buffers, continuation) = Transcription.Buffers.makeStream()
            while file.framePosition < file.length {
                let size = min(2048, file.length - file.framePosition)
                continuation.yield(try file.read(frameCount: AVAudioFrameCount(size)))
            }
            continuation.finish()
            var text = ""
            try await Transcription.run(module: module, input: buffers, format: format) { result in text = result }
            print(locale.identifier, text)
            guard text.localizedCaseInsensitiveContains("terminal") else { exit(1) }
        } catch {
            print(error.localizedDescription)
            exit(2)
        }
    }
}
