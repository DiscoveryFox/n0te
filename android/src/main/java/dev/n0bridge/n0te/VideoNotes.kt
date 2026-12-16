package dev.n0bridge.n0te

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import androidx.compose.ui.graphics.toArgb
import uniffi.n0te_ffi.FfiTextBox
import uniffi.n0te_ffi.FfiVideoRef
import uniffi.n0te_ffi.FfiVideoRefKind

/**
 * pkg2 V: video notes on the pages (core `video`): timestamp chips (text boxes that name a video
 * and a time) drawn as pills, the stills' "▶ 12:34" badges, a video's play button and its name
 * on its frame; what a tap there means. The desktop draws the same (crates/desktop/src/video).
 */
object VideoNotes {
    /** Chips by their text box's id: (video, time). Filled as pages are read ([refs]). */
    private val chips = HashMap<String, Pair<String, Double>>()
    /** Each sheet's video objects as read at its version. */
    private val read = java.util.WeakHashMap<SheetState, Pair<Int, List<FfiVideoRef>>>()
    /** The frame the player shows in (its picture is under the player): no button there. */
    var docked: String? = null
    /** A video's name and where "Weiter" goes, by id (the player keeps it current). */
    var labelOf: (String) -> Pair<String, Double>? = { null }

    fun chipOf(id: String): Pair<String, Double>? = chips[id]

    /** The sheet's chips, stills and videos (read again when it changed). */
    fun refs(st: SheetState): List<FfiVideoRef> {
        val h = st.handle ?: return emptyList()
        read[st]?.let { (v, r) -> if (v == st.version) return r }
        val r = runCatching { h.videoRefs() }.getOrDefault(emptyList())
        read[st] = st.version to r
        for (x in r) if (x.kind == FfiVideoRefKind.CHIP) chips[x.id] = x.video to x.t
        return r
    }

    /** As [refs], without reading (what was read last). */
    private fun known(st: SheetState): List<FfiVideoRef> = read[st]?.second.orEmpty()

    private val fill = Paint(Paint.ANTI_ALIAS_FLAG)
    private val line = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }
    private val label = Paint(Paint.ANTI_ALIAS_FLAG or Paint.SUBPIXEL_TEXT_FLAG)
    private val tri = Path()
    private val boxes = HashMap<Long, FloatArray>()

    /** A chip's size (w, h) at its font size [size] for time [t]. */
    fun chipSize(t: Double, size: Float): Pair<Float, Float> {
        val key = (t * 10).toLong()
        val b = boxes.getOrPut(key) { uniffi.n0te_ffi.videoChipBox(t).toFloatArray() }
        val k = size / b[2]
        return b[0] * k to b[1] * k
    }

    /** Where chip [b] lies on its page. */
    fun chipRect(b: FfiTextBox, t: Double): RectF {
        val (w, h) = chipSize(t, b.size)
        return RectF(b.x, b.y, b.x + w, b.y + h)
    }

    private fun accent(): Int = Ui.Red.toArgb()

    private fun withAlpha(c: Int, a: Float) = (c and 0x00FFFFFF) or ((a * 255).toInt().coerceIn(0, 255) shl 24)

    /** A play triangle pointing right, its left edge at [x], [s] tall, centred on [cy]. */
    private fun triangle(x: Float, cy: Float, s: Float): Path = tri.apply {
        reset(); moveTo(x, cy - s / 2f); lineTo(x + s * 0.85f, cy); lineTo(x, cy + s / 2f); close()
    }

    /** Chip [b] at time [t] as a pill: ▶ and the time in the design's accent. */
    fun drawChip(c: Canvas, b: FfiTextBox, t: Double) {
        val r = chipRect(b, t)
        val a = accent()
        val s = b.size
        fill.color = withAlpha(a, 0.12f)
        c.drawRoundRect(r, r.height() / 2f, r.height() / 2f, fill)
        line.color = withAlpha(a, 0.45f)
        line.strokeWidth = s * 0.07f
        c.drawRoundRect(r, r.height() / 2f, r.height() / 2f, line)
        fill.color = a
        val x = r.left + s * 0.7f
        c.drawPath(triangle(x, r.centerY(), s * 0.8f), fill)
        label.color = a
        label.textSize = s
        label.typeface = android.graphics.Typeface.MONOSPACE
        c.drawText(uniffi.n0te_ffi.videoFmtTime(t), x + s * 0.68f + s * 0.4f, r.centerY() + s * 0.36f, label)
    }

    /** A still's badge on [im] (page points) at [scale] view px per point: its box. */
    private fun badgeRect(im: uniffi.n0te_ffi.FfiImage, scale: Float, density: Float): RectF {
        val k = density / scale
        return RectF(im.x + 6f * k, im.y + im.h - 30f * k, im.x + 6f * k + 84f * k, im.y + im.h - 6f * k)
    }

    /** A video's play button on its frame [im]. */
    private fun playRect(im: uniffi.n0te_ffi.FfiImage, scale: Float, density: Float): RectF {
        val r = 32f * density / scale
        return RectF(im.x + im.w / 2f - r, im.y + im.h / 2f - r, im.x + im.w / 2f + r, im.y + im.h / 2f + r)
    }

    /** Over page [p]'s ink (canvas in world coordinates): the stills' badges, the videos' play buttons and names. */
    fun overlays(c: Canvas, p: Placed, st: SheetState, scale: Float, density: Float) {
        val refs = known(st)
        if (refs.isEmpty()) return
        val k = density / scale
        c.save()
        c.translate(p.rect.left, p.rect.top)
        for (r in refs) {
            val im = st.images.firstOrNull { it.id == r.id } ?: continue
            when (r.kind) {
                FfiVideoRefKind.STILL -> if (im.w * scale >= 60f * density) {
                    val b = badgeRect(im, scale, density)
                    fill.color = withAlpha(0xFF000000.toInt(), 0.65f)
                    c.drawRoundRect(b, b.height() / 2f, b.height() / 2f, fill)
                    fill.color = 0xFFFFFFFF.toInt()
                    c.drawPath(triangle(b.left + 9f * k, b.centerY(), 10f * k), fill)
                    label.color = 0xFFFFFFFF.toInt(); label.textSize = 11f * k; label.typeface = android.graphics.Typeface.MONOSPACE
                    c.drawText(uniffi.n0te_ffi.videoFmtTime(r.t), b.left + 24f * k, b.centerY() + 4f * k, label)
                }
                FfiVideoRefKind.FRAME -> if (r.id != docked && im.w * scale >= 80f * density) {
                    val b = playRect(im, scale, density)
                    fill.color = withAlpha(0xFF000000.toInt(), 0.6f)
                    c.drawOval(b, fill)
                    fill.color = 0xFFFFFFFF.toInt()
                    c.drawPath(triangle(b.centerX() - 9f * k, b.centerY(), 26f * k), fill)
                    labelOf(r.video)?.let { (name, resume) ->
                        val text = if (resume > 0.0) "$name · Weiter bei ${uniffi.n0te_ffi.videoFmtTime(resume)}" else name
                        label.color = 0xFFFFFFFF.toInt(); label.textSize = 12f * k; label.typeface = android.graphics.Typeface.DEFAULT
                        val maxW = im.w - 24f * k
                        val shown = if (label.measureText(text) > maxW) text.take((text.length * maxW / label.measureText(text)).toInt().coerceAtLeast(1) - 1) + "…" else text
                        val w = label.measureText(shown)
                        val lb = RectF(im.x + 6f * k, im.y + im.h - 28f * k, im.x + 6f * k + w + 16f * k, im.y + im.h - 6f * k)
                        fill.color = withAlpha(0xFF000000.toInt(), 0.6f)
                        c.drawRoundRect(lb, 6f * k, 6f * k, fill)
                        c.drawText(shown, lb.left + 8f * k, lb.centerY() + 4f * k, label)
                    }
                }
                else -> {}
            }
        }
        c.restore()
    }

    /** What a tap on a page can hit. */
    sealed class Hit {
        data class Jump(val video: String, val t: Double) : Hit()
        data class Open(val video: String, val sheet: String, val frame: String) : Hit()
    }

    /** What is at page point (lx, ly) of [p] (sheet [st]) at [scale] view px per point. */
    fun hit(p: Placed, st: SheetState, lx: Float, ly: Float, scale: Float, density: Float): Hit? {
        val slop = 4f * density / scale
        for (b in st.texts) {
            val (video, t) = chips[b.id] ?: continue
            if (known(st).none { it.id == b.id }) continue
            val r = chipRect(b, t).apply { inset(-slop, -slop) }
            if (r.contains(lx, ly)) return Hit.Jump(video, t)
        }
        for (r in known(st)) {
            val im = st.images.firstOrNull { it.id == r.id } ?: continue
            when (r.kind) {
                FfiVideoRefKind.STILL -> if (im.w * scale >= 60f * density && badgeRect(im, scale, density).apply { inset(-slop, -slop) }.contains(lx, ly)) return Hit.Jump(r.video, r.t)
                FfiVideoRefKind.FRAME -> if (r.id != docked && im.w * scale >= 80f * density && playRect(im, scale, density).contains(lx, ly)) return Hit.Open(r.video, p.sheetId, r.id)
                else -> {}
            }
        }
        return null
    }

    /** The picture a video page shows until its video has one: dark, 16:9, a play sign. */
    fun placeholder(): ByteArray {
        val bmp = Bitmap.createBitmap(480, 270, Bitmap.Config.ARGB_8888)
        val c = Canvas(bmp)
        c.drawColor(0xFF202026.toInt())
        val p = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xFFEBEBF0.toInt() }
        c.drawPath(Path().apply { moveTo(222f, 106f); lineTo(270f, 135f); lineTo(222f, 164f); close() }, p)
        val out = java.io.ByteArrayOutputStream()
        bmp.compress(Bitmap.CompressFormat.JPEG, 85, out)
        bmp.recycle()
        return out.toByteArray()
    }
}
