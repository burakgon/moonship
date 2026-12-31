package com.bgnresearch.moonship

import android.view.KeyEvent
import android.view.View
import android.view.inputmethod.EditorInfo
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** What the keyboards of this phone do with a device: each of Android's own ways to change a text is told to one that has only keys. */
@RunWith(AndroidJUnit4::class)
class DeviceFieldTest {
    /** A device: it takes keys and letters as a text field there does. */
    private class There : DeviceHand {
        var text = ""
        var at = 0
        val struck = mutableListOf<Pair<Int, List<Int>>>()

        override fun type(text: String) {
            this.text = this.text.substring(0, at) + text + this.text.substring(at)
            at += text.length
        }
        private fun next(by: Int): Int {
            var to = at + by
            while (!DeviceTyped.parts(text, to)) to += by
            return to
        }
        override fun keys(usage: Int, with: List<Int>) {
            when (usage) {
                DeviceKey.LEFT -> if (at > 0) at = next(-1)
                DeviceKey.RIGHT -> if (at < text.length) at = next(1)
                DeviceKey.DELETE -> if (at > 0) next(-1).let { text = text.removeRange(it, at); at = it }
                DeviceKey.DELETE_AFTER -> if (at < text.length) text = text.removeRange(at, next(1))
                DeviceKey.RETURN -> type("\n")
                DeviceKey.TAB -> type("\t")
            }
        }
        override fun strike(usage: Int, with: List<Int>) { struck += usage to with }
        override fun paste(text: String?) {}
        override fun takesCopied() {}
        override val command = DeviceKey.COMMAND
    }

    private fun writes(before: String = "", block: DeviceField.(There) -> Unit) = InstrumentationRegistry.getInstrumentation().run {
        runOnMainSync {
            val there = There().apply { type(before) }
            DeviceField(View(targetContext), there) { false }.block(there)
        }
    }

    @Test fun aWordIsThereWhileItIsWrittenAndChangedAsItIsChanged() = writes("Dear ") { there ->
        for (one in listOf("h", "he", "hey")) setComposingText(one, 1)
        assertEquals("Dear hey", there.text)
        finishComposingText()
        // A suggestion that is pressed after the word was done takes its place.
        beginBatchEdit()
        setComposingRegion(1, 4)
        commitText("they ", 1)
        endBatchEdit()
        assertEquals("Dear they ", there.text)
        deleteSurroundingText(1, 0)
        setComposingRegion(1, 5)
        setComposingText("the", 1)
        assertEquals("the word is taken up again", "Dear the", there.text)
        assertEquals(there.text.length, there.at)
    }

    @Test fun whatStoodThereBeforeIsTakenBackByTheSameKey() = writes("abc") { there ->
        assertTrue("there is always something to take back", getTextBeforeCursor(1, 0)!!.isNotEmpty())
        deleteSurroundingText(1, 0)
        assertEquals("ab", there.text)
        commitText("x", 1)
        deleteSurroundingText(2, 0)
        assertEquals("a", there.text)
        deleteSurroundingTextInCodePoints(1, 0)
        assertEquals("", there.text)
    }

    @Test fun aPictureGoesWithOneKey() = writes { there ->
        commitText("a", 1)
        commitText("\uD83D\uDC4D\uD83C\uDFFD", 1)
        deleteSurroundingTextInCodePoints(2, 0)
        assertEquals("a", there.text)
    }

    @Test fun theCursorOfTheKeyboardIsThatOfTheDevice() = writes { there ->
        commitText("one three", 1)
        setSelection(5, 5)
        assertEquals(4, there.at)
        commitText("two ", 1)
        assertEquals("one two three", there.text)
        assertEquals(8, there.at)
        // To the left of all that it knows is only what the device has.
        setSelection(1, 1)
        setSelection(0, 0)
        assertEquals(0, there.at)
    }

    @Test fun aNewLineBeginsAnew() = writes { there ->
        commitText("one", 1)
        commitText("\n", 1)
        assertEquals("one\n", there.text)
        commitText("two", 1)
        assertEquals("one\ntwo", there.text)
        performEditorAction(EditorInfo.IME_ACTION_DONE)
        assertEquals(listOf(DeviceKey.RETURN to emptyList<Int>()), there.struck)
    }

    @Test fun anotherHandAtTheDeviceIsNotUndone() = writes { there ->
        setComposingText("one", 1)
        there.text = "two"
        there.at = 0
        forgets()
        commitText("x", 1)
        assertEquals("xtwo", there.text)
    }

    @Test fun aLongTextIsWrittenWhole() = writes { there ->
        val words = (1..200).joinToString("") { "word$it " }
        for (one in words.split(" ").filter(String::isNotEmpty)) {
            setComposingText(one, 1)
            commitText("$one ", 1)
        }
        assertEquals(words, there.text)
    }

    @Test fun aKeyThatSaysSomethingTypesIt() = writes { there ->
        val now = android.os.SystemClock.uptimeMillis()
        sendKeyEvent(KeyEvent(now, now, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_7, 0))
        sendKeyEvent(KeyEvent(now, now, KeyEvent.ACTION_UP, KeyEvent.KEYCODE_7, 0))
        assertEquals("7", there.text)
        performContextMenuAction(android.R.id.selectAll)
        assertEquals(listOf(4 to listOf(DeviceKey.COMMAND)), there.struck)
    }
}
