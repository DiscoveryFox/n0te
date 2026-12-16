package dev.n0bridge.n0te

import android.graphics.Canvas
import android.graphics.Typeface
import android.text.Layout
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.StaticLayout
import android.text.TextPaint
import android.text.style.BackgroundColorSpan
import android.text.style.BulletSpan
import android.text.style.ForegroundColorSpan
import android.text.style.LeadingMarginSpan
import android.text.style.RelativeSizeSpan
import android.text.style.StyleSpan
import android.text.style.TypefaceSpan
import uniffi.n0te_ffi.FfiTextBox

/**
 * Text boxes typed on the laptop, drawn on the page (sheet coordinates) with the same small
 * Markdown as the laptop: headings, lists, quotes, code blocks, **bold**, *italic*, `code`,
 * $formula$. Layouts are cached by content.
 */
object TextBoxes {
    private const val INK = 0xFF111114.toInt()
    private const val MUTED = 0xFF8A8A92.toInt()
    private const val ACCENT = 0xFFD71921.toInt()
    private const val TINT = 0xFFF0F0F3.toInt()
    private val cache = object : android.util.LruCache<String, StaticLayout>(256) {}
    /** A line that is only a display formula. */
    private val DISPLAY = Regex("^\\$\\$[^$]+\\$\\$$")

    fun draw(c: Canvas, boxes: List<FfiTextBox>, skip: String? = null, skipAll: Set<String> = emptySet()) {
        for (b in boxes) {
            // (A link card is drawn as a card: WebCards.)
            if (b.id == skip || b.id in skipAll || WebCards.isCard(b.id)) continue
            // pkg2 V: a timestamp chip shows as one (VideoNotes), not as its link's text.
            val chip = VideoNotes.chipOf(b.id)
            if (chip != null) { VideoNotes.drawChip(c, b, chip.second); continue }
            val layout = layout(b)
            c.save()
            c.translate(b.x, b.y)
            // Turned about its top-left corner (core turn: text turns about that corner).
            if (b.angle != 0f) c.rotate(Math.toDegrees(b.angle.toDouble()).toFloat())
            layout.draw(c)
            c.restore()
        }
    }

    /** The upright box on its sheet (an empty box keeps one line's height, so it can be hit). */
    fun upright(b: FfiTextBox): android.graphics.RectF {
        // A link card: as tall as its card (pkg2 Q).
        WebCards.height(b)?.let { return android.graphics.RectF(b.x, b.y, b.x + b.w, b.y + it) }
        val h = layout(b).height.toFloat().coerceAtLeast(b.size * 1.5f)
        return android.graphics.RectF(b.x, b.y, b.x + b.w, b.y + h)
    }

    /** The area the box covers on its sheet: upright, or around it as it is turned. */
    fun bounds(b: FfiTextBox): android.graphics.RectF {
        val r = upright(b)
        if (b.angle == 0f) return r
        val q = uniffi.n0te_ffi.turnedCorners(r.left, r.top, r.width(), r.height(), b.angle, false)
        return android.graphics.RectF(minOf(q[0], q[2], q[4], q[6]), minOf(q[1], q[3], q[5], q[7]), maxOf(q[0], q[2], q[4], q[6]), maxOf(q[1], q[3], q[5], q[7]))
    }

    /** Sheet point (x, y) in the box's own upright frame (relative to its top-left corner). */
    fun local(b: FfiTextBox, x: Float, y: Float): Pair<Float, Float> {
        val dx = x - b.x; val dy = y - b.y
        if (b.angle == 0f) return dx to dy
        val c = kotlin.math.cos(b.angle); val s = kotlin.math.sin(b.angle)
        return (c * dx + s * dy) to (-s * dx + c * dy)
    }

    /** Whether sheet point (x, y) lies on the box (turned as it is), [slack] points around counted in. */
    fun contains(b: FfiTextBox, x: Float, y: Float, slack: Float): Boolean {
        val (lx, ly) = local(b, x, y)
        val r = upright(b)
        return lx >= -slack && ly >= -slack && lx <= r.width() + slack && ly <= r.height() + slack
    }

    /** Its middle on the sheet (where it lies, turned). */
    fun middle(b: FfiTextBox): Pair<Float, Float> {
        val r = upright(b)
        val c = kotlin.math.cos(b.angle); val s = kotlin.math.sin(b.angle)
        val hx = r.width() / 2; val hy = r.height() / 2
        return (b.x + c * hx - s * hy) to (b.y + s * hx + c * hy)
    }

    private fun layout(b: FfiTextBox): StaticLayout {
        val key = "${b.id}|${b.w}|${b.size}|${Settings.formulaCenter}|${b.text}"
        cache.get(key)?.let { return it }
        val paint = TextPaint(TextPaint.ANTI_ALIAS_FLAG).apply { color = INK; textSize = b.size; typeface = Typeface.SANS_SERIF }
        val text = render(b.text)
        val l = StaticLayout.Builder.obtain(text, 0, text.length, paint, b.w.toInt().coerceAtLeast(20))
            .setAlignment(Layout.Alignment.ALIGN_NORMAL)
            .setLineSpacing(0f, 1.15f)
            .setIncludePad(false)
            .build()
        cache.put(key, l)
        return l
    }

    /** Markdown → styled text. */
    fun render(md: String): CharSequence {
        val out = SpannableStringBuilder()
        var inCode = false
        val lines = md.split('\n')
        for ((i, raw) in lines.withIndex()) {
            if (raw.trimStart().startsWith("```")) { inCode = !inCode; continue }
            val start = out.length
            val t = raw.trimStart()
            when {
                inCode -> {
                    out.append(raw)
                    out.setSpan(TypefaceSpan("monospace"), start, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                    out.setSpan(BackgroundColorSpan(TINT), start, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                }
                t.startsWith("### ") -> heading(out, t.removePrefix("### "), 1.15f)
                t.startsWith("## ") -> heading(out, t.removePrefix("## "), 1.3f)
                t.startsWith("# ") -> heading(out, t.removePrefix("# "), 1.6f)
                t.startsWith("- [ ] ") || t.startsWith("- [x] ") || t.startsWith("- [X] ") -> {
                    val done = t[3] != ' '
                    out.append(if (done) "☑ " else "☐ ")
                    out.setSpan(ForegroundColorSpan(ACCENT), start, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                    val s = out.length
                    inline(out, t.substring(6))
                    if (done) out.setSpan(ForegroundColorSpan(MUTED), s, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                }
                t.startsWith("- ") || t.startsWith("* ") -> {
                    inline(out, t.substring(2))
                    out.setSpan(BulletSpan(14, ACCENT), start, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                }
                t.startsWith("> ") -> {
                    inline(out, t.substring(2))
                    out.setSpan(StyleSpan(Typeface.ITALIC), start, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                    out.setSpan(ForegroundColorSpan(MUTED), start, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                    out.setSpan(LeadingMarginSpan.Standard(12), start, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
                }
                else -> inline(out, raw)
            }
            if (Settings.formulaCenter && DISPLAY.matches(raw.trim())) {
                out.setSpan(android.text.style.AlignmentSpan.Standard(Layout.Alignment.ALIGN_CENTER), start, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            }
            if (i < lines.size - 1) out.append('\n')
        }
        return out
    }

    private fun heading(out: SpannableStringBuilder, text: String, rel: Float) {
        val start = out.length
        inline(out, text)
        out.setSpan(StyleSpan(Typeface.BOLD), start, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
        out.setSpan(RelativeSizeSpan(rel), start, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
    }

    /** **bold**, *italic*, `code`, $math$ inside a line. */
    /** A link in a text box: drawn underlined in blue, a tap opens [url] (see [linkAt]). */
    class LinkSpan(val url: String) : android.text.style.CharacterStyle() {
        override fun updateDrawState(tp: TextPaint) {
            tp.color = LINK
            tp.isUnderlineText = true
        }
    }

    private const val LINK = 0xFF1A5FD0.toInt()

    /** The web address under (x, y) in box [b] (box coordinates), or null. */
    fun linkAt(b: FfiTextBox, x: Float, y: Float): String? {
        // A link card: anywhere on it.
        WebCards.of(b.id)?.let { return it.info.url }
        val l = layout(b)
        if (y < 0f || y > l.height || x < 0f) return null
        val line = l.getLineForVertical(y.toInt())
        if (x > l.getLineRight(line) + 2f) return null
        val off = l.getOffsetForHorizontal(line, x)
        val text = l.text as? Spanned ?: return null
        return text.getSpans(maxOf(0, off - 1), off, LinkSpan::class.java).firstOrNull { text.getSpanStart(it) <= off && off <= text.getSpanEnd(it) }?.url
    }

    /** A line's inline marks; links ([text](url), bare addresses) first, the rest around them. */
    private fun inline(out: SpannableStringBuilder, line: String) {
        var at = 0
        for (m in WebLinks.MD_LINK.findAll(line)) {
            plainLinks(out, line.substring(at, m.range.first))
            val s = out.length
            out.append(m.groupValues[1])
            out.setSpan(LinkSpan(m.groupValues[2]), s, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            at = m.range.last + 1
        }
        plainLinks(out, line.substring(at))
    }

    /** Bare web addresses in [text] become links; what lies between them gets its marks ([marks]). */
    private fun plainLinks(out: SpannableStringBuilder, text: String) {
        var at = 0
        for (m in WebLinks.BARE_URL.findAll(text)) {
            // Not inside `code` or a $formula$ (an odd number of marks before it).
            val before = text.substring(0, m.range.first)
            if (before.count { it == '`' } % 2 == 1 || before.count { it == '$' } % 2 == 1) continue
            marks(out, text.substring(at, m.range.first))
            val s = out.length
            out.append(m.value)
            out.setSpan(LinkSpan(m.value), s, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            at = m.range.last + 1
        }
        marks(out, text.substring(at))
    }

    private fun marks(out: SpannableStringBuilder, line: String) {
        var rest = line
        while (rest.isNotEmpty()) {
            val marks = listOf("**", "`", "$$", "$", "*")
            val next = marks.mapNotNull { m -> rest.indexOf(m).takeIf { it >= 0 }?.let { it to m } }
                .sortedWith(compareBy({ it.first }, { -it.second.length }))
                .firstOrNull { (i, m) -> rest.indexOf(m, i + m.length) > 0 }
            if (next == null) { out.append(rest); return }
            val (i, m) = next
            out.append(rest.substring(0, i))
            val end = rest.indexOf(m, i + m.length)
            val s = out.length
            out.append(rest.substring(i + m.length, end))
            val span: List<Any> = when (m) {
                "**" -> listOf(StyleSpan(Typeface.BOLD))
                "*" -> listOf(StyleSpan(Typeface.ITALIC))
                "`" -> listOf(TypefaceSpan("monospace"), BackgroundColorSpan(TINT))
                else -> listOf(MathSpan(rest.substring(i + m.length, end), m == "$$")) // a LaTeX formula
            }
            span.forEach { out.setSpan(it, s, out.length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE) }
            rest = rest.substring(end + m.length)
        }
    }
}
