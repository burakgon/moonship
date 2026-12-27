import Foundation
import Testing

@testable import MoonshipBridge

private func value(_ json: String) throws -> ChatValue {
    try JSONDecoder().decode(ChatValue.self, from: Data(json.utf8))
}

/// What the page of a start says and what its button does, for each way to
/// begin.
@Suite struct StartScenes {
    private typealias Scene = StartScene

    private static func new(_ name: String, words: Bool = false, _ more: (inout Scene.New) -> Void = { _ in }) -> Scene
    {
        var new = Scene.New(name)
        more(&new)
        var scene = Scene(.new(new))
        scene.words = words
        return scene
    }

    private static func clone(
        _ shown: String = "mira/orbit", words: Bool = false, _ more: (inout Scene.Clone) -> Void = { _ in }
    ) -> Scene {
        var clone = Scene.Clone(shown)
        more(&clone)
        var scene = Scene(.clone(clone))
        scene.words = words
        return scene
    }

    private static let plain = Scene.Sentence.new(git: true, makes: nil, inside: nil)

    /// Nothing is missing: the button does what it says.
    private func ready(_ scene: Scene, _ verb: Scene.Verb) -> Bool { scene.step == nil && scene.verb == verb }

    // MARK: A project that is there

    @Test func aProjectOfTheListStartsWithNothingToSay() {
        let scene = Scene(.project("orbit", .there(nil)))
        #expect(ready(scene, .start) && scene.says.sentence == nil && scene.places)
    }

    @Test func withNothingChosenTheButtonLeadsToTheList() {
        let some = Scene(.nothing(found: true))
        #expect(some.step == .chooseProject && some.says.sentence == nil && !some.places)
        let none = Scene(.nothing(found: false))
        #expect(none.step == .chooseProject && none.says.sentence == .nothingFound)
        // Which computer it would be on is not known yet: none is in the way.
        for line in [Scene.Line.off, .there] {
            var scene = some
            (scene.line, scene.begins) = (line, false)
            #expect(scene.step == .chooseProject)
        }
    }

    @Test func aProjectWhoseFolderIsGoneIsLookedFor() {
        let scene = Scene(.project("orbit", .gone))
        #expect(scene.says.sentence == .gone && scene.says.bad && scene.step == .find)
    }

    @Test func whatIsGoneWithItsComputerIsChosenAnew() {
        for (goal, folder, step) in [
            (Scene.Goal.loose(project: nil), true, Scene.Step.changeFolder), (.folder, false, .chooseProject),
            (.project("orbit", .there(nil)), false, .chooseProject),
        ] {
            for line in [Scene.Line.there, .off, .connecting] {
                var scene = Scene(goal)
                (scene.words, scene.line, scene.begins) = (true, line, false)
                scene.gone = .computer(of: "orbit")
                #expect(scene.says.sentence == .left(.computer(of: "orbit"), folder: folder) && !scene.says.bad)
                #expect(scene.step == step && scene.places == folder)
                // One that only left its list is asked for once its computer is there.
                scene.gone = .list(of: "orbit")
                #expect((scene.says.sentence == .left(.list(of: "orbit"), folder: folder)) == (line == .there))
            }
        }
    }

    @Test func aComputerThatDoesNotAnswerIsConnectedFirstAndNothingIsSent() {
        for goal in [Scene.Goal.project("orbit", .there(nil)), .new(.init("deniz")), .loose(project: nil), .folder] {
            var scene = Scene(goal)
            scene.words = true
            scene.line = .off
            #expect(scene.says.sentence == .off && scene.says.bad && scene.step == .connect)
            scene.line = .connecting
            #expect(scene.says.sentence == .connecting && !scene.says.bad && scene.step == .connecting)
            scene.line = .there
            #expect(scene.step == nil)
        }
    }

    @Test func anOlderMoonshipDoesWhatItDidAndSaysSoOfTheRest() {
        func old(_ goal: Scene.Goal, shell: Bool = false) -> Scene {
            var scene = Scene(goal)
            (scene.begins, scene.shell) = (false, shell)
            return scene
        }
        #expect(ready(old(.project("orbit", .there(nil))), .start))
        for goal in [Scene.Goal.new(.init("deniz")), .clone(.init("ada/gum")), .loose(project: nil)] {
            #expect(old(goal).says.sentence == .older && old(goal).step == .update && !old(goal).says.bad)
        }
        // A Terminal opened in any folder of it before.
        #expect(ready(old(.loose(project: nil), shell: true), .start))
        // A project's folder leads to the project, which that one can start in.
        #expect(old(.loose(project: "orbit")).step == .switchTo)
    }

    // MARK: A new project

    @Test func aNewProjectIsNamedFirst() {
        for (name, says) in [("", Self.plain), ("   ", Self.plain), ("!!!", .unnamed)] {
            let scene = Self.new(name, words: true)
            #expect(scene.step == .name && scene.says.sentence == says && !scene.says.bad)
        }
        #expect(ready(Self.new("hava-durumu", words: true), .createAndStart))
        #expect(ready(Self.new("Погода"), .create))
        #expect(!Self.new("deniz").places)
    }

    @Test func withoutWordsItOnlyMakes() {
        var scene = Self.new("deniz")
        #expect(ready(scene, .create) && scene.says.sentence == Self.plain)
        scene.words = true
        #expect(ready(scene, .createAndStart))
        (scene.words, scene.terminal) = (false, true)
        #expect(ready(scene, .createAndStart))
    }

    @Test func aProjectIsMadeWithoutAnAgentThatOneCannotStart() {
        var scene = Self.new("deniz")
        scene.lacks = true
        #expect(ready(scene, .create))
        scene.words = true
        #expect(scene.step == .chooseAgent && scene.says.sentence == Self.plain)
        scene.shell = true
        #expect(ready(scene, .createAndStart))
    }

    @Test func aNameThatIsTakenIsChangedAndLeadsThereOnlyByItsOwnWord() {
        let scene = Self.new("orbit", words: true) { $0.taken = true }
        #expect(scene.says.sentence == .taken && !scene.says.bad)
        #expect(scene.step == .changeName && scene.says.acts == [.switchTo])
        // A file of that name is nothing to go to.
        let file = Self.new("orbit") {
            $0.taken = true
            $0.switches = false
        }
        #expect(file.step == .changeName && file.says.acts.isEmpty)
    }

    @Test func oneOfThatNameElsewhereIsSaidAndStopsNothing() {
        let scene = Self.new("envelope") {
            $0.elsewhere = "workbench"
            $0.published = true
        }
        #expect(ready(scene, .create) && scene.says.sentence == .elsewhere("workbench"))
        #expect(scene.says.acts == [.switchTo, .cloneHere])
        // One that was never published cannot be cloned.
        let alone = Self.new("otsan") { $0.elsewhere = "workbench" }
        #expect(ready(alone, .create) && alone.says.acts == [.switchTo])
    }

    @Test func anAddressIsNoName() {
        let gum = Self.new("https://github.com/charmbracelet/gum", words: true)
        #expect(gum.says.sentence == .repository && gum.step == .clone)
        let nothing = Self.new("https://example.com")
        #expect(nothing.says.sentence == .address && nothing.step == .name)
        #expect(ready(Self.new("mira/orbit"), .create))
    }

    @Test func whatIsSpecialOfTheFolderIsSaidBefore() {
        let bare = Self.new("notlar") { $0.git = false }
        #expect(ready(bare, .create) && bare.says.acts == [.installGit])
        // A computer that knows no line for it offers none.
        var plain = bare
        plain.installs = false
        #expect(ready(plain, .create) && plain.says.acts.isEmpty)
        #expect(bare.says.sentence == .new(git: false, makes: nil, inside: nil))
        // In another project it would be a part of that one, and is not made.
        let part = Self.new("notlar") { ($0.git, $0.inside) = (false, "acme") }
        #expect(part.says.sentence == .new(git: false, makes: nil, inside: "acme") && part.step == .changeFolder)
        let deep = Self.new("notlar") {
            $0.makes = "~/Developer"
            $0.inside = "acme"
        }
        #expect(ready(deep, .create) && deep.says.sentence == .new(git: true, makes: "~/Developer", inside: "acme"))
        let shut = Self.new("notlar", words: true) { $0.unwritable = "/opt" }
        #expect(shut.says.sentence == .unwritable("/opt") && shut.says.bad && shut.step == .changeFolder)
    }

    // MARK: A repository

    @Test func aRepositoryIsClonedByTheButton() {
        #expect(ready(Self.clone(), .clone) && Self.clone().says.sentence == .from("mira/orbit"))
        #expect(ready(Self.clone(words: true), .cloneAndStart) && Self.clone().places)
        var terminal = Self.clone()
        terminal.terminal = true
        #expect(ready(terminal, .cloneAndStart))
    }

    @Test func theSameOneIsGoneToUnlessASecondCopyIsMeant() {
        let has = Self.clone(words: true) { $0.has = true }
        #expect(has.says.sentence == .has && has.step == .switchTo)
        let second = Self.clone {
            $0.has = true
            $0.named = true
        }
        #expect(ready(second, .clone))
        let taken = Self.clone { $0.taken = true }
        #expect(taken.says.sentence == .folderTaken && taken.step == .changeFolder)
    }

    @Test func oneThatCannotBeReadSaysWhatWouldHelp() {
        for (help, step) in [(Scene.Clone.Help.gitHub, Scene.Step.signIn), (.none, .tryAgain)] {
            let scene = Self.clone { $0.refused = help }
            #expect(scene.says.sentence == .unreadable("mira/orbit") && scene.says.bad)
            #expect(scene.step == step && !scene.places)
        }
        let git = Self.clone { $0.noGit = true }
        #expect(git.says.sentence == .noGit && git.step == .installGit && !git.places && !git.says.bad)
        var plain = git
        plain.installs = false
        #expect(plain.step == .tryAgain)
    }

    @Test func anEmptyOneIsSaidToBe() {
        #expect(ready(Self.clone { $0.empty = true }, .clone))
        #expect(Self.clone { $0.empty = true }.says.sentence == .hollow("mira/orbit"))
        // What its address leads to is not there: that is said, and nothing is stopped by it.
        let lacking = Self.clone { $0.lacks = "It has no branch fix/login." }
        #expect(lacking.says.sentence == .lacks("It has no branch fix/login.") && lacking.step == nil)
    }

    @Test func aCloneThatFailedSaysWhyAndIsTriedAgainByTheSameButton() {
        let scene = Self.clone(words: true) { $0.failed = "github.com did not answer." }
        #expect(scene.says.sentence == .failed("github.com did not answer.") && scene.says.bad)
        #expect(scene.says.acts.isEmpty)
        let more = Self.clone(words: true) { ($0.failed, $0.told) = ("github.com did not answer.", true) }
        #expect(more.says.acts == [.details] && ready(more, .cloneAndStart) && ready(scene, .cloneAndStart))
    }

    @Test func whatStaysOnAnotherComputerIsSaid() {
        let left = StaysBehind(commits: 2, changed: 5, files: [PrivateFile(path: ".env", size: 9)])
        let scene = Self.clone {
            $0.from = "workbench"
            $0.stays = left
        }
        #expect(ready(scene, .clone) && scene.says.sentence == .stays(left, on: "workbench"))
        #expect(scene.says.acts == [.alreadyThere])
        let off = Self.clone {
            $0.from = "workbench"
            $0.fromReached = false
            $0.stays = left
        }
        #expect(ready(off, .clone) && off.says.sentence == .unpushed(from: "workbench") && off.says.acts.isEmpty)
        #expect(Self.clone { $0.from = "workbench" }.says.sentence == .from("mira/orbit"))
    }

    @Test func oneWithoutAnAddressHasAWayOnThatCanBeDone() {
        func lost(git: Bool, reached: Bool) -> Scene {
            Scene(.lost(.init("deniz", git: git, from: "workbench", reached: reached)))
        }
        #expect(lost(git: true, reached: true).says.sentence == .nowhere)
        #expect(lost(git: true, reached: true).says.acts == [.publish])
        #expect(lost(git: false, reached: true).says.acts.isEmpty)
        let off = lost(git: true, reached: false)
        #expect(off.says.sentence == .nowhereAndOff(name: "deniz", from: "workbench") && off.says.acts.isEmpty)
        #expect(off.step == .findFolder && !off.places)
    }

    @Test func aCloneOnThePageCanBeStoppedAndWrittenFor() {
        func coming(_ percent: Int?, waits: String? = nil, stopping: Bool = false, starts: Bool = false) -> Scene {
            Scene(.project("gum", .coming(percent: percent, waits: waits, stopping: stopping, starts: starts)))
        }
        let way = coming(43)
        #expect(way.says.sentence == .cloning && way.says.percent == 43 && way.says.acts == [.stop])
        #expect(ready(way, .start) && way.places)
        #expect(coming(43, waits: "github.com").says.sentence == .waiting(for: "github.com"))
        #expect(coming(43, waits: "github.com").says.percent == nil)
        #expect(coming(43, stopping: true).says.sentence == .stopping && coming(43, stopping: true).says.acts.isEmpty)
        // One that has a start of its own is led to.
        let second = coming(43, starts: true)
        #expect(second.says.sentence == .stillCloning("gum") && second.step == .goTo && !second.places)
    }

    // MARK: A folder, and no project

    @Test func aFolderIsAddedByTheButton() {
        var scene = Scene(.folder)
        #expect(ready(scene, .add) && scene.says.sentence == .notAdded && scene.places)
        scene.words = true
        #expect(ready(scene, .addAndStart))
    }

    @Test func noProjectAddsNothingAndTheFolderOfOneIsStartedAsThatOne() {
        #expect(ready(Scene(.loose(project: nil)), .start))
        #expect(Scene(.loose(project: nil)).says.sentence == .loose)
        let own = Scene(.loose(project: "orbit"))
        #expect(own.says.sentence == .isProject("orbit") && own.step == .switchTo)
    }
}

/// The list behind the name of a project.
@Suite struct StartLists {
    private typealias Finds = StartFinds

    private static func places(_ folders: String, home: String = "/Users/x") throws -> ComputerPlaces {
        try #require(
            ComputerPlaces(value(#"{"home":"\#(home)","usual":"\#(home)/Developer","folders":[\#(folders)]}"#)))
    }

    private static func origin(_ text: String) -> RepositoryPlace? { RepositoryPlace(origin: text) }

    private static func own(_ names: [String]) throws -> [OwnRepositories.Item] {
        let rows = names.map { #"{"name":"\#($0)","private":\#($0.hasSuffix("hesap"))}"# }.joined(separator: ",")
        return try #require(OwnRepositories(value(#"{"login":"mira","repositories":[\#(rows)]}"#))).items
    }

    /// A Mac with two projects, and another computer with two.
    private static func finds() throws -> Finds {
        let mac = Finds.Machine(
            "Studio",
            projects: [
                .init(
                    "orbit", root: "/Users/x/Developer/orbit", wrote: 50, repository: origin("github.com/mira/orbit")),
                .init("notes", root: "/Users/x/Developer/notes", wrote: 10),
            ],
            places: try places(
                """
                {"folder":"/Users/x/Developer/defter-desktop","git":true,"agents":["claude"],"last":9},
                {"folder":"/Users/x/Developer/orbit","git":true,"agents":["claude"],"last":8},
                {"folder":"/Users/x/Developer/kumsal"}
                """))
        let bench = Finds.Machine(
            "workbench",
            projects: [
                .init(
                    "defterlik", root: "/home/x/defterlik", wrote: 30, repository: origin("github.com/mira/defterlik")),
                .init("orbit", root: "/home/x/orbit", wrote: 20),
            ],
            places: try places("", home: "/home/x"))
        return Finds(
            [mac, bench], page: mac.id, own: try own(["mira/defter-site", "mira/super-hesap", "mira/orbit"]))
    }

    private func names(_ rows: [Finds.Row]) -> [String] {
        rows.map {
            switch $0.what {
            case .project(let project): project.name
            case .folder(let folder): folder.name
            case .repository(let place): place.shown
            case .computer(let name): name
            }
        }
    }

    @Test func projectsOfAllComputersStandByWhenOneLastWrote() throws {
        let finds = try Self.finds()
        let rows = finds.rows("")
        #expect(names(rows) == ["orbit", "defterlik", "orbit", "notes"])
        // Another computer is named, and this one where both have one of the name.
        #expect(rows.map(\.computer) == ["Studio", "workbench", "workbench", nil])
        #expect(finds.feet("", found: rows) == [.openFolder, .cloneRepository])
    }

    @Test func lettersFindFoldersAndRepositoriesToo() throws {
        let finds = try Self.finds()
        let rows = finds.rows("DEFTER")
        #expect(names(rows) == ["defterlik", "defter-desktop", "mira/defter-site"])
        #expect(rows.map(\.group) == [.projects, .folders, .own])
        #expect(rows[1].side == .path("~/Developer") && rows[1].computer == "Studio")
        #expect(rows[2].side == .isPublic)
        // A folder that is a project already stands there once.
        #expect(names(finds.rows("orbit")) == ["orbit", "orbit"])
        // Also by the name of its computer, and whatever its letters look like.
        #expect(names(finds.rows("workbench orb")) == ["orbit"])
        #expect(names(finds.rows("kúmsal")) == ["kumsal"])
    }

    @Test func whatIsOnlyOnGitHubIsFoundByTheComputerItWouldGoTo() throws {
        var finds = try Self.finds()
        #expect(names(finds.rows("", .repositories)) == ["mira/defter-site", "mira/super-hesap"])
        #expect(finds.rows("hesap").first?.side == .isPrivate)
        finds.page = finds.machines[1].id
        let rows = finds.rows("", .repositories)
        // It has no address of its orbit, so that is not known to be the same.
        #expect(names(rows) == ["mira/defter-site", "mira/super-hesap", "mira/orbit"])
        #expect(rows[2].side == .on("Studio", more: 0))
    }

    @Test func gitHubItselfIsAskedForAllOnlyWhereOneClones() throws {
        var finds = try Self.finds()
        finds.found = try Self.own(["charmbracelet/gum", "mira/super-hesap"])
        #expect(names(finds.rows("u", .repositories)).contains("charmbracelet/gum"))
        #expect(names(finds.rows("hesap", .repositories)) == ["mira/super-hesap", "charmbracelet/gum"])
        #expect(!names(finds.rows("gum")).contains("charmbracelet/gum"))
    }

    @Test func anAddressIsTheOnlyRowAndOwnerWithNameOneMore() throws {
        let finds = try Self.finds()
        let pasted = finds.rows("https://git.example.org/ada/gum")
        #expect(pasted.count == 1 && pasted[0].group == .address && pasted[0].side == .server("git.example.org"))
        #expect(names(finds.rows("ada/gum")) == ["ada/gum"])
        #expect(names(finds.rows("mira/super-hesap")) == ["mira/super-hesap"])
    }

    @Test func nothingFoundLeadsToANewProjectOfThatName() throws {
        let finds = try Self.finds()
        let rows = finds.rows("yepyeni")
        #expect(rows.isEmpty)
        #expect(finds.feet(" yepyeni ", found: rows) == [.newProject(named: "yepyeni"), .openFolder, .cloneRepository])
        // An address that names no repository is no name either.
        #expect(finds.feet("https://example.com", found: []) == [.openFolder, .cloneRepository])
        #expect(finds.feet("", .repositories, found: [], signedIn: false) == [.signIn, .allProjects])
        #expect(finds.feet("yepyeni", .repositories, found: []) == [.newProject(named: "yepyeni"), .allProjects])
    }

    @Test func aComputerThatIsNotConnectedIsNamedAndItsProjectsStay() throws {
        var finds = try Self.finds()
        finds.machines[1].reached = false
        #expect(finds.silent == ["workbench"])
        // Nothing is said to be missing before GitHub has answered, and only who is
        // not signed in is told to do so.
        let rows = finds.rows("defterlik")
        for scope in [Finds.Scope.all, .repositories] {
            #expect(finds.said("yepyeni", scope, found: [], looking: true) == .looking)
            #expect(finds.said("yepyeni", scope, found: rows, looking: true) == .looking)
            #expect(finds.said("yepyeni", scope, found: []) == .nothing(silent: ["workbench"]))
            #expect(finds.said("yepyeni", scope, found: rows) == nil)
        }
        #expect(finds.said("", .repositories, found: [], signedIn: false) == .address)
        #expect(finds.said("", .repositories, found: []) == nil && finds.said("", found: []) == .noProject)
        #expect(finds.said("", .computers, found: [], looking: true) == nil)
        #expect(rows.first?.side == .off)
        #expect(finds.rows("", .computers).map(\.side) == [nil, .off])
    }

    @Test func twoOfOneNameOnAComputerAreToldApartByTheirFolders() throws {
        var finds = try Self.finds()
        finds.machines[0].projects.append(.init("orbit", root: "/Users/x/is/orbit", wrote: 5))
        #expect(finds.rows("orbit").map(\.side) == [.path("~/Developer"), nil, .path("~/is")])
    }

    @Test func archivedOnesAreFoundMarkedAndLast() throws {
        var finds = try Self.finds()
        finds.machines[0].projects[0].archived = true
        #expect(names(finds.rows("")) == ["defterlik", "orbit", "notes"])
        #expect(finds.rows("orbit").map(\.side) == [nil, .archived])
    }

    @Test func oneOnItsWaySaysSo() throws {
        var finds = try Self.finds()
        finds.machines[0].projects[1].coming = true
        #expect(finds.rows("notes").first?.side == .cloning)
    }

    @Test func theFirstDayShowsFoldersAtOnceAndAWayToANewProject() throws {
        var finds = try Self.finds()
        for at in finds.machines.indices { finds.machines[at].projects = [] }
        #expect(names(finds.rows("")) == ["defter-desktop", "orbit", "kumsal"])
        let worked = try #require(finds.worked())
        #expect(worked.machine.name == "Studio" && worked.folders.map(\.name) == ["defter-desktop", "orbit"])
        finds.machines[0].places = nil
        #expect(finds.worked() == nil && finds.rows("").isEmpty)
        #expect(finds.feet("", found: []) == [.newProject(named: ""), .openFolder, .cloneRepository])
    }

    @Test func aConversationSeesItsOwnComputerAlone() throws {
        let finds = try Self.finds()
        let mac = finds.machines[0].id
        #expect(names(finds.rows("", .alone(mac))) == ["orbit", "notes"])
        #expect(finds.rows("", .alone(mac)).allSatisfy { $0.computer == nil })
        #expect(names(finds.rows("defter", .alone(mac))) == ["defter-desktop"])
        #expect(finds.rows("https://github.com/ada/gum", .alone(mac)).isEmpty)
        #expect(finds.feet("", .alone(mac), found: []) == [.openFolder])
        // Where it has no project yet its folders are there at once, as on the first day.
        var bare = finds
        bare.machines[0].projects = []
        #expect(names(bare.rows("", .alone(mac))) == ["defter-desktop", "orbit", "kumsal"])
    }

    @Test func whatIsFoundLaterJoinsBelow() throws {
        let finds = try Self.finds()
        var first = finds
        first.machines[0].places = nil
        let shown = first.rows("defter")
        #expect(names(shown) == ["defterlik", "mira/defter-site"])
        let all = Finds.joined(finds.rows("defter"), to: shown)
        #expect(names(all) == ["defterlik", "mira/defter-site", "defter-desktop"])
        // One that went goes, and what is new of a row is shown in its place.
        #expect(names(Finds.joined(finds.rows("defterlik"), to: all)) == ["defterlik"])
    }

    // MARK: Another computer

    @Test func aComputersRowSaysWhatChoosingItMeans() throws {
        let place = try #require(Self.origin("github.com/mira/gum"))
        func machine(_ projects: [Finds.Project], _ folders: String = "") throws -> Finds.Machine {
            Finds.Machine("workbench", projects: projects, places: try Self.places(folders, home: "/home/x"))
        }
        let same = Finds.Project("gum", root: "/home/x/gum", repository: Self.origin("GitHub.com/Mira/gum"))
        #expect(Finds.standings(of: place, on: try machine([same])) == [.project(root: "/home/x/gum", of: nil)])
        // A name alone is not it, nor one that both came from.
        let other = Finds.Project(
            "gum", root: "/home/x/gum", repository: Self.origin("github.com/ada/gum"),
            upstreams: ["github.com/charmbracelet/gum"])
        #expect(Finds.standings(of: place, on: try machine([other])) == [.cloned])
        let fork = Finds.Project(
            "gum", root: "/home/x/gum", repository: Self.origin("github.com/ada/gum"),
            upstreams: ["github.com/mira/gum"])
        #expect(
            Finds.standings(of: place, on: try machine([fork])) == [.project(root: "/home/x/gum", of: "ada/gum")])
        // Its own goes before a fork of it, and two of them are both there.
        let folder = #"{"folder":"/home/x/is/gum","origin":"github.com/mira/gum","git":true}"#
        #expect(Finds.standings(of: place, on: try machine([fork], folder)).count == 1)
        #expect(Finds.standings(of: place, on: try machine([same], folder)).count == 2)
        // One that has no address is nowhere else.
        #expect(Finds.standings(of: nil, on: try machine([same])) == [.missing])
        var off = try machine([same])
        off.reached = false
        #expect(Finds.standings(of: place, on: off) == [.off])
    }
}
