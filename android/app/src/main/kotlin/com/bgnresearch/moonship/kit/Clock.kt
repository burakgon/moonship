package com.bgnresearch.moonship.kit

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.DatePicker
import androidx.compose.material3.DatePickerDefaults
import androidx.compose.material3.DatePickerDialog
import androidx.compose.material3.DisplayMode
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.TimeInput
import androidx.compose.material3.TimePicker
import androidx.compose.material3.TimePickerDialog
import androidx.compose.material3.TimePickerLayoutType
import androidx.compose.material3.rememberDatePickerState
import androidx.compose.material3.rememberTimePickerState
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.R
import com.bgnresearch.moonship.ink
import com.bgnresearch.moonship.t
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneOffset

/** Asks for a time of day, its hours from 0 to 23 as Moonship writes them everywhere. It is set on a dial where the window has room for the whole question, which stands beside
 * the hour in a window that lies, and else typed in two fields. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun AskTime(title: String, hour: Int, minute: Int, dismiss: () -> Unit, tag: String = "time", done: String = t(R.string.ok), set: (hour: Int, minute: Int) -> Unit) {
    val state = rememberTimePickerState(hour, minute, is24Hour = true)
    val (wide, high) = window()
    val lies = wide > high
    val dial = if (lies) wide >= 560.dp && high >= 380.dp + 24.dp.grown() else high >= 500.dp + 112.dp.grown()
    TimePickerDialog(dismiss, confirmButton = {
        DialogAnswer(done, "$tag-done") {
            dismiss()
            set(state.hour, state.minute)
        }
    }, title = { NameText(title, Modifier.padding(bottom = 20.dp), style = Type.title) }, dismissButton = { DialogAnswer(t(R.string.cancel), "$tag-cancel", onClick = dismiss) },
        containerColor = ink.layer) {
        Box { if (dial) TimePicker(state, layoutType = if (lies) TimePickerLayoutType.Horizontal else TimePickerLayoutType.Vertical) else TimeInput(state) }
    }
}

/** Asks for a day, on a calendar where the window has room for one, else in a field. Each can be changed for the other. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun AskDay(day: LocalDate?, dismiss: () -> Unit, tag: String = "day", done: String = t(R.string.ok), set: (LocalDate) -> Unit) {
    // A picker counts its days in UTC.
    val state = rememberDatePickerState(initialSelectedDateMillis = day?.atStartOfDay(ZoneOffset.UTC)?.toInstant()?.toEpochMilli(),
        initialDisplayMode = if (window().second < 600.dp) DisplayMode.Input else DisplayMode.Picker)
    val chosen = state.selectedDateMillis?.let { Instant.ofEpochMilli(it).atZone(ZoneOffset.UTC).toLocalDate() }
    val colors = DatePickerDefaults.colors(containerColor = ink.layer)
    DatePickerDialog(dismiss, confirmButton = {
        DialogAnswer(done, "$tag-done", enabled = chosen != null) {
            dismiss()
            if (chosen != null) set(chosen)
        }
    }, dismissButton = { DialogAnswer(t(R.string.cancel), "$tag-cancel", onClick = dismiss) }, colors = colors) {
        DatePicker(state, Modifier.scrolls(fade = 0.dp), colors = colors)
    }
}

@Composable
private fun window(): Pair<Dp, Dp> {
    val size = LocalWindowInfo.current.containerSize
    return with(LocalDensity.current) { size.width.toDp() to size.height.toDp() }
}
