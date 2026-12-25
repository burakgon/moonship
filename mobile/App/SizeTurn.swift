import MoonshipBridge

/// In whose size a Terminal stands, as far as this phone has a say in it. The
/// computer gives it the size of the viewer that claimed it last; one that only
/// offers its size takes it from nobody. So whoever comes to a Terminal or
/// touches it claims it, and what changes by itself offers. A claim is owed until
/// it went out: a Terminal can be chosen before its view has measured it, or
/// before there is a line to its computer.
struct SizeTurn {
    enum Due { case nothing, now, soon }

    /// What the computer has of this phone.
    private(set) var given: GridSize?
    /// A claim has yet to go out.
    private(set) var owed = false
    /// A claim is out, and no screen has come since.
    private(set) var claimed = false
    /// A claim is out, and no screen in a size of this phone's has come since.
    private(set) var asked = false
    /// The claim waits until the view has come to rest.
    private var rests = false
    private var stands: Shape?
    private var own = Set<Shape>()

    private struct Shape: Hashable {
        let columns, rows: UInt16
    }

    /// A person came to it. Where its view is about to take another size, the
    /// claim waits until that has come to `rest`.
    mutating func come(rest: Bool = false) { (owed, rests) = (true, rest) }

    /// Whether `size`, which its view has, is to go to the computer.
    func due(_ size: GridSize) -> Due {
        if given == nil || owed && !rests { return .now }
        return owed || given != size ? .soon : .nothing
    }

    /// `size` went there, as a claim where one was owed.
    mutating func told(_ size: GridSize) {
        let shape = Shape(columns: size.columns, rows: size.rows)
        given = size
        own.insert(shape)
        guard owed else { return }
        (owed, rests, claimed) = (false, false, true)
        asked = stands != shape
    }

    /// A whole screen came, in this size. Whether it is one of this phone's.
    mutating func came(_ columns: UInt16, _ rows: UInt16) -> Bool {
        stands = Shape(columns: columns, rows: rows)
        claimed = false
        guard owns(columns, rows) else { return false }
        asked = false
        return true
    }

    func owns(_ columns: UInt16, _ rows: UInt16) -> Bool { own.contains(Shape(columns: columns, rows: rows)) }

    /// The answer to a claim is waited for no longer.
    mutating func gaveUp() { asked = false }

    /// Nobody looks at it here any more: the computer has it back. Whether it
    /// has to be told so. How it stands from then on is not known before another
    /// screen has come: what came while the app stood still is read once it is
    /// back.
    @discardableResult
    mutating func left() -> Bool {
        let had = given != nil
        (given, claimed, asked, stands) = (nil, false, false, nil)
        return had
    }

    /// The line to the computer is gone, and this phone's place there with it.
    /// What it had, or had just claimed, it claims on the next line. What another
    /// viewer had stays with them: a line that comes back by itself takes nothing
    /// from who works there.
    @discardableResult
    mutating func lost() -> Bool {
        if asked || given.map({ Shape(columns: $0.columns, rows: $0.rows) == stands }) == true { come() }
        return left()
    }
}

/// What is in sight of a Terminal that another viewer has given its size, while
/// this phone's own is on its way: what fitted here before stays, and nobody
/// meets the tiny letters of a window that is twice as wide.
struct FittingScreen<Screen: AnyObject> {
    /// What fitted here last, as long as what goes on does not.
    private(set) var kept: Screen?
    /// That is in sight, and not what goes on.
    private(set) var holds = false

    /// Another screen came after `before`, which `fitted` here or not, and it
    /// `fits` or not. With the phone's own on its way it `waits` for that,
    /// unless one that does not fit is in sight already.
    mutating func came(after before: Screen?, fitted: Bool, fits: Bool, waits: Bool) {
        if fits { kept = nil } else if fitted { kept = before }
        holds = !fits && waits && (holds || fitted || before == nil)
    }

    /// Nobody looks at it now, and it `fits` or not: who comes sees what did.
    mutating func leave(fits: Bool) { holds = kept != nil && !fits }

    /// What goes on is shown, whatever size it has.
    mutating func show() { holds = false }

    mutating func clear() { (kept, holds) = (nil, false) }
}
