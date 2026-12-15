import Foundation
import MoonshipBridge
import Observation

enum ProjectCopy {
    static func message(_ error: Error) -> String {
        guard let issue = error as? ProjectFileIssue else {
            return error.localizedDescription
        }
        switch issue {
        case .changed:
            return String(localized: "The terminal or project changed. Reopen the file in its original project.")
        case .unsupported: return String(localized: "Choose a UTF-8 text file without control characters.")
        case .large: return String(localized: "Choose a text file up to 512 KB.")
        case .projectSize: return String(localized: "This project is too large to list. Browse the folder in Files.")
        case .access: return String(localized: "This file can’t be opened. Check its path and permissions.")
        case .conflict:
            return String(localized: "The file changed on the computer. Compare it with your draft before saving.")
        case .unknown: return String(localized: "The save may have completed. Check the file before saving again.")
        case .busy: return String(localized: "The computer is handling other file requests. Try again shortly.")
        case .offline: return String(localized: "The computer is offline. You can still work on your draft.")
        case .update: return String(localized: "Update Moonship on the computer to search project files.")
        case .protected:
            return String(localized: "The computer can’t safely replace this file. You can still copy text.")
        case .mixed: return String(localized: "This file uses mixed line endings. Open it on the computer.")
        }
    }
}

struct ProjectTarget {
    let path: String
    let root: String
    let folder: String
    let line: Int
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

@MainActor @Observable
final class ProjectDraft: Identifiable {
    let id = UUID()
    let root: String
    private(set) var file: ProjectDocument
    private(set) var comparing: ProjectDocument?
    private(set) var checking = false
    private(set) var saving = false
    private(set) var needsCheck = false
    private(set) var generation = UUID()
    var message: String?
    var text: String
    var previous: String?
    @ObservationIgnored var selection = NSRange(location: 0, length: 0)
    private(set) var jump = 0
    var inTab = false
    var branch: Data?
    var changed: Bool {
        text.utf8.count != file.text.utf8.count || !text.utf8.elementsEqual(file.text.utf8)
    }
    var retained: Bool { changed || saving || checking || needsCheck || comparing != nil || previous != nil }
    var busy: Bool { saving || checking }

    init(_ file: ProjectDocument, root: String) {
        self.file = file
        self.root = root
        text = file.text
    }

    // A second search can target the editor already on screen. Move
    // its caret without replacing the UITextView and its undo stack.
    func go(to line: Int) {
        selection = NSRange(location: SourceSelection.offset(line, in: text), length: 0)
        jump &+= 1
    }

    func matches(_ host: Computer, _ terminal: Terminal) -> Bool {
        host.terminals[terminal.id] === terminal
            && (branch == nil || branch == terminal.workspaceBranch)
            && file.matches(host.bridge?.greeting, terminal: terminal.id, folder: terminal.facts.folder)
    }

    func bridge(_ host: Computer, _ terminal: Terminal) throws -> Bridge {
        guard host.canInteract, let bridge = host.bridge else { throw ProjectFileIssue.offline }
        guard matches(host, terminal) else { throw ProjectFileIssue.changed }
        return bridge
    }

    func save(_ host: Computer, _ terminal: Terminal) {
        guard !busy, !needsCheck, comparing == nil, changed else { return }
        let submitted = text
        do {
            guard file.editable else { throw ProjectFileIssue.protected }
            try ProjectDocument.validate(submitted)
            let bridge = try bridge(host, terminal)
            message = nil
            saving = true
            Task {
                defer { saving = false }
                do {
                    // Never replace text typed after the request left the phone.
                    file = try await bridge.saveFile(file, text: submitted)
                    previous = nil
                } catch {
                    if let reason = error as? ProjectFileIssue, reason == .conflict || reason == .unknown {
                        needsCheck = true
                    }
                    message = ProjectCopy.message(error)
                }
            }
        } catch { message = ProjectCopy.message(error) }
    }

    func check(_ host: Computer, _ terminal: Terminal) {
        guard !busy, comparing == nil else { return }
        do {
            let bridge = try bridge(host, terminal)
            checking = true
            message = nil
            Task {
                defer { checking = false }
                do {
                    let disk = try await bridge.checkFile(file)
                    guard matches(host, terminal) else { throw ProjectFileIssue.changed }
                    if disk.text.utf8.elementsEqual(text.utf8) || disk.revision == file.revision {
                        file = disk
                        needsCheck = false
                        message = String(localized: "Checked against the computer.")
                    } else {
                        needsCheck = true
                        comparing = disk
                    }
                } catch { message = ProjectCopy.message(error) }
            }
        } catch { message = ProjectCopy.message(error) }
    }

    // Keeping a draft acknowledges the new base. Only another explicit Save
    // can write it, and the host still compares the acknowledged revision.
    func resolve(load: Bool) {
        guard let disk = comparing else { return }
        if load {
            previous = text
            text = disk.text
            generation = UUID()
        }
        file = disk
        comparing = nil
        needsCheck = false
        message = nil
    }

    func restore() {
        guard !busy, let previous else { return }
        text = previous
        self.previous = nil
        generation = UUID()
    }
}
