package dev.n0bridge.n0te

import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.drawable.Drawable
import android.text.style.ReplacementSpan
import android.util.LruCache
import androidx.compose.ui.graphics.toArgb
import ru.noties.jlatexmath.JLatexMathAndroid
import ru.noties.jlatexmath.JLatexMathDrawable

/**
 * LaTeX formulas (`$…$`, `$$…$$`) drawn with JLaTeXMath, cached by formula, size and colour.
 * Commands it lacks are written its way first ([TexPrep]); a formula that still doesn't parse
 * shows as its source behind a warning sign ([MathSpan]), never silently as text.
 */
object TexMath {
    class Formula(val drawable: Drawable, val width: Int, val height: Int, val depth: Int)

    private val cache = LruCache<String, Any>(256)
    private val invalid = Any()
    @Volatile private var ready = false

    fun init(ctx: Context) {
        ready = runCatching { JLatexMathAndroid.init(ctx.applicationContext) }.isSuccess
        // The very first formula loads JLaTeXMath's fonts and tables: on the main thread that was
        // a frame of 100–200 ms when a page with a formula first showed. Done here, aside, once.
        if (ready) Thread({
            val t = android.os.SystemClock.uptimeMillis()
            drawable("\\frac{a}{b} + \\sqrt{x^2} + \\int_0^1 \\sum_{n} \\alpha_n \\, dx", 32f, 0xFF111114.toInt(), true)
            android.util.Log.i(N0te.TAG, "formulas ready in ${android.os.SystemClock.uptimeMillis() - t} ms")
        }, "n0te-tex").apply { priority = Thread.MIN_PRIORITY + 1 }.start()
    }

    /** Whether formulas can be drawn at all (JLaTeXMath loaded). */
    val usable get() = ready

    /** One formula built at a time (the warm-up above runs aside of the UI). */
    private val building = Any()

    fun drawable(latex: String, size: Float, color: Int, display: Boolean): Formula? {
        if (!ready || latex.isBlank()) return null
        val key = "$display|${(size * 4).toInt()}|$color|$latex"
        cache.get(key)?.let { return it as? Formula }
        val f = synchronized(building) {
            runCatching {
                val tex = TexPrep.prepare(latex)
                val d = JLatexMathDrawable.builder(if (display) "\\displaystyle $tex" else tex).textSize(size).color(color).padding(0).build()
                d.setBounds(0, 0, d.intrinsicWidth, d.intrinsicHeight)
                Formula(d, d.intrinsicWidth, d.intrinsicHeight, d.icon().iconDepth)
            }.getOrNull()
        }
        cache.put(key, f ?: invalid)
        return f
    }
}

/** A formula drawn in place of its source (size and colour follow the text around it). */
open class MathSpan(private val latex: String, private val display: Boolean) : ReplacementSpan() {
    private fun formula(paint: Paint) = TexMath.drawable(latex, paint.textSize * (if (display) 1.15f else 1f), paint.color, display)

    /** What shows when JLaTeXMath can't read the formula: its source behind a warning sign. */
    private val failed get() = if (TexMath.usable) "⚠ $latex" else latex

    override fun getSize(paint: Paint, text: CharSequence?, start: Int, end: Int, fm: Paint.FontMetricsInt?): Int {
        val f = formula(paint) ?: return paint.measureText(failed).toInt()
        if (fm != null) {
            paint.getFontMetricsInt(fm)
            val ascent = -(f.height - f.depth)
            if (ascent < fm.ascent) { fm.ascent = ascent; fm.top = ascent }
            if (f.depth > fm.descent) { fm.descent = f.depth; fm.bottom = f.depth }
        }
        return f.width
    }

    override fun draw(canvas: Canvas, text: CharSequence?, start: Int, end: Int, x: Float, top: Int, y: Int, bottom: Int, paint: Paint) {
        val f = formula(paint)
        if (f == null) {
            // Visibly not a formula (the accent colour), so a typo in it gets noticed.
            val p = if (TexMath.usable) Paint(paint).apply { color = Ui.Red.toArgb() } else paint
            canvas.drawText(failed, x, y.toFloat(), p)
            return
        }
        canvas.save()
        canvas.translate(x, (y - (f.height - f.depth)).toFloat())
        f.drawable.draw(canvas)
        canvas.restore()
    }
}
