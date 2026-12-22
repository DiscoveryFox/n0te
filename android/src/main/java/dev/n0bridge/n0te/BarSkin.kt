package dev.n0bridge.n0te

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * How the notebook's bar looks: its frame, its buttons' size and faces, the lines between them.
 * The one place where a design draws the bar its own way (package W): the bar (NotebookActivity's
 * Toolbar) and its editor (BarEditor.kt) take everything from [barSkin]. The desktop's twin is
 * crates/desktop/src/bar_skin.rs.
 */
class BarSkin(
    /** The frame's corner (dp; the design's own when smaller). */
    val radius: Float = 24f,
    /** A button of size M. */
    val tool: Dp = 38.dp,
    /** Between two buttons. */
    val gap: Dp = 2.dp,
    /** Inside the frame, along the bar and across it. */
    val padAlong: Dp = 8.dp,
    val padAcross: Dp = 6.dp,
) {
    /** The frame around a row of the bar ([floating]: it lies over the page, small). */
    fun frame(m: Modifier, floating: Boolean): Modifier = m.bar(radius)

    /** An icon's colour. */
    fun tint(picked: Boolean, enabled: Boolean): Color = when { picked -> Ui.Black; enabled -> Ui.Chalk; else -> Ui.Muted.copy(alpha = 0.5f) }

    /** Behind a button. */
    fun face(picked: Boolean): Color = if (picked) Ui.Chalk else Color.Transparent

    /** The line between two groups. */
    @Composable
    fun Divider(upright: Boolean) {
        if (upright) Box(Modifier.padding(vertical = 6.dp).width(22.dp).height(1.dp).background(Ui.Border))
        else Box(Modifier.padding(horizontal = 6.dp).width(1.dp).height(22.dp).background(Ui.Border))
    }

    /** The dots of the grip the bar is dragged by. */
    val grip: Color get() = Ui.Muted
}

/** The bar's look in the design in use. */
fun barSkin(): BarSkin = BarSkin()
