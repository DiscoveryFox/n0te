package dev.n0bridge.n0te

import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.n0te_ffi.FfiOffer

/**
 * What floats over the notebook, the library and the settings for devices working together
 * (pkg G, Zusammen6): "Gilt auf 4 Geräten · Rückgängig", Weitermachen's "Seite 4 · Öffnen", two
 * views together with "Trennen". [open]: the notebooks on this screen (null: the settings, only
 * the note).
 */
@Composable
fun TogetherLayer(modifier: Modifier, open: List<String>?) {
    val note = Together.note
    val offer = Together.offer.takeIf { open != null && Together.state.continueOffer }
    val pair = Together.pair?.takeIf { open != null && it.notebook in open }
    if (note == null && offer == null && pair == null) return
    Column(modifier.padding(horizontal = 12.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp)) {
        note?.let { n ->
            Chip(Glyph.SWAP) {
                Text(n.text, color = Ui.Chalk, fontSize = 14.sp, maxLines = 1)
                if (n.undo != null) Act(Ui.word("undo", "Rückgängig")) { Together.undoNote() }
                Shut("Schließen") { Together.note = null }
            }
        }
        offer?.let { o ->
            Chip(TogetherText.glyph(o.kind)) {
                // (A long title is shortened, its page stays.)
                val (title, page) = placeParts(TogetherText.offer(o, o.notebook in open.orEmpty()))
                Text(title, color = Ui.Chalk, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                if (page.isNotEmpty()) Text(page, color = Ui.Chalk, fontSize = 15.sp, maxLines = 1, softWrap = false)
                Act("Öffnen") { Together.takeOffer() }
                Shut("Nicht weitermachen") { Together.dismissOffer() }
            }
        }
        pair?.let { p ->
            Chip(if (p.role == Together.MUTUAL) Glyph.SWAP else Glyph.PEN) {
                Text(TogetherText.pair(p.role, p.name), color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                Act("Trennen") { Together.endPair(tell = true) }
            }
        }
    }
}

/** The words of the chips (JVM-tested). */
object TogetherText {
    /** "Seite 4" in the notebook open here, else "Analysis · Seite 4". */
    fun offer(o: FfiOffer, openHere: Boolean): String {
        val page = if (o.page > 0u) "Seite ${o.page}" else ""
        return if (page.isEmpty()) o.title else if (openHere) page else "${o.title} · $page"
    }

    fun pair(role: Int, name: String) = when (role) {
        Together.PEN -> "Schreibfläche für $name"
        Together.SCREEN -> "$name ist dein Stift"
        else -> "Mit $name · ihr folgt einander"
    }

    fun glyph(kind: String): Glyph = if (kind == "laptop" || kind == "pc") Glyph.LAPTOP else Glyph.TABLET
}

/** A chip on the design's bar; a finger or the pen on it never writes on the page below. */
@Composable
private fun Chip(g: Glyph, content: @Composable androidx.compose.foundation.layout.RowScope.() -> Unit) {
    Row(
        Modifier.widthIn(max = 460.dp).height(48.dp).bar(24f)
            .pointerInput(Unit) { awaitEachGesture { awaitFirstDown(requireUnconsumed = false); do { val e = awaitPointerEvent(); e.changes.forEach { it.consume() } } while (e.changes.any { it.pressed }) } }
            .padding(start = 18.dp, end = 8.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        GlyphIcon(g, Ui.Chalk, 18.dp)
        content()
    }
}

@Composable
private fun Act(label: String, onClick: () -> Unit) {
    Box(Modifier.height(36.dp).clip(Rows.shape(12f)).clickable(onClick = onClick).padding(horizontal = 8.dp), contentAlignment = Alignment.Center) {
        Text(label, color = Ui.Red, fontSize = 15.sp, fontWeight = FontWeight.Bold, maxLines = 1)
    }
}

@Composable
private fun Shut(what: String, onClick: () -> Unit) {
    Box(Modifier.size(34.dp).clip(CircleShape).clickable(onClick = onClick).semantics { contentDescription = what }, contentAlignment = Alignment.Center) { GlyphIcon(Glyph.CLOSE, Ui.Muted, 14.dp) }
}
