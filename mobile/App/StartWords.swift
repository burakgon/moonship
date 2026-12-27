import Foundation
import MoonshipBridge

/// What a start's page says of where the work goes, in the language of the
/// device: the one sentence, what can be done beside it, and the name of the
/// button.
enum StartWords {
    /// `pc`: the name of the computer it is on; `several`: there are more.
    static func sentence(
        _ sentence: StartScene.Sentence, on pc: String, several: Bool = true, bundle: Bundle = .main
    ) -> String {
        func on(_ name: String) -> String { NameWords.on(name, bundle: bundle) }
        switch sentence {
        case .connecting: return String(localized: "Connecting… Nothing is sent yet.", bundle: bundle)
        case .off: return String(localized: "Not connected.", bundle: bundle)
        case .older: return String(localized: "\(pc) has an older Moonship.", bundle: bundle)
        case .left(.computer(let name), folder: true):
            return String(
                localized: "The computer \(name) was on is no longer here. Choose another folder.", bundle: bundle)
        case .left(.computer(let name), folder: false):
            return String(
                localized: "The computer \(name) was on is no longer here. Choose another project.", bundle: bundle)
        case .left(.list(let name), _):
            return String(localized: "\(name) is no longer on \(pc). Choose another project.", bundle: bundle)
        case .nothingFound: return String(localized: "Nothing found on \(on(pc)) yet.", bundle: bundle)
        case .note(let note): return self.note(note, bundle: bundle)
        case .stillCloning(let name): return String(localized: "\(name) is still being cloned.", bundle: bundle)
        case .cloning: return String(localized: "Cloning…", bundle: bundle)
        case .stopping: return String(localized: "Stopping…", bundle: bundle)
        case .waiting(let server): return String(localized: "Waiting for \(server)…", bundle: bundle)
        case .gone: return String(localized: "Its folder is not there any more.", bundle: bundle)
        case .nowhere:
            return String(localized: "Not found there, and it has no address to clone from.", bundle: bundle)
        case .nowhereAndOff(let name, let from):
            return String(
                localized: "\(from) is not connected, and \(name) has no address to clone from.", bundle: bundle)
        case .notAdded: return String(localized: "Not in your projects yet.", bundle: bundle)
        case .failed(let why):
            return why.isEmpty
                ? String(localized: "Couldn’t clone it.", bundle: bundle)
                : String(localized: "Couldn’t clone it: \(ChatWords.local(why))", bundle: bundle)
        case .unreadable(let whose): return String(localized: "\(pc) can’t read \(whose).", bundle: bundle)
        case .noGit: return String(localized: "\(pc) has no Git, which clones it.", bundle: bundle)
        case .has:
            return several
                ? String(localized: "You have it on \(on(pc)).", bundle: bundle)
                : String(localized: "You have it already.", bundle: bundle)
        case .folderTaken: return String(localized: "Another folder has that name.", bundle: bundle)
        case .hollow(let whose): return String(localized: "From \(whose). Nothing is in it yet.", bundle: bundle)
        case .lacks(let why): return ChatWords.local(why)
        case .unpushed(let from):
            return String(
                localized: "\(from) is not connected. What was not pushed from there will be missing.", bundle: bundle)
        case .stays(let left, let from): return stays(left, on: from, bundle: bundle)
        case .from(let whose): return String(localized: "From \(whose)", bundle: bundle)
        case .new(let git, let makes, let inside): return new(git: git, makes: makes, inside: inside, bundle: bundle)
        case .unnamed: return String(localized: "Name it with a letter or a digit.", bundle: bundle)
        case .repository: return String(localized: "That is a repository’s address.", bundle: bundle)
        case .address: return String(localized: "That is an address, not a name.", bundle: bundle)
        case .taken:
            return several
                ? String(localized: "That name is taken on \(on(pc)).", bundle: bundle)
                : String(localized: "That name is taken.", bundle: bundle)
        case .elsewhere(let other): return String(localized: "\(on(other)) has one of that name.", bundle: bundle)
        case .unwritable: return String(localized: "It cannot be written there.", bundle: bundle)
        case .loose: return String(localized: "Nothing is added to your projects.", bundle: bundle)
        case .isProject(let name): return String(localized: "That is \(name).", bundle: bundle)
        case .worksThere:
            return String(
                localized: "The conversation works there now. It becomes a project as it is.", bundle: bundle)
        case .madeHere:
            return String(localized: "Made in this conversation. It becomes a project as it is.", bundle: bundle)
        case .becomes: return String(localized: "Not in your projects yet. It becomes one as it is.", bundle: bundle)
        case .goesOn: return String(localized: "The conversation goes on there.", bundle: bundle)
        case .newBeside(let files, let from, let git):
            let made =
                git
                ? String(localized: "A new folder, with Git.", bundle: bundle)
                : new(git: false, makes: nil, inside: nil, bundle: bundle)
            return made + " " + TurnWords.stay(files, in: from, bundle: bundle)
        case .missing(let name):
            return String(localized: "The folder \(name) is not there any more.", bundle: bundle)
        // As its computer refuses it too.
        case .unsent: return ChatWords.local("There is unsent text in the Terminal's own prompt.")
        case .told(let why): return TurnWords.told(why)
        }
    }

    private static func note(_ note: StartScene.Note, bundle: Bundle) -> String {
        switch note {
        case .made: String(localized: "Made just now, empty, with Git.", bundle: bundle)
        case .madePlain: String(localized: "Made just now, empty, without Git.", bundle: bundle)
        case .madeUncommitted: String(localized: "Made just now, without a first commit.", bundle: bundle)
        case .added: String(localized: "In your projects now.", bundle: bundle)
        case .cloned: String(localized: "Cloned just now.", bundle: bundle)
        }
    }

    private static func new(git: Bool, makes: String?, inside: String?, bundle: Bundle) -> String {
        let made =
            switch inside {
            case let inside? where git:
                String(localized: "A new folder, empty, with Git, inside \(inside).", bundle: bundle)
            case _ where git: String(localized: "A new folder, empty, with Git.", bundle: bundle)
            default:
                String(localized: "A new folder, empty, without Git: no branches, no checkpoints.", bundle: bundle)
            }
        let around = git ? nil : inside.map { String(localized: "It is inside \($0).", bundle: bundle) }
        let above = makes.map { String(localized: "\($0) is made too.", bundle: bundle) }
        return [made, around, above].compactMap { $0 }.joined(separator: " ")
    }

    /// "2 commits, 5 changed files and .env stay on workbench."
    private static func stays(_ left: StaysBehind, on pc: String, bundle: Bundle) -> String {
        var parts = [String]()
        if left.commits > 0 {
            parts.append(
                left.commits == 1
                    ? String(localized: "1 commit", bundle: bundle)
                    : String(localized: "\(left.commits) commits", bundle: bundle))
        }
        if left.changed > 0 {
            parts.append(
                left.changed == 1
                    ? String(localized: "1 changed file", bundle: bundle)
                    : String(localized: "\(left.changed) changed files", bundle: bundle))
        }
        let files = left.files
        if files.count == 1 {
            parts.append(files[0].path)
        } else if files.count > 1 {
            parts.append(String(localized: "\(files.count) private files", bundle: bundle))
        }
        let all = listed(parts, bundle: bundle)
        let one = parts.count == 1 && left.commits + left.changed + files.count == 1
        let on = NameWords.on(pc, bundle: bundle)
        return one
            ? String(localized: "\(all) stays on \(on).", bundle: bundle)
            : String(localized: "\(all) stay on \(on).", bundle: bundle)
    }

    /// "a, b and c".
    static func listed(_ parts: [String], bundle: Bundle = .main) -> String {
        guard let last = parts.last, parts.count > 1 else { return parts.first ?? "" }
        let before = parts.dropLast().joined(separator: ", ")
        return String(localized: "list.and %@ %@", defaultValue: "\(before) and \(last)", bundle: bundle)
    }

    /// `to`: the computer that is chosen.
    static func act(_ act: StartScene.Act, to pc: String, bundle: Bundle = .main) -> String {
        switch act {
        case .stop: String(localized: "Stop", bundle: bundle)
        case .details: String(localized: "Details", bundle: bundle)
        case .publish: String(localized: "Publish It…", bundle: bundle)
        case .alreadyThere: String(localized: "It Is There Already…", bundle: bundle)
        case .switchTo: String(localized: "Switch to It", bundle: bundle)
        case .installGit: String(localized: "Install Git…", bundle: bundle)
        case .cloneHere: String(localized: "Clone It to \(NameWords.to(pc, bundle: bundle))", bundle: bundle)
        }
    }

    static func step(_ step: StartScene.Step, bundle: Bundle = .main) -> String {
        switch step {
        case .connecting: String(localized: "Connecting…", bundle: bundle)
        case .connect: String(localized: "Connect", bundle: bundle)
        case .update: String(localized: "Update It", bundle: bundle)
        case .chooseProject: String(localized: "Choose a Project", bundle: bundle)
        case .goTo: String(localized: "Go to It", bundle: bundle)
        case .find: String(localized: "Find It…", bundle: bundle)
        case .findFolder: String(localized: "Find Folder…", bundle: bundle)
        case .signIn: String(localized: "Sign In There…", bundle: bundle)
        case .tryAgain: String(localized: "Try Again", bundle: bundle)
        case .switchTo: String(localized: "Switch to It", bundle: bundle)
        case .changeFolder: String(localized: "Change the Folder…", bundle: bundle)
        case .name: String(localized: "Name It", bundle: bundle)
        case .clone: String(localized: "Clone It…", bundle: bundle)
        case .changeName: String(localized: "Change the Name", bundle: bundle)
        case .chooseAgent: String(localized: "Choose an Agent…", bundle: bundle)
        case .installGit: String(localized: "Install Git…", bundle: bundle)
        case .chooseFolder: String(localized: "Choose a Folder", bundle: bundle)
        case .showTerminal: String(localized: "Show Terminal", bundle: bundle)
        }
    }

    static func verb(_ verb: StartScene.Verb, bundle: Bundle = .main) -> String {
        switch verb {
        case .start: String(localized: "Start", bundle: bundle)
        case .create: String(localized: "Create", bundle: bundle)
        case .createAndStart: String(localized: "Create & Start", bundle: bundle)
        case .clone: String(localized: "Clone", bundle: bundle)
        case .cloneAndStart: String(localized: "Clone & Start", bundle: bundle)
        case .add: String(localized: "Add", bundle: bundle)
        case .addAndStart: String(localized: "Add & Start", bundle: bundle)
        case .turn: String(localized: "Turn into Project", bundle: bundle)
        case .move: String(localized: "Move to It", bundle: bundle)
        }
    }

    /// The same while it is under way.
    static func goes(_ verb: StartScene.Verb, bundle: Bundle = .main) -> String {
        verb == .move ? String(localized: "Moving…", bundle: bundle) : String(localized: "Turning…", bundle: bundle)
    }

    static func kind(_ kind: StartScene.Kind, bundle: Bundle = .main) -> String {
        switch kind {
        case .project: String(localized: "Existing Project", bundle: bundle)
        case .new: String(localized: "New Project", bundle: bundle)
        case .none: String(localized: "No Project", bundle: bundle)
        }
    }

    /// What it means to begin in a project on another computer.
    static func standing(
        _ standing: StartFinds.Standing, short: (String) -> String, bundle: Bundle = .main
    ) -> String {
        switch standing {
        case .project(let root, let whose): return at(short(root), whose, bundle: bundle)
        case .folder(let folder, let whose): return at(short(folder.folder), whose, bundle: bundle)
        case .cloned: return String(localized: "Not found there, will be cloned", bundle: bundle)
        case .missing: return String(localized: "Not found there", bundle: bundle)
        case .off: return String(localized: "Not connected", bundle: bundle)
        }
    }

    /// "~/Developer/gum, from mira/gum": a fork says whose it is.
    private static func at(_ path: String, _ whose: String?, bundle: Bundle) -> String {
        whose.map { String(localized: "\(path), from \($0)", bundle: bundle) } ?? path
    }
}

/// A computer's name in a sentence. In English it stands as it is; in Turkish
/// it has the ending that says where: "workbench’de", "workbench’e".
enum NameWords {
    static func on(_ name: String, bundle: Bundle = .main) -> String { BranchWords.on(name, bundle: bundle) }
    static func from(_ name: String, bundle: Bundle = .main) -> String { BranchWords.from(name, bundle: bundle) }

    /// Before what is on it: "workbench’deki".
    static func its(_ name: String, bundle: Bundle = .main) -> String {
        on(name, bundle: bundle) + (BranchWords.turkish(bundle) ? "ki" : "")
    }

    static func to(_ name: String, bundle: Bundle = .main) -> String {
        BranchWords.turkish(bundle) ? name + "’" + BranchWords.towards(name) : name
    }
}
