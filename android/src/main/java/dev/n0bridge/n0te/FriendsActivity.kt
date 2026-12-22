package dev.n0bridge.n0te

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.provider.OpenableColumns
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.ui.Modifier
import androidx.core.content.FileProvider
import uniffi.n0te_ffi.FriendFile
import uniffi.n0te_ffi.FriendFileState
import java.io.File

/**
 * The friends screens' ways out to Android: scanning, sharing, files, opening notebooks. Made in
 * the activity's onCreate (it registers for results).
 */
open class AndroidFriendsHost(private val a: ComponentActivity) : FriendsHost {
    private var picked: ((FriendFile) -> Unit)? = null
    private var saving: File? = null
    private val pick = a.registerForActivityResult(ActivityResultContracts.OpenDocument()) { uri -> val then = picked; picked = null; if (uri != null && then != null) take(uri, then) }
    private val save = a.registerForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream")) { uri ->
        val f = saving; saving = null
        if (uri != null && f != null) N0te.aside("friends-save", { a.contentResolver.openOutputStream(uri, "wt")?.use { out -> f.inputStream().use { it.copyTo(out) } } ?: error("nicht beschreibbar") }) { r ->
            Friends.toast(if (r.isSuccess) "Gesichert" else "Sichern ging nicht: ${r.exceptionOrNull()?.message}")
        }
    }

    override fun scan(got: (String) -> Unit) {
        runCatching {
            com.google.mlkit.vision.codescanner.GmsBarcodeScanning.getClient(a).startScan()
                .addOnSuccessListener { b -> b.rawValue?.trim()?.let(got) }
                .addOnFailureListener { e -> Friends.toast("QR-Scanner: ${e.message}") }
        }.onFailure { Friends.toast("QR-Scanner: ${it.message}") }
    }

    override fun shareText(text: String) { a.startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, text), "Link schicken")) }
    override fun copyText(text: String) { a.getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("n0te", text)) }
    override fun clipboard(): String = runCatching { a.getSystemService(ClipboardManager::class.java).primaryClip?.getItemAt(0)?.coerceToText(a)?.toString() }.getOrNull().orEmpty().take(4_000)

    override fun pickFile(got: (FriendFile) -> Unit) { picked = got; runCatching { pick.launch(arrayOf("*/*")) }.onFailure { picked = null; Friends.toast("Keine Dateiauswahl gefunden") } }

    /** Copies what was picked here (its provider may be gone when it is sent). */
    private fun take(uri: Uri, got: (FriendFile) -> Unit) = N0te.aside("friends-file", {
        val name = FriendsLogic.safeName(a.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c -> if (c.moveToFirst()) c.getString(0) else null } ?: "Datei")
        val f = File(outbox(), name)
        a.contentResolver.openInputStream(uri)?.use { i -> f.outputStream().use { i.copyTo(it) } } ?: error("Datei ist nicht lesbar")
        given(f, FriendsLogic.kindOf(name, a.contentResolver.getType(uri)), 0)
    }) { r -> r.onSuccess(got).onFailure { Friends.toast(it.message ?: "Datei ist nicht lesbar") } }

    /** A folder of its own for each file, so that two of one name don't meet; old ones go. */
    fun outbox(): File {
        val root = File(a.cacheDir, "share/friends").apply { mkdirs() }
        root.listFiles()?.filter { System.currentTimeMillis() - it.lastModified() > 86_400_000 }?.forEach { it.deleteRecursively() }
        return File(root, "o${System.nanoTime()}").apply { mkdirs() }
    }
    fun given(f: File, what: String, pages: Int) = FriendFile("", f.name, f.length().toULong(), what, pages.toUInt(), FriendFileState.HERE, f.length().toULong(), f.path)

    /** A copy of a friend's file under its name, where other apps may read it. */
    private fun copyOut(f: FriendFile, got: (File) -> Unit) = N0te.aside("friends-open", {
        File(outbox(), FriendsLogic.safeName(f.name)).also { to -> File(f.path).copyTo(to, overwrite = true) }
    }) { r -> r.onSuccess(got).onFailure { Friends.toast("Die Datei ist nicht mehr da") } }
    private fun uriOf(f: File) = FileProvider.getUriForFile(a, "${a.packageName}.files", f)

    override fun openFile(f: FriendFile) = copyOut(f) { c ->
        val mime = android.webkit.MimeTypeMap.getSingleton().getMimeTypeFromExtension(c.extension.lowercase()) ?: "application/octet-stream"
        val i = Intent(Intent.ACTION_VIEW).setDataAndType(uriOf(c), mime).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        runCatching { a.startActivity(Intent.createChooser(i, c.name)) }.onFailure { Friends.toast("Keine App dafür gefunden") }
    }
    override fun saveFile(f: FriendFile) { saving = File(f.path); runCatching { save.launch(FriendsLogic.safeName(f.name)) }.onFailure { saving = null; Friends.toast("Sichern ging nicht") } }
    override fun intoLibrary(f: FriendFile) = copyOut(f) { c ->
        if (f.what == "pdf") a.startActivity(Intent(a, ShareActivity::class.java).setAction(Intent.ACTION_VIEW).setDataAndType(uriOf(c), "application/pdf").addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
        else N0te.background({ N0te.library.importBundle(c.path) }) { r ->
            r.onSuccess { Friends.toast("In der Bibliothek"); openNotebook(it) }.onFailure { Friends.toast("Das ging nicht: ${it.message}") }
        }
    }

    override fun openNotebook(notebook: String, sheet: String, at: List<Float>): Boolean {
        if (!File(N0te.root, "notebooks/$notebook").isDirectory) return false
        FriendsSpot.next = if (at.size >= 2) FriendsSpot(notebook, sheet, at[0], at[1]) else null
        a.startActivity(Intent(a, NotebookActivity::class.java).putExtra(NotebookActivity.EXTRA_ID, notebook).apply { if (sheet.isNotEmpty()) putExtra(NotebookActivity.EXTRA_SHEET, sheet) })
        return true
    }

    override fun join(link: String, done: () -> Unit) {
        val e = SyncHub.engine ?: return done()
        N0te.aside("n0te-join", {
            val id = e.joinWith(link, null)
            val until = System.currentTimeMillis() + 45_000
            var here = false
            while (!here && System.currentTimeMillis() < until) {
                here = runCatching { N0te.library.loadNotebook(id).use { it.sheetCount() > 0u } }.getOrDefault(false)
                if (!here) Thread.sleep(400)
            }
            id to here
        }) { r ->
            SyncHub.refreshGuests(); Friends.refresh(); done()
            r.onSuccess { (id, here) -> if (here) { if (!a.isFinishing) openNotebook(id) } else Friends.toast("Angenommen. Das Notizbuch kommt, sobald ihr verbunden seid.") }
                .onFailure { Friends.toast(Friends.messageOf(it)) }
        }
    }
}

/** A spot to light up once its notebook is open (a jump from a conversation). */
class FriendsSpot(val notebook: String, val sheet: String, val x: Float, val y: Float) {
    companion object { var next: FriendsSpot? = null }
}

/** "Freunde": the list, conversations, adding, groups (FriendsUi.kt) as a screen of their own. */
class FriendsActivity : ComponentActivity() {
    companion object {
        const val EXTRA_CHAT = "friends_chat"
        const val EXTRA_PERSON = "friends_person"
        const val EXTRA_PAGE = "friends_page"
    }

    private lateinit var nav: FriendsNav
    private lateinit var host: AndroidFriendsHost
    private var themeId = ""

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        themeId = Ui.theme.id
        Themes.applyWindow(this)
        if (!Friends.shipped) return finish()
        host = AndroidFriendsHost(this)
        nav = FriendsNav(start(intent)) { finish() }
        Friends.refresh()
        setContent {
            N0teType {
                BackHandler { nav.back() }
                Backdrop()
                Box(Modifier.fillMaxSize().ground().statusBarsPadding().navigationBarsPadding().imePadding()) { FriendsFrame(nav, host) }
            }
        }
    }

    private fun start(i: Intent): List<FriendsPage> {
        val chat = i.getStringExtra(EXTRA_CHAT).orEmpty()
        val person = i.getStringExtra(EXTRA_PERSON).orEmpty()
        return when {
            chat.isNotEmpty() -> listOf(FriendsPage.Talk(chat))
            person.isNotEmpty() -> listOf(FriendsPage.Compare(person))
            else -> when (i.getStringExtra(EXTRA_PAGE)) { "add" -> listOf(FriendsPage.Add); "me" -> listOf(FriendsPage.Me); "ways" -> listOf(FriendsPage.Ways); "safe" -> listOf(FriendsPage.Safe); else -> emptyList() }
        }
    }

    override fun onNewIntent(intent: Intent) { super.onNewIntent(intent); start(intent).firstOrNull()?.let { nav.open(it) } }
    override fun onResume() { super.onResume(); if (Ui.theme.id != themeId) recreate() else Friends.refresh() }
}
