package dev.n0bridge.n0te

import android.app.Activity
import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONObject

/**
 * The first start of a fresh n0te: sign in to Google Drive or OneDrive and load the notebooks
 * and / or the configuration of a device used before, or start anew. Until the choice is made
 * the account waits (n0te-cloud `Account::setup`): nothing goes up or down. Interrupted (the app
 * closed, no network), it asks again at the next start and goes on with what is missing.
 */
object Welcome {
    /** Where it stands, from the cloud's status. */
    enum class Step { STARTING, OFFER, SIGNING_IN, CONNECTING, SIGN_IN_AGAIN, LOCKED, FAILED, CHOOSE, LOADING, RESTART, DONE }

    /** A device's configuration in the cloud. */
    data class Config(val device: String, val name: String, val at: Long)

    /** Everything else of a device in the cloud: its key, pairings, friends, trash … */
    data class Old(val device: String, val name: String, val model: String, val at: Long, val bytes: Long, val older: List<Pair<Long, Long>> = emptyList()) {
        /** The state picked ([then]: its time; null or gone: the newest): when, how much. */
        fun state(then: Long?): Pair<Long, Long> = older.firstOrNull { it.first == then } ?: (at to bytes)
    }

    /** The command that loads everything ([old]: this device takes that one's place, as it was [then]). */
    fun command(id: String, files: Boolean, old: String?, then: Long?): List<String> =
        listOf("setup", id, if (files) "on" else "off") + (if (files && old != null) listOfNotNull(old, then?.toString()) else emptyList())

    data class Held(val notebooks: Int, val configs: List<Config>, val devices: List<Old>)

    /** The device this one was before it was reset: the newest of the same [model]. */
    fun same(devices: List<Old>, model: String) = devices.filter { it.model == model }.maxByOrNull { it.at }

    /** [state] and [setup] of the account being set up (null: none), [login]: a sign-in is open, [asked]: "Laden" was tapped. */
    fun step(known: Boolean, state: String?, setup: Boolean, login: Boolean, asked: Boolean, restart: Boolean = false): Step = when {
        !known -> Step.STARTING
        state == null -> if (login) Step.SIGNING_IN else Step.OFFER
        !setup -> Step.DONE
        restart -> Step.RESTART
        state == "connecting" -> Step.CONNECTING
        state == "login" -> if (login) Step.SIGNING_IN else Step.SIGN_IN_AGAIN
        state == "locked" -> Step.LOCKED
        state == "error" || state == "replaced" -> Step.FAILED
        asked || state == "busy" -> Step.LOADING
        else -> Step.CHOOSE
    }

    /** Only a fresh app is asked: one that was used (notebooks, a name, news seen) never. */
    fun fresh(welcomed: Boolean, notebooks: Int, nameAsked: Boolean, newsSeen: Boolean) = !welcomed && notebooks == 0 && !nameAsked && !newsSeen

    /** Whether to show it; settles it for good for an app that was used before. */
    fun needed(): Boolean {
        if (Settings.welcomed) return false
        // Part way through (the configuration came, the notebooks not yet): asked again.
        if (Settings.str(BEGUN, "") == "1") return true
        val n = runCatching { N0te.library.notebookIds().size }.getOrDefault(1)
        if (fresh(false, n, Settings.nameAsked, Settings.has("changelog_seen"))) { Settings.set(BEGUN, "1"); return true }
        Settings.set("welcome_done", true)
        return false
    }
    private const val BEGUN = "welcome_begun"

    var files by mutableStateOf(true)
    var config by mutableStateOf(true)
    /** The configuration picked (null: the newest). */
    var picked by mutableStateOf<String?>(null)
    /** This device takes the place of that one ([Old.device]); null: it stays a new one. */
    var whole by mutableStateOf<String?>(null)
    /** An older state of it ([Old.older]); null: the newest. */
    var then by mutableStateOf<Long?>(null)
    var overview by mutableStateOf<Held?>(null)
        private set
    var asked by mutableStateOf(false)
        private set
    var error by mutableStateOf<String?>(null)
    private var looking = false
    /** How the cloud was set on the device before: set again once the notebooks are here. */
    private var after: List<List<String>>
        get() = runCatching { org.json.JSONArray(Settings.str(AFTER, "[]")).let { l -> (0 until l.length()).map { i -> l.getJSONArray(i).let { c -> (0 until c.length()).map(c::getString) } } } }.getOrDefault(emptyList())
        set(v) { if (v.isEmpty()) Settings.remove(AFTER) else Settings.set(AFTER, org.json.JSONArray(v.map { org.json.JSONArray(it) }).toString()) }
    private const val AFTER = "welcome_after"

    /** What the account holds (once it is open). */
    fun look(id: String) {
        if (looking || overview != null || error != null) return
        looking = true
        CloudUi.ask(listOf("overview", id)) { r ->
            looking = false
            r.onSuccess { o ->
                fun list(key: String) = o.optJSONArray(key).let { l -> (0 until (l?.length() ?: 0)).map { l!!.getJSONObject(it) } }
                val devices = list("wholes").map { Old(it.optString("device"), it.optString("name"), it.optString("model"), it.optLong("at"), it.optLong("bytes"),
                    it.optJSONArray("older").let { l -> (0 until (l?.length() ?: 0)).map { i -> l!!.getJSONObject(i).let { s -> s.optLong("at") to s.optLong("bytes") } } }) }.sortedByDescending { it.at }
                whole = same(devices, android.os.Build.MODEL)?.device
                overview = Held(o.optJSONObject("notebooks")?.length() ?: 0,
                    list("configs").filter { it.optString("kind") == AppConfig.KIND }.map { Config(it.optString("device"), it.optString("name"), it.optLong("at")) }, devices)
            }.onFailure { error = CloudUi.words(it) }
        }
    }

    /** "Laden": the configuration first (it is small, and the app looks as it did at once), then the notebooks. */
    fun load(activity: Activity, id: String, device: String?) {
        asked = true
        error = null
        fun notebooks() = CloudUi.ask(setup(id)) { r -> r.onFailure { error = CloudUi.words(it); asked = false }; CloudUi.refresh() }
        if (device == null) return notebooks()
        CloudUi.ask(listOf("config-get", id, device)) { r ->
            r.mapCatching { after = AppConfig.apply(activity.applicationContext, it.optString("data"), CloudUi.status); Themes.applyWindow(activity) }
                .onSuccess { notebooks() }.onFailure { error = CloudUi.words(it); asked = false }
        }
    }

    private fun setup(id: String) = command(id, files, whole, then)

    /** Everything is here: the app starts again, and the device's key and the rest take their places (AppConfig.deviceInPlace). */
    fun restart(activity: Activity) {
        val i = activity.packageManager.getLaunchIntentForPackage(activity.packageName)?.component ?: return
        activity.startActivity(Intent.makeRestartActivityTask(i))
        Runtime.getRuntime().exit(0)
    }

    /** After an error: opens the account again, or goes on where it stopped. */
    fun again(id: String) {
        error = null
        if (overview == null) CloudUi.ask(listOf("retry", id)) { r -> r.onFailure { error = CloudUi.words(it) }; CloudUi.refresh() }
        else CloudUi.ask(setup(id)) { r -> r.onFailure { error = CloudUi.words(it) }; CloudUi.refresh() }
    }

    /** Another account: what was seen of the first one is forgotten. */
    fun reset() { overview = null; asked = false; error = null; picked = null; whole = null; then = null }

    /** Done, or "Neu anfangen": never asked again. */
    fun finish(ctx: android.content.Context) {
        Settings.set("welcome_done", true)
        Settings.remove(BEGUN)
        // A new app has no news to tell.
        Changelog.markSeen(ctx)
        // Notebooks left in the cloud: they don't come by syncing either.
        after.filter { files || it.getOrNull(2) != "sync" }.forEach { CloudUi.run(it) }
        after = emptyList()
        reset()
        AppConfig.soon()
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun WelcomeScreen(activity: Activity, onDone: () -> Unit) {
    val s = CloudUi.status
    val accounts = s?.optJSONArray("accounts")
    val a: JSONObject? = (0 until (accounts?.length() ?: 0)).map { accounts!!.getJSONObject(it) }.let { l -> l.firstOrNull { it.optBoolean("setup") } ?: l.firstOrNull() }
    val login = s?.optJSONObject("login")
    val step = Welcome.step(s != null && SyncHub.engine != null, a?.optString("state"), a?.optBoolean("setup") == true, login != null, Welcome.asked, a?.optBoolean("restart") == true)
    val id = a?.optString("id").orEmpty()
    // The engine tells when something changed; asked now and then as well (its start, a missed word).
    LaunchedEffect(Unit) { while (true) { CloudUi.refresh(); kotlinx.coroutines.delay(2_000) } }
    LaunchedEffect(step, id) {
        if (step == Welcome.Step.CHOOSE) Welcome.look(id)
        if (step == Welcome.Step.RESTART) { kotlinx.coroutines.delay(800); Welcome.restart(activity) }
        if (step == Welcome.Step.DONE) { Welcome.finish(activity); onDone() }
    }
    fun open(url: String) = runCatching { activity.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url))) }.onFailure { Welcome.error = "Kein Browser gefunden" }
    fun signIn(kind: String) { Welcome.error = null; CloudUi.ask(listOf("connect", kind, "setup")) { r -> r.onSuccess { open(it.optString("url")) }.onFailure { Welcome.error = CloudUi.words(it) }; CloudUi.refresh() } }
    val skip = {
        // Signed in already: the account stays for backups, its notebooks stay in the cloud.
        if (id.isNotEmpty()) CloudUi.run(listOf("setup", id, "off"))
        else CloudUi.run(listOf("cancel-login"))
        Welcome.finish(activity); onDone()
    }
    Box(Modifier.fillMaxSize()) {
        Backdrop(Modifier.matchParentSize())
        Box(Modifier.fillMaxSize().ground().statusBarsPadding().navigationBarsPadding().verticalScroll(rememberScrollState()).padding(20.dp), contentAlignment = Alignment.Center) {
            Column(Modifier.widthIn(max = 600.dp).fillMaxWidth().panel().padding(28.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                Wordmark(cell = 4.dp)
                val body: @Composable (String) -> Unit = { Text(it, color = Ui.Muted, fontSize = 15.sp, lineHeight = 21.sp) }
                val buttons: @Composable (@Composable () -> Unit) -> Unit = { c -> FlowRow(Modifier.padding(top = 6.dp), horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) { c() } }
                when (step) {
                    Welcome.Step.STARTING -> { Heading("Willkommen", 26.sp); body(SyncHub.startError ?: "n0te startet …"); buttons { Btn("Ohne Cloud anfangen", BtnKind.QUIET) { Welcome.finish(activity); onDone() } } }
                    Welcome.Step.OFFER -> {
                        Heading("Willkommen", 26.sp)
                        body("Hast du n0te schon benutzt? Melde dich bei deiner Cloud an und hol alles zurück: Notizbücher, Einstellungen, gekoppelte Geräte, Freunde.")
                        val p = s?.optJSONObject("providers")
                        buttons {
                            Btn("Google Drive", BtnKind.PRIMARY, enabled = p?.optBoolean("google") == true, keepCase = true) { signIn("google") }
                            Btn("OneDrive", BtnKind.PRIMARY, enabled = p?.optBoolean("onedrive") == true, keepCase = true) { signIn("onedrive") }
                            Btn("Neu anfangen", BtnKind.QUIET) { skip() }
                        }
                        Text("Eine Cloud kannst du auch später verbinden: Einstellungen › Cloud & Backup.", color = Ui.Muted, fontSize = 12.sp)
                    }
                    Welcome.Step.SIGNING_IN -> {
                        Heading("Anmelden", 26.sp)
                        body(login?.optString("error")?.takeIf { it.isNotEmpty() } ?: "Melde dich im Browser an und komm danach hierher zurück.")
                        buttons {
                            Btn("Seite erneut öffnen", BtnKind.PRIMARY) { open(login?.optString("url").orEmpty()) }
                            Btn("Abbrechen", BtnKind.QUIET) { CloudUi.run(listOf("cancel-login")) }
                        }
                    }
                    Welcome.Step.CONNECTING -> { Heading("Verbindet …", 26.sp); body(a?.optString("label").orEmpty()) }
                    Welcome.Step.SIGN_IN_AGAIN -> {
                        Heading("Bitte neu anmelden", 26.sp)
                        body(a?.optString("message").orEmpty())
                        buttons { Btn("Anmelden", BtnKind.PRIMARY) { signIn(a?.optString("kind").orEmpty()) }; Btn("Neu anfangen", BtnKind.QUIET) { skip() } }
                    }
                    Welcome.Step.LOCKED -> {
                        Heading("Wiederherstellungscode", 26.sp)
                        body("Deine Daten in dieser Cloud sind mit einem Wiederherstellungscode geschützt. Gib ihn ein, um sie zu öffnen.")
                        Field(CloudUi.code, "Wiederherstellungscode", mono = true) { CloudUi.code = it }
                        buttons {
                            Btn("Entsperren", BtnKind.PRIMARY, enabled = CloudUi.code.isNotBlank()) {
                                Welcome.error = null
                                CloudUi.ask(listOf("unlock", id, CloudUi.code)) { r -> r.onSuccess { CloudUi.code = "" }.onFailure { Welcome.error = CloudUi.words(it) }; CloudUi.refresh() }
                            }
                            Btn("Neu anfangen", BtnKind.QUIET) { skip() }
                        }
                    }
                    Welcome.Step.FAILED -> {
                        Heading("Das hat nicht geklappt", 26.sp)
                        body(a?.optString("message").orEmpty())
                        buttons {
                            Btn("Nochmal", BtnKind.PRIMARY) { Welcome.again(id) }
                            // Something came, something can't be read: on with what is here (syncing keeps asking for the rest).
                            if (Welcome.asked) Btn("Ohne den Rest weiter") { CloudUi.run(listOf("setup", id, "rest")) }
                            else {
                                Btn("Anderes Konto", BtnKind.QUIET) { CloudUi.run(listOf("disconnect", id)); Welcome.reset() }
                                Btn("Neu anfangen", BtnKind.QUIET) { skip() }
                            }
                        }
                    }
                    Welcome.Step.CHOOSE -> Choose(activity, id, a?.optString("label").orEmpty(), s?.optBoolean("metered") == true, body, buttons, skip)
                    Welcome.Step.RESTART -> {
                        Heading("Alles da", 26.sp)
                        body("n0te startet neu und macht als das alte Gerät weiter.")
                        buttons { Btn("Neu starten", BtnKind.PRIMARY) { Welcome.restart(activity) } }
                    }
                    Welcome.Step.LOADING, Welcome.Step.DONE -> {
                        Heading("Lädt …", 26.sp)
                        body(a?.optString("busy")?.takeIf { it.isNotEmpty() } ?: "Bereitet vor …")
                        Text("Lass n0te offen, bis alles da ist. Bricht es ab, macht n0te beim nächsten Start weiter.", color = Ui.Muted, fontSize = 12.sp)
                    }
                }
                Welcome.error?.let { Text(it, color = Ui.Red, fontSize = 13.sp) }
            }
        }
    }
}

/** What to load: the notebooks, the configuration (of which device). */
@Composable
private fun Choose(activity: Activity, id: String, label: String, metered: Boolean, body: @Composable (String) -> Unit, buttons: @Composable (@Composable () -> Unit) -> Unit, skip: () -> Unit) {
    val o = Welcome.overview
    if (o == null) {
        Heading("Sieht nach …", 26.sp); body(label)
        if (Welcome.error != null) buttons { Btn("Nochmal", BtnKind.PRIMARY) { Welcome.error = null; Welcome.look(id) }; Btn("Neu anfangen", BtnKind.QUIET) { skip() } }
        return
    }
    val (n, configs, devices) = o
    if (n == 0 && configs.isEmpty() && devices.isEmpty()) {
        Heading("Noch nichts gesichert", 26.sp)
        body("In $label liegen keine n0te-Daten. Hast du ein anderes Konto benutzt, trenne dieses und melde dich dort an. Sonst sichert n0te ab jetzt hierhin.")
        buttons {
            Btn("Los geht's", BtnKind.PRIMARY) { Welcome.files = true; Welcome.whole = null; Welcome.load(activity, id, null) }
            Btn("Anderes Konto", BtnKind.QUIET) { CloudUi.run(listOf("disconnect", id)); Welcome.reset() }
        }
        return
    }
    Heading("Was soll n0te laden?", 26.sp)
    body(label)
    Column(Modifier.fillMaxWidth().settingsBox().padding(vertical = 4.dp)) {
        if (n > 0) SettingRow("Notizbücher", sub = if (n == 1) "1 Notizbuch, der neueste Stand" else "$n Notizbücher, der neueste Stand von allen Geräten") { RowSwitch(Welcome.files) { Welcome.files = it; if (!it) Welcome.whole = null } }
        if (configs.isNotEmpty()) SettingRow("Einstellungen", sub = "Stifte, Leisten, Designs, Lesezeichen und alles aus den Einstellungen") { RowSwitch(Welcome.config) { Welcome.config = it } }
        if (configs.size > 1 && Welcome.config) SettingRow("Von welchem Gerät") {
            RowSelect(configs.map { it.device to "${it.name} · ${whenText(it.at)}" }, Welcome.picked ?: configs[0].device) { Welcome.picked = it }
        }
        val old = devices.firstOrNull { it.device == Welcome.whole }
        val state = old?.state(Welcome.then)
        // (Only with the notebooks: this device goes on as the old one, whose notebooks they are.)
        if (devices.isNotEmpty()) SettingRow("Geräte, Freunde und alles andere", sub = (state?.let { "${sizeText(it.second)}: " } ?: "") + "Kopplungen, mit dir Geteiltes, Freunde und Nachrichten, Papierkorb, Videos, Verlauf") {
            RowSwitch(old != null) { on -> Welcome.then = null; Welcome.whole = if (on) (Welcome.same(devices, android.os.Build.MODEL) ?: devices[0]).device else null; if (on) Welcome.files = true }
        }
        if (devices.size > 1 && old != null) SettingRow("Welches Gerät war das") {
            RowSelect(devices.map { it.device to "${it.name} · ${whenText(it.at)}" }, old.device) { Welcome.whole = it; Welcome.then = null }
        }
        if (old != null && old.older.isNotEmpty()) SettingRow("Welcher Stand", sub = "Ist im neuesten etwas kaputt, nimm einen älteren. Notizbücher kommen immer im neuesten Stand") {
            RowSelect(listOf("" to "Der neueste · ${whenText(old.at)}") + old.older.map { "${it.first}" to whenText(it.first) }, Welcome.then?.toString() ?: "") { Welcome.then = it.toLongOrNull() }
        }
    }
    devices.firstOrNull { it.device == Welcome.whole }?.let {
        Text("n0te macht hier als „${it.name}“ weiter (Stand ${whenText(it.state(Welcome.then).first)}). Nur einschalten, wenn du das alte Gerät zurückgesetzt hast oder nicht mehr benutzt: Zwei Geräte mit demselben Schlüssel stören sich.", color = Ui.Red, fontSize = 12.sp)
    }
    if (configs.isEmpty()) Text("Einstellungen sind hier noch keine gesichert.", color = Ui.Muted, fontSize = 12.sp)
    else if (configs.size == 1) Text("Einstellungen von ${configs[0].name}, ${whenText(configs[0].at)}", color = Ui.Muted, fontSize = 12.sp)
    if (metered) Text("Du bist gerade über mobile Daten verbunden: Notizbücher mit PDFs und Bildern können viel sein.", color = Ui.Red, fontSize = 12.sp)
    val files = Welcome.files && n > 0 || Welcome.whole != null
    val config = Welcome.config && configs.isNotEmpty()
    buttons {
        Btn("Laden", BtnKind.PRIMARY, enabled = files || config) { Welcome.files = files; Welcome.load(activity, id, if (config) Welcome.picked ?: configs[0].device else null) }
        Btn("Neu anfangen", BtnKind.QUIET) { skip() }
    }
    Text("„Neu anfangen“ lässt alles in der Cloud liegen.", color = Ui.Muted, fontSize = 12.sp)
}
