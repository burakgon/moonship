package com.bgnresearch.moonship.terminal

/** Handles never leave the main-thread owners. No borrowed Rust span crosses JNI. */
internal object NativeTerminal {
    init { System.loadLibrary("moonship_terminal") }

    external fun create(columns: Int, rows: Int, history: Int): Long
    external fun free(viewer: Long)
    external fun number(viewer: Long, first: Long)
    external fun feed(viewer: Long, data: ByteArray)
    external fun resize(viewer: Long, columns: Int, rows: Int)
    external fun first(viewer: Long): Long
    external fun start(viewer: Long): Long
    external fun sync(viewer: Long): Boolean
    external fun alt(viewer: Long): Boolean
    external fun tracksMouse(viewer: Long): Boolean
    external fun replies(viewer: Long): ByteArray?
    external fun clipboard(viewer: Long): ByteArray?
    external fun text(viewer: Long): ByteArray
    external fun transcript(viewer: Long): ByteArray
    external fun copy(viewer: Long, row: Int, col: Int, endRow: Int, endCol: Int): ByteArray
    external fun link(viewer: Long, row: Int, col: Int, older: Long, newer: Long): ByteArray
    external fun key(viewer: Long, code: Int, modifiers: Int, text: ByteArray, action: Int): ByteArray
    external fun paste(viewer: Long, text: ByteArray): ByteArray
    external fun mouse(viewer: Long, event: Int, col: Int, row: Int, x: Int, y: Int, modifiers: Int): ByteArray
    external fun prompt(viewer: Long, from: Long, forward: Boolean): Long
    external fun restorePrompts(viewer: Long, previous: Long)
    external fun clearPrompts(viewer: Long)
    external fun clearHistory(viewer: Long)
    external fun viewport(viewer: Long, top: Long): ByteArray
    external fun copyText(viewer: Long, row: Long, col: Int, endRow: Long, endCol: Int, shape: Int): ByteArray
    external fun motion(viewer: Long, row: Long, col: Int, tag: Int, times: Int, text: ByteArray, result: LongArray)
    external fun findStart(viewer: Long, query: ByteArray, row: Long, col: Int, backwards: Boolean, copying: Boolean): Long
    external fun findStep(viewer: Long, finder: Long, result: LongArray): Boolean
    external fun findFree(finder: Long)
    external fun frame(viewer: Long, header: LongArray, runs: IntArray, chars: CharArray, images: LongArray): Boolean
    external fun image(viewer: Long, serial: Long, sample: Int): ByteArray?
    external fun sprite(code: Int, width: Int, height: Int, stroke: Int, bytes: ByteArray): Boolean
}
