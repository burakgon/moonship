import AVFAudio
import Speech
import SwiftUI

@MainActor @Observable
final class Dictation {
    enum Phase { case idle, preparing, listening, finishing, downloadRequired, downloading }
    var phase: Phase = .idle
    var text = ""
    var issue: String?
    var languages = [Locale]()
    private(set) var began = Date()
    @ObservationIgnored private var engine: AVAudioEngine?
    @ObservationIgnored private var source: Transcription.Buffers.Continuation?
    @ObservationIgnored private var job: Task<Void, Never>?
    @ObservationIgnored private var generation = UUID()
    @ObservationIgnored private var sessionActive = false
    @ObservationIgnored private var activeWindow = false
    var busy: Bool { phase != .idle && phase != .downloadRequired }

    func scene(_ phase: ScenePhase) {
        activeWindow = phase == .active
        if phase == .background || (phase == .inactive && self.phase == .preparing) {
            cancel()
        } else if phase == .inactive {
            finish()
        }
    }

    func begin(_ locale: Locale, install: Bool = false) {
        guard activeWindow, job == nil else { return }
        issue = nil
        phase = install ? .downloading : .preparing
        let id = UUID()
        generation = id
        job = Task { [self] in
            defer {
                if id == generation {
                    release()
                    if phase != .downloadRequired { phase = .idle }
                    job = nil
                }
            }
            do {
                let module = try await Transcription.module(for: locale, install: install)
                try Task.checkCancellation()
                // Permission and microphone are separate from installing
                // language resources. Require a new tap after a download.
                if install { return }
                guard await AVAudioApplication.requestRecordPermission() else { throw Transcription.Failure.permission }
                try Task.checkCancellation()
                guard activeWindow, generation == id else { return }
                let session = AVAudioSession.sharedInstance()
                try session.setCategory(.record, mode: .measurement)
                try session.setActive(true)
                sessionActive = true
                let engine = AVAudioEngine()
                let node = engine.inputNode
                let format = node.outputFormat(forBus: 0)
                guard format.sampleRate > 0, format.channelCount > 0 else { throw Transcription.Failure.input }
                let (buffers, sink) = Transcription.Buffers.makeStream(bufferingPolicy: .bufferingOldest(24))
                try node.installAudioTap(onBus: 0, bufferSize: 2048, format: format) { buffer, _ in
                    if case .dropped = sink.yield(buffer) { sink.finish(throwing: Transcription.Failure.overloaded) }
                }
                self.engine = engine
                self.source = sink
                engine.prepare()
                try engine.start()
                let base = text
                began = .now
                phase = .listening
                try await Transcription.run(module: module, input: buffers, format: format) { [weak self] words in
                    guard let self, self.generation == id else { return }
                    self.text = Self.append(words, to: base)
                }
            } catch Transcription.Failure.needsModel {
                if id == generation { phase = .downloadRequired }
            } catch {
                if !Task.isCancelled, id == generation { issue = error.localizedDescription }
            }
        }
    }

    static func append(_ speech: String, to draft: String) -> String {
        let words = speech.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !words.isEmpty else { return draft }
        return draft + (draft.last?.isWhitespace == false ? " " : "") + words
    }

    func finish() {
        guard phase == .listening else { return }
        phase = .finishing
        release()
    }

    func cancel() {
        generation = UUID()
        release()
        job?.cancel()
        job = nil
        phase = .idle
    }

    private func release() {
        engine?.stop()
        engine?.inputNode.removeTap(onBus: 0)
        engine = nil
        source?.finish()
        source = nil
        if sessionActive {
            try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
            sessionActive = false
        }
    }
}

struct VoiceButton: View {
    @Binding var draft: String
    @State private var presented = false
    var willOpen: (() -> Void)?
    var body: some View {
        Button {
            willOpen?()
            presented = true
        } label: {
            Image(systemName: "mic").frame(width: 44, height: 44).contentShape(.circle)
        }
        .accessibilityLabel("Dictate")
        .accessibilityIdentifier("voice-draft")
        .sheet(isPresented: $presented) {
            NavigationStack { VoiceDraft(draft: $draft) }
                .presentationDetents([.medium, .large])
        }
    }
}

private struct VoiceDraft: View {
    @Binding var draft: String
    @State private var capture = Dictation()
    @AppStorage("voice-language") private var preference = ""
    @Environment(\.theme) private var theme
    @Environment(\.scenePhase) private var phase
    @Environment(\.dismiss) private var dismiss
    @FocusState private var reviewing: Bool

    private var locale: Locale { preference.isEmpty ? .current : Locale(identifier: preference) }
    private func display(_ value: Locale) -> String {
        Locale.current.localizedString(forIdentifier: value.identifier) ?? value.identifier
    }

    var body: some View {
        VStack(spacing: 12) {
            HStack {
                Menu {
                    Button("System") { preference = "" }
                    ForEach(capture.languages, id: \.identifier) { language in
                        Button(display(language)) { preference = language.identifier }
                    }
                } label: {
                    Label(display(locale), systemImage: "globe").lineLimit(1).truncationMode(.tail)
                }.disabled(capture.busy)
                Spacer()
                if capture.phase == .listening {
                    HStack(spacing: 5) {
                        Circle().fill(.red).frame(width: 8, height: 8)
                        Text(capture.began, style: .timer).monospacedDigit().fixedSize()
                    }
                } else {
                    Label("On device", systemImage: "lock.shield").font(.caption).foregroundStyle(theme.muted)
                }
            }
            TextEditor(text: $capture.text)
                .focused($reviewing).disabled(capture.busy)
                .accessibilityIdentifier("dictated-text")
                .scrollContentBackground(.hidden).padding(10)
                .background(.primary.opacity(0.055), in: .rect(cornerRadius: 18))
                .overlay(alignment: .topLeading) {
                    if capture.text.isEmpty && !reviewing {
                        Text(
                            capture.phase == .listening
                                ? "Listening…" : "Review the text before adding it to your draft."
                        )
                        .foregroundStyle(theme.muted).padding(16).allowsHitTesting(false)
                    }
                }
            if let issue = capture.issue {
                Text(verbatim: issue).font(.footnote).foregroundStyle(.secondary)
            }
            controls
        }
        .padding(.horizontal, 18).padding(.bottom, 14)
        .navigationTitle("Dictate").navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) {
                Button("Cancel") {
                    capture.cancel()
                    dismiss()
                }
            }
            ToolbarItem(placement: .confirmationAction) {
                Button("Insert") {
                    draft = Dictation.append(capture.text, to: draft)
                    dismiss()
                }.disabled(capture.busy || capture.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                    .accessibilityIdentifier("insert-dictation")
            }
        }
        .task {
            let languages = await DictationTranscriber.supportedLocales
            capture.languages = languages.sorted {
                display($0).localizedStandardCompare(display($1)) == .orderedAscending
            }
        }
        .task(id: capture.phase) {
            if capture.phase == .listening {
                try? await Task.sleep(for: .seconds(120))
                if !Task.isCancelled { capture.finish() }
            }
        }
        .onChange(of: preference) { _, _ in
            capture.cancel()
            capture.issue = nil
        }
        .onChange(of: phase, initial: true) { _, value in capture.scene(value) }
        .onReceive(NotificationCenter.default.publisher(for: AVAudioSession.interruptionNotification)) { _ in
            capture.finish()
        }
        .onDisappear { capture.cancel() }
    }

    @ViewBuilder private var controls: some View {
        switch capture.phase {
        case .idle:
            Button {
                reviewing = false
                capture.begin(locale)
            } label: {
                Label("Start dictation", systemImage: "mic.fill").frame(maxWidth: .infinity)
            }
            .controlSize(.large).prominentAction()
        case .listening:
            Button("Stop", systemImage: "stop.fill") { capture.finish() }
                .buttonStyle(.glassProminent).tint(Color(rgb: 0xb72c37)).foregroundStyle(.white).controlSize(.large)
        case .downloadRequired:
            Text("Download the language model to dictate on this device.").font(.footnote)
            Button("Download", systemImage: "arrow.down.circle") { capture.begin(locale, install: true) }
                .prominentAction()
        case .preparing, .finishing, .downloading:
            ProgressView().frame(height: 48)
        }
    }
}
