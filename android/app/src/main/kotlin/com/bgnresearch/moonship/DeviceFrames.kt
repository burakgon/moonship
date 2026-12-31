package com.bgnresearch.moonship

import kotlin.math.max
import kotlin.math.min

/** Where the parts of a device's page stand, in dp: its picture has all the room that is left of the buttons, which never lie on it. A phone on its side has them
 * beside it, and one that is folded a little has the picture on the half that stands, with the buttons on the half that lies. */
internal data class DeviceFrames(val picture: LiveRegion, val foot: LiveRegion, /** The buttons stand below each other. */ val aside: Boolean) {
    companion object {
        /** How wide the buttons are where they stand below each other. */
        const val COLUMN = 84f
        /** What a half has to have for a picture, or for the buttons. */
        private const val WIDE = 228f
        private const val HIGH = 170f

        /** Whether they do in a room of this size. */
        fun aside(width: Float, height: Float) = height < 460 && width > height * 1.2f

        /** Whether [hinge] divides the page into two halves that both are of use. */
        fun halved(width: Float, height: Float, hinge: Fold?) = hinge != null && hinge.start > 0 && hinge.end >= hinge.start && if (hinge.vertical) {
            hinge.start >= WIDE && width - hinge.end >= WIDE && height >= HIGH
        } else {
            hinge.start >= HIGH && height - hinge.end >= HIGH && width >= WIDE
        }

        /** [foot]: how high the buttons are, or all that is said over them. */
        fun of(width: Float, height: Float, foot: Float, hinge: Fold? = null): DeviceFrames {
            if (hinge != null && halved(width, height, hinge)) {
                if (hinge.vertical) {
                    val room = width - hinge.end
                    return DeviceFrames(LiveRegion(0f, 0f, hinge.start, height), LiveRegion(hinge.end, max(0f, height - foot), room, min(foot, height)), false)
                }
                val room = height - hinge.end
                return DeviceFrames(LiveRegion(0f, 0f, width, hinge.start), LiveRegion(0f, hinge.end + max(0f, (room - foot) / 2), width, min(foot, room)), false)
            }
            if (aside(width, height)) {
                val column = min(COLUMN, width)
                return DeviceFrames(LiveRegion(0f, 0f, width - column, height), LiveRegion(width - column, max(0f, (height - foot) / 2), column, min(foot, height)), true)
            }
            val low = min(foot, height)
            return DeviceFrames(LiveRegion(0f, 0f, width, height - low), LiveRegion(0f, height - low, width, low), false)
        }

        /** How far a picture goes up over a keyboard: so far that the place that was touched last is seen, with a line of text under it. All in one measure:
         * [height] of the page, how much of it is [covered], where the device [ends], and the [place] that was touched. */
        fun lift(height: Float, covered: Float, ends: Float, place: Float, line: Float, gap: Float): Float {
            if (covered <= 0) return 0f
            val free = height - covered
            return min(max(0f, ends - free + gap), max(0f, place + line - free))
        }
    }
}
