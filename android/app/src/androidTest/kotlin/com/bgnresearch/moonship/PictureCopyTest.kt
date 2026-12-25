package com.bgnresearch.moonship

import android.content.ClipData
import android.content.ClipboardManager
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import androidx.activity.ComponentActivity
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.test.junit4.v2.createAndroidComposeRule
import androidx.compose.ui.test.longClick
import androidx.compose.ui.test.onAllNodesWithTag
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.pinch
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertArrayEquals
import org.junit.Rule
import org.junit.Test
import java.io.File

/** A picture seen large goes on the clipboard by its button and by a finger held on it, as the file it is, for any app to paste; and two fingers bring it
 * closer. */
class PictureCopyTest {
    @get:Rule val ui = createAndroidComposeRule<ComponentActivity>()

    @Test fun aPictureIsCopiedAsTheFileItIs() {
        val context = ui.activity
        val drawn = Bitmap.createBitmap(640, 400, Bitmap.Config.ARGB_8888).apply {
            eraseColor(0xFF2F62F0.toInt())
            Canvas(this).drawCircle(320f, 200f, 120f, Paint().apply { color = 0xFFFFFFFF.toInt() })
        }
        val file = File(context.cacheDir, "first run.png").apply { outputStream().use { drawn.compress(Bitmap.CompressFormat.PNG, 100, it) } }
        var closer = false
        ui.setContent {
            MoonTheme(Preferences(context)) {
                LookFrame(false, {}, bar = { LookBar("first run.png", "1 of 3", file) {} }) {
                    LookZoom(drawn.asImageBitmap(), "first run.png", "look-picture", file, closer = { closer = it }, tapped = {})
                }
            }
        }
        val board = context.getSystemService(ClipboardManager::class.java)
        fun copied() {
            ui.waitUntil(5_000) { ui.runOnUiThread { board.primaryClipDescription?.hasMimeType("image/png") == true } }
            val uri = ui.runOnUiThread { board.primaryClip!!.getItemAt(0).uri }
            assertArrayEquals(file.readBytes(), context.contentResolver.openInputStream(uri)!!.use { it.readBytes() })
            ui.runOnUiThread { board.setPrimaryClip(ClipData.newPlainText("", "nothing")) }
        }
        ui.onNodeWithTag("look-copy").performClick()
        copied()
        ui.onNodeWithTag("look-picture").performTouchInput { longClick(Offset(width * .4f, height * .45f)) }
        ui.waitUntil(5_000) { ui.onAllNodesWithTag("picture-copy").fetchSemanticsNodes().isNotEmpty() }
        if (InstrumentationRegistry.getArguments().getString("capture") == "yes") {
            File(context.getExternalFilesDir(null), "picture-held.png").outputStream().use { ui.picture().compress(Bitmap.CompressFormat.PNG, 100, it) }
        }
        ui.onNodeWithTag("picture-copy").performClick()
        copied()
        // Two fingers bring it closer, and together again it is whole.
        for (nearer in listOf(true, false)) {
            ui.onNodeWithTag("look-picture").performTouchInput {
                val (near, far) = Offset(width * .1f, 0f) to Offset(width * .35f, 0f)
                if (nearer) pinch(center - near, center - far, center + near, center + far) else pinch(center - far, center - near, center + far, center + near)
            }
            ui.waitUntil(5_000) { ui.runOnUiThread { closer } == nearer }
        }
    }
}
