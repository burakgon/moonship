package com.bgnresearch.moonship

import android.os.ParcelFileDescriptor
import androidx.test.platform.app.InstrumentationRegistry

/** What the window that is in front said of the keyboard as it came there, by the system's own account ("STATE_VISIBLE|ADJUST_NOTHING"). The
 * system asks a window then and at no other time, so what it says later tells nothing. Null where the system does not tell it. */
internal fun saidOfKeyboard(): String? {
    val automation = InstrumentationRegistry.getInstrumentation().uiAutomation
    val told = ParcelFileDescriptor.AutoCloseInputStream(automation.executeShellCommand("dumpsys input_method")).bufferedReader().use { it.readText() }
    return Regex("ocusedWindowSoftInputMode=(\\S+)").find(told)?.groupValues?.get(1)
}
