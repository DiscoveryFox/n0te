package dev.n0bridge.n0te

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitLongPressOrCancellation
import androidx.compose.foundation.gestures.drag
import androidx.compose.foundation.layout.offset
import androidx.compose.ui.input.pointer.changedToUp
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.ui.graphics.asImageBitmap
import uniffi.n0te_ffi.FfiBackground
import uniffi.n0te_ffi.FfiSheetSpec

/** How tall a folder tile and "Neuer Ordner" are (dp; the same: one clean row of them). */
private const val FOLDER_TILE_H = 74

/** Below this width (dp) the page's margins are a phone's. */
private const val SLIM_DP = 480

/** How wide the sidebar is (dp). */
private const val SIDE_W = 240

/** The library: notebooks grouped by folder. Opens a notebook, creates one. */
class LibraryActivity : ComponentActivity() {

    data class Entry(val id: String, val title: String, val folder: String, val sheets: Int, val cover: String, val modified: Long = 0L,
                     val tags: List<String> = emptyList(), val pinned: Boolean = false)

    private var entries by mutableStateOf<List<Entry>?>(null)

    /** A page changed lately (here or on another device): where, what it is called, its picture. */
    data class RecentPage(val notebook: String, val sheet: String, val changed: Long, val notebookTitle: String, val label: String, val aspect: Float, val picture: String)
    private var recentPages by mutableStateOf<List<RecentPage>>(emptyList())
    // --- organising: where the library looks, search, order, picking several, the dialogs ---
    private val placeState = mutableStateOf<LibraryOrg.Place>(LibraryOrg.Place.Home)
    /** Where the library looks; the folder is remembered for "Wohin?" (ShareActivity preselects it). */
    private var place: LibraryOrg.Place
        get() = placeState.value
        set(v) { placeState.value = v; sideOpen = false; Settings.set("lib_last_folder", (v as? LibraryOrg.Place.Folder)?.path ?: "") }
    /** Notebooks as tiles with their cover, or as a compact list. */
    private var asList by mutableStateOf(Settings.str("lib_view", "grid") == "list")
    /** Notebooks being dragged (onto a folder, a tag, "pinned"), where the finger is, what lies under it. */
    private var dragging by mutableStateOf<List<Entry>?>(null)
    private var dragAt by mutableStateOf(androidx.compose.ui.geometry.Offset.Zero)
    private var dropOn by mutableStateOf<String?>(null)
    private val targets = HashMap<String, androidx.compose.ui.geometry.Rect>()
    /** A narrow window: the sidebar is folded away, ☰ brings it out over the notebooks (as on the laptop); a choice, a tap beside or "back" puts it away. */
    private var sideOpen by mutableStateOf(false)
    /** ☰ (a notebook dragged onto it brings the sidebar out too). */
    private var sideButton = androidx.compose.ui.geometry.Rect.Zero
    /** The finger (or pen, mouse) that drags: once a drag starts the whole screen follows it (1.0), so it goes on when its card is gone (a folder opened under it). */
    private var dragPointer: androidx.compose.ui.input.pointer.PointerId? = null
    /** What was just done, with "Rückgängig" when it can be taken back (a move, a drop). */
    private var toast by mutableStateOf<LibraryOrg.Toast?>(null)
    /** The "Auswählen" bar's Verschieben or Tags menu ("move", "tags") and the button it opened above. */
    private var barMenu by mutableStateOf<Pair<String, androidx.compose.ui.geometry.Rect>?>(null)
    private var query by mutableStateOf("")
    /** The search in the content (ContentSearch.kt): what it found so far, whether it still runs. */
    private val contentSearch = ContentSearch()
    private var content by mutableStateOf<List<uniffi.n0te_ffi.FfiNotebookFound>>(emptyList())
    private var contentBusy by mutableStateOf(false)
    private var byName by mutableStateOf(Settings.str("lib_sort", "modified") == "name")
    /** Several notebooks picked at once (null: not picking). */
    private var picked by mutableStateOf<Set<String>?>(null)
    /** The notebook whose menu is open. */
    private var menuFor by mutableStateOf<String?>(null)
    private var sureTrash by mutableStateOf(false)
    private var renaming by mutableStateOf<Entry?>(null)
    /** The folder (path) or tag whose menu is open in the sidebar; where a new folder goes ("" = top). */
    private var folderFor by mutableStateOf<String?>(null)
    private var tagFor by mutableStateOf<String?>(null)
    /** Where the folder's or tag's menu hangs: the row or tile held (in the window). */
    private var menuAt by mutableStateOf<androidx.compose.ui.geometry.Rect?>(null)
    /** The folder or tag whose small rename dialog is open (from its menu). */
    private var folderRenaming by mutableStateOf<String?>(null)
    private var tagRenaming by mutableStateOf<String?>(null)
    /** "Neues Notizbuch hier" from a folder's menu: the dialog for a new notebook in it. */
    private var createIn by mutableStateOf<String?>(null)
    /** A folder just made ("Neuer Ordner"): its heading is a name field until it is named (or left as it is). */
    private var folderNaming by mutableStateOf<String?>(null)
    /** Folders made but still empty (kept on this tablet until a notebook goes in). */
    private val extraFolders = androidx.compose.runtime.mutableStateListOf<String>().apply { addAll(Settings.str("lib_folders", "").split('\u001f').filter { it.isNotEmpty() }) }

    private fun keepFolders() = Settings.set("lib_folders", extraFolders.joinToString("\u001f"))
    private var collapsed by mutableStateOf(Settings.str("lib_collapsed", "").split('\u001f').filter { it.isNotEmpty() }.toSet())
    private var joining by mutableStateOf<String?>(null)
    /** What's new in this version: shown once after an install or update. */
    private var news by mutableStateOf<Changelog.Entry?>(null)
    /** The report of a crash since the last start (CrashLog), shown once. */
    private var crash by mutableStateOf<String?>(null)
    /** The first start of a fresh n0te: load from the cloud, or start anew (Welcome.kt). */
    private var welcome by mutableStateOf(false)
    /** "Wie heißt du?" once, while no name is set (PersonName). */
    private var askName by mutableStateOf(false)
    private val syncListener: (uniffi.n0te_ffi.FfiSyncEvent) -> Unit = { e ->
        if (e is uniffi.n0te_ffi.FfiSyncEvent.RemoteChanged || e is uniffi.n0te_ffi.FfiSyncEvent.Paired) reloadSoon()
        // Something came or a device came and went: the sync marks may have moved on.
        if (e is uniffi.n0te_ffi.FfiSyncEvent.RemoteChanged || e is uniffi.n0te_ffi.FfiSyncEvent.Paired || e is uniffi.n0te_ffi.FfiSyncEvent.DeviceOnline ||
            e is uniffi.n0te_ffi.FfiSyncEvent.DeviceOffline || e is uniffi.n0te_ffi.FfiSyncEvent.CloudChanged) refreshSync()
        // Joining an invite with approval: the owner lets us in by hand.
        if (e is uniffi.n0te_ffi.FfiSyncEvent.JoinWaiting) busy = "Warte, bis ${e.owner} dich hereinlässt …"
        // Joined a moment ago and it hadn't arrived: here now, it opens (as joining would have).
        if (e is uniffi.n0te_ffi.FfiSyncEvent.RemoteChanged && e.notebook == joinOpen) {
            val id = e.notebook
            N0te.background({ N0te.library.loadNotebook(id).use { it.sheetCount() > 0u } }) { r -> if (r.getOrNull() == true && joinOpen == id) { joinOpen = null; open(id) } }
        }
    }
    /** Joined, but the notebook hadn't arrived: opened once it does. */
    private var joinOpen: String? = null
    /** How far each notebook got to the other own devices and the cloud (by id; empty while the sync engine isn't running). */
    private var syncStates by mutableStateOf<Map<String, uniffi.n0te_ffi.FfiNbSync>>(emptyMap())
    private var syncAsking = false
    /** Asks the engine again every 3 s while the library is in front (and on sync events, see [syncListener]). */
    override fun onUserInteraction() { super.onUserInteraction(); Together.touched() }

    private val pollSync = object : Runnable {
        override fun run() { refreshSync(); N0te.main.postDelayed(this, 3_000) }
    }

    /** The sync marks anew (on the slow thread: the engine looks at every notebook). */
    private fun refreshSync() {
        val e = SyncHub.engine ?: run { syncStates = emptyMap(); return }
        if (syncAsking) return
        syncAsking = true
        N0te.slowly({ e.syncStates() }) { r ->
            syncAsking = false
            syncStates = r.getOrNull()?.associateBy { it.notebook } ?: emptyMap()
        }
    }

    /** An invite that asks for a PIN (the link; the dialog asks for the PIN, then joins). */
    private var pinFor by mutableStateOf<String?>(null)
    private var pinWrong by mutableStateOf(false)
    private var themeId = Ui.theme.id
    private var busy by mutableStateOf<String?>(null)
    private val version: String by lazy { runCatching { packageManager.getPackageInfo(packageName, 0).versionName }.getOrNull() ?: "?" }

    private val pickFile = registerForActivityResult(androidx.activity.result.contract.ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) importFile(uri)
    }

    /** A picked file: a `.n0te` notebook (from the laptop) is merged in, a PDF becomes a notebook
     *  (with [pdfToo]; else anything but a `.n0te` file is refused). */
    private fun importFile(uri: android.net.Uri, pdfToo: Boolean = true) {
        // In the background: opening a file from a cloud provider can download it first.
        busy = "Öffne die Datei …"
        N0te.background({
            // All 8 bytes (one read may return fewer; readNBytes needs Android 13).
            contentResolver.openInputStream(uri)?.use { s ->
                val b = ByteArray(8); var n = 0
                while (n < b.size) { val k = s.read(b, n, b.size - n); if (k < 0) break; n += k }
                b.copyOf(n)
            } ?: ByteArray(0)
        }) { r ->
            busy = null
            when {
                String(r.getOrDefault(ByteArray(0)), Charsets.ISO_8859_1).startsWith("N0TEBNDL") -> importBundle(uri)
                pdfToo -> importPdf(uri)
                else -> android.widget.Toast.makeText(this, "Das ist keine n0te-Datei", android.widget.Toast.LENGTH_LONG).show()
            }
        }
    }

    /** Takes over a notebook sent as `.n0te`, merged with the copy here (nothing is lost). */
    private fun importBundle(uri: android.net.Uri) {
        busy = "Übernehme Notizbuch …"
        N0te.background({
            val f = java.io.File(cacheDir, "import.n0te")
            contentResolver.openInputStream(uri)?.use { input -> f.outputStream().use { input.copyTo(it) } } ?: error("nicht lesbar")
            N0te.library.importBundle(f.path).also { f.delete() }
        }) { r ->
            busy = null
            r.onSuccess { reload(); open(it) }
                .onFailure { android.widget.Toast.makeText(this, "Import fehlgeschlagen: ${it.message}", android.widget.Toast.LENGTH_LONG).show() }
        }
    }

    /** Sends the notebook as a `.n0te` file to the laptop (through n0bridge). */
    private fun sendToLaptop(e: Entry) {
        busy = "Packe „${e.title}“ …"
        N0te.background({ NotebookFile.pack(this, e.id, e.title) }) { r ->
            busy = null
            r.onSuccess { f -> shareToN0bridge(this, f, NotebookFile.MIME) }
                .onFailure { android.widget.Toast.makeText(this, "Export fehlgeschlagen: ${it.message}", android.widget.Toast.LENGTH_LONG).show() }
        }
    }

    /** The notebook (id, title) whose `.n0te` file the system's save dialog is open for (kept across a rebuild). */
    private var exportFor: Pair<String, String>? = null

    private val saveBundle = registerForActivityResult(androidx.activity.result.contract.ActivityResultContracts.CreateDocument(NotebookFile.MIME)) { uri ->
        val (id, title) = exportFor ?: return@registerForActivityResult
        exportFor = null
        if (uri == null) return@registerForActivityResult
        busy = "Speichere „$title“ …"
        NotebookFile.save(this, id, title, uri) { r ->
            busy = null
            android.widget.Toast.makeText(this, r.fold({ "„$title“ als .n0te gespeichert" }, { "Export fehlgeschlagen: ${it.message}" }), android.widget.Toast.LENGTH_LONG).show()
        }
    }

    /** "Als .n0te exportieren": the system's save dialog for the notebook's file (n0te's own format, imported again with "Importieren"). */
    private fun exportFile(e: Entry) {
        exportFor = e.id to e.title
        runCatching { saveBundle.launch(NotebookFile.suggestedName(e.title)) }
            .onFailure { exportFor = null; android.widget.Toast.makeText(this, "Kein Dateidialog verfügbar: ${it.message}", android.widget.Toast.LENGTH_LONG).show() }
    }

    /** "Als .n0te teilen": the file to any app (mail, a chat, a cloud drive). */
    private fun shareFile(e: Entry) {
        busy = "Packe „${e.title}“ …"
        NotebookFile.share(this, e.id, e.title) { r ->
            busy = null
            r.onFailure { android.widget.Toast.makeText(this, "Teilen fehlgeschlagen: ${it.message}", android.widget.Toast.LENGTH_LONG).show() }
        }
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        exportFor?.let { (id, title) -> outState.putStringArray("export_for", arrayOf(id, title)) }
    }

    /** A PDF (lecture slides): "Wohin?" asks where it goes (a new notebook in a folder, the one shown preselected, or into a notebook). */
    private fun importPdf(uri: android.net.Uri) {
        // Offered again in "PDF einfügen" (its read permission kept when the system allows).
        RecentPdfs.note(this, uri)
        val folder = (place as? LibraryOrg.Place.Folder)?.path ?: ""
        val ask = Intent(this, ShareActivity::class.java).setAction(Intent.ACTION_VIEW).setDataAndType(uri, "application/pdf")
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION).putExtra(ShareActivity.EXTRA_FOLDER, folder)
        if (runCatching { startActivity(ask) }.isSuccess) return
        importPdfHere(uri)
    }

    /** A PDF becomes a new notebook at the top level, one page per PDF page (when "Wohin?" can't open). */
    private fun importPdfHere(uri: android.net.Uri) {
        val svc = N0te.pdf ?: return android.widget.Toast.makeText(this, "PDF-Unterstützung nicht geladen", android.widget.Toast.LENGTH_LONG).show()
        // A provider that refuses the query (SecurityException) no longer ends the app.
        val name = runCatching {
            contentResolver.query(uri, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                if (c.moveToFirst()) c.getString(0) else null
            }
        }.getOrNull()?.removeSuffix(".pdf")?.removeSuffix(".PDF")?.ifBlank { null } ?: "PDF"
        busy = "Importiere $name …"
        N0te.background({
            val bytes = contentResolver.openInputStream(uri)?.use { it.readBytes() } ?: error("nicht lesbar")
            if (bytes.size < 5 || String(bytes, 0, 5, Charsets.ISO_8859_1) != "%PDF-") error("keine PDF-Datei und kein n0te-Notizbuch")
            val nb = N0te.library.createNotebook(name)
            // A PDF pdfium can't read leaves no empty notebook behind (as in ShareActivity).
            runCatching { nb.importPdf(svc, bytes, null, 0u, Settings.pdfChapterDepth) }.onFailure { runCatching { N0te.library.trashNotebook(nb.id()) }; throw it }
            nb.save()
            nb.id()
        }) { r ->
            busy = null
            r.onSuccess { open(it) }.onFailure { android.widget.Toast.makeText(this, "Import fehlgeschlagen: ${it.message}", android.widget.Toast.LENGTH_LONG).show() }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        Themes.applyWindow(this)
        welcome = Welcome.needed()
        news = if (welcome) null else Changelog.unseen(this)
        crash = CrashLog.unseen(CrashLog.dir(this))
        askName = PersonName.shouldAsk
        savedInstanceState?.getStringArray("export_for")?.takeIf { it.size == 2 }?.let { exportFor = it[0] to it[1] }
        // Only a fresh start: rebuilt (a new design, the system ended the app), the link was
        // dealt with already and the join dialog came back.
        if (savedInstanceState == null) { inviteFrom(intent); fileFrom(intent) }
        setContent { Screen() }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        inviteFrom(intent)
        fileFrom(intent)
    }

    /** "Öffnen mit → n0te" on a `.n0te` file: the notebook is taken over (merged) and opened. */
    private fun fileFrom(i: Intent?) {
        if (i?.action != Intent.ACTION_VIEW) return
        val uri = i.data ?: return
        if (uri.scheme == "content" || uri.scheme == "file") importFile(uri, pdfToo = false)
    }

    /** A tapped n0te://invite/… link: the join dialog with it filled in; n0te://friend/…: "Freund hinzufügen" with it read. */
    private fun inviteFrom(i: Intent?) {
        if (i?.action != Intent.ACTION_VIEW) return
        LibraryOrg.inviteIn(i.dataString)?.let { joining = it }
        FriendsLink.find(i.dataString)?.let {
            if (!Friends.shipped) return Friends.toast("Freunde sind in dieser Version noch nicht dabei")
            FriendsLink.given = it; startActivity(Intent(this, FriendsActivity::class.java).putExtra(FriendsActivity.EXTRA_PAGE, "add").addFlags(Intent.FLAG_ACTIVITY_REORDER_TO_FRONT))
        }
    }

    /** "Einladung": an invite link in the clipboard is filled in already. */
    private fun clipboardInvite(): String = runCatching {
        val cm = getSystemService(android.content.Context.CLIPBOARD_SERVICE) as android.content.ClipboardManager
        LibraryOrg.inviteIn(cm.primaryClip?.getItemAt(0)?.coerceToText(this)?.toString())
    }.getOrNull() ?: ""

    override fun onResume() {
        super.onResume()
        // Back from a notebook of another folder: the design of what shows here.
        Looks.follow((place as? LibraryOrg.Place.Folder)?.path, this)
        if (Ui.theme.id != themeId) { recreate(); return }
        SyncHub.listen(syncListener)
        SyncHub.refreshGuests()
        Together.inLibrary()
        reload()
        N0te.main.removeCallbacks(pollSync)
        N0te.main.post(pollSync)
        // A new version on GitHub? (Downloaded in the background, installed on a tap.)
        Updater.maybeCheck(this)
    }

    override fun onPause() {
        SyncHub.unlisten(syncListener)
        N0te.main.removeCallbacks(pollSync)
        super.onPause()
    }

    /** Joins a notebook someone shared (invite link): it is loaded straight from them. */
    private fun join(link: String, pin: String? = null) {
        val engine = SyncHub.engine ?: return android.widget.Toast.makeText(this, "Sync startet noch …", android.widget.Toast.LENGTH_SHORT).show()
        busy = "Verbinde mit dem Besitzer …"
        // On a thread of its own: the wait below takes up to 45 s, and on n0te-io every save and
        // the library list would wait behind it.
        N0te.aside("n0te-join", {
            val id = engine.joinWith(LibraryOrg.inviteIn(link) ?: link.trim(), pin)
            N0te.main.post { busy = "Lade das Notizbuch vom Besitzer …" }
            // It arrives in the background: wait until it is here (opening it right away was the
            // "error on first load"), at most 45 s.
            val until = System.currentTimeMillis() + 45_000
            var ready = false
            while (!ready && System.currentTimeMillis() < until) {
                ready = runCatching { N0te.library.loadNotebook(id).use { it.sheetCount() > 0u } }.getOrDefault(false)
                if (!ready) Thread.sleep(400)
            }
            id to ready
        }) { r ->
            busy = null
            SyncHub.refreshGuests()
            r.onSuccess { (id, ready) ->
                reload()
                if (ready) open(id) else {
                    joinOpen = id
                    android.widget.Toast.makeText(this, "Beigetreten — das Notizbuch kommt, sobald der Besitzer erreichbar ist, und öffnet sich dann.", android.widget.Toast.LENGTH_LONG).show()
                }
            }.onFailure {
                val msg = it.message.orEmpty()
                // The invite has a PIN: ask for it (again, if it was wrong).
                if (msg.contains("PIN")) { pinWrong = msg.contains("falsch"); pinFor = link }
                else android.widget.Toast.makeText(this, "Beitreten fehlgeschlagen: $msg", android.widget.Toast.LENGTH_LONG).show()
            }
        }
    }

    @Composable
    private fun PinDialog(link: String) {
        var pin by remember { mutableStateOf("") }
        Dialog(onDismissRequest = { pinFor = null }) {
            N0teType {
                Column(Modifier.width(420.dp).panel().padding(24.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                    Heading("PIN eingeben", 22.sp)
                    Text(if (pinWrong) "Die PIN stimmt nicht. Frag nochmal nach." else "Diese Einladung braucht eine PIN. Wer dich eingeladen hat, sagt sie dir.",
                        color = if (pinWrong) Ui.Red else Ui.Muted, fontSize = 13.sp)
                    Field(pin, "z. B. 4821", mono = true, digits = true) { pin = it.filter(Char::isDigit).take(8) }
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        Spacer(Modifier.weight(1f))
                        Btn("Abbrechen", BtnKind.QUIET) { pinFor = null }
                        Spacer(Modifier.width(8.dp))
                        Btn("Beitreten", BtnKind.PRIMARY, enabled = pin.isNotBlank()) { pinFor = null; join(link, pin) }
                    }
                }
            }
        }
    }

    private fun thumbFile(id: String) = java.io.File(java.io.File(filesDir, "thumbs"), "$id.png")

    private fun trash(e: Entry) {
        N0te.background({ N0te.library.trashNotebook(e.id); thumbFile(e.id).delete() }) { r ->
            r.onFailure { android.widget.Toast.makeText(this, "Konnte nicht löschen: ${it.message}", android.widget.Toast.LENGTH_LONG).show() }
            reload()
        }
    }

    /**
     * One reload for a burst of changes: the laptop writing live sends one per stroke batch, and
     * each reload reads every notebook (they queued up on the I/O thread).
     */
    private var reloadPending = false
    private val reloadLater = Runnable { reloadPending = false; reload() }
    private fun reloadSoon() {
        if (reloadPending) return
        reloadPending = true
        N0te.main.postDelayed(reloadLater, 600)
    }

    /** Several notebooks to the bin: one job and one reload (not one each), one message if some failed. */
    private fun trashAll(es: List<Entry>) {
        if (es.isEmpty()) return
        N0te.background({
            es.count { e -> runCatching { N0te.library.trashNotebook(e.id); thumbFile(e.id).delete() }.isFailure }
        }) { r ->
            val failed = r.getOrDefault(es.size)
            if (failed > 0) android.widget.Toast.makeText(this, if (failed == 1) "Ein Notizbuch konnte nicht gelöscht werden" else "$failed Notizbücher konnten nicht gelöscht werden", android.widget.Toast.LENGTH_LONG).show()
            reload()
        }
    }

    private fun reload() {
        N0te.background({
            N0te.library.notebookIds().mapNotNull { id ->
                // Closed right away: a list of many notebooks (each reload) doesn't pile up their
                // documents in native memory until the garbage collector gets round to them.
                runCatching { N0te.library.loadNotebook(id) }.getOrNull()?.use {
                    Entry(id, it.title(), it.folder(), it.sheetCount().toInt(), it.cover(), java.io.File(N0te.root, "notebooks/$id").lastModified(), it.tags(), it.pinned())
                }
            }.sortedWith(compareBy({ it.folder.lowercase() }, { it.title.lowercase() }))
        }) { r ->
            // Unreadable library: what was shown stays and it is said (not "Noch leer", as if all were gone).
            r.onSuccess { entries = it; loadRecentPages() }
                .onFailure { if (entries == null) entries = emptyList(); android.widget.Toast.makeText(this, "Bibliothek nicht lesbar: ${it.message}", android.widget.Toast.LENGTH_LONG).show() }
        }
    }

    /** The pages changed last, with their pictures (after the list, so it never waits for them). */
    private fun loadRecentPages() {
        val dir = java.io.File(filesDir, "thumbs/pages")
        N0te.background({
            val out = ArrayList<RecentPage>()
            val books = HashMap<String, Pair<uniffi.n0te_ffi.NotebookHandle, List<uniffi.n0te_ffi.FfiOutlineRow>>?>()
            for (r in runCatching { N0te.library.recentSheets(30u) }.getOrDefault(emptyList())) {
                if (out.size >= 10) break
                val (nb, rows) = books.getOrPut(r.notebook) { runCatching { N0te.library.loadNotebook(r.notebook).let { it to it.outline(true) } }.getOrNull() } ?: continue
                // Where the page is (a main page, or beside one); a page deleted since isn't shown.
                var n = 0
                var hit: Pair<uniffi.n0te_ffi.FfiOutlineRow.Sheet, String>? = null
                for (row in rows) if (row is uniffi.n0te_ffi.FfiOutlineRow.Sheet) {
                    n++
                    when {
                        row.sheetId == r.sheet -> hit = row to row.title.ifBlank { "Seite $n" }
                        row.left.any { it.sheetId == r.sheet } -> hit = row to "Seite $n · links"
                        row.right.any { it.sheetId == r.sheet } -> hit = row to "Seite $n · rechts"
                    }
                    if (hit != null) break
                }
                val (row, label) = hit ?: continue
                val spec = if (row.sheetId == r.sheet) row.spec else (row.left + row.right).first { it.sheetId == r.sheet }.spec
                val pic = runCatching { PagePictures.of(dir, nb, r.sheet, spec, r.changed, 320) }.getOrNull() ?: continue
                out += RecentPage(r.notebook, r.sheet, r.changed, nb.title(), label, (spec.height / spec.width).coerceIn(0.4f, 2f), pic.path)
            }
            for (b in books.values) b?.first?.close()
            PagePictures.keepOnly(dir, out.map { java.io.File(it.picture).name }.toSet())
            out
        }) { r -> r.getOrNull()?.let { recentPages = it } }
    }

    /** When a notebook was opened last: a quick second tap opened it a second time on top. */
    private var openedAt = 0L

    private fun open(id: String, sheet: String? = null) {
        val now = android.os.SystemClock.uptimeMillis()
        if (now - openedAt < 700) return
        openedAt = now
        Settings.set("lib_opened", LibraryOrg.openedNow(Settings.str("lib_opened", ""), id, System.currentTimeMillis()))
        startActivity(Intent(this, NotebookActivity::class.java).putExtra(NotebookActivity.EXTRA_ID, id).apply { sheet?.let { putExtra(NotebookActivity.EXTRA_SHEET, it) } })
    }

    private fun create(n: NewNotebook) {
        N0te.background({
            val nb = N0te.library.createNotebook(n.title.ifBlank { "Neues Notizbuch" })
            if (n.folder.isNotBlank()) nb.setFolder(n.folder)
            // 1.0: its cover, pinned at once, its tags (NewNotebook.kt).
            nb.setCover(n.cover)
            if (n.pinned) nb.setPinned(true)
            if (n.tags.isNotEmpty()) nb.setTags(n.tags)
            nb.addSheet(null, 0u, n.spec)
            nb.save()
            nb.id()
        }) { r ->
            // A failure said nothing ("Anlegen" seemed to do nothing).
            r.onSuccess { open(it) }.onFailure { android.widget.Toast.makeText(this, "Anlegen fehlgeschlagen: ${it.message}", android.widget.Toast.LENGTH_LONG).show() }
        }
    }

    @OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
    @Composable
    private fun Screen() = if (welcome) N0teType { WelcomeScreen(this) { welcome = false; recreate() } } else N0teType {
        var creating by remember { mutableStateOf(false) }
        // A folder's own design while it is shown, and day and night (looks follow).
        val shownFolder = (place as? LibraryOrg.Place.Folder)?.path
        androidx.compose.runtime.LaunchedEffect(shownFolder) { if (Looks.follow(shownFolder, this@LibraryActivity)) { themeId = Ui.theme.id; Themes.applyWindow(this@LibraryActivity) } }
        // "Importieren": the PDFs to offer (PdfPick.kt), or the system's picker.
        var importAsk by remember { mutableStateOf(false) }
        val list = entries
        // A tile or a closed folder held under a dragged notebook opens after a moment (1.0).
        androidx.compose.runtime.LaunchedEffect(dropOn) {
            val k = dropOn ?: return@LaunchedEffect
            val f = when {
                k.startsWith("tile:") -> k.removePrefix("tile:")
                k.startsWith("folder:") && k.removePrefix("folder:") in collapsed -> k.removePrefix("folder:")
                else -> return@LaunchedEffect
            }
            kotlinx.coroutines.delay(LibraryOrg.SPRING_MS)
            if (dropOn != k || dragging == null) return@LaunchedEffect
            if (k.startsWith("folder:")) setCollapsed(f, false)
            else { targets.keys.removeAll { it.startsWith("tile:") || it.startsWith("crumb:") || it.startsWith("newfolder:") }; dropOn = null; place = LibraryOrg.Place.Folder(f); query = "" }
        }
        // A toast goes by itself: longer when it can be taken back.
        androidx.compose.runtime.LaunchedEffect(toast) { val t = toast ?: return@LaunchedEffect; kotlinx.coroutines.delay(if (t.before != null) 6_000 else 3_500); if (toast == t) toast = null }
        val room = androidx.compose.ui.platform.LocalConfiguration.current.let { LibraryOrg.room(it.screenWidthDp, it.fontScale) }
        val narrow = room < LibraryOrg.NARROW_DP
        val phone = room < LibraryOrg.PHONE_DP
        // A cloud was just connected (at the first start): the recovery code, offered once, after any other question.
        if (news == null && !askName && crash == null) CodeOffer.account(CloudUi.status)?.let { id ->
            AskDialog(CodeOffer.TITLE, CodeOffer.TEXT, close = { CodeOffer.later(id) }) {
                Btn("Nicht jetzt", BtnKind.QUIET) { CodeOffer.later(id) }
                Btn("Einrichten", BtnKind.PRIMARY) {
                    CodeOffer.take(id)
                    startActivity(Intent(this@LibraryActivity, SettingsActivity::class.java).putExtra(SettingsActivity.EXTRA_SECTION, "cloud"))
                }
            }
        }
        androidx.compose.runtime.LaunchedEffect(narrow) { if (!narrow) sideOpen = false }
        // "Back" undoes one step at a time before it leaves: the picking, the search, the folder.
        androidx.activity.compose.BackHandler(enabled = picked != null || query.isNotEmpty() || place != LibraryOrg.Place.Home) {
            val at = place
            when {
                picked != null -> picked = null
                query.isNotEmpty() -> query = ""
                at is LibraryOrg.Place.Folder && at.path.contains('/') -> place = LibraryOrg.Place.Folder(LibraryOrg.parent(at.path))
                else -> place = LibraryOrg.Place.Home
            }
        }
        androidx.activity.compose.BackHandler(enabled = narrow && sideOpen) { sideOpen = false }
        val sideWidth by androidx.compose.runtime.rememberUpdatedState(if (!narrow) null else with(androidx.compose.ui.platform.LocalDensity.current) { SIDE_W.dp.toPx() })
        Box(Modifier.fillMaxSize().pointerInput(Unit) {
            // A drag, once begun on a card: followed here before anything under the finger sees it.
            awaitPointerEventScope {
                while (true) {
                    val ev = awaitPointerEvent(androidx.compose.ui.input.pointer.PointerEventPass.Initial)
                    val g = dragging ?: continue
                    val ch = ev.changes.firstOrNull { it.id == dragPointer } ?: continue
                    if (ch.pressed) {
                        dragAt = ch.position
                        val side = sideWidth
                        if (side != null && !sideOpen && (ch.position.x < side / 12 || sideButton.contains(ch.position))) sideOpen = true
                        dropOn = LibraryOrg.targetAt(targets, ch.position, if (sideOpen) side else null)
                        ch.consume()
                    }
                    else { val on = dropOn; ch.consume(); dragging = null; dropOn = null; dragPointer = null; sideOpen = false; on?.let { dropTo(it, g) } }
                }
            }
        }) {
        // Clear of the system bars (as Settings and Share are; Android 15 draws the app under them).
        Backdrop(Modifier.matchParentSize())
        Column(Modifier.fillMaxSize().ground().statusBarsPadding().navigationBarsPadding()) {
            // The settings keep their corner. The buttons stand beside the mark when all of them fit, else in a line of their own.
            val laptop = SyncHub.laptop != null
            val oneLine = LibraryOrg.oneLine(room, laptop, Updater.state.let { it is Updater.State.Ready || it is Updater.State.Downloading || it is Updater.State.Installing })
            Column(Modifier.fillMaxWidth().padding(start = if (!narrow) 28.dp else if (room < SLIM_DP) 16.dp else 32.dp, end = if (!narrow) 20.dp else if (room < SLIM_DP) 16.dp else 32.dp, top = if (phone) 12.dp else 16.dp, bottom = if (phone) 12.dp else 14.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(if (phone) 8.dp else 10.dp)) {
                    if (narrow && (list == null || list.isNotEmpty())) Box(Modifier.onGloballyPositioned { sideButton = it.boundsInRoot() }) {
                        IconBtn(Glyph.MENU, "Ordner und Tags") { sideOpen = !sideOpen }
                        // (The friends are in there: what is unread shows on it.)
                        if (Friends.shipped) Box(Modifier.align(Alignment.TopEnd).offset(6.dp, (-5).dp)) { UnreadCount(Friends.unread) }
                    }
                    Wordmark(cell = if (phone) 3.dp else 4.dp)
                    Box(Modifier.weight(1f), contentAlignment = Alignment.CenterEnd) { if (laptop) SyncChip() else if (!oneLine) Btn("Einladung") { joining = clipboardInvite() } }
                    if (oneLine) {
                        UpdateButton()
                        Btn("Einladung") { joining = clipboardInvite() }
                        // Like pictures: the PDFs taken in lately (and the newest in Downloads) first, "Datei wählen …" beside them.
                        Btn("Importieren") { importAsk = true }
                        Btn("+ " + Ui.word("new_notebook", "Neues Notizbuch"), BtnKind.PRIMARY) { creating = true }
                    }
                    // (With notebooks the sidebar has it.)
                    if (list?.isEmpty() == true && Friends.shipped) IconBtn(Glyph.PEOPLE) { openFriends() }
                    IconBtn(Glyph.SETTINGS) { startActivity(Intent(this@LibraryActivity, SettingsActivity::class.java)) }
                }
                if (!oneLine) androidx.compose.foundation.layout.FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Btn("+ " + Ui.word("new_notebook", "Neues Notizbuch"), BtnKind.PRIMARY) { creating = true }
                    Btn("Importieren") { importAsk = true }
                    if (laptop) Btn("Einladung") { joining = clipboardInvite() }
                    UpdateButton()
                }
            }
            Box(Modifier.fillMaxWidth().height(1.dp).background(Ui.Border))
            // Someone at the door of one of our notebooks: let in or turn away right here (it
            // waited unseen until that notebook was opened).
            SyncHub.waiting.forEach { g ->
                val title = list?.firstOrNull { it.id == g.notebook }?.title ?: "…"
                Row(Modifier.fillMaxWidth().group().padding(horizontal = 28.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text("${g.name} möchte in „$title“", color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                    Btn("Nein", BtnKind.QUIET) { admit(g.device, false) }
                    Spacer(Modifier.width(8.dp))
                    Btn("Herein", BtnKind.PRIMARY) { admit(g.device, true) }
                }
            }
            Row(Modifier.fillMaxSize()) {
                // (Its place is kept while the library is read: the page doesn't jump to the side.)
                if (!narrow) { if (list == null) Spacer(Modifier.width(SIDE_W.dp)) else if (list.isNotEmpty()) Sidebar(list) }
                Box(Modifier.weight(1f).fillMaxSize()) {
                    // The design's decorations (snow, stars, …) behind the notebooks.
                    if (Settings.decorShow) DecorLayer(Ui.theme, Modifier.matchParentSize())
                    Main(list) { creating = true }
                    picked?.let { p -> SelectBar(p, list.orEmpty(), phone, Modifier.align(Alignment.BottomCenter).padding(bottom = 22.dp)) }
                    if (narrow && sideOpen && !list.isNullOrEmpty()) {
                        Box(Modifier.matchParentSize().background(Color.Black.copy(alpha = if (dragging != null) 0.2f else 0.45f)).pointerInput(Unit) { detectTapGestures { sideOpen = false } })
                        Box(Modifier.fillMaxHeight().background(Ui.Black).pointerInput(Unit) { detectTapGestures { } }) {
                            Sidebar(list)
                            Box(Modifier.align(Alignment.CenterEnd).fillMaxHeight().width(1.dp).background(Ui.Border))
                        }
                    }
                }
            }
        }
        // pkg G: Weitermachen, "Gilt auf 4 Geräten".
        if (toast == null && dragging == null) TogetherLayer(Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(bottom = if (picked != null) (if (phone) 112.dp else 92.dp) else 22.dp), emptyList())
        // What was just done (a move, a drop), with "Rückgängig".
        toast?.let { t -> LibraryToast(t.text, t.before?.let { { undo(t) } }, { toast = null }, Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(bottom = if (picked != null) (if (phone) 112.dp else 92.dp) else 22.dp)) }
        // What is being dragged: its cover lifted under the finger, what letting go would do.
        dragging?.let { g ->
            val d = androidx.compose.ui.platform.LocalDensity.current
            // Beside the finger, down to the right: the target under it stays in sight (board r4).
            LiftedCovers(g, Modifier.offset { androidx.compose.ui.unit.IntOffset((dragAt.x + with(d) { 18.dp.toPx() }).toInt(), (dragAt.y - with(d) { 6.dp.toPx() }).toInt()) })
            dropOn?.let { k -> DropHint(LibraryOrg.dropWords(LibraryOrg.about(g.map { it.title }), g.size > 1, k), Modifier.align(Alignment.BottomCenter).navigationBarsPadding().padding(bottom = if (picked != null) (if (phone) 112.dp else 92.dp) else 22.dp)) }
        }
        }
        if (creating) NewDialog((place as? LibraryOrg.Place.Folder)?.path ?: "", list.orEmpty()) { creating = false }
        renaming?.let { RenameDialog(it) }
        barMenu?.let { (what, r) -> BarMenu(what, r, list.orEmpty()) }
        if (importAsk) PdfPickDialog(null, "", {}, onPick = { importAsk = false; pickFile.launch(arrayOf("application/pdf", "application/octet-stream", "*/*")) },
            onTake = { uri -> importAsk = false; importFile(uri) }, onClose = { importAsk = false }, title = "Importieren")
        folderFor?.let { FolderMenu(it, list.orEmpty()) }
        tagFor?.let { TagMenu(it, list.orEmpty()) }
        folderRenaming?.let { FolderDialog(it, list.orEmpty()) }
        tagRenaming?.let { TagDialog(it, list.orEmpty()) }
        createIn?.let { f -> NewDialog(f, list.orEmpty()) { createIn = null } }
        news?.let { NewsDialog(it) }
        crash?.takeIf { news == null }?.let { CrashDialog(it) { crash = null } }
        if (askName && news == null && crash == null) NameQuestion { askName = false }
        // A downloaded update: asked once when the app comes up; later the button at the top.
        (Updater.state as? Updater.State.Ready)?.takeIf { news == null && Updater.asked != it.release.version }?.let { UpdateDialog(it.release) }
        pinFor?.let { PinDialog(it) }
        // 1.0 (pkg M): what the link says before joining (GuestMenus.kt), the PIN asked there.
        joining?.let { link ->
            JoinDialog(link, scan = { got ->
                runCatching {
                    com.google.mlkit.vision.codescanner.GmsBarcodeScanning.getClient(this@LibraryActivity).startScan()
                        .addOnSuccessListener { b -> b.rawValue?.trim()?.let(got) }
                        .addOnFailureListener { e -> android.widget.Toast.makeText(this@LibraryActivity, "QR-Scanner: ${e.message}", android.widget.Toast.LENGTH_LONG).show() }
                }
            }, join = { l, pin -> joining = null; join(l, pin) }, close = { joining = null })
        }
    }

    // --- organising ---------------------------------------------------------------------------

    /** Changes notebooks in the background (each loaded, changed, saved), then shows the library anew. */
    private fun change(ids: Collection<String>, what: (String, uniffi.n0te_ffi.NotebookHandle) -> Unit) {
        if (ids.isEmpty()) return
        N0te.background({
            ids.forEach { id ->
                // Organising isn't editing: the notebook keeps its place under "Zuletzt geändert".
                val dir = java.io.File(N0te.root, "notebooks/$id")
                val was = dir.lastModified()
                N0te.library.loadNotebook(id).use { nb -> what(id, nb); nb.save() }
                if (was > 0) dir.setLastModified(was)
            }
        }) { r ->
            r.onFailure { android.widget.Toast.makeText(this, "Ging nicht: ${it.message}", android.widget.Toast.LENGTH_LONG).show() }
            reload()
        }
    }

    private fun setCollapsed(path: String, on: Boolean) {
        collapsed = if (on) collapsed + path else collapsed - path
        Settings.set("lib_collapsed", collapsed.joinToString("\u001f"))
    }

    /** Tags across the library: each name once (as first written), with how many notebooks carry it. */
    private fun tagsOf(list: List<Entry>): List<Pair<String, Int>> =
        list.flatMap { it.tags }.groupBy { it.lowercase() }.map { (_, v) -> v.first() to list.count { e -> e.tags.any { t -> t.equals(v.first(), ignoreCase = true) } } }
            .sortedBy { it.first.lowercase() }

    /** The library's sidebar: all, pinned, the folder tree, the tags. A hold opens a folder's or tag's menu. */
    @OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
    @Composable
    private fun Sidebar(list: List<Entry>) {
        // (Each target leaves the map when it goes; one scrolled out of sight is clipped to nothing.)
        val pins = list.count { it.pinned }
        // The rows only shown while dragging sit at the sidebar's foot (1.0): the folder list
        // doesn't slip down under the finger when a drag starts.
        Column(Modifier.width(SIDE_W.dp).fillMaxHeight()) {
        Column(Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState()).padding(start = 14.dp, end = 6.dp, top = 18.dp, bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(1.dp)) {
            SideRow(Glyph.HOME, "Start", null, place == LibraryOrg.Place.Home && query.isBlank()) { place = LibraryOrg.Place.Home; query = "" }
            SideRow(Glyph.PAGE, "Alle Notizbücher", list.size, place == LibraryOrg.Place.All && query.isBlank()) { place = LibraryOrg.Place.All; query = "" }
            if (pins > 0) SideRow(Glyph.PIN, "Angeheftet", pins, place == LibraryOrg.Place.Pinned && query.isBlank(), key = "pin") { place = LibraryOrg.Place.Pinned; query = "" }
            // What others shared with us (joined as a guest), when there is any.
            if (SyncHub.joined.isNotEmpty()) SideRow(Glyph.SHARE, "Geteilt mit mir", SyncHub.joined.count { !it.revoked }, place == LibraryOrg.Place.Shared && query.isBlank()) { place = LibraryOrg.Place.Shared; query = "" }
            // The one way in to friends that is always there.
            if (Friends.shipped) SideRow(Glyph.PEOPLE, Ui.word("friends", "Freunde"), null, false, trailing = { UnreadCount(Friends.unread) }) { openFriends() }
            Row(Modifier.fillMaxWidth().padding(start = 10.dp, top = 16.dp, bottom = 2.dp), verticalAlignment = Alignment.CenterVertically) {
                Caption("Ordner", Modifier.weight(1f))
                Box(Modifier.size(30.dp).clip(RoundedCornerShape(8.dp)).clickable { makeFolder((place as? LibraryOrg.Place.Folder)?.path ?: "") }, contentAlignment = Alignment.Center) {
                    GlyphIcon(Glyph.NEW_FOLDER, Ui.Muted, 18.dp)
                }
            }
            val tree = LibraryOrg.tree(list.map { it.folder }.filter { it.isNotEmpty() }, extraFolders, collapsed)
            if (tree.isEmpty()) Text("Noch keine. Über + anlegen, dann Notizbücher hineinziehen.", color = Ui.Muted, fontSize = 12.sp, modifier = Modifier.padding(start = 10.dp, end = 8.dp, top = 2.dp))
            tree.forEach { n ->
                val on = place == LibraryOrg.Place.Folder(n.path) && query.isBlank()
                val over = dropOn == "folder:${n.path}"
                androidx.compose.runtime.DisposableEffect(n.path) { onDispose { targets.remove("folder:${n.path}") } }
                Row(Modifier.fillMaxWidth().onGloballyPositioned { targets["folder:${n.path}"] = it.boundsInRoot() }
                    .clip(RoundedCornerShape(minOf(Ui.theme.style.button, 10f).dp)).background(if (over) Ui.Red.copy(alpha = 0.3f) else if (on) Ui.Elevated else Color.Transparent).lit(over)
                    .combinedClickable(onLongClick = { menuAt = targets["folder:${n.path}"]; folderFor = n.path }) { place = LibraryOrg.Place.Folder(n.path); query = "" }
                    .padding(start = (4 + n.depth * 14).dp, end = 10.dp, top = 7.dp, bottom = 7.dp), verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.size(22.dp).clip(RoundedCornerShape(6.dp)).clickable(enabled = n.hasChildren) { setCollapsed(n.path, n.path !in collapsed) }, contentAlignment = Alignment.Center) {
                        if (n.hasChildren) Box(Modifier.rotate(if (n.path in collapsed) 0f else 90f)) { GlyphIcon(Glyph.FORWARD, Ui.Muted, 13.dp) }
                    }
                    GlyphIcon(Glyph.FOLDER, if (on) Ui.Chalk else Ui.Muted, 18.dp)
                    Text(n.name, color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f).padding(start = 10.dp))
                    if (n.count > 0) Text("${n.count}", color = Ui.Muted, fontSize = 12.sp, fontFamily = Voice.metaFont)
                }
            }
            val tags = tagsOf(list)
            if (tags.isNotEmpty()) {
                Caption("Tags", Modifier.padding(start = 10.dp, top = 16.dp, bottom = 2.dp))
                tags.forEach { (t, c) ->
                    val on = (place as? LibraryOrg.Place.Tag)?.name?.equals(t, ignoreCase = true) == true && query.isBlank()
                    val over = dropOn == "tag:$t"
                    androidx.compose.runtime.DisposableEffect(t) { onDispose { targets.remove("tag:$t") } }
                    Row(Modifier.fillMaxWidth().onGloballyPositioned { targets["tag:$t"] = it.boundsInRoot() }
                        .clip(RoundedCornerShape(minOf(Ui.theme.style.button, 10f).dp)).background(if (over) Ui.Red.copy(alpha = 0.3f) else if (on) Ui.Elevated else Color.Transparent).lit(over)
                        .combinedClickable(onLongClick = { menuAt = targets["tag:$t"]; tagFor = t }) { place = LibraryOrg.Place.Tag(t); query = "" }
                        .padding(start = 14.dp, end = 10.dp, top = 8.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                        Box(Modifier.size(10.dp).clip(androidx.compose.foundation.shape.CircleShape).background(Color(LibraryOrg.tagColor(t))))
                        Text(t, color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f).padding(start = 12.dp))
                        Text("$c", color = Ui.Muted, fontSize = 12.sp, fontFamily = Voice.metaFont)
                    }
                }
            }
        }
        if (dragging != null) Column(Modifier.padding(start = 14.dp, end = 6.dp, top = 6.dp, bottom = 14.dp), verticalArrangement = Arrangement.spacedBy(1.dp)) {
            if (pins == 0) SideRow(Glyph.PIN, "Angeheftet", 0, false, key = "pin") {}
            if (dragging.orEmpty().any { it.folder.isNotEmpty() }) SideRow(Glyph.UP_ARROW, "Ohne Ordner", null, false, key = "top") {}
        }
        }
    }

    /** While a notebook is dragged every target shows (1.0): outlined, in the accent under the finger. */
    private fun Modifier.lit(over: Boolean): Modifier = when {
        over -> this.border(1.5.dp, Ui.Red, RoundedCornerShape(minOf(Ui.theme.style.button, 10f).dp))
        dragging != null -> this.border(1.dp, Ui.Muted.copy(alpha = 0.55f), RoundedCornerShape(minOf(Ui.theme.style.button, 10f).dp))
        else -> this
    }

    private fun openFriends() { sideOpen = false; startActivity(Intent(this, FriendsActivity::class.java)) }

    @Composable
    private fun SideRow(g: Glyph, label: String, count: Int?, on: Boolean, key: String? = null, trailing: (@Composable () -> Unit)? = null, onClick: () -> Unit) {
        val over = key != null && dropOn == key
        if (key != null) androidx.compose.runtime.DisposableEffect(key) { onDispose { targets.remove(key) } }
        Row(Modifier.fillMaxWidth().then(if (key != null) Modifier.onGloballyPositioned { targets[key] = it.boundsInRoot() } else Modifier)
            .clip(RoundedCornerShape(minOf(Ui.theme.style.button, 10f).dp)).background(if (over) Ui.Red.copy(alpha = 0.3f) else if (on) Ui.Elevated else Color.Transparent).then(if (key != null) Modifier.lit(over) else Modifier).clickable(onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            GlyphIcon(g, if (on) Ui.Chalk else Ui.Muted, 18.dp)
            Text(label, color = Ui.Chalk, fontSize = 14.sp, fontWeight = if (on) FontWeight.Medium else FontWeight.Normal, modifier = Modifier.weight(1f).padding(start = 12.dp))
            count?.let { Text("$it", color = Ui.Muted, fontSize = 12.sp, fontFamily = Voice.metaFont) }
            trailing?.invoke()
        }
    }

    /** What is in the place chosen (or found by the search): a heading, search, order and view, then the notebooks. */
    @Composable
    private fun Main(list: List<Entry>?, onCreate: () -> Unit) {
        val all = list
        val p = place
        val searching = query.isNotBlank()
        // The content is searched 250 ms after the last key (an older search stops).
        androidx.compose.runtime.LaunchedEffect(query) {
            if (query.isBlank()) { contentSearch.stop(); content = emptyList(); contentBusy = false; return@LaunchedEffect }
            kotlinx.coroutines.delay(250)
            contentSearch.run(query.trim(), { content = it }, { contentBusy = it })
        }
        val order = compareByDescending<Entry> { it.pinned }.then(if (byName) compareBy { it.title.lowercase() } else compareByDescending { it.modified })
        val shown = all.orEmpty().filter { e ->
            if (searching) LibraryOrg.matches(e.title, e.folder, e.tags, query)
            else when (p) {
                LibraryOrg.Place.Home, LibraryOrg.Place.All -> true
                LibraryOrg.Place.Pinned -> e.pinned
                is LibraryOrg.Place.Folder -> e.folder == p.path
                is LibraryOrg.Place.Tag -> e.tags.any { it.equals(p.name, ignoreCase = true) }
                // (A list of its own: sharedItems.)
                LibraryOrg.Place.Shared -> false
            }
        }.sortedWith(order)
        val subfolders = if (!searching && p is LibraryOrg.Place.Folder) LibraryOrg.allFolders(all.orEmpty().map { it.folder }, extraFolders).filter { LibraryOrg.parent(it) == p.path } else emptyList()
        val home = p == LibraryOrg.Place.Home && !searching
        androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxSize()) {
        // Room for the title beside the search and the order? Else they take lines of their own.
        val letters = androidx.compose.ui.platform.LocalDensity.current.fontScale.coerceAtLeast(1f)
        val wide = maxWidth / letters >= 820.dp
        val slim = maxWidth / letters < SLIM_DP.dp
        // The order beside the search only while the search stays a field one can read in.
        val beside = maxWidth / letters >= 660.dp
        val tiny = maxWidth / letters < 340.dp
        val chipWords = maxWidth / letters >= 400.dp
        val pad = if (slim) 16.dp else 32.dp
        Column(Modifier.fillMaxSize()) {
            Row(Modifier.fillMaxWidth().padding(start = pad, end = if (wide) 24.dp else pad, top = if (slim) 14.dp else 20.dp, bottom = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    // Where we are: Start › Uni › WS26, the folder shown at its end (1.0).
                    if (!searching && p is LibraryOrg.Place.Folder) PathRow(p.path)
                    val title = when {
                        searching -> "Suche"
                        p == LibraryOrg.Place.Home -> Ui.libraryTitle(list?.size)
                        p == LibraryOrg.Place.All -> "Alle Notizbücher"
                        p == LibraryOrg.Place.Pinned -> "Angeheftet"
                        p is LibraryOrg.Place.Folder -> LibraryOrg.name(p.path)
                        p is LibraryOrg.Place.Tag -> p.name
                        p == LibraryOrg.Place.Shared -> "Geteilt mit mir"
                        else -> Ui.libraryTitle(list?.size)
                    }
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        if (!searching && p is LibraryOrg.Place.Tag) Box(Modifier.padding(end = 12.dp).size(14.dp).clip(androidx.compose.foundation.shape.CircleShape).background(Color(LibraryOrg.tagColor(p.name))))
                        // A long name ends in "…": it squeezed "+ Ordner" into a tall empty pill.
                        if (!searching && p is LibraryOrg.Place.Folder && p.path == folderNaming) FolderNameField(p.path) else Heading(title, 30.sp, Modifier.weight(1f, fill = false), oneLine = true, deco = p == LibraryOrg.Place.Home && !searching)
                        // A folder right here: a subfolder in a folder, at the top on the start and in "Alle".
                        val into = when { searching -> null; p is LibraryOrg.Place.Folder -> p.path; p == LibraryOrg.Place.Home || p == LibraryOrg.Place.All -> ""; else -> null }
                        if (into != null && folderNaming == null) Box(Modifier.padding(start = 14.dp)) { NewFolderChip(words = chipWords) { makeFolder(into) } }
                    }
                    all?.let { a ->
                        val folders = LibraryOrg.allFolders(a.map { it.folder }, extraFolders).count { !it.contains('/') }
                        val sharedN = SyncHub.joined.count { !it.revoked }
                        val facts = if (home) "${a.size} ${if (a.size == 1) "Notizbuch" else "Notizbücher"}" + if (folders > 0) " · $folders Ordner" else ""
                            // "Geteilt mit mir" lists what others share (not notebooks of this library).
                            else if (p == LibraryOrg.Place.Shared && !searching) "$sharedN ${if (sharedN == 1) "Notizbuch" else "Notizbücher"}"
                            else "${shown.size} ${if (shown.size == 1) "Notizbuch" else "Notizbücher"}" + if (subfolders.isNotEmpty()) " · ${subfolders.size} Ordner" else ""
                        // (Clear of what some designs draw under their title.)
                        val under = if (p == LibraryOrg.Place.Home && !searching && Ui.look.line in setOf("hand", "double")) 7.dp else 0.dp
                        Text(Voice.cased(facts), color = Ui.Muted, fontSize = 13.sp, fontFamily = Voice.metaFont, letterSpacing = Voice.labelSpacing, modifier = Modifier.padding(top = under))
                    }
                    busy?.let { Text(it, color = Ui.Red, fontFamily = Voice.metaFont, fontSize = 13.sp, modifier = Modifier.padding(top = 6.dp)) }
                }
                if (!all.isNullOrEmpty() && wide) {
                    SearchBox(Modifier.width(230.dp))
                    Spacer(Modifier.width(10.dp))
                    OrderAndView()
                    Spacer(Modifier.width(6.dp))
                    SelectButton()
                }
            }
            if (!all.isNullOrEmpty() && !wide) Column(Modifier.fillMaxWidth().padding(start = pad, end = if (slim) 4.dp else if (beside) pad else 20.dp, top = 6.dp, bottom = 4.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    SearchBox(Modifier.weight(1f).padding(end = if (!beside && !tiny) 12.dp else 0.dp))
                    if (beside) { Spacer(Modifier.width(10.dp)); OrderAndView() }
                    if (beside || tiny) { Spacer(Modifier.width(6.dp)); SelectButton() }
                }
                if (!beside) Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) { OrderAndView(); Spacer(Modifier.weight(1f)); if (!tiny) SelectButton() }
            }
            when {
                all == null -> Text("Lade …", color = Ui.Muted, fontSize = 14.sp, modifier = Modifier.padding(pad))
                all.isEmpty() -> Box(Modifier.padding(pad)) { EmptyState(onCreate) }
                else -> {
                  val grid = androidx.compose.foundation.lazy.grid.rememberLazyGridState()
                  // A new place starts at its top; the recent pages (loaded after the list) don't push it down.
                  androidx.compose.runtime.LaunchedEffect(p, searching) { grid.scrollToItem(0) }
                  androidx.compose.runtime.LaunchedEffect(recentPages.size) { if (p is LibraryOrg.Place.Home && !searching && grid.firstVisibleItemIndex <= 3) grid.scrollToItem(0) }
                  LazyVerticalGrid(
                    state = grid,
                    columns = if (asList) GridCells.Fixed(1) else GridCells.Adaptive(if (slim) 148.dp else if (wide) 190.dp else 160.dp),
                    contentPadding = androidx.compose.foundation.layout.PaddingValues(start = pad, end = pad, top = 14.dp, bottom = 110.dp),
                    horizontalArrangement = Arrangement.spacedBy(if (slim) 14.dp else 20.dp), verticalArrangement = Arrangement.spacedBy(if (asList) 6.dp else 20.dp),
                    modifier = Modifier.fillMaxSize(),
                ) {
                    if (home) homeItems(all, order)
                    else if (p == LibraryOrg.Place.Shared && !searching) sharedItems(all, onlyNow = false)
                    else {
                        items(subfolders, key = { "folder:$it" }) { f -> FolderTile(f, all) }
                        // Inside a folder: a new subfolder after its subfolders (a tile, or a row in the list).
                        if (!searching && p is LibraryOrg.Place.Folder) item(key = "newfolder:${p.path}") { NewFolderTile(p.path) }
                        // The notebooks a section of their own: the short folder tiles never share a row with the tall covers.
                        if (!searching && p is LibraryOrg.Place.Folder && shown.isNotEmpty()) section("Notizbücher", shown.size)
                        notebooks(shown, showFolder = searching || p !is LibraryOrg.Place.Folder)
                        // Searching: what the pages say, below the titles.
                        if (searching) item(span = { GridItemSpan(maxLineSpan) }, key = "content") { ContentResults(content, contentBusy) { nb, sheet -> open(nb, sheet) } }
                        if (shown.isEmpty() && subfolders.isEmpty() && (!searching || (content.isEmpty() && !contentBusy))) item(span = { GridItemSpan(maxLineSpan) }) {
                            Text(if (searching) "Nichts gefunden." else "Hier ist noch nichts.", color = Ui.Muted, fontSize = 14.sp)
                        }
                    }
                  }
                }
            }
        }
        }
    }

    /** "Zuletzt"/"Name" and tiles or list. */
    @Composable
    private fun OrderAndView() {
        SmallChoice("Zuletzt", !byName) { byName = false; Settings.set("lib_sort", "modified") }
        Spacer(Modifier.width(4.dp))
        SmallChoice("Name", byName) { byName = true; Settings.set("lib_sort", "name") }
        Spacer(Modifier.width(8.dp))
        ViewBtn(Glyph.GRID, !asList) { asList = false; Settings.set("lib_view", "grid") }
        ViewBtn(Glyph.LIST, asList) { asList = true; Settings.set("lib_view", "list") }
    }

    @Composable
    private fun SelectButton() =
        Btn(if (picked != null) Ui.word("done", "Fertig") else Ui.word("select", "Auswählen"), BtnKind.QUIET) { picked = if (picked != null) null else emptySet(); menuFor = null }

    /**
     * The way to the folder shown: small links, the folder itself at the end; while a notebook is
     * dragged, big targets ("Start": no folder; board r4/Ziehen4).
     */
    @Composable
    private fun PathRow(path: String) {
        val parts = path.split('/')
        val steps = listOf("Start" to "") + parts.mapIndexed { i, part -> part to parts.take(i + 1).joinToString("/") }
        fun go(to: String) { place = if (to.isEmpty()) LibraryOrg.Place.Home else LibraryOrg.Place.Folder(to); query = "" }
        if (dragging == null) {
            Row(Modifier.horizontalScroll(rememberScrollState()), verticalAlignment = Alignment.CenterVertically) {
                steps.forEachIndexed { i, (label, to) ->
                    if (i > 0) Text(" › ", color = Ui.Muted, fontSize = 12.sp)
                    if (i == steps.lastIndex) Text(label, color = Ui.Chalk, fontSize = 12.sp, fontWeight = FontWeight.Bold, maxLines = 1, modifier = Modifier.padding(2.dp))
                    else Text(label, color = Ui.Muted, fontSize = 12.sp, maxLines = 1, modifier = Modifier.clip(RoundedCornerShape(6.dp)).clickable { go(to) }.padding(2.dp))
                }
            }
            return
        }
        val shape = RoundedCornerShape(minOf(Ui.theme.style.button, 12f).dp)
        Row(Modifier.horizontalScroll(rememberScrollState()).padding(top = 2.dp, bottom = 10.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            steps.forEachIndexed { i, (label, to) ->
                if (i > 0) GlyphIcon(Glyph.FORWARD, Ui.Muted, 13.dp)
                val key = "crumb:$to"
                val over = dropOn == key
                val here = i == steps.lastIndex
                androidx.compose.runtime.DisposableEffect(key) { onDispose { targets.remove(key) } }
                Row(Modifier.onGloballyPositioned { targets[key] = it.boundsInRoot() }.clip(shape)
                    .background(if (over) Ui.Red.copy(alpha = 0.3f) else if (here) Ui.Elevated else Color.Transparent)
                    .border(if (over) 1.5.dp else 1.dp, if (over) Ui.Red else Ui.Muted.copy(alpha = 0.55f), shape).padding(horizontal = 16.dp, vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically) {
                    if (to.isEmpty()) Box(Modifier.padding(end = 8.dp)) { GlyphIcon(Glyph.PAGE, if (over) Ui.Chalk else Ui.Muted, 16.dp) }
                    Text(label, color = Ui.Chalk, fontSize = 14.sp, fontWeight = if (here) FontWeight.Bold else FontWeight.Medium, maxLines = 1)
                }
            }
        }
    }

    /** Notebooks as tiles or rows (whichever view is chosen). */
    private fun androidx.compose.foundation.lazy.grid.LazyGridScope.notebooks(es: List<Entry>, showFolder: Boolean) {
        items(es, key = { it.id }) { e -> if (asList) NotebookRow(e, showFolder) else Card(e, showFolder) }
    }

    private fun androidx.compose.foundation.lazy.grid.LazyGridScope.section(title: String, count: Int? = null) {
        item(span = { GridItemSpan(maxLineSpan) }, key = "section:$title") {
            Row(Modifier.padding(top = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                Caption(title)
                count?.let { Text("$it", color = Ui.Muted.copy(alpha = 0.8f), fontSize = 12.sp, fontFamily = Voice.metaFont, modifier = Modifier.padding(start = 10.dp)) }
                Box(Modifier.padding(start = 14.dp).weight(1f).height(1.dp).background(Ui.Border))
            }
        }
    }

    /**
     * The start: what was opened last (a row), the pinned ones, the folders, the notebooks in no
     * folder. Everything else is a tap away in the sidebar.
     */
    private fun androidx.compose.foundation.lazy.grid.LazyGridScope.homeItems(all: List<Entry>, order: Comparator<Entry>) {
        // The pages written on last, here or on another device: back to exactly that page.
        val pages = recentPages
        if (pages.isNotEmpty()) {
            section("Zuletzt bearbeitet")
            item(span = { GridItemSpan(maxLineSpan) }, key = "edited") {
                androidx.compose.foundation.lazy.LazyRow(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                    items(pages.size, key = { "edited:${pages[it].notebook}:${pages[it].sheet}" }) { i -> RecentPageCard(pages[i]) }
                }
            }
        }
        val opened = LibraryOrg.opened(Settings.str("lib_opened", ""))
        val recent = all.sortedByDescending { opened[it.id] ?: it.modified }.take(8)
        if (all.size > 3) {
            section("Zuletzt geöffnet")
            item(span = { GridItemSpan(maxLineSpan) }, key = "recent") {
                androidx.compose.foundation.lazy.LazyRow(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                    items(recent.size, key = { "recent:${recent[it].id}" }) { i -> Box(Modifier.width(150.dp)) { Card(recent[i], showFolder = true, small = true) } }
                }
            }
        }
        // Shared with me, where one can join now (the owner is in it, or reachable).
        sharedItems(all, onlyNow = true)
        val pins = all.filter { it.pinned }.sortedWith(order)
        if (pins.isNotEmpty()) { section("Angeheftet", pins.size); notebooks(pins, showFolder = true) }
        val top = LibraryOrg.allFolders(all.map { it.folder }, extraFolders).filter { !it.contains('/') }
        section("Ordner", top.size)
        items(top, key = { "folder:$it" }) { f -> FolderTile(f, all) }
        item(key = "newfolder") { NewFolderTile() }
        val loose = all.filter { it.folder.isEmpty() && !it.pinned }.sortedWith(order)
        if (loose.isNotEmpty()) { section("Ohne Ordner", loose.size); notebooks(loose, showFolder = false) }
    }

    /**
     * "Geteilt mit mir": notebooks others shared with us, in the engine's order (the owner in it
     * now first, then reachable ones, the rest, taken back ones last); [onlyNow]: only those one
     * can join now (the start page, under a heading of its own).
     */
    private fun androidx.compose.foundation.lazy.grid.LazyGridScope.sharedItems(all: List<Entry>, onlyNow: Boolean) {
        val list = SyncHub.joined.filter { !onlyNow || (it.online && !it.revoked) }
        if (onlyNow) { if (list.isEmpty()) return; section("Geteilt mit mir", list.size) }
        items(list, key = { "shared:${it.invite}" }, span = { GridItemSpan(maxLineSpan) }) { j -> SharedRow(j, all.firstOrNull { it.id == j.notebook }) }
        if (!onlyNow && list.isEmpty()) item(span = { GridItemSpan(maxLineSpan) }) { Text("Noch nichts. Eine Einladung öffnen: oben „Einladung“.", color = Ui.Muted, fontSize = 14.sp) }
    }

    /** One notebook shared with us: title, from whom, rights, whether it can be joined now; Beitreten / Öffnen. */
    @Composable
    private fun SharedRow(j: uniffi.n0te_ffi.FfiJoined, here: Entry?) {
        val on = j.online && !j.revoked
        val state = when {
            j.revoked -> "zurückgenommen"
            j.live -> "${j.ownerName} ist gerade drin"
            j.online -> "erreichbar"
            else -> "gerade nicht erreichbar"
        }
        val rights = if (j.role == uniffi.n0te_ffi.FfiRole.READ_WRITE) "schreiben" else "nur lesen"
        Row(Modifier.fillMaxWidth().group().padding(horizontal = 14.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(8.dp).clip(androidx.compose.foundation.shape.CircleShape).background(if (j.live) Ui.Red else if (on) Ui.Red.copy(alpha = 0.55f) else Ui.Muted.copy(alpha = 0.6f)))
            Column(Modifier.weight(1f).padding(start = 12.dp)) {
                Text(here?.title ?: j.title, color = if (j.revoked) Ui.Muted else Ui.Chalk, fontSize = 15.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text("von ${j.ownerName} · $rights · $state", color = Ui.Muted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            when {
                here == null && !j.revoked -> Text("kommt noch …", color = Ui.Muted, fontSize = 13.sp)
                j.revoked -> Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Btn("Aus der Liste", BtnKind.QUIET) { leave(j.invite) }
                    if (here != null) Btn("Öffnen", BtnKind.SECONDARY) { open(j.notebook) }
                }
                on -> Btn("Beitreten", BtnKind.PRIMARY) { open(j.notebook) }
                else -> Btn("Öffnen", BtnKind.SECONDARY) { open(j.notebook) }
            }
        }
    }

    /** A guest at the door: let in or turned away (from the library's strip). */
    private fun admit(device: String, yes: Boolean) {
        val e = SyncHub.engine ?: return
        N0te.background({ e.admit(device, yes) }) { r ->
            r.onFailure { android.widget.Toast.makeText(this, "Einlass fehlgeschlagen: ${it.message}", android.widget.Toast.LENGTH_SHORT).show() }
            SyncHub.refreshGuests()
        }
    }

    /** A taken back notebook out of "Geteilt mit mir" (the copy here stays). */
    private fun leave(invite: String) {
        val e = SyncHub.engine ?: return
        N0te.background({ e.leave(invite) }) { SyncHub.refreshGuests() }
    }

    /** A page changed lately: its picture, its name, the notebook and when. */
    @Composable
    private fun RecentPageCard(p: RecentPage) {
        val img by androidx.compose.runtime.produceState<androidx.compose.ui.graphics.ImageBitmap?>(null, p.picture) {
            value = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) { runCatching { android.graphics.BitmapFactory.decodeFile(p.picture)?.asImageBitmap() }.getOrNull() }
        }
        val h = 170.dp
        val w = (h / p.aspect).coerceIn(110.dp, 260.dp)
        // (As square or round as the design's cards.)
        val r = minOf(Ui.theme.style.card, 10f).dp
        Column(Modifier.width(w).clip(RoundedCornerShape(topStart = r, topEnd = r)).clickable { open(p.notebook, p.sheet) }) {
            Box(Modifier.size(w, h).clip(RoundedCornerShape(r)).background(Color.White).border(1.dp, Ui.Border, RoundedCornerShape(r))) {
                img?.let { androidx.compose.foundation.Image(it, null, Modifier.fillMaxSize(), contentScale = androidx.compose.ui.layout.ContentScale.Crop, alignment = Alignment.TopCenter) }
            }
            Text(p.label, color = Ui.Chalk, fontSize = 13.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 7.dp))
            Text(Voice.cased("${p.notebookTitle} · ${age(p.changed)}"), color = Ui.Muted, fontSize = 11.sp, fontFamily = Voice.metaFont, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }

    @Composable
    private fun ViewBtn(g: Glyph, on: Boolean, onClick: () -> Unit) {
        Box(Modifier.size(36.dp).clip(RoundedCornerShape(minOf(Ui.theme.style.button, 9f).dp)).background(if (on) Ui.Elevated else Color.Transparent).clickable(onClick = onClick), contentAlignment = Alignment.Center) {
            GlyphIcon(g, if (on) Ui.Chalk else Ui.Muted, 18.dp)
        }
    }

    /**
     * A new folder in [parent] ("" = at the top): an outlined tile after the folders (a row in the
     * list view). A tap makes it at once; notebooks dropped on it go into the new folder.
     */
    @Composable
    private fun NewFolderTile(parent: String = "") {
        val shape = RoundedCornerShape(minOf(Ui.theme.style.card, 18f).dp)
        val key = "newfolder:$parent"
        val over = dropOn == key
        androidx.compose.runtime.DisposableEffect(key) { onDispose { targets.remove(key) } }
        Row(Modifier.height(FOLDER_TILE_H.dp).onGloballyPositioned { targets[key] = it.boundsInRoot() }.clip(shape)
            .background(if (over) Ui.Red.copy(alpha = 0.3f) else Color.Transparent).border(if (over) 1.5.dp else 1.dp, if (over) Ui.Red else if (dragging != null) Ui.Muted.copy(alpha = 0.55f) else Ui.Border, shape)
            .clickable { makeFolder(parent) }.padding(horizontal = 16.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
            GlyphIcon(Glyph.NEW_FOLDER, Ui.Muted, 22.dp)
            Text(if (parent.isEmpty()) "Neuer Ordner" else "Neuer Unterordner", color = Ui.Muted, fontSize = 14.sp, lineHeight = 18.sp, maxLines = 2, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = 12.dp))
        }
    }

    /**
     * A notebook's touch: tap opens it (or picks it while picking), hold opens its menu, hold and
     * drag takes it (with the others picked) onto a folder, a tag or "pinned" in the sidebar.
     */
    @Composable
    private fun Modifier.notebookTouch(entry: Entry, menuKey: String, onToggle: () -> Unit): Modifier {
        val haptic = androidx.compose.ui.platform.LocalHapticFeedback.current
        var origin by remember { mutableStateOf(androidx.compose.ui.geometry.Offset.Zero) }
        // The gesture below keeps running across recompositions (keyed by the id only): it must
        // see the notebook and the picking as they are now, not as at its first touch (a tap
        // then ended picking, or put back a notebook just taken out).
        val e by androidx.compose.runtime.rememberUpdatedState(entry)
        val toggle by androidx.compose.runtime.rememberUpdatedState(onToggle)
        return this.onGloballyPositioned { origin = it.positionInRoot() }.pointerInput(entry.id) {
            awaitEachGesture {
                val down = awaitFirstDown(requireUnconsumed = false)
                val long = awaitLongPressOrCancellation(down.id)
                if (long == null) {
                    val up = currentEvent.changes.firstOrNull { it.id == down.id }
                    // Not when a button on the card (⋯) took the tap.
                    if (up != null && up.changedToUp() && (up.position - down.position).getDistance() < viewConfiguration.touchSlop) {
                        if (picked != null) toggle() else open(e.id)
                    }
                    return@awaitEachGesture
                }
                haptic.performHapticFeedback(androidx.compose.ui.hapticfeedback.HapticFeedbackType.LongPress)
                val start = origin + long.position
                val sel = picked
                val group = if (sel != null && e.id in sel) entries.orEmpty().filter { it.id in sel } else listOf(e)
                // Moved past the slop: the drag is the screen's from here on (Screen's pointerInput),
                // so it goes on when this card goes (a folder opened under it, sorted anew).
                while (true) {
                    val ch = awaitPointerEvent().changes.firstOrNull { it.id == long.id } ?: break
                    if (!ch.pressed) break
                    ch.consume()
                    val at = origin + ch.position
                    if ((at - start).getDistance() > viewConfiguration.touchSlop * 2) {
                        dragPointer = long.id; dragAt = at; dropOn = targets.entries.firstOrNull { it.value.contains(at) }?.key
                        // The hint takes the toast's place at the bottom (a new thing is done now).
                        dragging = group; menuFor = null; toast = null
                        return@awaitEachGesture
                    }
                }
                if (picked == null) menuFor = menuKey else toggle()
            }
        }
    }

    /** Dropped onto a target: into a folder (or none; a row, a tile, the way), a tag on, pinned; with "Rückgängig". */
    private fun dropTo(key: String, group: List<Entry>) {
        val folder = LibraryOrg.folderOf(key)
        when {
            folder != null -> moveTo(group, folder)
            key == "pin" -> group.filter { !it.pinned }.takeIf { it.isNotEmpty() }?.let { es ->
                val before = es.map { LibraryOrg.Was(it.id, it.folder, it.tags, it.pinned) }
                change(es.map { it.id }) { _, nb -> nb.setPinned(true) }
                toast = LibraryOrg.Toast("${LibraryOrg.about(es.map { it.title })} angeheftet", before)
            }
            key.startsWith("newfolder:") -> makeFolder(key.removePrefix("newfolder:"), group)
            key.startsWith("tag:") -> {
                val t = key.removePrefix("tag:")
                group.filter { e -> e.tags.none { it.equals(t, ignoreCase = true) } }.takeIf { it.isNotEmpty() }?.let { es ->
                    val before = es.map { LibraryOrg.Was(it.id, it.folder, it.tags, it.pinned) }
                    change(es.map { it.id }) { _, nb -> nb.setTags(nb.tags() + t) }
                    toast = LibraryOrg.Toast("${LibraryOrg.about(es.map { it.title })}: Tag „$t“", before)
                }
            }
        }
        picked?.let { picked = emptySet() }
    }

    /** Notebooks into folder [to] ("" = none) at once, said with "Rückgängig" ("„Analysis“ liegt in WS26"). */
    private fun moveTo(es: List<Entry>, to: String) {
        val moving = es.filter { it.folder != to }
        if (moving.isEmpty()) return
        val before = moving.map { LibraryOrg.Was(it.id, it.folder, it.tags, it.pinned) }
        change(moving.map { it.id }) { _, nb -> nb.setFolder(to) }
        toast = LibraryOrg.Toast(LibraryOrg.movedWords(LibraryOrg.about(moving.map { it.title }), moving.size > 1, to), before)
    }

    /** "Rückgängig": the notebooks get back their folder, tags and pin from before. */
    private fun undo(t: LibraryOrg.Toast) {
        val before = t.before ?: return
        toast = null
        change(before.map { it.id }) { id, nb -> before.firstOrNull { it.id == id }?.let { w -> nb.setFolder(w.folder); nb.setTags(w.tags); nb.setPinned(w.pinned) } }
    }

    /** A tag on all of [es] ([on]), or off; null: off when all carry it, else on for the ones without. */
    private fun flipTag(es: List<Entry>, tag: String, on: Boolean? = null) {
        val has = { e: Entry -> e.tags.any { it.equals(tag, ignoreCase = true) } }
        val add = on ?: !es.all(has)
        change(es.filter { has(it) != add }.map { it.id }) { _, nb ->
            nb.setTags(if (add) nb.tags() + tag else nb.tags().filterNot { it.equals(tag, ignoreCase = true) })
        }
    }

    /** A notebook as a row of the list: small cover, title, where and how big, tags, menu. */
    @Composable
    private fun NotebookRow(e: Entry, showFolder: Boolean) {
        val sel = picked
        val chosen = sel?.contains(e.id) == true
        fun toggle() { picked = LibraryOrg.toggled(picked, e.id) }
        Box {
            Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(if (chosen) Ui.Elevated else Ui.Surface)
                .then(if (chosen) Modifier.border(1.5.dp, Ui.Red, RoundedCornerShape(12.dp)) else Modifier)
                .notebookTouch(e, e.id) { toggle() }.padding(horizontal = 12.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                if (sel != null) Box(Modifier.padding(end = 12.dp).size(22.dp).clip(androidx.compose.foundation.shape.CircleShape).background(if (chosen) Ui.Red else Color.Transparent)
                    .border(1.5.dp, if (chosen) Ui.Red else Ui.Muted, androidx.compose.foundation.shape.CircleShape), contentAlignment = Alignment.Center) { if (chosen) GlyphIcon(Glyph.CHECK, Ui.OnAccent, 14.dp) }
                CoverArt(e.cover, e.title, e.id, Modifier.size(width = 40.dp, height = 52.dp))
                Column(Modifier.weight(1f).padding(start = 14.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        if (e.pinned) Box(Modifier.padding(end = 6.dp)) { GlyphIcon(Glyph.PIN, Ui.Muted, 14.dp) }
                        Text(e.title, color = Ui.Chalk, fontSize = 15.sp, fontFamily = Voice.titleFont, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f, fill = false))
                        SyncMark(e.id, Modifier.padding(start = 8.dp))
                    }
                    val meta = (if (showFolder && e.folder.isNotEmpty()) "${e.folder.replace("/", " › ")} · " else "") + "${e.sheets} ${if (e.sheets == 1) "Seite" else "Seiten"}" + if (e.modified > 0) " · ${age(e.modified)}" else ""
                    Text(Voice.cased(meta), color = Ui.Muted, fontSize = 12.sp, fontFamily = Voice.metaFont, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                e.tags.take(4).forEach { t ->
                    Row(Modifier.padding(start = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                        Box(Modifier.size(8.dp).clip(androidx.compose.foundation.shape.CircleShape).background(Color(LibraryOrg.tagColor(t))))
                        Text(t, color = Ui.Muted, fontSize = 12.sp, maxLines = 1, modifier = Modifier.padding(start = 5.dp).widthIn(max = 100.dp), overflow = TextOverflow.Ellipsis)
                    }
                }
                if (sel == null) Box(Modifier.padding(start = 10.dp).size(34.dp).clip(RoundedCornerShape(10.dp)).clickable(onClickLabel = "Menü") { menuFor = e.id }, contentAlignment = Alignment.Center) {
                    GlyphIcon(Glyph.MORE, Ui.Chalk, 18.dp)
                }
            }
            if (menuFor == e.id) CardMenu(e)
        }
    }

    @Composable
    private fun SearchBox(modifier: Modifier) {
        val st = Ui.theme.style
        val shape = RoundedCornerShape(minOf(st.button, 12f).dp)
        Row(modifier.clip(shape).background(if (st.fill == Fill.TONAL) Voice.tonal else Ui.Black).border(1.dp, Ui.Border, shape).padding(horizontal = 12.dp, vertical = 9.dp),
            verticalAlignment = Alignment.CenterVertically) {
            GlyphIcon(Glyph.SEARCH, Ui.Muted, 17.dp)
            Box(Modifier.weight(1f).padding(start = 8.dp)) {
                if (query.isEmpty()) Text("Suchen", color = Ui.Muted, fontSize = 14.sp, maxLines = 1, softWrap = false)
                BasicTextField(query, { query = it }, singleLine = true, textStyle = TextStyle(color = Ui.Chalk, fontSize = 14.sp), cursorBrush = SolidColor(Ui.Red), modifier = Modifier.fillMaxWidth())
            }
            if (query.isNotEmpty()) Box(Modifier.clip(RoundedCornerShape(6.dp)).clickable(onClickLabel = "Suche leeren") { query = "" }.padding(4.dp)) { GlyphIcon(Glyph.CLOSE, Ui.Muted, 14.dp) }
        }
    }

    /** A subfolder in the grid: tap opens it, hold its menu. */
    @OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
    @Composable
    private fun FolderTile(path: String, all: List<Entry>) {
        val n = all.count { it.folder == path || it.folder.startsWith("$path/") }
        var at by remember { mutableStateOf<androidx.compose.ui.geometry.Rect?>(null) }
        // 1.0: a dragged notebook goes in here too; held over it a moment, it opens.
        val key = "tile:$path"
        val over = dropOn == key
        val shape = RoundedCornerShape(Ui.theme.style.card.dp)
        androidx.compose.runtime.DisposableEffect(key) { onDispose { targets.remove(key) } }
        Row(Modifier.height(FOLDER_TILE_H.dp).onGloballyPositioned { at = it.boundsInRoot(); targets[key] = it.boundsInRoot() }.cardBox()
            .then(if (over) Modifier.background(Ui.Red.copy(alpha = 0.22f)).border(2.dp, Ui.Red, shape) else if (dragging != null) Modifier.border(1.dp, Ui.Muted.copy(alpha = 0.55f), shape) else Modifier)
            .combinedClickable(onLongClick = { menuAt = at; folderFor = path }) { place = LibraryOrg.Place.Folder(path) }.padding(horizontal = 16.dp, vertical = 18.dp),
            verticalAlignment = Alignment.CenterVertically) {
            GlyphIcon(Glyph.FOLDER, Ui.Chalk, 26.dp)
            Column(Modifier.padding(start = 12.dp)) {
                Text(LibraryOrg.name(path), color = Ui.Chalk, fontSize = 15.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(Voice.cased("$n ${if (n == 1) "Notizbuch" else "Notizbücher"}"), color = Ui.Muted, fontSize = 12.sp, fontFamily = Voice.metaFont)
            }
        }
    }

    /** Picking several notebooks: what to do with all of them. */
    @Composable
    private fun SelectBar(sel: Set<String>, list: List<Entry>, narrow: Boolean, modifier: Modifier) {
        val chosen = list.filter { it.id in sel }
        // Asked again whenever the picking changes (a "Wirklich?" left standing deleted what was picked later).
        var sure by remember(sel) { mutableStateOf(false) }
        // (Narrow: how many above the buttons.)
        Column(modifier.bar(24f).padding(horizontal = if (narrow) 8.dp else 14.dp, vertical = 8.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        val count = Voice.cased("${chosen.size} ausgewählt")
        if (narrow) Text(count, color = Ui.Chalk, fontSize = 13.sp, fontFamily = Voice.metaFont, modifier = Modifier.padding(bottom = 4.dp))
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(if (narrow) 0.dp else 6.dp)) {
            // The ones still there (one removed by sync meanwhile isn't counted).
            if (!narrow) Text(Voice.cased("${chosen.size} ausgewählt"), color = Ui.Chalk, fontSize = 13.sp, fontFamily = Voice.metaFont, modifier = Modifier.padding(end = 8.dp))
            val any = chosen.isNotEmpty()
            // 1.0: their small menus above the button (no windows).
            var moveAt by remember { mutableStateOf(androidx.compose.ui.geometry.Rect.Zero) }
            var tagsAt by remember { mutableStateOf(androidx.compose.ui.geometry.Rect.Zero) }
            BarBtn(Glyph.FOLDER, Ui.word("move", "Verschieben"), any, Modifier.onGloballyPositioned { moveAt = it.boundsInRoot() }) { barMenu = "move" to moveAt }
            BarBtn(Glyph.TAG, "Tags", any, Modifier.onGloballyPositioned { tagsAt = it.boundsInRoot() }) { barMenu = "tags" to tagsAt }
            val allPinned = any && chosen.all { it.pinned }
            BarBtn(Glyph.PIN, if (allPinned) Ui.word("unpin", "Lösen") else Ui.word("pin", "Anheften"), any) { change(chosen.map { it.id }) { _, nb -> nb.setPinned(!allPinned) } }
            BarBtn(Glyph.TRASH, if (sure) "Wirklich?" else Ui.word("delete", "Löschen"), any) {
                if (!sure) sure = true else { sure = false; trashAll(chosen); picked = emptySet() }
            }
            Box(Modifier.padding(horizontal = if (narrow) 2.dp else 6.dp).width(1.dp).height(22.dp).background(Ui.Border))
            BarBtn(Glyph.CLOSE, Ui.word("done", "Fertig"), true) { picked = null }
        }
        }
    }

    @Composable
    private fun BarBtn(g: Glyph, label: String, enabled: Boolean, modifier: Modifier = Modifier, onClick: () -> Unit) {
        Column(modifier.clip(RoundedCornerShape(12.dp)).clickable(enabled = enabled, onClick = onClick).padding(horizontal = 8.dp, vertical = 2.dp),
            horizontalAlignment = Alignment.CenterHorizontally) {
            GlyphIcon(g, if (enabled) Ui.Chalk else Ui.Muted.copy(alpha = 0.5f), 20.dp)
            Text(label, color = Ui.Muted, fontSize = 10.sp)
        }
    }

    /**
     * A notebook's menu (0.53.0, the small menus' shape): renaming, pinning, sharing and deleting
     * as icons on top; moving, tags, the cover; to the laptop when one is online; its file.
     */
    @Composable
    private fun CardMenu(e: Entry) {
        val close = { menuFor = null; sureTrash = false }
        // A smaller menu in its place (1.0: Verschieben, Tags and Cover are no windows any more; ".n0te-Datei").
        var sub by remember { mutableStateOf<String?>(null) }
        val density = androidx.compose.ui.platform.LocalDensity.current
        val corner = remember(density) { with(density) { CardCorner(8.dp.roundToPx(), 44.dp.roundToPx()) } }
        androidx.compose.ui.window.Popup(popupPositionProvider = corner, onDismissRequest = close, properties = androidx.compose.ui.window.PopupProperties(focusable = true)) {
            MenuPanel {
                val all = entries.orEmpty()
                when (sub) {
                    "file" -> {
                        MenuBack(".n0te-Datei") { sub = null }
                        MenuRow(Glyph.DOWN, "Exportieren …") { close(); exportFile(e) }
                        MenuRow(Glyph.SHARE, "Teilen …") { close(); shareFile(e) }
                        return@MenuPanel
                    }
                    "move" -> {
                        MoveMenu(LibraryOrg.tree(all.map { it.folder }.filter { it.isNotEmpty() }, extraFolders), listOf(e), { sub = null },
                            onPick = { close(); moveTo(listOf(e), it) }, onNew = { close(); makeFolder(it ?: (place as? LibraryOrg.Place.Folder)?.path ?: "", listOf(e)) })
                        return@MenuPanel
                    }
                    "tags" -> {
                        TagsMenu(tagsOf(all).map { it.first }, listOf(all.firstOrNull { it.id == e.id } ?: e), { sub = null },
                            onFlip = { flipTag(listOf(e), it) }, onNew = { flipTag(listOf(e), it, on = true) })
                        return@MenuPanel
                    }
                    "cover" -> {
                        CoverMenu(all.firstOrNull { it.id == e.id } ?: e, { sub = null }) { c -> change(listOf(e.id)) { _, nb -> nb.setCover(c) } }
                        return@MenuPanel
                    }
                }
                // Where it is (synced to every device, not yet on some, the cloud behind).
                syncStates[e.id]?.let { LibraryOrg.syncLine(it.verdict, it.behind, it.cloud) }?.let { MenuSection(it) }
                MenuIconRow(listOf(
                    MenuIcon(Glyph.PEN, Ui.word("rename", "Umbenennen")) { close(); renaming = e },
                    MenuIcon(Glyph.PIN, if (e.pinned) Ui.word("unpin", "Lösen") else Ui.word("pin", "Anheften"), selected = e.pinned) { close(); change(listOf(e.id)) { _, nb -> nb.setPinned(!e.pinned) } },
                    MenuIcon(Glyph.SHARE, Ui.word("share", "Teilen")) { close(); shareFile(e) },
                    MenuIcon(Glyph.TRASH, if (sureTrash) "Wirklich löschen?" else Ui.word("delete", "Löschen"), danger = true) { if (sureTrash) { close(); trash(e) } else sureTrash = true },
                ))
                MenuLine()
                MenuSub(Glyph.FOLDER, Ui.word("move", "Verschieben")) { sub = "move" }
                MenuSub(Glyph.TAG, "Tags", note = e.tags.size.takeIf { it > 0 }?.toString()) { sub = "tags" }
                MenuSub(Glyph.PICTURE, "Cover", note = CoverKinds.name(e.cover)) { sub = "cover" }
                if (SyncHub.laptop?.online == true) MenuRow(Glyph.LAPTOP, "An den Laptop") { close(); sendToLaptop(e) }
                MenuSub(Glyph.BOOK, ".n0te-Datei") { sub = "file" }
            }
        }
    }

    /** The "Auswählen" bar's Verschieben or Tags ([what]) for all picked, above its button [r]. */
    @Composable
    private fun BarMenu(what: String, r: androidx.compose.ui.geometry.Rect, list: List<Entry>) {
        val chosen = list.filter { picked?.contains(it.id) == true }
        val close = { barMenu = null }
        if (chosen.isEmpty()) { androidx.compose.runtime.SideEffect { barMenu = null }; return }
        val density = androidx.compose.ui.platform.LocalDensity.current
        val pos = remember(r, density) { AboveRect(r, with(density) { 8.dp.roundToPx() }) }
        androidx.compose.ui.window.Popup(popupPositionProvider = pos, onDismissRequest = close, properties = androidx.compose.ui.window.PopupProperties(focusable = true)) {
            MenuPanel {
                if (what == "move") MoveMenu(LibraryOrg.tree(list.map { it.folder }.filter { it.isNotEmpty() }, extraFolders), chosen, close,
                    onPick = { close(); moveTo(chosen, it); picked = null }, onNew = { close(); makeFolder(it ?: (place as? LibraryOrg.Place.Folder)?.path ?: "", chosen) })
                else TagsMenu(tagsOf(list).map { it.first }, chosen, close, onFlip = { flipTag(chosen, it) }, onNew = { flipTag(chosen, it, on = true) })
            }
        }
    }

    /**
     * A folder's menu (held in the sidebar or as a tile; 0.53.0 instead of a dialog): rename, a
     * folder inside, dissolve (what is in it goes one level up), delete (what is in it goes to
     * the trash); a new notebook in it.
     */
    @Composable
    private fun FolderMenu(path: String, list: List<Entry>) {
        var sure by remember(path) { mutableStateOf<String?>(null) }
        val close = { folderFor = null }
        val inside = list.filter { LibraryOrg.renamed(it.folder, path, path) != null }
        MenuAt(close) {
            MenuIconRow(listOf(
                MenuIcon(Glyph.PEN, Ui.word("rename", "Umbenennen")) { close(); folderRenaming = path },
                MenuIcon(Glyph.NEW_FOLDER, Ui.word("new_folder", "Neuer Ordner")) { makeFolder(path) },
                MenuIcon(Glyph.FOLDER, if (sure == "dissolve") "Wirklich auflösen?" else "Auflösen") {
                    if (sure != "dissolve") sure = "dissolve" else { close(); dissolveFolder(path, inside) }
                },
                MenuIcon(Glyph.TRASH, if (sure == "delete") "Wirklich löschen?" else Ui.word("delete", "Löschen"), danger = true) {
                    if (sure != "delete") sure = "delete" else { close(); deleteFolder(path, inside) }
                },
            ))
            MenuLine()
            MenuRow(Glyph.PLUS, "Neues Notizbuch hier") { close(); createIn = path }
        }
    }

    /** A tag's menu (held in the sidebar, 0.53.0): rename it everywhere, or take it off every notebook. */
    @Composable
    private fun TagMenu(tag: String, list: List<Entry>) {
        var sure by remember(tag) { mutableStateOf(false) }
        val close = { tagFor = null }
        MenuAt(close) {
            MenuIconRow(listOf(
                MenuIcon(Glyph.PEN, "Umbenennen") { close(); tagRenaming = tag },
                // Asks once more: one tap took it off every notebook.
                MenuIcon(Glyph.TRASH, if (sure) "Wirklich löschen?" else "Löschen", danger = true) {
                    if (!sure) sure = true
                    else {
                        close()
                        val with = list.filter { e -> e.tags.any { it.equals(tag, ignoreCase = true) } }
                        if ((place as? LibraryOrg.Place.Tag)?.name?.equals(tag, ignoreCase = true) == true) place = LibraryOrg.Place.All
                        change(with.map { it.id }) { _, nb -> nb.setTags(nb.tags().filterNot { it.equals(tag, ignoreCase = true) }) }
                    }
                },
            ))
        }
    }

    /** A small menu under the folder or tag held ([menuAt]); a tap beside it closes it. */
    @Composable
    private fun MenuAt(close: () -> Unit, content: @Composable androidx.compose.foundation.layout.ColumnScope.() -> Unit) {
        val r = menuAt ?: androidx.compose.ui.geometry.Rect(0f, 0f, 0f, 0f)
        androidx.compose.ui.window.Popup(popupPositionProvider = remember(r) { UnderRect(r) }, onDismissRequest = close, properties = androidx.compose.ui.window.PopupProperties(focusable = true)) {
            MenuPanel(content = content)
        }
    }

    /** "Auflösen": what is in folder [path] ([inside]) and the empty folders in it go one level up. */
    private fun dissolveFolder(path: String, inside: List<Entry>) {
        LibraryOrg.dissolvedFolders(extraFolders.toList(), path).let { extraFolders.clear(); extraFolders.addAll(it) }
        keepFolders()
        leaveFolder(path)
        change(inside.map { it.id }) { _, nb -> LibraryOrg.dissolved(nb.folder(), path)?.let { nb.setFolder(it) } }
        android.widget.Toast.makeText(this, "Ordner „${LibraryOrg.name(path)}“ aufgelöst", android.widget.Toast.LENGTH_SHORT).show()
    }

    /** "Löschen": folder [path] and the folders in it go; the notebooks in them ([inside]) to the trash. */
    private fun deleteFolder(path: String, inside: List<Entry>) {
        extraFolders.removeAll { it == path || it.startsWith("$path/") }
        keepFolders()
        leaveFolder(path)
        if (inside.isNotEmpty()) trashAll(inside)
        android.widget.Toast.makeText(this, "Ordner „${LibraryOrg.name(path)}“ gelöscht", android.widget.Toast.LENGTH_SHORT).show()
    }

    /** Shown folder [path] (or one in it) goes away: its parent is shown, else the start. */
    private fun leaveFolder(path: String) {
        if ((place as? LibraryOrg.Place.Folder)?.path?.let { it == path || it.startsWith("$path/") } == true)
            place = LibraryOrg.Place.Folder(LibraryOrg.parent(path)).takeIf { LibraryOrg.parent(path).isNotEmpty() } ?: LibraryOrg.Place.Home
    }

    /** A small dialog: heading, content, buttons at the bottom right. */
    @Composable
    private fun SmallDialog(title: String, onDismiss: () -> Unit, width: androidx.compose.ui.unit.Dp = 440.dp, content: @Composable () -> Unit) {
        Dialog(onDismissRequest = onDismiss) {
            N0teType {
                Column(Modifier.width(width).panel().padding(24.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                    Heading(title, 20.sp)
                    content()
                }
            }
        }
    }

    @Composable
    private fun RenameDialog(e: Entry) {
        var title by remember(e.id) { mutableStateOf(e.title) }
        val save = { renaming = null; change(listOf(e.id)) { _, nb -> nb.setTitle(title.trim().ifBlank { "Ohne Titel" }) } }
        SmallDialog(Ui.word("rename", "Umbenennen"), { renaming = null }) {
            Field(title, "Ohne Titel") { title = it }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                Btn("Abbrechen", BtnKind.QUIET) { renaming = null }
                Spacer(Modifier.width(8.dp))
                Btn("Speichern", BtnKind.PRIMARY) { save() }
            }
        }
    }

    /** Renaming a folder (from its menu): what is in it goes along. */
    @Composable
    private fun FolderDialog(path: String, list: List<Entry>) {
        var name by remember(path) { mutableStateOf(LibraryOrg.name(path)) }
        val inside = list.filter { LibraryOrg.renamed(it.folder, path, path) != null }
        SmallDialog("Ordner umbenennen", { folderRenaming = null }) {
            Field(name, "Name") { name = it.replace("/", " ") }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                Btn("Abbrechen", BtnKind.QUIET) { folderRenaming = null }
                Spacer(Modifier.width(8.dp))
                Btn(Ui.word("rename", "Umbenennen"), BtnKind.PRIMARY, enabled = name.isNotBlank() && name.trim() != LibraryOrg.name(path)) { folderRenaming = null; renameFolder(path, name, inside) }
            }
        }
    }

    /**
     * A new folder in [parent] ("" = at the top), made at once as "Neuer Ordner" ("Neuer Ordner 2"
     * when that is taken) and opened, its name ready to type over in the heading: it works
     * without a keyboard, and the name can wait. [into]: notebooks dropped on "Neuer Ordner".
     */
    private fun makeFolder(parent: String, into: List<Entry> = emptyList()) {
        val existing = LibraryOrg.allFolders(entries.orEmpty().map { it.folder }, extraFolders)
        val path = uniffi.n0te_ffi.freeFolderPath(existing, parent, Ui.word("new_folder", "Neuer Ordner"))
        if (into.isEmpty()) { if (path !in extraFolders) { extraFolders += path; keepFolders() } }
        else { moveTo(into, path); picked?.let { picked = emptySet() } }
        menuFor = null; folderFor = null; folderRenaming = null
        place = LibraryOrg.Place.Folder(path); query = ""
        folderNaming = path
    }

    /** Folder [path] gets the name [name]: what is in it ([inside]), empty folders in it and the place shown go along. */
    private fun renameFolder(path: String, name: String, inside: List<Entry> = entries.orEmpty().filter { LibraryOrg.renamed(it.folder, path, path) != null }) {
        // Nothing typed keeps the name (it isn't merged into its parent).
        val to = LibraryOrg.renamedTo(path, name) ?: return
        extraFolders.replaceAll { LibraryOrg.renamed(it, path, to) ?: it }
        keepFolders()
        (place as? LibraryOrg.Place.Folder)?.let { f -> LibraryOrg.renamed(f.path, path, to)?.let { place = LibraryOrg.Place.Folder(it) } }
        // From the notebook as it is now (the list may be older: a move on the laptop meanwhile).
        change(inside.map { it.id }) { _, nb -> LibraryOrg.renamed(nb.folder(), path, to)?.let { nb.setFolder(it) } }
    }

    /** The heading of a folder just made: its name, selected to type over; Enter or ✓ names it. */
    @Composable
    private fun FolderNameField(path: String) {
        val start = LibraryOrg.name(path)
        var value by remember(path) { mutableStateOf(androidx.compose.ui.text.input.TextFieldValue(start, androidx.compose.ui.text.TextRange(0, start.length))) }
        val focus = remember { androidx.compose.ui.focus.FocusRequester() }
        androidx.compose.runtime.LaunchedEffect(path) { runCatching { focus.requestFocus() } }
        fun done() { folderNaming = null; renameFolder(path, value.text) }
        Row(verticalAlignment = Alignment.CenterVertically) {
            androidx.compose.foundation.text.BasicTextField(
                value, { value = it.copy(text = it.text.replace("/", " ")) },
                textStyle = androidx.compose.ui.text.TextStyle(color = Ui.Chalk, fontSize = 30.sp, fontFamily = Voice.titleFont),
                cursorBrush = androidx.compose.ui.graphics.SolidColor(Ui.Red), singleLine = true,
                keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(imeAction = androidx.compose.ui.text.input.ImeAction.Done),
                keyboardActions = androidx.compose.foundation.text.KeyboardActions(onDone = { done() }),
                modifier = Modifier.focusRequester(focus).widthIn(min = 160.dp, max = 420.dp)
                    .border(1.dp, Ui.Border, RoundedCornerShape(10.dp)).padding(horizontal = 10.dp, vertical = 2.dp),
            )
            Spacer(Modifier.width(10.dp))
            SmallChoice(Ui.word("done", "Fertig"), true) { done() }
        }
    }

    /** "+ Ordner": the folder-with-plus icon and the word. */
    @Composable
    private fun NewFolderChip(words: Boolean, onClick: () -> Unit) {
        val st = Ui.theme.style
        Row(Modifier.clip(RoundedCornerShape(minOf(st.button, 10f).dp)).background(if (st.fill == Fill.TONAL) Voice.tonal else Ui.Elevated)
            .clickable(onClickLabel = "Neuer Ordner", onClick = onClick).padding(horizontal = 10.dp, vertical = if (words) 5.dp else 8.dp), verticalAlignment = Alignment.CenterVertically) {
            GlyphIcon(Glyph.NEW_FOLDER, Ui.Chalk, 16.dp)
            if (words) Text(Voice.cased("Ordner"), color = Ui.Chalk, fontSize = 12.sp, fontFamily = Voice.labelFont, letterSpacing = Voice.labelSpacing, maxLines = 1, softWrap = false, modifier = Modifier.padding(start = 6.dp))
        }
    }

    /** Renaming a tag (from its menu) on every notebook that has it. */
    @Composable
    private fun TagDialog(tag: String, list: List<Entry>) {
        var name by remember(tag) { mutableStateOf(tag) }
        val with = list.filter { e -> e.tags.any { it.equals(tag, ignoreCase = true) } }
        SmallDialog("Tag umbenennen", { tagRenaming = null }) {
            Field(name, "Name") { name = it }
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
                Btn("Abbrechen", BtnKind.QUIET) { tagRenaming = null }
                Spacer(Modifier.width(8.dp))
                Btn(Ui.word("rename", "Umbenennen"), BtnKind.PRIMARY, enabled = name.isNotBlank() && name.trim() != tag) {
                    val to = name.trim()
                    tagRenaming = null
                    if ((place as? LibraryOrg.Place.Tag)?.name?.equals(tag, ignoreCase = true) == true) place = LibraryOrg.Place.Tag(to)
                    change(with.map { it.id }) { _, nb -> nb.setTags(nb.tags().map { if (it.equals(tag, ignoreCase = true)) to else it }) }
                }
            }
        }
    }

    /** "● Laptop verbunden" once a laptop is paired. */
    @Composable
    private fun SyncChip(modifier: Modifier = Modifier) {
        val l = SyncHub.laptop ?: return
        val st = Ui.theme.style
        val shape = RoundedCornerShape(minOf(st.button, 12f).dp)
        Row(
            modifier.clip(shape).background(if (st.fill == Fill.TONAL) Voice.tonal else Ui.Surface)
                .then(if (Voice.line.alpha > 0f) Modifier.border(1.dp, Voice.line, shape) else Modifier)
                .clickable { startActivity(Intent(this@LibraryActivity, SettingsActivity::class.java)) }
                .padding(horizontal = 12.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(Modifier.size(8.dp).clip(androidx.compose.foundation.shape.CircleShape).background(if (l.online) Ui.Red else Ui.Muted))
            Text(Voice.cased(if (l.online) "Laptop verbunden" else "Laptop nicht erreichbar"), color = if (l.online) Ui.Chalk else Ui.Muted,
                fontSize = if (Voice.mono) 11.sp else 13.sp, fontFamily = Voice.metaFont, letterSpacing = Voice.labelSpacing, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = 8.dp))
        }
    }

    @Composable
    private fun IconBtn(g: Glyph, label: String? = null, onClick: () -> Unit) {
        val st = Ui.theme.style
        val shape = RoundedCornerShape(minOf(st.button, 21f).dp)
        Box(
            Modifier.size(42.dp).clip(shape).background(if (st.fill == Fill.TONAL) Voice.tonal else Color.Transparent)
                .then(if (Voice.line.alpha > 0f) Modifier.border(1.dp, if (st.fill == Fill.RULE) Ui.Chalk.copy(alpha = 0.5f) else Ui.Border, shape) else Modifier)
                .clickable(onClickLabel = label, onClick = onClick),
            contentAlignment = Alignment.Center,
        ) { GlyphIcon(g, Ui.Chalk, 20.dp) }
    }

    /**
     * A notebook: its cover, title, size and age, its tags. Tap opens, hold (or ⋯) opens its
     * menu; while picking several, a tap picks it.
     */
    @OptIn(androidx.compose.foundation.ExperimentalFoundationApi::class)
    @Composable
    private fun Card(e: Entry, showFolder: Boolean, small: Boolean = false) {
        val st = Ui.theme.style
        // The small cards (opened lately) show notebooks that are also listed: a menu of its own each.
        val menuKey = if (small) "recent:${e.id}" else e.id
        val sel = picked
        val chosen = sel?.contains(e.id) == true
        fun toggle() { picked = LibraryOrg.toggled(picked, e.id) }
        Box {
            Column(Modifier.cardBox().then(if (chosen) Modifier.border(2.dp, Ui.Red, RoundedCornerShape(minOf(st.card, 18f).dp)) else Modifier)
                .notebookTouch(e, menuKey) { toggle() }.padding(if (small) 9.dp else 12.dp)) {
                Box {
                    CoverArt(e.cover, e.title, e.id, Modifier.fillMaxWidth().aspectRatio(0.78f))
                    if (sel != null) {
                        Box(Modifier.align(Alignment.TopStart).padding(6.dp).size(28.dp).clip(androidx.compose.foundation.shape.CircleShape)
                            .background(if (chosen) Ui.Red else Ui.Bar).border(1.5.dp, if (chosen) Ui.Red else Ui.Chalk.copy(alpha = 0.6f), androidx.compose.foundation.shape.CircleShape),
                            contentAlignment = Alignment.Center) { if (chosen) GlyphIcon(Glyph.CHECK, Ui.OnAccent, 16.dp) }
                    } else {
                        if (e.pinned) Box(Modifier.align(Alignment.TopStart).padding(6.dp).size(28.dp).clip(RoundedCornerShape(minOf(st.button, 14f).dp)).background(Ui.Bar), contentAlignment = Alignment.Center) {
                            GlyphIcon(Glyph.PIN, Ui.Chalk, 16.dp)
                        }
                        Box(Modifier.align(Alignment.TopEnd).padding(6.dp).size(32.dp).clip(RoundedCornerShape(minOf(st.button, 16f).dp)).background(Ui.Bar).clickable { menuFor = menuKey },
                            contentAlignment = Alignment.Center) { GlyphIcon(Glyph.MORE, Ui.Chalk, 18.dp) }
                    }
                }
                Spacer(Modifier.height(10.dp))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(e.title, color = Ui.Chalk, fontSize = if (small) 13.sp else 15.sp, fontFamily = Voice.titleFont, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f, fill = false))
                    SyncMark(e.id, Modifier.padding(start = 6.dp))
                }
                // Someone else's notebook (joined as a guest): whose, and read-only if so.
                val host = SyncHub.joinedRole(e.id)
                val meta = if (host != null) "Gast bei ${host.ownerName}" + if (host.role == uniffi.n0te_ffi.FfiRole.READ) " · nur lesen" else ""
                    else (if (showFolder && e.folder.isNotEmpty()) "${LibraryOrg.name(e.folder)} · " else "") +
                        "${e.sheets} ${if (e.sheets == 1) "Seite" else "Seiten"}" + if (e.modified > 0) " · ${age(e.modified)}" else ""
                Text(Voice.cased(meta), color = Ui.Muted, fontSize = if (Voice.mono) 11.sp else 12.sp, fontFamily = Voice.metaFont, letterSpacing = Voice.labelSpacing, maxLines = 1, overflow = TextOverflow.Ellipsis)
                if (e.tags.isNotEmpty() && !small) Row(Modifier.padding(top = 6.dp), horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                    e.tags.take(3).forEach { t ->
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Box(Modifier.size(7.dp).clip(androidx.compose.foundation.shape.CircleShape).background(Color(LibraryOrg.tagColor(t))))
                            Text(t, color = Ui.Muted, fontSize = 11.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = 4.dp).widthIn(max = 70.dp))
                        }
                    }
                    if (e.tags.size > 3) Text("+${e.tags.size - 3}", color = Ui.Muted, fontSize = 11.sp)
                }
            }
            if (menuFor == menuKey) CardMenu(e)
        }
    }

    private fun age(ms: Long): String = timeAgo(ms)

    /** A notebook's sync mark (see LibraryOrg.syncMark): on every device, on its way, or not there yet; nothing without other devices. */
    @Composable
    private fun SyncMark(id: String, modifier: Modifier = Modifier) {
        val mark = syncStates[id]?.let { LibraryOrg.syncMark(it.verdict) } ?: return
        Box(modifier) { GlyphIcon(mark.glyph, if (mark.accent) Ui.Red else Ui.Muted, 15.dp) }
    }

    /** At the top of the start screen: an update being downloaded, ready to install, installing. */
    @Composable
    private fun UpdateButton() {
        when (val st = Updater.state) {
            is Updater.State.Ready -> {
                Btn("Update ${st.release.version} installieren", BtnKind.PRIMARY) { Updater.install(this) }
                Spacer(Modifier.width(10.dp))
            }
            is Updater.State.Downloading -> {
                val pct = if (st.total > 0) " ${(st.done * 100 / st.total).toInt()} %" else ""
                Text(Voice.cased("Update ${st.release.version} lädt …$pct"), color = Ui.Muted, fontSize = 12.sp, fontFamily = Voice.metaFont)
                Spacer(Modifier.width(14.dp))
            }
            is Updater.State.Installing -> {
                Text(Voice.cased("Update wird installiert …"), color = Ui.Muted, fontSize = 12.sp, fontFamily = Voice.metaFont)
                Spacer(Modifier.width(14.dp))
            }
            else -> {}
        }
    }

    /** A new version is downloaded: install now (Android confirms) or later (the button stays). */
    @Composable
    private fun UpdateDialog(r: Updater.Release) {
        val later = { Updater.asked = r.version }
        Dialog(onDismissRequest = later) {
            N0teType {
                Column(Modifier.width(520.dp).panel().padding(26.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Caption("Update bereit")
                    Heading("n0te ${r.version}", 24.sp)
                    // The notes scroll however long they are; the buttons always stay in view.
                    Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text("Installiert ist ${Updater.current(this@LibraryActivity)}. Die neue Version ist heruntergeladen und kann gleich installiert werden; n0te startet danach neu.",
                            color = Ui.Muted, fontSize = 14.sp)
                        for ((head, items) in Updater.noteSections(r.notes)) {
                            if (head.isNotEmpty()) Caption(head, Modifier.padding(top = 6.dp))
                            items.forEach { ChangeItem(it) }
                        }
                    }
                    Row(Modifier.fillMaxWidth().padding(top = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                        Btn("Später", BtnKind.QUIET) { later() }
                        Spacer(Modifier.weight(1f))
                        Btn("Update installieren", BtnKind.PRIMARY) { Updater.asked = r.version; Updater.install(this@LibraryActivity) }
                    }
                }
            }
        }
    }

    /** What's new in this version (once after an install or update); all of it in the settings. */
    @Composable
    private fun NewsDialog(e: Changelog.Entry) {
        val close = { Changelog.markSeen(this); news = null }
        Dialog(onDismissRequest = close) {
            N0teType {
                Column(Modifier.width(520.dp).panel().padding(26.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                    Caption("Neu in Version ${e.version}")
                    Heading(e.title, 24.sp)
                    // A long list scrolls; the buttons always stay in view.
                    Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        e.items.forEach { ChangeItem(it) }
                    }
                    Row(Modifier.fillMaxWidth().padding(top = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                        Btn("Alle Neuigkeiten", BtnKind.QUIET) {
                            close()
                            startActivity(Intent(this@LibraryActivity, SettingsActivity::class.java).putExtra(SettingsActivity.EXTRA_SECTION, "news"))
                        }
                        Spacer(Modifier.weight(1f))
                        Btn("Los geht's", BtnKind.PRIMARY) { close() }
                    }
                }
            }
        }
    }


    @OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
    @Composable
    private fun EmptyState(onCreate: () -> Unit) {
        Column(Modifier.widthIn(max = 620.dp).group().padding(28.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Heading("Noch leer", 24.sp)
            Text("Ein Notizbuch pro Fach, das ganze Semester darin. Oder eine PDF importieren, zum Beispiel Vorlesungsfolien.", color = Ui.Muted, fontSize = 14.sp)
            androidx.compose.foundation.layout.FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Btn("+ " + Ui.word("new_notebook", "Neues Notizbuch"), BtnKind.PRIMARY, onClick = onCreate)
                Btn("PDF importieren") { pickFile.launch(arrayOf("application/pdf", "application/octet-stream", "*/*")) }
            }
        }
    }

    /** "Neues Notizbuch" (1.0: on its desk, then opened; NewNotebook.kt) for [folder]. */
    @Composable
    private fun NewDialog(folder: String, list: List<Entry>, close: () -> Unit) {
        NewNotebookDialog(folder, LibraryOrg.tree(list.map { it.folder }.filter { it.isNotEmpty() }, extraFolders),
            list.sortedByDescending { it.modified }.map { it.folder }, tagsOf(list).map { it.first },
            onMakeFolder = { path -> if (path !in extraFolders) { extraFolders += path; keepFolders() } }, onDismiss = close) { n -> close(); create(n) }
    }
}

/** Hands a file to n0bridge's share target (it sends it to the laptop); any app if n0bridge is missing. */
fun shareToN0bridge(ctx: android.content.Context, f: java.io.File, mime: String) {
    val uri = androidx.core.content.FileProvider.getUriForFile(ctx, "${ctx.packageName}.files", f)
    val send = Intent(Intent.ACTION_SEND).setType(mime).putExtra(Intent.EXTRA_STREAM, uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    runCatching { ctx.startActivity(Intent(send).setPackage("dev.n0bridge.app")) }
        .onFailure { ctx.startActivity(Intent.createChooser(send, f.name)) }
}

/** A card's menu: its top right corner [dx] in from the card's and [dy] down, kept inside the window. */
private class CardCorner(private val dx: Int, private val dy: Int) : androidx.compose.ui.window.PopupPositionProvider {
    override fun calculatePosition(anchorBounds: androidx.compose.ui.unit.IntRect, windowSize: androidx.compose.ui.unit.IntSize,
        layoutDirection: androidx.compose.ui.unit.LayoutDirection, popupContentSize: androidx.compose.ui.unit.IntSize): androidx.compose.ui.unit.IntOffset {
        val x = (anchorBounds.right - dx - popupContentSize.width).coerceIn(0, maxOf(0, windowSize.width - popupContentSize.width))
        val y = (anchorBounds.top + dy).coerceIn(0, maxOf(0, windowSize.height - popupContentSize.height))
        return androidx.compose.ui.unit.IntOffset(x, y)
    }
}

/** A menu under [r] (a row or tile held, in the window), above it when there is no room below. */
private class UnderRect(private val r: androidx.compose.ui.geometry.Rect) : androidx.compose.ui.window.PopupPositionProvider {
    override fun calculatePosition(anchorBounds: androidx.compose.ui.unit.IntRect, windowSize: androidx.compose.ui.unit.IntSize,
        layoutDirection: androidx.compose.ui.unit.LayoutDirection, popupContentSize: androidx.compose.ui.unit.IntSize): androidx.compose.ui.unit.IntOffset {
        val x = (anchorBounds.left + r.left.toInt()).coerceIn(0, maxOf(0, windowSize.width - popupContentSize.width))
        val below = anchorBounds.top + r.bottom.toInt()
        val y = if (below + popupContentSize.height <= windowSize.height) below else anchorBounds.top + r.top.toInt() - popupContentSize.height
        return androidx.compose.ui.unit.IntOffset(x, y.coerceIn(0, maxOf(0, windowSize.height - popupContentSize.height)))
    }
}
