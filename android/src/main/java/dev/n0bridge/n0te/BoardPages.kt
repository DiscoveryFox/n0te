package dev.n0bridge.n0te

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.n0te_ffi.FfiBackground

/** "In Seiten umwandeln": what the board dialog offers, without any screen (the laptop's board_pages.rs). */
object BoardPages {
    /** The formats for the grid (ids of the core's page formats). */
    val FORMATS = listOf("a4", "a5", "letter")

    /** A format's page size in points, upright or on its side. */
    fun size(format: String, landscape: Boolean): Pair<Float, Float> {
        val f = Formats.all.firstOrNull { it.id == format } ?: Formats.all.first()
        return Formats.oriented(f.width, f.height, landscape)
    }

    /** What a plan ([pages, rows, widest row, w, h] from the core; [-1, pages]: too many) says; null for an empty board or one too large for a page. */
    fun describe(plan: List<Float>, one: Boolean): String? {
        if (plan.size == 2 && plan[0] < 0f) return "Zu viele Seiten (${plan[1].toInt()}, höchstens 500): ein größeres Format oder „Eine Seite“ nehmen."
        if (plan.size < 5) return null
        val (pages, rows, cols) = Triple(plan[0].toInt(), plan[1].toInt(), plan[2].toInt())
        return when {
            pages == 1 -> "Ergibt eine Seite" + (if (one) " (${Formats.mmText(plan[3], plan[4])})" else "") + "."
            cols <= 1 -> "Ergibt $pages Seiten untereinander."
            else -> "Ergibt $pages Seiten: $rows Reihen, bis zu $cols nebeneinander (Seitenblätter)."
        }
    }

    /** The spacing a paper gets, as for new pages. */
    fun spacing(bg: FfiBackground) = when (bg) { FfiBackground.GRID -> 17f; FfiBackground.DOTS -> 20f; else -> 22f }
}

/**
 * The dialog: several pages in a grid (format, upright or landscape) or one page as large as
 * the content, the paper, what it makes. [plan] asks the core (in the background) what a
 * choice makes; [onConvert] gets the page size (width 0: one page), paper and spacing.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun BoardPagesDialog(plan: (w: Float, h: Float, done: (List<Float>) -> Unit) -> Unit, onDismiss: () -> Unit, onConvert: (w: Float, h: Float, bg: FfiBackground, spacing: Float) -> Unit) {
    var one by remember { mutableStateOf(false) }
    var format by remember { mutableStateOf("a4") }
    var landscape by remember { mutableStateOf(false) }
    var paper by remember { mutableStateOf(FfiBackground.DOTS) }
    var grid by remember { mutableStateOf<List<Float>?>(null) }
    var single by remember { mutableStateOf<List<Float>?>(null) }
    val (w, h) = BoardPages.size(format, landscape)
    androidx.compose.runtime.LaunchedEffect(w, h) { plan(w, h) { grid = it } }
    androidx.compose.runtime.LaunchedEffect(Unit) { plan(0f, 0f) { single = it } }
    val fits = single?.let { it.size >= 5 } == true
    androidx.compose.ui.window.Dialog(onDismissRequest = onDismiss) {
        N0teType {
            Column(Modifier.widthIn(max = 560.dp).fillMaxWidth().panel().padding(24.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                Heading("Board in Seiten umwandeln", 22.sp)
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    @Composable fun Way(on: Boolean, title: String, sub: String, modifier: Modifier, click: () -> Unit) {
                        Column(modifier.option(on).clickable(onClick = click).padding(horizontal = 14.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                            Text(title, color = Ui.Chalk, fontSize = 15.sp, fontFamily = Voice.titleFont, fontWeight = FontWeight.Medium)
                            Text(sub, color = Ui.Muted, fontSize = 12.sp, lineHeight = 15.sp)
                        }
                    }
                    Way(!one, "Mehrere Seiten", "Im Raster: Reihen werden Seiten, Spalten Seitenblätter", Modifier.weight(1f)) { one = false }
                    Way(one, "Eine Seite", when {
                        single == null -> "…"
                        fits -> "${Formats.mmText(single!![3], single!![4])}, so groß wie der Inhalt"
                        else -> "Zu groß für eine Seite (über 5 m)"
                    }, Modifier.weight(1f)) { if (fits) one = true }
                }
                if (!one) {
                    Caption("Format")
                    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        BoardPages.FORMATS.forEach { id ->
                            val name = Formats.all.firstOrNull { it.id == id }?.name ?: id
                            SmallChoice(name, format == id, keepCase = true) { format = id }
                        }
                        Spacer(Modifier.width(10.dp))
                        SmallChoice("Hoch", !landscape) { landscape = false }
                        SmallChoice("Quer", landscape) { landscape = true }
                    }
                }
                Caption("Papier")
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    listOf(FfiBackground.BLANK to "Leer", FfiBackground.LINES to "Linien", FfiBackground.GRID to "Kästchen", FfiBackground.DOTS to "Punkte").forEach { (b, label) ->
                        Choice(label, paper == b) { paper = b }
                    }
                }
                val current = if (one) single else grid
                Text(current?.let { BoardPages.describe(it, one) } ?: if (current == null) "…" else "Das Board ist leer.", color = Ui.Chalk, fontSize = 14.sp)
                Text("Alles kommt ganz auf die Seite, auf der seine Mitte liegt. Das Board verschwindet; Rückgängig holt es zurück.", color = Ui.Muted, fontSize = 12.sp, lineHeight = 16.sp)
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                    Btn("Abbrechen", BtnKind.QUIET) { onDismiss() }
                    Spacer(Modifier.width(8.dp))
                    Btn("Umwandeln", BtnKind.PRIMARY, enabled = current?.let { it.size >= 5 && it[0] > 0f } == true) {
                        if (one) onConvert(0f, 0f, paper, BoardPages.spacing(paper)) else onConvert(w, h, paper, BoardPages.spacing(paper))
                    }
                }
            }
        }
    }
}
