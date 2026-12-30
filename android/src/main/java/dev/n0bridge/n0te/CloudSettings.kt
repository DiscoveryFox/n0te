package dev.n0bridge.n0te

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.Executors

/**
 * Settings › Cloud & Backup: Google Drive and OneDrive (sign in once, in the browser; the
 * account and key also reach the laptop and other paired devices), the recovery code, per account
 * sync, backups (how often, how long), PDFs too, protection; the backups of all devices with
 * every way of restoring. The cloud itself runs in the sync engine (n0te-cloud, Rust); this only
 * sends it commands (`cloudCommand`, JSON in and out), off the main thread.
 */
object CloudUi {
    var status by mutableStateOf<JSONObject?>(null)
    var error by mutableStateOf<String?>(null)
    var backups by mutableStateOf<Pair<String, List<JSONObject>>?>(null)
    var loadingBackups by mutableStateOf(false)
    var openBackup by mutableStateOf<String?>(null)
    var shownCode by mutableStateOf<Pair<String, String>?>(null)
    var code by mutableStateOf("")
    var confirm by mutableStateOf<Confirm?>(null)
    /** Switching protection on, before anything happens: the account, and whether "Ich habe verstanden …" is ticked. */
    var consent by mutableStateOf<String?>(null)
    var consentTicked by mutableStateOf(false)

    /** A step that needs a second tap: what is asked, the button, whether it is dangerous, what it does. */
    class Confirm(val question: String, val yes: String, val danger: Boolean, val args: List<String>, val done: (JSONObject) -> Unit = { refresh() })

    // Providers can take a while (listing backups reads them): never on the main thread, and
    // not on the library's I/O thread either.
    private val pool = Executors.newCachedThreadPool { r -> Thread(r, "n0te-cloud-ui") }

    fun run(args: List<String>, done: (JSONObject) -> Unit = { refresh() }) = ask(args) { r ->
        r.onSuccess(done).onFailure { error = words(it); refresh() }
    }

    /** Sends a command; [done] gets the answer or what went wrong (main thread). */
    fun ask(args: List<String>, done: (Result<JSONObject>) -> Unit) {
        val e = SyncHub.engine ?: return done(Result.failure(IllegalStateException("Der Sync startet gerade …")))
        pool.execute {
            // By hand: with the settings as they are this moment.
            if (args[0] == "backup-now" || args[0] == "sync-now") AppConfig.send(e)
            val r = runCatching { JSONObject(e.cloudCommand(args)) }
            if (args[0] == "set" || args[0] == "set-global") AppConfig.soon()
            N0te.main.post { done(r) }
        }
    }

    fun words(e: Throwable): String = e.message?.substringAfter("msg=")?.trimEnd(')') ?: "Fehlgeschlagen"

    fun refresh() {
        val e = SyncHub.engine ?: return
        pool.execute {
            val r = runCatching { JSONObject(e.cloudCommand(listOf("status"))) }
            N0te.main.post { r.onSuccess { status = it } }
        }
    }

    fun loadBackups(id: String) {
        loadingBackups = true
        openBackup = null
        backups = id to emptyList()
        run(listOf("backups", id)) { o ->
            loadingBackups = false
            val list = o.optJSONArray("backups") ?: JSONArray()
            backups = id to (0 until list.length()).map { list.getJSONObject(it) }
        }
    }
}

/** The recovery code, offered once after signing in to a cloud (here, or in the library). Off stays off. */
object CodeOffer {
    const val TITLE = "Cloud mit einem Wiederherstellungscode schützen?"
    const val TEXT = "Im Moment kann deine Notizen lesen, wer Zugang zu deinem Cloud-Konto hat, auch der Anbieter. Mit Wiederherstellungscode können es nur noch deine Geräte. Den Code musst du gut aufheben: Ohne ihn und ohne deine Geräte sind die Cloud-Daten verloren. Du kannst ihn auch später einschalten: Einstellungen › Cloud & Backup."

    /** The account it is offered for now (null: none). */
    fun account(status: JSONObject?): String? = status?.optJSONArray("accounts")?.let { l -> (0 until l.length()).map { l.getJSONObject(it) }.firstOrNull { it.optBoolean("suggest_code") }?.optString("id") }
    fun later(id: String) = CloudUi.run(listOf("code-later", id))
    fun take(id: String) { later(id); CloudUi.consent = id; CloudUi.consentTicked = false }
}

/** n0te://cloud-done: the browser comes back after signing in; back to the settings. */
class CloudDoneActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        Diag.log("cloud", "Zurück von der Anmeldung: ${intent?.data}")
        // Signed in at the first start: back to its question.
        startActivity((if (Welcome.needed()) Intent(this, LibraryActivity::class.java) else Intent(this, SettingsActivity::class.java).putExtra(SettingsActivity.EXTRA_SECTION, "cloud")).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_REORDER_TO_FRONT))
        CloudUi.refresh()
        finish()
    }
}

internal fun sizeText(b: Long) = size(b)

private fun size(b: Long): String = when {
    b >= 1_000_000_000 -> "%.1f GB".format(b / 1e9)
    b >= 1_000_000 -> "%.1f MB".format(b / 1e6)
    else -> "%.0f KB".format(maxOf(1.0, b / 1e3))
}

internal fun whenText(t: Long): String = if (t == 0L) "noch nie" else java.text.SimpleDateFormat("dd.MM.yyyy HH:mm", java.util.Locale.GERMANY).format(java.util.Date(t * 1000))

@Composable
private fun CloudCard(title: String, sub: String? = null, content: @Composable () -> Unit) {
    // 1.0: a settings card (SettingRows.kt): its caption, the box; the sentence under the caption.
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(9.dp)) {
        CardTitle(title, Modifier.padding(start = 4.dp))
        if (sub != null) Text(sub, color = Ui.Muted, fontSize = 13.sp, lineHeight = 18.sp, modifier = Modifier.padding(start = 4.dp))
        Column(Modifier.fillMaxWidth().settingsBox().padding(vertical = 4.dp)) { content() }
    }
}

/** A switch row; what it does shows on the right when its name is tapped (under it when narrow). */
@Composable
private fun Toggle(title: String, sub: String?, value: Boolean, onClick: () -> Unit) {
    val toggle = { Diag.log("ui", "Schalter „$title“ → ${!value}"); onClick() }
    val picked = SettingsPick.key == "adhoc:$title"
    SettingRow(title, picked, onPick = if (sub == null) toggle else ({ SettingsPick.pick(title, sub) })) { RowSwitch(value) { toggle() } }
    if (picked && SettingsPick.inline && sub != null) Column(Modifier.fillMaxWidth().background(Rows.picked).padding(start = Rows.SIDE, end = Rows.SIDE, bottom = 16.dp)) { WhyBody(title, sub) }
}

/** A choice of a few as a selection row (1.0: the field at the right line). */
@Composable
private fun ChoiceRow(title: String, items: List<Triple<String, Boolean, () -> Unit>>) {
    SettingRow(title) {
        RowSelect(items.map { it.first to it.first }, items.firstOrNull { it.second }?.first ?: "") { label -> items.firstOrNull { it.first == label }?.third?.invoke() }
    }
}

@Composable
private fun Note(t: String, red: Boolean = false) = Text(t, color = if (red) Ui.Red else Ui.Muted, fontSize = 12.sp, modifier = Modifier.padding(horizontal = 16.dp, vertical = 3.dp))

/** The whole section. */
@Composable
fun CloudSection(activity: Activity) {
    val s = CloudUi.status
    if (s == null) {
        CloudCard("Cloud & Backup") { Note(CloudUi.error ?: if (SyncHub.engine == null) "Der Sync startet gerade …" else "Lädt …") }
        return
    }
    CloudUi.confirm?.let { c ->
        CloudCard("Bitte bestätigen") {
            Text(c.question, color = Ui.Chalk, fontSize = 14.sp, modifier = Modifier.padding(horizontal = 16.dp, vertical = 6.dp))
            Row(Modifier.padding(horizontal = 16.dp, vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Btn(c.yes, if (c.danger) BtnKind.DANGER else BtnKind.PRIMARY) { CloudUi.confirm = null; CloudUi.run(c.args, c.done) }
                Btn("Abbrechen", BtnKind.QUIET) { CloudUi.confirm = null }
            }
        }
    }
    val accounts = s.optJSONArray("accounts") ?: JSONArray()
    for (i in 0 until accounts.length()) Account(activity, accounts.getJSONObject(i))
    CloudUi.backups?.let { (id, list) -> Backups(activity, id, list) }
    Connect(activity, s, accounts.length() == 0)
    General(s)
}

@Composable
private fun Account(activity: Activity, a: JSONObject) {
    val id = a.optString("id")
    val kind = a.optString("kind")
    val state = a.optString("state")
    val label = a.optString("label")
    val title = "${a.optString("provider")} · $label"
    CloudCard(title) {
        Row(Modifier.padding(horizontal = 16.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(if (state == "ok") "●" else "○", color = if (state in listOf("ok", "error", "login", "locked", "replaced")) Ui.Red else Ui.Chalk, fontSize = 14.sp)
            Text(
                when (state) {
                    "ok" -> "verbunden"; "busy" -> a.optString("busy"); "error" -> "Fehler"; "locked" -> "gesperrt"; "login" -> "Anmeldung nötig"; "replaced" -> "ersetzt"; else -> "verbindet …"
                },
                color = Ui.Muted, fontSize = 13.sp, modifier = Modifier.padding(start = 8.dp)
            )
        }
        a.optString("message").takeIf { it.isNotEmpty() }?.let { Note(it, red = state in listOf("error", "login", "locked", "replaced")) }
        val facts = buildList {
            a.optJSONObject("quota")?.let { q -> val total = q.optLong("total"); add(if (total > 0) "${size(q.optLong("used"))} von ${size(total)} belegt" else "${size(q.optLong("used"))} belegt") }
            if (a.optBoolean("sync")) add("abgeglichen: ${whenText(a.optLong("last_pull"))}")
            if (a.optBoolean("backup")) add("letztes Backup: ${whenText(a.optLong("last_backup"))}")
            if (a.optLong("config_at") > 0) add(if (a.optLong("last_push") >= a.optLong("config_at")) "Einstellungen gesichert" else "Einstellungen: noch nicht hochgeladen")
            if (a.optBoolean("whole") && (a.optBoolean("sync") || a.optBoolean("backup"))) add(if (a.optLong("last_whole") > 0) "Geräte, Freunde und alles andere gesichert: ${whenText(a.optLong("last_whole"))}" else "Geräte, Freunde und alles andere: noch nicht gesichert")
            a.optString("shared_from").takeIf { it.isNotEmpty() }?.let { add("übernommen von $it") }
        }
        if (facts.isNotEmpty()) Text(facts.joinToString(" · "), color = Ui.Muted, fontSize = 12.sp, fontFamily = Voice.metaFont, modifier = Modifier.padding(horizontal = 16.dp, vertical = 2.dp))

        a.optString("whole_error").takeIf { it.isNotEmpty() }?.let { Note("Geräte, Freunde und alles andere konnte n0te nicht sichern: $it", red = true) }

        if (state == "locked") {
            Note("Diese Cloud hat schon n0te-Daten, verschlüsselt mit einem Wiederherstellungscode. Gib ihn ein (oder koppele ein Gerät, das schon verbunden ist: es gibt den Schlüssel weiter).")
            Row(Modifier.padding(horizontal = 16.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Box(Modifier.weight(1f).clip(RoundedCornerShape(10.dp)).background(Ui.Black).border(1.dp, Ui.Border, RoundedCornerShape(10.dp)).padding(horizontal = 14.dp, vertical = 12.dp)) {
                    if (CloudUi.code.isEmpty()) Text("Wiederherstellungscode", color = Ui.Muted, fontSize = 15.sp, fontFamily = Type.Mono)
                    androidx.compose.foundation.text.BasicTextField(CloudUi.code, { CloudUi.code = it }, singleLine = true,
                        textStyle = androidx.compose.ui.text.TextStyle(color = Ui.Chalk, fontSize = 15.sp, fontFamily = Type.Mono),
                        cursorBrush = androidx.compose.ui.graphics.SolidColor(Ui.Red),
                        keyboardOptions = androidx.compose.foundation.text.KeyboardOptions(autoCorrectEnabled = false, capitalization = androidx.compose.ui.text.input.KeyboardCapitalization.Characters),
                        modifier = Modifier.fillMaxWidth())
                }
                Btn("Entsperren", BtnKind.PRIMARY, enabled = CloudUi.code.isNotBlank()) { val c = CloudUi.code; CloudUi.code = ""; CloudUi.run(listOf("unlock", id, c)) }
            }
        }
        if (state == "login") Row(Modifier.padding(horizontal = 16.dp, vertical = 6.dp)) { Btn("Neu anmelden", BtnKind.PRIMARY) { connect(activity, kind) } }

        val shown = CloudUi.shownCode?.takeIf { it.first == id }?.second
        val protecting = a.optString("protecting")
        if (protecting == "confirm") {
            // Protection on its way: the new code first; nothing is sealed before it is saved.
            Column(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Text("Wiederherstellungscode sichern", color = Ui.Red, fontSize = 15.sp)
                Text("Schreib ihn auf oder speichere ihn in deinem Passwortmanager. Verlierst du alle deine Geräte, öffnet nur dieser Code deine Cloud-Daten wieder – ohne ihn sind sie verloren. Erst wenn du ihn gesichert hast, verschlüsselt n0te alles neu.", color = Ui.Muted, fontSize = 12.sp)
                if (shown != null) {
                    Text(shown, color = Ui.Chalk, fontSize = 17.sp, fontFamily = Type.Mono)
                    Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Btn("Kopieren") { copy(activity, shown) }
                        Btn("Ich habe ihn gesichert – jetzt schützen", BtnKind.PRIMARY) { CloudUi.shownCode = null; CloudUi.run(listOf("protect", id, "on")) }
                        Btn("Abbrechen", BtnKind.QUIET) { CloudUi.shownCode = null; CloudUi.run(listOf("protect", id, "cancel")) }
                    }
                } else Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Btn("Code anzeigen", BtnKind.PRIMARY) { showCode(id) }
                    Btn("Abbrechen", BtnKind.QUIET) { CloudUi.run(listOf("protect", id, "cancel")) }
                }
            }
        } else if (a.optBoolean("recovery_unconfirmed")) {
            Column(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Text("Wiederherstellungscode sichern", color = Ui.Red, fontSize = 15.sp)
                Text("Deine Notizen liegen verschlüsselt in der Cloud. Verlierst du alle Geräte, öffnet nur dieser Code sie wieder. Schreib ihn auf oder speichere ihn in deinem Passwortmanager.", color = Ui.Muted, fontSize = 12.sp)
                if (shown != null) {
                    Text(shown, color = Ui.Chalk, fontSize = 17.sp, fontFamily = Type.Mono)
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Btn("Kopieren") { copy(activity, shown) }
                        Btn("Ich habe ihn gesichert", BtnKind.PRIMARY) { CloudUi.run(listOf("confirm-code", id)) }
                    }
                } else Btn("Code anzeigen", BtnKind.PRIMARY) { showCode(id) }
            }
        } else if (shown != null) {
            Column(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(shown, color = Ui.Chalk, fontSize = 17.sp, fontFamily = Type.Mono)
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Btn("Kopieren") { copy(activity, shown) }
                    Btn("Ausblenden", BtnKind.QUIET) { CloudUi.shownCode = null }
                }
            }
        }

        if (a.optBoolean("suggest_code") && CloudUi.consent != id) Column(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(CodeOffer.TITLE, color = Ui.Chalk, fontSize = 15.sp)
            Text(CodeOffer.TEXT, color = Ui.Muted, fontSize = 12.sp)
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Btn("Einrichten", BtnKind.PRIMARY) { CodeOffer.take(id) }
                Btn("Nicht jetzt", BtnKind.QUIET) { CodeOffer.later(id) }
            }
        }

        fun set(key: String, on: Boolean) = CloudUi.run(listOf("set", id, key, if (on) "on" else "off"))
        val sync = a.optBoolean("sync")
        val backup = a.optBoolean("backup")
        Toggle("Über diese Cloud synchronisieren", "Deine Geräte bekommen Änderungen auch, wenn sie sich nie direkt erreichen", sync) { set("sync", !sync) }
        Toggle("Backups", "Stände zum Zurückholen: nach einem verlorenen Gerät oder einem Update, das etwas kaputt gemacht hat. Deine Einstellungen, Stifte, Leisten und Designs gehen mit; ein frisch installiertes n0te bietet beim ersten Start an, alles zu laden", backup) { set("backup", !backup) }
        if (backup) {
            val every = a.optLong("every_h", 24)
            ChoiceRow("Wie oft", listOf(1L to "Stündlich", 6L to "Alle 6 Stunden", 24L to "Täglich", 168L to "Wöchentlich").map { (h, l) -> Triple(l, every == h) { CloudUi.run(listOf("set", id, "every_h", "$h")) } })
            val keep = a.optString("retention", "standard")
            ChoiceRow("Wie lange aufheben", listOf("short" to "Kurz (4 Wochen)", "standard" to "Normal (1 Jahr)", "long" to "Lang (3 Jahre)", "all" to "Alle behalten").map { (k, l) -> Triple(l, keep == k) { CloudUi.run(listOf("set", id, "retention", k)) } })
            val onUpdate = a.optBoolean("backup_on_update", true)
            Toggle("Backup vor jedem Update", "Nach einem Update sichert n0te den alten Stand, bevor es etwas ändert", onUpdate) { set("backup_on_update", !onUpdate) }
        }
        val blobs = a.optBoolean("blobs", true)
        Toggle("PDFs und Bilder mit hochladen", "Für vollständige Backups; aus: nur deine Schrift und Seiten", blobs) { set("blobs", !blobs) }
        val whole = a.optBoolean("whole", true)
        Toggle("Geräte, Freunde und alles andere mitsichern", "Kopplungen, mit dir geteilte Notizbücher, Freunde und Nachrichten, Papierkorb, Videos, Verlauf und Downloads, dazu ein paar ältere Stände. Wer deine Cloud öffnen kann, könnte sich damit als du ausgeben: am besten den Wiederherstellungscode einschalten. Aus: wird aus der Cloud gelöscht", whole) { set("whole", !whole) }
        // Protection only with consent: on asks first (and shows the code), off asks too.
        val prot = a.optBoolean("protected", false)
        Toggle("Mit Wiederherstellungscode schützen",
            if (prot) "An: Ende-zu-Ende-verschlüsselt. Lesen kann nur, wer eines deiner Geräte oder den Wiederherstellungscode hat – auch der Anbieter nicht."
            else "Aus: Wer Zugang zu deinem Cloud-Konto hat (auch der Anbieter), kann die Notizen lesen. Ein neues Gerät braucht nur die Anmeldung.", prot || protecting == "running") {
            when {
                prot -> CloudUi.confirm = CloudUi.Confirm("Schutz ausschalten? Dann kann jeder mit Zugang zu deinem Cloud-Konto (auch der Anbieter) deine Notizen lesen, und dein Wiederherstellungscode gilt nicht mehr.", "Ausschalten", true, listOf("protect", id, "off"))
                protecting.isEmpty() -> { CloudUi.consent = id; CloudUi.consentTicked = false }
            }
        }
        if (CloudUi.consent == id && !prot) Column(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text("Mit Wiederherstellungscode schützen?", color = Ui.Red, fontSize = 15.sp)
            Text("Danach kann deine Notizen in dieser Cloud nur noch lesen, wer eines deiner Geräte oder den Wiederherstellungscode hat – auch der Anbieter nicht. Dafür verschlüsselt n0te alles in dieser Cloud mit einem neuen Schlüssel neu; das kann je nach Menge ein paar Minuten dauern.", color = Ui.Muted, fontSize = 12.sp)
            Toggle("Ich habe verstanden: Ohne Wiederherstellungscode sind alle meine Cloud-Daten verloren", null, CloudUi.consentTicked) { CloudUi.consentTicked = !CloudUi.consentTicked }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Btn("Weiter: Code anzeigen", BtnKind.PRIMARY, enabled = CloudUi.consentTicked) {
                    CloudUi.consent = null
                    CloudUi.run(listOf("protect", id, "prepare")) { o -> o.optString("code").takeIf { it.isNotEmpty() }?.let { CloudUi.shownCode = id to it }; CloudUi.refresh() }
                }
                Btn("Abbrechen", BtnKind.QUIET) { CloudUi.consent = null }
            }
        }
        if (protecting == "running") {
            Note("Kopien im Papierkorb oder Versionsverlauf deines Cloud-Anbieters können noch eine Weile mit dem alten Schlüssel lesbar sein.")
            // Until vault.json names the new key it can still be called off (nothing changed yet).
            Row(Modifier.padding(horizontal = 16.dp, vertical = 4.dp)) { Btn("Abbrechen", BtnKind.QUIET) { CloudUi.run(listOf("protect", id, "cancel")) } }
        }
        if (state != "locked" && state != "replaced") Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Btn("Jetzt abgleichen") { CloudUi.run(listOf("sync-now", id)) }
            Btn("Jetzt sichern", BtnKind.PRIMARY) { CloudUi.run(listOf("backup-now", id, "Von Hand")) }
            Btn("Backups …") { CloudUi.loadBackups(id) }
            if (prot && !a.optBoolean("recovery_unconfirmed")) Btn("Code anzeigen", BtnKind.QUIET) { showCode(id) }
        }
        Row(Modifier.padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Btn("Trennen", BtnKind.QUIET) { CloudUi.confirm = CloudUi.Confirm("$label von diesem Gerät trennen? Die Daten in der Cloud bleiben.", "Trennen", false, listOf("disconnect", id)) }
            Btn("Alles in dieser Cloud löschen", BtnKind.DANGER) {
                CloudUi.confirm = CloudUi.Confirm("Alles, was n0te in $label abgelegt hat, endgültig löschen – auch alle Backups? Deine Notizen auf den Geräten bleiben.", "Endgültig löschen", true, listOf("wipe", id))
            }
        }
    }
}

private fun showCode(id: String) = CloudUi.run(listOf("recovery-code", id)) { o -> o.optString("code").takeIf { it.isNotEmpty() }?.let { CloudUi.shownCode = id to it } }

private fun copy(activity: Activity, text: String) {
    val cm = activity.getSystemService(android.content.ClipboardManager::class.java)
    cm?.setPrimaryClip(android.content.ClipData.newPlainText("n0te", text))
    android.widget.Toast.makeText(activity, "Kopiert", android.widget.Toast.LENGTH_SHORT).show()
}

private fun connect(activity: Activity, kind: String) = CloudUi.run(listOf("connect", kind)) { o ->
    o.optString("url").takeIf { it.isNotEmpty() }?.let { url ->
        runCatching { activity.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url))) }.onFailure { CloudUi.error = "Kein Browser gefunden" }
    }
    CloudUi.refresh()
}

@Composable
private fun Backups(activity: Activity, id: String, list: List<JSONObject>) {
    CloudCard("Backups", "Die neuesten zuerst, von allen deinen Geräten") {
        if (CloudUi.loadingBackups) Note("Lädt die Backups …") else if (list.isEmpty()) Note("Noch keine Backups.")
        list.forEach { b ->
            val file = b.optString("file")
            val open = CloudUi.openBackup == file
            val nbs = b.optJSONObject("notebooks") ?: JSONObject()
            val line = buildString {
                append("${whenText(b.optLong("at"))} · ${b.optString("name")} · ${nbs.length()} Notizbücher")
                b.optString("label").takeIf { it.isNotEmpty() }?.let { append(" · $it") }
                append(" · ${size(b.optLong("bytes"))}")
            }
            Row(Modifier.fillMaxWidth().clickable { CloudUi.openBackup = if (open) null else file }.padding(horizontal = 16.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(if (open) "▾" else "▸", color = Ui.Muted, fontSize = 13.sp)
                Text(line, color = Ui.Chalk, fontSize = 13.sp, modifier = Modifier.weight(1f).padding(start = 8.dp))
                if (b.optBoolean("manual")) Text("von Hand", color = Ui.Muted, fontSize = 11.sp)
            }
            if (open) Column(Modifier.padding(start = 32.dp, end = 16.dp, bottom = 8.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Text("Ein Notizbuch zurückholen: als Kopie neben das jetzige, oder das jetzige auf diesen Stand setzen (auf allen Geräten).", color = Ui.Muted, fontSize = 12.sp)
                nbs.keys().forEach { nb ->
                    val t = nbs.optString(nb).ifEmpty { "(ohne Titel)" }
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text(t, color = Ui.Chalk, fontSize = 13.sp, modifier = Modifier.weight(1f))
                        Btn("Als Kopie") { CloudUi.confirm = CloudUi.Confirm("„$t“ aus dem Backup als Kopie wiederherstellen? Das jetzige bleibt, wie es ist.", "Wiederherstellen", false, listOf("restore", id, file, nb, "copy")) }
                        Btn("Auf diesen Stand setzen", BtnKind.QUIET) {
                            CloudUi.confirm = CloudUi.Confirm("„$t“ auf den Stand des Backups setzen? Was seitdem dazukam, verschwindet daraus, auf allen Geräten.", "Wiederherstellen", true, listOf("restore", id, file, nb, "revert"))
                        }
                    }
                }
                val configs = b.optJSONArray("configs") ?: JSONArray()
                for (i in 0 until configs.length()) {
                    val c = configs.getJSONObject(i)
                    if (c.optString("kind") != AppConfig.KIND) continue
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text("Einstellungen von ${c.optString("name")}, ${whenText(c.optLong("at"))}", color = Ui.Chalk, fontSize = 13.sp, modifier = Modifier.weight(1f))
                        Btn("Übernehmen", BtnKind.QUIET) {
                            CloudUi.confirm = CloudUi.Confirm("Die Einstellungen, Stifte, Leisten und Designs von ${c.optString("name")} aus dem Backup auf diesem Gerät übernehmen? Sie ersetzen die jetzigen.", "Übernehmen", true, listOf("config-get", id, c.optString("device"), file)) { o ->
                                runCatching { AppConfig.apply(activity.applicationContext, o.optString("data"), CloudUi.status) }
                                    .onSuccess { cmds -> cmds.forEach { CloudUi.run(it) }; activity.recreate() }
                                    .onFailure { CloudUi.error = "Einstellungen nicht lesbar: ${it.message}" }
                            }
                        }
                    }
                }
                Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Btn("Alles wiederherstellen", BtnKind.PRIMARY) { CloudUi.confirm = CloudUi.Confirm("Alle Notizbücher aus dem Backup auf dieses Gerät holen? Fehlende kommen zurück, nichts wird gelöscht.", "Wiederherstellen", false, listOf("restore", id, file, "*", "merge")) }
                    Btn("Alles auf diesen Stand setzen") { CloudUi.confirm = CloudUi.Confirm("Alle Notizbücher auf den Stand des Backups setzen? Was seitdem dazukam, verschwindet, auf allen Geräten.", "Wiederherstellen", true, listOf("restore", id, file, "*", "revert")) }
                    Btn("Backup löschen", BtnKind.DANGER) { CloudUi.confirm = CloudUi.Confirm("Dieses Backup löschen?", "Löschen", true, listOf("delete-backup", id, file)) }
                }
            }
        }
        Row(Modifier.padding(horizontal = 16.dp, vertical = 6.dp)) { Btn("Schließen", BtnKind.QUIET) { CloudUi.backups = null; CloudUi.openBackup = null } }
    }
}

@Composable
private fun Connect(activity: Activity, s: JSONObject, first: Boolean) {
    CloudCard("Verbinden") {
        if (first) Note("Sync und Backups in deiner eigenen Cloud, zusätzlich zum direkten Sync zwischen deinen Geräten. Einmal anmelden genügt: gekoppelte Geräte bekommen das Konto mit. Auf Wunsch schützt ein Wiederherstellungscode die Daten Ende-zu-Ende (beim Konto einschalten).")
        s.optJSONObject("login")?.let { l ->
            val name = if (l.optString("kind") == "google") "Google Drive" else "OneDrive"
            Text("Anmeldung bei $name läuft im Browser …", color = Ui.Chalk, fontSize = 14.sp, modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp))
            l.optString("error").takeIf { it.isNotEmpty() }?.let { Note(it, red = true) }
            Row(Modifier.padding(horizontal = 16.dp, vertical = 4.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Btn("Seite erneut öffnen") { runCatching { activity.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(l.optString("url")))) } }
                Btn("Abbrechen", BtnKind.QUIET) { CloudUi.run(listOf("cancel-login")) }
            }
        }
        val p = s.optJSONObject("providers") ?: JSONObject()
        val google = p.optBoolean("google")
        val onedrive = p.optBoolean("onedrive")
        // Signing in is all it takes: no folder, no path; the account reaches the other devices.
        Text("Empfohlen: anmelden – kein Pfad nötig", color = Ui.Chalk, fontSize = 15.sp, modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp))
        Note("Ein Tipp, dann im Browser anmelden. n0te legt in deinem Konto einen eigenen App-Ordner an und findet ihn auf deinen anderen Geräten wieder.")
        Row(Modifier.horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Btn("Mit Google Drive anmelden", if (google) BtnKind.PRIMARY else BtnKind.QUIET, enabled = google, keepCase = true) { connect(activity, "google") }
            Btn("Mit OneDrive anmelden", if (onedrive) BtnKind.PRIMARY else BtnKind.QUIET, enabled = onedrive, keepCase = true) { connect(activity, "onedrive") }
        }
        if (!google || !onedrive) Note("Ausgegraut: in dieser n0te-Version noch nicht eingerichtet (es fehlt die App-Registrierung beim Anbieter).")
        Note("iCloud Drive gibt es auf dem iPad (Einstellungen › Cloud & Backup dort); Backups dort enthalten auch die Notizbücher dieses Tablets, sobald beide gekoppelt sind.")
        CloudUi.error?.let { Note(it, red = true) }
        s.optString("result").takeIf { it.isNotEmpty() }?.let { Note(it) }
    }
}

@Composable
private fun General(s: JSONObject) {
    val g = s.optJSONObject("settings") ?: JSONObject()
    fun set(k: String, on: Boolean) = CloudUi.run(listOf("set-global", k, if (on) "on" else "off"))
    CloudCard("Allgemein") {
        val share = g.optBoolean("share_accounts")
        val wifi = g.optBoolean("wifi_only")
        val paused = g.optBoolean("paused")
        Toggle("Konten an meine Geräte weitergeben", "Gekoppelte Geräte bekommen Anmeldung und Schlüssel über die direkte, verschlüsselte Verbindung", share) { set("share_accounts", !share) }
        Toggle("Nur im WLAN", if (s.optBoolean("metered")) "Gerade mobile Daten: es wartet (von Hand geht es trotzdem)" else "Über mobile Daten wartet die Cloud, bis WLAN da ist", wifi) { set("wifi_only", !wifi) }
        Toggle("Pausieren", "Nichts hoch- oder herunterladen, bis du es wieder einschaltest", paused) { set("paused", !paused) }
        val every = g.optLong("pull_every_s", 120)
        ChoiceRow("Nach Änderungen anderer Geräte sehen", listOf(60L to "Jede Minute", 120L to "Alle 2 Minuten", 600L to "Alle 10 Minuten", 3600L to "Stündlich").map { (v, l) -> Triple(l, every == v) { CloudUi.run(listOf("set-global", "pull_every_s", "$v")) } })
    }
}

/** Settings › Diagnose › Testmodus. */
@Composable
fun TestModeCard(activity: Activity, tick: Int, onChange: () -> Unit) {
    @Suppress("UNUSED_VARIABLE") val t = tick
    var sharing by androidx.compose.runtime.remember { mutableStateOf<String?>(null) }
    CloudCard("Testmodus", "Für Fehler, die nur bei dir auftreten: einschalten, den Fehler auslösen, Protokoll teilen.") {
        Toggle("Testmodus", "Zeichnet genau auf, was n0te tut: jede Berührung, jeder Knopf, Sync und Cloud, dazu etwa jede Sekunde ein Bild des Bildschirms – fast wie eine Bildschirmaufnahme", Diag.on) {
            Diag.setEnabled(!Diag.on); onChange()
        }
        // How long it stays on (a reminder every five minutes while it is).
        val minutes = Diag.minutes
        ChoiceRow("Wie lange", listOf(15 to "15 Minuten", 30 to "30 Minuten", 60 to "1 Stunde", 120 to "2 Stunden", 0 to "Bis ich ihn ausschalte").map { (m, l) -> Triple(l, minutes == m) { Diag.minutes = m; onChange() } })
        Diag.times()?.let { (start, end) ->
            val clock = java.text.SimpleDateFormat("HH:mm", java.util.Locale.GERMANY)
            Note(if (end > 0) "Läuft seit ${clock.format(java.util.Date(start))}, geht um ${clock.format(java.util.Date(end))} von selbst aus" else "Läuft seit ${clock.format(java.util.Date(start))}, ohne Zeitlimit")
        }
        val (events, frames, bytes) = Diag.summary().let { Triple(it.getOrElse(0) { 0 }, it.getOrElse(1) { 0 }, it.getOrElse(2) { 0 }) }
        Note("$events Ereignisse · $frames Bilder · ${size(bytes)}")
        Row(Modifier.padding(horizontal = 16.dp, vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Btn(if (sharing == "…") "Packt …" else "Protokoll teilen", BtnKind.PRIMARY, enabled = sharing != "…") {
                sharing = "…"
                Diag.share(activity) { err -> sharing = err; onChange() }
            }
            Btn("Aktualisieren", BtnKind.QUIET) { onChange() }
        }
        sharing?.takeIf { it != "…" }?.let { Note(it, red = true) }
        Note("„Teilen“ packt alles in eine Datei und öffnet das Teilen-Menü (WhatsApp, Mail …). Sie enthält Bilder deiner Notizen: schick sie nur, wem du sie zeigen willst.")
    }
}
