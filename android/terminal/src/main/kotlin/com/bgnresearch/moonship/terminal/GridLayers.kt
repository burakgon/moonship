package com.bgnresearch.moonship.terminal

import android.graphics.Canvas
import android.graphics.RenderNode
import android.os.Build
import androidx.annotation.RequiresApi

/** Reposition immutable history pages at vsync without shaping their text again. */
internal class GridLayers {
    private var nodes: Nodes? = null

    fun draw(
        canvas: Canvas, painter: GridPainter, screen: TerminalScreen, frame: TerminalFrame,
        blink: Boolean, snapshot: Boolean,
    ) {
        if (Build.VERSION.SDK_INT >= 29 && canvas.isHardwareAccelerated && snapshot &&
            frame.imageCount == 0 && !frame.hasBlink && frame.columns * frame.rows <= 65536
        ) {
            val cache = nodes ?: Nodes().also { nodes = it }
            cache.draw(canvas, painter, screen, frame)
        } else painter.drawGrid(canvas, screen, frame, blink)
    }

    fun clear() {
        if (Build.VERSION.SDK_INT >= 29) nodes?.clear()
        nodes = null
    }

    @RequiresApi(29)
    private class Nodes {
        private val cache = LinkedHashMap<TerminalFrame, RenderNode>(4, 0.75f, true)
        fun draw(canvas: Canvas, painter: GridPainter, screen: TerminalScreen, frame: TerminalFrame) {
            val node = cache.getOrPut(frame) {
                if (cache.size >= 3) cache.remove(cache.keys.first())?.discardDisplayList()
                RenderNode("Moonship scrollback").apply {
                    setPosition(0, 0, frame.columns * painter.cellWidth, frame.rows * painter.cellHeight)
                }
            }
            if (!node.hasDisplayList()) {
                val recording = node.beginRecording()
                try {
                    painter.drawGrid(recording, screen, frame, true)
                } finally {
                    node.endRecording()
                }
            }
            canvas.drawRenderNode(node)
        }
        fun clear() {
            cache.values.forEach { it.discardDisplayList() }
            cache.clear()
        }
    }
}
