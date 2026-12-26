package com.bgnresearch.moonship

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.bgnresearch.moonship.bridge.ConnectionCard
import com.bgnresearch.moonship.bridge.Direct
import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.ReaderException
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.delay

internal class Pairing(val scanner: Boolean = false) : TaskPanel() {
    var pasted by mutableStateOf("")
    var card by mutableStateOf<ConnectionCard?>(null)
        private set
    var code by mutableStateOf<String?>(null)
        private set
    var camera by mutableStateOf(scanner)
    var failedCamera by mutableStateOf(false)

    fun read(data: ByteArray) {
        if (card != null || busy) return
        camera = false
        try {
            card = ConnectionCard.parse(data)
            pasted = ""
            problem = null
        } catch (error: Exception) {
            problem = if (error.failure() == Failure.Expired) R.string.pair_expired else R.string.pair_invalid
        }
    }

    fun readFile(context: Context, uri: Uri) {
        run {
            camera = false
            val raw = context.document(uri, ConnectionCard.LIMIT)
            try {
                card = ConnectionCard.parse(raw)
                pasted = ""
            } catch (error: Exception) {
                problem = if (error.failure() == Failure.Expired) R.string.pair_expired else R.string.pair_invalid
            }
        }
    }

    fun reviewAnother() {
        if (busy) return
        card = null
        code = null
        problem = null
    }

    fun pair(fleet: Fleet, value: ConnectionCard, reviewed: SshReview?, addAddress: Boolean) {
        if (card !== value || busy || fleet.panel !== this || fleet.locked) return
        if (value is ConnectionCard.SSH) {
            val current = value.review(fleet.saved.map { it.profile })
            if (current != reviewed || current.conflict || addAddress && current.candidate == null) {
                problem = R.string.pair_saved_changed
                return
            }
            val known = current.saved
            if (known == null) {
                val profile = Profile(value.name, value.endpoint, alternate = value.alternate)
                if (!profile.valid) { problem = R.string.pair_invalid; return }
                fleet.open(SignIn(profile, card = value))
            } else {
                val host = fleet.saved.singleOrNull { it.id == known.id }
                if (host == null) { problem = R.string.pair_saved_changed; return }
                if (addAddress) host.change(host.profile.copy(alternate = checkNotNull(current.candidate)))
                // Keep the saved pins, account and any running channels. The
                // alternate must prove the same key before it can be used.
                fleet.connect(host)
            }
            return
        }
        if (value !is ConnectionCard.Direct) return
        run(onError = {
            code = null
            problem = if (it.failure() == Failure.Expired) R.string.pair_expired else it.failure().message()
        }) {
            val (ticket, device) = Direct.pair(value, fleet.app.phone.known().direct) { code = it }
            code = null
            val access = DirectAccess(ticket, value.endpoint.user, device)
            val candidate = Profile(value.name, value.endpoint, alternate = value.alternate,
                installation = device, direct = access)
            val prior = fleet.saved.firstOrNull {
                it.profile.installation == device && it.profile.endpoint.user == candidate.endpoint.user &&
                    it.profile.isBridge && it.profile.simpleRoute && it.profile.addresses.any(candidate.addresses::contains)
            }
            val profile = prior?.profile?.copy(direct = access, route = Route.Automatic, preferDirect = true) ?: candidate
            val ready = reached { fleet.dialer(profile).direct(timeoutMillis = 5_000) }
            fleet.accept(profile, null, ready)
        }
    }
}

@Composable
internal fun PairForm(fleet: Fleet, form: Pairing) {
    val context = LocalContext.current
    val local = localNetwork()
    val file = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) {
        if (it != null) form.readFile(context.applicationContext, it)
    }
    val camera = Manifest.permission.CAMERA
    var authorized by remember {
        mutableStateOf(context.checkSelfPermission(camera) == PackageManager.PERMISSION_GRANTED)
    }
    var denied by remember { mutableStateOf(false) }
    val permission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {
        authorized = it
        denied = !it
    }
    val value = form.card
    if (value != null) {
        val code = form.code
        val match = (value as? ConnectionCard.SSH)?.review(fleet.saved.map { it.profile })
        var addAddress by remember(value, match) { mutableStateOf(false) }
        val seconds by produceState<Long>(180L, value) {
            if (value is ConnectionCard.Direct) {
                while (true) {
                    this.value = (value.expires - System.currentTimeMillis() / 1_000L).coerceAtLeast(0)
                    if (this.value == 0L) break
                    delay(500)
                }
            }
        }
        val back: () -> Unit = { if (form.busy) fleet.back() else form.reviewAnother() }
        BackHandler(onBack = back)
        Page(if (code == null) visibleText(value.name) else t(R.string.pair_code), back, max = 520.dp) {
            if (code != null) {
                Text(
                    code.chunked(3).joinToString(" "), Modifier.fillMaxWidth().padding(vertical = 24.dp),
                    fontSize = if (largeText) 30.sp else 40.sp, letterSpacing = 3.sp, fontFamily = FontFamily.Monospace,
                    fontWeight = FontWeight.Bold, color = ink.tint, textAlign = TextAlign.Center,
                )
                CopyText(t(R.string.pair_approve))
            } else if (match?.saved == null) CopyText(t(R.string.pair_review_hint))
            if (code == null) Group {
                Detail(value.endpoint.account, icon = G.Laptop)
                if (value.alternate.isNotEmpty()) {
                    Rule()
                    Detail(t(R.string.address_alt), Modifier.testTag("pair-alternate"), subtitle = value.alternate, icon = G.Network)
                }
            }
            if (value is ConnectionCard.SSH) {
                when {
                    match?.conflict == true -> ErrorNote(t(R.string.pair_saved_mismatch, checkNotNull(match.saved).name))
                    match?.saved != null -> CopyText(t(R.string.pair_saved_as, match.saved.name))
                    else -> CopyText(t(R.string.pair_verify_ssh))
                }
                match?.candidate?.let { address ->
                    Group {
                        Toggle(t(R.string.pair_add_alternate, address), addAddress,
                            Modifier.testTag("pair-add-alternate"), subtitle = t(R.string.pair_saved_key),
                        ) { addAddress = it }
                    }
                }
            } else if (value is ConnectionCard.Direct) {
                CopyText(t(R.string.pair_time, seconds), color = if (seconds <= 20) ink.warning else ink.quiet)
            }
            // While a person signed in to Tailscale it may have run out.
            val problem = form.problem.takeUnless { form.silent && seconds == 0L } ?: if (seconds == 0L) R.string.pair_expired else null
            ErrorNote(problem?.let { t(it) })
            if (form.silent && seconds > 0) {
                TailnetOffer(fleet, listOf(value.endpoint.networkHost, value.alternate))
                GoesOn(fleet, form) { form.pair(fleet, value, match, addAddress) }
            }
            if (code == null) {
                val previous = match?.saved?.let { saved -> fleet.saved.singleOrNull { it.id == saved.id } }
                val title = when {
                    value is ConnectionCard.Direct -> t(R.string.connect)
                    match?.conflict == true -> t(R.string.computers)
                    previous == null -> t(R.string.continue_action)
                    previous.needsLogin && !previous.online -> t(R.string.sign_in)
                    else -> t(R.string.pair_open_known)
                }
                if (match?.conflict == true) {
                    Action(title, Modifier.testTag("pair-manage"), G.Laptop) {
                        if (fleet.panel === form && !fleet.locked) {
                            fleet.reset()
                            fleet.open(Panel.Computers)
                        }
                    }
                } else Action(title, Modifier.testTag("approve-pair"), G.ArrowRight, enabled = seconds > 0, busy = form.busy) {
                    val chosen = addAddress
                    val accept = { form.pair(fleet, value, match, chosen) }
                    val localAddress = likelyLocal(value.endpoint.networkHost) ||
                        value.alternate.isNotEmpty() && likelyLocal(value.alternate) || previous?.profile?.needsLan() == true
                    if (localAddress && previous?.online != true) local(accept) else accept()
                }
            }
            Action(t(R.string.cancel), secondary = true) { fleet.back() }
            if (code == null) Fold("pair-details") {
                if (value is ConnectionCard.Direct) Group { Detail("Moonship Direct", subtitle = "UDP · " + value.port, icon = G.Radio) }
                else Fingerprints(Profile(value.name, value.endpoint))
            }
        }
        return
    }
    Page(t(if (form.camera) R.string.pair_scan else R.string.pair_paste), fleet::back, max = 520.dp) {
        CopyText(t(R.string.pair_instructions))
        if (form.camera && !form.failedCamera) {
            if (authorized) CameraPreview(form) else {
                Spacer(Modifier.height(8.dp))
                Glyph(G.ScanQrCode, size = 54.dp)
                CopyText(t(R.string.pair_camera))
                Action(t(if (denied) R.string.open_settings else R.string.pair_camera_action),
                    Modifier.testTag("pair-camera"), G.Camera) {
                    if (denied) context.permissionsPage() else permission.launch(camera)
                }
            }
            Detail(t(R.string.pair_paste), Modifier.testTag("pair-manual"), icon = G.ClipboardPaste) {
                form.camera = false
                form.problem = null
            }
        } else {
            if (form.failedCamera) ErrorNote(t(R.string.pair_camera_missing))
            ErrorNote(form.problem?.let { t(it) })
            Field(form.pasted, t(R.string.pair_label), Modifier.testTag("pairing-text"),
                single = false, mono = true, minLines = 2, maxLines = 4) {
                form.pasted = it.take(ConnectionCard.LIMIT)
            }
            Action(t(R.string.continue_action), icon = G.ArrowRight, modifier = Modifier.testTag("review-card"),
                enabled = form.pasted.isNotBlank(), busy = form.busy) {
                form.read(form.pasted.trim().encodeToByteArray())
            }
            Group {
                Detail(t(R.string.paste), icon = G.ClipboardPaste) {
                    val clip = context.pasted()?.take(ConnectionCard.LIMIT).orEmpty()
                    form.read(clip.encodeToByteArray())
                }
                Rule()
                Detail(t(R.string.pair_file), icon = G.File) { file.launch(arrayOf("*/*")) }
                if (!form.failedCamera) {
                    Rule()
                    Detail(t(R.string.pair_scan), icon = G.ScanQrCode) {
                        form.camera = true
                        form.problem = null
                    }
                }
            }
        }
    }
}

@Composable
private fun CameraPreview(form: Pairing) {
    val context = LocalContext.current
    val owner = LocalLifecycleOwner.current
    val surface = remember(context) { PreviewView(context).apply {
        implementationMode = PreviewView.ImplementationMode.COMPATIBLE
    } }
    val shape = RoundedCornerShape(24.dp)
    Box(
        Modifier.fillMaxWidth().height(270.dp).clip(shape).background(Color.Black),
        contentAlignment = Alignment.Center,
    ) {
        AndroidView(factory = { surface }, modifier = Modifier.fillMaxSize())
        Box(Modifier.size(216.dp).border(2.dp, Color.White.copy(alpha = 0.8f), shape))
    }
    DisposableEffect(surface, owner) {
        val main = ContextCompat.getMainExecutor(context)
        val executor = Executors.newSingleThreadExecutor()
        val promise = ProcessCameraProvider.getInstance(context)
        var provider: ProcessCameraProvider? = null
        val preview = Preview.Builder().build()
        val analysis = ImageAnalysis.Builder()
            .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST).build()
        val alive = AtomicBoolean(true)
        promise.addListener({
            if (alive.get()) {
                try {
                    val source = promise.get()
                    provider = source
                    val lens = if (source.hasCamera(CameraSelector.DEFAULT_BACK_CAMERA))
                        CameraSelector.DEFAULT_BACK_CAMERA else CameraSelector.DEFAULT_FRONT_CAMERA
                    preview.surfaceProvider = surface.surfaceProvider
                    val reader = QRCodeReader()
                    analysis.setAnalyzer(executor) { frame ->
                        try {
                            if (alive.get()) decodeQr(reader, frame)?.let { text ->
                                main.execute { if (alive.get()) form.read(text.take(ConnectionCard.LIMIT).encodeToByteArray()) }
                            }
                        } finally { frame.close() }
                    }
                    source.bindToLifecycle(owner, lens, preview, analysis)
                } catch (_: Exception) {
                    form.failedCamera = true
                }
            }
        }, main)
        onDispose {
            alive.set(false)
            analysis.clearAnalyzer()
            provider?.unbind(preview, analysis)
            executor.shutdownNow()
        }
    }
}

private fun decodeQr(reader: QRCodeReader, frame: ImageProxy): String? {
    val plane = frame.planes.firstOrNull() ?: return null
    if (plane.pixelStride != 1 || plane.rowStride < frame.width || frame.width * frame.height > 8_000_000) return null
    val source = plane.buffer.duplicate()
    if (source.remaining() < (frame.height - 1) * plane.rowStride + frame.width) return null
    val bytes = ByteArray(source.remaining())
    source.get(bytes)
    val y = PlanarYUVLuminanceSource(bytes, plane.rowStride, frame.height, 0, 0, frame.width, frame.height, false)
    return try {
        reader.decode(BinaryBitmap(HybridBinarizer(y)), mapOf(DecodeHintType.CHARACTER_SET to "UTF-8")).text
    } catch (_: ReaderException) {
        null
    } finally {
        reader.reset()
    }
}
