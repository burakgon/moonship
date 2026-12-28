import MoonshipBridge
import SwiftUI

/// What a person can take back in a chat (0.29), as the window offers it:
/// Edit from Here on a message, Undo after it, Fork from Here on an answer,
/// Continue with Another Agent.
extension ChatFeed {
    /// It began as a copy of another chat; what came with it from there.
    private func copied(_ item: ChatItem) -> Bool {
        guard let from = hello?.from, ["side", "continue"].contains(from.way) else { return false }
        return items.contains { $0.kind == "note" && $0.id.hasPrefix("from-") && $0.at > item.at }
    }

    /// A side question of another chat.
    var isSide: Bool { hello?.from?.way == "side" }

    /// Another conversation with the agent began under this note, here or in
    /// the Terminal: it does not have what stands above in mind.
    private static func begins(_ item: ChatItem) -> Bool {
        item.kind == "note"
            && (item.text == "A new conversation began in the Terminal."
                || item.text.hasPrefix("A new conversation begins here: "))
    }

    /// A message the conversation can go back to now: nothing runs, nothing is asked.
    func editable(_ item: ChatItem) -> Bool {
        !busy && (state?.asks ?? []).isEmpty && isPlaceToGoBack(item)
    }

    /// One that it can go back to once its agent rests: it began a turn in the conversation the
    /// agent is in. None before its computer has told all that is new: more may have been said since.
    func isPlaceToGoBack(_ item: ChatItem) -> Bool {
        guard ready, item.kind == "user", item.turn == nil, ["sent", "unsure"].contains(item.state ?? ""), !copied(item),
            !items.contains(where: { $0.at > item.at && Self.begins($0) })
        else { return false }
        // In the agent's own Terminal one that was typed there is as good.
        if goesBackThere { return going == nil }
        // Only a message that went from a client has a key: one the agent's
        // own transcript brought is no place the program goes back to.
        return state?.can.contains("rewind") == true && item["key"]?.string?.isEmpty == false
    }

    /// The last message that can be gone back to, whose button stands in sight.
    var lastEditable: String? { items.last { $0.kind == "user" }.flatMap { editable($0) ? $0.id : nil } }

    /// The turn a message began.
    func turn(after item: ChatItem) -> ChatItem? {
        items.first { $0.kind == "turn" && $0.at > item.at }
    }

    /// An answer a fork can go on from: its turn ended.
    func forkable(_ item: ChatItem) -> Bool {
        guard item.kind == "text", let turn = item.turn, state?.can.contains("fork") == true, !isSide, !copied(item)
        else { return false }
        return items.contains { $0.id == turn && $0["end"] != nil }
    }

    /// The last whole turn, which a fork or a continuation goes on from.
    var lastWholeTurn: String? { items.last { $0.kind == "turn" && $0["end"] != nil }?.id }

    /// Why the files cannot be taken back with the message, or nil where they can.
    func filesStay(_ item: ChatItem, others: [ChatFeed]) -> String? {
        func bare(_ folder: String?) -> String {
            (folder ?? "").trimmingCharacters(in: CharacterSet(charactersIn: "/"))
        }
        func works(in folder: String?) -> Bool {
            let folder = bare(folder)
            return !folder.isEmpty
                && others.contains { other in
                    guard other !== self, other.busy else { return false }
                    let there = bare(other.hello?.folder)
                    return there == folder || there.hasPrefix(folder + "/") || folder.hasPrefix(there + "/")
                }
        }
        let all = filesBack(to: item)
        let goes = all.filter { $0.stays == nil }
        if all.count > 1, let one = goes.first(where: { works(in: $0.folder.nilIfEmpty ?? hello?.folder) }) {
            let name = ReviewSource.visible(one.name)
            return String(localized: "Another chat works in \(name) now: the files can be taken back once it stops.")
        }
        if all.count < 2, works(in: hello?.folder) {
            return String(localized: "Another chat works in this folder now: the files can be taken back once it stops.")
        }
        return goes.isEmpty ? unkept(turn(after: item)) : nil
    }

    /// Why no checkpoint of before `turn` was kept: as the turn itself says,
    /// or the note under it, or the conversation's, or, where its program
    /// told that the folder is in no Git repository, that. Never a reason
    /// not known to be the one.
    private func unkept(_ turn: ChatItem?) -> String {
        let noted = turn.flatMap { turn in items.first { $0.id == "unrecorded-" + turn.id } }
        let said = [turn?["checkpoint"]?["why"], noted?["why"]].compactMap { ChatAsk.words($0?.string) }
        if let why = said.first {
            // With several repositories that of the first is told, which has
            // a name.
            guard let name = ChatAsk.words(turn?["checkpoint"]?["name"]?.string).map(ReviewSource.visible) else {
                return String(localized: "The files cannot be taken back: \(ChatWords.local(why))")
            }
            return String(localized: "The files cannot be taken back in \(name): \(ChatWords.local(why))")
        }
        if let off = ChatAsk.words(items.first { $0.id == "checkpoints-off" }?.text) { return ChatWords.sentences(off) }
        return hello?.git == false
            ? String(
                localized:
                    "The files cannot be taken back: no checkpoint of them was kept when it was sent. A checkpoint needs the folder to be in a Git repository."
            )
            : String(localized: "The files cannot be taken back: no checkpoint of them was kept when it was sent.")
    }

    /// Back to before `item`: its words and files return to the field, what
    /// stood there kept after them.
    func rewind(_ item: ChatItem, files: Bool) {
        guard acts() else { return }
        var line: [String: Any] = ["do": "rewind", "id": item.id]
        if files {
            line["files"] = true
            // In every repository or in none: the question named them.
            if filesBack(to: item).count > 1 { line["all"] = true }
        }
        // What was said of an earlier try is over.
        problemWithSend = nil
        Task {
            do {
                let answer = try await session.request(line, again: false)
                goOn(by: answer)
                let back = ChatShared(
                    answer["text"]?.string ?? item.text, ChatDraftExtras(files: answer["files"]?.array ?? []))
                // Once, where the field holds those very words.
                if ChatAsk.words(draft) == ChatAsk.words(back.text) { draft = "" }
                giveBack(back)
                rewound = back
            } catch ChatFailure.refused(let why) {
                problemWithSend = why
            } catch { goingBack = item }
        }
    }

    /// The line broke before the answer to a going back. Where it was done after all, its message is in the
    /// conversation no more as that is told anew, and its words are nowhere but here: they go into the field.
    func wentBack() {
        guard let item = goingBack else { return }
        goingBack = nil
        guard !items.contains(where: { $0.id == item.id }),
            items.contains(where: { $0.kind == "note" && $0.id.hasPrefix("back-") && $0.at > item.at })
        else { return }
        let back = ChatShared(item.text, ChatDraftExtras(files: item["files"]?.array ?? []))
        giveBack(back)
        rewound = back
    }

    /// What a going back put in the field leaves it, where it still stands
    /// as it was put; changed since, it is the person's own, and stays.
    private func takeOut(_ put: ChatShared) {
        if ChatAsk.words(draft) == ChatAsk.words(put.text) {
            draft = ""
        } else if ChatAsk.words(put.text) != nil {
            guard draft.hasPrefix(put.text + "\n\n") else { return }
            draft = String(draft.dropFirst(put.text.count + 2))
        }
        extras.files.removeAll(where: put.extras.files.contains)
        typed()
    }

    /// The last going back undone: the message is back where it was, and
    /// what it put in the field leaves it.
    func undoRewind(note: String? = nil) {
        guard acts() else { return }
        problemWithSend = nil
        Task {
            do {
                let answer = try await session.request(
                    note.map { ["do": "act", "id": $0, "action": "undo"] } ?? ["do": "undo"], again: false)
                goOn(by: answer)
                if let rewound { takeOut(rewound) }
                rewound = nil
            } catch ChatFailure.refused(let why) {
                problemWithSend = why
            } catch {}
        }
    }

    /// The last going back, while no message was sent after it.
    var undoable: ChatItem? {
        guard ready, let back = items.last(where: { $0.kind == "note" && $0.id.hasPrefix("back-") }) else { return nil }
        let later = items.contains { $0.kind == "user" && $0.at > back.at }
        return later || !ChatNote.actions(back).contains(where: { $0.id == "undo" }) ? nil : back
    }

    /// The words that start a chat going on from this one at `at`: the same
    /// profile where it is this agent's, else the agent's plain chat.
    func goOnWords(host: Computer, terminal: Terminal, at: String, way: String?, profile: AgentProfile? = nil)
        -> [String]?
    {
        guard let chat = hello?.chat, !chat.isEmpty else { return nil }
        let agent = hello?.agent ?? ""
        var words: [String]
        if let profile {
            words = [AgentStarts.program(profile, chat: true)]
        } else if let id = host.layout.profiles[terminal.id],
            let own = host.agentProfiles?.first(where: { $0.id == id }), AgentName.chatName(own.agent) == agent
        {
            words = [AgentStarts.program(own, chat: true)]
        } else {
            words = ["chat:" + agent]
        }
        words += ["--from", chat, "--at", at]
        if let way { words += ["--as", way] }
        return words
    }
}

/// The question before going back: what it changes, with the files or not.
struct ChatRewindQuestion: ViewModifier {
    let feed: ChatFeed
    let host: Computer
    private var asking: ChatItem? { feed.rewinding }

    func body(content: Content) -> some View {
        content.alert(
            Text("Edit from here?"),
            isPresented: Binding(get: { feed.rewinding != nil }, set: { if !$0 { feed.rewinding = nil } }),
            presenting: asking
        ) { item in
            Button("Keep the Files") { feed.rewind(item, files: false) }
            if feed.filesStay(item, others: host.openFeeds) == nil {
                Button("Take the Files Back Too", role: .destructive) { feed.rewind(item, files: true) }
            }
            Button("Cancel", role: .cancel) {}
        } message: { item in
            let words = item.text.split(whereSeparator: \.isWhitespace).joined(separator: " ")
            let message =
                words.isEmpty
                ? String(localized: "The message")
                : "“" + (words.count > 60 ? String(words.prefix(60)).trimmingCharacters(in: .whitespaces) + "…" : words)
                    + "”"
            let there = feed.goesBackThere
            let stay = feed.filesStay(item, others: host.openFeeds)
            let whole = stay == nil ? feed.saysWhereFilesGoBack(item).map { $0 + " " } ?? "" : ""
            let files =
                stay
                ?? whole
                + (there
                    ? String(
                        localized:
                            "Take the Files Back Too also undoes what the agent changed in the files since then. A file changed after that stays as it is and is named. Files Git ignores stay as they are."
                    )
                    : feed.saysWhatGoesBack(item)
                        ?? String(
                            localized:
                                "Take the Files Back Too also undoes what changed in the files since then, yours included. Files Git ignores stay as they are."
                        ))
            let goes =
                there
                ? String(
                    localized:
                        "\(message) returns to the field to be edited and sent again, and the conversation goes back to before it, in its Terminal too. Undo brings it all back."
                )
                : String(
                    localized:
                        "\(message) returns to the field to be edited and sent again, and the conversation goes back to before it. Undo brings it all back."
                )
            Text(verbatim: goes + "\n\n" + files)
        }
    }
}

extension Computer {
    /// The chats of this computer the phone has open.
    var openFeeds: [ChatFeed] { terminals.values.compactMap(\.openChat) }
}

/// Another agent to go on with the conversation: the phone's own picker of
/// profiles, those with a chat on the computer.
struct ChatContinueSheet: View {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    /// The account that has it cannot go on: it is not among them.
    var others = false
    @Environment(Fleet.self) private var fleet
    @Environment(\.dismiss) private var dismiss
    @Environment(\.theme) private var theme

    private var profiles: [AgentProfile] {
        others
            ? feed.others(on: host, in: terminal)
            : (host.agentProfiles ?? []).filter { !$0.hidden && host.canChat($0.agent) }
    }

    var body: some View {
        NavigationStack {
            List {
                Section {
                    ForEach(profiles) { profile in
                        Button {
                            start(profile)
                        } label: {
                            ProfileRow(host: host, profile: profile)
                        }
                        .buttonStyle(.plain)
                        .accessibilityIdentifier("continue-" + profile.id)
                    }
                    if profiles.isEmpty {
                        Text("No other agent here has a chat yet.").foregroundStyle(Ink.secondary)
                    }
                } footer: {
                    Text("A new chat begins with this conversation so far; this one stays as it is.")
                        .foregroundStyle(Ink.secondary)
                }
            }
            .sheetTitle("Continue with Another Agent")
        }
        .fittedSheet()
        .sheetGround(theme.raisedSheet)
    }

    private func start(_ profile: AgentProfile) {
        guard let at = feed.lastWholeTurn else {
            feed.problemWithSend = String(localized: "Available after the first answer.")
            dismiss()
            return
        }
        // Another goes on with it while that one's plan is used up, as its row says.
        let other = host.standIn(for: profile).flatMap { host.canChat($0.profile.agent) ? $0 : nil }
        guard
            let words = feed.goOnWords(
                host: host, terminal: terminal, at: at, way: "continue", profile: other?.profile ?? profile)
        else {
            feed.problemWithSend = ChatFeed.older
            dismiss()
            return
        }
        host.openAgent(words: words) { [fleet] terminal in
            if let other { fleet.say(other.words, in: terminal) }
        }
        dismiss()
    }
}

/// A profile as the pickers show it: its colour, the agent's mark and name,
/// and where its plan is used up, until when and what starts instead.
struct ProfileRow: View {
    let host: Computer
    let profile: AgentProfile

    var body: some View {
        HStack(spacing: 12) {
            ProfileTile(profile: profile, size: 28)
            VStack(alignment: .leading, spacing: 2) {
                Text(verbatim: profile.title).font(.body.weight(.medium))
                if let out = ProfileWords.usedUp(host, profile) {
                    Text(verbatim: out).font(.footnote).foregroundStyle(Ink.waitingText)
                }
            }
            Spacer(minLength: 0)
        }
        .frame(minHeight: 44).contentShape(.rect)
        .accessibilityElement(children: .combine)
    }
}

/// The eight colours a profile may have, as the window draws them.
enum ProfileInk {
    static func of(_ name: String) -> Color {
        switch name {
        case "blue": Color(red: 0.31, green: 0.49, blue: 1)
        case "orange": .orange
        case "purple": .purple
        case "teal": .teal
        case "red": .red
        case "green": .green
        case "pink": .pink
        case "yellow": .yellow
        default: .secondary
        }
    }
}

/// A start that goes to another profile, as the plan of the one that was
/// chosen is used up.
struct StandIn {
    let profile: AgentProfile
    /// Said once, where the work begins: "Work’s plan is used up until
    /// 22:00: started with Personal."
    let words: String
}

extension Computer {
    /// The profile that starts in the place of `profile`, its fallback; nil
    /// where that one starts itself.
    func standIn(for profile: AgentProfile) -> StandIn? {
        let now = clockNow
        guard let until = plans[profile.id]?.usedUp(now: now), let id = fallback(for: profile.id),
            let other = agentProfiles?.first(where: { $0.id == id })
        else { return nil }
        let (from, to) = (ProfileWords.name(profile, beside: other), ProfileWords.name(other, beside: profile))
        let words =
            until.map {
                String(localized: "\(from)’s plan is used up until \(ProfileWords.when($0, now: now)): started with \(to).")
            } ?? String(localized: "\(from)’s plan is used up: started with \(to).")
        return StandIn(profile: other, words: words)
    }
}

@MainActor enum ProfileWords {
    /// Of one agent each is called by its own name; of two, in whole.
    static func name(_ profile: AgentProfile, beside other: AgentProfile) -> String {
        profile.agent == other.agent ? profile.name.nilIfEmpty ?? profile.title : profile.title
    }

    /// "Used up until 14:30 → Personal", where its plan is used up now: as
    /// the window's picker says it.
    static func usedUp(_ host: Computer, _ profile: AgentProfile) -> String? {
        let now = host.clockNow
        guard let until = host.plans[profile.id]?.usedUp(now: now) else { return nil }
        var words =
            until.map { String(localized: "Used up until \(when($0, now: now))") } ?? String(localized: "Used up")
        if let to = host.fallback(for: profile.id), let other = host.agentProfiles?.first(where: { $0.id == to }) {
            words += " → " + name(other, beside: profile)
        }
        return words
    }

    /// A time by the computer's clock in this phone's: 14:30 today, else
    /// with its day.
    nonisolated static func when(_ at: UInt64, now: UInt64) -> String {
        let date = Date(timeIntervalSince1970: TimeInterval(at))
        let today = Date(timeIntervalSince1970: TimeInterval(now))
        return Calendar.current.isDate(date, inSameDayAs: today)
            ? Clock.time(date) : date.formatted(.dateTime.weekday(.abbreviated)) + " " + Clock.time(date)
    }
}

extension PlanReading {
    /// Used up now: until when, where a window that counts tells it
    /// (`new_tab::used_up`); nil where it is not.
    func usedUp(now: UInt64) -> UInt64?? {
        guard problem == nil else { return nil }
        var until: UInt64?? = nil
        for (at, window) in windows.enumerated() {
            let counts = window.scope.isEmpty || at == show
            if !counts || window.used < 100 || window.resets.map({ $0 <= now }) == true { continue }
            switch (until ?? nil, window.resets) {
            case (let a?, let b?): until = .some(max(a, b))
            case (let a, let b): until = .some(a ?? b)
            }
        }
        return until
    }
}

extension Computer {
    /// The profile that goes on in the place of `id` while its plan is used
    /// up: its fallback, or that one's own, a few steps at most and never
    /// back; never one signed out or used up itself.
    func fallback(for id: String) -> String? {
        let all = agentProfiles ?? []
        let now = clockNow
        var seen = [id]
        guard var at = all.first(where: { $0.id == id }) else { return nil }
        for _ in 0..<4 {
            guard let next = all.first(where: { $0.id == at.fallback && !seen.contains($0.id) }) else { return nil }
            let reading = plans[next.id]
            if reading?.usedUp(now: now) == nil && reading?.problem != .signedOut { return next.id }
            seen.append(next.id)
            at = next
        }
        return nil
    }
}

/// An agent's tile with its profile's colour at its corner.
struct ProfileTile: View {
    let profile: AgentProfile
    var size: CGFloat = 26
    @Environment(\.theme) private var theme

    var body: some View {
        AgentTile(agent: profile.agent, size: size)
            .overlay(alignment: .bottomTrailing) {
                if !profile.colour.isEmpty {
                    Circle().fill(ProfileInk.of(profile.colour)).frame(width: size * 0.36, height: size * 0.36)
                        .overlay { Circle().stroke(Color(rgb: theme.background), lineWidth: 1.5) }
                        .offset(x: size * 0.1, y: size * 0.1)
                        .accessibilityHidden(true)
                }
            }
    }
}

extension AgentProfile {
    /// The agent's name as the computer titles it: "Claude Code", or
    /// "Gemini CLI" for an agent the app has no name of.
    var agentTitle: String {
        let known = AgentName.title(agent)
        guard known == agent else { return known }
        return title.components(separatedBy: " · ").first.flatMap { $0.isEmpty ? nil : $0 } ?? agent
    }
}
