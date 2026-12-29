package com.bgnresearch.moonship.terminal

import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.expm1
import kotlin.math.floor
import kotlin.math.min
import kotlin.math.withSign

/** What a drag reads of a program that scrolls its text by itself, and how it turns the wheel for it. */
internal interface ReelProgram<Ink> {
    /** Goes up with every piece of its output. */
    val fed: Long
    /** It is in the middle of a frame (mode 2026): the grid has new rows above old ones. */
    val draws: Boolean
    /** It takes the wheel. */
    val listens: Boolean
    fun rows(): List<ReelText.Row<Ink>>
    /** So many [notches], more than none for older rows. False where it does not get them any more. */
    fun turn(notches: Int): Boolean
}

/**
 * A drag over a program that scrolls its text by itself. The finger moves rows that the phone has seen, at once and by the pixel; notches of
 * the wheel keep the program ahead of it. Once the text has come to rest, the program is brought to the same place, unseen, and its own
 * screen is shown again. Times are in seconds, distances in rows: more for older ones.
 *
 * [touched] is the row under the finger. [claude] tells that the program is Claude Code, whose wheel is known. [friction] is that of every
 * list, as in [Glide], and [latency] how long the way to the computer and back takes. A menu gets a [notch] for so many rows of the finger's.
 */
internal class ReelDrag<Ink>(
    private val program: ReelProgram<Ink>, touched: Int, private val claude: Boolean, friction: Double, latency: Double? = null,
    memory: Memory<Ink>? = null, private val notch: Double = 1.0,
) {
    /**
     * What a drag has seen, kept for the next one on the same screen: that one does not wait to learn which rows move, nor for those that it
     * has.
     */
    class Memory<Ink>(val text: ReelText<Ink>, val wheel: ReelWheel, val claude: Boolean)

    val text: ReelText<Ink>
    private val motion: ReelMotion
    private val wheel: ReelWheel
    /** The program scrolls for the wheel: it was seen to, or is known for it. Any other gets single notches first. */
    private var trusted: Boolean
    /** It answers in another way, as a menu that moves its mark: it gets a notch for each row the finger has gone, and none ahead. */
    private var isMenu = false
    private val origin: Double
    /** How many rows the finger has gone, and for how many of them a program of which that is not known has got its notches. */
    private var hauled = 0.0
    private var given = 0.0
    private var first = true
    private var answered = false
    /** Which way the text goes: less than 0 while older rows come. */
    var way = -1
        private set
    /** Whether the finger has pulled, or only holds the text. */
    private var pulls = false
    /** The farthest it had the text to newer rows. */
    private var low: Double
    private var isDirty = false
    /** The grid as it was last read. */
    private var taken = program.fed
    private var changed = false
    /** The screen came anew: some of what the program drew before is missing. And whether it ever did in this drag. */
    private var isAnew = false
    private var misses = false
    /** Since when the program draws a frame that is not whole, and when it last sent something. */
    private var unfinished: Double? = null
    private var heard = 0.0
    /** When its text last went to older rows by itself. */
    private var slipped = Double.NEGATIVE_INFINITY
    /** It says when a frame is whole, so that none is missed. */
    private var says = false
    /** How fast the finger goes, in rows a second, over some frames. */
    private var pull = 0.0
    private var travelled = 0.0
    /** The finger's last step. */
    private var hauling = 0.0
    /** Which way it went last: there the program is ahead of it. */
    private var heading = 0.0
    private var landings = 0
    /** The program went on by itself, as with new output at the end of its text: how many rows since the finger pulled last. */
    private var ownMoves = 0
    /** The program was at its end as the finger came down, as far as can be told. */
    private var begins: Boolean
    /** When the text last went to older rows. */
    private var rose: Double? = null
    /** The program got notches in this drag. */
    private var asks = false
    /** The finger had the text go to its end, where new output comes, and has not pulled it back since. */
    private var stays = false
    /** Nothing showed yet that it was the end: only no answer came. */
    private var guessed = false
    /** Since when the text goes after an end that goes on. */
    private var follows: Double? = null
    /** When the finger let go. */
    private var released: Double? = null
    /** Since when the program is where no row leads to those that are known, and how often that came about. */
    private var lost: Double? = null
    private var leaps = 0
    /** Nothing was on its way that can have had it leap there: it can have gone to its end by itself, as for a new message. */
    private var doubts = false
    /**
     * What was written took it to newer rows, or it went up by itself, and no notches did: those that were seen are not far. Beyond them nothing
     * would turn it round.
     */
    private var isNear = false
    /** It went to its end by itself: those that were seen are above, however far. */
    private var isAbove = false
    /** Whether its text went on below, by what it said last. */
    private var wentOn = false
    /** How far it went to older rows since then, at least, and how far it was at most. */
    private var climbed = 0.0
    private var peak = 0.0
    /**
     * At its first row a program gives no answer, and none comes over a line that stands still. So it is asked for a few newer rows, and then for
     * older ones again: there it goes as many back, and no further.
     */
    private enum class Sounding { NONE, ASKED, BELOW, TOP }
    private var sounding = Sounding.NONE
    /** Since when its place is not known, whichever way it was looked for. */
    private var strayed: Double? = null
    /** When it was found again. */
    private var met = Double.NEGATIVE_INFINITY
    /** The last notches were not to take the program beyond the rows that are known. */
    private var stayed = false
    /** It is looked for on the other side now. */
    private var looksBack = false
    /** Over how many rows it is brought back at once. */
    private var span = 0.0
    /** How much of a step is still to be asked for, where it is called back from its end one step at a time. */
    private var step = 0.0
    /**
     * The text is at rest and nothing more is seen to come: a tap is the program's. An answer can be waited for all the same, where the line is
     * silent.
     */
    var isStill = false
        private set
    /** What the program would show on a taller screen, as long as it is not known yet which of its rows are text. */
    private var tall: List<ReelText.Row<Ink>>? = null
    /**
     * Until when the program is left where it stands, as the computer was asked for that: it shows what is above it there, and from no other
     * place.
     */
    private var waits: Double? = null
    /** Its screen comes anew once more after that, and misses nothing. */
    private var comesAnew: Double? = null
    /** Nothing is seen to move, and no finger holds it. The program can be on its way there yet. */
    val stands get() = motion.rests(0.005)

    /** How many rows the text is shown down from where it was at first. */
    val place get() = motion.place
    /** Whether anything is to be seen that the program's own screen, as it was drawn before, does not show. */
    val shows get() = changed || text.band != null && motion.place != origin
    private val isHeld get() = motion.phase == ReelMotion.Phase.HELD
    private val isGliding get() = motion.phase == ReelMotion.Phase.GLIDING
    /** As in [ReelMotion]: how far the finger pulls at an end of the text, and how fast a glide ran into one. */
    val past get() = motion.past
    fun struck() = motion.struck()

    init {
        val rows = program.rows()
        var text = memory?.takeIf { it.claude == claude }?.text?.again(rows) ?: ReelText(rows, leaps = claude)
        if (text.area?.contains(touched) == false) text = ReelText(rows, leaps = claude)
        this.text = text
        motion = ReelMotion((text.area?.count ?: rows.size).toDouble(), text.place.toDouble(), friction)
        wheel = memory?.takeIf { it.claude == claude && (claude || text.area != null) }?.wheel?.again(known = text.area != null) ?: ReelWheel(claude)
        begins = claude && (!text.marked || text.unsure || !text.overLast)
        trusted = claude || text.area != null
        origin = motion.place
        low = motion.place
        if (latency != null) wheel.allow(latency)
        motion.step(0.0, reach)
    }

    /** For the next drag. What this one was given is still good if it asked for nothing, or pulled at the end of what Claude Code shows. */
    val memory: Memory<Ink>? get() = if (text.area != null && (answered || claude || !asks)) Memory(text, wheel, claude) else null

    // What is above its screen

    /** The text of Claude Code goes on above the screen, and the finger is about to go there: it stands at its end, and too little is known of what is above. */
    val wantsAbove get() = claude && !asks && tall == null && waits == null && begins && (text.area == null || text.place + ENOUGH > text.reach.last)

    /** The computer is asked for it, and waited for up to that [time]. */
    fun awaits(time: Double) {
        waits = time
        comesAnew = time + 0.6
    }

    /** What the program shows on a taller screen, or null where the computer had none for it. False where that is not what this text goes on with. */
    fun learn(rows: List<ReelText.Row<Ink>>?): Boolean {
        waits = null
        if (!claude || rows == null || text.area == null && !ReelText.fits(rows, text.grid)) return false
        tall = rows
        return learns()
    }

    private fun learns(): Boolean {
        val lesson = text.learnAbove(tall ?: return true)
        if (lesson != ReelText.Lesson.Later) tall = null
        return lesson != ReelText.Lesson.None
    }

    // The finger

    fun move(rows: Double) {
        if (!rows.isFinite() || !isHeld || rows == 0.0) return
        motion.drag(rows)
        if (!trusted && !isMenu && rows * hauling < 0) {
            // Nothing has come of its notches yet: the other way it begins anew.
            given = hauled
            first = true
        }
        hauling = rows
        low = min(low, motion.wanted)
        hauled += rows
        travelled += rows
        pulls = true
        ownMoves = 0
    }

    /**
     * A finger that marks the text stays near its edge, and it goes on by so many [rows]: with the first of them that is not known yet it waits
     * for that one, and at an end of the text it stands.
     */
    fun lead(rows: Double) {
        val known = reach
        val left = if (rows > 0) known.older - motion.wanted + (if (known.first && known.firm) 0 else 1)
            else motion.wanted - known.newer + (if (known.last && known.firm) 0 else 1)
        if (left > 0) move(min(abs(rows), left).withSign(rows))
    }

    /** Below the speed of [least], a finger that was lifted slowly would push the text on. */
    fun release(speed: Double, least: Double, now: Double) {
        // The finger pulled at the end of the text, or flings it away from there.
        val end = text.reach.first.toDouble()
        // An answer can go on there faster than it pulls. Then it is the end where the finger came down, unless it went back up again.
        val grew = rose == null && !text.overLast && motion.wanted <= min(origin - LEAST, low + LEAST)
        val pulled = grew || motion.wanted <= end - LEAST
        motion.release(speed, now, least) { row, way ->
            val there = text.place + wheel.ahead
            val steps = (row - there) / wheel.stride
            there + (if (way == 0) nearest(steps) else if (way < 0) floor(steps) else ceil(steps)) * wheel.stride
        }
        // A finger that is still past the end flings it, too: it goes there once older rows are in sight.
        if (speed > 0 && (if (isGliding) motion.goal else motion.meant ?: end) > end + 0.3) {
            stays = false
            guessed = false
        } else if (begins && pulled) {
            stays = true
            guessed = goesOn == null
        }
        travelled = 0.0
        pull = 0.0
        released = now
    }

    /** A finger comes down while the text glides: it holds it. */
    fun hold(now: Double) {
        isStill = false
        motion.hold(now)
        wheel.anew()
        if (!wheel.waits) {
            // While the first answer is on its way, what the finger went before is still to be given.
            hauled = 0.0
            given = 0.0
        }
        landings = 0
        pulls = false
        low = motion.wanted
        guessed = false
        follows = null
        released = null
    }

    /** The finger at this [row] drags it on. Whether the wheel can be turned there: it stays on the text where that one is not. */
    fun resume(row: Int, now: Double): Boolean {
        if (!isHeld) hold(now)
        return text.area?.contains(row) != false
    }

    /** It was only a touch. */
    fun letGo(now: Double) {
        if (!isHeld) return
        motion.release(0.0, now, 1.0)
        released = now
    }

    // The program

    /** The program wrote something. */
    fun outputChanged(now: Double) {
        if (program.fed == taken) return
        isDirty = true
        heard = now
        if (program.draws) says = true else if (says) take(now)
    }

    /**
     * The computer sent the screen of the same program anew: this phone had come behind what that draws, and some of it never comes. The text goes
     * on under the finger as over any other frame, but how far the program went tells nothing of the wheel.
     */
    fun anew(now: Double) {
        if (now < (comesAnew ?: Double.NEGATIVE_INFINITY)) comesAnew = null else isAnew = true
        outputChanged(now)
    }

    /** A frame of the program is whole, and another can follow in the same output. */
    fun frameEnded(now: Double) {
        says = true
        heard = now
        if (!program.draws) take(now)
    }

    /**
     * While the program draws a frame, the grid is not read: it shows rows of two places. The rest can be late, from a busy computer or over a
     * line that lost a part of it, and is waited for as long as nothing comes. Only a program that goes on for so long never ends a frame.
     */
    private fun isWhole(): Boolean {
        if (!program.draws) {
            unfinished = null
            return true
        }
        return heard - (unfinished ?: heard.also { unfinished = it }) >= FRAME
    }

    /**
     * Whether the text has more rows below: Claude Code lays its “Jump to bottom” over the last one wherever it has. Null where that does not
     * show.
     */
    val goesOn get() = if (claude && text.marked && !text.unsure) text.overLast else null

    /** It comes there a moment after the text has left its end, from a slow program with its next frame. */
    private fun atBottom(now: Double) = goesOn == false && now - (rose ?: Double.NEGATIVE_INFINITY) > wheel.moment

    /** Whether a row is another one than it was [before]: not where only the scroll bar beside it went on. */
    private fun changes(row: ReelRow, before: ReelRow) = if (row.bar == before.bar) row.look != before.look else row.words != before.words

    private fun take(now: Double) {
        isDirty = false
        taken = program.fed
        // The next frame gets its own time to become whole. One that never does is read on.
        if (!program.draws) unfinished = null
        val rows = program.rows()
        val grid = text.grid
        val differs = !(changed && trusted) && (0 until min(rows.size, grid.size)).any { rows[it].row.look != grid[it].row.look }
        changed = changed || differs
        val way = if ((if (wheel.ahead != 0.0) wheel.ahead else wheel.turned.toDouble()) < 0) -1 else 1
        val atBottom = atBottom(now)
        // What left since the text went on last is not answered yet, however long that is ago: the line can have stood still. An answer can come
        // still later, where much was on its way before it.
        val asked = wheel.heeded(now, min(ReelWheel.LONG, now - wheel.moved))
        val late = asked ?: if (claude) wheel.heeded(now, ReelWheel.LONG) else null
        // Down it goes no further than it was asked to: where that leaves rows in sight that were seen, and none of them is there, it went up by
        // itself, and goes on that way. Just after its place was found it is not known how much is on its way still.
        val below = text.place - text.reach.first + view
        val isFresh = now - met < maxOf(0.4, wheel.patience * 2.5)
        val slips = now - slipped < 0.3 || claude && late == -1 && !isFresh && -wheel.ahead < below * 0.5
        val leapt = if (slips) 1 else late
        val skips = isAnew
        misses = misses || skips
        isAnew = false
        val ahead = abs(wheel.ahead)
        goesOn?.let { wentOn = it }
        val change = text.take(rows, way, turned = wheel.asks(-way), asked = asks, leapt)
        when (change) {
            // Its mark went on, and the text did not. A scroll bar that comes is no mark.
            ReelText.Change.None ->
                if (differs && asks && !trusted && !answered && rows.indices.any { changes(rows[it].row, grid[it].row) }) isMenu = true
            is ReelText.Change.Moved -> {
                if (change.rows > 0) {
                    if (rose == null && (begins || guessed) && text.area?.let { grid[it.last].row.ground != 0L } == true) {
                        // “Jump to bottom” can have been there already: then it was not its end.
                        begins = false
                        if (guessed) stays = false
                    }
                    guessed = false
                    rose = now
                }
                // New output where the text ends is no answer.
                val shows = goesOn != null
                val grows = wheel.ended < 0 && (motion.ran < 0 || change.rows >= -2 && wheel.since(-1, now) > 0.3)
                if (change.rows < 0 && (if (shows) atBottom else grows)) ownMoves += change.rows
                else {
                    if (!answered && (!claude || wheel.heeds(change.rows, now))) wheel.oldest?.let { wheel.allow(now - it) }
                    val asks = wheel.since(if (change.rows < 0) -1 else 1, now) < ReelWheel.LONG
                    val answers = if (skips) wheel.jumped(change.rows, now) || asks else wheel.went(change.rows, now, known = shows)
                    // The text of Claude Code goes some rows up by itself now and then. It is not to be seen there.
                    if (claude && !answers && change.rows > 0) slipped = now
                    else if (change.rows < 0 && isFresh) slipped = Double.NEGATIVE_INFINITY
                    ownMoves = if (answers || claude && change.rows > 0) 0 else ownMoves + change.rows
                    // It shows that the text had not ended there. Claude Code says so itself, but as long as it never did, new output looks
                    // the same.
                    if (answers && (!claude || text.marked || change.rows < -2)) {
                        if (change.rows < 0 && text.place == text.reach.first) begins = false
                        if (guessed) {
                            stays = false
                            guessed = false
                        }
                    }
                }
                answered = true
                trusted = true
            }
            ReelText.Change.Leapt -> {
                // Its rows can tell that it went up by itself as it was called down.
                if (leapt == -1 && text.leapt == 1) slipped = now
                if (rose == null || leapt == 1 || text.leapt == 1) rose = now
                // Where it went another way than it was asked to, that tells nothing of the wheel.
                wheel.leapt(now, known = late != null && text.leapt == late && stayed)
                leaps++
                answered = true
                trusted = true
                ownMoves = 0
                // Not for the finger: it is what the program shows now. Claude Code goes nowhere so far by itself but to its end.
                doubts = asked == null
                if (leapt == null) text.alight(nearest(motion.place).toInt()) else begins = false
            }
            ReelText.Change.Torn -> {
                wheel.forget()
                answered = true
                text.alight(nearest(motion.place).toInt())
            }
        }
        // What is in sight stays.
        if (text.isAnew) text.band?.let { text.forget(ceil(it.last + 1 - motion.place).toInt() - 1) }
        // It stood further up and is at its end now, as for a message from elsewhere: it went all of the way there, whatever it was asked. Not
        // where it was called there.
        val went = claude && wentOn && goesOn == false && !looksBack
        if (went && text.leapt == 1) text.turnRound()
        if (text.leapt == null) {
            if (lost != null) {
                met = now
                ownMoves = 0
            }
            lost = null
            strayed = null
            looksBack = false
        } else if (lost == null) {
            lost = now
            // Notches that came together can have taken another program no further than they go.
            span = if (claude) LEAP else ahead + view
            climbed = 0.0
            peak = 0.0
            sounding = Sounding.NONE
            strayed = strayed ?: now
            isAbove = false
            step = 0.0
            isNear = claude && if (text.leapt == 1) late != 1 else wheel.since(-1, now) > maxOf(0.5, wheel.patience * 2)
        } else {
            span = min(span * 1.5, grid.size * 3.0)
            if (change is ReelText.Change.Moved) {
                climbed += change.rows
                if (sounding == Sounding.ASKED) sounding = if (change.rows < 0) Sounding.BELOW else Sounding.NONE
                else if (sounding == Sounding.BELOW && climbed >= peak) sounding = if (climbed == peak) Sounding.TOP else Sounding.NONE
            } else if (change == ReelText.Change.Leapt) {
                climbed += view
                sounding = Sounding.NONE
            }
            peak = maxOf(peak, climbed)
        }
        if (tall != null) learns()
        if (went) {
            isNear = false
            isAbove = true
            span = grid.size * 3.0
        }
        if (text.leapt != null && (misses || looksBack)) span = min(span, sight)
    }

    /** The next frame of the display, [dt] after the last. False once the program's own screen can be shown in place of it. */
    fun frame(dt: Double, now: Double): Boolean {
        if (isDirty && isWhole()) take(now)
        if (!program.listens) return false
        // A glide is not cut short by a program that is late once. Text that stands where all of its rows are known can wait for it.
        val known = text.reach
        val stands = motion.phase == ReelMotion.Phase.LANDING && known.first <= motion.goal && motion.goal <= known.last
        val shown = text.place
        wheel.expire(now, if (isHeld) 1 else if (stands) null else 2, silent = isSilent(now) && heard < now - 0.3) { way -> if (way > 0) known.last > shown + 1 else known.first < shown - 1 }
        val more = goesOn
        if (more != null && (more || atBottom(now))) wheel.arrive(-1, !more)
        val before = motion.place
        val ran = motion.ran
        motion.step(dt, reach)
        if (motion.place != before) way = if (motion.place > before) -1 else 1
        // Not every frame has a touch of its own.
        pull += ((if (dt > 0) travelled / dt else 0.0) - pull) * -expm1(-dt * 30)
        travelled = 0.0
        if (guessed && more == true) {
            stays = false
            guessed = false
        }
        val isSeen = atBottom(now)
        val isThere = text.leapt == null && (ends(-1) || isSeen)
        if (isThere && (motion.wanted < text.place - 0.3 || motion.ran < 0 && ran == 0)) {
            guessed = !isSeen && (guessed || !stays)
            stays = true
        } else if (isHeld && pull > 0.5 && (!isThere || motion.wanted > text.place + 0.3)) stays = false
        if (now < (waits ?: Double.NEGATIVE_INFINITY)) {
            isStill = false
            return true
        }
        waits = null
        if (!drive(now)) return false
        val band = text.band
        // A late answer moves nothing that is shown where the program never gave one. Where nothing at all was heard since it was asked, it can be
        // on its way yet: a finger that comes down meanwhile has this text to hold.
        isStill = motion.rests(0.005) && (motion.goal == text.place.toDouble() || band == null) &&
            if (answered || trusted) wheel.settled(now) && wheel.quiet(now) else !wheel.waits
        if (isStill && (!answered && !trusted || !isSilent(now) || sinceAsked(now) >= 2.5)) return false
        if (band != null) {
            // Some screens of rows on either side, and all that a taller one had: they are come back over, and what a program shows after it leapt is
            // found among them.
            val top = band.first - motion.place
            val around = maxOf(band.count * 20.0, 600.0)
            text.keep(floor(top - around).toInt(), ceil(top + band.count + around).toInt())
        }
        return true
    }

    /** Between which places its rows are known now. */
    private val reach: ReelMotion.Ends
        get() {
            val known = text.reach
            val band = text.band
            return ReelMotion.Ends(
                known.last.toDouble(), known.first.toDouble(), (band?.count ?: text.grid.size).toDouble(), ends(1), ends(-1),
                firm = band != null && wheel.firm)
        }

    /** Whether the text has no more rows that way. A program that did not scroll at all, as far as is known, has none on either side. */
    private fun ends(way: Int) = wheel.ended == way || wheel.ended != 0 && !answered && !trusted

    /**
     * The program leapt over rows, as Claude Code does where a long message comes in sight. It comes back over them until those that it shows
     * follow the known ones: so no row of the text is missing, and each stands where it belongs. One that turns whole pages does not get there.
     *
     * Where the text stays at its end, the program goes there from wherever it leapt. Until then nothing of what it shows on its way is seen.
     */
    private fun bringBack(way: Int, now: Double): Boolean {
        val back = if (stays) -1 else -way
        // Those that were seen are above, and not found as far as they can be: then they are on the other side.
        val climbs = back > 0 && !looksBack
        val farthest = if (isNear) maxOf(60.0, view * 2.5) else if (climbs && !isAbove) 300.0 else Double.POSITIVE_INFINITY
        val isFar = !stays && !looksBack && climbed * back > farthest
        // As long as it goes, it is on its way: over a slow line that takes its time. Where nothing came at all since it was asked, that can be
        // the line, which stands still: then it is no end, and more would only come together with the rest.
        val since = lost ?: now
        val stood = now - maxOf(since, wheel.moved)
        val silent = isSilent(now) && stood < 6
        val isLong = now - (strayed ?: now) > 10
        val isOver = stood > maxOf(1.5, wheel.latency * 6) && !silent || isLong
        if (goesOn == true) doubts = false
        if (silent && heard < now - 1 && !isOver) return true
        if (doubts && atBottom(now)) {
            wheel.forget()
            text.alight(nearest(motion.place).toInt())
            lost = null
            strayed = null
            return true
        }
        val isEnd = if (back > 0) sounding == Sounding.TOP else atBottom(now)
        if (isOver || isFar || isEnd || ends(back) && !silent || !claude && leaps > 2) {
            if (claude && !looksBack && !stays && !isLong) {
                // It is not on that side: then it is on the other one.
                text.turnRound()
                lost = now
                heard = now
                looksBack = true
                isAbove = false
                sounding = Sounding.NONE
                wheel.anew()
            } else {
                wheel.forget()
                text.alight(nearest(motion.place).toInt())
                lost = null
                strayed = null
                looksBack = false
            }
            return true
        }
        if (back > 0 && silent && sounding == Sounding.NONE && stood > maxOf(0.4, wheel.patience * 1.5)) {
            sounding = Sounding.ASKED
            wheel.turn(-3, now)
            return send(-3)
        }
        // It can go too far: there its rows are known. Too little would take as long again.
        val need = back * span - if (now - heard > wheel.patience) wheel.owed else wheel.ahead
        if (need * back <= 0) return true
        // Over an even line it passes them at worst once, and is found on its way back. Over any other it goes one step at a time. From its end
        // it only goes up: there it never passes them, and a step is as long as they allow, in as many packets as that takes.
        val isEven = !isCareful && !looksBack
        if (wheel.settled(now)) step = sight
        else if (!isEven && (!isAbove || step < 1)) return true
        val isGentle = climbs && isNear
        val sent = wheel.ahead
        val notches = wheel.notches(
            if (isAbove && !isEven) back * min(abs(need), step) else need, view, now, exactly = false,
            if (isGentle) ReelWheel.Pace.GENTLE else ReelWheel.Pace.FULL,
            if (isEven && !isGentle && !isAbove) Double.POSITIVE_INFINITY else sight)
        step -= abs(wheel.ahead - sent)
        return notches == 0 || send(notches)
    }

    /** How far it can go at once without passing all of the known rows. */
    private val sight get() = maxOf(6.0, (if (isAbove) text.climb else text.sight) - 1.0)

    /** Answers come late, and not all of them: what the program was asked for is only known to be done once it stands. */
    private val isCareful get() = claude && (wheel.isSlow || misses)

    /** How many rows show the text at least. What Claude Code lays over the first and the last of them can come at any moment, and takes them away. */
    private val view get() = (text.area?.let { it.count - if (claude) 2 else 0 } ?: text.grid.size).toDouble()

    private fun sinceAsked(now: Double) = min(wheel.since(1, now), wheel.since(-1, now))

    /** Claude Code was asked for something since it was last heard. */
    private fun isSilent(now: Double) = claude && sinceAsked(now) < now - heard

    private fun drive(now: Double): Boolean {
        text.leapt?.let { return bringBack(it, now) }
        val there = text.place + wheel.ahead
        var need = 0.0
        var exactly = false
        if (!trusted && (if (isHeld) pulls else !answered)) {
            // A flick can be over before its first answer, or before a frame: it is given as whole as any drag.
            val owed = (hauled - given) / notch
            if (isMenu) {
                // It gets a notch for each row of the finger's.
                val notches = owed.toInt().coerceIn(-ReelWheel.MOST, ReelWheel.MOST)
                if (notches != 0) {
                    wheel.turn(notches, now)
                    return send(notches)
                }
            } else if (!wheel.waits && (first && abs(owed) >= 0.22 || isHeld && abs(owed) >= 1)) {
                // The first answer to a single notch tells how the program goes.
                need = if (owed < 0) -1.0 else 1.0
                wheel.anew()
            }
            if (need == 0.0) {
                // It does not scroll, as far as is known.
                if (!isHeld && !wheel.waits) motion.land(origin)
                return true
            }
        } else if (isHeld && pulls) {
            val gone = motion.wanted - origin
            if (abs(gone) < LEAST && !asks) return true
            // Where the finger rests, the program stays ahead that way.
            if (abs(pull) > 0.5) heading = pull else if (heading == 0.0) heading = gone
            val sign = if (heading < 0) -1 else 1
            val lead = min((text.band?.count ?: 12) * 0.8, abs(pull) * (wheel.latency + 0.08) + 2)
            need = motion.wanted + sign * lead - there
            // It is not called back for a finger that only rests.
            if (need * sign <= 0) return true
            // An end where only an answer was late is none: it is asked once more.
            if (wheel.ended == sign && !wheel.firm && abs(pull) > 0.5) wheel.anew()
        } else if (isHeld) {
            // A finger that only holds the text finds the program where it is shown, once it selects a word there.
            if (!answered) return true
            need = nearest(motion.place) - there
            exactly = true
            if (need == 0.0 || !wheel.settled(now)) return true
        } else {
            // Where the program stood before it went on by itself.
            val short = (motion.goal - (text.place - ownMoves)) * if (ownMoves < 0) 1 else -1
            // It is not given up as long as the program still comes: with rows that are known already the text is there long before it.
            val since = now - maxOf(released ?: now, met)
            val tooLate = since > 4 && (since > 12 || wheel.stood(now) > maxOf(1.5, wheel.patience * 2))
            if (tooLate && goesOn == true) stays = false
            // As long as its words can still come, nothing tells that it is at its end.
            val below = goesOn.takeIf { it == true || atBottom(now) }
            // A glide to an end that is not in sight yet goes there as any other, but it does not call the program back from rows that came
            // there meanwhile.
            val glides = isGliding && (below ?: (motion.goal < there))
            if (stays && !glides || ownMoves != 0 && short <= 3 && (goesOn != true || short >= -3) && !wheel.waits && !(claude && wheel.asks(1))) {
                // The text goes on with it, as with new output at its end. Where that is one row more, the program's own screen shows it at
                // once, and so it does if there is always another. Notches from before the finger came there can still take the program away:
                // the text stays where it was seen to end.
                val newest = text.reach.first
                val end = (if (below == false) text.place else newest).toDouble()
                motion.follow(end)
                if (isGliding) return true
                if (!stays || !(below ?: (text.place > newest))) {
                    // It can be called back yet by what the finger did before. An end that does not go on is come back to as any other.
                    if (ownMoves == 0 || wheel.since(1, now) < 0.6) return true
                    val since = follows ?: now.also { follows = it }
                    return abs(motion.place - end) > 1.05 && now - since < 0.4
                }
                // It was called back, or its end went on faster than it came there.
                need = -text.grid.size.toDouble()
            } else {
                // The way to the computer is too slow for all of it, or the program does not come there, whatever it was asked.
                if (tooLate) motion.land(there)
                need = motion.goal - there
            }
            exactly = true
            // The last of the way goes one answer at a time. Where the program went too far, a notch goes further than was thought: the next
            // ones tell how far once it stood still.
            if (need == 0.0 || wheel.waits(need) || abs(need) < 10 && !wheel.settled(now)) return true
            if (!isGliding && need * wheel.turned < 0 && !wheel.knows) return true
        }
        val lands = exactly && !isHeld
        var pace = ReelWheel.Pace.EVEN
        if (claude && leaps > 0 && !wheel.isProven) {
            // A notch can go further than was thought: a few tell, once the program stands still.
            if (!wheel.knows) return true
            pace = ReelWheel.Pace.FEW
        } else if (claude) {
            // Where the rows that lie between are known, no frame needs one of the last: it is found by what it says. But once it went too
            // far there, each has to follow the last.
            val known = text.reach
            val far = (if (need > 0) known.last else known.first) - there
            val sure = text.measured - there
            if (view >= 10 && abs(need) >= view && far * need > 0 && abs(far) >= view) {
                need = if (need > 0) min(need, far) else maxOf(need, far)
                pace = if (wheel.misled > 0) ReelWheel.Pace.EVEN else ReelWheel.Pace.FULL
            } else if (need > 0 && sure >= ReelWheel.STEP) {
                need = min(need, sure)
            } else if (need > 0) {
                // Above what it ever showed it goes so little at once that it does not leap.
                pace = ReelWheel.Pace.GENTLE
            }
        }
        // Over rows that are known it goes one step at a time, where some of what it is asked can come together.
        if (exactly && pace == ReelWheel.Pace.FULL && isCareful && !wheel.settled(now)) return true
        val notches = wheel.notches(need, view, now, exactly, pace)
        if (notches != 0) stayed = text.reach.let { (if (need > 0) it.last else it.first) - there }.let { it * need > 0 && abs(it) >= abs(need) }
        if (notches == 0) {
            // A glide runs into the end of the text by itself.
            val runs = isGliding && wheel.ended != 0
            if (lands && !runs && wheel.settled(now) && !wheel.rests(now, pace)) {
                val one = if (abs(need) >= 1) wheel.tries(need, now) else 0
                if (one != 0) return send(one)
                motion.land(text.place.toDouble())
            }
            return true
        }
        if (exactly && !lands) {
            landings++
            if (landings > 6) return true
        }
        return send(notches)
    }

    private fun send(notches: Int): Boolean {
        if (!program.turn(notches)) return false
        if (!trusted) {
            given += notches * notch
            first = false
        }
        ownMoves = 0
        asks = true
        return true
    }

    private companion object {
        /** Claude Code leaps some forty to a hundred and sixty rows. */
        const val LEAP = 50.0

        /** So many rows are a flick or two. */
        const val ENOUGH = 100

        /** A finger that went less than this, in rows, only holds the text. */
        const val LEAST = 0.15
        /** What sends for longer than this, in seconds, without an end to its frame never ends one. */
        const val FRAME = 1.0
    }
}
