package com.bgnresearch.moonship

import androidx.annotation.StringRes
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ColorFilter
import androidx.compose.ui.graphics.Paint
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.graphics.withSaveLayer
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.TextObfuscationMode
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import com.bgnresearch.moonship.kit.Brand
import com.bgnresearch.moonship.kit.LocalAtRoot
import com.bgnresearch.moonship.kit.LocalContrast
import com.bgnresearch.moonship.kit.WholeWords
import com.bgnresearch.moonship.kit.WrittenAtOnce
import com.bgnresearch.moonship.kit.systemContrast
import com.bgnresearch.moonship.kit.yields
import com.bgnresearch.moonship.terminal.TerminalStyle
import com.bgnresearch.moonship.terminal.TerminalTheme

@Immutable
internal data class Ink(
    val dark: Boolean,
    val base: Color, val layer: Color, val raised: Color, val hairline: Color,
    val text: Color, val muted: Color, val quiet: Color,
    val tint: Color, val onTint: Color, val end: Color,
    val good: Color, val warning: Color, val danger: Color, val terminal: TerminalTheme,
    /** Sheets and questions: one surface in each theme. */
    val card: Color = layer,
    /** Menus: a step above what they open over, a sheet too. */
    val menu: Color = Color.White,
    /** Every sheet's ground: the card, but on OLED a grey of its own with an edge (`sheetEdge`), never black on black. */
    val sheet: Color = card,
)

internal val night = Ink(
    true, Color(0xFF1F2024), Color(0xFF2A2B31), Color(0xFF464851), Color(0xFF383A41),
    Color(0xFFF5F5F7), Color(0xFFABAEBA), Color(0xFF999DA9),
    Color(0xFF91B8FF), Color(0xFF122853), Color(0xFFACC9FF),
    Color(0xFF30D158), Color(0xFFFF9F0A), Color(0xFFFF453A),
    TerminalTheme.Dark.copy(foreground = 0xf2f2f7, background = 0x1c1c1e, cursor = 0x0a84ff), menu = Color(0xFF34353C),
)
internal val black = night.copy(
    base = Color.Black, layer = Color(0xFF161618), raised = Color(0xFF3A3A3C),
    text = Color(0xFFE8E8ED), muted = Color(0xFF8E8E93), quiet = Color(0xFF797980),
    hairline = Color(0xFF292A31), terminal = TerminalTheme.Oled, card = Color(0xFF161618), menu = Color(0xFF222225),
    sheet = Color(0xFF0B0B0C),
)
internal val day = Ink(
    false, Color(0xFFF3F4F7), Color.White, Color(0xFFDEE5F4), Color(0xFFDDDFE5),
    Color(0xFF1D1D1F), Color(0xFF646876), Color(0xFF838795),
    Color(0xFF2556AE), Color.White, Color(0xFF345FB6),
    Color(0xFF1F9D44), Color(0xFFBD6600), Color(0xFFE0342B),
    TerminalTheme.Light.copy(foreground = 0x1d1d1f, cursor = 0x007aff), card = Color.White,
)

internal val LocalInk = staticCompositionLocalOf { night }
internal val ink: Ink @Composable get() = LocalInk.current
internal val LocalPrefs = staticCompositionLocalOf<Preferences> { error("Missing preferences") }
internal val prefs: Preferences @Composable get() = LocalPrefs.current
internal val largeText: Boolean @Composable get() = LocalDensity.current.fontScale >= 1.3f

@Composable internal fun t(@StringRes key: Int, vararg values: Any): String =
    if (values.isEmpty()) stringResource(key) else stringResource(key, *values)

@Composable
internal fun MoonTheme(settings: Preferences, cinema: Boolean = false, content: @Composable () -> Unit) {
    val palette = if (cinema) black else when (settings.theme) {
        "light" -> day
        "dark" -> night
        "oled" -> black
        else -> if (isSystemInDarkTheme()) night else day
    }
    val scheme = remember(palette) {
        val blue = Brand.blue(palette.dark)
        val chosen = palette.tint.copy(alpha = 0.18f)
        (if (palette.dark) darkColorScheme() else lightColorScheme()).copy(
            // What is chosen and what a page leads to are filled with the one blue, and white on it.
            primary = blue, onPrimary = Brand.onBlue, surface = palette.base, onSurface = palette.text,
            background = palette.base, onBackground = palette.text, surfaceContainer = palette.card,
            surfaceContainerHigh = palette.card, surfaceContainerHighest = palette.raised, surfaceContainerLow = palette.card,
            surfaceContainerLowest = palette.base, surfaceDim = palette.base, surfaceBright = palette.raised, surfaceTint = palette.text,
            secondary = palette.tint, onSecondary = palette.onTint, secondaryContainer = chosen, onSecondaryContainer = palette.tint,
            // The part of a time that is being set, and the like: none keeps the purple Material would bring.
            primaryContainer = blue.copy(alpha = if (palette.dark) .34f else .18f).compositeOver(palette.card), onPrimaryContainer = palette.text,
            tertiary = palette.tint, onTertiary = palette.onTint, tertiaryContainer = chosen, onTertiaryContainer = palette.text,
            error = palette.danger, onError = Color.White, errorContainer = palette.danger.copy(alpha = .14f), onErrorContainer = palette.danger,
            surfaceVariant = palette.raised, onSurfaceVariant = palette.muted, outline = palette.quiet,
            outlineVariant = palette.hairline,
            // What a notice stands on: no bright box over a dark screen.
            inverseSurface = if (palette.dark) palette.raised else palette.text, inverseOnSurface = if (palette.dark) palette.text else palette.base,
            inversePrimary = night.tint,
        )
    }
    MaterialTheme(colorScheme = scheme) {
        CompositionLocalProvider(LocalInk provides palette, LocalPrefs provides settings, LocalContentColor provides palette.text,
            LocalContrast provides systemContrast()) {
            content()
        }
    }
}

@Composable
internal fun terminalStyle(): TerminalStyle {
    val p = prefs
    return TerminalStyle(
        theme = ink.terminal, fontSizeSp = p.fontSize, lineSpacing = p.lineSpacing, cursor = p.cursor,
        brightBold = p.bright, improveContrast = p.contrast, blinkCursor = p.blink,
        haptics = p.haptics, reduceMotion = p.reduceMotion,
    )
}

/** Every menu of the app: round as its other cards, with an edge that keeps it apart from the sheet or the black screen it
 * opens over. */
@Composable
internal fun Menu(open: Boolean, dismiss: () -> Unit, content: @Composable ColumnScope.() -> Unit) = DropdownMenu(
    open, dismiss, shape = RoundedCornerShape(14.dp), containerColor = ink.menu, tonalElevation = 0.dp,
    border = BorderStroke(1.dp, ink.text.copy(alpha = if (ink.dark) .14f else .08f)), content = content,
)

@Composable
internal fun Glyph(icon: G, modifier: Modifier = Modifier, tint: Color = ink.text, size: Dp = 22.dp) {
    Spacer(modifier.size(size).drawWithCache {
        val shapes = icon.paths.map { PathParser().parsePathString(it).toPath() }
        val stroke = Stroke(width = 1.85f, cap = StrokeCap.Round, join = StrokeJoin.Round)
        val factor = this.size.minDimension / 24f
        onDrawBehind {
            scale(factor, factor, Offset.Zero) {
                for (path in shapes) drawPath(path, tint, style = stroke)
            }
        }
    })
}

@Composable
internal fun Tool(
    icon: G, label: String, modifier: Modifier = Modifier, active: Boolean = false,
    enabled: Boolean = true, color: Color = ink.text, onClick: () -> Unit,
) {
    IconButton(
        onClick = onClick, enabled = enabled,
        modifier = modifier.size(48.dp).semantics { contentDescription = label },
    ) {
        val highlight = if (active) color.copy(alpha = 0.17f) else Color.Transparent
        Box(Modifier.size(40.dp).clip(CircleShape).background(highlight), contentAlignment = Alignment.Center) {
            Glyph(icon, tint = if (enabled) color else ink.quiet.copy(alpha = 0.4f))
        }
    }
}

@Composable
internal fun Action(
    title: String, modifier: Modifier = Modifier, icon: G? = null, enabled: Boolean = true,
    busy: Boolean = false, secondary: Boolean = false, danger: Boolean = false, onClick: () -> Unit,
) {
    val shape = RoundedCornerShape(18.dp)
    val foreground = when {
        !enabled && !busy -> ink.quiet
        danger -> ink.danger
        secondary -> ink.text
        else -> ink.base
    }
    val fill = when {
        !enabled && !busy -> Brush.horizontalGradient(listOf(ink.raised, ink.raised))
        danger -> Brush.horizontalGradient(List(2) { foreground.copy(alpha = 0.12f) })
        secondary -> Brush.horizontalGradient(List(2) { ink.text.copy(alpha = 0.08f) })
        else -> Brush.horizontalGradient(List(2) { ink.text })
    }
    Row(
        modifier.fillMaxWidth().heightIn(min = 56.dp).clip(shape).background(fill)
            .clickable(enabled = enabled && !busy, role = Role.Button, onClick = onClick)
            .padding(horizontal = 18.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.Center,
    ) {
        if (busy) CircularProgressIndicator(Modifier.size(20.dp), color = foreground, strokeWidth = 2.dp)
        else if (icon != null) Glyph(icon, tint = foreground, size = 21.dp)
        if (busy || icon != null) Spacer(Modifier.width(10.dp))
        Text(title, color = foreground, fontWeight = FontWeight.SemiBold, fontSize = 16.sp, textAlign = TextAlign.Center)
    }
}

@Composable
internal fun Group(modifier: Modifier = Modifier, block: @Composable ColumnScope.() -> Unit) {
    val shape = RoundedCornerShape(21.dp)
    Column(
        modifier.fillMaxWidth().clip(shape).background(ink.layer).border(1.dp, ink.hairline.copy(alpha = 0.65f), shape),
        content = block,
    )
}

@Composable
internal fun Rule(inset: Dp = 56.dp) {
    HorizontalDivider(Modifier.padding(start = inset), thickness = 0.75.dp, color = ink.hairline)
}

@Composable
internal fun Section(title: String, modifier: Modifier = Modifier) {
    Text(
        title, color = ink.muted, style = MaterialTheme.typography.labelLarge, fontWeight = FontWeight.Medium,
        modifier = modifier.padding(start = 6.dp, top = 10.dp, bottom = 1.dp).semantics { heading() },
    )
}

@Composable
internal fun CopyText(text: String, modifier: Modifier = Modifier, color: Color = ink.muted) {
    Text(text, modifier, style = MaterialTheme.typography.bodyMedium, color = color)
}

@Composable
internal fun Detail(
    title: String, modifier: Modifier = Modifier, subtitle: String? = null, icon: G? = null,
    tone: Color = ink.text, enabled: Boolean = true, danger: Boolean = false,
    hint: Boolean = true, end: (@Composable () -> Unit)? = null, onClick: (() -> Unit)? = null,
) {
    val clickable = if (onClick == null) Modifier else Modifier.clickable(enabled, role = Role.Button, onClick = onClick)
    Row(
        modifier.fillMaxWidth().defaultMinSize(minHeight = 56.dp).then(clickable)
            .padding(horizontal = 17.dp, vertical = if (subtitle.isNullOrBlank()) 11.dp else 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        val iconColor = if (danger) ink.danger else if (enabled) tone else ink.quiet
        if (icon != null) {
            Glyph(icon, tint = iconColor, size = 22.dp)
            Spacer(Modifier.width(15.dp))
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(
                title, color = if (enabled && !danger) ink.text else iconColor, fontSize = 16.sp,
                fontWeight = FontWeight.Medium, lineHeight = 21.sp,
            )
            if (!subtitle.isNullOrBlank()) Text(subtitle, color = ink.muted, fontSize = 14.sp, lineHeight = 19.sp)
        }
        if (end != null) {
            Spacer(Modifier.width(9.dp))
            end()
        } else if (hint && onClick != null) Glyph(G.ChevronRight, tint = ink.quiet, size = 17.dp, modifier = Modifier.padding(start = 6.dp))
    }
}

@Composable
internal fun Toggle(
    title: String, value: Boolean, modifier: Modifier = Modifier, subtitle: String? = null,
    icon: G? = null, enabled: Boolean = true, change: (Boolean) -> Unit,
) {
    Detail(
        title, subtitle = subtitle, icon = icon, modifier = modifier.toggleable(value, enabled, Role.Switch, onValueChange = change), enabled = enabled,
        end = { Switch(value, onCheckedChange = null, enabled = enabled) },
    )
}

@Composable
internal fun Field(
    value: String, label: String, modifier: Modifier = Modifier, icon: G? = null,
    mono: Boolean = false, keyboard: KeyboardType = KeyboardType.Text,
    single: Boolean = true, minLines: Int = 1, maxLines: Int = if (single) 1 else 7,
    focus: Boolean = false, enabled: Boolean = true, invalid: Boolean = false,
    submit: (() -> Unit)? = null, change: (String) -> Unit,
) {
    val requester = remember { FocusRequester() }
    OutlinedTextField(
        value, change, modifier.fillMaxWidth().focusRequester(requester),
        label = { Text(label, maxLines = 1, overflow = TextOverflow.Ellipsis) },
        textStyle = LocalTextStyle.current.copy(fontFamily = if (mono) FontFamily.Monospace else FontFamily.Default),
        leadingIcon = if (icon == null) null else ({ Glyph(icon, tint = ink.quiet, size = 20.dp) }),
        enabled = enabled, singleLine = single, minLines = minLines, maxLines = maxLines, isError = invalid,
        shape = RoundedCornerShape(15.dp),
        keyboardOptions = KeyboardOptions(
            capitalization = KeyboardCapitalization.None, autoCorrectEnabled = false,
            keyboardType = keyboard,
            imeAction = if (submit != null) ImeAction.Done else if (single) ImeAction.Next else ImeAction.Default,
        ),
        keyboardActions = KeyboardActions(onDone = { submit?.invoke() }),
        colors = fieldColors(),
    )
    if (focus) WrittenAtOnce(requester)
}

@Composable
internal fun Secret(
    state: TextFieldState, label: String, modifier: Modifier = Modifier, enabled: Boolean = true,
) {
    var revealed by remember { mutableStateOf(false) }
    OutlinedSecureTextField(
        state, modifier.fillMaxWidth(), enabled = enabled,
        label = { Text(label) },
        textObfuscationMode = if (revealed) TextObfuscationMode.Visible else TextObfuscationMode.Hidden,
        trailingIcon = {
            Tool(if (revealed) G.EyeOff else G.Eye, t(if (revealed) R.string.hide else R.string.show)) {
                revealed = !revealed
            }
        },
        shape = RoundedCornerShape(15.dp), colors = fieldColors(),
    )
}

@Composable
internal fun RangeControl(
    value: Float, change: (Float) -> Unit, modifier: Modifier = Modifier,
    bounds: ClosedFloatingPointRange<Float> = 0f..1f,
) {
    val state = rememberSliderState(value, trackRange = bounds)
    state.value = value
    Slider(state, change, modifier)
}

@Composable
internal fun ErrorNote(message: String?, retry: (() -> Unit)? = null) {
    if (message.isNullOrBlank()) return
    val shape = RoundedCornerShape(16.dp)
    Row(
        Modifier.fillMaxWidth().clip(shape).background(ink.danger.copy(alpha = 0.09f)).padding(14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Glyph(G.CircleExclamationPoint, tint = ink.danger, size = 20.dp)
        Text(message, Modifier.weight(1f).padding(horizontal = 11.dp), color = ink.danger,
            style = MaterialTheme.typography.bodyMedium)
        if (retry != null) Tool(G.RefreshCw, t(R.string.retry), color = ink.danger, onClick = retry)
    }
}

@Composable
internal fun Top(
    title: String, subtitle: String? = null, leading: (@Composable () -> Unit)? = null,
    tools: @Composable RowScope.() -> Unit = {},
) {
    Row(Modifier.yields().fillMaxWidth().heightIn(min = 56.dp).padding(horizontal = 5.dp),
        verticalAlignment = Alignment.CenterVertically) {
        if (leading == null || LocalAtRoot.current) Spacer(Modifier.width(12.dp)) else leading()
        Column(Modifier.weight(1f).padding(horizontal = 3.dp)) {
            // At a large text, and in the narrow list of a place, it may take two lines. It is smaller only where one of its words does not
            // fit in a line.
            val lines = if (largeText || LocalAsTab.current) 2 else 1
            Text(
                title, Modifier.semantics { heading() }, fontWeight = FontWeight.SemiBold,
                fontSize = 19.sp, lineHeight = 1.26.em, overflow = TextOverflow.Ellipsis, maxLines = lines,
                autoSize = remember(lines) { if (lines > 1) WholeWords(TextStyle(fontSize = 19.sp)) else TextAutoSize.StepBased(15.sp, 19.sp, 1.sp) },
            )
            if (!subtitle.isNullOrEmpty()) {
                Text(subtitle, fontSize = 13.sp, lineHeight = 17.sp, maxLines = 1, color = ink.muted,
                    overflow = TextOverflow.Ellipsis)
            }
        }
        tools()
    }
}

@Composable
internal fun Page(
    title: String, back: () -> Unit, subtitle: String? = null, max: Dp = 620.dp,
    tools: @Composable RowScope.() -> Unit = {}, content: @Composable ColumnScope.() -> Unit,
) {
    Column(Modifier.fillMaxSize().background(ink.base), horizontalAlignment = Alignment.CenterHorizontally) {
        Top(title, subtitle, { Tool(G.ArrowLeft, t(R.string.back), onClick = back) }, tools)
        Column(
            Modifier.weight(1f).widthIn(max = max).fillMaxWidth().verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp, vertical = 13.dp),
            verticalArrangement = Arrangement.spacedBy(13.dp),
        ) {
            content()
            Spacer(Modifier.height(22.dp))
        }
    }
}

/** Material's button of a word alone, in the colour of every word that is pressed: the blue that fills a switch is too dark for
 * small words on a dark dialog. */
@Composable
internal fun TextButton(
    onClick: () -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true,
    contentPadding: PaddingValues = ButtonDefaults.TextButtonContentPadding, content: @Composable RowScope.() -> Unit,
) = androidx.compose.material3.TextButton(onClick, modifier, enabled, colors = ButtonDefaults.textButtonColors(contentColor = Brand.word),
    contentPadding = contentPadding, content = content)

/** What the name over a field that is written in is coloured with; its edge is the blue. */
@Composable
private fun fieldColors() = OutlinedTextFieldDefaults.colors(focusedLabelColor = Brand.word)

@Composable
internal fun Confirm(
    title: String, body: String, confirmLabel: String, cancel: () -> Unit, danger: Boolean = false,
    confirm: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = cancel,
        confirmButton = {
            TextButton(onClick = confirm, modifier = Modifier.testTag("confirm-action")) {
                Text(confirmLabel, color = if (danger) ink.danger else ink.tint, fontWeight = FontWeight.SemiBold)
            }
        },
        dismissButton = { TextButton(onClick = cancel) { Text(t(R.string.cancel)) } },
        title = { Text(title) }, text = { Text(body, Modifier.verticalScroll(rememberScrollState())) },
        containerColor = ink.layer,
    )
}

/** A sheet's edge of one pixel on OLED, where its ground lies on the black screen.
 *
 * The modifier of a sheet stands round the whole window, and the sheet moves about inside it: a border there would cross the
 * window where no sheet ends. So this is the sheet's own outline drawn under it, one pixel out at its top and its sides. It is
 * wherever the sheet is, also while that comes up or is pulled down. */
@Composable
internal fun Modifier.sheetEdge(): Modifier {
    if (ink.base != Color.Black) return this
    val window = LocalWindowInfo.current.containerSize
    val outline = remember { Paint().apply { colorFilter = ColorFilter.tint(Color.White.copy(alpha = .13f), BlendMode.SrcIn) } }
    return drawWithContent {
        drawContext.canvas.withSaveLayer(Rect(-1f, -1f, size.width + 1f, maxOf(size.height, window.height.toFloat())), outline) {
            translate(top = -1f) {
                scale((size.width + 2f) / size.width, 1f, Offset(size.width / 2f, 0f)) { this@drawWithContent.drawContent() }
            }
        }
        drawContent()
    }
}
