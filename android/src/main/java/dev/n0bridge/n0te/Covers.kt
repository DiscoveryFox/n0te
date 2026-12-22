package dev.n0bridge.n0te

import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.unit.dp

/** A notebook's first page as saved when it was last closed (the library's and the split menu's cover). */
fun coverThumb(id: String) = java.io.File(java.io.File(N0te.root.parentFile, "thumbs"), "$id.png")

/**
 * Covers decoded lately (by notebook and file time), 16 MB: a card scrolled back into view shows
 * its cover at once instead of decoding it again (they popped in, one after the other).
 */
private val covers = object : android.util.LruCache<String, androidx.compose.ui.graphics.ImageBitmap>(16 shl 20) {
    override fun sizeOf(key: String, value: androidx.compose.ui.graphics.ImageBitmap) = value.width * value.height * 4
}

/**
 * A cover: the first page (saved when the notebook was last closed) or a preset — dot grid,
 * the title's initial in dots, stripes, or a colour.
 */
@Composable
fun CoverArt(cover: String, title: String, id: String, modifier: Modifier, radius: androidx.compose.ui.unit.Dp? = null) {
    val file = coverThumb(id)
    val stamp = file.lastModified()
    val key = "$id@$stamp"
    // 1.0: a kind on a colour (core cover); the kinds before it lay on near-black with the accent.
    val parsed = CoverKinds.parse(cover)
    val page = parsed.kind == "page"
    val col = CoverKinds.colour(parsed.colour)
    val legacy = parsed.colour == "black"
    val ground = if (legacy || col == null) Color(0xFF111113) else CoverKinds.argb(col.rgb)
    val ink = if (legacy || col == null) Ui.Red else CoverKinds.argb(col.ink)
    val plainGround = col?.let { CoverKinds.argb(it.rgb) } ?: Color(0xFF161618)
    val plainInk = col?.let { CoverKinds.argb(it.ink) } ?: Color.White
    val thumb by androidx.compose.runtime.produceState(if (page) covers.get(key) else null, id, stamp, cover) {
        value = if (page) covers.get(key) ?: kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
            runCatching { android.graphics.BitmapFactory.decodeFile(file.path)?.asImageBitmap() }.getOrNull()
        }?.also { covers.put(key, it) } else null
    }
    // (A small picture of it, in a menu, gets corners to its size: [radius].)
    androidx.compose.foundation.Canvas(modifier.clip(RoundedCornerShape(radius ?: maxOf(0f, minOf(Ui.theme.style.card - 8f, 10f)).dp))) {
        val initial = title.trim().firstOrNull { it.isLetterOrDigit() }?.toString() ?: "N"
        fun dotsInitial(color: Color, cellFrac: Float = 0.085f) {
            val cell = size.minDimension * cellFrac
            with(DotFont) { drawDots(initial, androidx.compose.ui.geometry.Offset((size.width - cell * 5) / 2, (size.height - cell * 7) / 2), cell, color) }
        }
        when (parsed.kind) {
            "dots" -> {
                drawRect(ground)
                val step = 14.dp.toPx()
                var y = step / 2
                while (y < size.height) { var x = step / 2; while (x < size.width) { drawCircle(if (legacy) Color(0xFF3A3A40) else ink.copy(alpha = 0.3f), 1.6.dp.toPx(), androidx.compose.ui.geometry.Offset(x, y)); x += step }; y += step }
                drawCircle(ink, 5.dp.toPx(), androidx.compose.ui.geometry.Offset(size.width - step * 1.5f, step * 1.5f))
            }
            "initial" -> {
                drawRect(ground)
                dotsInitial(if (legacy) Color(0xFFF2F2F4) else ink)
                drawCircle(if (legacy) Ui.Red else ink.copy(alpha = 0.7f), 4.dp.toPx(), androidx.compose.ui.geometry.Offset(size.width * 0.78f, size.height * 0.2f))
            }
            "stripes" -> {
                drawRect(ground)
                val w = 10.dp.toPx()
                var x = -size.height
                while (x < size.width) {
                    drawLine(if (legacy) ink else ink.copy(alpha = 0.35f), androidx.compose.ui.geometry.Offset(x, size.height), androidx.compose.ui.geometry.Offset(x + size.height, 0f), w * 0.5f)
                    x += w * 2.2f
                }
            }
            "plain" -> {
                drawRect(plainGround)
                dotsInitial(plainInk.copy(alpha = 0.9f), 0.07f)
            }
            else -> {
                // First page (or plain paper until there is one).
                drawRect(Ui.Paper)
                val t = thumb
                if (t != null) {
                    val k = size.width / t.width
                    drawImage(t, dstSize = androidx.compose.ui.unit.IntSize(size.width.toInt(), (t.height * k).toInt()), filterQuality = androidx.compose.ui.graphics.FilterQuality.Medium)
                } else {
                    var y = 26.dp.toPx()
                    repeat(6) { drawLine(Color(0xFFE3E7EE), androidx.compose.ui.geometry.Offset(14.dp.toPx(), y), androidx.compose.ui.geometry.Offset(size.width - 14.dp.toPx(), y), 1.dp.toPx()); y += 18.dp.toPx() }
                }
            }
        }
    }
}

/** When something happened, as a short German phrase ("vor 5 min", "gestern", "3. Nov."). */
fun timeAgo(ms: Long): String {
    val s = (System.currentTimeMillis() - ms) / 1000
    return when {
        s < 60 -> "gerade eben"
        s < 3600 -> "vor ${s / 60} min"
        s < 86_400 -> "vor ${s / 3600} h"
        s < 2 * 86_400 -> "gestern"
        s < 14 * 86_400 -> "vor ${s / 86_400} Tagen"
        else -> java.text.SimpleDateFormat("d. MMM", java.util.Locale.GERMAN).format(java.util.Date(ms))
    }
}
