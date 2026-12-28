import AVFAudio
import MoonshipBridge
import SwiftUI

/// Who hears a person, and in which language: by their own choice, else this phone itself in its
/// own language.
@MainActor enum Ears {
    /// Who hears, or what is in the way.
    enum Found {
        case ear(any Ear, language: String)
        case trouble(TalkTrouble)
        /// The person is to be asked: the phone has yet to fetch the language, or cannot hear it.
        case asks
    }

    #if DEBUG
        /// Hears in place of the phone where a test or a picture speaks.
        static var scripted: (any Ear)?
    #endif

    /// Who hears `language`.
    static func find(_ language: String) async -> Found {
        #if DEBUG
            if let scripted { return .ear(scripted, language: language) }
        #endif
        guard await AVAudioApplication.requestRecordPermission() else { return .trouble(.refused) }
        let (recognizers, here) = await PhoneHearing.recognizers(language)
        return here ? .ear(PhoneEar(recognizers: recognizers), language: language) : .asks
    }

    /// The languages one may want to talk in, the first the likeliest: that of the app, the
    /// phone's others, and English, in which many tell an agent what to do who say all else in
    /// their own. `chosen` stands for its language with the country it was chosen with.
    static func languages(
        _ chosen: String, app: [String] = Bundle.main.preferredLocalizations,
        phone: [String] = Locale.preferredLanguages
    ) -> [String] {
        var all = [String]()
        // The app's own has no country: the phone's may say it.
        let own = app.map { tag in phone.first { SpokenWords.language($0) == SpokenWords.language(tag) } ?? tag }
        for tag in own + phone + [chosen, "en-US"] where !tag.isEmpty {
            let language = SpokenWords.language(tag)
            if all.contains(where: { SpokenWords.language($0) == language }) { continue }
            all.append(SpokenWords.language(chosen) == language ? chosen : whole(tag))
        }
        return all
    }

    /// The one a person talks in unless they say another.
    static var language: String {
        let chosen = Preferences.shared.talkLanguage
        return chosen.isEmpty ? languages("")[0] : chosen
    }

    /// A tag with the country where most speak it, where it names none.
    private static func whole(_ tag: String) -> String {
        let locale = Locale(identifier: tag)
        guard locale.language.region == nil, let code = locale.language.languageCode?.identifier else {
            return locale.identifier(.bcp47)
        }
        let region = Locale(identifier: locale.language.maximalIdentifier).language.region?.identifier
        return region.map { code + "-" + $0 } ?? code
    }

    /// A language in the app's own: "Turkish".
    static func name(_ tag: String) -> String {
        let app = Locale(identifier: Bundle.main.preferredLocalizations.first ?? "en")
        let name = app.localizedString(forLanguageCode: SpokenWords.language(tag)) ?? tag
        return name.prefix(1).uppercased(with: app) + name.dropFirst()
    }
}

extension Computer {
    /// Names that are written here as they are on the computer: its projects with their branches,
    /// and its agents.
    var spokenNames: [String] {
        let work = projects.rows.compactMap(\.workspace).flatMap { [$0.project, $0.name, $0.branch] }
        let agents = (agentProfiles ?? []).map { AgentName.title($0.agent) }
        var seen = Set<String>()
        return Array(
            (["Moonship"] + agents + work).map(HiddenCharacters.removed(from:))
                .filter { (3...40).contains($0.count) && seen.insert($0).inserted }.prefix(100))
    }
}

extension Fleet {
    /// The microphone of a field was pressed: it listens, or has heard enough.
    func talk(_ talk: Talk, names: [String]) {
        guard !talk.isBusy else { return talk.finish() }
        Tick.light()
        let language = Ears.language
        talk.begin(names: names) {
            await Ears.find(language)
        } asks: { [weak self] in
            self?.askWhoHears { self?.talk(talk, names: names) }
        }
    }

    /// From here on `talk` hears another language.
    func talk(_ talk: Talk, in language: String) {
        Preferences.shared.talkLanguage = language
        guard talk.isBusy else { return }
        Task {
            switch await Ears.find(language) {
            case .ear(let ear, let language): talk.speak(language, by: ear)
            case .trouble(let why):
                talk.finish()
                talk.note = .trouble(why)
            case .asks:
                talk.finish()
                askWhoHears()
            }
        }
    }

    /// Asks who hears, and in which language. Once that is chosen `then` is done.
    func askWhoHears(then: (() -> Void)? = nil) {
        talkBegins = then
        panel = .talk
    }

    /// Who hears was chosen, or the question put away.
    func whoHears(chosen: Bool) {
        let begins = chosen ? talkBegins : nil
        talkBegins = nil
        if case .talk = panel { panel = nil }
        begins?()
    }
}

/// Who hears, and in which language: a sheet as one begins to talk, and a page of Settings.
struct HeardByPage: View {
    /// In a sheet: what is chosen puts it away.
    var chosen: (() -> Void)?
    @Environment(Preferences.self) private var preferences
    /// The languages that the phone can have, and what it can do with the one that is chosen;
    /// nothing until the system said so.
    @State private var all = [String]()
    @State private var own: OwnEar?
    /// How far a language is that is fetched, from 0 to 1, and whether that failed.
    @State private var part: Double?
    @State private var failed = false

    private var language: String { Ears.language }
    private var name: String { Ears.name(language) }

    var body: some View {
        Form {
            Section {
                Picker("Language", selection: Binding(get: { language }, set: { preferences.talkLanguage = $0 })) {
                    ForEach(shown, id: \.self) { Text(verbatim: Ears.name($0)).tag($0) }
                }
                .accessibilityIdentifier("heard-language")
            }
            Section {
                phone
            } header: {
                CardTitle("Heard By")
            } footer: {
                Text("Your words are written into the field as you talk. Nothing goes to an agent before you send it.")
            }
        }
        .task { all = await PhoneHearing.languages() }
        .task(id: language) {
            (own, part, failed) = (nil, nil, false)
            own = await PhoneHearing.ear(language)
        }
        .accessibilityIdentifier("heard-by")
    }

    /// The likely ones first, then all others the phone can have by their names.
    private var shown: [String] {
        let near = Ears.languages(language)
        var seen = Set(near.map(SpokenWords.language))
        let others = all.filter { seen.insert(SpokenWords.language($0)).inserted }
        return near + others.sorted { Ears.name($0).localizedStandardCompare(Ears.name($1)) == .orderedAscending }
    }

    private var phone: some View {
        let fetches = own == .fetches && part == nil
        return HStack(spacing: Measure.gap) {
            Button {
                chosen?()
            } label: {
                VStack(alignment: .leading, spacing: 2) {
                    ThisPhone.shared.kind == .tablet ? Text("This iPad") : Text("This iPhone")
                    about.font(.footnote).foregroundStyle(Ink.secondary)
                    if let part { ProgressView(value: part).padding(.vertical, 4) }
                }
                .frame(maxWidth: .infinity, alignment: .leading).contentShape(.rect)
            }
            .buttonStyle(.plain).disabled(own != .hears || chosen == nil)
            .accessibilityAddTraits(own == .hears ? .isSelected : [])
            .accessibilityIdentifier("ear-phone")
            if fetches {
                Button("Download", action: fetch).buttonStyle(PlainAnswer()).font(.subheadline.weight(.semibold))
                    .accessibilityIdentifier("ear-phone-fetch")
            } else if own == .hears {
                Image(systemName: "checkmark").font(.body.weight(.semibold)).accessibilityHidden(true)
            }
        }
    }

    private var about: Text {
        if failed { return Text("\(name) could not be downloaded. Try again.") }
        if part != nil { return Text("Downloading \(name).") }
        return switch own {
        case .fetches: Text("Can hear \(name) once it is downloaded.")
        case .never: Text("Cannot hear \(name) by itself.")
        case .hears, nil: Text("Hears by itself. What you say stays here.")
        }
    }

    private func fetch() {
        let language = language
        (part, failed) = (0, false)
        Task {
            do {
                try await PhoneHearing.fetch(language) { if self.language == language { part = $0 } }
                guard self.language == language else { return }
                own = await PhoneHearing.ear(language)
                failed = own != .hears
            } catch {
                guard self.language == language else { return }
                failed = true
            }
            part = nil
        }
    }
}

/// The question who hears, as one begins to talk.
struct HeardBySheet: View {
    @Environment(Fleet.self) private var fleet

    var body: some View {
        HeardByPage { fleet.whoHears(chosen: true) }
            .sheetTitle("Heard By") { fleet.whoHears(chosen: false) }
    }
}
