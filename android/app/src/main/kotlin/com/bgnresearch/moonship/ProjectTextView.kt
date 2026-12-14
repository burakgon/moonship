package com.bgnresearch.moonship

import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Typeface
import android.text.Editable
import android.text.InputFilter
import android.text.InputType
import android.text.Layout
import android.text.Spanned
import android.text.TextWatcher
import android.text.style.ForegroundColorSpan
import android.util.TypedValue
import android.view.Gravity
import android.view.MotionEvent
import android.view.inputmethod.EditorInfo
import android.widget.EditText
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import com.bgnresearch.moonship.bridge.ProjectDocuments
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

internal class HighlightedSource(val text: String, val ranges: List<CodeToken>)

/** Keep editor input native. Android's dynamic text layout can scroll long
 * documents without a second editable field or splitting the source into
 * page-sized strings. The margin is painted from visible layout lines only. */
internal class ProjectTextView(context: Context) : EditText(context) {
    private val dp = resources.displayMetrics.density
    private val number = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        textAlign = Paint.Align.RIGHT
        typeface = Typeface.MONOSPACE
    }
    private val fill = Paint()
    private var margin = 0
    private var dragging: Int? = null
    private var anchor = 1
    private var state: ProjectBuffer? = null
    private var theme: Ink? = null
    private var marked: HighlightedSource? = null
    private val colors = ArrayList<ForegroundColorSpan>()
    private var syncing = false
    private var typing = false
    private var displayed: String? = null
    private var lastMove = -1L
    private var restoring: Int? = null
    private var reveal = false
    var onLimit: ((Boolean) -> Unit)? = null

    init {
        background = null
        gravity = Gravity.TOP or Gravity.START
        layoutDirection = LAYOUT_DIRECTION_LTR
        textDirection = TEXT_DIRECTION_LTR
        inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or
            InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
        imeOptions = EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING or EditorInfo.IME_FLAG_NO_EXTRACT_UI or
            EditorInfo.IME_FLAG_NO_FULLSCREEN
        importantForAutofill = IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS
        if (android.os.Build.VERSION.SDK_INT >= 30)
            importantForContentCapture = IMPORTANT_FOR_CONTENT_CAPTURE_NO_EXCLUDE_DESCENDANTS
        isSaveEnabled = false
        isVerticalScrollBarEnabled = true
        typeface = Typeface.MONOSPACE
        hyphenationFrequency = Layout.HYPHENATION_FREQUENCY_NONE
        includeFontPadding = false
        filters = arrayOf(InputFilter { input, start, end, dest, lo, hi ->
            if (!syncing && (dest.length - (hi - lo) + (end - start) > ProjectDocuments.MAX_TEXT)) {
                onLimit?.invoke(true)
                dest.subSequence(lo, hi)
            } else if (input is Spanned && end > start &&
                input.getSpans(start, end, android.text.style.CharacterStyle::class.java).isNotEmpty()
            ) {
                // Rich clipboard data must never persist foreign colors or
                // links. Do not strip the IME's composing spans.
                if (input.getSpans(start, end, Any::class.java).any {
                    input.getSpanFlags(it) and Spanned.SPAN_COMPOSING != 0
                }) null else input.subSequence(start, end).toString()
            } else null
        })
        addTextChangedListener(object : TextWatcher {
            private var at = 0
            private var removed = 0
            private var added = 0

            override fun beforeTextChanged(s: CharSequence?, start: Int, count: Int, after: Int) {
                typing = true
            }

            override fun onTextChanged(s: CharSequence?, start: Int, before: Int, count: Int) {
                at = start
                removed = before
                added = count
            }

            override fun afterTextChanged(s: Editable?) {
                typing = false
                if (syncing || s == null) return
                val model = state ?: return
                val text = s.toString()
                if (text != model.body) onLimit?.invoke(false)
                displayed = text
                model.edited(text, at, removed, added, if (selectionStart < 0 || selectionEnd < 0)
                    TextRange(at + added) else TextRange(selectionStart, selectionEnd))
                invalidate()
            }
        })
    }

    fun show(model: ProjectBuffer, readOnly: Boolean, palette: Ink, font: Float, spacing: Float, syntax: HighlightedSource?) {
        syncing = true
        try {
            val initial = state !== model
            if (initial) {
                state = model
                restoring = model.viewport
                lastMove = -1
                if (readOnly) {
                    keyListener = null
                    setTextIsSelectable(true)
                    isCursorVisible = false
                }
            }
            val style = theme !== palette
            if (style) {
                theme = palette
                setTextColor(palette.text.toArgb())
                setBackgroundColor(palette.layer.toArgb())
                highlightColor = palette.tint.copy(alpha = .33f).toArgb()
            }
            if (textSize != font) setTextSize(TypedValue.COMPLEX_UNIT_PX, font)
            if (lineSpacingMultiplier != spacing) setLineSpacing(0f, spacing)
            number.textSize = minOf(font * .8f, 17f * dp)
            margin = maxOf((43 * dp).toInt(), (number.measureText(model.lines.count.toString()) + 17 * dp).toInt())
            setPadding(margin + (9 * dp).toInt(), (11 * dp).toInt(), (10 * dp).toInt(), (10 * dp).toInt())
            if (displayed != model.body) {
                marked = null
                colors.clear()
                displayed = model.body
                setText(model.body, BufferType.EDITABLE)
            }
            val range = model.selection
            if (selectionStart != range.start || selectionEnd != range.end) setSelection(range.start, range.end)
            if (lastMove != model.movement) {
                lastMove = model.movement
                if (!initial) restoring = null
                reveal = restoring == null
                requestLayout()
            }
            if (style || marked !== syntax) {
                marked = syntax
                val content = editableText
                colors.forEach(content::removeSpan)
                colors.clear()
                if (syntax != null && syntax.text == model.body) {
                    for (token in syntax.ranges) {
                        val color = when (token.tone) {
                            CodeTone.Word -> palette.tint
                            CodeTone.Comment -> palette.quiet
                            CodeTone.String -> palette.good
                            CodeTone.Number -> palette.warning
                            CodeTone.Type -> palette.end
                        }
                        val mark = ForegroundColorSpan(color.toArgb())
                        content.setSpan(mark, token.start, token.end, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                        colors += mark
                    }
                }
            }
            invalidate()
        } finally { syncing = false }
    }

    override fun onSelectionChanged(selStart: Int, selEnd: Int) {
        super.onSelectionChanged(selStart, selEnd)
        if (selStart >= 0 && selEnd >= 0 && !syncing && !typing)
            state?.select(TextRange(selStart, selEnd), reveal = false)
    }

    override fun onTextContextMenuItem(id: Int): Boolean = when (id) {
        android.R.id.undo, android.R.id.redo -> { state?.undo(id == android.R.id.redo); true }
        android.R.id.paste -> super.onTextContextMenuItem(android.R.id.pasteAsPlainText)
        else -> super.onTextContextMenuItem(id)
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        if (oldw > 0 && oldw != w && !reveal && restoring == null) restoring = state?.viewport
    }

    override fun onLayout(changed: Boolean, left: Int, top: Int, right: Int, bottom: Int) {
        super.onLayout(changed, left, top, right, bottom)
        val document = layout ?: return
        val fixed = restoring
        if (fixed != null || reveal) {
            restoring = null
            reveal = false
            val point = fixed ?: (state?.selection?.min ?: 0)
            val line = document.getLineForOffset(point.coerceIn(0, document.text.length))
            val y = document.getLineTop(line)
            val space = (height - totalPaddingTop - totalPaddingBottom).coerceAtLeast(0)
            val position = (y - if (fixed == null) space / 3 else 0).coerceIn(0, (document.height - space).coerceAtLeast(0))
            scrollTo(0, position)
        }
    }

    override fun onScrollChanged(l: Int, t: Int, oldl: Int, oldt: Int) {
        super.onScrollChanged(l, t, oldl, oldt)
        if (restoring == null && !syncing) {
            val document = layout ?: return
            state?.viewport = document.getLineStart(document.getLineForVertical(t.coerceAtLeast(0)))
        }
    }

    private fun lineAt(y: Float): Int {
        val document = layout ?: return 1
        val line = document.getLineForVertical((y + scrollY - totalPaddingTop).toInt())
        return state?.lines?.line(document.getLineStart(line)) ?: 1
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        val model = state ?: return super.onTouchEvent(event)
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> if (event.x < margin) {
                parent?.requestDisallowInterceptTouchEvent(true)
                val line = lineAt(event.y)
                if (event.metaState and android.view.KeyEvent.META_SHIFT_ON == 0) anchor = line
                dragging = anchor
                model.selectLines(anchor, line, reveal = false)
                return true
            }
            MotionEvent.ACTION_MOVE -> dragging?.let {
                model.selectLines(it, lineAt(event.y), reveal = false)
                return true
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> if (dragging != null) {
                dragging = null
                parent?.requestDisallowInterceptTouchEvent(false)
                if (event.actionMasked == MotionEvent.ACTION_UP) performClick()
                return true
            }
        }
        return super.onTouchEvent(event)
    }

    override fun performClick() = super.performClick()

    override fun onDraw(canvas: Canvas) {
        val palette = theme
        val model = state
        val document = layout
        if (palette == null || model == null || document == null) {
            super.onDraw(canvas)
            return
        }
        val left = scrollX.toFloat()
        val top = scrollY.toFloat()
        val rows = model.lines
        val selected = model.span
        val first = document.getLineForVertical(scrollY - totalPaddingTop)
        val last = document.getLineForVertical(scrollY - totalPaddingTop + height)
        if (!isFocused || model.selection.collapsed) {
            val start = maxOf(first, document.getLineForOffset(rows.start(selected.first).coerceAtMost(document.text.length)))
            val end = minOf(last, document.getLineForOffset(rows.end(selected.last).coerceAtMost(document.text.length)))
            if (start <= end) {
                fill.color = palette.tint.copy(alpha = if (model.selection.collapsed) .045f else .11f).toArgb()
                canvas.drawRect(left + margin, (totalPaddingTop + document.getLineTop(start)).toFloat(), left + width,
                    (totalPaddingTop + document.getLineBottom(end)).toFloat(), fill)
            }
        }
        super.onDraw(canvas)
        fill.color = palette.base.toArgb()
        canvas.drawRect(left, top, left + margin, top + height, fill)
        for (row in first..last) {
            val start = document.getLineStart(row)
            val line = rows.line(start)
            val active = line in selected
            if (active) {
                fill.color = palette.tint.copy(alpha = .15f).toArgb()
                canvas.drawRect(left, (totalPaddingTop + document.getLineTop(row)).toFloat(), left + margin,
                    (totalPaddingTop + document.getLineBottom(row)).toFloat(), fill)
            }
            if (start != rows.start(line)) continue
            number.color = (if (active) palette.tint else palette.quiet).toArgb()
            canvas.drawText(line.toString(), left + margin - 9 * dp, (totalPaddingTop + document.getLineBaseline(row)).toFloat(), number)
        }
    }
}

@Composable
internal fun SourceEditor(
    page: ProjectFilesPage, editor: ProjectEditor, modifier: Modifier = Modifier,
) {
    val buffer = editor.current
    val palette = ink
    val font = with(LocalDensity.current) { prefs.fontSize.coerceIn(14f, 24f).sp.toPx() }
    val spacing = prefs.lineSpacing.coerceIn(1.12f, 1.8f)
    key(buffer, editor.editable) {
        var syntax by remember {
            val first = buffer.body.takeIf { it.length <= 4096 }?.let { HighlightedSource(it, ProjectSyntax.tokens(editor.path, it)) }
            mutableStateOf(first)
        }
        LaunchedEffect(buffer.body) {
            val text = buffer.body
            if (syntax?.text == text) return@LaunchedEffect
            delay(65)
            val spans = withContext(Dispatchers.Default) { ProjectSyntax.tokens(editor.path, text) }
            if (buffer.body == text) syntax = HighlightedSource(text, spans)
        }
        AndroidView(
            factory = { ProjectTextView(it).apply { onLimit = { tooLarge -> page.overflow = tooLarge } } },
            modifier = modifier.testTag("project-code"),
            update = {
                it.show(buffer, !editor.editable, palette, font, spacing, syntax)
            },
            onRelease = { it.onLimit = null },
        )
    }
}
