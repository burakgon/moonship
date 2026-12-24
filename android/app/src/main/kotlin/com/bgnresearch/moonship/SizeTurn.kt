package com.bgnresearch.moonship

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.bgnresearch.moonship.bridge.GridSize

/** In whose size a Terminal stands, as far as this phone has a say in it. The computer gives it the size of the viewer that claimed it last; one
 * that only offers its size takes it from nobody. So whoever comes to a Terminal or touches it claims it, and what changes by itself offers.
 * A claim is owed until it went out in the size that the Terminal has here: it can be chosen before its view is there, the view can come before
 * the line to the computer, and another view can take its place meanwhile. */
internal class SizeTurn {
    enum class Due { Nothing, Now, Soon }

    /** What a view of it measured last. */
    var wanted: GridSize? = null
        private set
    /** What the computer has of this phone. */
    var given: GridSize? = null
        private set
    /** A claim is out, and no screen in a size of this phone's has come since. */
    var asked = false
        private set
    /** It is measured by the view that it has now. */
    private var here = false
    private var owed = false
    private var guesses = false
    private var guess: GridSize? = null
    private var stands: Pair<Int, Int>? = null
    private val own = HashSet<Pair<Int, Int>>()
    private val GridSize.grid get() = columns to rows

    /** A person came to it. Where they [chose] it, the size that it had here last may go out before its view is there. */
    fun come(chose: Boolean = false) {
        owed = true
        guesses = chose
        guess = null
    }

    fun measured(size: GridSize) {
        wanted = size
        here = true
        if (size == guess) owed = false
        guess = null
    }

    /** Its view is gone. */
    fun unseen() { here = false }

    /** The window is another one, and with it every size that was measured in the last. */
    fun forget() {
        wanted = null
        here = false
    }

    /** Whether [wanted] has to go to the computer. */
    fun due() = when {
        wanted == null -> Due.Nothing
        !here -> if (owed && guesses && guess == null) Due.Now else Due.Nothing
        owed || given == null -> Due.Now
        given == wanted -> Due.Nothing
        else -> Due.Soon
    }

    /** It goes there now. Whether it is a claim. */
    fun told(): Boolean {
        val size = checkNotNull(wanted)
        val claims = owed
        given = size
        own += size.grid
        if (claims) asked = stands != size.grid
        // Its view may turn out to have another size than it had last.
        if (here) owed = false else guess = size
        return claims
    }

    /** A whole screen came, in this size. Whether it is one of this phone's. */
    fun came(columns: Int, rows: Int): Boolean {
        val grid = columns to rows
        stands = grid
        if (grid !in own) return false
        asked = false
        return true
    }

    /** The answer to a claim is waited for no longer. */
    fun gaveUp() { asked = false }

    /** It is touched or typed in: what to claim for that, where another viewer has it. */
    fun touched(): GridSize? = given?.takeIf { stands != null && stands != it.grid }?.also { asked = true }

    /** Nobody looks at it here any more: the computer has it back. Whether it has to be told so. How it stands from then on is not known before
     * another screen came: Android lets no app run on that is away for long, and what came meanwhile is read once it is back. */
    fun left(): Boolean {
        val had = given != null
        given = null
        asked = false
        guess = null
        stands = null
        return had
    }

    /** The line to the computer is gone, and this phone's place there with it. What it had, or had just claimed, it claims on the next line. What
     * another viewer had stays with them: a line that comes back by itself takes nothing from who works there. */
    fun lost(): Boolean {
        if (asked || given != null && stands == given?.grid) owed = true
        return left()
    }
}

/** The screens that a Terminal has here: the computer sends a whole one for each size that it gets. What goes on is always in [live]. While that
 * is another viewer's size and this phone's own is on its way, what fitted here before stays in sight, and nobody meets the tiny letters of a
 * window that is twice as wide. */
internal class FittingScreens<T : Any>(private val close: (T) -> Unit) {
    var live by mutableStateOf<T?>(null)
        private set
    private var fitted by mutableStateOf<T?>(null)
    /** What is in sight is what fitted before. */
    var holds by mutableStateOf(false)
        private set
    private var fits = false
    val shown get() = if (holds) fitted else live

    /** [next] came, which [fits] here or not. With the phone's own on its way it [waits] for that, unless one that does not fit is in sight
     * already. [swap] is told of what was in sight before, if that changes, and before anything of it is closed. */
    fun came(next: T, fits: Boolean, waits: Boolean, swap: (T?) -> Unit) = change(swap) {
        val before = live
        if (fits) fitted = null else if (this.fits) fitted = before
        holds = !fits && waits && (holds || this.fits || before == null)
        this.fits = fits
        live = next
    }

    /** Nobody looks at it now: who comes sees what fitted. */
    fun leave(swap: (T?) -> Unit) = change(swap) { holds = live != null && !fits }

    /** What goes on is shown, whatever size it has. */
    fun show(swap: (T?) -> Unit) = change(swap) { holds = false }

    fun clear() = change({}) {
        live = null
        fitted = null
        holds = false
        fits = false
    }

    private inline fun change(swap: (T?) -> Unit, act: () -> Unit) {
        val before = shown
        val had = listOfNotNull(live, fitted)
        act()
        if (shown !== before) swap(before)
        for (old in had) if (old !== live && old !== fitted) close(old)
    }
}
