package dev.n0bridge.n0te

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.n0te_ffi.FfiHitKind
import uniffi.n0te_ffi.FfiNotebookFound
import uniffi.n0te_ffi.FfiPageFound

/**
 * The library's search in the content (the laptop's libsearch.rs): every notebook's handwriting,
 * typed text, headings, graphs and PDF text (also what OCR read on scanned pages), the notebook
 * changed last first, one notebook at a time on a thread of its own so results show as they come
 * and a newer query stops an older search. The core keeps what each page says.
 */
class ContentSearch {
    private val search by lazy { uniffi.n0te_ffi.LibrarySearch(N0te.library) }
    @Volatile private var generation = 0

    /** Searches for [query]: [found] gets the list so far (on the main thread) after each notebook with hits, [busy] whether it still runs. */
    fun run(query: String, found: (List<FfiNotebookFound>) -> Unit, busy: (Boolean) -> Unit) {
        val gen = ++generation
        if (query.isBlank()) { found(emptyList()); busy(false); return }
        busy(true)
        found(emptyList())
        Thread {
            val out = ArrayList<FfiNotebookFound>()
            runCatching {
                for (id in search.notebooks()) {
                    if (generation != gen) return@Thread
                    val f = search.searchNotebook(id, query, N0te.pdf) ?: continue
                    out += f
                    val now = out.toList()
                    N0te.main.post { if (generation == gen) found(now) }
                }
            }
            N0te.main.post { if (generation == gen) busy(false) }
        }.apply { isDaemon = true; name = "n0te-content-search" }.start()
    }

    /** No search any more (the query emptied, the screen left). */
    fun stop() { generation++ }

    companion object {
        /** How many pages of one notebook show (the rest are counted). */
        const val PAGES_SHOWN = 4

        /** A page's name in the results: "Seite 3 · Titel", "Seite 3 · links". */
        fun label(p: FfiPageFound): String {
            val base = "Seite ${p.number}" + when { p.side < 0 -> " · links"; p.side > 0 -> " · rechts"; else -> "" }
            val own = p.title.trim().ifEmpty { p.heading.trim() }
            return if (own.isEmpty() || p.side != 0) base else "$base · " + if (own.length > 30) own.take(29) + "…" else own
        }

        /** The heading above the results. */
        fun heading(found: List<FfiNotebookFound>, busy: Boolean): String {
            val pages = found.sumOf { it.pages.size }
            return when {
                busy && pages == 0 -> "Suche im Inhalt …"
                busy -> "Im Inhalt · sucht weiter …"
                pages == 1 -> "Im Inhalt · 1 Seite"
                else -> "Im Inhalt · $pages Seiten"
            }
        }

        fun glyph(k: FfiHitKind) = when (k) {
            FfiHitKind.INK -> Glyph.PEN
            FfiHitKind.TEXT -> Glyph.TEXT
            FfiHitKind.HEADING -> Glyph.HEADING
            FfiHitKind.PDF -> Glyph.PDF
            FfiHitKind.PLOT -> Glyph.PLOT
            FfiHitKind.WEB -> Glyph.GLOBE
        }
    }
}

/** The results below the titles: a heading, then each notebook with its pages; a tap opens it there. */
@Composable
fun ContentResults(found: List<FfiNotebookFound>, busy: Boolean, open: (notebook: String, sheet: String) -> Unit) {
    if (found.isEmpty() && !busy) return
    Column(Modifier.fillMaxWidth().padding(top = 6.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Caption(ContentSearch.heading(found, busy))
        for (f in found) {
            Column(Modifier.widthIn(max = 980.dp).fillMaxWidth().group().padding(horizontal = 14.dp, vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    GlyphIcon(Glyph.PAGE, Ui.Muted, 16.dp)
                    Text(f.title, color = Ui.Chalk, fontSize = 15.sp, fontFamily = Voice.titleFont, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.padding(start = 10.dp).weight(1f, fill = false))
                    if (f.folder.isNotBlank()) Text(f.folder.replace("/", " › "), color = Ui.Muted, fontSize = 12.sp, maxLines = 1, modifier = Modifier.padding(start = 10.dp))
                }
                for (p in f.pages.take(ContentSearch.PAGES_SHOWN)) {
                    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).clickable { open(f.notebook, p.sheetId) }.padding(horizontal = 6.dp, vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically) {
                        GlyphIcon(ContentSearch.glyph(p.kind), Ui.Muted, 15.dp)
                        Text(ContentSearch.label(p), color = Ui.Chalk, fontSize = 13.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.padding(start = 10.dp).width(180.dp))
                        Text(p.snippet, color = Ui.Muted, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = 10.dp).weight(1f))
                    }
                }
                if (f.pages.size > ContentSearch.PAGES_SHOWN) Text("und ${f.pages.size - ContentSearch.PAGES_SHOWN} weitere Seiten", color = Ui.Muted, fontSize = 12.sp, modifier = Modifier.padding(start = 31.dp, top = 2.dp))
            }
        }
    }
}
