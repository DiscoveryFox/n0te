package dev.n0bridge.n0te

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/** Line icons drawn on a 24-unit grid (thin, even strokes: the Nothing look). */
enum class Glyph { BUCKET, LOUPE, ARROW_LEFT, ARROW_RIGHT, RETURN, CLOSE, BACK, PEN, MARKER, ERASER, LASSO, UNDO, REDO, HAND, PLUS, MENU, SEND, TRASH, CHECK, PDF, RULER, BOARD, DOWN, LEFT, RIGHT, GROUP, SHARE, LAPTOP, TABLET, PAGE, UP_ARROW, DOWN_ARROW, SETTINGS, PIPETTE, LOCK, UNLOCK, COPY, CUT, PASTE, LASER, TEXT, SPACE, HEADING, SEARCH, PLOT, FOLDER, TAG, PIN, HOME, MARK, LIST, GRID, SPLIT, STAR, MAXIMIZE, RESTORE, SWAP, SET_SQUARE, PROTRACTOR, COMPASS, FORWARD, RELOAD, CAMERA, GLOBE, LINK, CROP, TAPE, SYNCED, UNSYNCED, FAVORITE, PICTURE, NEW_FOLDER, CAST, WEB_PAGE, PRIVATE, BOOK, SPEAKER, TRANSLATE, PLAY, PAUSE, VIDEO, CLOCK, MORE, FORMULA, TO_TEXT, STRAIGHTEN, LINE, RECT_SELECT, PAGE_ADD, PERSON, SHIELD, QR, EYE, DROP,
    // 1.0 Einstellungen (core glyphs.rs draws the same): the areas, the counter's minus, a field's ⌄.
    CLOUD, PALETTE, TOOLBAR, WAND, INFO, MINUS, CHEVRON_DOWN,
    // 1.0 Leisten (pkg L): the bar's grip, a timer, friends, a gap, a divider.
    GRIP, TIMER, PEOPLE, GAP, DIVIDER,
    // 1.0 Freunde (pkg F2): the nudge, a muted conversation, a note on a page.
    BELL, BELL_OFF, NOTE,
    // The short signs under a friend's message.
    THUMB_UP, HEART, QUESTION, SMILE }

@Composable
fun GlyphIcon(g: Glyph, tint: Color, size: Dp = 22.dp) {
    Canvas(Modifier.size(size)) {
        val k = this.size.minDimension / 24f
        // The design's icons (core look::Icons, the same as glyphs.rs svg_styled): stroke, and
        // pixel (square ends on a grid) or hand-drawn points.
        val look = Ui.look
        val units = IconArt.units(look.iconStroke)
        val pixel = look.iconStyle == "pixel"
        val st = if (pixel) Stroke(width = units * k, cap = StrokeCap.Square, join = StrokeJoin.Miter) else Stroke(width = units * k, cap = StrokeCap.Round, join = StrokeJoin.Round)
        var point = 0
        val seed = Chrome.seed(g.name)
        fun p(vararg xy: Float): Path = Path().apply {
            var i = 0
            while (i + 1 < xy.size) {
                var x = xy[i]; var y = xy[i + 1]
                if (pixel) { x = IconArt.snap(x); y = IconArt.snap(y) }
                else if (look.iconStyle == "hand") { x += IconArt.HAND * IconArt.wobble(seed, 2 * point); y += IconArt.HAND * IconArt.wobble(seed, 2 * point + 1) }
                point++
                if (i == 0) moveTo(x * k, y * k) else lineTo(x * k, y * k)
                i += 2
            }
        }
        fun line(vararg xy: Float) = drawPath(p(*xy), tint, style = st)
        when (g) {
            Glyph.BACK -> line(15f, 5f, 8f, 12f, 15f, 19f)
            Glyph.PEN -> { line(5f, 19f, 6f, 15f, 16f, 5f, 19f, 8f, 9f, 18f, 5f, 19f); line(14f, 7f, 17f, 10f) }
            Glyph.MARKER -> { line(7f, 17f, 7f, 11f, 13f, 5f, 19f, 11f, 13f, 17f, 7f, 17f); line(5f, 20f, 19f, 20f) }
            Glyph.ERASER -> { line(9f, 19f, 4f, 14f, 13f, 5f, 20f, 12f, 13f, 19f, 9f, 19f); line(8.5f, 9.5f, 15.5f, 16.5f); line(13f, 19f, 20f, 19f) }
            Glyph.LASSO -> {
                drawOval(tint, topLeft = Offset(4f * k, 4f * k), size = Size(16f * k, 11f * k), style = Stroke(width = units * k, cap = StrokeCap.Round, pathEffect = androidx.compose.ui.graphics.PathEffect.dashPathEffect(floatArrayOf(3f * k, 2.6f * k))))
                line(9f, 15f, 8f, 20f)
            }
            Glyph.UNDO -> { line(9f, 6f, 5f, 10f, 9f, 14f); arcBack(k, tint, st, flip = false) }
            Glyph.REDO -> { line(15f, 6f, 19f, 10f, 15f, 14f); arcBack(k, tint, st, flip = true) }
            Glyph.HAND -> { line(8f, 13f, 8f, 6f); line(11f, 12f, 11f, 4f); line(14f, 12f, 14f, 5f); line(17f, 13f, 17f, 8f); line(17f, 13f, 17f, 15f, 14f, 20f, 9f, 20f, 5f, 15f, 6f, 13f, 8f, 15f) }
            Glyph.PLUS -> { line(12f, 5f, 12f, 19f); line(5f, 12f, 19f, 12f) }
            Glyph.MENU -> { line(5f, 7f, 19f, 7f); line(5f, 12f, 19f, 12f); line(5f, 17f, 13f, 17f) }
            Glyph.SEND -> { line(4f, 12f, 20f, 4f, 15f, 20f, 11f, 13f, 4f, 12f); line(11f, 13f, 20f, 4f) }
            Glyph.TRASH -> { line(5f, 7f, 19f, 7f); line(7f, 7f, 8f, 20f, 16f, 20f, 17f, 7f); line(10f, 7f, 10f, 4f, 14f, 4f, 14f, 7f) }
            Glyph.CHECK -> line(5f, 12f, 10f, 17f, 19f, 7f)
            // The writing pad: the pen (the same as the pen tool's) writing into a box.
            Glyph.LOUPE -> {
                line(2.5f, 12f, 13f, 12f)
                line(21.5f, 16f, 21.5f, 21f, 2.5f, 21f, 2.5f, 12f)
                line(5.5f, 17.5f, 7.5f, 15.5f, 9.5f, 17.5f, 11f, 16.5f)
                line(12f, 17.2f, 12.72f, 14.32f, 19.92f, 7.12f, 22.08f, 9.28f, 14.88f, 16.48f, 12f, 17.2f)
                line(18.48f, 8.56f, 20.64f, 10.72f)
            }
            Glyph.ARROW_LEFT -> { line(19f, 12f, 5f, 12f); line(11f, 6f, 5f, 12f, 11f, 18f) }
            Glyph.ARROW_RIGHT -> { line(5f, 12f, 19f, 12f); line(13f, 6f, 19f, 12f, 13f, 18f) }
            Glyph.RETURN -> { line(19f, 5f, 19f, 14f, 6f, 14f); line(10f, 10f, 6f, 14f, 10f, 18f) }
            Glyph.CLOSE -> { line(6f, 6f, 18f, 18f); line(18f, 6f, 6f, 18f) }
            Glyph.RULER -> { line(3f, 15f, 15f, 3f, 21f, 9f, 9f, 21f, 3f, 15f); line(7f, 11f, 9f, 13f); line(10f, 8f, 12f, 10f); line(13f, 5f, 15f, 7f) }
            Glyph.BOARD -> { line(4f, 5f, 20f, 5f, 20f, 19f, 4f, 19f, 4f, 5f); line(8f, 15f, 11f, 10f, 14f, 13f, 17f, 9f) }
            Glyph.DOWN -> { line(5f, 4f, 19f, 4f, 19f, 12f, 5f, 12f, 5f, 4f); line(12f, 14f, 12f, 21f); line(9f, 18f, 12f, 21f, 15f, 18f) }
            Glyph.LEFT -> { line(10f, 4f, 20f, 4f, 20f, 20f, 10f, 20f, 10f, 4f); line(8f, 12f, 2f, 12f); line(5f, 9f, 2f, 12f, 5f, 15f) }
            Glyph.RIGHT -> { line(4f, 4f, 14f, 4f, 14f, 20f, 4f, 20f, 4f, 4f); line(16f, 12f, 22f, 12f); line(19f, 9f, 22f, 12f, 19f, 15f) }
            Glyph.GROUP -> { line(3f, 7f, 9f, 7f, 11f, 9f, 21f, 9f, 21f, 19f, 3f, 19f, 3f, 7f); line(3f, 12f, 21f, 12f) }
            Glyph.SHARE -> { line(12f, 3f, 12f, 15f); line(8f, 7f, 12f, 3f, 16f, 7f); line(6f, 11f, 4f, 11f, 4f, 21f, 20f, 21f, 20f, 11f, 18f, 11f) }
            Glyph.LAPTOP -> { line(5f, 6f, 19f, 6f, 19f, 15f, 5f, 15f, 5f, 6f); line(2f, 18f, 22f, 18f) }
            Glyph.TABLET -> { line(6f, 3f, 18f, 3f, 18f, 21f, 6f, 21f, 6f, 3f); drawCircle(tint, 1.1f * k, Offset(12f * k, 17.6f * k)) }
            Glyph.PAGE -> { line(6f, 3f, 18f, 3f, 18f, 21f, 6f, 21f, 6f, 3f); line(9f, 8f, 15f, 8f); line(9f, 12f, 15f, 12f); line(9f, 16f, 13f, 16f) }
            Glyph.SETTINGS -> {
                // Gear: ring with six teeth.
                drawCircle(tint, 3.2f * k, Offset(12f * k, 12f * k), style = st)
                drawCircle(tint, 6.6f * k, Offset(12f * k, 12f * k), style = st)
                for (i in 0 until 6) {
                    val a = Math.toRadians(i * 60.0)
                    val c = kotlin.math.cos(a).toFloat(); val sn = kotlin.math.sin(a).toFloat()
                    line(12f + 6.6f * c, 12f + 6.6f * sn, 12f + 9f * c, 12f + 9f * sn)
                }
            }
            Glyph.PIPETTE -> { line(5f, 19f, 6f, 16f, 13f, 9f, 15f, 11f, 8f, 18f, 5f, 19f); line(12f, 8f, 16f, 12f); line(14f, 10f, 17f, 7f, 18.5f, 5.5f) ; drawCircle(tint, 2.2f * k, Offset(17.6f * k, 6.4f * k), style = st) }
            Glyph.LOCK -> { line(6f, 11f, 18f, 11f, 18f, 20f, 6f, 20f, 6f, 11f); line(8.5f, 11f, 8.5f, 8f); line(15.5f, 11f, 15.5f, 8f); drawArc(tint, 180f, 180f, false, Offset(8.5f * k, 4.5f * k), Size(7f * k, 7f * k), style = st) }
            Glyph.UNLOCK -> { line(6f, 11f, 18f, 11f, 18f, 20f, 6f, 20f, 6f, 11f); line(8.5f, 11f, 8.5f, 8f); drawArc(tint, 180f, 160f, false, Offset(8.5f * k, 4.5f * k), Size(7f * k, 7f * k), style = st) }
            Glyph.COPY -> { line(9f, 8f, 19f, 8f, 19f, 20f, 9f, 20f, 9f, 8f); line(5f, 16f, 5f, 4f, 15f, 4f) }
            Glyph.CUT -> {
                drawCircle(tint, 2.8f * k, Offset(7f * k, 17f * k), style = st); drawCircle(tint, 2.8f * k, Offset(17f * k, 17f * k), style = st)
                line(9f, 15f, 17f, 4f); line(15f, 15f, 7f, 4f)
            }
            Glyph.PASTE -> { line(7f, 5f, 5f, 5f, 5f, 21f, 19f, 21f, 19f, 5f, 17f, 5f); line(9f, 3f, 15f, 3f, 15f, 7f, 9f, 7f, 9f, 3f); line(9f, 13f, 15f, 13f); line(9f, 17f, 13f, 17f) }
            // The paint bucket: a tipped pail pouring a drop.
            Glyph.BUCKET -> { line(5f, 11f, 11f, 5f, 18f, 12f, 12f, 18f, 5f, 11f); line(5f, 11f, 18f, 12f); line(19f, 14f, 20f, 17f, 19f, 19f, 18f, 17f, 19f, 14f) }
            Glyph.LASER -> { drawCircle(tint, 3f * k, Offset(16f * k, 8f * k)); line(4f, 20f, 13f, 11f); line(16f, 2f, 16f, 3.5f); line(22f, 8f, 20.5f, 8f); line(20.2f, 3.8f, 19.2f, 4.8f) }
            Glyph.TEXT -> { line(5f, 7f, 5f, 4.5f, 19f, 4.5f, 19f, 7f); line(12f, 4.5f, 12f, 19.5f); line(9f, 19.5f, 15f, 19.5f) }
            Glyph.UP_ARROW -> { line(12f, 20f, 12f, 4f); line(6f, 10f, 12f, 4f, 18f, 10f) }
            Glyph.DOWN_ARROW -> { line(12f, 4f, 12f, 20f); line(6f, 14f, 12f, 20f, 18f, 14f) }
            // A coordinate system with a curve.
            Glyph.PLOT -> { line(4f, 3.5f, 4f, 20f, 20.5f, 20f); line(6.5f, 5f, 9f, 12.5f, 12f, 16f, 15f, 12.5f, 17.5f, 5f) }
            // A heading: an H over a line.
            Glyph.HEADING -> { line(6f, 4f, 6f, 16f); line(15f, 4f, 15f, 16f); line(6f, 10f, 15f, 10f); line(4f, 20.5f, 20f, 20.5f) }
            // A folder: tab on the left, the body below it.
            Glyph.FOLDER -> line(3f, 18f, 3f, 6f, 9f, 6f, 11f, 8.5f, 21f, 8.5f, 21f, 18f, 3f, 18f)
            // A tag: a label with a hole, its point to the left.
            Glyph.TAG -> { line(11f, 4f, 20f, 4f, 20f, 13f, 11.5f, 21.5f, 2.5f, 12.5f, 11f, 4f); drawCircle(tint, 1.4f * k, Offset(16f * k, 8f * k), style = st) }
            // A house: roof and walls with a door.
            Glyph.HOME -> { line(3.5f, 11f, 12f, 4f, 20.5f, 11f); line(6f, 9.5f, 6f, 20f, 18f, 20f, 18f, 9.5f); line(10f, 20f, 10f, 14.5f, 14f, 14.5f, 14f, 20f) }
            // A bookmark ribbon.
            Glyph.MARK -> line(7f, 3.5f, 17f, 3.5f, 17f, 20.5f, 12f, 16f, 7f, 20.5f, 7f, 3.5f)
            // Rows: the list view.
            Glyph.LIST -> { line(9f, 6f, 20f, 6f); line(9f, 12f, 20f, 12f); line(9f, 18f, 20f, 18f); line(4f, 6f, 5f, 6f); line(4f, 12f, 5f, 12f); line(4f, 18f, 5f, 18f) }
            // Tiles: the grid view.
            Glyph.GRID -> { line(4f, 4f, 10.5f, 4f, 10.5f, 10.5f, 4f, 10.5f, 4f, 4f); line(13.5f, 4f, 20f, 4f, 20f, 10.5f, 13.5f, 10.5f, 13.5f, 4f); line(4f, 13.5f, 10.5f, 13.5f, 10.5f, 20f, 4f, 20f, 4f, 13.5f); line(13.5f, 13.5f, 20f, 13.5f, 20f, 20f, 13.5f, 20f, 13.5f, 13.5f) }
            // A pin: head, body, point.
            Glyph.PIN -> { line(9f, 3.5f, 15f, 3.5f); line(10f, 3.5f, 10f, 9f, 7f, 13f, 17f, 13f, 14f, 9f, 14f, 3.5f); line(12f, 13f, 12f, 20.5f) }
            // The web page's bar (core glyphs.rs draws the same).
            Glyph.FORWARD -> line(9f, 5f, 16f, 12f, 9f, 19f)
            Glyph.RELOAD -> { drawArc(tint, 20f, 300f, false, Offset(5f * k, 5f * k), Size(14f * k, 14f * k), style = st); line(18f, 4.3f, 18f, 8.3f, 14.1f, 7.6f) }
            Glyph.CAMERA -> { line(3f, 8f, 7f, 8f, 9f, 5.5f, 15f, 5.5f, 17f, 8f, 21f, 8f, 21f, 19f, 3f, 19f, 3f, 8f); drawCircle(tint, 3.5f * k, Offset(12f * k, 13f * k), style = st) }
            Glyph.GLOBE -> {
                drawCircle(tint, 8.5f * k, Offset(12f * k, 12f * k), style = st)
                drawOval(tint, topLeft = Offset(8f * k, 3.5f * k), size = Size(8f * k, 17f * k), style = st)
                line(3.5f, 12f, 20.5f, 12f); line(5.2f, 7.8f, 18.8f, 7.8f); line(5.2f, 16.2f, 18.8f, 16.2f)
            }
            Glyph.LINK -> { drawOval(tint, topLeft = Offset(2.5f * k, 8f * k), size = Size(11f * k, 8f * k), style = st); drawOval(tint, topLeft = Offset(10.5f * k, 8f * k), size = Size(11f * k, 8f * k), style = st) }
            Glyph.CROP -> { line(7f, 3f, 7f, 17f, 21f, 17f); line(3f, 7f, 17f, 7f, 17f, 21f) }
            // Masking tape: a band with torn ends and two stripes (core glyphs.rs draws the same).
            Glyph.TAPE -> {
                line(4f, 8f, 20f, 8f); line(4f, 16f, 20f, 16f)
                line(4f, 8f, 6f, 10f, 4f, 12f, 6f, 14f, 4f, 16f); line(20f, 8f, 18f, 10f, 20f, 12f, 18f, 14f, 20f, 16f)
                line(9f, 10f, 11f, 14f); line(13f, 10f, 15f, 14f)
            }
            // Synced: a check in a circle. Not yet: two arrows going round.
            Glyph.SYNCED -> { drawCircle(tint, 8.5f * k, Offset(12f * k, 12f * k), style = st); line(8f, 12.3f, 11f, 15.2f, 16.2f, 9.4f) }
            Glyph.UNSYNCED -> {
                drawArc(tint, 200f, 130f, false, Offset(5f * k, 5f * k), Size(14f * k, 14f * k), style = st); line(18.2f, 4.9f, 18.1f, 8.5f, 14.9f, 6.8f)
                drawArc(tint, 20f, 130f, false, Offset(5f * k, 5f * k), Size(14f * k, 14f * k), style = st); line(5.8f, 19.1f, 5.9f, 15.5f, 9.1f, 17.2f)
            }
            Glyph.SEARCH -> { drawCircle(tint, 6.5f * k, Offset(10.5f * k, 10.5f * k), style = st); line(15.3f, 15.3f, 20.5f, 20.5f) }
            // A favourite to add: a small star with a plus (the "+" alone means insert).
            Glyph.FAVORITE -> {
                line(8.4f, 2.45f, 10.05f, 6.48f, 14.39f, 6.8f, 11.06f, 9.62f, 12.1f, 13.85f, 8.4f, 11.55f, 4.7f, 13.85f, 5.74f, 9.62f, 2.41f, 6.8f, 6.76f, 6.48f, 8.4f, 2.45f)
                line(18f, 13.5f, 18f, 20.5f); line(14.5f, 17f, 21.5f, 17f)
            }
            // A new folder: the folder with a plus inside.
            Glyph.NEW_FOLDER -> { line(3f, 18f, 3f, 6f, 9f, 6f, 11f, 8.5f, 21f, 8.5f, 21f, 18f, 3f, 18f); line(12f, 10.75f, 12f, 15.75f); line(9.5f, 13.25f, 14.5f, 13.25f) }
            // Shared with guests: a screen sending from its corner (core glyphs.rs draws the same).
            Glyph.CAST -> {
                line(3f, 9f, 3f, 5f, 21f, 5f, 21f, 18f, 13f, 18f)
                drawArc(tint, 270f, 90f, false, Offset(-1f * k, 15f * k), Size(8f * k, 8f * k), style = st)
                drawArc(tint, 270f, 90f, false, Offset(-5f * k, 11f * k), Size(16f * k, 16f * k), style = st)
                drawCircle(tint, 1.2f * k, Offset(3.6f * k, 18.4f * k))
            }
            // pkg2 R. The reader view: an open book.
            Glyph.BOOK -> { line(12f, 6.5f, 9f, 5f, 3f, 5f, 3f, 18f, 9f, 18f, 12f, 19.5f); line(12f, 6.5f, 15f, 5f, 21f, 5f, 21f, 18f, 15f, 18f, 12f, 19.5f); line(12f, 6.5f, 12f, 19.5f) }
            // Reading aloud: a speaker with two waves.
            Glyph.SPEAKER -> {
                line(3.5f, 9.5f, 7.5f, 9.5f, 12.5f, 5f, 12.5f, 19f, 7.5f, 14.5f, 3.5f, 14.5f, 3.5f, 9.5f)
                drawArc(tint, -50f, 100f, false, Offset(12f * k, 8.5f * k), Size(7f * k, 7f * k), style = st)
                drawArc(tint, -50f, 100f, false, Offset(9f * k, 5.5f * k), Size(13f * k, 13f * k), style = st)
            }
            // Translating: a "文" and an "A".
            Glyph.TRANSLATE -> { line(6.5f, 2.5f, 6.5f, 4.5f); line(2.5f, 4.5f, 10.5f, 4.5f); line(4f, 7f, 10f, 14.5f); line(9f, 7f, 3f, 14.5f); line(12.5f, 21f, 16.75f, 10f, 21f, 21f); line(14f, 17.5f, 19.5f, 17.5f) }
            // Reading aloud goes on / waits.
            Glyph.PLAY -> line(8f, 5f, 19f, 12f, 8f, 19f, 8f, 5f)
            Glyph.PAUSE -> { line(9f, 5.5f, 9f, 18.5f); line(15f, 5.5f, 15f, 18.5f) }
            // A picture: a frame with hills and the sun.
            Glyph.PICTURE -> { line(3.5f, 5.5f, 20.5f, 5.5f, 20.5f, 18.5f, 3.5f, 18.5f, 3.5f, 5.5f); line(3.5f, 16.5f, 9f, 11f, 13f, 15f, 15.5f, 12.5f, 20.5f, 17f); drawCircle(tint, 1.6f * k, Offset(15.5f * k, 9.2f * k), style = st) }
            // Insert space: lines of writing pushed apart, arrows up and down from the gap.
            Glyph.SPACE -> { line(4f, 3.5f, 20f, 3.5f); line(4f, 20.5f, 20f, 20.5f); line(12f, 11f, 12f, 7f); line(9.5f, 9f, 12f, 6.5f, 14.5f, 9f); line(12f, 13f, 12f, 17f); line(9.5f, 15f, 12f, 17.5f, 14.5f, 15f) }
            // Two pages side by side: open beside.
            Glyph.SPLIT -> { line(3f, 5f, 10.5f, 5f, 10.5f, 19f, 3f, 19f, 3f, 5f); line(13.5f, 5f, 21f, 5f, 21f, 19f, 13.5f, 19f, 13.5f, 5f) }
            // The main pane.
            Glyph.STAR -> line(12f, 3.5f, 14.35f, 9.26f, 20.56f, 9.72f, 15.8f, 13.74f, 17.29f, 19.78f, 12f, 16.5f, 6.71f, 19.78f, 8.2f, 13.74f, 3.44f, 9.72f, 9.65f, 9.26f, 12f, 3.5f)
            // Corners out: alone on the screen; corners in: back beside the other.
            Glyph.MAXIMIZE -> { line(4f, 9f, 4f, 4f, 9f, 4f); line(15f, 4f, 20f, 4f, 20f, 9f); line(20f, 15f, 20f, 20f, 15f, 20f); line(9f, 20f, 4f, 20f, 4f, 15f) }
            Glyph.RESTORE -> { line(9f, 4f, 9f, 9f, 4f, 9f); line(15f, 4f, 15f, 9f, 20f, 9f); line(20f, 15f, 15f, 15f, 15f, 20f); line(4f, 15f, 9f, 15f, 9f, 20f) }
            // The instruments: a Geodreieck (its long side down, the angle scale inside), a
            // protractor (half a circle on its base line) and a compass (two legs from the hinge).
            Glyph.SET_SQUARE -> { line(2.5f, 17f, 21.5f, 17f, 12f, 7.5f, 2.5f, 17f); drawArc(tint, 180f, 180f, false, Offset(8.5f * k, 13.5f * k), Size(7f * k, 7f * k), style = st); line(7f, 17f, 7f, 15.5f); line(17f, 17f, 17f, 15.5f) }
            Glyph.PROTRACTOR -> { drawArc(tint, 180f, 180f, false, Offset(3f * k, 7f * k), Size(18f * k, 18f * k), style = st); line(3f, 16f, 21f, 16f); drawArc(tint, 180f, 180f, false, Offset(9f * k, 13f * k), Size(6f * k, 6f * k), style = st); line(12f, 7f, 12f, 9f); line(5.6f, 9.6f, 7f, 11f); line(18.4f, 9.6f, 17f, 11f) }
            Glyph.COMPASS -> { drawCircle(tint, 1.8f * k, Offset(12f * k, 4.5f * k), style = st); line(11.2f, 6.2f, 6.5f, 20.5f); line(12.8f, 6.2f, 17.5f, 20.5f); line(8.5f, 14.5f, 15.5f, 14.5f) }
            // Swap the two panes: an arrow each way.
            Glyph.SWAP -> { line(4f, 8f, 20f, 8f); line(16f, 4f, 20f, 8f, 16f, 12f); line(20f, 16f, 4f, 16f); line(8f, 12f, 4f, 16f, 8f, 20f) }
            // A web page as a page of the notebook: a page with a globe at its corner.
            Glyph.WEB_PAGE -> {
                line(11.5f, 21f, 4f, 21f, 4f, 3f, 17f, 3f, 17f, 11.5f)
                line(7f, 8f, 14f, 8f); line(7f, 12f, 11f, 12f)
                drawCircle(tint, 5f * k, Offset(16.5f * k, 16.5f * k), style = st)
                drawOval(tint, topLeft = Offset(14.2f * k, 11.5f * k), size = Size(4.6f * k, 10f * k), style = st)
                line(11.5f, 16.5f, 21.5f, 16.5f)
            }
            // A private tab (pkg2 T): a hat over round glasses.
            Glyph.PRIVATE -> {
                line(2.5f, 11f, 21.5f, 11f); line(5.5f, 11f, 7.5f, 4.5f, 12f, 5.8f, 16.5f, 4.5f, 18.5f, 11f)
                drawCircle(tint, 3f * k, Offset(7.5f * k, 16.5f * k), style = st); drawCircle(tint, 3f * k, Offset(16.5f * k, 16.5f * k), style = st)
                line(10.5f, 16f, 13.5f, 16f)
            }
            Glyph.PDF -> { line(6f, 3f, 14f, 3f, 19f, 8f, 19f, 21f, 6f, 21f, 6f, 3f); line(14f, 3f, 14f, 8f, 19f, 8f); line(9f, 14f, 16f, 14f); line(9f, 17f, 14f, 17f) }
            // pkg2 V (core glyphs.rs draws the same): play, pause, a video, a time.
            Glyph.VIDEO -> { line(3f, 5.5f, 21f, 5.5f, 21f, 18.5f, 3f, 18.5f, 3f, 5.5f); line(10f, 9f, 15.5f, 12f, 10f, 15f, 10f, 9f) }
            Glyph.CLOCK -> { drawCircle(tint, 8.5f * k, Offset(12f * k, 12f * k), style = st); line(12f, 7.5f, 12f, 12f, 15f, 14f) }
            // 0.53.0 (core glyphs.rs draws the same): more, a formula (Σ), handwriting → typed text,
            // straighten, a line's look, the rectangle selection, a new page.
            Glyph.MORE -> { for (x in listOf(5.5f, 12f, 18.5f)) drawCircle(tint, 1.6f * k, Offset(x * k, 12f * k)) }
            Glyph.FORMULA -> line(17.5f, 7f, 17.5f, 4.5f, 6.5f, 4.5f, 12.5f, 12f, 6.5f, 19.5f, 17.5f, 19.5f, 17.5f, 17f)
            Glyph.TO_TEXT -> { line(3.5f, 8.5f, 6f, 4.5f, 8.5f, 8.5f, 11f, 4.5f, 13.5f, 8.5f); line(3.5f, 14f, 20.5f, 14f); line(3.5f, 19f, 14.5f, 19f) }
            Glyph.STRAIGHTEN -> { line(3f, 11f, 21f, 5f); line(12f, 10f, 12f, 16f); line(9.5f, 13.5f, 12f, 16f, 14.5f, 13.5f); line(3f, 19.5f, 21f, 19.5f) }
            Glyph.LINE -> { line(3.5f, 8f, 20.5f, 8f); line(3.5f, 16f, 7f, 16f); line(10.25f, 16f, 13.75f, 16f); line(17f, 16f, 20.5f, 16f) }
            Glyph.RECT_SELECT -> {
                line(3.5f, 8.5f, 3.5f, 5.5f, 6.5f, 5.5f); line(17.5f, 5.5f, 20.5f, 5.5f, 20.5f, 8.5f)
                line(20.5f, 15.5f, 20.5f, 18.5f, 17.5f, 18.5f); line(6.5f, 18.5f, 3.5f, 18.5f, 3.5f, 15.5f)
                line(10f, 5.5f, 14f, 5.5f); line(10f, 18.5f, 14f, 18.5f); line(3.5f, 11f, 3.5f, 13f); line(20.5f, 11f, 20.5f, 13f)
            }
            Glyph.PAGE_ADD -> { line(6f, 3f, 18f, 3f, 18f, 21f, 6f, 21f, 6f, 3f); line(12f, 9f, 12f, 15f); line(9f, 12f, 15f, 12f) }
            // 1.0 (pkg M, core glyphs.rs): a person, a shield, a QR code, an eye, a drop.
            Glyph.PERSON -> {
                drawCircle(tint, 3.8f * k, Offset(12f * k, 8f * k), style = st)
                drawPath(Path().apply { moveTo(4.5f * k, 20.5f * k); cubicTo(4.5f * k, 16f * k, 8f * k, 13.8f * k, 12f * k, 13.8f * k); cubicTo(16f * k, 13.8f * k, 19.5f * k, 16f * k, 19.5f * k, 20.5f * k) }, tint, style = st)
            }
            Glyph.SHIELD -> drawPath(Path().apply {
                moveTo(12f * k, 3f * k); lineTo(19.5f * k, 6f * k); lineTo(19.5f * k, 11.5f * k)
                cubicTo(19.5f * k, 16f * k, 16.3f * k, 19.6f * k, 12f * k, 21f * k); cubicTo(7.7f * k, 19.6f * k, 4.5f * k, 16f * k, 4.5f * k, 11.5f * k)
                lineTo(4.5f * k, 6f * k); close()
            }, tint, style = st)
            Glyph.QR -> {
                line(4f, 4f, 10f, 4f, 10f, 10f, 4f, 10f, 4f, 4f); line(14f, 4f, 20f, 4f, 20f, 10f, 14f, 10f, 14f, 4f); line(4f, 14f, 10f, 14f, 10f, 20f, 4f, 20f, 4f, 14f)
                line(14f, 14f, 16f, 14f); line(19f, 14f, 20f, 14f, 20f, 16f); line(14f, 17.5f, 14f, 20f, 16.5f, 20f); line(17.5f, 17.5f, 20f, 20f)
            }
            Glyph.EYE -> {
                drawPath(Path().apply {
                    moveTo(2.5f * k, 12f * k); cubicTo(5f * k, 7.5f * k, 8.3f * k, 5.5f * k, 12f * k, 5.5f * k); cubicTo(15.7f * k, 5.5f * k, 19f * k, 7.5f * k, 21.5f * k, 12f * k)
                    cubicTo(19f * k, 16.5f * k, 15.7f * k, 18.5f * k, 12f * k, 18.5f * k); cubicTo(8.3f * k, 18.5f * k, 5f * k, 16.5f * k, 2.5f * k, 12f * k); close()
                }, tint, style = st)
                drawCircle(tint, 3f * k, Offset(12f * k, 12f * k), style = st)
            }
            Glyph.DROP -> drawPath(Path().apply {
                moveTo(12f * k, 3.5f * k); cubicTo(12f * k, 3.5f * k, 5.5f * k, 10.5f * k, 5.5f * k, 14.5f * k); cubicTo(5.5f * k, 18.1f * k, 8.4f * k, 20.5f * k, 12f * k, 20.5f * k)
                cubicTo(15.6f * k, 20.5f * k, 18.5f * k, 18.1f * k, 18.5f * k, 14.5f * k); cubicTo(18.5f * k, 10.5f * k, 12f * k, 3.5f * k, 12f * k, 3.5f * k); close()
            }, tint, style = st)
            // 1.0 Einstellungen: the areas' icons, minus, the field's chevron.
            Glyph.CLOUD -> svgPath("M7 18.5H17.5A4 4 0 0 0 17.9 10.5A6 6 0 0 0 6.3 9.6A4.5 4.5 0 0 0 7 18.5Z", k, tint, st)
            Glyph.PALETTE -> {
                svgPath("M12 3.5A8.5 8.5 0 1 0 12 20.5C13.5 20.5 14 19.5 14 18.5C14 17.5 13.2 16.9 13.2 15.9C13.2 14.8 14.1 14 15.2 14H17.5C19.7 14 21 12.4 21 10.2C21 6.6 17 3.5 12 3.5Z", k, tint, st)
                for ((x, y) in listOf(7.8f to 10.5f, 11f to 7.3f, 15.3f to 8f, 7.6f to 14.8f)) drawCircle(tint, 1.2f * k, Offset(x * k, y * k))
            }
            Glyph.TOOLBAR -> { line(3f, 8.5f, 21f, 8.5f, 21f, 15.5f, 3f, 15.5f, 3f, 8.5f); for (x in listOf(8f, 12f, 16f)) drawCircle(tint, 1.1f * k, Offset(x * k, 12f * k)) }
            Glyph.WAND -> { line(5f, 19f, 15f, 9f); line(13f, 7f, 17f, 11f); line(17f, 3f, 17f, 7f); line(15f, 5f, 19f, 5f); line(20f, 11f, 20f, 14f); line(18.5f, 12.5f, 21.5f, 12.5f) }
            Glyph.INFO -> { drawCircle(tint, 8.5f * k, Offset(12f * k, 12f * k), style = st); line(12f, 11f, 12f, 16.5f); drawCircle(tint, 1.1f * k, Offset(12f * k, 7.8f * k)) }
            Glyph.MINUS -> line(5f, 12f, 19f, 12f)
            Glyph.CHEVRON_DOWN -> line(6f, 9f, 12f, 15f, 18f, 9f)
            Glyph.GRIP -> for ((x, y) in listOf(9f to 6f, 15f to 6f, 9f to 12f, 15f to 12f, 9f to 18f, 15f to 18f)) drawCircle(tint, 1.5f * k, Offset(x * k, y * k))
            Glyph.TIMER -> { drawCircle(tint, 7.5f * k, Offset(12f * k, 13.5f * k), style = st); line(12f, 13.5f, 12f, 9.5f); line(10f, 3f, 14f, 3f); line(12f, 3f, 12f, 6f); line(18f, 6.5f, 19.5f, 5f) }
            Glyph.PEOPLE -> {
                drawCircle(tint, 3.2f * k, Offset(9f * k, 9f * k), style = st)
                svgPath("M3 20C3 16.4 5.7 14.4 9 14.4C12.3 14.4 15 16.4 15 20", k, tint, st)
                drawCircle(tint, 2.6f * k, Offset(16.5f * k, 7.8f * k), style = st)
                svgPath("M16.2 12.9C19 12.9 21 14.9 21 18.3", k, tint, st)
            }
            Glyph.GAP -> { line(4f, 6f, 4f, 18f); line(20f, 6f, 20f, 18f); line(7.5f, 12f, 16.5f, 12f); line(10f, 9.5f, 7.5f, 12f, 10f, 14.5f); line(14f, 9.5f, 16.5f, 12f, 14f, 14.5f) }
            Glyph.DIVIDER -> { line(12f, 4f, 12f, 20f); drawCircle(tint, 1.3f * k, Offset(6f * k, 12f * k)); drawCircle(tint, 1.3f * k, Offset(18f * k, 12f * k)) }
            Glyph.BELL, Glyph.BELL_OFF -> {
                svgPath("M6 17C7.2 15.8 7.5 14 7.5 10.8C7.5 7.8 9.4 5.5 12 5.5C14.6 5.5 16.5 7.8 16.5 10.8C16.5 14 16.8 15.8 18 17Z", k, tint, st)
                line(12f, 3.5f, 12f, 5.5f)
                svgPath("M10 19.7C10.6 20.8 13.4 20.8 14 19.7", k, tint, st)
                if (g == Glyph.BELL_OFF) line(4f, 4f, 20f, 20f)
            }
            Glyph.NOTE -> { line(14f, 20f, 4.5f, 20f, 4.5f, 4.5f, 19.5f, 4.5f, 19.5f, 14.5f, 14f, 20f, 14f, 14.5f, 19.5f, 14.5f); line(8f, 9f, 16f, 9f); line(8f, 12.5f, 12f, 12.5f) }
            Glyph.THUMB_UP -> { line(4f, 11f, 7.5f, 11f, 7.5f, 20f, 4f, 20f, 4f, 11f); svgPath("M7.5 11.5L11 4.5C12.8 4.5 13.8 5.8 13.5 7.5L13 10H18C19.5 10 20.3 11.2 20 12.6L18.7 18.2C18.4 19.4 17.6 20 16.5 20H7.5", k, tint, st) }
            Glyph.HEART -> svgPath("M12 20C7 16.2 4 13.2 4 9.4C4 6.8 5.9 5 8.2 5C9.8 5 11.2 5.9 12 7.3C12.8 5.9 14.2 5 15.8 5C18.1 5 20 6.8 20 9.4C20 13.2 17 16.2 12 20Z", k, tint, st)
            Glyph.QUESTION -> { svgPath("M8 8.6C8 6.2 9.8 4.5 12.1 4.5C14.4 4.5 16.2 6.1 16.2 8.3C16.2 11.2 12 11.4 12 14.6", k, tint, st); drawCircle(tint, 1.3f * k, Offset(12f * k, 18.9f * k)) }
            Glyph.SMILE -> { drawCircle(tint, 8.5f * k, Offset(12f * k, 12f * k), style = st); drawCircle(tint, 1.2f * k, Offset(9f * k, 10f * k)); drawCircle(tint, 1.2f * k, Offset(15f * k, 10f * k)); svgPath("M8 14.2C9.6 17 14.4 17 16 14.2", k, tint, st) }
        }
    }
}

private fun DrawScope.arcBack(k: Float, tint: Color, st: Stroke, flip: Boolean) {
    val path = Path().apply {
        if (!flip) { moveTo(5f * k, 10f * k); cubicTo(11f * k, 10f * k, 19f * k, 10f * k, 19f * k, 15f * k); cubicTo(19f * k, 18f * k, 16f * k, 19f * k, 13f * k, 19f * k) }
        else { moveTo(19f * k, 10f * k); cubicTo(13f * k, 10f * k, 5f * k, 10f * k, 5f * k, 15f * k); cubicTo(5f * k, 18f * k, 8f * k, 19f * k, 11f * k, 19f * k) }
    }
    drawPath(path, tint, style = st)
}

/** An SVG path (24-unit glyph space, as core glyphs.rs gives it) stroked like the other glyphs. */
private fun DrawScope.svgPath(d: String, k: Float, tint: Color, st: Stroke) {
    val path = androidx.compose.ui.graphics.vector.PathParser().parsePathString(d).toPath()
    path.transform(androidx.compose.ui.graphics.Matrix().apply { scale(k, k) })
    drawPath(path, tint, style = st)
}

/** The arithmetic of styled icons, as core chrome.rs does it (JVM-tested against it). */
object IconArt {
    const val HAND = 0.45f
    private const val GRID = 1.5f
    fun units(stroke: Float): Float = stroke.coerceIn(1f, 3.5f) * 0.85f
    fun snap(v: Float): Float = Math.round(v / GRID) * GRID
    /** core chrome::hash. */
    fun hash(seed: UInt, i: UInt): UInt {
        var x = seed xor (i * 0x9E3779B9u)
        x = x xor (x shr 16); x *= 0x7FEB352Du
        x = x xor (x shr 15); x *= 0x846CA68Bu
        return x xor (x shr 16)
    }
    /** -1 … 1, always the same for [seed] and [i]. */
    fun wobble(seed: UInt, i: Int): Float = (hash(seed, i.toUInt()) shr 8).toFloat() / ((1 shl 24) - 1).toFloat() * 2f - 1f
}
