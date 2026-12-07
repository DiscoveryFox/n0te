package dev.n0bridge.n0te

import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import uniffi.n0te_ffi.FfiTape
import kotlin.math.abs
import kotlin.math.hypot

/**
 * Masking tape ("Abdeckband", see the core's tape.rs): bands laid over a page that hide what is
 * under them until tapped. Whether a band is open is the page view's own business (not stored,
 * not synced): every notebook opens with all of them covering. Drawn over the page's content,
 * in sheet points; never in PDFs or page pictures.
 */
object Tapes {
    /** An open band's fill (0..255; it is outlined too), as the core says. */
    val openAlpha: Int by lazy { runCatching { uniffi.n0te_ffi.tapeOpenAlpha().toInt() }.getOrDefault(64).coerceIn(0, 255) }

    /** Line widths (sheet points): the stripes on covering tape, the outline of open tape. */
    const val STRIPE_W = 1.2f
    const val OUTLINE_W = 1f

    /**
     * Whether (x, y) lies on band [t], [tol] points around counted in (as the core's
     * Tape::contains: along the line from its start to its end, half its width to each side).
     */
    fun contains(t: FfiTape, x: Float, y: Float, tol: Float): Boolean {
        val len = hypot(t.x1 - t.x0, t.y1 - t.y0)
        val dx = if (len > 1e-6f) (t.x1 - t.x0) / len else 1f
        val dy = if (len > 1e-6f) (t.y1 - t.y0) / len else 0f
        val px = x - t.x0; val py = y - t.y0
        val along = px * dx + py * dy
        val across = -px * dy + py * dx
        return along >= -tol && along <= len + tol && abs(across) <= t.w / 2f + tol
    }

    /** The topmost band at (x, y) of [tapes] (bottom to top), leaving out [skip]; null if none. */
    fun topAt(tapes: List<FfiTape>, x: Float, y: Float, tol: Float, skip: Set<String> = emptySet()): String? =
        tapes.lastOrNull { it.id !in skip && contains(it, x, y, tol) }?.id

    /** The bands an eraser circle (x, y, radius [r]) touches, leaving out [skip]. */
    fun touched(tapes: List<FfiTape>, x: Float, y: Float, r: Float, skip: Set<String> = emptySet()): List<String> =
        tapes.filter { it.id !in skip && contains(it, x, y, r.coerceAtLeast(0f)) }.map { it.id }

    // Made when first drawn (the JVM tests use the geometry above without Android's graphics).
    private val fill by lazy { Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL } }
    private val line by lazy { Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE; strokeCap = Paint.Cap.BUTT; strokeJoin = Paint.Join.MITER } }
    private val path by lazy { Path() }

    /**
     * Band [t] on [c] (sheet points; main thread). Covering: opaque in its colour with its
     * stripes; open: a light wash of its colour and a thin outline, so what is under it reads.
     */
    fun draw(c: Canvas, t: FfiTape, open: Boolean) {
        val k = t.corners
        if (k.size < 8) return
        path.rewind()
        path.moveTo(k[0], k[1])
        var i = 2
        while (i + 1 < k.size) { path.lineTo(k[i], k[i + 1]); i += 2 }
        path.close()
        val colour = t.color.toInt() or 0xFF000000.toInt()
        if (open) {
            fill.color = (colour and 0x00FFFFFF) or (openAlpha shl 24)
            c.drawPath(path, fill)
            line.color = colour
            line.strokeWidth = OUTLINE_W
            c.drawPath(path, line)
        } else {
            fill.color = colour
            c.drawPath(path, fill)
            line.color = t.stripeColor.toInt()
            line.strokeWidth = STRIPE_W
            val s = t.stripes
            var j = 0
            while (j + 3 < s.size) { c.drawLine(s[j], s[j + 1], s[j + 2], s[j + 3], line); j += 4 }
        }
    }
}
