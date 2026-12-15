package dev.n0bridge.n0te

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.wrapContentSize
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * Slide mode ("Folienmodus") of a pane, the laptop's slides.rs: only the current slide shows.
 * "Bearbeiten": the tools stay, the view fits one slide between the bars, Weiter/Zurück below it,
 * a swipe past it (and Bild↑/↓ on a keyboard or presenter) goes slide by slide, panning stays on it.
 * "Präsentieren": immersive, no bars; the slide as large as the chosen fit allows (core
 * present: Einpassen, An Breite, An Höhe, Füllen, Strecken) and a small cluster (‹ n/N ›, pen,
 * laser, eraser, fit, ✕) as a row below it or a column beside it, never over it ("Knöpfe
 * ausblenden": it fades, the slide takes the whole screen, a finger tap brings it back). A
 * finger tap at the left or right edge turns (NotebookView: the pen writes everywhere); guests
 * follow as ever. Slides are the main pages; with "Seitenblätter als Folien" also the side pages
 * in reading order.
 */
object Slides {
    /** A pane's slide mode: presenting (else editing), the slide shown (its sheet). */
    data class State(val present: Boolean, val sheet: String)

    /** "Seitenblätter als Folien" (default off: only the main pages). */
    val sides get() = Settings.slidesSides

    /** How a presented slide fills the screen: core present::Fit's keys and their names. */
    val fits = listOf("fit" to "Einpassen", "width" to "An Breite", "height" to "An Höhe", "fill" to "Füllen", "stretch" to "Strecken")

    /** The fit chosen (kept in the settings; an unknown one fits whole, as core reads it). */
    val fit get() = Settings.str("slides_fit", "fit").takeIf { k -> fits.any { it.first == k } } ?: "fit"

    /** How one slide gives way to the next while presenting: core present::Transition's keys and their names. */
    val transitions = listOf("none" to "Keiner", "fade" to "Überblenden", "slide" to "Schieben", "zoom" to "Zoomen")
    val transition get() = Settings.str("slides_transition", "none").takeIf { k -> transitions.any { it.first == k } } ?: "none"
    /** How long a change takes (ms) and its choices. */
    val speeds = listOf(200L to "Schnell", 400L to "Mittel", 800L to "Langsam")
    val transitionMs get() = Settings.str("slides_ms", "400").toLongOrNull()?.coerceIn(100L, 2000L) ?: 400L
    /** The slides go top to bottom (else left to right). */
    val vertical get() = Settings.str("slides_vertical", "0") == "1"

    /** "Knöpfe ausblenden": the controls fade after [FADE_MS]. */
    val hide get() = Settings.slidesHide
    const val FADE_MS = 3000L

    /** The part of the slide's width at either side where a finger tap turns. */
    const val EDGE = 0.10f

    /** Editing: the bar under the slide (14 dp up, 42 high) and room above it (dp); the slide fits above. */
    const val BAR_ROOM = 66f

    /** The presenting controls (dp): a round button, the counter, a divider, the padding, the room around them. */
    private const val BTN = 38f
    private const val COUNTER_W = 64f
    private const val COUNTER_H = 22f
    private const val DIVIDER = 9f
    private const val SPACING = 2f
    private const val PAD_LONG = 6f
    private const val PAD_SHORT = 4f
    const val GAP = 10f
    /** Buttons in the cluster: ‹ › pen laser eraser fit ✕. */
    private const val BUTTONS = 7
    /** Items: the buttons, the counter, two dividers. */
    private const val ITEMS = BUTTONS + 3

    /** The cluster as a row (w, h) and as a column (w, h), dp. */
    val row = (BUTTONS * BTN + COUNTER_W + 2 * DIVIDER + (ITEMS - 1) * SPACING + 2 * PAD_LONG) to (BTN + 2 * PAD_SHORT)
    val column = (BTN + 2 * PAD_SHORT) to (BUTTONS * BTN + COUNTER_H + 2 * DIVIDER + (ITEMS - 1) * SPACING + 2 * PAD_LONG)

    /** Lays out a presented slide (w × h) on [screen] (px, the safe area) with these controls (core present::stage). */
    fun stage(screen: android.graphics.RectF, slideW: Float, slideH: Float, fit: String, hide: Boolean, density: Float): uniffi.n0te_ffi.FfiStage =
        stage(listOf(screen.left, screen.top, screen.right, screen.bottom), slideW, slideH, fit, hide, density)

    /** The same with the screen as left, top, right, bottom. */
    fun stage(screen: List<Float>, slideW: Float, slideH: Float, fit: String, hide: Boolean, density: Float): uniffi.n0te_ffi.FfiStage =
        uniffi.n0te_ffi.presentStage(fit, screen, slideW, slideH,
            row.first * density, row.second * density, column.first * density, column.second * density, GAP * density, hide)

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

    /** The pen as the bar has it, for the presenting controls: the palette's colours and the widths, which are in use (-1: none). */
    data class Pen(val inks: List<Int>, val ink: Int, val widths: List<Float>, val width: Int)

    /** What the presenting controls do. [laserHold]: the laser's look changed in its card (redraw). */
    class Actions(
        val turn: (Int) -> Unit,
        /** 0 pen, 1 laser, 2 eraser. */
        val pick: (Int) -> Unit,
        val pickInk: (Int) -> Unit,
        val pickWidth: (Int) -> Unit,
        val setFit: (String) -> Unit,
        val setHide: (Boolean) -> Unit,
        val stop: () -> Unit,
        val laserHold: (() -> Unit)? = null,
    )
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
 * Presenting: the cluster where [stage] puts it (a row in the band below the slide, a column
 * beside it, or over it when hidden ones come back without a band; [stage] null — a board — at
 * the bottom). The edges turn in the page view (a finger only: Compose boxes over it would take
 * the pen too). "Knöpfe ausblenden" ([hide]): they fade [Slides.FADE_MS] after they were last
 * used (not while a menu is open); [wake] counts the finger taps on the slide that bring them
 * back. Tapping the pen when it is picked (or holding it) opens its colours and widths; the fit
 * button how the slide fills the screen. [tool]: 0 pen, 1 laser, 2 eraser selected (else -1).
 */
@Composable
fun BoxScope.PresentControls(stage: uniffi.n0te_ffi.FfiStage?, counter: String, canBack: Boolean, canOn: Boolean, tool: Int, pen: Slides.Pen, fit: String, hide: Boolean, wake: Int, act: Slides.Actions) {
    var open by remember { mutableStateOf<String?>(null) }
    var faded by remember { mutableStateOf(false) }
    var use by remember { androidx.compose.runtime.mutableIntStateOf(0) }
    androidx.compose.runtime.LaunchedEffect(wake) { faded = false; use++ }
    androidx.compose.runtime.LaunchedEffect(use, hide, open) {
        faded = false
        if (hide && open == null) { kotlinx.coroutines.delay(Slides.FADE_MS); faded = true }
    }
    val used = { use++ }
    val dens = LocalDensity.current
    val upright = stage?.right == true
    if (faded) return
    // A menu open: a tap beside it closes it.
    if (open != null) Box(Modifier.fillMaxSize().clickable(indication = null, interactionSource = null) { open = null })
    val place = if (stage != null) Modifier.offset { IntOffset(stage.controls[0].toInt(), stage.controls[1].toInt()) }
        else Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(bottom = 18.dp)
    val size = if (upright) Slides.column else Slides.row
    val body = Modifier.size(size.first.dp, size.second.dp).bar(24f)
    val toggle = { what: String -> used(); open = if (open == what) null else what }
    val items: @Composable () -> Unit = {
        Round(Glyph.ARROW_LEFT, false, canBack) { used(); act.turn(-1) }
        if (upright) Box(Modifier.size(38.dp, 22.dp), contentAlignment = Alignment.Center) {
            Text(counter.replace(" ", ""), color = Ui.Chalk, fontSize = 11.sp, fontFamily = Voice.metaFont, maxLines = 1, overflow = TextOverflow.Clip)
        } else Box(Modifier.size(64.dp, 38.dp), contentAlignment = Alignment.Center) {
            Text(counter, color = Ui.Chalk, fontSize = 13.sp, fontFamily = Voice.metaFont, maxLines = 1)
        }
        Round(Glyph.ARROW_RIGHT, false, canOn) { used(); act.turn(1) }
        Rule(upright)
        // The pen: picks it; picked already (or held): its colours and widths.
        Round(Glyph.PEN, tool == 0, true, onLongClick = { toggle("pen") }) { if (tool == 0) toggle("pen") else { used(); act.pick(0) } }
        // The laser: picks it; picked already (or held): its look.
        Round(Glyph.LASER, tool == 1, true, onLongClick = { toggle("laser") }) { if (tool == 1) toggle("laser") else { used(); act.pick(1) } }
        Round(Glyph.ERASER, tool == 2, true) { used(); act.pick(2) }
        Rule(upright)
        Round(fitGlyph(fit), open == "fit", true) { toggle("fit") }
        Round(Glyph.RESTORE, false, true, onClick = act.stop)
    }
    if (upright) Column(place.then(body).padding(horizontal = 4.dp, vertical = 6.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(2.dp)) { items() }
    else Row(place.then(body).padding(horizontal = 6.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(2.dp)) { items() }
    // The menus open beside the controls, towards the slide.
    val menu = open ?: return
    val where = when {
        stage == null -> Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(bottom = 18.dp + Slides.row.second.dp + 10.dp)
        upright -> Modifier.align(Alignment.CenterEnd).padding(end = with(dens) { (stage.controls[2] - stage.controls[0]).toDp() } + Slides.GAP.dp * 2)
        else -> Modifier.align(Alignment.BottomCenter).padding(bottom = with(dens) { (stage.controls[3] - stage.controls[1]).toDp() } + Slides.GAP.dp * 2)
    }
    Column(where.wrapContentSize().bar(22f).padding(vertical = 6.dp)) {
        when (menu) {
            "pen" -> PenCard(pen, { i -> used(); open = null; act.pickInk(i) }, { i -> used(); open = null; act.pickWidth(i) })
            "laser" -> LaserLookPicker(Modifier.padding(horizontal = 16.dp, vertical = 4.dp).width(300.dp)) { used(); act.laserHold?.invoke() }
            else -> FitCard(fit, hide, { f -> used(); open = null; act.setFit(f) }, { h -> used(); open = null; act.setHide(h) })
        }
    }
}

private fun fitGlyph(fit: String) = when (fit) { "width" -> Glyph.RIGHT; "height" -> Glyph.DOWN; "fill" -> Glyph.CROP; "stretch" -> Glyph.MAXIMIZE; else -> Glyph.PAGE }

/** The pen's colours (the palette in use) and widths, as in the bar; picked, the card closes. */
@Composable
private fun PenCard(pen: Slides.Pen, pickInk: (Int) -> Unit, pickWidth: (Int) -> Unit) {
    Row(Modifier.padding(horizontal = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        pen.inks.forEachIndexed { i, c ->
            val on = pen.ink == i
            Box(Modifier.size(34.dp).clip(CircleShape).clickable { pickInk(i) }, contentAlignment = Alignment.Center) {
                Box(Modifier.size(if (on) 26.dp else 20.dp).clip(CircleShape).background(Color(c)).border(2.dp, if (on) Ui.Chalk else Color.Transparent, CircleShape))
            }
        }
    }
    Row(Modifier.padding(horizontal = 10.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        pen.widths.forEachIndexed { i, w ->
            val on = pen.width == i
            Box(Modifier.size(36.dp).clip(CircleShape).background(if (on) Ui.Chalk else Color.Transparent).clickable { pickWidth(i) }, contentAlignment = Alignment.Center) {
                Box(Modifier.size((2.5f + w * 1.9f).coerceAtMost(22f).dp).clip(CircleShape).background(if (on) Ui.Black else Ui.Muted))
            }
        }
    }
}

/** How the slide fills the screen, and "Knöpfe ausblenden". */
@Composable
private fun FitCard(fit: String, hide: Boolean, setFit: (String) -> Unit, setHide: (Boolean) -> Unit) {
    Text(Voice.cased("Folie anpassen"), color = Ui.Muted, fontSize = 11.sp, fontFamily = Voice.metaFont, modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 6.dp, bottom = 2.dp))
    for ((key, name) in Slides.fits) MenuRow(fitGlyph(key), name, if (key == fit) "✓" else null) { setFit(key) }
    Box(Modifier.padding(vertical = 6.dp, horizontal = 16.dp).width(220.dp).height(1.dp).background(Ui.Border))
    MenuRow(Glyph.HAND, "Knöpfe ausblenden", if (hide) "AN" else "AUS") { setHide(!hide) }
}

@Composable
private fun MenuRow(g: Glyph, title: String, trailing: String?, onClick: () -> Unit) {
    Row(Modifier.width(252.dp).clickable(onClick = onClick).padding(horizontal = 16.dp, vertical = 9.dp), verticalAlignment = Alignment.CenterVertically) {
        GlyphIcon(g, Ui.Chalk.copy(alpha = 0.85f), 19.dp)
        Text(title, color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, modifier = Modifier.weight(1f).padding(start = 14.dp))
        if (trailing != null) Text(trailing, color = Ui.Muted, fontSize = 12.sp, fontFamily = Voice.metaFont, modifier = Modifier.padding(start = 10.dp))
    }
}

/** A thin line between groups of the cluster (upright: across). */
@Composable
private fun Rule(upright: Boolean) {
    if (upright) Box(Modifier.padding(vertical = 4.dp).size(22.dp, 1.dp).background(Ui.Border))
    else Box(Modifier.padding(horizontal = 4.dp).size(1.dp, 22.dp).background(Ui.Border))
}

@Composable
private fun Round(g: Glyph, selected: Boolean, enabled: Boolean, onLongClick: (() -> Unit)? = null, onClick: () -> Unit) {
    Box(Modifier.size(38.dp).clip(RoundedCornerShape(19.dp)).then(if (selected) Modifier.background(Ui.Chalk) else Modifier).toolTap(enabled = enabled, onLongClick = onLongClick, onClick = onClick), contentAlignment = Alignment.Center) {
        GlyphIcon(g, if (selected) Ui.Black else if (enabled) Ui.Chalk else Ui.Muted.copy(alpha = 0.5f), 20.dp)
    }
}

/** The zoom menu's "Übergang" (none, fade, slide, zoom), how long, and the direction the slides go. */
@Composable
fun TransitionChips(onChange: () -> Unit) {
    Column(Modifier.padding(horizontal = 14.dp, vertical = 6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Caption("Übergang")
        ChipRow(Slides.transitions.map { it.first to it.second }, Slides.transition) { Settings.set("slides_transition", it); onChange() }
        if (Slides.transition != "none") ChipRow(Slides.speeds.map { it.first.toString() to it.second }, Slides.transitionMs.toString()) { Settings.set("slides_ms", it); onChange() }
        Caption("Richtung")
        ChipRow(listOf("0" to "Links → rechts", "1" to "Oben → unten"), if (Slides.vertical) "1" else "0") { Settings.set("slides_vertical", it); onChange() }
    }
}

@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
private fun ChipRow(items: List<Pair<String, String>>, now: String, pick: (String) -> Unit) {
    androidx.compose.foundation.layout.FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        for ((key, name) in items) {
            val on = key == now
            Text(name, color = if (on) Ui.Black else Ui.Chalk, fontSize = 12.sp, fontFamily = Voice.metaFont,
                modifier = Modifier.clip(RoundedCornerShape(10.dp)).background(if (on) Ui.Chalk else Ui.Elevated).clickable { pick(key) }.padding(horizontal = 10.dp, vertical = 8.dp))
        }
    }
}

/** The zoom menu's choice of how a presented slide fills the screen (chips, flowing onto a second row). */
@Composable
@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
fun FitChips(fit: String, pick: (String) -> Unit) {
    androidx.compose.foundation.layout.FlowRow(Modifier.padding(horizontal = 14.dp, vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        for ((key, name) in Slides.fits) {
            val on = key == fit
            Text(name, color = if (on) Ui.Black else Ui.Chalk, fontSize = 12.sp, fontFamily = Voice.metaFont,
                modifier = Modifier.clip(RoundedCornerShape(10.dp)).background(if (on) Ui.Chalk else Ui.Elevated).clickable { pick(key) }.padding(horizontal = 10.dp, vertical = 8.dp))
        }
    }
}
