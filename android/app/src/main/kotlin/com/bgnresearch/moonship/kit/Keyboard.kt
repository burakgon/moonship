package com.bgnresearch.moonship.kit

import android.os.SystemClock
import android.text.InputType
import android.view.inputmethod.BaseInputConnection
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.node.ModifierNodeElement
import androidx.compose.ui.platform.InspectorInfo
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.PlatformTextInputModifierNode
import androidx.compose.ui.platform.SoftwareKeyboardController
import androidx.compose.ui.platform.WindowInfo
import androidx.compose.ui.platform.establishTextInputSession
import androidx.compose.ui.text.TextRange
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import java.util.WeakHashMap
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch

/** [field] takes the keyboard as it comes, where it [asks] for it. Where the app is made anew around it (a fold, a turn, another text
 * size) it has the keyboard again if it had it then, with the same words chosen, and if the person had put it away it stays away. A field
 * where the keyboard does not come with the focus just now ([shows]) has only that again. */
@Composable
internal fun Modifier.keepsFocus(field: TextFieldState, asks: Boolean, focus: FocusRequester, shows: Boolean = true, told: (Boolean) -> Unit = {}): Modifier {
    val before = remember(field) { gone.remove(field) }
    val held = remember(field) { Held(before?.keyboard ?: asks) }
    val keyboard = fieldKeyboard()
    val with by rememberUpdatedState(shows)
    PutAway(held)
    LaunchedEffect(field, focus) {
        if (!held.comes) return@LaunchedEffect
        held.comes = false
        // Only where the caret stands as the going focus left it: else the page has chosen since.
        if (before != null && field.selection == TextRange(before.chosen.max)) field.edit { selection = before.chosen }
        if (with) keyboard.to(focus) else focus.requestFocus()
    }
    // The window stops before its page is taken down: then the focus goes, and with the focus what was chosen.
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) { gone[field] = Gone(held.comes || held.has && !(with && held.putAway), field.selection) }
    LifecycleEventEffect(Lifecycle.Event.ON_START) { gone.remove(field) }
    return focusRequester(focus).then(StandInElement(focus)).onFocusChanged {
        held.has = it.isFocused
        told(it.isFocused)
    }
}

/** How a field was when its window stopped: whether it had the keyboard, and what was chosen in it. */
private class Gone(val keyboard: Boolean, val chosen: TextRange)

/** The fields whose window stopped, by themselves and not by their place in it: on the unfolded phone a page lies elsewhere. */
private val gone = WeakHashMap<TextFieldState, Gone>()

/** What a field on the screen knows of its keyboard: whether it is still to ask for it, for the window can go once more before that; whether
 * it [has] the focus; and since when its keyboard is away while it had. */
private class Held(var comes: Boolean) {
    var has by mutableStateOf(false)
    var since = 0L
    /** Android takes the keyboard by itself a moment before a window goes. Then nobody has put it away. */
    val putAway get() = since > 0 && SystemClock.uptimeMillis() - since > 600
}

/** Sees when the keyboard is put away under a field that keeps the focus. A window that is no longer in front lost it with that, and a
 * keyboard on the table never shows one on the screen. */
@Composable
private fun PutAway(held: Held) {
    val density = LocalDensity.current
    val window = LocalWindowInfo.current
    val keys = WindowInsets.ime
    LaunchedEffect(held) {
        var seen = false
        snapshotFlow { Triple(held.has, window.isWindowFocused, keys.getBottom(density) > 0) }.collect { (has, front, up) ->
            if (up || !has) held.since = 0 else if (seen && front) held.since = SystemClock.uptimeMillis()
            seen = has && front && up
        }
    }
}

/** The one way to the keyboard: for a field that comes, or is made anew, and for whoever wants a field written in. */
@Composable
internal fun fieldKeyboard(): FieldKeyboard {
    val window = LocalWindowInfo.current
    val keyboard = LocalSoftwareKeyboardController.current
    return remember(window, keyboard) { FieldKeyboard(window, keyboard) }
}

internal class FieldKeyboard(private val window: WindowInfo, private val keyboard: SoftwareKeyboardController?) {
    /** Gives the field of [focus] the focus and the keyboard. The window may still be on its way to the front: after a fold, or where a menu that asked is
     * on its way out. */
    suspend fun to(focus: FocusRequester) {
        focus.requestFocus()
        if (!window.isWindowFocused) {
            val standIn = fields[focus]?.stand()
            try { snapshotFlow { window.isWindowFocused }.first { it } } finally { standIn?.goes() }
        }
        // It can have had the focus all along, and only its keyboard was put away.
        keyboard?.show()
    }
}

/** Stands in for a field until its window is in front. Only then does a field tell the system that it is written in, and that is too late: from a
 * window that comes to the front with nothing to write in the system takes the keyboard, and the order can reach the app after the field asked
 * for it. Then there is a caret and nothing to type with. So the system hears of it before, and leaves the keyboard where it is. */
private class StandIn(private var focus: FocusRequester) : Modifier.Node(), PlatformTextInputModifierNode {
    private var job: Job? = null

    override fun onAttach() { fields[focus] = this }
    override fun onDetach() { if (fields[focus] === this) fields.remove(focus) }
    fun of(other: FocusRequester) {
        onDetach()
        focus = other
        if (isAttached) onAttach()
    }

    fun stand(): StandIn {
        job?.cancel()
        job = coroutineScope.launch {
            establishTextInputSession {
                startInputMethod { info ->
                    info.inputType = InputType.TYPE_CLASS_TEXT
                    BaseInputConnection(view, true)
                }
            }
        }
        return this
    }

    /** The field takes its place by itself. One that lost the focus meanwhile does not: then this ends too. With a page that closed before its
     * window came to the front it has ended already. */
    fun goes() {
        if (!isAttached) return
        val now = job
        coroutineScope.launch {
            delay(300)
            now?.cancel()
        }
    }
}

private data class StandInElement(val focus: FocusRequester) : ModifierNodeElement<StandIn>() {
    override fun create() = StandIn(focus)
    override fun update(node: StandIn) = node.of(focus)
    override fun InspectorInfo.inspectableProperties() { name = "standIn" }
}

/** Who stands in for the field of a requester, while it is on the screen. */
private val fields = HashMap<FocusRequester, StandIn>()
