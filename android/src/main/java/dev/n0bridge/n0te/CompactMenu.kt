package dev.n0bridge.n0te

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * Small menus at their button (0.51.1): one width, 40 dp rows without description lines, at most
 * a little over half the screen high (then they scroll) — they never cover the whole page. The
 * browser's ⋮ and camera menus and the mini player's ⋯ use them; n0te Laptop/Tablet draws the same
 * (web/pane.rs `compact`).
 */
object CompactMenu {
    /** The width of every small menu. */
    val WIDTH: Dp = 264.dp
    /** A row's height. */
    val ROW: Dp = 40.dp
    /** How much of the screen's height a menu may take at most. */
    const val MAX_SHARE = 0.55f
}

/** A small menu's panel: [CompactMenu.WIDTH] wide, scrolling past [share] of the screen. */
@Composable
fun MenuPanel(width: Dp = CompactMenu.WIDTH, share: Float = CompactMenu.MAX_SHARE, content: @Composable ColumnScope.() -> Unit) {
    val maxH = (LocalConfiguration.current.screenHeightDp * share).dp
    N0teType {
        Column(Move.appear().width(width).heightIn(max = maxH).panel().verticalScroll(rememberScrollState()).padding(vertical = 6.dp), content = content)
    }
}

/** One row: a glyph, a short title, maybe something at its end (a switch, "›", a count); [danger]: in the accent (delete). */
@Composable
fun MenuRow(g: Glyph?, title: String, enabled: Boolean = true, trailing: (@Composable () -> Unit)? = null, danger: Boolean = false, onClick: () -> Unit) {
    val tint = if (!enabled) Ui.Muted.copy(alpha = 0.5f) else if (danger) Ui.Red else Ui.Chalk
    Row(
        Modifier.fillMaxWidth().height(CompactMenu.ROW).then(if (enabled) Modifier.clickable { Sounds.play("tap"); onClick() } else Modifier).padding(horizontal = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (g != null) GlyphIcon(g, tint, 18.dp) else Box(Modifier.size(18.dp))
        androidx.compose.material3.Text(title, color = tint, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = 12.dp).weight(1f))
        trailing?.invoke()
    }
}

/** "›" at a row's end: it opens a smaller menu in its place. */
@Composable
fun MenuMore() = GlyphIcon(Glyph.FORWARD, Ui.Muted, 14.dp)

/** A quiet note at a row's end ("12 blockiert", "110 %"). */
@Composable
fun MenuNote(text: String) = androidx.compose.material3.Text(text, color = Ui.Muted, fontSize = 12.sp, modifier = Modifier.padding(start = 8.dp))

/** The heading of a smaller menu with "‹" back to the one it came from. */
@Composable
fun MenuBack(title: String, onBack: () -> Unit) {
    Row(Modifier.fillMaxWidth().height(CompactMenu.ROW).clickable(onClick = onBack).padding(horizontal = 14.dp), verticalAlignment = Alignment.CenterVertically) {
        GlyphIcon(Glyph.BACK, Ui.Chalk, 18.dp)
        androidx.compose.material3.Text(title, color = Ui.Chalk, fontSize = 14.sp, modifier = Modifier.padding(start = 12.dp))
    }
    MenuLine()
}

/** A thin line between groups. */
@Composable
fun MenuLine() = Box(Modifier.padding(horizontal = 14.dp, vertical = 4.dp).fillMaxWidth().height(1.dp).background(Ui.Border))

/** A row of icons with a short word under each (the most used things, at the menu's top). */
@Composable
fun MenuIcons(items: List<Triple<Glyph, String, () -> Unit>>) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 6.dp, vertical = 2.dp), horizontalArrangement = Arrangement.SpaceEvenly) {
        items.forEach { (g, label, onClick) ->
            Column(
                Modifier.weight(1f).clip(Chrome.shape(10f, 79u)).clickable(onClickLabel = label, onClick = onClick).padding(vertical = 7.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                GlyphIcon(g, Ui.Chalk, 20.dp)
                androidx.compose.material3.Text(label, color = Ui.Muted, fontSize = 10.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 3.dp))
            }
        }
    }
}

/**
 * A popup at a point in its parent (a held link, a press): it stays inside the window – moved
 * left of the point or above it when it would run off the right or the bottom edge.
 */
class AtPoint(private val x: Int, private val y: Int) : androidx.compose.ui.window.PopupPositionProvider {
    override fun calculatePosition(
        anchorBounds: androidx.compose.ui.unit.IntRect,
        windowSize: androidx.compose.ui.unit.IntSize,
        layoutDirection: androidx.compose.ui.unit.LayoutDirection,
        popupContentSize: androidx.compose.ui.unit.IntSize,
    ): androidx.compose.ui.unit.IntOffset {
        var px = anchorBounds.left + x
        var py = anchorBounds.top + y
        if (px + popupContentSize.width > windowSize.width) px -= popupContentSize.width
        if (py + popupContentSize.height > windowSize.height) py -= popupContentSize.height
        return androidx.compose.ui.unit.IntOffset(
            px.coerceIn(0, maxOf(0, windowSize.width - popupContentSize.width)),
            py.coerceIn(0, maxOf(0, windowSize.height - popupContentSize.height)),
        )
    }
}

// --- 0.53.0: every menu of the notebook and the library in this shape ---------------------------

/** A group's name in a small menu, in the design's voice. */
@Composable
fun MenuSection(text: String) = Caption(text, Modifier.padding(start = 14.dp, end = 14.dp, top = 8.dp, bottom = 2.dp))

/** A row that opens a smaller menu in its place: "›" at its end, maybe what is chosen there ([note]). */
@Composable
fun MenuSub(g: Glyph?, title: String, note: String? = null, enabled: Boolean = true, onClick: () -> Unit) =
    MenuRow(g, title, enabled, trailing = { Row(verticalAlignment = Alignment.CenterVertically) { if (note != null) MenuNote(note); Box(Modifier.padding(start = 6.dp)) { MenuMore() } } }, onClick = onClick)

/** A row that switches something on or off: the whole row toggles, a real switch at its end (no "AN"/"AUS"). */
@Composable
fun MenuSwitch(g: Glyph?, title: String, on: Boolean, enabled: Boolean = true, onToggle: (Boolean) -> Unit) =
    MenuRow(g, title, enabled, trailing = { Switch(on) }) { onToggle(!on) }

/** One of a few (mutually exclusive) choices, as a segmented control across the menu. */
@Composable
fun MenuSeg(options: List<String>, selected: Int, onPick: (Int) -> Unit) {
    val outer = Chrome.shape(minOf(Ui.theme.style.button, 18f), 71u)
    Row(Modifier.padding(horizontal = 12.dp, vertical = 4.dp).fillMaxWidth().clip(outer).background(Ui.Black)
        .border(1.dp, Ui.Border, outer).padding(3.dp), horizontalArrangement = Arrangement.spacedBy(2.dp)) {
        options.forEachIndexed { i, label ->
            val on = i == selected
            Box(Modifier.weight(1f).height(30.dp).clip(Chrome.shape(minOf(Ui.theme.style.button, 15f), 73u)).background(if (on) Ui.Chalk else androidx.compose.ui.graphics.Color.Transparent)
                .clickable(onClickLabel = label) { onPick(i) }, contentAlignment = Alignment.Center) {
                androidx.compose.material3.Text(Voice.cased(label), color = if (on) Ui.Black else Ui.Chalk, fontSize = 11.sp, fontFamily = Voice.labelFont,
                    fontWeight = androidx.compose.ui.text.font.FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(horizontal = 4.dp))
            }
        }
    }
}

/** A value with − and + (zoom): a tap on the value does [onValue] (back to 100 %, say). */
@Composable
fun MenuStepper(g: Glyph?, title: String, value: String, onMinus: () -> Unit, onPlus: () -> Unit, onValue: (() -> Unit)? = null) {
    Row(Modifier.fillMaxWidth().height(CompactMenu.ROW + 4.dp).padding(start = 14.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        if (g != null) GlyphIcon(g, Ui.Chalk, 18.dp) else Box(Modifier.size(18.dp))
        androidx.compose.material3.Text(title, color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, modifier = Modifier.padding(start = 12.dp).weight(1f))
        @Composable fun Round(label: String, click: () -> Unit) = Box(Modifier.size(34.dp).clip(androidx.compose.foundation.shape.CircleShape)
            .background(Ui.Elevated).clickable(onClickLabel = label, onClick = click), contentAlignment = Alignment.Center) {
            androidx.compose.material3.Text(label, color = Ui.Chalk, fontSize = 18.sp)
        }
        Round("−", onMinus)
        androidx.compose.material3.Text(value, color = Ui.Chalk, fontSize = 12.sp, fontFamily = Voice.metaFont, maxLines = 1,
            modifier = Modifier.width(58.dp).then(if (onValue != null) Modifier.clickable(onClick = onValue) else Modifier).padding(vertical = 8.dp),
            textAlign = androidx.compose.ui.text.style.TextAlign.Center)
        Round("+", onPlus)
    }
}

/** An entry of [MenuIconRow]: chosen ones get a tinted square, [danger] ones (delete) the accent. */
data class MenuIcon(val g: Glyph, val label: String, val selected: Boolean = false, val danger: Boolean = false, val enabled: Boolean = true, val onClick: () -> Unit)

/** The most used things as icons with a short word under each, at a menu's top. */
@Composable
fun MenuIconRow(items: List<MenuIcon>) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp, vertical = 2.dp), horizontalArrangement = Arrangement.spacedBy(1.dp)) {
        items.forEach { m ->
            val tint = if (!m.enabled) Ui.Muted.copy(alpha = 0.5f) else if (m.danger) Ui.Red else Ui.Chalk
            Column(
                Modifier.weight(1f).clip(Chrome.shape(10f, 79u)).background(if (m.selected) Ui.Elevated else androidx.compose.ui.graphics.Color.Transparent)
                    .then(if (m.enabled) Modifier.clickable(onClickLabel = m.label, onClick = m.onClick) else Modifier).padding(vertical = 7.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                GlyphIcon(m.g, tint, 20.dp)
                // A single long word ("Umbenennen") stays whole: one line, a touch tighter; two words may wrap.
                val oneWord = ' ' !in m.label
                androidx.compose.material3.Text(m.label, color = if (m.danger && m.enabled) Ui.Red else Ui.Muted, fontSize = 10.sp, maxLines = if (oneWord) 1 else 2, lineHeight = 11.sp,
                    letterSpacing = if (oneWord && m.label.length > 8) (-0.3).sp else androidx.compose.ui.unit.TextUnit.Unspecified, softWrap = !oneWord,
                    textAlign = androidx.compose.ui.text.style.TextAlign.Center, overflow = TextOverflow.Clip, modifier = Modifier.padding(top = 3.dp))
            }
        }
    }
}

/** A labelled slider row ([label] may be empty), the value at its end. */
@Composable
fun MenuSlider(label: String, value: Float, range: ClosedFloatingPointRange<Float>, shown: String, onDone: (() -> Unit)? = null, onChange: (Float) -> Unit) {
    Row(Modifier.fillMaxWidth().height(CompactMenu.ROW).padding(horizontal = 14.dp), verticalAlignment = Alignment.CenterVertically) {
        if (label.isNotEmpty()) androidx.compose.material3.Text(label, color = Ui.Chalk, fontSize = 13.sp, maxLines = 1, modifier = Modifier.width(66.dp))
        N0Slider(value, onChange, range, Modifier.weight(1f), onDone = onDone ?: {})
        androidx.compose.material3.Text(shown, color = Ui.Chalk, fontSize = 12.sp, fontFamily = Voice.metaFont, maxLines = 1,
            textAlign = androidx.compose.ui.text.style.TextAlign.End, modifier = Modifier.width(60.dp))
    }
}
