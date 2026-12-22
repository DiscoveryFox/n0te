package dev.n0bridge.n0te

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.CutCornerShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntRect
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Popup
import androidx.compose.ui.window.PopupPositionProvider
import androidx.compose.ui.window.PopupProperties

/**
 * Einstellungen' building blocks (1.0, r5/Einst5c and r4/Buendig4): seven kinds of rows —
 * Schalter (on/off), Umschalter (two or three short choices), Auswahlfeld (four or more, or long
 * words), Zähler (a number in steps), Weiter (a topic of its own ›), Knopf (happens at once),
 * Regler (a feeling: a slider) — in cards with a caption. The name stands left, every control
 * ends at ONE line on the right ([Rows.COLUMN] wide), so both edges of the column are straight.
 * Whether a choice shows as a field (⌄) or as text with › is the design's (`look.choices`).
 * Corners, faces and colours all come from the design. Other screens may use them too.
 */
object Rows {
    /** The control column: fields, counters and segments are this wide and end on the same line. */
    val COLUMN: Dp = 196.dp
    val ROW: Dp = 58.dp
    val FIELD: Dp = 38.dp
    val SIDE: Dp = 18.dp
    /** The design shows choices as text with › (else as a field with ⌄). */
    val asText: Boolean get() = Ui.look.choices == "text"

    /** A shape of radius [r] (dp) in the design's corners (cut, square or round). */
    fun shape(r: Float): Shape = when (Ui.look.corner) {
        "square" -> RoundedCornerShape(0.dp)
        "cut" -> CutCornerShape(minOf(r, 10f).dp)
        else -> RoundedCornerShape(r.dp)
    }
    val card: Shape get() = shape(minOf(Ui.theme.style.card, 20f))
    val field: Shape get() = shape(minOf(Ui.theme.style.button, 19f))
    /** The line between rows. */
    val hairline: Color get() = when (Ui.theme.style.fill) {
        Fill.RULE -> Ui.Chalk.copy(alpha = 0.18f)
        Fill.OUTLINE -> Ui.Border
        Fill.TONAL -> Ui.Chalk.copy(alpha = 0.07f)
    }
    /** A picked row (and one the pen lights up). */
    val picked: Color get() = Ui.Chalk.copy(alpha = if (Ui.theme.dark) 0.05f else 0.06f)
    /** A field's ground. */
    val ground: Color get() = if (Ui.theme.style.fill == Fill.TONAL) Voice.tonal else Ui.Elevated
}

/** A settings card's box: the design's card corners (up to 20), its fill and line. */
fun Modifier.settingsBox(): Modifier {
    val st = Ui.theme.style
    val shape = Rows.card
    return when (st.fill) {
        Fill.TONAL -> this.then(if (st.lift) Modifier.shadow(2.dp, shape) else Modifier).clip(shape).background(Ui.Surface)
        Fill.OUTLINE -> this.clip(shape).background(Ui.Surface).border(1.dp, Ui.Border, shape)
        Fill.RULE -> this.clip(shape).border(1.dp, Ui.Chalk.copy(alpha = 0.22f), shape)
    }
}

/** A card's caption ("Tasten am Stift"): small and strong, in the design's label voice. */
@Composable
fun CardTitle(text: String, modifier: Modifier = Modifier) {
    if (Voice.mono) Caption(text, modifier)
    else Text(Voice.cased(text), modifier, color = Ui.Chalk.copy(alpha = 0.78f), fontSize = (13.5f * Ui.look.fontScale).sp, fontFamily = Voice.labelFont, fontWeight = FontWeight.Bold, maxLines = 1)
}

/** A card: its caption (none when empty), then its rows in one box with a hairline between them. */
@Composable
fun SettingCard(title: String, modifier: Modifier = Modifier, rows: List<@Composable () -> Unit>) {
    Column(modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(9.dp)) {
        if (title.isNotEmpty()) CardTitle(title, Modifier.padding(start = 4.dp))
        Column(Modifier.fillMaxWidth().settingsBox()) {
            rows.forEachIndexed { i, r ->
                if (i > 0) Box(Modifier.fillMaxWidth().height(1.dp).background(Rows.hairline))
                r()
            }
        }
    }
}

/**
 * One row: maybe something before the name ([lead]: a number, an icon), the name (and a second
 * line only where the place needs it: a search hit's path), the control on the right line.
 * Tapping the row picks it ([onPick]: the right side tells what it does); the control works by
 * itself. [lit]: the pen is using what this row sets.
 */
@Composable
fun SettingRow(
    name: String,
    picked: Boolean = false,
    lit: Boolean = false,
    enabled: Boolean = true,
    lead: (@Composable () -> Unit)? = null,
    title: AnnotatedString? = null,
    sub: String? = null,
    /** The control stands under the name: a wide one in a window as narrow as a phone. */
    under: Boolean = false,
    onPick: (() -> Unit)? = null,
    control: (@Composable () -> Unit)? = null,
) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = Rows.ROW)
            .background(if (picked || lit) Rows.picked else Color.Transparent)
            .then(if (onPick != null) Modifier.clickable { Diag.log("ui", "Einstellung „$name“"); onPick() } else Modifier)
            .padding(horizontal = Rows.SIDE, vertical = 8.dp)
            .alpha(if (enabled) 1f else 0.45f),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(13.dp),
    ) {
        lead?.invoke()
        Column(Modifier.weight(1f)) {
            Text(title ?: AnnotatedString(name), color = Ui.Chalk, fontSize = (15.5f * Ui.look.fontScale).sp, lineHeight = 21.sp, fontFamily = Voice.titleFont, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (sub != null) Text(sub, color = Ui.Muted, fontSize = 13.sp, lineHeight = 18.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
            if (under && control != null) Box(Modifier.padding(top = 9.dp, bottom = 4.dp)) { control() }
        }
        if (!under) control?.invoke()
    }
}

/** A number before a row's name (the pen's buttons): in the accent while it is the one in use. */
@Composable
fun RowBadge(n: Int, on: Boolean) {
    Box(Modifier.size(22.dp).clip(CircleShape).background(if (on) Ui.Red else Ui.Chalk.copy(alpha = 0.16f)), contentAlignment = Alignment.Center) {
        Text("$n", color = if (on) Ui.OnAccent else Ui.Chalk, fontSize = 12.sp, fontWeight = FontWeight.Bold)
    }
}

// --- the controls ----------------------------------------------------------------------------

/** Schalter: 52 × 30, a pill (square in the ruled designs); the mono designs a light track with the accent knob. */
@Composable
fun RowSwitch(on: Boolean, enabled: Boolean = true, onToggle: (Boolean) -> Unit) {
    val square = Ui.theme.style.fill == Fill.RULE || Ui.look.corner == "square"
    val track = RoundedCornerShape(if (square) 0.dp else 15.dp)
    val (trackColor, knob) = when {
        Voice.mono && on -> Ui.Chalk to Ui.Red
        Voice.mono -> Ui.Black to Ui.Muted
        on -> Ui.Red to Ui.OnAccent
        else -> Ui.Border to (if (Ui.theme.dark) Ui.Muted else Color.White)
    }
    Box(
        Modifier.size(width = 52.dp, height = 30.dp).clip(track).background(trackColor)
            .border(1.dp, if (on) trackColor else Ui.Chalk.copy(alpha = if (square) 0.5f else 0.28f), track)
            .clickable(enabled = enabled) { onToggle(!on) }.padding(horizontal = 4.dp),
        contentAlignment = if (on) Alignment.CenterEnd else Alignment.CenterStart,
    ) {
        Box(Modifier.size(20.dp).clip(if (square) RoundedCornerShape(0.dp) else CircleShape).background(knob))
    }
}

/** Umschalter: two or three short choices side by side, all visible, the chosen one filled. */
@Composable
fun RowSegments(items: List<String>, selected: Int, width: Dp = Rows.COLUMN, enabled: Boolean = true, onPick: (Int) -> Unit) {
    val r = minOf(Ui.theme.style.button, 19f)
    Row(
        Modifier.width(width).height(Rows.FIELD).clip(Rows.shape(r)).background(Ui.Black)
            .border(1.dp, Ui.Border, Rows.shape(r)).padding(3.dp).alpha(if (enabled) 1f else 0.5f),
    ) {
        items.forEachIndexed { i, label ->
            val on = i == selected
            Box(
                Modifier.weight(1f).height(Rows.FIELD).clip(Rows.shape(maxOf(r - 3f, 0f))).background(if (on) Ui.Chalk else Color.Transparent)
                    .clickable(enabled = enabled && !on) { onPick(i) },
                contentAlignment = Alignment.Center,
            ) {
                Text(label, color = if (on) Ui.Black else Ui.Chalk.copy(alpha = 0.8f), fontSize = 13.sp, fontWeight = if (on) FontWeight.Bold else FontWeight.Normal, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

/** Auswahlfeld: the chosen value; a field with ⌄, or (as the design says) the value as text with ›. */
@Composable
fun RowField(value: String, enabled: Boolean = true, onClick: () -> Unit) {
    if (Rows.asText) {
        Row(Modifier.widthIn(max = Rows.COLUMN).clickable(enabled = enabled, onClick = onClick).padding(vertical = 6.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(9.dp)) {
            Text(value, color = Ui.Muted, fontSize = 14.sp, fontFamily = Voice.metaFont, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
            GlyphIcon(Glyph.FORWARD, Ui.Muted, 16.dp)
        }
        return
    }
    Row(
        Modifier.width(Rows.COLUMN).height(Rows.FIELD).clip(Rows.field).background(Rows.ground)
            .then(if (Ui.theme.style.fill == Fill.TONAL) Modifier else Modifier.border(1.dp, Ui.Border, Rows.field))
            .clickable(enabled = enabled, onClick = onClick).padding(start = 17.dp, end = 13.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(value, color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
        GlyphIcon(Glyph.CHEVRON_DOWN, Ui.Muted, 16.dp)
    }
}

/**
 * Auswahlfeld with its list: [choices] (value, name) open at the field in a small menu (264 dp,
 * 40 dp rows, the chosen one ticked).
 */
@Composable
fun RowSelect(choices: List<Pair<String, String>>, value: String, enabled: Boolean = true, onOpen: () -> Unit = {}, onPick: (String) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        RowField(choices.firstOrNull { it.first == value }?.second ?: value, enabled) { onOpen(); open = true }
        if (open) {
            val gap = with(LocalDensity.current) { 6.dp.roundToPx() }
            Popup(popupPositionProvider = remember(gap) { UnderEnd(gap) }, onDismissRequest = { open = false }, properties = PopupProperties(focusable = true)) {
                MenuPanel {
                    val tick: @Composable () -> Unit = { GlyphIcon(Glyph.CHECK, Ui.Red, 16.dp) }
                    choices.forEach { (v, label) ->
                        MenuRow(null, label, trailing = if (v == value) tick else null) { open = false; if (v != value) onPick(v) }
                    }
                }
            }
        }
    }
}

/** A popup under its anchor, its right edge on the anchor's (the control column's line); above it when there is no room below. */
class UnderEnd(private val gap: Int) : PopupPositionProvider {
    override fun calculatePosition(anchorBounds: IntRect, windowSize: IntSize, layoutDirection: LayoutDirection, popupContentSize: IntSize): IntOffset {
        val x = (anchorBounds.right - popupContentSize.width).coerceIn(0, maxOf(0, windowSize.width - popupContentSize.width))
        val below = anchorBounds.bottom + gap
        val y = if (below + popupContentSize.height > windowSize.height && anchorBounds.top - gap - popupContentSize.height >= 0) anchorBounds.top - gap - popupContentSize.height
        else below.coerceAtMost(maxOf(0, windowSize.height - popupContentSize.height))
        return IntOffset(x, y)
    }
}

/** Below its button from its left edge on; above it when there is no room below. */
class UnderStart(private val gap: Int) : PopupPositionProvider {
    override fun calculatePosition(anchorBounds: IntRect, windowSize: IntSize, layoutDirection: LayoutDirection, popupContentSize: IntSize): IntOffset {
        val y = UnderEnd(gap).calculatePosition(anchorBounds, windowSize, layoutDirection, popupContentSize).y
        return IntOffset(anchorBounds.left.coerceIn(0, maxOf(0, windowSize.width - popupContentSize.width)), y)
    }
}

/** Zähler: − the number +, as wide as a field. */
@Composable
fun RowCounter(value: String, enabled: Boolean = true, onMinus: (() -> Unit)?, onPlus: (() -> Unit)?) {
    Row(
        Modifier.width(Rows.COLUMN).height(Rows.FIELD).clip(Rows.field).background(Rows.ground)
            .then(if (Ui.theme.style.fill == Fill.TONAL) Modifier else Modifier.border(1.dp, Ui.Border, Rows.field)).padding(horizontal = 5.dp)
            .alpha(if (enabled) 1f else 0.5f),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        StepDot(Glyph.MINUS, enabled && onMinus != null) { onMinus?.invoke() }
        Text(value, color = Ui.Chalk, fontSize = 14.sp, fontWeight = FontWeight.Medium, maxLines = 1, modifier = Modifier.weight(1f), textAlign = androidx.compose.ui.text.style.TextAlign.Center)
        StepDot(Glyph.PLUS, enabled && onPlus != null) { onPlus?.invoke() }
    }
}

@Composable
private fun StepDot(g: Glyph, enabled: Boolean, onClick: () -> Unit) {
    Box(Modifier.size(28.dp).clip(Rows.shape(14f)).background(Ui.Chalk.copy(alpha = 0.08f)).clickable(enabled = enabled, onClick = onClick), contentAlignment = Alignment.Center) {
        GlyphIcon(g, if (enabled) Ui.Chalk else Ui.Muted.copy(alpha = 0.5f), 15.dp)
    }
}

/** Weiter: what is set there (maybe a colour dot first), then ›. The row itself opens the topic. */
@Composable
fun RowNext(value: String, dot: Color? = null) {
    Row(Modifier.widthIn(max = Rows.COLUMN + 40.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(9.dp)) {
        if (dot != null) Box(Modifier.size(12.dp).clip(CircleShape).background(dot))
        if (value.isNotEmpty()) Text(value, color = Ui.Muted, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
        GlyphIcon(Glyph.FORWARD, Ui.Muted, 16.dp)
    }
}

/** Knopf: something happens at once; it ends on the line. */
@Composable
fun RowButton(label: String, kind: BtnKind = BtnKind.SECONDARY, enabled: Boolean = true, onClick: () -> Unit) =
    Btn(label, kind, enabled = enabled, onClick = onClick)

/** Regler: a slider in the control column. */
@Composable
fun RowSlider(value: Float, range: ClosedFloatingPointRange<Float>, enabled: Boolean = true, onDone: () -> Unit = {}, onChange: (Float) -> Unit) {
    Box(Modifier.width(Rows.COLUMN)) { N0Slider(value, onChange, range, enabled = enabled, onDone = onDone) }
}

// --- the right side ("warum") ----------------------------------------------------------------

/**
 * What a picked row does, and its choices big: its name, the sentence, then [choices] (tiles,
 * a big switch, a big counter …) and, for what can sync ([key]), "Gilt für".
 */
@Composable
fun WhyBody(name: String, help: String, lead: (@Composable () -> Unit)? = null, key: String? = null, choices: (@Composable () -> Unit)? = null) {
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(11.dp)) {
            lead?.invoke()
            Text(name, color = Ui.Chalk, fontSize = (19f * Ui.look.fontScale).sp, fontFamily = Voice.titleFont, fontWeight = FontWeight.Bold)
        }
        if (help.isNotEmpty()) Text(help, color = Ui.Chalk.copy(alpha = 0.78f), fontSize = 14.5.sp, lineHeight = 21.sp)
        choices?.let { Spacer(Modifier.height(4.dp)); it() }
        if (key != null) AppliesTo(key)
    }
}

/**
 * "Gilt für  Dieses Tablet | Alle Geräte" (pkg G): setting [key] on every device of the person, or
 * this tablet's own; it starts as its topic on the device page says.
 */
@Composable
fun AppliesTo(key: String) {
    val all = Together.keySame(key)
    val others = SyncHub.devices.size
    val topic = uniffi.n0te_ffi.togetherTopicOf(key)?.let { id -> uniffi.n0te_ffi.togetherTopics(false).firstOrNull { it.id == id }?.name } ?: ""
    Column(Modifier.padding(top = 8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("Gilt für", color = Ui.Chalk.copy(alpha = 0.78f), fontSize = 14.sp, modifier = Modifier.weight(1f))
            RowSegments(listOf("Dieses Tablet", "Alle Geräte"), if (all) 1 else 0, width = 222.dp) { i -> Together.setKey(key, i == 1) }
        }
        Text(
            when {
                others == 0 -> "Mit einem zweiten Gerät gilt es dort gleich mit."
                all -> "Ändert sich auf allen ${others + 1} Geräten mit."
                else -> "Nur hier. Wie „$topic“ überall gilt: Geräte & Freunde."
            }, color = Ui.Muted, fontSize = 12.sp, lineHeight = 16.sp)
    }
}

/** The choices of a picked row as big tiles (an icon and a word each), the chosen one framed in the accent. */
@Composable
fun ChoiceTiles(items: List<Triple<String, String, Glyph?>>, value: String, onPick: (String) -> Unit) {
    val perRow = if (items.size <= 5) items.size else 3
    Column(verticalArrangement = Arrangement.spacedBy(7.dp)) {
        items.chunked(maxOf(perRow, 1)).forEach { line ->
            Row(horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                line.forEach { (v, label, g) ->
                    val on = v == value
                    Column(
                        Modifier.weight(1f).height(72.dp).clip(Rows.shape(17f)).background(if (on) Ui.Chalk.copy(alpha = 0.1f) else Rows.ground)
                            .then(if (on) Modifier.border(2.dp, Ui.Red, Rows.shape(17f)) else Modifier)
                            .clickable { onPick(v) }.padding(horizontal = 4.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.Center,
                    ) {
                        if (g != null) GlyphIcon(g, Ui.Chalk, 21.dp)
                        Text(label, color = if (on) Ui.Chalk else Ui.Chalk.copy(alpha = 0.8f), fontSize = if (g != null) 11.sp else 13.sp, maxLines = 2, overflow = TextOverflow.Ellipsis,
                            textAlign = androidx.compose.ui.text.style.TextAlign.Center, modifier = Modifier.padding(top = if (g != null) 7.dp else 0.dp))
                    }
                }
                repeat(perRow - line.size) { Spacer(Modifier.weight(1f)) }
            }
        }
    }
}
