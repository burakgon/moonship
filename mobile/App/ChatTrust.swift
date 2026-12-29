import MoonshipBridge
import SwiftUI

/// The folder a question of trust is about, as its card says it: which computer it is on, where
/// it is, and where it came from.
struct ChatTrustPlace: View {
    let trust: ChatTrust
    /// The computer the chat is on.
    let home: UUID?
    @Environment(Fleet.self) private var fleet

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(verbatim: place).accessibilityIdentifier("ask-place")
            if let address = trust.address {
                Text("From \(ReviewSource.visible(address))").foregroundStyle(Ink.secondary)
                    .accessibilityIdentifier("ask-from")
            } else if trust.isMade {
                Text("Made in this conversation").foregroundStyle(Ink.secondary).accessibilityIdentifier("ask-from")
            }
        }
        .font(.footnote).fixedSize(horizontal: false, vertical: true)
    }

    /// Whole, however long it is: it is what a yes is said to.
    private var place: String {
        guard let host = fleet.computers.first(where: { $0.id == home }) else {
            return ReviewSource.visible(trust.folder)
        }
        return fleet.computerName(host) + " · " + ReviewSource.visible(fleet.short(trust.folder, on: host))
    }
}

/// What stayed behind of the project on another computer, each file with a tick that is off
/// until somebody turns it: one by its name, several counted first, and by their paths once
/// that is pressed. Only where this phone is connected to that computer, since it brings them.
struct ChatTrustTicks: View {
    let trust: ChatTrust
    /// The question they are ticked under: the next one begins without.
    let ask: String
    let bringing: ChatBringing
    @Environment(Fleet.self) private var fleet
    @Environment(\.chatHeight) private var chat
    @State private var listed = false

    var body: some View {
        if let one = trust.behind.first, let host = fleet.near(trust.from) {
            let there = NameWords.its(ReviewSource.visible(trust.from))
            let folder = ReviewSource.visible(fleet.short(trust.root, on: host))
            if trust.behind.count == 1 {
                tick(one, Text("Copy \(ReviewSource.visible(one.path)) here from \(folder) on \(there)"))
            } else {
                VStack(alignment: .leading, spacing: 0) {
                    Button {
                        listed.toggle()
                    } label: {
                        HStack(alignment: .firstTextBaseline, spacing: 6) {
                            if listed {
                                Text("Copy \(trust.behind.count) files here from \(folder) on \(there)")
                            } else {
                                Text("Copy \(trust.behind.count) files here from \(folder) on \(there)…")
                            }
                            Image(systemName: listed ? "chevron.up" : "chevron.down").font(.caption2.weight(.semibold))
                                .foregroundStyle(Ink.tertiary).accessibilityHidden(true)
                        }
                        .font(.subheadline).multilineTextAlignment(.leading)
                        .frame(maxWidth: .infinity, minHeight: 34, alignment: .leading).contentShape(.rect)
                    }
                    .buttonStyle(.plain).accessibilityIdentifier("ask-copies")
                    if listed {
                        AtMost(height: max(80, min(170, chat / 4))) {
                            ScrollView {
                                VStack(alignment: .leading, spacing: 0) {
                                    ForEach(trust.behind) { file in
                                        tick(file, Text(verbatim: ReviewSource.visible(file.path)))
                                    }
                                }
                            }
                            .scrollBounceBehavior(.basedOnSize)
                        }
                    }
                }
            }
        }
    }

    private func tick(_ file: PrivateFile, _ words: Text) -> some View {
        Toggle(isOn: bringing.isTicked(file.path, under: ask)) {
            words.font(.subheadline).truncationMode(.middle).fixedSize(horizontal: false, vertical: true)
        }
        .toggleStyle(TickBox()).accessibilityIdentifier("ask-copy-" + file.path)
    }
}

/// A box before its words, which a press on either ticks.
struct TickBox: ToggleStyle {
    func makeBody(configuration: Configuration) -> some View {
        Button {
            configuration.isOn.toggle()
        } label: {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Image(systemName: configuration.isOn ? "checkmark.square.fill" : "square").font(.body)
                    .foregroundStyle(configuration.isOn ? AnyShapeStyle(Brand.blue) : AnyShapeStyle(Ink.tertiary))
                    .accessibilityHidden(true)
                configuration.label
            }
            .frame(maxWidth: .infinity, minHeight: 34, alignment: .leading).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityRepresentation { Toggle(isOn: configuration.$isOn) { configuration.label } }
    }
}

/// Brings to a conversation what stayed behind of its project on another computer, once its
/// person said so on this phone: over the phone's own connection to both, from memory to
/// memory, one file after the other. The phone keeps none of it.
@MainActor @Observable
final class ChatBringing {
    /// One file of a folder of the computer that is called so: its bytes as they are sent on,
    /// or why it does not come, as the conversation says it to everybody.
    typealias Read = @MainActor (_ path: String, _ root: String, _ computer: String) async -> Result<String, Refusal>
    typealias Tell = @MainActor ([String: Any]) async throws -> Void

    /// What is ticked, by the question it is ticked under.
    private var ticked = [String: Set<String>]()
    @ObservationIgnored var read: Read?
    @ObservationIgnored var tell: Tell?
    /// What was said yes to here: these files of that folder of that computer, and no
    /// others, whatever the conversation asks for. Another device that shows it brings none.
    private struct Said {
        let computer, root: String
        let paths: Set<String>
    }
    @ObservationIgnored private var said: Said?
    /// What the conversation wants, and whether it told of any since that was said.
    @ObservationIgnored private var wanted = [String]()
    @ObservationIgnored private var hasWanted = false
    /// Those it was handed, or was told why they do not come.
    @ObservationIgnored private var handed = Set<String>()
    @ObservationIgnored private var task: Task<Void, Never>?

    func isTicked(_ path: String, under ask: String) -> Binding<Bool> {
        Binding {
            self.ticked[ask]?.contains(path) == true
        } set: { on in
            if on { self.ticked[ask, default: []].insert(path) } else { self.ticked[ask]?.remove(path) }
        }
    }

    /// Those ticked under it, in the order it names them.
    func chosen(_ item: ChatItem) -> [String] {
        let ticked = ticked[item.id] ?? []
        return ticked.isEmpty ? [] : (item.trust?.behind ?? []).map(\.path).filter(ticked.contains)
    }

    /// A yes was said here to `paths`, of those that `trust` tells of.
    func begins(_ paths: [String], of trust: ChatTrust?) {
        hasWanted = false
        said = trust.map {
            Said(computer: $0.from, root: $0.root, paths: Set(paths).intersection($0.behind.map(\.path)))
        }
    }
    func ends() { said = nil }

    /// The conversation wants these files.
    func look(_ wants: [String]) {
        wanted = wants
        handed.formIntersection(wants)
        guard said != nil else { return }
        if wants.isEmpty {
            if hasWanted { said = nil }
            return
        }
        hasWanted = true
        guard task == nil, let read, let tell else { return }
        task = Task {
            while let said, let path = wanted.first(where: { said.paths.contains($0) && !handed.contains($0) }) {
                var line: [String: Any] = ["do": "bring", "path": path]
                switch await read(path, said.root, said.computer) {
                case .success(let data): line["data"] = data
                case .failure(let why): line["failed"] = why.words
                }
                handed.insert(path)
                do {
                    try await tell(line)
                } catch ChatFailure.refused {
                    // Another one brought it meanwhile, or nobody waits for it any more.
                } catch {
                    // It is brought once the conversation is there again, and wants it still.
                    handed.remove(path)
                    break
                }
            }
            task = nil
        }
    }
}

extension ChatFeed {
    /// What the conversation wants of the files that stayed behind is brought from where they are.
    func bringWanted() {
        guard ready else { return }
        bringing.look(state?.wants ?? [])
    }

    /// The files that a note says were not copied, a line for each, of those that `trust`
    /// tells of: what is said yes to where they are tried again.
    private func uncopied(in note: String, of trust: ChatTrust?) -> [String] {
        let lines = (items.last { $0.id == note }?["text"]?.string ?? "").split(separator: "\n")
        return (trust?.behind ?? []).map(\.path).filter { path in
            lines.contains { $0.hasPrefix(path + " was not copied") }
        }
    }

    /// The conversation goes on in this folder, where its own is gone; why it does not is said over the field.
    func goes(on folder: String, under note: String) {
        guard acts(), answering.insert(note).inserted else { return }
        Task {
            defer { answering.remove(note) }
            do {
                try await session.request(["do": "act", "id": note, "action": "folder", "folder": folder], again: false)
            } catch {
                if case ChatFailure.refused(let why) = error { problemWithSend = why }
            }
        }
    }

    /// One of the choices under a note of the conversation's program, once until that has heard it.
    func choose(_ action: String, under note: String) {
        guard acts(), answering.insert(note).inserted else { return }
        // What did not come is read again by the phone it is tried again on.
        let again = action == "copy-again"
        if again {
            let trust = items.last { $0.trust?.behind.isEmpty == false }?.trust
            bringing.begins(uncopied(in: note, of: trust), of: trust)
        }
        Task {
            defer { answering.remove(note) }
            do {
                try await session.request(["do": "act", "id": note, "action": action], again: false)
            } catch {
                if again { bringing.ends() }
                if case ChatFailure.refused(let why) = error { problemWithSend = why }
            }
        }
    }
}

extension Fleet {
    /// The computer that this phone calls so, where it is connected to it: with its account
    /// where several have the name, else by the name alone.
    func near(_ name: String) -> Computer? {
        guard !name.isEmpty else { return nil }
        let there = computers.filter(\.canInteract)
        let named = there.filter { $0.profile.name == name }
        return there.first { computerName($0) == name } ?? (named.count == 1 ? named[0] : nil)
    }

    /// What a conversation wants of files that stayed behind comes by this phone's connections.
    func brings(to feed: ChatFeed) {
        feed.bringing.read = { [weak self] path, root, name in
            await self?.readBehind(path, in: root, on: name) ?? .failure(Refusal("\(name) did not send it."))
        }
    }

    /// Reads one of them. What it says of one that does not come is read by everybody the
    /// conversation has, in the words of its program.
    private func readBehind(_ path: String, in root: String, on name: String) async -> Result<String, Refusal> {
        guard let host = near(name) else { return .failure(Refusal("\(name) is not connected.")) }
        switch await host.projectAnswer(["left-file", root, path]) {
        case .success(let answer):
            guard let data = answer["data"]?.string else { return .failure(Refusal("\(name) did not send it.")) }
            return .success(data)
        case .failure(let refusal):
            return .failure(refusal.unanswered ? Refusal("\(name) did not send it.") : refusal)
        }
    }
}
