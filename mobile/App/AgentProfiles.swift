import Foundation
import MoonshipBridge
import SwiftUI

/// One window of a plan: what of it is used, in percent, and when it
/// starts anew, by the computer's reading (`moonship usage`).
struct PlanWindow: Equatable {
    enum Kind: Equatable { case fiveHours, week, month, other }
    let kind: Kind
    /// What it is for, where it is not the whole plan: "Fable".
    let scope: String
    let used: Double
    /// When it starts anew, in seconds since 1970; none where not named.
    let resets: UInt64?
    /// Whether it is the one that holds starts back now.
    let binds: Bool

    /// What is left, as the window's card rounds it.
    var left: Int { Int((100 - used).rounded(.down)) }
}

/// What a profile's plan has left, as its computer read it.
struct PlanReading: Equatable {
    /// Signed out; an agent that tells no limits (Pi and OpenCode run on
    /// a key of their own); or any other.
    enum Problem: Equatable { case signedOut, unsupported, other }
    /// When the computer read it, by its own clock, in seconds since 1970.
    var read: UInt64?
    var plan = ""
    var windows: [PlanWindow] = []
    /// The window to show beside a start of the profile.
    var show: Int?
    var problem: Problem?

    /// A reading, or nil where the text is none: kinds and members not
    /// known here are read as well as they can be, and never break it.
    init?(json text: String) {
        guard let object = try? JSONSerialization.jsonObject(with: Data(text.utf8)) as? [String: Any] else {
            return nil
        }
        read = (object["read"] as? NSNumber).map { $0.int64Value }.flatMap { $0 > 0 ? UInt64($0) : nil }
        if let problem = object["problem"] as? String {
            self.problem = problem == "signed out" ? .signedOut : problem == "unsupported" ? .unsupported : .other
            return
        }
        guard let windows = object["windows"] as? [Any] else { return nil }
        plan = object["plan"] as? String ?? ""
        self.windows = windows.compactMap { item in
            guard let window = item as? [String: Any], let used = (window["used"] as? NSNumber)?.doubleValue,
                used.isFinite
            else { return nil }
            let kind: PlanWindow.Kind =
                switch window["kind"] as? String {
                case "five_hours": .fiveHours
                case "week": .week
                case "month": .month
                default: .other
                }
            let resets = (window["resets"] as? NSNumber).map { $0.int64Value }.flatMap { $0 > 0 ? UInt64($0) : nil }
            return PlanWindow(
                kind: kind, scope: window["scope"] as? String ?? "", used: used, resets: resets,
                binds: (window["binds"] as? NSNumber)?.boolValue ?? false)
        }
        // `show` counts the windows as the computer wrote them: one read
        // past here moves it.
        if let show = (object["show"] as? NSNumber)?.intValue, windows.indices.contains(show),
            self.windows.count == windows.count
        {
            self.show = show
        }
    }

    /// The window to show beside a start.
    var shown: PlanWindow? { show.map { windows[$0] } }

    /// What stands after a new reading: a reading that failed leaves the
    /// last one with windows standing.
    static func kept(_ last: PlanReading?, then new: PlanReading) -> PlanReading {
        if new.problem == .other, let last, last.problem == nil, !last.windows.isEmpty { return last }
        return new
    }
}

/// The inks a reading is said in.
enum PlanInk: Equatable {
    case second, waiting, failed, third

    var color: Color {
        switch self {
        case .second: Ink.secondary
        case .waiting: Ink.waitingText
        case .failed: Ink.failed
        case .third: Ink.tertiary
        }
    }
}

/// A plan's reading in words: at the end of a profile's row, and window by
/// window on its options.
enum PlanWords {
    /// "Week", "Fable week", "5 hours", "Month", or another kind's scope.
    static func name(_ window: PlanWindow, bundle: Bundle = .main) -> String {
        let scope = window.scope
        switch (window.kind, scope.isEmpty) {
        case (.week, true): return String(localized: "Week", bundle: bundle)
        case (.week, false): return String(localized: "\(scope) week", bundle: bundle)
        case (.fiveHours, true): return String(localized: "5 hours", bundle: bundle)
        case (.fiveHours, false): return String(localized: "\(scope) 5 hours", bundle: bundle)
        case (.month, true): return String(localized: "Month", bundle: bundle)
        case (.month, false): return String(localized: "\(scope) month", bundle: bundle)
        case (.other, true): return String(localized: "Plan", bundle: bundle)
        case (.other, false): return scope
        }
    }

    static func ink(_ window: PlanWindow) -> PlanInk {
        window.used >= 100 ? .failed : window.left < 25 ? .waiting : .second
    }

    /// What a profile's row says of its plan: nothing where there is no
    /// reading, or one with another problem than being signed out.
    static func row(_ reading: PlanReading?, bundle: Bundle = .main) -> (words: String, ink: PlanInk)? {
        guard let reading else { return nil }
        if reading.problem == .signedOut { return (String(localized: "signed out", bundle: bundle), .third) }
        guard let window = reading.shown else { return nil }
        return words(window, bundle: bundle)
    }

    /// A window in the row's words: "Week 24% left", "Week used up".
    static func words(_ window: PlanWindow, bundle: Bundle = .main) -> (words: String, ink: PlanInk) {
        let name = name(window, bundle: bundle)
        if window.used >= 100 { return (String(localized: "\(name) used up", bundle: bundle), .failed) }
        return (String(localized: "\(name) \(window.left)% left", bundle: bundle), ink(window))
    }

    /// The end of a window's line on the options: what is left and when it
    /// starts anew.
    static func left(
        _ window: PlanWindow, now: Date = .now, zone: TimeZone = .current, locale: Locale = .autoupdatingCurrent,
        bundle: Bundle = .main
    ) -> String {
        let when = window.resets.map {
            ResetWords.when(Date(timeIntervalSince1970: TimeInterval($0)), now: now, zone: zone, locale: locale, bundle: bundle)
        }
        switch (window.used >= 100, when) {
        case (true, nil): return String(localized: "used up", bundle: bundle)
        case (true, let when?): return String(localized: "used up · resets \(when)", bundle: bundle)
        case (false, nil): return String(localized: "\(window.left)% left", bundle: bundle)
        case (false, let when?): return String(localized: "\(window.left)% left · resets \(when)", bundle: bundle)
        }
    }

    /// The windows in the order the options show them: the row's first.
    static func ordered(_ reading: PlanReading) -> [PlanWindow] {
        guard let show = reading.show else { return reading.windows }
        return [reading.windows[show]] + reading.windows.enumerated().filter { $0.offset != show }.map(\.element)
    }
}

/// When a window starts anew, in the phone's zone and words: today's as
/// the time alone, this week's with its day, a later one as its date. In
/// Turkish with the ending the time or month is read with, `Cmt 00:00'da`,
/// where `ending`: a limit's row says the time alone.
enum ResetWords {
    static func when(
        _ date: Date, now: Date, zone: TimeZone, locale: Locale, bundle: Bundle = .main, ending: Bool = true
    ) -> String {
        // The app's language: its bundle's, or a table's own (tr.lproj).
        let turkish = bundle.preferredLocalizations.first == "tr" || bundle.bundlePath.hasSuffix("/tr.lproj")
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = zone
        let days = calendar.dateComponents([.day], from: calendar.startOfDay(for: now), to: calendar.startOfDay(for: date))
            .day ?? 0
        let format = DateFormatter()
        format.timeZone = zone
        format.calendar = calendar
        format.locale = turkish ? Locale(identifier: "tr_TR") : locale
        // A time of day as Moonship writes it, 14:30, whatever the phone's form.
        let words: String
        if days <= 6 {
            format.setLocalizedDateFormatFromTemplate("EEE")
            words = (days <= 0 ? "" : format.string(from: date) + " ") + Clock.time(date, zone: zone)
        } else {
            format.setLocalizedDateFormatFromTemplate(turkish ? "dMMMM" : "dMMM")
            words = format.string(from: date)
        }
        guard turkish, ending else { return words }
        let parts = calendar.dateComponents([.hour, .minute, .month], from: date)
        let ending =
            days > 6
            ? ["ta", "ta", "ta", "da", "ta", "da", "da", "ta", "de", "de", "da", "ta"][(parts.month ?? 1) - 1]
            : read(parts.minute.flatMap { $0 == 0 ? nil : $0 } ?? parts.hour ?? 0)
        return words + "'" + ending
    }

    /// The locative ending of a number as it is read, 0 to 59.
    private static func read(_ number: Int) -> String {
        let units = ["", "de", "de", "te", "te", "te", "da", "de", "de", "da"]
        let tens = ["da", "da", "de", "da", "ta", "de"]
        return number % 10 != 0 ? units[number % 10] : tens[min(number / 10, 5)]
    }
}

/// What a profile's row says: under its name what a press starts, at its
/// end what the plan has left (`PlanLeft`), and to VoiceOver that plan in
/// 0.25's words.
struct NewTabRow: Equatable {
    /// What the plan has left in 0.25's words, in its ink; none until it is
    /// read.
    let plan: (words: String, ink: PlanInk)?
    /// The model and effort the profile names; empty where it names none.
    let model: String
    /// Under the name: what a press starts, the model and effort or the
    /// agent's own choice, "Default"; "Not signed in" where it cannot start.
    let starts: String
    /// After it, in the code font: the profile's own arguments, which go
    /// with every start (0.27); empty where it has none.
    let arguments: String

    static func == (a: Self, b: Self) -> Bool {
        a.plan?.words == b.plan?.words && a.plan?.ink == b.plan?.ink && a.model == b.model && a.starts == b.starts
            && a.arguments == b.arguments
    }

    init(_ profile: AgentProfile, plan: PlanReading?, models: [ModelChoice]?, bundle: Bundle = .main) {
        self.plan = PlanWords.row(plan, bundle: bundle)
        model = Self.model(profile, models: models)
        starts =
            plan?.problem == .signedOut
            ? String(localized: "Not signed in", bundle: bundle)
            : model.isEmpty ? String(localized: "Default", bundle: bundle) : model
        arguments = profile.arguments.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// The second line: "Default · --chrome", the arguments in the code
    /// font; cut at its end where it is too long.
    var line: AttributedString {
        guard !arguments.isEmpty else { return AttributedString(starts) }
        var code = AttributedString(arguments)
        code.inlinePresentationIntent = .code
        return AttributedString(starts + " · ") + code
    }

    /// `Model · Effort` as the models list calls them; the model's own id
    /// until that list is here, so that nothing moves when it comes.
    static func model(_ profile: AgentProfile, models: [ModelChoice]?) -> String {
        guard !profile.model.isEmpty else { return "" }
        let name = models?.first { $0.id == profile.model }?.title ?? profile.model
        return ([name] + (profile.effort.isEmpty ? [] : [EffortWords.name(profile.effort)])).joined(separator: " · ")
    }

    /// What VoiceOver says after the title: the plan, then what a press
    /// starts.
    var words: String { [plan?.words ?? "", starts, arguments].filter { !$0.isEmpty }.joined(separator: ", ") }
}

/// The efforts as the window's card names them.
enum EffortWords {
    static func name(_ level: String) -> String {
        level == "xhigh" ? "XHigh" : level.prefix(1).uppercased() + level.dropFirst()
    }
}

enum AgentStarts {
    /// The word a profile is started with: `chat:antigravity@work` as a
    /// chat, else `agent:agy@work`.
    static func program(_ profile: AgentProfile, chat: Bool) -> String {
        guard chat else { return "agent:" + profile.id }
        let slug = profile.slug
        return "chat:" + AgentName.chatName(profile.agent) + (slug.isEmpty ? "" : "@" + slug)
    }

    /// A press on a profile's row: as set up, a chat where the control says
    /// so and that agent can be one there.
    static func press(_ profile: AgentProfile, chat: Bool, canChat: Bool) -> [String] {
        [program(profile, chat: chat && canChat)]
    }

    /// An agent of a computer of before profiles, started as it always was.
    static func earlier(_ agent: String, chat: Bool, canChat: Bool) -> [String] {
        [chat && canChat ? "chat:" + AgentName.chatName(agent) : agent]
    }

    /// The model and effort the options begin at: the profile's own; an
    /// effort without a model is forgotten where the agent has models.
    static func own(_ profile: AgentProfile, models: Bool) -> ModelSelection {
        ModelSelection(id: profile.model, effort: profile.model.isEmpty && models ? "" : profile.effort)
    }

    /// The words of `open` for a start from the options: the model and
    /// effort only where the person changed one of them there (both then,
    /// or the model alone where the effort is Default). Back to the agent's
    /// own choice is `--model ""`: the computer starts it with neither, and
    /// the profile forgets both once the Terminal is there. Arguments are
    /// the profile's: a start says none of its own (0.27).
    static func options(_ profile: AgentProfile, chat: Bool, chosen: ModelSelection, models: Bool) -> [String] {
        [program(profile, chat: chat)] + choice(profile, chosen: chosen, models: models)
    }

    /// What a start says of the model and effort: nothing where they are
    /// the profile's own.
    static func choice(_ profile: AgentProfile, chosen: ModelSelection, models: Bool) -> [String] {
        guard chosen != own(profile, models: models) else { return [] }
        if !chosen.id.isEmpty { return ["--model", chosen.id] + (chosen.effort.isEmpty ? [] : ["--effort", chosen.effort]) }
        // An agent that has efforts but no models.
        if !models, !chosen.effort.isEmpty { return ["--model", "", "--effort", chosen.effort] }
        return profile.model.isEmpty ? [] : ["--model", ""]
    }
}

extension Computer {
    /// The profiles "+" offers: of the agents installed there, in the
    /// computer's order; nil for a computer of before them.
    var agentProfiles: [AgentProfile]? { profile.mode == .moonship ? projects.profiles : nil }

    /// Whether "+" may start an agent there as a chat at all.
    var chatsFromPlus: Bool {
        if let profiles = agentProfiles { return profiles.contains { canChat($0.agent) } }
        return installedAgents.contains(where: canChat)
    }

    /// Asks the computer's profiles anew: a file changed by hand is seen.
    func readProfiles() async {
        guard agentProfiles != nil, let text = await text(of: .profiles([])), let list = AgentProfile.list(reading: text)
        else { return }
        projects.profiles = list
    }

    /// Asks what the plan of each profile has left, each on a channel of
    /// its own, `fresh` or a reading of the last five minutes; ends when the
    /// last is answered. Pi and OpenCode are told at once that they tell
    /// none. Asked only while the computer is connected.
    func readPlans(fresh: Bool = false) async {
        guard canInteract else { return }
        let asked = (agentProfiles ?? []).map(\.id)
        await withDiscardingTaskGroup { group in
            for id in asked {
                group.addTask { await self.readPlan(id, fresh: fresh) }
            }
        }
    }

    /// The plan of one profile. While it is asked, `askingPlans` holds it; a
    /// reading that cannot be had leaves the last one standing.
    func readPlan(_ id: String, fresh: Bool = false) async {
        guard fresh || !askingPlans.contains(id) else { return }
        askingPlans.insert(id)
        defer { askingPlans.remove(id) }
        guard let text = await text(of: .usage(id, fresh: fresh)), let reading = PlanReading(json: text) else { return }
        plans[id] = PlanReading.kept(plans[id], then: reading)
    }

    /// What a profile's row shows of its plan now.
    func planLeft(_ profile: AgentProfile) -> PlanLeft {
        PlanLeft.of(plans[profile.id], agent: profile.agent, asking: askingPlans.contains(profile.id))
    }

    /// The computer's clock now, in seconds since 1970; this phone's where
    /// the computer has not told its own.
    var clockNow: UInt64 { clock() ?? UInt64(Date.now.timeIntervalSince1970) }

    /// The models of an agent, asked once a connection.
    func readModels(_ agent: String) async {
        guard modelLists[agent] == nil, let text = await text(of: .models(agent)) else { return }
        // One signed out lists none: asked again the next time.
        let list = ModelChoice.parse(text)
        if !list.isEmpty { modelLists[agent] = list }
        if list.isEmpty { listedNone.insert(agent) } else { listedNone.remove(agent) }
    }

    /// An agent's models: none where it listed none, nil until it was asked.
    func models(of agent: String) -> [ModelChoice]? {
        modelLists[agent] ?? (listedNone.contains(agent) ? [] : nil)
    }

    /// The words of a request answered with text; none where it failed.
    /// The version of its Moonship, as it tells it; nil where it did not,
    /// and never asked of a computer older than 0.29, which does not know
    /// the request.
    func coreVersion() async -> String? {
        guard doesWork, let text = await text(of: .coreVersion) else { return nil }
        let version = text.trimmingCharacters(in: .whitespacesAndNewlines)
        return version.count <= 20 && version.allSatisfy({ $0.isASCII && ($0.isNumber || $0 == ".") }) ? version : nil
    }

    private func text(of command: Request) async -> String? {
        guard let reply = try? await request(command), case .text(let text) = reply else { return nil }
        return text
    }

    /// What a profile starts with, as the models list calls them: nothing
    /// where it names no model, or until the list is here.
    func startsWith(_ profile: AgentProfile) -> String {
        NewTabRow.model(profile, models: modelLists[profile.agent])
    }

    /// The title of the profile a Terminal was started through, where the
    /// Sidebar names one: as the list has it, else the id's name part.
    func profileTitle(of id: TerminalID) -> String? {
        layout.profiles[id].flatMap { named in
            let title = projects.profiles?.first { $0.id == named }?.title ?? AgentProfile(id: named, agent: "").slug
            return title.isEmpty ? nil : title
        }
    }
}

/// What a form opens with where nothing was chosen in it (0.27): what the
/// project was last started with, where that profile is still there; else
/// what the computer last started at all; nil, as before, where the
/// computer does not say.
struct LastStarted: Equatable {
    /// A profile's id; "" for a Terminal only.
    var profile: String?
    /// The place of the project's last new workspace.
    var place: StartPlace?

    init(profile: String? = nil, place: StartPlace? = nil) {
        self.profile = profile
        self.place = place
    }

    /// `root` is the project's folder.
    init(_ catalog: ProjectCatalog?, root: String?, profiles: [AgentProfile]?) {
        guard let catalog, let profiles else { return }
        let there = { (id: String) in id.isEmpty || profiles.contains { $0.id == id } }
        let own = root.flatMap { root in
            catalog.workspaces.first { $0.folder.utf8.elementsEqual(root.utf8) && $0.lastStart != nil }?.lastStart
        }
        if let id = own?.profile, there(id) {
            profile = id
        } else if let id = catalog.lastStart?.profile, there(id) {
            profile = id
        }
        place = own?.place.map { $0 == .folder ? StartPlace.folder : .main }
    }
}

extension Computer {
    /// What a start in `folder`'s project opens with, by what the computer
    /// noted of its starts.
    func lastStarted(in folder: String?) -> LastStarted {
        let catalog = projects.catalog
        let root = folder.map { folder in
            catalog?.workspaces.first { $0.folder.utf8.elementsEqual(folder.utf8) }?.root ?? folder
        }
        return LastStarted(catalog, root: root, profiles: agentProfiles)
    }
}
