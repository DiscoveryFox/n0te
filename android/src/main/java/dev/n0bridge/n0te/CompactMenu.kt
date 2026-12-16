package dev.n0bridge.n0te

import androidx.compose.foundation.background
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

/** A small menu's panel: [CompactMenu.WIDTH] wide, scrolling past [CompactMenu.MAX_SHARE] of the screen. */
@Composable
fun MenuPanel(width: Dp = CompactMenu.WIDTH, content: @Composable ColumnScope.() -> Unit) {
    val maxH = (LocalConfiguration.current.screenHeightDp * CompactMenu.MAX_SHARE).dp
    N0teType {
        Column(Modifier.width(width).heightIn(max = maxH).panel().verticalScroll(rememberScrollState()).padding(vertical = 6.dp), content = content)
    }
}

/** One row: a glyph, a short title, maybe something at its end (a switch, "›", a count). */
@Composable
fun MenuRow(g: Glyph?, title: String, enabled: Boolean = true, trailing: (@Composable () -> Unit)? = null, onClick: () -> Unit) {
    val tint = if (enabled) Ui.Chalk else Ui.Muted.copy(alpha = 0.5f)
    Row(
        Modifier.fillMaxWidth().height(CompactMenu.ROW).then(if (enabled) Modifier.clickable(onClick = onClick) else Modifier).padding(horizontal = 14.dp),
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
                Modifier.weight(1f).clip(RoundedCornerShape(10.dp)).clickable(onClickLabel = label, onClick = onClick).padding(vertical = 7.dp),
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
