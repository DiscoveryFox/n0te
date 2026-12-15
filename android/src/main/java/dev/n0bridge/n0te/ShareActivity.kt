package dev.n0bridge.n0te

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.draw.clip
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * "Wohin?" as a dialog over whatever was on screen: "Teilen → n0te" (pictures, a PDF from any
 * app), "Öffnen mit → n0te" (a PDF in Files, a download, a mail) and the library's "Importieren"
 * of a PDF. A PDF becomes a new notebook — its title from the file name, in a folder (the one
 * open in the library last is preselected; a new subfolder is made right here) — or goes into a
 * notebook picked from the covers (with a search). Pictures go into a notebook. What goes into a
 * notebook is placed where it was last open.
 */
class ShareActivity : ComponentActivity() {
    companion object {
        /** The folder to preselect (the library passes the one it shows). */
        const val EXTRA_FOLDER = "folder"
    }

    private class Nb(val id: String, val title: String, val folder: String, val modified: Long, val cover: String, val tags: List<String>)

    private var notebooks by mutableStateOf<List<Nb>?>(null)
    /** Folders made in the library that hold nothing yet (kept in the settings). */
    private val extraFolders: List<String> by lazy { Settings.str("lib_folders", "").split('\u001f').filter { it.isNotEmpty() } }

    // What the dialog says: a new notebook (PDF) or into one; title, folder, a folder being named, the search, the notebook picked.
    private var asNew by mutableStateOf(true)
    private var title by mutableStateOf("")
    private var folder by mutableStateOf("")
    private var newFolder by mutableStateOf<String?>(null)
    /** The search over the folders. */
    private var folderQuery by mutableStateOf("")
    /** Appending a PDF: where its pages go ("" where the notebook was open last, "start", "end", "after:<node>") and the notebook's pages. */
    private var place by mutableStateOf("")
    private var placePages by mutableStateOf<List<PdfPlaces.PageRef>>(emptyList())
    private var query by mutableStateOf("")
    private var picked by mutableStateOf<String?>(null)

    private fun shared(): ArrayList<Uri> {
        val out = ArrayList<Uri>()
        @Suppress("DEPRECATION")
        when (intent?.action) {
            Intent.ACTION_SEND -> (intent.getParcelableExtra<Uri>(Intent.EXTRA_STREAM))?.let { out += it }
            Intent.ACTION_SEND_MULTIPLE -> intent.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM)?.let { out += it }
            Intent.ACTION_VIEW -> intent.data?.let { out += it }
        }
        if (out.isEmpty()) intent?.clipData?.let { c -> for (i in 0 until c.itemCount) c.getItemAt(i).uri?.let { out += it } }
        return out
    }

    /** The file's name as the other app shows it ("Skript.pdf"), else the last part of its path if that is a file name. */
    private fun displayName(uri: Uri): String? =
        runCatching {
            contentResolver.query(uri, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c -> if (c.moveToFirst()) c.getString(0) else null }
        }.getOrNull()?.takeIf { it.isNotBlank() } ?: uri.lastPathSegment?.substringAfterLast('/')?.takeIf { '.' in it }

    /** One PDF (opened with n0te, or shared alone): it can also become a notebook of its own. */
    private val pdf: Uri? by lazy {
        shared().singleOrNull()?.takeIf { uri ->
            val type = intent?.type ?: runCatching { contentResolver.getType(uri) }.getOrNull()
            type == "application/pdf" || displayName(uri)?.endsWith(".pdf", ignoreCase = true) == true
        }
    }

    /** The new notebook's name: the file's, without ".pdf" ("_" as spaces, like the laptop). */
    private val pdfTitle: String by lazy { ShareRules.titleOf(pdf?.let { displayName(it) }) }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // A dialog over what was on screen: the window stays see-through, the scrim is drawn here.
        window.decorView.setBackgroundColor(android.graphics.Color.TRANSPARENT)
        androidx.core.view.WindowCompat.setDecorFitsSystemWindows(window, false)
        if (shared().isEmpty()) { finish(); return }
        title = pdfTitle
        asNew = pdf != null
        folder = ShareRules.preselected(intent?.getStringExtra(EXTRA_FOLDER), Settings.str("lib_last_folder", ""))
        N0te.background({
            N0te.library.notebookIds().mapNotNull { id ->
                runCatching { N0te.library.loadNotebook(id) }.getOrNull()?.use { Nb(id, it.title(), it.folder(), java.io.File(N0te.root, "notebooks/$id").lastModified(), it.cover(), it.tags()) }
            }.sortedByDescending { it.modified }
        }) { r ->
            notebooks = r.getOrDefault(emptyList())
            if (picked == null) picked = notebooks?.firstOrNull()?.id
        }
        setContent { Screen() }
    }

    private var busy by mutableStateOf(false)

    /**
     * Reads the shared items here (this window holds the permission to read them), stores
     * pictures as n0te images and PDFs in the cache, then opens the notebook with what to place:
     * "img|blob|w|h" or "pdf|path|place" (place: where its pages go, "" where it was open last).
     */
    private fun into(id: String) {
        if (busy) return
        busy = true
        val uris = shared()
        val at = place
        N0te.background({
            uris.mapNotNull { uri ->
                val type = contentResolver.getType(uri) ?: ""
                contentResolver.openInputStream(uri)?.buffered()?.use { input ->
                    input.mark(8)
                    val head = ByteArray(4).also { input.read(it) }
                    input.reset()
                    if (type == "application/pdf" || String(head, Charsets.ISO_8859_1) == "%PDF") {
                        // Straight into the file: a big PDF isn't held in memory on the way.
                        val f = java.io.File(cacheDir, "shared-${System.nanoTime()}.pdf")
                        f.outputStream().use { input.copyTo(it) }
                        "pdf|${f.path}|$at"
                    } else Images.prepare(input.readBytes())?.let { (jpeg, w, h) -> "img|${N0te.library.putBlob(jpeg)}|$w|$h" }
                }
            }
        }) { r ->
            busy = false
            r.onSuccess { items ->
                if (items.isEmpty()) { android.widget.Toast.makeText(this, "Nichts Einfügbares dabei", android.widget.Toast.LENGTH_LONG).show(); return@onSuccess }
                startActivity(Intent(this, NotebookActivity::class.java).putExtra(NotebookActivity.EXTRA_ID, id).putStringArrayListExtra(NotebookActivity.EXTRA_SHARE, ArrayList(items)))
                finish()
            }.onFailure { android.widget.Toast.makeText(this, "Teilen fehlgeschlagen: ${it.message}", android.widget.Toast.LENGTH_LONG).show() }
        }
    }

    /** The PDF as a new notebook titled as typed, in [folder] (one page per PDF page), then opened. */
    private fun asNotebook(uri: Uri, name: String, folder: String) {
        if (busy) return
        val svc = N0te.pdf ?: return android.widget.Toast.makeText(this, "PDF-Unterstützung nicht geladen", android.widget.Toast.LENGTH_LONG).show()
        busy = true
        N0te.background({
            // Read here: the permission to read it belongs to this window.
            val bytes = contentResolver.openInputStream(uri)?.use { it.readBytes() } ?: error("nicht lesbar")
            if (bytes.size < 5 || String(bytes, 0, 5, Charsets.ISO_8859_1) != "%PDF-") error("keine PDF-Datei")
            val nb = N0te.library.createNotebook(name)
            // A PDF pdfium can't read leaves no empty notebook behind.
            runCatching {
                if (folder.isNotEmpty()) nb.setFolder(folder)
                nb.importPdf(svc, bytes, null, 0u, Settings.pdfChapterDepth)
            }.onFailure { runCatching { N0te.library.trashNotebook(nb.id()) }; throw it }
            nb.save()
            nb.id()
        }) { r ->
            busy = false
            r.onSuccess { id ->
                Settings.set("lib_opened", LibraryOrg.openedNow(Settings.str("lib_opened", ""), id, System.currentTimeMillis()))
                startActivity(Intent(this, NotebookActivity::class.java).putExtra(NotebookActivity.EXTRA_ID, id))
                finish()
            }.onFailure { android.widget.Toast.makeText(this, "PDF öffnen fehlgeschlagen: ${it.message}", android.widget.Toast.LENGTH_LONG).show() }
        }
    }

    /** The typed subfolder made inside the folder chosen (kept like the library's new folders until a notebook goes in). */
    private fun makeFolder() {
        val path = ShareRules.joined(folder, newFolder ?: return) ?: return
        val kept = Settings.str("lib_folders", "").split('\u001f').filter { it.isNotEmpty() }
        if (path !in kept) Settings.set("lib_folders", (kept + path).joinToString("\u001f"))
        folder = path
        newFolder = null
    }

    private fun go() {
        val p = pdf
        if (p != null && asNew) asNotebook(p, title.trim().ifEmpty { pdfTitle }, folder)
        else picked?.let { into(it) }
    }

    @Composable
    private fun Screen() = N0teType {
        val n = shared().size
        val pdf = pdf
        BoxWithConstraints(
            Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.55f)).pointerInput(Unit) { detectTapGestures { if (!busy) finish() } }.systemBarsPadding().imePadding(),
            contentAlignment = Alignment.Center,
        ) {
            Column(
                Modifier.padding(20.dp).widthIn(max = 720.dp).fillMaxWidth().heightIn(max = maxHeight - 40.dp).panel()
                    // Taps on the card stay on it.
                    .pointerInput(Unit) { detectTapGestures { } }.padding(24.dp),
                verticalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                Heading(
                    when {
                        pdf != null -> "Wohin mit „${ShareRules.short(pdfTitle, 40)}“?"
                        n == 1 -> "In welches Notizbuch?"
                        else -> "$n Dateien: in welches Notizbuch?"
                    },
                    24.sp,
                )
                Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                    if (pdf != null) {
                        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                            Way(asNew, "Neues Notizbuch", "Eine Seite pro PDF-Seite", Modifier.weight(1f)) { asNew = true }
                            Way(!asNew, "An Notizbuch anhängen", "Am Anfang, nach einer Seite, am Ende oder wo es zuletzt offen war", Modifier.weight(1f)) { asNew = false }
                        }
                    }
                    if (pdf != null && asNew) NewNotebook() else Notebooks()
                }
                if (busy) Text("Wird übernommen …", color = Ui.Red, fontSize = 14.sp)
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Spacer(Modifier.weight(1f))
                    Btn("Abbrechen", BtnKind.QUIET) { finish() }
                    Spacer(Modifier.width(8.dp))
                    val ready = !busy && (if (pdf != null && asNew) true else notebooks?.any { it.id == picked } == true)
                    Btn(if (pdf != null && asNew) "Anlegen" else if (pdf != null) "Anhängen" else "Einfügen", BtnKind.PRIMARY, enabled = ready) { if (ready) go() }
                }
            }
        }
    }

    /** One of the two ways, as a tile (the chosen one carries the accent). */
    @Composable
    private fun Way(on: Boolean, title: String, sub: String, modifier: Modifier, click: () -> Unit) {
        Column(modifier.option(on).clickable(onClick = click).padding(horizontal = 14.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(title, color = Ui.Chalk, fontSize = 15.sp, fontFamily = Voice.titleFont, fontWeight = FontWeight.Medium)
            Text(sub, color = Ui.Muted, fontSize = 12.sp, lineHeight = 15.sp)
        }
    }

    /**
     * Title and folder of the new notebook: the folders in a list — a search, "Ohne Ordner", the
     * ones used lately, all of them as a tree (a strip of tiles was lost with many folders) — and
     * a subfolder named right here.
     */
    @Composable
    private fun NewNotebook() {
        Field(title, "Titel", label = "Titel") { title = it }
        val folders = LibraryOrg.allFolders(notebooks.orEmpty().map { it.folder }, extraFolders + listOfNotNull(folder.ifEmpty { null }))
        Row(verticalAlignment = Alignment.CenterVertically) {
            Caption("Ordner", Modifier.weight(1f))
            Text(if (folder.isEmpty()) "Ohne Ordner" else folder.replace("/", " › "), color = Ui.Muted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Field(folderQuery, "Ordner suchen") { folderQuery = it }
        // Used lately: the one chosen, then the folders of the notebooks changed last (the list is newest first).
        val choices = androidx.compose.runtime.remember(folders, folder, folderQuery, notebooks) {
            uniffi.n0te_ffi.folderChoices(folders, listOf(folder) + notebooks.orEmpty().map { it.folder }, folderQuery, 4u)
        }
        val searching = folderQuery.isNotBlank()
        val pick = { f: String -> folder = f; newFolder = null; folderQuery = "" }
        Column(Modifier.heightIn(max = 260.dp).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(1.dp)) {
            if (!searching) FolderLine(Glyph.PAGE, "Ohne Ordner", "", 0, folder.isEmpty()) { pick("") }
            if (choices.recent.isNotEmpty()) {
                Caption("Zuletzt verwendet", Modifier.padding(start = 10.dp, top = 8.dp, bottom = 2.dp))
                choices.recent.forEach { c -> FolderLine(Glyph.FOLDER, c.name, c.within, 0, folder == c.path) { pick(c.path) } }
            }
            if (choices.all.isNotEmpty()) {
                if (choices.recent.isNotEmpty() || !searching) Caption(if (searching) "Weitere" else "Alle Ordner", Modifier.padding(start = 10.dp, top = 8.dp, bottom = 2.dp))
                // The tree: indented; a hit of the search: with its path.
                choices.all.forEach { c -> FolderLine(Glyph.FOLDER, c.name, if (searching) c.within else "", if (searching) 0 else c.depth.toInt(), folder == c.path) { pick(c.path) } }
            }
            if (searching && choices.recent.isEmpty() && choices.all.isEmpty()) Text("Kein Ordner gefunden.", color = Ui.Muted, fontSize = 13.sp, modifier = Modifier.padding(10.dp))
        }
        FolderLine(Glyph.PLUS, if (folder.isEmpty()) "Neuer Ordner" else "Neuer Unterordner", "", 0, newFolder != null) { newFolder = if (newFolder == null) "" else null }
        newFolder?.let { typed ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                Field(typed, if (folder.isEmpty()) "Name des Ordners" else "Neuer Ordner in „${LibraryOrg.name(folder)}“", modifier = Modifier.weight(1f)) { newFolder = it }
                Spacer(Modifier.width(8.dp))
                Btn("Anlegen", BtnKind.SECONDARY, enabled = ShareRules.joined(folder, typed) != null) { makeFolder() }
            }
        }
    }

    /** A folder in the list: indented by [depth], [within] its path (search hits, recent ones); the chosen one ticked. */
    @Composable
    private fun FolderLine(g: Glyph, name: String, within: String, depth: Int, on: Boolean, click: () -> Unit) {
        Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).background(if (on) Ui.Elevated else Color.Transparent).clickable(onClick = click)
            .padding(start = (10 + depth * 18).dp, end = 10.dp, top = 8.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            GlyphIcon(g, if (on) Ui.Red else Ui.Muted, 18.dp)
            Text(name, color = Ui.Chalk, fontSize = 14.sp, fontWeight = if (on) FontWeight.Bold else FontWeight.Normal, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = 10.dp).weight(1f, fill = false))
            if (within.isNotEmpty()) Text(within, color = Ui.Muted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = 10.dp).weight(1f, fill = false))
            Spacer(Modifier.weight(0.01f))
            if (on) GlyphIcon(Glyph.CHECK, Ui.Red, 16.dp)
        }
    }

    /** The notebooks to put it into: a search, then covers with title and folder (newest first). */
    @Composable
    private fun Notebooks() {
        val list = notebooks
        Field(query, "Notizbuch suchen") { query = it }
        when {
            list == null -> Text("Lade …", color = Ui.Muted)
            list.isEmpty() -> Text(
                if (pdf != null) "Noch keine Notizbücher: „Neues Notizbuch“ macht aus der PDF eins." else "Noch keine Notizbücher. Leg in n0te eins an und teile dann nochmal.",
                color = Ui.Muted, fontSize = 14.sp,
            )
            else -> {
                val shown = list.filter { LibraryOrg.matches(it.title, it.folder, it.tags, query) }
                if (shown.isEmpty()) Text("Kein Notizbuch gefunden.", color = Ui.Muted, fontSize = 14.sp)
                // A PDF into a notebook: where its pages go (the picked notebook's pages in a strip).
                val target = picked
                if (pdf != null && target != null) {
                    androidx.compose.runtime.LaunchedEffect(target) {
                        place = ""
                        placePages = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
                            runCatching { N0te.library.loadNotebook(target).use { PdfPlaces.pages(it.outline(true)) } }.getOrDefault(emptyList())
                        }
                    }
                    PdfPlaceChooser(place, placePages, last = true) { place = it }
                }
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    shown.take(30).forEach { nb ->
                        val on = nb.id == picked
                        Row(Modifier.fillMaxWidth().option(on).clickable { picked = nb.id }.padding(horizontal = 12.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                            CoverArt(nb.cover, nb.title, nb.id, Modifier.size(width = 34.dp, height = 46.dp))
                            Column(Modifier.weight(1f).padding(start = 14.dp)) {
                                Text(nb.title, color = Ui.Chalk, fontSize = 15.sp, fontFamily = Voice.titleFont, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                                if (nb.folder.isNotBlank()) Text(nb.folder.replace("/", " › "), color = Ui.Muted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            }
                            if (on) GlyphIcon(Glyph.CHECK, Ui.Red, 18.dp)
                        }
                    }
                }
            }
        }
    }
}

/** The dialog's rules, without any screen (JVM tests). */
object ShareRules {
    /** A notebook's title from a file name: without ".pdf", "_" as spaces; "PDF" when nothing is left. */
    fun titleOf(name: String?): String {
        val n = name?.trim().orEmpty()
        val stem = if (n.endsWith(".pdf", ignoreCase = true)) n.dropLast(4) else n
        return stem.replace('_', ' ').trim().ifEmpty { "PDF" }
    }

    /** The folder to preselect: what the caller passed, else the one open in the library last, else none. */
    fun preselected(passed: String?, last: String): String = LibraryOrg.clean(passed ?: last)

    /** Subfolder [typed] inside [parent] (a "/" in the name would nest: it becomes a space); null for an empty name. */
    fun joined(parent: String, typed: String): String? {
        val name = typed.replace('/', ' ').trim()
        if (name.isEmpty()) return null
        return LibraryOrg.clean(if (parent.isEmpty()) name else "$parent/$name")
    }

    /** At most [max] characters, "…" at the end when cut. */
    fun short(s: String, max: Int) = if (s.length <= max) s else s.take(max - 1).trimEnd() + "…"
}
