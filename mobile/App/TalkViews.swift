import MoonshipBridge
import SwiftUI

// Talking as a person sees it, as in a window (`app/voice/paint.rs`): the microphone left of Send,
// and while it listens, in the field's row of controls, the way to take it back, how loud it is, the
// language, for how long, and the microphone in red, which stops it.

/// The microphone at rest. Held it asks for the language, and who hears.
struct TalkButton: View {
    let talk: Talk
    let names: () -> [String]
    @Environment(Fleet.self) private var fleet

    var body: some View {
        Menu {
            TalkLanguages(talk: talk)
        } label: {
            Image(systemName: "mic").font(.body.weight(.medium)).foregroundStyle(Ink.secondary)
                .frame(width: 40, height: Measure.target).contentShape(.rect)
                .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        } primaryAction: {
            fleet.talk(talk, names: names())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text("Talk Instead of Typing"))
        .accessibilityIdentifier("talk")
    }
}

/// The window's own key for talking, which begins and ends it. One button has it all the while, around the
/// field's row and not in it: what is in that row while one talks does not hear the keys.
struct TalkKey: ViewModifier {
    let talk: Talk
    /// Whether one can talk there now.
    let isOn: Bool
    let names: () -> [String]
    @Environment(Fleet.self) private var fleet
    @Environment(\.hasKeys) private var hasKeys

    func body(content: Content) -> some View {
        content.background {
            if hasKeys, isOn || talk.isBusy {
                Button("Talk Instead of Typing") { fleet.talk(talk, names: names()) }
                    .keyboardShortcut(.space, modifiers: [.command, .shift]).opacity(0).accessibilityHidden(true)
            }
        }
    }
}

/// Whether its field is in sight: nobody is heard out of sight, also not in a window that was put to the back
/// while another one of the app stays in front.
struct TalkSeen: ViewModifier {
    let talk: Talk
    @Environment(\.scenePhase) private var phase

    func body(content: Content) -> some View {
        content
            .onAppear { talk.isSeen(true) }
            .onDisappear { talk.isSeen(false) }
            .onChange(of: phase == .background) { talk.isAway($1) }
    }
}

/// The languages one may talk in, and who hears.
private struct TalkLanguages: View {
    let talk: Talk
    @Environment(Fleet.self) private var fleet

    var body: some View {
        let now = talk.isBusy && !talk.language.isEmpty ? talk.language : Ears.language
        Picker("Language", selection: Binding(get: { now }, set: { fleet.talk(talk, in: $0) })) {
            ForEach(Ears.languages(now), id: \.self) { Text(verbatim: Ears.name($0)).tag($0) }
        }
        .pickerStyle(.inline)
        Button("Heard By…", systemImage: "ear") {
            // What was said by then stays.
            talk.finish()
            fleet.askWhoHears()
        }
    }
}

/// The way out of talking, in the place of "+": what was said since it began goes.
struct TalkCancel: View {
    let talk: Talk

    var body: some View {
        Button {
            talk.drop()
        } label: {
            Image(systemName: "xmark").font(.body.weight(.medium)).dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                .frame(width: 40, height: Measure.target).contentShape(.rect)
        }
        .buttonStyle(.plain).accessibilityLabel(Text("Cancel")).accessibilityIdentifier("talk-cancel")
    }
}

/// While it listens: how loud it is, the language, for how long, and the microphone in red.
struct TalkStrip: View {
    let talk: Talk

    var body: some View {
        HStack(spacing: 0) {
            TalkWave(bars: talk.bars).frame(minWidth: 0, maxWidth: .infinity).frame(height: Measure.target)
                .padding(.trailing, Measure.gap)
            if !talk.language.isEmpty { TalkLanguage(talk: talk) }
            TimelineView(.periodic(from: .now, by: 1)) { _ in
                Text(verbatim: talk.time).font(.subheadline).monospacedDigit().foregroundStyle(Ink.secondary)
                    .frame(minWidth: 36).fixedSize()
            }
            .accessibilityHidden(true)
            stop
        }
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
    }

    /// No square, which is an agent's Stop. A ring once the last words are on their way.
    @ViewBuilder private var stop: some View {
        if talk.phase == .ends {
            ProgressView().controlSize(.small).frame(width: 40, height: Measure.target)
                .accessibilityLabel(Text("Writing out the last words")).accessibilityIdentifier("talk-ends")
        } else {
            Button {
                talk.finish()
            } label: {
                ChatRound(symbol: "mic.fill", ink: .white, ground: AnyShapeStyle(Color.red))
                    // Not on yet: what is said now would be lost.
                    .opacity(talk.phase == .begins ? 0.5 : 1)
            }
            .buttonStyle(.plain).accessibilityLabel(Text("Stop Listening")).accessibilityIdentifier("talk-stop")
        }
    }
}

/// The language it listens in, by its two letters: a press has it listen in another one.
private struct TalkLanguage: View {
    let talk: Talk

    var body: some View {
        Menu {
            TalkLanguages(talk: talk)
        } label: {
            Text(verbatim: SpokenWords.language(talk.language).uppercased())
                .font(.subheadline.weight(.medium)).foregroundStyle(Ink.secondary).fixedSize()
                .frame(minWidth: 36, minHeight: Measure.target).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text("Language")).accessibilityValue(Text(verbatim: Ears.name(talk.language)))
        .accessibilityIdentifier("talk-language")
    }
}

/// How loud it is, as bars, the newest at the end.
private struct TalkWave: View {
    let bars: TalkBars
    private static let (bar, gap, least, most): (CGFloat, CGFloat, CGFloat, CGFloat) = (3, 2, 3, 18)

    var body: some View {
        let all = bars.all
        Canvas { context, size in
            let step = Self.bar + Self.gap
            for (at, loud) in all.reversed().prefix(Int((size.width + Self.gap) / step)).enumerated() {
                let high = max(Self.least, Self.most * CGFloat(loud).squareRoot())
                let rect = CGRect(
                    x: size.width - CGFloat(at) * step - Self.bar, y: (size.height - high) / 2, width: Self.bar,
                    height: high)
                context.fill(Path(roundedRect: rect, cornerRadius: Self.bar / 2), with: .style(Ink.secondary))
            }
        }
        .accessibilityHidden(true)
    }
}

/// What there is to say about talking, over the field: that nothing was heard, why it stopped, or
/// that what was said was taken back.
struct TalkLine: View {
    let talk: Talk
    let note: TalkNote
    @Environment(Fleet.self) private var fleet
    @Environment(\.openURL) private var openURL

    var body: some View {
        switch note {
        case .trouble where talk.keeps:
            ChatFieldLine(
                symbol: "mic.slash", words: words, id: "talk-note", press: "Try Again", pressID: "talk-again"
            ) {
                fleet.hearAgain(talk)
            }
        case .dropped where talk.keeps:
            ChatFieldLine(
                symbol: "mic", words: String(localized: "What you said was taken back."), id: "talk-note",
                press: "Undo", pressID: "talk-undo"
            ) {
                fleet.hearAgain(talk)
            }
        case .dropped(let words):
            ChatFieldLine(
                symbol: "mic", words: String(localized: "What you said was taken back."), id: "talk-note",
                press: "Undo",
                pressID: "talk-undo"
            ) {
                talk.again(words)
            }
        case .trouble(.refused):
            ChatFieldLine(
                symbol: "mic.slash", words: words, id: "talk-note", press: "Open Settings", pressID: "talk-settings"
            ) {
                if let url = URL(string: UIApplication.openSettingsURLString) { openURL(url) }
            }
        case .trouble(.language), .trouble(.away), .trouble(.said):
            ChatFieldLine(
                symbol: "mic.slash", words: words, id: "talk-note", press: "Heard By…", pressID: "talk-choose"
            ) {
                fleet.askWhoHears()
            }
        case .nothing, .instead, .trouble:
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                Image(systemName: isTrouble ? "mic.slash" : "mic").accessibilityHidden(true)
                Text(verbatim: words).fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("talk-note")
            }
            .font(.footnote).foregroundStyle(isTrouble ? Ink.waitingText : Ink.secondary).padding(.horizontal, 4)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    private var isTrouble: Bool { if case .trouble = note { true } else { false } }

    private var words: String {
        switch note {
        case .nothing, .dropped: String(localized: "Nothing heard.")
        case .trouble(.refused):
            String(localized: "Moonship may not use the microphone. Allow it in Settings.")
        case .trouble(.microphone):
            String(localized: "The microphone could not be used. Another app may have it.")
        case .trouble(.language): String(localized: "\(Ears.name(Ears.language)) could not be heard here.")
        case .instead(let name):
            ThisPhone.shared.kind == .tablet
                ? String(localized: "\(name) is not connected. This iPad hears you meanwhile.")
                : String(localized: "\(name) is not connected. This iPhone hears you meanwhile.")
        case .trouble(.away(let name)) where talk.keeps:
            String(localized: "\(name) was not reached. What you said is kept.")
        case .trouble(.away(let name)):
            String(localized: "\(name) was not reached. What you said until then stands here.")
        case .trouble(.said(let why)) where talk.keeps && !why.isEmpty:
            ChatWords.local(why) + " " + String(localized: "What you said is kept.")
        case .trouble(.said(let why)) where !why.isEmpty: ChatWords.local(why)
        case .trouble(.other) where talk.keeps, .trouble(.said) where talk.keeps:
            String(localized: "Not all of it was written out. What you said is kept.")
        case .trouble(.other), .trouble(.said): String(localized: "It stopped listening. Try again.")
        }
    }
}

extension Talk {
    /// What the empty field says while somebody talks into it.
    var hint: String? {
        switch phase {
        case .listens where isLate: String(localized: "Your words come once you stop")
        case .listens: String(localized: "You can talk now")
        case .ends where isLate: String(localized: "Writing out what you said…")
        default: nil
        }
    }

    /// For how long it listens: "0:07".
    var time: String {
        let seconds = max(0, Int((ContinuousClock.now - since) / .seconds(1)))
        return String(format: "%d:%02d", seconds / 60, seconds % 60)
    }
}
