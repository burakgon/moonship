import Foundation

/// What a start's page knows of where its work goes, as plain values. The one
/// sentence it says, and what its button does, follow from these alone.
public struct StartScene: Equatable, Sendable {
    /// The three ways to begin.
    public enum Kind: String, Codable, CaseIterable, Sendable {
        /// In a project that is there: one of the list, a folder, or a
        /// repository that is cloned first.
        case project
        case new
        /// In no project.
        case none
    }

    public enum Line: Equatable, Sendable { case there, connecting, off }

    /// What is chosen, and what is so of it.
    public enum Goal: Equatable, Sendable {
        /// Nothing yet; `found`: there is something to choose from.
        case nothing(found: Bool)
        case project(String, Standing)
        /// A folder that is no project yet.
        case folder
        case clone(Clone)
        /// A project of another computer that has no address to clone from.
        case lost(Lost)
        case new(New)
        /// In no project; the one that the folder chosen is of, if it is of one.
        case loose(project: String?)
    }

    /// How a project of the list stands there.
    public enum Standing: Equatable, Sendable {
        case there(Note?)
        case gone
        /// It is being cloned; `starts`: with a start of its own, which has to
        /// be the only one until its folder is there.
        case coming(percent: Int?, waits: String?, stopping: Bool, starts: Bool)
    }

    /// What the page did last, said until something is written.
    public enum Note: String, Codable, Equatable, Sendable { case made, madePlain, madeUncommitted, added, cloned }

    public struct Clone: Equatable, Sendable {
        public enum Help: Equatable, Sendable { case gitHub, none }

        /// Whose it is: `owner/name`, behind its server where that is not GitHub.
        public var shown: String
        /// Why the last try to clone it ended.
        public var failed: String?
        /// It may not be read there, and what would help.
        public var refused: Help?
        /// The server, or Git, said more of what failed than the sentence has.
        public var told = false
        /// That very repository is on this computer already.
        public var has = false
        /// A person named the folder: a second copy is meant.
        public var named = false
        /// Something else is where it would go.
        public var taken = false
        public var empty = false
        /// The branch or the pull request of its address is not in it, as that
        /// computer says it: work goes on from the usual one.
        public var lacks = ""
        public var noGit = false
        /// The computer it was chosen from, which has it: what stays there.
        public var from: String?
        public var fromReached = true
        public var stays = StaysBehind()

        public init(_ shown: String) { self.shown = shown }
    }

    public struct Lost: Equatable, Sendable {
        public var name: String
        /// It has Git, and so could be published.
        public var git: Bool
        public var from: String
        public var reached: Bool
        public init(_ name: String, git: Bool, from: String, reached: Bool) {
            (self.name, self.git, self.from, self.reached) = (name, git, from, reached)
        }
    }

    public struct New: Equatable, Sendable {
        /// As it was typed.
        public var name: String
        /// Something is where it would go.
        public var taken = false
        /// What is there can be gone to: a project, or a folder to be added.
        public var switches = true
        /// Another computer has one of that name, and whether that one has an
        /// address to clone it from.
        public var elsewhere: String?
        public var published = false
        public var git = true
        /// The folder above it that is made with it, and the project or the
        /// repository it would be in, by what a person reads.
        public var makes: String?
        public var inside: String?
        /// The folder above it that nobody can write in there.
        public var unwritable: String?

        public init(_ name: String) { self.name = name }

        var trimmed: String { name.trimmingCharacters(in: .whitespacesAndNewlines) }
        public var folder: String? { RepositoryPlace.isAddress(name) ? nil : FolderName.spelled(name) }
    }

    /// A conversation in no project that goes on in what is chosen: it stands
    /// where the words of new work would.
    public struct Turn: Equatable, Sendable {
        public enum Own: Equatable, Sendable {
            /// It works in that folder now.
            case works
            case made
        }

        /// The folder of its own that becomes the project; nil: a new one.
        public var own: Own?
        /// It has folders of its own, and nothing tells where it works: none is
        /// chosen for its person.
        public var neither = false
        /// The folder that was pressed, which is not there as it was.
        public var missing: String?
        /// What it made in the folder it leaves, which stays there, and that
        /// folder by what a person reads.
        public var loose = [String]()
        public var from = ""
        /// Its agent begins again in what is chosen. That stops these commands,
        /// and words that stand unsent in its Terminal are in the way of it.
        public var moves = false
        public var ends = [String]()
        public var unsent = false
        /// Why it cannot be done now, and why the last try changed nothing, as
        /// its computer says it.
        public var waits = ""
        public var failed = ""

        public init() {}
    }

    /// What was chosen is not where it was, by its name: while there are words
    /// for it nothing else is taken in its place.
    public enum Gone: Equatable, Sendable {
        /// Its computer is not on this device any more: no other one has it.
        case computer(of: String)
        /// It left the list of its computer.
        case list(of: String)
    }

    public var goal: Goal
    public var gone: Gone?
    /// The conversation that goes on in it, in place of new work.
    public var turn: Turn?
    public var line = Line.there
    /// Its Moonship knows starts that make, clone or add their folder first.
    public var begins = true
    /// Something is written.
    public var words = false
    /// A Terminal alone, or an agent in its Terminal: either starts without words.
    public var shell = false
    public var terminal = false
    /// The agent that is chosen is not on this computer.
    public var lacks = false
    /// The line that installs Git there is known.
    public var installs = true

    public init(_ goal: Goal) { self.goal = goal }

    /// What is said, and with it what can be done about it.
    public struct Says: Equatable, Sendable {
        public var sentence: Sentence?
        /// Something failed: only that is red.
        public var bad = false
        public var acts = [Act]()
        /// What the button does while something is missing.
        public var step: Step?
        public var percent: Int?
        /// Commands that stop with it, said after the sentence.
        public var ends = [String]()

        init(
            _ sentence: Sentence?, bad: Bool = false, _ acts: [Act] = [], step: Step? = nil, percent: Int? = nil
        ) {
            (self.sentence, self.bad, self.acts, self.step, self.percent) = (sentence, bad, acts, step, percent)
        }
    }

    public enum Sentence: Equatable, Sendable {
        case connecting, off, older
        /// `folder`: of work in no project.
        case left(Gone, folder: Bool)
        case nothingFound
        case note(Note)
        case stillCloning(String)
        case cloning, stopping
        case waiting(for: String)
        case gone
        case nowhere
        case nowhereAndOff(name: String, from: String)
        case notAdded
        case failed(String)
        case unreadable(String)
        case noGit
        case has
        case folderTaken
        case hollow(String)
        case lacks(String)
        case unpushed(from: String)
        case stays(StaysBehind, on: String)
        case from(String)
        case new(git: Bool, makes: String?, inside: String?)
        case unnamed
        case repository, address
        case taken
        case elsewhere(String)
        case unwritable(String)
        case loose
        case isProject(String)
        // Of a conversation that turns into a project.
        case worksThere, madeHere, becomes, goesOn, unsent
        case newBeside([String], in: String, git: Bool)
        case missing(String)
        /// As its computer says it.
        case told(String)
    }

    /// What can be done besides, in a word beside the sentence.
    public enum Act: Equatable, Sendable {
        case stop, details, publish, alreadyThere, switchTo, installGit
        /// From the computer that has it to the one that is chosen.
        case cloneHere
    }

    /// What is missing before it can start: the button leads there.
    public enum Step: Equatable, Sendable {
        case connecting, connect, update, chooseProject, goTo, find, findFolder, signIn, tryAgain, switchTo
        case changeFolder, name, clone, changeName, chooseAgent, installGit
        case chooseFolder, showTerminal
    }

    /// What the button does.
    public enum Verb: Equatable, Sendable {
        case start, create, createAndStart, clone, cloneAndStart, add, addAndStart
        /// Of a conversation that turns into a project, or goes to one.
        case turn, move

        public var starts: Bool { [.start, .createAndStart, .cloneAndStart, .addAndStart].contains(self) }
    }

    /// In this order: what stops the start, what one has already, what is so
    /// of it.
    public var says: Says {
        let chosen = if case .nothing = goal { false } else { true }
        // Of a computer that is not here any more nothing is awaited.
        if case .computer? = gone, let another { return another }
        if line == .connecting { return Says(.connecting, step: .connecting) }
        if chosen, line == .off { return Says(.off, bad: true, step: .connect) }
        if let another { return another }
        if let turn { return says(turn) }
        if needs, !begins { return Says(.older, step: .update) }
        switch goal {
        case .nothing(let found): return Says(found ? nil : .nothingFound, step: .chooseProject)
        case .project(let name, let standing): return says(name, standing)
        case .folder: return Says(.notAdded)
        case .lost(let lost):
            return lost.reached
                ? Says(.nowhere, lost.git ? [.publish] : [], step: .findFolder)
                : Says(.nowhereAndOff(name: lost.name, from: lost.from), step: .findFolder)
        case .clone(let clone): return says(clone)
        case .new(let new): return says(new)
        case .loose(let project?): return Says(.isProject(project), step: .switchTo)
        case .loose(nil): return Says(.loose)
        }
    }

    /// Another one is to be chosen in the place of what is gone.
    private var another: Says? {
        gone.map { Says(.left($0, folder: loose), step: loose ? .changeFolder : .chooseProject) }
    }
    private var loose: Bool { if case .loose = goal { true } else { false } }

    /// Only a computer of now can do it.
    private var needs: Bool {
        switch goal {
        case .clone, .lost, .new: true
        // A Terminal opens in any folder of an older one too.
        case .loose(let project): project == nil && !shell
        // It adds a folder by itself, and starts in it then.
        case .nothing, .project, .folder: false
        }
    }

    private func says(_ name: String, _ standing: Standing) -> Says {
        switch standing {
        case .there(let note): Says(note.map { .note($0) })
        case .gone: Says(.gone, bad: true, step: .find)
        case .coming(_, _, _, starts: true): Says(.stillCloning(name), step: .goTo)
        case .coming(_, _, stopping: true, _): Says(.stopping)
        case .coming(let percent, let waits, _, _):
            Says(
                waits.map { .waiting(for: $0) } ?? .cloning, [.stop],
                percent: waits == nil ? percent : nil)
        }
    }

    private func says(_ clone: Clone) -> Says {
        let details = clone.told ? [Act.details] : []
        if let failed = clone.failed { return Says(.failed(failed), bad: true, details) }
        if clone.noGit { return Says(.noGit, step: installs ? .installGit : .tryAgain) }
        if let help = clone.refused {
            return Says(.unreadable(clone.shown), bad: true, details, step: help == .gitHub ? .signIn : .tryAgain)
        }
        if clone.has, !clone.named { return Says(.has, step: .switchTo) }
        if clone.taken { return Says(.folderTaken, step: .changeFolder) }
        if clone.empty { return Says(.hollow(clone.shown)) }
        if !clone.lacks.isEmpty { return Says(.lacks(clone.lacks)) }
        if let from = clone.from {
            if !clone.fromReached { return Says(.unpushed(from: from)) }
            if !clone.stays.nothing { return Says(.stays(clone.stays, on: from), [.alreadyThere]) }
        }
        return Says(.from(clone.shown))
    }

    /// What stops it first, then where it goes on, and what that costs.
    private func says(_ turn: Turn) -> Says {
        if !turn.failed.isEmpty { return Says(.told(turn.failed), bad: true) }
        if !turn.waits.isEmpty { return Says(.told(turn.waits), step: .tryAgain) }
        var says = goesOn(turn)
        if turn.moves, says.step == nil {
            if turn.unsent { return Says(.unsent, step: .showTerminal) }
            says.ends = turn.ends
        }
        if let missing = turn.missing { (says.sentence, says.bad, says.ends) = (.missing(missing), true, []) }
        return says
    }

    private func goesOn(_ turn: Turn) -> Says {
        switch goal {
        case .new where turn.neither: Says(nil, step: .chooseFolder)
        case .new(let new): turn.own.map { Says($0 == .works ? .worksThere : .madeHere) } ?? says(new)
        case .folder: Says(.becomes)
        case .project(_, .there): Says(.goesOn)
        case .project(let name, .gone): says(name, .gone)
        case .project(let name, _): Says(.stillCloning(name), step: .chooseProject)
        case .nothing, .clone, .lost, .loose: Says(nil, step: .chooseProject)
        }
    }

    private func says(_ new: New) -> Says {
        if RepositoryPlace.isAddress(new.name) {
            // A conversation goes on where its files are: nothing is cloned for it.
            return turn != nil || RepositoryPlace.pasted(new.name) == nil
                ? Says(.address, step: .name) : Says(.repository, step: .clone)
        }
        let beside = turn.flatMap { turn -> Sentence? in
            turn.loose.isEmpty ? nil : .newBeside(turn.loose, in: turn.from, git: new.git)
        }
        let made = Says(
            beside ?? .new(git: new.git, makes: new.makes, inside: new.inside),
            new.git || !installs ? [] : [.installGit])
        guard new.folder != nil else {
            var says = new.trimmed.isEmpty ? made : Says(.unnamed)
            says.step = .name
            return says
        }
        if new.taken { return Says(.taken, new.switches ? [.switchTo] : [], step: .changeName) }
        if let above = new.unwritable { return Says(.unwritable(above), bad: true, step: .changeFolder) }
        // Without Git it would be a part of the project it is in: its computer
        // makes none there.
        if !new.git, new.inside != nil {
            var says = made
            says.step = .changeFolder
            return says
        }
        if let other = new.elsewhere {
            return Says(.elsewhere(other), new.published ? [.switchTo, .cloneHere] : [.switchTo])
        }
        return made
    }

    /// Without words it only makes, clones or adds; with them, or in a
    /// Terminal, it starts too.
    public var verb: Verb {
        if turn != nil { return if case .project(_, .there) = goal { .move } else { .turn } }
        let starts = words || shell || terminal
        return switch goal {
        case .new: starts ? .createAndStart : .create
        case .clone: starts ? .cloneAndStart : .clone
        case .folder: starts ? .addAndStart : .add
        default: .start
        }
    }

    /// What the button leads to while something is missing; nil: it does what
    /// it says.
    public var step: Step? {
        says.step ?? (turn == nil && lacks && !shell && verb.starts ? .chooseAgent : nil)
    }

    /// Whether there are two places to choose from: a project has its folder
    /// and a new branch, no project the home folder and another.
    public var places: Bool {
        if gone != nil, !loose { return false }
        return switch goal {
        case .nothing, .new, .lost: false
        // A folder becomes a project as it is.
        case .folder where turn != nil: false
        case .clone(let clone): clone.refused == nil && !clone.noGit
        case .project(_, .coming(_, _, _, starts: true)): false
        case .project, .folder, .loose: true
        }
    }
}
