import MoonshipBridge
import SwiftUI

/// Updates: Moonship and the agents of every computer, what of them is behind,
/// and how each update goes. One press brings one thing up to date, or all.
struct UpdatesPage: View {
    /// The computer it was opened for, whose card is in sight first.
    var sought: UUID?
    @Environment(Fleet.self) private var fleet
    @Environment(\.scenePhase) private var phase

    private struct Reading: Equatable {
        let seen: Bool
        let hosts: [UUID]
    }

    private var hosts: [Computer] { fleet.moonships }
    private var lone: Computer? { hosts.count == 1 ? hosts.first : nil }
    /// The updates that are done and told of for a while.
    private var done: [String] {
        hosts.flatMap { host in
            fleet.morePlace.updates.things(on: host, among: hosts)
                .filter { $0.entry?.state == .done && $0.entry?.stands == false }
                .map { Updates.key($0.id, on: host) }
        }
    }

    var body: some View {
        let updates = fleet.morePlace.updates
        ScrollViewReader { proxy in
            Form {
                ForEach(hosts) { host in
                    UpdateCard(host: host, hosts: hosts, name: lone == nil ? fleet.computerName(host) : nil)
                }
            }
            .task(id: fleet.morePlace.sought) { await bring(proxy) }
        }
        .accessibilityIdentifier("updates-page")
        .overlay {
            if hosts.isEmpty {
                CardsGround()
                ContentUnavailableView(
                    "Nothing to update", systemImage: MoreRow.updates.symbol,
                    description: Text("These come from computers that run Moonship.").foregroundStyle(Ink.secondary))
            } else if let lone, !lone.online, !lone.updating {
                CardsGround()
                // The way to reach it is at the foot.
                if !lone.returns {
                    ContentUnavailableView("\(fleet.computerName(lone)) is not connected", systemImage: "wifi.slash")
                }
            }
        }
        .pageFoot(cards: true) { UpdatesFoot(hosts: hosts, lone: lone) }
        .navigationTitle("Updates").navigationBarTitleDisplayMode(.inline)
        .barSubtitle(PlaceFoot.subtitle(lone))
        .refreshable { await updates.read(hosts, fresh: true) }
        .task(id: Reading(seen: phase == .active, hosts: hosts.filter(Updates.ready).map(\.id))) {
            if phase == .active { await updates.read(hosts) }
        }
        // What is done is told for a minute, or until the page is left.
        .task(id: done) {
            guard !done.isEmpty else { return }
            try? await Task.sleep(for: .seconds(60))
            if !Task.isCancelled { withAnimation(.snappy) { updates.tidy(hosts) } }
        }
        .onDisappear { updates.tidy(hosts) }
    }

    /// Brings the card of the computer it was opened for into sight.
    private func bring(_ proxy: ScrollViewProxy) async {
        let place = fleet.morePlace
        guard let host = hosts.first(where: { $0.id == place.sought ?? sought }) else { return }
        // Its rows are there once it told of them.
        for _ in 0..<20 where place.updates.things(on: host, among: hosts).isEmpty {
            try? await Task.sleep(for: .milliseconds(250))
        }
        guard !Task.isCancelled else { return }
        // It goes to the card's first row: some room is left for its title.
        withAnimation(.snappy) { proxy.scrollTo(host.id, anchor: UnitPoint(x: 0, y: 0.12)) }
        place.sought = nil
    }
}

/// The page's main action, with what it covers, or how many updates are still
/// under way; and where the one computer is not reached, the way to reach it.
private struct UpdatesFoot: View {
    let hosts: [Computer]
    let lone: Computer?
    @Environment(Fleet.self) private var fleet
    @State private var starting = false

    var body: some View {
        @Bindable var place = fleet.morePlace
        if let lone, !lone.online, !lone.updating {
            PlaceFoot(lone: lone, said: $place.said)
        } else {
            let offered = place.updates.offered(hosts)
            let goes = place.updates.underWay(hosts)
            VStack(spacing: 0) {
                SaidLine(said: $place.said)
                if !offered.isEmpty {
                    Text(verbatim: covers(offered, goes)).font(.footnote).foregroundStyle(Ink.secondary)
                        .multilineTextAlignment(.center).padding(.horizontal, Measure.margin).padding(.top, Measure.gap)
                        .accessibilityIdentifier("update-all-covers")
                    MainAction("Update All", busy: starting) { all(offered) }.accessibilityIdentifier("update-all")
                } else if goes > 0 {
                    MainAction(Text(verbatim: UpdateWords.underWay(goes)), busy: true) {}
                        .accessibilityIdentifier("updates-under-way")
                }
            }
            .animation(.snappy, value: place.said)
        }
    }

    private func covers(_ offered: [Updates.Share], _ goes: Int) -> String {
        let moonships = offered.count { $0.thing.isMoonship }
        let covers = UpdateWords.covers(moonships: moonships, agents: offered.count - moonships, alone: lone != nil)
        return goes > 0 ? covers + " · " + UpdateWords.underWay(goes) : covers
    }

    private func all(_ offered: [Updates.Share]) {
        let (place, hosts) = (fleet.morePlace, hosts)
        starting = true
        Task {
            let why = await place.updates.start(offered, among: hosts)
            starting = false
            if !why.isEmpty { place.say(why.joined(separator: " ")) }
        }
    }
}

/// A computer's card: its Moonship and its agents, first what is behind; then
/// what Moonship gives to those agents, and whether all of it comes by itself.
private struct UpdateCard: View {
    let host: Computer
    let hosts: [Computer]
    /// The computer's, where several are on the page.
    var name: String?
    @Environment(Fleet.self) private var fleet

    var body: some View {
        let updates = fleet.morePlace.updates
        let things = updates.things(on: host, among: hosts)
        if !host.online && !host.updating {
            if name != nil, let line = hosts.awayLine(of: host) { plane(line) }
        } else if !things.isEmpty {
            Section {
                ForEach(things) { thing in
                    UpdateRow(share: .init(host: host, thing: thing), kept: kept(thing), hosts: hosts)
                }
                if updates.told[host.id]?.begins != false, host.online, !updates.silent.contains(host.id) {
                    ProgressView().frame(maxWidth: .infinity)
                }
                if let setup = host.projects.agentSetup, !setup.rows.isEmpty { SetupRow(host: host, setup: setup) }
                if let itself = updates.byItself(host) { ByItselfRow(host: host, itself: itself) }
            } header: {
                title
            } footer: {
                if waits(things) {
                    Text("Its agents can be updated from here once its Moonship is.").foregroundStyle(Ink.secondary)
                }
            }
        } else if unread != nil || updates.silent.contains(host.id) {
            plane(
                NetLine(
                    .failed,
                    text: unread.map { Text(verbatim: ChatWords.sentences($0)) }
                        ?? Text("\(fleet.computerName(host)) did not answer"),
                    actionTitle: Text("Try Again"), actionID: "updates-again"
                ) {
                    if unread != nil { host.projects.retry(on: host) }
                    Task { await updates.read(host, fresh: true) }
                })
        } else {
            Section {
                ProgressView().frame(maxWidth: .infinity)
            } header: {
                title
            }
        }
    }

    @ViewBuilder private var title: some View {
        if let name { SectionTitle(Text(verbatim: name)) }
    }

    /// Why it could not say what it has.
    private var unread: String? {
        host.projects.catalog == nil && !host.projects.older ? host.projects.failure : nil
    }

    /// Its Moonship tells what is behind and is too old to update it.
    private func waits(_ things: [UpdateThing]) -> Bool {
        fleet.morePlace.updates.told[host.id]?.can.agents == false
            && things.contains { !$0.isMoonship && $0.reading.updatable }
    }

    private func kept(_ thing: UpdateThing) -> Updates.Kept? {
        guard let entry = thing.entry else { return nil }
        return thing.id == VersionReading.moonship
            ? fleet.morePlace.updates.kept(moonshipOf: host, among: hosts) : .init(entry: entry, keeper: host)
    }

    /// A line on a ground of its own, as wide as the cards.
    private func plane(_ line: some View) -> some View {
        Section { line.listRowInsets(EdgeInsets()).listRowBackground(Color.clear) }
    }
}

/// Moonship, or an agent's program: which version it is and the one that is
/// out, how its update stands, and what can be done about it.
private struct UpdateRow: View {
    let share: Updates.Share
    let kept: Updates.Kept?
    let hosts: [Computer]
    @Environment(Fleet.self) private var fleet
    @Environment(\.dynamicTypeSize) private var type
    @ScaledMetric(relativeTo: .body) private var mark: CGFloat = 20

    private var thing: UpdateThing { share.thing }
    private var updates: Updates { fleet.morePlace.updates }
    /// The computer that is told what the person presses.
    private var asked: Computer { kept?.keeper ?? share.host }

    var body: some View {
        let large = type.isAccessibilitySize
        let deeds = UpdateDeed.offered(thing, takes: updates.takes(thing, on: share.host))
        let layout =
            large
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 10)) : AnyLayout(HStackLayout(spacing: 12))
        layout {
            if !large { sign }
            VStack(alignment: .leading, spacing: 10) {
                words
                // One press stands at the row's end, several under its words.
                if deeds != [.update], !deeds.isEmpty { buttons(deeds) }
            }
            if !large { Spacer(minLength: 0) }
            if deeds == [.update] { button(.update) } else if !large { stand }
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("update-" + share.host.profile.name + "-" + thing.id)
    }

    private var sign: some View {
        Group {
            if thing.isMoonship {
                MoonMark().frame(width: min(mark, 26) * 1.3)
            } else {
                ListMark(program: thing.profiles.first?.agent, size: min(mark, 26))
            }
        }
        .frame(width: 26)
    }

    private var words: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(verbatim: thing.title).lineLimit(2)
            ForEach(Array(UpdateWords.lines(thing).enumerated()), id: \.offset) { _, line in
                Text(verbatim: line.words).font(.subheadline).foregroundStyle(line.ink)
                    .accessibilityLabel(Text(verbatim: line.said ?? line.words))
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
        .accessibilityElement(children: .combine)
    }

    /// The same in a sign; its words say it to VoiceOver.
    @ViewBuilder private var stand: some View {
        Group {
            switch thing.entry?.state {
            case .waits?, .queued?: Image(systemName: "clock").foregroundStyle(Ink.secondary)
            case .runs?: StatusGlyph(state: .working)
            case .asks?, .quiet?: StatusGlyph(state: .question)
            case .done? where thing.entry?.stands == false: StatusGlyph(state: .done)
            case .failed?, .cut?: StatusGlyph(state: .failed)
            case .done?, nil: EmptyView()
            }
        }
        .accessibilityHidden(true)
    }

    private func buttons(_ deeds: [UpdateDeed]) -> some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: Measure.gap) { ForEach(deeds, id: \.self) { button($0) } }
            VStack(alignment: .leading, spacing: Measure.gap) { ForEach(deeds, id: \.self) { button($0) } }
        }
    }

    private func button(_ deed: UpdateDeed) -> some View {
        Button {
            act(deed)
        } label: {
            Text(deed.title).fixedSize()
        }
        .rowDeed()
        .disabled(!asked.online || updates.pressed.contains(Updates.key(thing.id, on: share.host)))
        .accessibilityIdentifier("update-" + deed.rawValue)
    }

    private func act(_ deed: UpdateDeed) {
        let (place, updates, hosts) = (fleet.morePlace, updates, hosts)
        switch deed {
        case .copy:
            UIPasteboard.general.string = thing.reading.command
            place.say(String(localized: "Copied"))
        case .update:
            Task {
                let why = await updates.start([share], among: hosts)
                if !why.isEmpty { place.say(why.joined(separator: " ")) }
            }
        case .now, .out, .again:
            guard let kept else { return }
            Task { if let why = await updates.tell(deed.rawValue, share, kept) { place.say(why) } }
        case .answer, .terminal:
            guard let kept else { return }
            Task {
                let shown = await updates.show(kept, of: share.host)
                if let terminal = shown.terminal {
                    fleet.panel = nil
                    shown.host.selectOpened(terminal)
                } else if let why = shown.why {
                    place.say(why)
                }
            }
        }
    }
}

/// What a row offers for how its thing stands, as the computers' own page
/// does.
enum UpdateDeed: String {
    case update, now, out, answer, terminal, again, copy

    var title: LocalizedStringKey {
        switch self {
        case .update: "Update"
        case .now: "Update Now"
        case .out: "Don’t Update"
        case .answer: "Answer…"
        case .terminal: "Open Terminal"
        case .again: "Try Again"
        case .copy: "Copy Command"
        }
    }

    /// `takes`: it can be brought up to date from here now.
    static func offered(_ thing: UpdateThing, takes: Bool) -> [UpdateDeed] {
        let reading = thing.reading
        guard let entry = thing.entry else {
            if takes { return [.update] }
            return reading.state == .behind && !reading.runs && !reading.command.isEmpty ? [.copy] : []
        }
        let terminal: [UpdateDeed] = entry.terminal == nil ? [] : [.terminal]
        return switch entry.state {
        case .waits: [.now, .out]
        case .queued: [.out]
        case .runs, .done: []
        case .asks: [.answer]
        case .quiet: [.terminal]
        // Trying again does not make the folder one's own.
        case .failed(let why) where why.hasSuffix("with sudo") && !reading.command.isEmpty: [.copy] + terminal
        case .failed: [.again] + terminal
        case .cut: [.again]
        }
    }
}

/// How an update stands, in the words the computers say it with.
enum UpdateWords {
    struct Line: Equatable {
        let words: String
        var ink = Ink.secondary
        /// Where VoiceOver would not say it as it is written.
        var said: String?
    }

    /// What stands under a thing's name.
    static func lines(_ thing: UpdateThing, words: ChatWords = .shared, bundle: Bundle = .main) -> [Line] {
        var lines = [Line]()
        // One row for several profiles says whose program it is, and that of a
        // computer which is not on this phone whose Moonship.
        if thing.profiles.count > 1 { lines.append(Line(words: thing.profiles.map(\.title).joined(separator: ", "))) }
        if let computer = thing.elsewhere { lines.append(Line(words: computer)) }
        let versions = versions(thing, bundle: bundle)
        guard let entry = thing.entry else {
            if let versions { lines.append(versions) }
            if let why = why(thing.reading, words: words, bundle: bundle) { lines.append(Line(words: why)) }
            return lines
        }
        let stand = says(entry, words: words, bundle: bundle)
        switch entry.state {
        // The version it goes to is in the words.
        case .runs: lines.append(Line(words: stand))
        // How it stands as any other thing, and then how it came to that.
        case .done where entry.byItself:
            let newest = thing.reading.state == .current
            let there = newest || entry.to.isEmpty ? thing.reading.installed : entry.to
            if let there = Self.there(there, newest: newest, bundle: bundle) { lines.append(there) }
            lines.append(Line(words: stand))
            if entry.windowWaits { lines.append(windowWaits(bundle)) }
        case .done:
            lines.append(Line(words: [entry.to, stand].filter { !$0.isEmpty }.joined(separator: " · ")))
            if let kept = kept(entry.kept, bundle: bundle) { lines.append(Line(words: kept)) }
            if entry.windowWaits { lines.append(windowWaits(bundle)) }
        default:
            if let versions { lines.append(versions) }
            let ink =
                switch entry.state {
                case .asks, .quiet: Ink.waitingText
                case .failed, .cut: Ink.failedText
                default: Ink.secondary
                }
            lines.append(Line(words: stand, ink: ink))
        }
        return lines
    }

    private static func windowWaits(_ bundle: Bundle) -> Line {
        Line(words: String(localized: "Its window takes it on once nothing unsaved is open there.", bundle: bundle))
    }

    /// The version there is, and whether that is the newest.
    private static func there(_ version: String, newest: Bool, bundle: Bundle) -> Line? {
        guard !version.isEmpty else { return nil }
        return Line(words: newest ? version + " · " + String(localized: "Up to date", bundle: bundle) : version)
    }

    /// `0.46.0 → 0.47.0`, or the one there is, and whether that is the newest.
    static func versions(_ thing: UpdateThing, bundle: Bundle = .main) -> Line? {
        let reading = thing.reading
        let entry = thing.entry
        let from = entry.map(\.from).flatMap { $0.isEmpty ? nil : $0 } ?? reading.installed
        let to = entry.map(\.to).flatMap { $0.isEmpty ? nil : $0 } ?? reading.newest
        guard entry != nil || reading.state == .behind else {
            return there(from, newest: reading.state == .current, bundle: bundle)
        }
        switch (from.isEmpty, to.isEmpty || from == to) {
        case (true, true): return nil
        case (false, true): return Line(words: from)
        case (true, false):
            return Line(words: "→ " + to, said: String(localized: "The newest is \(to)", bundle: bundle))
        case (false, false):
            return Line(
                words: from + " → " + to, said: String(localized: "\(from), the newest is \(to)", bundle: bundle))
        }
    }

    /// Why nothing can be done about it from here, or why its newest version is
    /// not known, where a sentence says that; nothing where a press does, but of
    /// one that is installed there already and waits to be taken on.
    static func why(_ reading: VersionReading, words: ChatWords = .shared, bundle: Bundle = .main) -> String? {
        let waits = reading.updatable && !reading.said.isEmpty
        guard reading.state != .current, !reading.runs || waits else { return nil }
        if !reading.said.isEmpty { return words.sentences(reading.said) }
        guard reading.state == .behind, reading.command.isEmpty else { return nil }
        return switch reading.method {
        case "app": String(localized: "Its app updates it.", bundle: bundle)
        case "nix": String(localized: "Nix updates it.", bundle: bundle)
        default: String(localized: "Update it the way it was installed.", bundle: bundle)
        }
    }

    static func says(_ entry: UpdateEntry, words: ChatWords = .shared, bundle: Bundle = .main) -> String {
        let new = entry.kind == .install
        switch entry.state {
        case .waits(1): return String(localized: "Waits for 1 agent at work", bundle: bundle)
        case .waits(let n): return String(localized: "Waits for \(n) agents at work", bundle: bundle)
        case .queued: return String(localized: "Waits for its turn", bundle: bundle)
        case .runs where new: return String(localized: "Installing…", bundle: bundle)
        case .runs where entry.to.isEmpty: return String(localized: "Updating…", bundle: bundle)
        case .runs: return String(localized: "Updating to \(entry.to)…", bundle: bundle)
        case .asks(""): return String(localized: "It asks something", bundle: bundle)
        case .asks(let line): return String(localized: "It asks “\(line)”", bundle: bundle)
        case .quiet(let minutes): return silent(minutes, bundle: bundle)
        case .done where entry.byItself:
            guard let at = entry.at else { return String(localized: "Updated by itself", bundle: bundle) }
            return String(localized: "Updated by itself · \(when(at))", bundle: bundle)
        case .done where new: return String(localized: "It is installed", bundle: bundle)
        case .done where entry.from == entry.to && !entry.to.isEmpty:
            return String(localized: "It was up to date", bundle: bundle)
        case .done: return String(localized: "Updated", bundle: bundle)
        case .failed(""):
            if entry.kind == .moonship { return String(localized: "It did not go through", bundle: bundle) }
            return new
                ? String(localized: "Not installed", bundle: bundle) : String(localized: "Not updated", bundle: bundle)
        // The version is the only thing in it that is not the row's own.
        case .failed(let why) where !entry.from.isEmpty && why.hasSuffix(" is still " + entry.from):
            return String(localized: "It is still \(entry.from)", bundle: bundle)
        case .failed(let why): return words.sentences(stopped(why))
        // The two things that cut one off, as the computer names them.
        case .cut("the computer restarted"):
            return String(localized: "Not finished: the computer restarted", bundle: bundle)
        case .cut("Moonship ended"): return String(localized: "Not finished: Moonship ended", bundle: bundle)
        case .cut: return String(localized: "Not finished", bundle: bundle)
        }
    }

    /// The time of today, and the day before that.
    static func when(_ date: Date) -> String {
        Calendar.current.isDateInToday(date)
            ? Clock.time(date) : date.formatted(.dateTime.day().month(.abbreviated))
    }

    private static func silent(_ minutes: Int, bundle: Bundle) -> String {
        switch minutes {
        case ...1: String(localized: "Nothing from it for a minute", bundle: bundle)
        case ..<60: String(localized: "Nothing from it for \(minutes) minutes", bundle: bundle)
        case ..<120: String(localized: "Nothing from it for an hour", bundle: bundle)
        default: String(localized: "Nothing from it for \(minutes / 60) hours", bundle: bundle)
        }
    }

    /// The agents that go on in the version before until they start again.
    static func kept(_ agents: Int, bundle: Bundle = .main) -> String? {
        switch agents {
        case ...0: nil
        case 1: String(localized: "1 running agent has it from its next start", bundle: bundle)
        default: String(localized: "\(agents) running agents have it from their next start", bundle: bundle)
        }
    }

    /// A computer says a reason without its stop.
    private static func stopped(_ why: String) -> String {
        why.last.map { ".…!?".contains($0) } == true ? why : why + "."
    }

    /// What Update All covers; `alone`: there is but one computer.
    static func covers(moonships: Int, agents: Int, alone: Bool, bundle: Bundle = .main) -> String {
        var parts = [String]()
        if moonships > 0 {
            parts.append(
                alone
                    ? "Moonship"
                    : moonships == 1
                        ? String(localized: "Moonship on 1 computer", bundle: bundle)
                        : String(localized: "Moonship on \(moonships) computers", bundle: bundle))
        }
        if agents > 0 {
            parts.append(
                agents == 1
                    ? String(localized: "1 agent", bundle: bundle)
                    : String(localized: "\(agents) agents", bundle: bundle))
        }
        return parts.joined(separator: ", ")
    }

    static func underWay(_ updates: Int, bundle: Bundle = .main) -> String {
        updates == 1
            ? String(localized: "1 update under way", bundle: bundle)
            : String(localized: "\(updates) updates under way", bundle: bundle)
    }
}

/// The way to Updates under a sentence that says a computer is to be updated.
struct UpdateWay: View {
    let host: Computer?
    @Environment(Fleet.self) private var fleet

    var body: some View {
        Button("Update…") { fleet.openUpdates(of: host) }.quietWay().accessibilityIdentifier("open-updates")
    }
}

/// Such a sentence as a row of a list, with the way beside it.
struct UpdateLine: View {
    let words: Text
    let host: Computer?
    /// Closes the sheet it stands in.
    var leaves: (() -> Void)?
    @Environment(Fleet.self) private var fleet
    @Environment(\.dynamicTypeSize) private var type

    var body: some View {
        let layout =
            type.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 8))
            : AnyLayout(HStackLayout(alignment: .firstTextBaseline, spacing: 12))
        layout {
            words.foregroundStyle(Ink.secondary).fixedSize(horizontal: false, vertical: true)
            if !type.isAccessibilitySize { Spacer(minLength: 0) }
            Button("Update…") {
                leaves?()
                fleet.openUpdates(of: host)
            }
            .buttonStyle(.borderless).fontWeight(.semibold).foregroundStyle(Brand.blue).fixedSize()
            .accessibilityIdentifier("open-updates")
        }
        .accessibilityElement(children: .contain)
    }
}

/// Follows the updates on the computers of a window, whatever is open in it,
/// and once an hour looks what is behind.
struct FollowsUpdates: View {
    let fleet: Fleet
    @Environment(\.scenePhase) private var phase

    private struct Reading: Equatable {
        let front: Bool
        let hosts: [UUID]
    }

    var body: some View {
        let hosts = fleet.moonships
        let updates = fleet.morePlace.updates
        Color.clear
            .onChange(of: hosts.map(updates.news), initial: true) { updates.follow(fleet.moonships) }
            .task(id: Reading(front: phase == .active, hosts: hosts.filter(Updates.ready).map(\.id))) {
                guard phase == .active else { return }
                // What the person came for is asked first.
                try? await Task.sleep(for: .seconds(4))
                while !Task.isCancelled {
                    await updates.readDue(fleet.moonships)
                    try? await Task.sleep(for: .seconds(300))
                }
            }
    }
}
