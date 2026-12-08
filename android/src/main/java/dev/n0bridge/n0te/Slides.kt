package dev.n0bridge.n0te

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * Slide mode ("Folienmodus") of a pane, the laptop's slides.rs: only the current slide shows.
 * "Bearbeiten": the tools stay, the view fits one slide, Weiter/Zurück below it, a swipe past it
 * (and Bild↑/↓ on a keyboard or presenter) goes slide by slide, panning stays on it.
 * "Präsentieren": immersive, no bars, a small floating cluster (‹ n/N ›, pen, laser, eraser, ✕)
 * and wide tap zones at the sides; the pen still writes, guests follow as ever. Slides are the
 * main pages; with "Seitenblätter als Folien" also the side pages in reading order.
 */
object Slides {
    /** A pane's slide mode: presenting (else editing), the slide shown (its sheet). */
    data class State(val present: Boolean, val sheet: String)

    /** "Seitenblätter als Folien" (default off: only the main pages). */
    val sides get() = Settings.slidesSides

    /** A page as slide mode sees it: its sheet, its main page's node, its side (0 main, -1 … left, 1 … right). */
    data class Page(val sheet: String, val main: String, val side: Int)

    /** The slides of the pages laid out (see [order]). */
    fun list(placed: List<Placed>, sides: Boolean): List<String> = order(placed.map { Page(it.sheetId, it.mainNode, it.side) }, sides)

    /** Main pages in order; with [sides] the left side pages (outermost first), the page, the right ones. */
    fun order(pages: List<Page>, sides: Boolean): List<String> {
        val out = ArrayList<String>()
        for (main in pages.filter { it.side == 0 }) {
            if (sides) out += pages.filter { it.main == main.main && it.side < 0 }.sortedBy { it.side }.map { it.sheet }
            out += main.sheet
            if (sides) out += pages.filter { it.main == main.main && it.side > 0 }.sortedBy { it.side }.map { it.sheet }
        }
        return out
    }

    /** The slide [by] steps from [current] (null: none that way). */
    fun step(slides: List<String>, current: String, by: Int): String? {
        val i = slides.indexOf(current)
        if (i < 0) return slides.firstOrNull()
        return slides.getOrNull(i + by)
    }

    /** "3 / 12". */
    fun counter(slides: List<String>, current: String) = "${(slides.indexOf(current) + 1).coerceAtLeast(1)} / ${slides.size.coerceAtLeast(1)}"

    /** What a key does in slide mode: 1 on, -1 back, 0 leave (Esc), null nothing. */
    fun key(code: Int): Int? = when (code) {
        android.view.KeyEvent.KEYCODE_PAGE_DOWN, android.view.KeyEvent.KEYCODE_DPAD_RIGHT, android.view.KeyEvent.KEYCODE_DPAD_DOWN, android.view.KeyEvent.KEYCODE_SPACE -> 1
        android.view.KeyEvent.KEYCODE_PAGE_UP, android.view.KeyEvent.KEYCODE_DPAD_LEFT, android.view.KeyEvent.KEYCODE_DPAD_UP -> -1
        android.view.KeyEvent.KEYCODE_ESCAPE -> 0
        else -> null
    }
}

/** The bar under the slide while editing: ‹ Zurück · n / N · Weiter ›, Präsentieren, ✕. */
@Composable
fun SlideBar(counter: String, canBack: Boolean, canOn: Boolean, modifier: Modifier, turn: (Int) -> Unit, present: () -> Unit, stop: () -> Unit) {
    Row(modifier.bar(22f).padding(horizontal = 8.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(2.dp)) {
        SlideBtn(Glyph.ARROW_LEFT, "Zurück", canBack) { turn(-1) }
        Text(counter, color = Ui.Chalk, fontSize = 13.sp, fontFamily = Voice.metaFont, modifier = Modifier.padding(horizontal = 10.dp))
        SlideBtn(Glyph.ARROW_RIGHT, "Weiter", canOn) { turn(1) }
        Box(Modifier.padding(horizontal = 6.dp).width(1.dp).fillMaxHeight())
        SlideBtn(Glyph.MAXIMIZE, "Präsentieren", true, present)
        SlideBtn(Glyph.CLOSE, "Beenden", true, stop)
    }
}

@Composable
private fun SlideBtn(g: Glyph, label: String, enabled: Boolean, onClick: () -> Unit) {
    Row(Modifier.clip(RoundedCornerShape(12.dp)).clickable(enabled = enabled, onClick = onClick).padding(horizontal = 10.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        GlyphIcon(g, if (enabled) Ui.Chalk else Ui.Muted.copy(alpha = 0.5f), 18.dp)
        Text(Voice.cased(label), color = if (enabled) Ui.Chalk else Ui.Muted, fontSize = 12.sp, fontFamily = Voice.labelFont, modifier = Modifier.padding(start = 6.dp))
    }
}

/**
 * Presenting: tap zones at the left and right edge (a finger turns; the pen writes on the slide
 * as ever, the zones leave the middle free) and the floating cluster at the bottom.
 * [tool]: 0 pen, 1 laser, 2 eraser selected (else -1).
 */
@Composable
fun BoxScope.PresentControls(counter: String, canBack: Boolean, canOn: Boolean, tool: Int, turn: (Int) -> Unit, pick: (Int) -> Unit, stop: () -> Unit) {
    Box(Modifier.align(Alignment.CenterStart).width(72.dp).fillMaxHeight().clickable(enabled = canBack, indication = null, interactionSource = null) { turn(-1) })
    Box(Modifier.align(Alignment.CenterEnd).width(72.dp).fillMaxHeight().clickable(enabled = canOn, indication = null, interactionSource = null) { turn(1) })
    Row(Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(bottom = 18.dp).bar(24f).padding(horizontal = 6.dp, vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(2.dp)) {
        Round(Glyph.ARROW_LEFT, false, canBack) { turn(-1) }
        Text(counter, color = Ui.Chalk, fontSize = 13.sp, fontFamily = Voice.metaFont, modifier = Modifier.padding(horizontal = 8.dp))
        Round(Glyph.ARROW_RIGHT, false, canOn) { turn(1) }
        Box(Modifier.padding(horizontal = 4.dp).width(1.dp))
        Round(Glyph.PEN, tool == 0, true) { pick(0) }
        Round(Glyph.LASER, tool == 1, true) { pick(1) }
        Round(Glyph.ERASER, tool == 2, true) { pick(2) }
        Box(Modifier.padding(horizontal = 4.dp).width(1.dp))
        Round(Glyph.RESTORE, false, true, stop)
    }
}

@Composable
private fun Round(g: Glyph, selected: Boolean, enabled: Boolean, onClick: () -> Unit) {
    Box(Modifier.clip(RoundedCornerShape(19.dp)).then(if (selected) Modifier.background(Ui.Chalk) else Modifier).clickable(enabled = enabled, onClick = onClick).padding(9.dp), contentAlignment = Alignment.Center) {
        GlyphIcon(g, if (selected) Ui.Black else if (enabled) Ui.Chalk else Ui.Muted.copy(alpha = 0.5f), 20.dp)
    }
}
