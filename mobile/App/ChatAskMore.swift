import MoonshipBridge
import SwiftUI

/// What a question's card takes beside a choice and words (0.51): a note to the one that was
/// chosen, and files. While its question is in front they stand in the field, as the words of an
/// answer do, and stay with it as the person goes to another. If it goes without an answer they
/// are in the field, a message that nothing is missing of.
extension ChatAsk {
    static func takesMore(_ card: ChatItem?) -> Bool {
        card?["of"]?.string == "choose" && card?["notes"]?.bool == true
    }
}

/// All that is given for the questions of a card.
struct ChatAnswer {
    /// The choices of each, by their ids, and words of one's own.
    var answers = [String: [String]]()
    /// Words that go beside the one choice that was made.
    var notes = [String: String]()
    var files = [String: [Attachment]]()

    init(_ card: ChatItem, _ given: QuestionDraft, files: [Attachment] = []) {
        for question in card["questions"]?.array ?? [] {
            guard let id = question["id"]?.string else { continue }
            var chosen = given.chosen[id] ?? []
            if let words = ChatAsk.words(given.own[id]) {
                if ChatAsk.takesMore(card), question["many"]?.bool != true, !chosen.isEmpty {
                    notes[id] = words
                } else {
                    chosen.append(words)
                }
            }
            answers[id] = chosen
            let here = (given.files[id] ?? []).compactMap { file in files.first { $0.id == file } }
            if !here.isEmpty { self.files[id] = here }
        }
    }

    /// What the chat is told, but for the files, which have to be with it first.
    func line(_ ask: String) -> [String: Any] {
        ["do": "answer", "ask": ask, "answers": answers].merging(notes.isEmpty ? [:] : ["notes": notes]) { $1 }
    }
}

extension ChatFeed {
    /// The most files that go with the answer to one question.
    static let mostFiles = 10

    /// Whether words in the field are a note: one choice of the question in front was made.
    func takesNote(_ card: ChatItem) -> Bool {
        guard ChatAsk.takesMore(card) else { return false }
        let question = front(card)
        return question["many"]?.bool != true && !(given(card).chosen[question["id"]?.string ?? ""] ?? []).isEmpty
    }

    /// The files in the field that are for the question in front: chosen while the field was
    /// for that, and not for a message.
    var filesForCard: [Attachment] { isAnswer ? attached : [] }

    /// The question that a file which is chosen now is for; nil for one of a message.
    var fileAsked: (card: String, question: String)? {
        guard isForCard || instead != nil, let taking, ChatAsk.takesMore(taking),
            let card = ChatAsk.takes(taking, question: given(taking).index),
            let question = front(taking)["id"]?.string
        else { return nil }
        return (card, question)
    }

    /// A file that was chosen for a question, once it was read: beside the words in the field, or
    /// with that question where the person went on to another meanwhile. One whose question went is
    /// a message's.
    func add(_ file: Attachment, for asked: (card: String, question: String)?) {
        guard let asked, let taking, ChatAsk.takesMore(taking) else { return addForMessage(file) }
        let isFront = asked.card == ChatAsk.takes(taking, question: given(taking).index)
        guard isFront || questions.print.map(asked.card.hasPrefix) == true else { return addForMessage(file) }
        let kept = questions.draft.files[asked.question] ?? []
        let there = isFront ? attached : writing.answers.filter { kept.contains($0.id) }
        // The same one twice is one.
        guard !there.contains(where: { $0.name == file.name && $0.bytes == file.bytes }) else { return }
        guard there.count < Self.mostFiles else {
            problemWithSend = String(localized: "An answer takes up to \(Self.mostFiles) files.")
            return
        }
        if isFront {
            if ChatAsk.words(draft) == nil, attached.isEmpty { writing.card = asked.card }
            attached.append(file)
        } else {
            questions.draft.files[asked.question] = kept + [file.id]
            writing.answers.append(file)
        }
    }

    /// One of a message goes with no answer: where the field holds the answer to a question by the time
    /// it was read, it waits beside that.
    private func addForMessage(_ file: Attachment) {
        if isAnswer { writing.aside.append(file) } else { attached.append(file) }
    }

    /// The field is a message's: what waited beside an answer stands there again.
    func takeAside() {
        guard !writing.aside.isEmpty, !isAnswer else { return }
        attached += writing.aside
        writing.aside = []
    }

    /// What stands in the field is given for the question in front, and any file there with it.
    private var isAnswer: Bool {
        guard let taking, ChatAsk.takesMore(taking), extras.empty, editing == nil, let card = writing.card else {
            return false
        }
        return card == ChatAsk.takes(taking, question: given(taking).index)
    }

    /// The files in the field that are for a question are kept with it, and leave the field.
    func keepFiles(for question: String) {
        let files = filesForCard
        guard !files.isEmpty else { return }
        writing.answers += files
        questions.draft.files[question, default: []] += files.map(\.id)
        attached = []
        if ChatAsk.words(draft) == nil { writing.card = nil }
    }

    /// Those that are kept with the question in front stand in the field again. Whether its words
    /// can: not where something else is in the field.
    func showFiles(of question: String, _ card: ChatItem) -> Bool {
        guard attached.isEmpty, extras.empty else { return false }
        let kept = questions.draft.files[question] ?? []
        guard !kept.isEmpty else { return true }
        let files = kept.compactMap { id in writing.answers.first { $0.id == id } }
        questions.draft.files[question] = nil
        writing.answers.removeAll { kept.contains($0.id) }
        attached = files
        if !files.isEmpty { writing.card = ChatAsk.takes(card, question: given(card).index) }
        return true
    }

    /// Those of questions that are not asked any more stand in the field, with the words that
    /// were written for these.
    func leaveFiles() {
        let held = writing.goes.union(questions.draft.files.values.joined())
        let left = writing.answers.filter { !held.contains($0.id) }
        guard !left.isEmpty else { return }
        writing.answers.removeAll { !held.contains($0.id) }
        attached += left
    }

    /// The chat told what `item` was answered with from this device: those files went, also where that
    /// is known only by this, as after the app ended before it heard so. One for each that has its name.
    func dropFiles(given item: ChatItem) {
        guard case .object(let given)? = item["answer"]?["files"],
            item["answer"]?["by"]?.string == UIDevice.current.name
        else { return }
        var names = given.values.flatMap { ($0.array ?? []).compactMap { ($0["name"] ?? $0).string } }
        writing.answers.removeAll { file in
            guard !writing.goes.contains(file.id), let at = names.firstIndex(of: file.name) else { return false }
            names.remove(at: at)
            return true
        }
    }

    /// Asked again, a question has the files back that stand in the field since.
    func takeUpFiles() {
        let wanted = Set(questions.draft.files.values.joined())
        guard !wanted.isEmpty else { return leaveFiles() }
        writing.answers += attached.filter { wanted.contains($0.id) }
        attached.removeAll { wanted.contains($0.id) }
        let there = Set(writing.answers.map(\.id))
        questions.draft.files = questions.draft.files.mapValues { $0.filter(there.contains) }.filter {
            !$0.value.isEmpty
        }
        leaveFiles()
    }

    /// The files of an answer are brought to the chat, each once: their ids there, by the
    /// question each is for. nil where there are none.
    func files(of answer: ChatAnswer) async throws -> [String: [String]]? {
        guard !answer.files.isEmpty else { return nil }
        var ids = [String: [String]]()
        for (question, files) in answer.files.sorted(by: { $0.key < $1.key }) {
            for file in files {
                let failed = String(localized: "\(file.name) could not be sent.")
                do {
                    ids[question, default: []].append(
                        try await session.upload(file, key: "answer-\(file.id.uuidString)"))
                } catch ChatFailure.refused(let why) {
                    throw ChatFailure.refused(failed + " " + ChatWords.local(why))
                } catch ChatFailure.malformed {
                    throw ChatFailure.refused(failed)
                }
            }
        }
        return ids
    }
}

/// The questions of one card by their short names: each with a tick once it has an answer, and with
/// that answer, but for the one in front, whose choices say it. So all of it is in sight before it
/// is sent, and a press goes to any of them.
struct ChatAskSteps: View {
    struct Step: Equatable {
        let name: String
        /// What was given for it; nil where nothing was.
        let answer: String?
        /// It was passed over.
        var skipped = false
    }

    let steps: [Step]
    let at: Int
    let go: (Int) -> Void
    @Environment(\.accessibilityReduceMotion) private var still

    /// An answer longer than that is cut in its step.
    nonisolated static let most = 24

    nonisolated static func of(
        _ card: ChatItem, _ given: QuestionDraft, field: (words: String?, files: Int)
    ) -> [Step] {
        (card["questions"]?.array ?? []).enumerated().map { at, question in
            let id = question["id"]?.string ?? ""
            let header = question["header"]?.string.flatMap { ChatAsk.words(ChatVisible.text($0)) }
            let choices = question["choices"]?.array ?? []
            var said = (given.chosen[id] ?? []).map { chosen in
                let name = choices.first { $0["id"]?.string == chosen }?["name"]?.string ?? chosen
                return ChatChoice(name: name, about: nil).name.map(\.text).joined()
            }
            let isFront = at == given.index
            if let words = ChatAsk.words(given.own[id]) ?? (isFront ? field.words : nil) {
                said.append(words.split(whereSeparator: \.isWhitespace).joined(separator: " "))
            }
            let files = (given.files[id] ?? []).count + (isFront ? field.files : 0)
            if files > 0 { said.append(count(files)) }
            return Step(
                name: header.map(short) ?? String(at + 1), answer: said.isEmpty ? nil : said.joined(separator: ", "),
                skipped: said.isEmpty && given.skipped.contains(id))
        }
    }

    nonisolated static func short(_ words: String) -> String {
        words.count > most ? words.prefix(most - 1) + "…" : words
    }

    nonisolated static func count(_ files: Int) -> String {
        files == 1 ? String(localized: "1 file") : String(localized: "\(files) files")
    }

    var body: some View {
        ScrollViewReader { reader in
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 6) {
                    ForEach(Array(steps.enumerated()), id: \.offset) { place, step in
                        Button {
                            go(place)
                        } label: {
                            label(step, front: place == at)
                        }
                        .buttonStyle(.plain)
                        .accessibilityLabel(Text(verbatim: step.name))
                        .accessibilityValue(value(step, place))
                        .accessibilityAddTraits(place == at ? .isSelected : [])
                        .accessibilityIdentifier("ask-step-\(place)").id(place)
                    }
                }
            }
            .scrollBounceBehavior(.basedOnSize, axes: .horizontal)
            // It goes on under the card's edges.
            .contentMargins(.horizontal, Measure.inset, for: .scrollContent)
            .padding(.horizontal, -Measure.inset)
            .onAppear { reader.scrollTo(at) }
            .onChange(of: at) { withAnimation(still ? nil : .snappy(duration: 0.25)) { reader.scrollTo(at) } }
        }
        .dynamicTypeSize(...DynamicTypeSize.accessibility2)
    }

    private func label(_ step: Step, front: Bool) -> some View {
        HStack(spacing: 5) {
            if step.answer != nil || step.skipped {
                Image(systemName: step.skipped ? "minus" : "checkmark").font(.caption2.weight(.bold))
                    .foregroundStyle(Ink.secondary)
            }
            Text(verbatim: step.name).fontWeight(front ? .semibold : .medium)
                .foregroundStyle(front ? AnyShapeStyle(.primary) : AnyShapeStyle(Ink.secondary))
            if !front, let answer = step.answer {
                Text(verbatim: Self.short(answer)).foregroundStyle(Ink.tertiary)
            }
        }
        .font(.footnote).lineLimit(1)
        .padding(.horizontal, 10).frame(minHeight: 28)
        .background(front ? AnyShapeStyle(Plane.field.laid) : AnyShapeStyle(.clear), in: .capsule)
        .overlay { if !front { Capsule().strokeBorder(Plane.line, lineWidth: 1) } }
        .contentShape(.rect.inset(by: -6))
    }

    private func value(_ step: Step, _ place: Int) -> Text {
        let of = String(localized: "\(place + 1) of \(steps.count)")
        let answer = step.skipped ? String(localized: "Skipped") : step.answer
        return Text(verbatim: [of, answer].compactMap(\.self).joined(separator: ", "))
    }
}
