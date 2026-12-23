package dev.n0bridge.n0te

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.ExperimentalTextApi
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontVariation
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** The fonts (the same as the laptop's): Space Grotesk, Space Mono, Doto; serif from the system. */
object Type {
    val Sans = FontFamily(
        Font(R.font.space_grotesk_regular, FontWeight.Normal),
        Font(R.font.space_grotesk_medium, FontWeight.Medium),
        Font(R.font.space_grotesk_bold, FontWeight.Bold),
    )
    val Mono = FontFamily(Font(R.font.space_mono_regular, FontWeight.Normal), Font(R.font.space_mono_bold, FontWeight.Bold))
    @OptIn(ExperimentalTextApi::class)
    val Dot = FontFamily(Font(R.font.doto, FontWeight.Black, variationSettings = FontVariation.Settings(FontVariation.weight(900))))
    val Serif = FontFamily.Serif
    // 1.0's design faces (core look::Font), all SIL OFL.
    val Hand = FontFamily(Font(R.font.patrick_hand))
    val Display = FontFamily(Font(R.font.playfair_display, FontWeight.Normal), Font(R.font.playfair_display_italic, FontWeight.Normal, FontStyle.Italic))
    val Fraktur = FontFamily(Font(R.font.unifraktur_cook, FontWeight.Bold))
    val Pixel = FontFamily(Font(R.font.silkscreen, FontWeight.Normal), Font(R.font.silkscreen_bold, FontWeight.Bold))
    val Elegant = FontFamily(Font(R.font.cormorant_garamond, FontWeight.SemiBold))
    val Terminal = FontFamily(Font(R.font.vt323))

    /** A design face by its core id ("grotesk", "hand", …); unknown ones: Space Grotesk. */
    fun of(id: String): FontFamily = when (id) {
        "mono" -> Mono; "dot" -> Dot; "serif" -> Serif; "hand" -> Hand; "display" -> Display; "fraktur" -> Fraktur
        "pixel" -> Pixel; "elegant" -> Elegant; "terminal" -> Terminal; else -> Sans
    }

    /** How large a face reads next to Space Grotesk at the same size (as theme.rs `optical` on the laptop). */
    fun optical(id: String): Float = when (id) {
        "mono" -> 0.86f; "dot" -> 1.3f; "serif" -> 1.04f; "hand" -> 1.15f; "fraktur" -> 1.12f; "pixel" -> 0.8f; "elegant" -> 1.2f; "terminal" -> 1.3f; else -> 1f
    }

    /** [text] in a look's case ("keep", "upper", "lower"). */
    fun cased(text: String, case: String) = when (case) { "upper" -> text.uppercase(); "lower" -> text.lowercase(); else -> text }
}

/** The design's voice, read by every styled control. */
object Voice {
    private val s get() = Ui.theme.style
    private val l get() = Ui.look
    /** Mono caps labels (small and wide: they shout). */
    val mono get() = l.fontLabel == "mono" && l.labelCase == "upper"
    /** Labels are written in sentence case; the design picks their case (the mono designs shout). */
    fun cased(text: String) = Type.cased(text, l.labelCase)
    val labelFont get() = Type.of(l.fontLabel)
    val labelWeight get() = if (mono) FontWeight.Bold else FontWeight.Medium
    val labelSize get() = (if (mono) 12f else if (l.fontLabel == "serif") 14.5f else 14f * minOf(Type.optical(l.fontLabel), 1.15f)).div(Type.optical(l.fontBody)).sp
    val labelSpacing get() = if (mono) 1.sp else 0.sp
    /** Small facts (counts, ages). */
    val metaFont get() = Type.of(l.fontLabel)
    /** Names of things (cards, options, settings rows). */
    val titleFont get() = if (l.fontHeading == "serif") Type.Serif else Type.of(l.fontBody)
    /** The secondary surface of tonal designs: a tint of the accent on dark, a grey on light. */
    val tonal get() = if (Ui.theme.dark) Ui.Red.copy(alpha = 0.16f) else Ui.Elevated
    val tonalStrong get() = if (Ui.theme.dark) Ui.Red.copy(alpha = 0.26f) else Ui.Border
    /** A hairline for the outlined and ruled designs. */
    val line get() = when (s.fill) { Fill.RULE -> Ui.Chalk.copy(alpha = 0.32f); Fill.OUTLINE -> Ui.Border; Fill.TONAL -> Color.Transparent }
}

/**
 * Body text in the design's face and size for everything below (core look: fonts.body and scale;
 * the system's own text size applies on top).
 */
@Composable
fun N0teType(content: @Composable () -> Unit) {
    val l = Ui.look
    // The system bars follow a design picked (or tried in the Werkstatt) while the screen is open.
    val host = androidx.compose.ui.platform.LocalContext.current as? android.app.Activity
    androidx.compose.runtime.LaunchedEffect(Ui.theme.bg, Ui.theme.dark) { host?.let { Themes.applyWindow(it) } }
    val d = androidx.compose.ui.platform.LocalDensity.current
    // Nested N0teType (a menu in a screen) must not scale twice.
    val scaled = LocalScaled.current
    val k = if (scaled) 1f else l.fontScale * Type.optical(l.fontBody)
    CompositionLocalProvider(
        LocalScaled provides true,
        androidx.compose.ui.platform.LocalDensity provides androidx.compose.ui.unit.Density(d.density, d.fontScale * k),
        LocalTextStyle provides TextStyle(fontFamily = Type.of(l.fontBody), color = Ui.Chalk),
        content = content,
    )
}

private val LocalScaled = androidx.compose.runtime.compositionLocalOf { false }

/** PRIMARY: the one main action; DANGER: deletes something (quiet, in the signal colour). */
enum class BtnKind { PRIMARY, SECONDARY, QUIET, SELECTED, DANGER }

/** A button in the design's shape and voice. Write [text] in sentence case. */
@Composable
fun Btn(text: String, kind: BtnKind = BtnKind.SECONDARY, modifier: Modifier = Modifier, enabled: Boolean = true, keepCase: Boolean = false, onClick: () -> Unit) {
    val st = Ui.theme.style
    val (bg, fg, line) = when (kind) {
        BtnKind.PRIMARY -> Triple(Ui.Red, Ui.OnAccent, Ui.Red)
        BtnKind.SELECTED -> Triple(Ui.Chalk, Ui.Black, Ui.Chalk)
        BtnKind.QUIET -> Triple(Color.Transparent, Ui.Muted, Color.Transparent)
        BtnKind.DANGER -> Triple(Color.Transparent, Ui.Red, Color.Transparent)
        BtnKind.SECONDARY -> when (st.fill) {
            Fill.OUTLINE -> Triple(Color.Transparent, Ui.Chalk, Ui.Border)
            Fill.TONAL -> Triple(Voice.tonal, Ui.Chalk, Color.Transparent)
            Fill.RULE -> Triple(Color.Transparent, Ui.Chalk, Ui.Chalk.copy(alpha = 0.5f))
        }
    }
    Box(
        modifier
            .lookBox(bg, line, st.button, Chrome.seed(text), if (st.lift && kind == BtnKind.PRIMARY) 3.dp else 0.dp,
                width = if (kind == BtnKind.SECONDARY) maxOf(1f, Ui.look.border) else 1f)
            .clickable(enabled = enabled) { Diag.log("ui", "Knopf „$text“"); onClick() }
            .padding(horizontal = if (Voice.mono) 16.dp else 18.dp, vertical = 10.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(if (keepCase) text else Voice.cased(text), color = if (enabled) fg else fg.copy(alpha = 0.45f), fontSize = Voice.labelSize, fontFamily = Voice.labelFont,
            fontWeight = Voice.labelWeight, letterSpacing = Voice.labelSpacing, maxLines = 1, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
    }
}

/** The old name: a secondary button, or the primary one. */
@Composable
fun Pill(text: String, primary: Boolean = false, onClick: () -> Unit) = Btn(text, if (primary) BtnKind.PRIMARY else BtnKind.SECONDARY, onClick = onClick)

/** A choice among a few (paper, page size): the chosen one is filled. */
@Composable
fun Choice(text: String, on: Boolean, keepCase: Boolean = false, onClick: () -> Unit) = Btn(text, if (on) BtnKind.SELECTED else BtnKind.SECONDARY, keepCase = keepCase, onClick = onClick)

/** A compact choice for menus (nib, format): the chosen one is filled. */
@Composable
fun SmallChoice(text: String, on: Boolean, enabled: Boolean = true, keepCase: Boolean = false, onClick: () -> Unit) {
    val st = Ui.theme.style
    Text(if (keepCase) text else Voice.cased(text), color = if (on) Ui.Black else Ui.Chalk, fontSize = 12.sp, fontFamily = Voice.labelFont, letterSpacing = Voice.labelSpacing,
        fontWeight = if (on) FontWeight.Bold else FontWeight.Normal, maxLines = 1,
        modifier = Modifier.clip(Chrome.shape(minOf(st.button, 10f), Chrome.seed(text)))
            .background(if (on) Ui.Chalk else if (st.fill == Fill.TONAL) Voice.tonal else Ui.Elevated)
            .clickable(enabled = enabled, onClick = onClick).padding(horizontal = 10.dp, vertical = 7.dp))
}


/** One line of a changelog: a small accent dot, then the change. */
@Composable
fun ChangeItem(text: String) {
    Row(verticalAlignment = Alignment.Top) {
        Box(Modifier.padding(top = 8.dp).size(6.dp).clip(androidx.compose.foundation.shape.CircleShape).background(Ui.Red))
        Text(text, color = Ui.Chalk, fontSize = 14.sp, lineHeight = 20.sp, modifier = Modifier.padding(start = 12.dp))
    }
}

@Composable
fun Caption(text: String, modifier: Modifier = Modifier) {
    val l = Ui.look
    when {
        Voice.mono -> Text(text.uppercase(), modifier, color = Ui.Muted, fontSize = (11f / Type.optical(l.fontBody)).sp, fontFamily = Type.Mono, letterSpacing = 1.5.sp)
        l.fontLabel == "serif" -> Text(Type.cased(text, l.labelCase), modifier, color = Ui.Muted, fontSize = (14f / Type.optical(l.fontBody)).sp, fontFamily = Type.Serif, fontStyle = FontStyle.Italic)
        else -> Text(Type.cased(text, l.labelCase), modifier, color = Ui.Muted, fontSize = (13f * minOf(Type.optical(l.fontLabel), 1.15f) / Type.optical(l.fontBody)).sp, fontFamily = Type.of(l.fontLabel), fontWeight = FontWeight.Medium)
    }
}

/** A heading in the design's display face. */
@Composable
fun Heading(text: String, size: TextUnit = 28.sp, modifier: Modifier = Modifier, oneLine: Boolean = false, deco: Boolean = false) {
    // One line: a long one ends in "…" (it never squeezes what stands beside it).
    val lines = if (oneLine) 1 else Int.MAX_VALUE
    val cut = if (oneLine) androidx.compose.ui.text.style.TextOverflow.Ellipsis else androidx.compose.ui.text.style.TextOverflow.Clip
    val l = Ui.look
    val t = Type.cased(text, l.headingCase)
    val k = 1f / Type.optical(l.fontBody)
    val (sz, family, weight) = when (l.fontHeading) {
        "dot" -> Triple(size * 1.3f * k, Type.Dot, null)
        "mono" -> Triple(size * 0.8f * k, Type.Mono, FontWeight.Bold)
        "grotesk" -> Triple(size * k, Type.Sans, FontWeight.Bold)
        "serif" -> Triple(size * 1.05f * k, Type.Serif, FontWeight.Medium)
        else -> Triple(size * Type.optical(l.fontHeading) * k, Type.of(l.fontHeading), FontWeight.Bold)
    }
    // A title's own flourish (the library's, as drawn): a second print under a hard-shadowed
    // design, a pen's wavy line under hand-drawn ones, a newspaper's rules above and below.
    val shadow = if (deco && l.shadow == "hard") androidx.compose.ui.graphics.Shadow(Ui.Red, androidx.compose.ui.geometry.Offset(8f, 8f), 0f) else null
    val draw = when {
        !deco -> modifier
        l.line == "hand" -> modifier.drawBehind {
            val step = 6.dp.toPx()
            val y = this.size.height + 1.dp.toPx()
            val path = androidx.compose.ui.graphics.Path().apply {
                moveTo(0f, y)
                var x = 0f
                var up = true
                while (x < this@drawBehind.size.width) { quadraticTo(x + step / 2, y + (if (up) -3.dp.toPx() else 3.dp.toPx()), x + step, y); x += step; up = !up }
            }
            drawPath(path, Ui.Red, style = androidx.compose.ui.graphics.drawscope.Stroke(1.6.dp.toPx()))
        }
        l.line == "double" -> modifier.drawBehind {
            val w = this.size.width
            val h = this.size.height
            for (y in listOf(-5.dp.toPx(), -2.dp.toPx(), h + 3.dp.toPx())) drawLine(Ui.Chalk, androidx.compose.ui.geometry.Offset(0f, y), androidx.compose.ui.geometry.Offset(w, y), 1.dp.toPx())
        }
        else -> modifier
    }
    Text(t, draw, color = Ui.Chalk, fontSize = sz, fontFamily = family, fontWeight = weight, letterSpacing = if (l.fontHeading == "mono") 2.sp else androidx.compose.ui.unit.TextUnit.Unspecified,
        maxLines = lines, overflow = cut, style = LocalTextStyle.current.copy(shadow = shadow))
}

/** A dialog or floating card. */
fun Modifier.panel(seed: UInt = 17u): Modifier {
    val st = Ui.theme.style
    val bg = if (st.fill == Fill.TONAL && Ui.theme.dark) Ui.Elevated else Ui.Surface
    val line = if (Voice.line.alpha > 0f) (if (st.fill == Fill.RULE) Ui.Chalk.copy(alpha = 0.4f) else Ui.Border) else Color.Transparent
    // A see-through design (glass) lies on its own ground here: the dimmed screen or the library's
    // words under a dialog would show through.
    val ground = if (Ui.look.glass > 0f) background(Ui.Black, Chrome.shape(st.panel, seed)) else this
    return ground.lookBox(bg, line, st.panel, seed, if (st.lift) 18.dp else 0.dp)
}

/** A floating bar in the editor (toolbar, outline, chips): its radius capped by the design's. */
fun Modifier.bar(radius: Float): Modifier {
    val st = Ui.theme.style
    val shape = Chrome.shape(minOf(st.panel, radius), 23u)
    return this.clip(shape).background(Ui.Bar)
        .then(if (Voice.line.alpha > 0f) Modifier.border(1.dp, if (st.fill == Fill.RULE) Ui.Chalk.copy(alpha = 0.4f) else Ui.Border, shape) else Modifier)
}

/** A group inside a screen (a settings section). */
fun Modifier.group(seed: UInt = 31u): Modifier {
    val st = Ui.theme.style
    val r = minOf(st.card, 18f)
    return when (st.fill) {
        Fill.TONAL -> lookBox(Ui.Surface, Color.Transparent, r, seed, if (st.lift) 2.dp else 0.dp)
        Fill.OUTLINE -> lookBox(Ui.Surface, Ui.Border, r, seed)
        Fill.RULE -> lookBox(Color.Transparent, Ui.Chalk.copy(alpha = 0.22f), r, seed)
    }
}

/** A notebook card. */
fun Modifier.cardBox(seed: UInt = 41u): Modifier {
    val st = Ui.theme.style
    return when (st.fill) {
        Fill.TONAL -> lookBox(Ui.Surface, Color.Transparent, st.card, seed, if (st.lift) 4.dp else 0.dp)
        Fill.OUTLINE -> lookBox(Ui.Surface, Ui.Border, st.card, seed)
        Fill.RULE -> lookBox(Color.Transparent, Ui.Chalk.copy(alpha = 0.22f), st.card, seed)
    }
}

/** A selectable tile (export scope, design): the chosen one carries the accent. */
fun Modifier.option(on: Boolean, seed: UInt = 53u): Modifier {
    val st = Ui.theme.style
    val bg = if (st.fill == Fill.TONAL) Voice.tonal else Ui.Surface
    val line = when {
        on -> Ui.Red
        st.fill == Fill.TONAL -> Color.Transparent
        st.fill == Fill.RULE -> Ui.Chalk.copy(alpha = 0.3f)
        else -> Ui.Border
    }
    return lookBox(bg, line, minOf(st.card, 16f), seed, width = if (on) 2f else maxOf(1f, Ui.look.border))
}

/** The knob of a mono design's switch that is on: the accent, but the ground's colour where the text is as good as the accent (it couldn't be seen on its track). */
val knobOn: Color get() {
    val a = Ui.Red.luminance(); val b = Ui.Chalk.luminance()
    return if ((maxOf(a, b) + 0.05f) / (minOf(a, b) + 0.05f) < 1.5f) Ui.Black else Ui.Red
}

/** A switch that is off and the rest of a slider's track: a quiet tint, never the border colour (some designs draw their lines as bright as their text: it looked on), and never as bright as the accent (core design.rs `off_track`). */
val offTrack: Color get() {
    val t = Ui.theme; val glass = Ui.look.glass > 0f
    offTracks?.let { if (it.first === t && it.second == glass) return it.third }
    fun rgb(c: Long) = (c and 0xFFFFFF).toUInt()
    return Color(0xFF000000L or uniffi.n0te_ffi.designOffTrack(rgb(t.surface), rgb(t.fg), rgb(t.accent), rgb(t.muted), t.dark, glass).toLong()).also { offTracks = Triple(t, glass, it) }
}
private var offTracks: Triple<Theme, Boolean, Color>? = null

/** An on/off switch: a pill (square in OLED); Nothing-style light track with the red knob in the mono designs. */
@Composable
fun Switch(value: Boolean) {
    val st = Ui.theme.style
    val square = st.fill == Fill.RULE
    val track = Chrome.shape(if (square) 0f else 14f, 83u)
    val (trackColor, knob) = when {
        Voice.mono && value -> Ui.Chalk to knobOn
        Voice.mono -> Ui.Black to Ui.Muted
        value -> Ui.Red to Ui.OnAccent
        else -> offTrack to (if (Ui.theme.dark) Ui.Muted else Color.White)
    }
    Box(
        Modifier.size(width = 48.dp, height = 28.dp).clip(track).background(trackColor)
            .border(1.dp, if (value) trackColor else if (square) Ui.Chalk.copy(alpha = 0.5f) else Ui.Border, track).padding(4.dp),
        contentAlignment = if (value) Alignment.CenterEnd else Alignment.CenterStart,
    ) {
        Box(Modifier.size(20.dp).clip(if (square) RoundedCornerShape(0.dp) else CircleShape).background(knob))
    }
}

/**
 * A slider in the design: a thin track, the filled part and a round knob in the accent. The
 * whole 40 dp row takes the finger; [onDone] runs when it lets go (save, apply to the page).
 */
@Composable
fun N0Slider(value: Float, onChange: (Float) -> Unit, range: ClosedFloatingPointRange<Float>, modifier: Modifier = Modifier,
             enabled: Boolean = true, onDone: () -> Unit = {}) {
    val square = Ui.theme.style.fill == Fill.RULE
    val span = (range.endInclusive - range.start).takeIf { it > 0f } ?: 1f
    val f = ((value - range.start) / span).coerceIn(0f, 1f)
    val latest = androidx.compose.runtime.rememberUpdatedState(onChange)
    val done = androidx.compose.runtime.rememberUpdatedState(onDone)
    fun at(x: Float, w: Int) = range.start + (x / w.coerceAtLeast(1)).coerceIn(0f, 1f) * span
    androidx.compose.foundation.layout.BoxWithConstraints(
        modifier.height(40.dp).fillMaxWidth().alpha(if (enabled) 1f else 0.4f)
            .then(if (!enabled) Modifier else Modifier.pointerInput(range) {
                detectTapGestures(onTap = { latest.value(at(it.x, size.width)); done.value() })
            }.pointerInput(range) {
                detectHorizontalDragGestures(
                    onDragStart = { latest.value(at(it.x, size.width)) },
                    onDragEnd = { done.value() },
                    onDragCancel = { done.value() },
                ) { change, _ -> change.consume(); latest.value(at(change.position.x, size.width)) }
            }),
        contentAlignment = Alignment.CenterStart,
    ) {
        val knob = 18.dp
        val track = RoundedCornerShape(if (square) 0.dp else 2.dp)
        Box(Modifier.fillMaxWidth().padding(horizontal = knob / 2).height(4.dp).clip(track).background(offTrack))
        Box(Modifier.padding(start = knob / 2).width((maxWidth - knob) * f).height(4.dp).clip(track).background(Ui.Red))
        Box(Modifier.offset(x = (maxWidth - knob) * f).size(knob).clip(if (square) RoundedCornerShape(0.dp) else CircleShape).background(Ui.Red))
    }
}

/** A one-line text field in the design's shape, with an optional [label] above it. */
@Composable
fun Field(value: String, hint: String, mono: Boolean = false, digits: Boolean = false, label: String? = null, number: Boolean = false,
          modifier: Modifier = Modifier, onChange: (String) -> Unit) {
    if (label != null) {
        androidx.compose.foundation.layout.Column(modifier, verticalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(6.dp)) {
            Caption(label)
            Field(value, hint, mono, digits, null, number, Modifier, onChange)
        }
        return
    }
    val st = Ui.theme.style
    val bg = if (st.fill == Fill.TONAL) Voice.tonal else Ui.Black
    val line = if (st.fill == Fill.TONAL) Color.Transparent else if (st.fill == Fill.RULE) Ui.Chalk.copy(alpha = 0.35f) else Ui.Border
    Box(
        modifier.fillMaxWidth().lookBox(bg, line, minOf(st.button, 12f), 61u)
            .padding(horizontal = 14.dp, vertical = 12.dp)
    ) {
        val font = if (mono) Type.Mono else Type.of(Ui.look.fontBody)
        if (value.isEmpty()) Text(hint, color = Ui.Muted, fontSize = 15.sp, fontFamily = font)
        BasicTextField(value, onChange, singleLine = true, textStyle = TextStyle(color = Ui.Chalk, fontSize = 15.sp, fontFamily = font),
            cursorBrush = SolidColor(Ui.Red), modifier = Modifier.fillMaxWidth(),
            // Numbers only (a PIN): the number pad instead of letters.
            keyboardOptions = when {
                digits -> androidx.compose.foundation.text.KeyboardOptions(keyboardType = androidx.compose.ui.text.input.KeyboardType.NumberPassword)
                number -> androidx.compose.foundation.text.KeyboardOptions(keyboardType = androidx.compose.ui.text.input.KeyboardType.Decimal)
                else -> androidx.compose.foundation.text.KeyboardOptions.Default
            })
    }
}

/**
 * A tap target in the tool bar: it lightens while pressed and nothing else. No hover or focus
 * ring: the S Pen hovering over a button and leaving the screen's range right there never
 * tells the button it left, and the ring would stay behind on a tool that isn't selected.
 */
@androidx.compose.runtime.Composable
@OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
fun Modifier.toolTap(enabled: Boolean = true, onLongClick: (() -> Unit)? = null, onClick: () -> Unit): Modifier {
    val source = androidx.compose.runtime.remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
    val pressed = source.collectIsPressedAsState()
    return this.background(if (pressed.value) Ui.Chalk.copy(alpha = 0.16f) else Color.Transparent)
        .combinedClickable(interactionSource = source, indication = null, enabled = enabled, onLongClick = onLongClick, onClick = onClick)
}
