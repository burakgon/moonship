import Foundation
import MoonshipBridge
import Observation

enum ProjectCopy {
    static func message(_ error: Error) -> String {
        guard let issue = error as? ProjectFileIssue else {
            // What a computer refuses most, in this device's language.
            if case .remote(let words)? = error as? BridgeFailure,
                words.caseInsensitiveCompare("Permission denied") == .orderedSame
            {
                return String(localized: "This account has no permission for it.")
            }
            return ChatWords.sentences(error.localizedDescription)
        }
        switch issue {
        case .changed:
            return String(localized: "The Terminal or project changed. Reopen the file in its original project.")
        case .unsupported: return String(localized: "Choose a UTF-8 text file without control characters.")
        case .large: return String(localized: "Choose a text file up to 512 KB.")
        case .projectSize: return String(localized: "This project is too large to list. Browse the folder in Files.")
        case .access: return String(localized: "This file can’t be opened. Check its path and permissions.")
        case .conflict:
            return String(localized: "The file changed on the computer. Compare it with your draft before saving.")
        case .unknown:
            return String(localized: "The save wasn’t confirmed. The file is checked once the computer answers.")
        case .busy: return String(localized: "The computer is handling other file requests. Try again shortly.")
        case .offline: return String(localized: "The computer is not connected. You can still work on your draft.")
        case .update: return String(localized: "Update Moonship on the computer to search project files.")
        case .protected:
            return String(localized: "The computer can’t safely replace this file. You can still copy text.")
        case .mixed: return String(localized: "This file uses mixed line endings. Open it on the computer.")
        }
    }
}

struct ProjectTarget {
    /// The Terminal it is asked of.
    let terminal: Terminal
    let path: String
    let root: String
    let folder: String
    let line: Int
    /// The repository it is in, where the computer reads that by its id.
    var repository: ProjectID?
}

/// UITextView reports UTF-16 offsets. A selection ending just after a
/// newline still refers to the preceding line, including for emoji and CRLF
/// files (the host presents logical LF lines).
struct SourceSelection {
    let first: Int
    let last: Int
    let content: String

    init(_ text: String, range: NSRange) throws {
        guard range.location != NSNotFound, range.length >= 0, range.location >= 0,
            range.location <= text.utf16.count, range.length <= text.utf16.count - range.location,
            let selection = Range(range, in: text),
            selection.lowerBound.samePosition(in: text) != nil,
            selection.upperBound.samePosition(in: text) != nil
        else { throw ProjectFileIssue.changed }
        let prefix = text[..<selection.lowerBound]
        first = prefix.utf8.count(where: { $0 == 10 }) + 1
        let selected = text[selection]
        if selected.isEmpty {
            let start = prefix.lastIndex(of: "\n").map { text.index(after: $0) } ?? text.startIndex
            let end = text[selection.upperBound...].firstIndex(of: "\n") ?? text.endIndex
            content = String(text[start..<end])
            last = first
        } else {
            content = String(selected.last == "\n" ? selected.dropLast() : selected)
            last = first + content.utf8.count(where: { $0 == 10 })
        }
    }

    static func offset(_ line: Int, in text: String) -> Int {
        guard line > 1 else { return 0 }
        var current = 1
        var offset = 0
        for scalar in text.utf16 {
            offset += 1
            if scalar == 10 {
                current += 1
                if current == line { return offset }
            }
        }
        return offset
    }

    func reference(_ path: String) -> String {
        path + ":" + String(first) + (first == last ? "" : "-" + String(last))
    }

    func quote(_ path: String, unsaved: Bool) throws -> String {
        guard content.contains(where: { !$0.isWhitespace }) else {
            throw BridgeFailure.remote(String(localized: "Select some code or place the cursor on a line of text."))
        }
        var message =
            (unsaved ? String(localized: "Unsaved draft") : String(localized: "Source"))
            + " · " + reference(path) + "\n"
        guard content.utf8.count <= 15_360 else { throw tooLong }
        for line in content.split(separator: "\n", omittingEmptySubsequences: false) {
            message += "> " + line + "\n"
            if message.utf8.count > 15_360 { throw tooLong }
        }
        return message + "\n"
    }

    private var tooLong: BridgeFailure {
        .remote(String(localized: "Select fewer lines to leave room for your question."))
    }
}

/// A file open on this device: what was read, and what is being written
/// over it. Nothing written here reaches the computer before Save, and Save
/// writes over exactly the text the draft began from.
@MainActor @Observable
final class ProjectDraft: Identifiable {
    let id: UUID
    /// The project's folder; empty for a file named by its whole path.
    let root: String
    private(set) var file: SourceFile
    /// What the computer holds now, where that is another text than the one
    /// the draft began from: the person chooses between the two.
    private(set) var comparing: SourceFile?
    /// The computer holds the file no more, and the draft is what is left.
    private(set) var gone = false
    private(set) var checking = false
    private(set) var saving = false
    /// A save was sent and no answer came: the file is read before the next.
    private(set) var needsCheck = false
    /// Another one each time the text is not the person's typing.
    private(set) var generation = UUID()
    private(set) var changed: Bool
    /// Why the last thing asked of the computer did not happen.
    private(set) var message: String?
    /// It cannot be written in its place; a copy beside it can.
    private(set) var copyHelps = false
    /// A copy's name is being asked for, and what is written for it: a page
    /// forgets its questions as the app lock falls, the draft does not.
    var copying = false
    var copy = ""
    /// The name that a copy of it could not be written under.
    @ObservationIgnored var refusedCopy: String?
    /// What was just done, until it was read.
    var notice: Notice?
    var text: String {
        didSet {
            // What was said was of the text before this one.
            if !saving { say(nil) }
            written = .now
            refresh()
        }
    }
    /// The draft the computer's version, or none, took the place of, and
    /// the text it began from.
    private(set) var previous: (text: String, file: SourceFile)?
    @ObservationIgnored private(set) var selection = NSRange(location: 0, length: 0)
    /// The character at the top of the page, where it was scrolled since the
    /// caret last moved.
    @ObservationIgnored var top: Int?
    private(set) var jump = 0
    @ObservationIgnored weak var shelf: FileShelf?
    @ObservationIgnored private(set) var written = Date.now
    /// When the computer last said what it holds.
    @ObservationIgnored private(set) var seen: ContinuousClock.Instant?
    @ObservationIgnored private var submitted: String?
    @ObservationIgnored private var work: Task<Void, Never>?
    @ObservationIgnored private var looks = 0 { didSet { if checking != (looks > 0) { checking = looks > 0 } } }

    enum Notice: Hashable {
        /// It was read again as asked, and nothing is to be chosen.
        case checked
        /// The computer's version took the draft's place, or the draft was
        /// discarded: `restore` takes it back.
        case loaded, discarded
        /// A copy of it was written beside the file, under this name.
        case copied(String)
    }

    /// There is something for Save to write, and nothing to be answered first.
    var savable: Bool { changed && comparing == nil && !gone && file.editable }

    var name: String { (file.path as NSString).lastPathComponent }
    /// Its whole path on the computer.
    var whole: String {
        root.isEmpty || file.path.hasPrefix("/") ? file.path : root + (root.hasSuffix("/") ? "" : "/") + file.path
    }

    init(_ file: SourceFile, root: String) {
        id = UUID()
        self.file = file
        self.root = root
        text = file.text
        changed = file.isNew
        seen = .now
    }

    /// One that was kept on this device. Its file is read again before
    /// anything is written over it.
    init(_ kept: KeptDraft) {
        id = kept.id
        root = kept.root
        file =
            kept.base.map { SourceFile(path: kept.path, text: $0, revision: kept.revision, hand: .kept) }
            ?? .new(kept.path)
        text = kept.text
        changed = true
        written = kept.date
        selection = NSRange(location: min(max(0, kept.caret), kept.text.utf16.count), length: 0)
    }

    func kept(for owner: FileOwner) -> KeptDraft {
        KeptDraft(
            id: id, owner: owner, root: root, path: file.path, base: file.isNew ? nil : file.text,
            revision: file.revision, text: text, caret: selection.location, date: written)
    }

    private func refresh() {
        let changed = file.isNew || !SourceFile.same(text, file.text)
        if changed != self.changed { self.changed = changed }
        shelf?.note(self)
    }

    func say(_ problem: String?, copyHelps: Bool = false) {
        if message != problem { message = problem }
        if self.copyHelps != copyHelps { self.copyHelps = copyHelps }
    }

    /// Puts another text in place of the one shown.
    private func show(_ text: String) {
        self.text = text
        generation = UUID()
    }

    // A second search can target the editor already on screen. Move
    // its caret without replacing the UITextView and its undo stack.
    func go(to line: Int) {
        moved(to: NSRange(location: SourceSelection.offset(line, in: text), length: 0))
        jump &+= 1
    }

    /// The caret stands elsewhere: that is where the page opens again.
    func moved(to range: NSRange) {
        guard range != selection else { return }
        selection = range
        top = nil
    }

    /// What a copy is called where nothing else is written: as the last one
    /// that was refused, to be mended, or by the file's own name.
    func copyName() -> String {
        defer { refusedCopy = nil }
        return refusedCopy ?? FileName.copy(of: name)
    }

    /// The text as the file's own bytes: its line endings, and its mark.
    func bytes(of text: String) throws -> Data {
        switch file.hand {
        case .remote(_, let source): return try source.bytes(text)
        case .project(let document, _) where document.crlf:
            return Data(text.replacingOccurrences(of: "\r\n", with: "\n").replacingOccurrences(of: "\n", with: "\r\n").utf8)
        default: return Data(text.utf8)
        }
    }

    func save(on desk: any SourceDesk) {
        guard savable, !saving else { return }
        say(nil)
        notice = nil
        saving = true
        let text = text
        // A look at the file that is under way is waited for, not lost to.
        work = Task { [work] in
            await work?.value
            defer {
                saving = false
                refresh()
            }
            guard savable else { return }
            let earlier = submitted
            submitted = text
            do {
                // Never replace text typed after the request left the phone.
                settle(try await put(text, after: earlier, on: desk))
                previous = nil
            } catch {
                await refused(error, on: desk)
            }
        }
    }

    /// Writes over the text the draft began from. A file that was only
    /// touched, that this device lost the way to, or that holds what an
    /// `earlier` save of this draft sent, is read again and written over;
    /// one with another text is not.
    private func put(_ text: String, after earlier: String?, on desk: any SourceDesk) async throws -> SourceFile {
        var sure = !needsCheck && desk.holds(file)
        for _ in 0..<3 {
            if !sure {
                do {
                    let there = try await desk.read(self)
                    if SourceFile.same(there.text, text) { return there }
                    guard
                        !file.isNew && SourceFile.same(there.text, file.text)
                            || earlier.map({ SourceFile.same(there.text, $0) }) == true
                    else { throw Differs(file: there) }
                    guard there.editable else { throw ProjectFileIssue.protected }
                    file = there
                } catch is SourceGone where file.isNew {
                    // Still not there: it is written for the first time.
                }
            }
            do {
                return try await desk.write(text, over: file, of: self)
            } catch let issue as ProjectFileIssue where issue == .conflict || issue == .changed {
                sure = false
            }
        }
        throw ProjectFileIssue.busy
    }

    private struct Differs: Error { let file: SourceFile }

    private static var unsaved: String { String(localized: "The file wasn’t saved. Save it again.") }

    private func refused(_ error: Error, on desk: any SourceDesk) async {
        switch error {
        case let other as Differs: compare(other.file)
        case is SourceGone where !file.isNew: gone = true
        case ProjectFileIssue.unknown:
            needsCheck = true
            say(ProjectCopy.message(error))
            // The computer may still answer: then it says what became of it.
            guard desk.open else { return }
            let sent = submitted
            do {
                let there = try await desk.read(self)
                meet(there)
                if comparing == nil, sent.map({ SourceFile.same(there.text, $0) }) != true { say(Self.unsaved) }
            } catch is SourceGone where file.isNew {
                needsCheck = false
                say(Self.unsaved)
            } catch is SourceGone {
                gone = true
            } catch {}
        case ProjectFileIssue.large, FileEditIssue.tooLarge:
            say(String(localized: "A file can be saved up to 512 KB. Shorten it first."))
        case ProjectFileIssue.protected, ProjectFileIssue.access, FileEditIssue.permissions,
            FileEditIssue.unsupported, FileEditIssue.notRegular:
            say(ProjectCopy.message(error), copyHelps: true)
        default: say(ProjectCopy.message(error))
        }
    }

    /// Reads the file again. `quiet` where nobody asked for it: as the page
    /// opens, the app comes back, or the computer is reached anew. A
    /// file with no draft then shows what is there now.
    func check(on desk: any SourceDesk, quiet: Bool = false) {
        guard !saving, !(quiet && checking) else { return }
        guard desk.open else {
            if !quiet { say(ProjectCopy.message(ProjectFileIssue.offline)) }
            return
        }
        // One that waits to be written for the first time has nothing there to read.
        guard !(quiet && file.isNew && !needsCheck) else { return }
        looks += 1
        if !quiet {
            say(nil)
            notice = nil
        }
        work = Task { [work] in
            await work?.value
            defer { looks -= 1 }
            do {
                meet(try await desk.read(self))
                if !quiet && comparing == nil { notice = .checked }
            } catch is SourceGone {
                say(nil)
                if file.isNew {
                    needsCheck = false
                } else {
                    gone = true
                    comparing = nil
                }
            } catch {
                if !quiet { say(ProjectCopy.message(error)) }
            }
        }
    }

    /// Takes in what the computer holds now.
    func meet(_ there: SourceFile) {
        gone = false
        if SourceFile.same(there.text, text) || SourceFile.same(there.text, file.text) && !file.isNew
            || submitted.map({ SourceFile.same(there.text, $0) }) == true
        {
            settle(there)
        } else if !changed {
            settle(there)
            show(there.text)
        } else {
            compare(there)
        }
    }

    private func settle(_ there: SourceFile) {
        file = there
        seen = .now
        submitted = nil
        gone = false
        comparing = nil
        needsCheck = false
        say(nil)
        refresh()
    }

    private func compare(_ there: SourceFile) {
        seen = .now
        gone = false
        needsCheck = false
        say(nil)
        comparing = there
    }

    // Keeping a draft acknowledges the new base. Only another explicit Save
    // can write it, and the host still compares the acknowledged revision.
    func resolve(load: Bool) {
        if gone {
            // Kept, it is written there anew by Save.
            guard !load else { return discard() }
            gone = false
            file = .new(file.path)
            refresh()
            return
        }
        guard let disk = comparing else { return }
        let draft = (text, file)
        settle(disk)
        if load {
            show(disk.text)
            previous = draft
            notice = .loaded
        }
    }

    /// Goes back to what the computer holds, as far as it is known here. Of
    /// a file that is not there yet, nothing stays.
    func discard() {
        guard !saving else { return }
        guard !file.isNew else {
            shelf?.drop(self)
            return
        }
        let draft = (text, file)
        if let comparing { file = comparing }
        comparing = nil
        needsCheck = false
        submitted = nil
        say(nil)
        show(file.text)
        previous = draft
        notice = .discarded
    }

    /// Takes back a draft that was deleted, or that the computer's version
    /// took the place of. Where that is another text than the one the draft
    /// began from, it is to be chosen between the two again.
    func restore() {
        guard !saving else { return }
        notice = nil
        guard let previous else { return refresh() }
        self.previous = nil
        let there = file
        file = previous.file
        show(previous.text)
        if !gone { meet(there) }
    }
}
