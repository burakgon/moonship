package com.bgnresearch.moonship

import androidx.annotation.StringRes
import com.bgnresearch.moonship.bridge.Device
import com.bgnresearch.moonship.bridge.VideoQuality
import com.bgnresearch.moonship.kit.MenuGroup
import com.bgnresearch.moonship.kit.MenuRows
import org.json.JSONObject

/** All that a device can do, in the words of the window's own menu. [pasted]: what was copied on this phone. [logs] opens what it writes of itself. */
internal fun MenuRows.device(model: DevicesModel, device: Device, pasted: () -> String?, logs: () -> Unit) {
    val ios = device.system == Device.System.Ios
    // A watch is not turned, and has none of what else a phone has.
    val watch = device.form == Device.Form.Watch
    if (device.state == Device.State.On) {
        group {
            item(t(R.string.paste), G.ClipboardPaste, "device-menu-paste") { model.paste(pasted()) }
            item(t(R.string.dev_link_way), G.Link, "device-link") { model.asked = DeviceAsk(DeviceAsk.Kind.Link, device) }
            item(t(R.string.dev_apps_way), G.LayoutGrid, "device-apps-way") { model.opened = DeviceSheet.Apps(device.id) }
            item(t(R.string.dev_install_way), G.Download, "device-install") { model.asked = DeviceAsk(DeviceAsk.Kind.Install, device) }
            if (!ios) item(t(R.string.dev_push_way), G.Bell, "device-push") { model.asked = DeviceAsk(DeviceAsk.Kind.Push(null, device.name), device) }
        }
        group {
            item(t(R.string.page_picture), G.Share2, "device-picture", onClick = model::sharePicture)
            item(t(R.string.dev_picture_copy), G.Copy, "device-picture-copy", onClick = model::copyPicture)
            if (model.film != null) item(t(R.string.dev_record_end), G.CircleStop, "device-record", onClick = model::finishFilm)
            else item(t(R.string.dev_record), G.Video, "device-record", onClick = model::startFilm)
            item(t(R.string.dev_logs), G.SquareTerminal, "device-logs", onClick = logs)
        }
        group {
            if (!watch) {
                more(t(R.string.dev_press), G.Pointer, "device-presses") { presses(model, device, ios) }
                more(t(R.string.dev_display), G.Sun, "device-display") { display(model, ios) }
            }
            more(t(R.string.dev_location), G.Compass, "device-location") { places(model, device) }
            if (!watch) {
                more(t(if (ios) R.string.dev_face else R.string.dev_finger), if (ios) G.ScanLine else G.FingerprintPattern, "device-face") {
                    group {
                        item(t(if (ios) R.string.dev_face_known else R.string.dev_finger_known), G.Check) { model.does("face", device.id, JSONObject().put("fits", "yes")) }
                        item(t(if (ios) R.string.dev_face_other else R.string.dev_finger_other), G.X) { model.does("face", device.id, JSONObject().put("fits", "no")) }
                    }
                }
                turns(t(R.string.dev_keys), "keyboard", model, G.Keyboard)
            }
            item(t(R.string.dev_memory), G.TriangleExclamationPoint, "device-memory") { model.does("memory", device.id, then = t(R.string.dev_memory_told)) }
        }
        group {
            more(t(R.string.dev_quality), G.Gauge, "device-quality", note = t(model.quality.words)) {
                group { for (one in VideoQuality.entries) item(t(one.words), tag = "device-quality-${one.name}", chosen = model.quality == one) { model.turnsQuality(one) } }
            }
        }
    }
    deviceEnds(model, device)
}

/** How a device begins and ends, and what empties it. */
internal fun MenuRows.deviceEnds(model: DevicesModel, device: Device) = group {
    if (device.state == Device.State.Off) item(t(R.string.new_work_start), G.Play, "device-menu-start", enabled = device.broken == null) { model.show(device.id) }
    else {
        item(t(R.string.dev_restart), G.RefreshCw, "device-restart") { model.does("restart", device.id) }
        item(t(R.string.dev_shut_down), G.Power, "device-stop") { model.does("stop", device.id) }
    }
    item(t(if (device.system == Device.System.Ios) R.string.dev_erase_ios else R.string.dev_erase_android), G.Trash, "device-erase", danger = true) {
        model.grave = DeviceGrave.Erase(device)
    }
}

private val VideoQuality.words get() = when (this) {
    VideoQuality.Adaptive -> R.string.live_adaptive
    VideoQuality.Sharp -> R.string.live_sharp
    VideoQuality.LowData -> R.string.live_low_data
}

/** What is on or off there, as far as the device has said. */
private fun MenuGroup.turns(words: String, what: String, model: DevicesModel, icon: G? = null) =
    item(words, icon, "device-$what", chosen = model.isOn(what)) { model.sets(what, !model.isOn(what)) }

private fun MenuRows.presses(model: DevicesModel, device: Device, ios: Boolean) {
    group {
        item(t(if (ios) R.string.dev_switcher else R.string.dev_recent_apps), G.GalleryVerticalEnd) { model.press("switcher") }
        item(t(R.string.dev_lock), G.LockKeyhole) { model.press("lock") }
        item(t(R.string.dev_volume_up), G.Volume2) { model.press("volumeup") }
        item(t(R.string.dev_volume_down), G.VolumeX) { model.press("volumedown") }
    }
    group {
        item(t(R.string.dev_rotate_left), G.RotateCcw) { model.turn("left") }
        item(t(R.string.dev_rotate_right), G.RotateCw) { model.turn("right") }
        item(t(R.string.dev_shake), G.Zap) { model.does("shake", device.id) }
    }
}

private fun MenuRows.display(model: DevicesModel, ios: Boolean) {
    group(t(R.string.dev_appearance)) {
        for ((name, value) in listOf(R.string.theme_light to "light", R.string.theme_dark to "dark")) {
            item(t(name), tag = "device-appearance-$value", chosen = model.setting("appearance") == value) { model.sets("appearance", value) }
        }
    }
    group {
        val sizes = if (ios) DeviceChoices.sizes else DeviceChoices.androidSizes
        val size = model.setting("text")
        more(t(R.string.text_size), note = sizes.firstOrNull { it.value == size }?.let { t(it.name) }, tag = "device-text") {
            group { for (one in sizes) item(t(one.name), chosen = one.value == size) { model.sets("text", one.value) } }
        }
        if (ios) turns(t(R.string.dev_contrast), "contrast", model) else {
            turns(t(R.string.dev_contrast_text), "contrast", model)
            turns(t(R.string.dev_bold), "bold", model)
            turns(t(R.string.dev_still), "motion", model)
            turns(t(R.string.dev_slow), "slow", model)
            turns(t(R.string.dev_touches), "touches", model)
            turns(t(R.string.dev_bounds), "layout", model)
            turns(t(R.string.dev_airplane), "airplane", model)
        }
    }
    group { turns(t(R.string.dev_clock), "clock", model) }
}

private fun MenuRows.places(model: DevicesModel, device: Device) {
    group {
        for (place in DeviceChoices.places) item(t(place.name)) {
            model.does("location", device.id, JSONObject().put("north", place.north).put("east", place.east), then = t(R.string.dev_location_set))
        }
    }
    group {
        item(t(R.string.dev_place_way), G.Crosshair, "device-place") { model.asked = DeviceAsk(DeviceAsk.Kind.Place, device) }
        item(t(R.string.dev_place_own), G.RotateCcw) { model.does("location", device.id) }
    }
}

/** What the menus offer to choose from, as the window's have it (`crates/moonship/src/app/window/devices/menus.rs`). */
internal object DeviceChoices {
    class Choice(@param:StringRes val name: Int, val value: String)
    class Place(@param:StringRes val name: Int, val north: Double, val east: Double)

    val places = listOf(
        Place(R.string.dev_istanbul, 41.0082, 28.9784), Place(R.string.dev_london, 51.5074, -0.1278), Place(R.string.dev_berlin, 52.52, 13.405),
        Place(R.string.dev_new_york, 40.7128, -74.006), Place(R.string.dev_san_francisco, 37.7749, -122.4194), Place(R.string.dev_tokyo, 35.6762, 139.6503),
        Place(R.string.dev_sydney, -33.8688, 151.2093),
    )

    val sizes = listOf(
        Choice(R.string.dev_small, "small"), Choice(R.string.dev_medium, "medium"), Choice(R.string.dev_large, "large"), Choice(R.string.dev_extra, "extra-large"),
        Choice(R.string.dev_extra_two, "extra-extra-large"), Choice(R.string.dev_extra_three, "extra-extra-extra-large"), Choice(R.string.dev_access_medium, "accessibility-medium"),
        Choice(R.string.dev_access_extra, "accessibility-extra-large"), Choice(R.string.dev_largest, "accessibility-extra-extra-extra-large"),
    )

    /** Of these an Android has one step each. */
    val androidSizes = listOf(
        Choice(R.string.dev_small, "small"), Choice(R.string.new_tab_default, "large"), Choice(R.string.dev_large, "extra-large"), Choice(R.string.reading_larger, "extra-extra-large"),
        Choice(R.string.dev_very_large, "extra-extra-extra-large"), Choice(R.string.dev_huge, "accessibility-extra-large"),
        Choice(R.string.dev_largest, "accessibility-extra-extra-extra-large"),
    )

    fun permissions(system: Device.System) = if (system == Device.System.Ios) listOf(
        Choice(R.string.dev_may_photos, "photos"), Choice(R.string.dev_may_photos_add, "photos-add"), Choice(R.string.dev_may_microphone, "microphone"),
        Choice(R.string.dev_may_location, "location"), Choice(R.string.dev_may_location_always, "location-always"), Choice(R.string.dev_may_contacts, "contacts"),
        Choice(R.string.dev_may_calendar, "calendar"), Choice(R.string.dev_may_reminders, "reminders"), Choice(R.string.dev_may_motion, "motion"),
    ) else listOf(
        Choice(R.string.alerts, "notifications"), Choice(R.string.dev_may_camera, "camera"), Choice(R.string.dev_may_microphone, "microphone"),
        Choice(R.string.dev_may_location, "location"), Choice(R.string.dev_may_location_always, "location-always"), Choice(R.string.dev_may_media, "photos"),
        Choice(R.string.dev_may_contacts, "contacts"), Choice(R.string.dev_may_calendar, "calendar"), Choice(R.string.dev_may_phone, "phone"),
    )
}
