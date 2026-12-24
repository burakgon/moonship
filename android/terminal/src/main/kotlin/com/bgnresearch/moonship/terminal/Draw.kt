package com.bgnresearch.moonship.terminal

/** What lays out diagrams and formulas: `draw/`, a library of its own beside the engine. It is loaded as the first one is asked for, and what fails in it ends no
 * Terminal. */
object Draw {
    private val loaded by lazy { try { System.loadLibrary("moonship_drawing"); true } catch (_: UnsatisfiedLinkError) { false } }

    /** What it answers to one asking, both of them JSON; none where it could not. A diagram may take it two seconds, on the thread this is called on. */
    fun answer(asked: ByteArray): ByteArray? = if (loaded) draw(asked) else null

    private external fun draw(asked: ByteArray): ByteArray?
}
