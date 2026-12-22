package dev.n0bridge.n0te

import android.content.Context
import android.content.Intent
import android.graphics.RectF
import android.util.Log
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import uniffi.n0te_ffi.FfiApply
import uniffi.n0te_ffi.FfiNow
import uniffi.n0te_ffi.FfiOffer
import uniffi.n0te_ffi.FfiPlace
import uniffi.n0te_ffi.FfiStrokeData
import uniffi.n0te_ffi.FfiSyncEvent

/**
 * Geräte arbeiten zusammen (1.0, pkg G; boards r6/Geraete6 and r6/Zusammen6), over the sync
 * engine (core `together`), only between the person's own paired devices:
 *
 * - this tablet's news to them (where it is, its battery) and theirs here (the device page);
 * - "Was überall gleich ist": the settings of the shared topics handed over whenever one changed,
 *   what was chosen elsewhere applied here, "Gilt auf 4 Geräten · Rückgängig";
 * - Weitermachen: coming to the front offers the place another device was at last;
 * - Kopieren hier, einfügen dort;
 * - two views of a notebook together: following each other, or this one the other's pen.
 *
 * Everything here runs on the main thread; the engine is asked on n0te's I/O thread.
 */
object Together {
    /** The roles of a pair (core `together::Role`). */
    const val MUTUAL = 0
    const val SCREEN = 1
    const val PEN = 2

    /** Two views of [notebook] working together with own device [device]; [role] is this one's. */
    data class Pair(val device: String, val name: String, val notebook: String, val role: Int)

    /** "Gilt auf 4 Geräten"; [undo]: the setting and the value it had. */
    data class Note(val text: String, val undo: kotlin.Pair<String, String>?)

    /** The other own devices' last news. */
    var nows by mutableStateOf<Map<String, String>>(emptyMap())
        private set
    /** How many changed pages an own device hasn't got yet (asked while the device page shows). */
    var waiting by mutableStateOf<Map<String, Int>>(emptyMap())
        private set
    /** What is the same everywhere, as chosen. */
    var state by mutableStateOf(FfiApply(emptyMap(), emptyMap(), emptyMap(), emptyMap(), true, true))
        private set
    /** The choices are known (before, the browser's lists wait: "Je Gerät" may be chosen). */
    var known = false
        private set
    var offer by mutableStateOf<FfiOffer?>(null)
        private set
    var pair by mutableStateOf<Pair?>(null)
        private set
    var note by mutableStateOf<Note?>(null)
    /** This device's battery in percent, and whether it charges (null: not known yet). */
    var battery by mutableStateOf<kotlin.Pair<Int, Boolean>?>(null)
        private set

    /** The notebook screen in front: where it is now (null: nothing to tell yet). */
    var where: (() -> FfiPlace?)? = null
    /** The notebook screen in front shows a place of a notebook it has open: true when it did. */
    var showHere: ((FfiPlace) -> Boolean)? = null
    /** Settings came from another device: the screen in front takes them over. */
    var applied: (() -> Unit)? = null
    /** They came while no notebook was in front: it takes them over when it is back. */
    var missed = false
    /** The pen is on the page (a new design waits: it draws the screen anew). */
    var writing: (() -> Boolean)? = null
    /** Something came for n0te's own paste. */
    var pasted: (() -> Unit)? = null

    private var app: Context? = null
    private val cont by lazy { uniffi.n0te_ffi.ContinueOffer() }
    /** Where this tablet is, where it was last, when it moved there / was last used (unix ms). */
    private var mine: FfiPlace? = null
    private var last: FfiPlace? = null
    private var moved = 0L
    private var input = 0L
    private var sent: String? = null
    private var sentAt = 0L
    private var batteryAt = 0L
    /** Whether a screen of n0te is in front. */
    private var front = false

    // --- the screens tell ------------------------------------------------------------------------

    /** At the app's start (SyncHub). */
    fun init(ctx: Context) {
        app = ctx.applicationContext
        Settings.onChange { settingsSoon() }
    }

    /** The engine runs: the settings, the others' news. */
    fun started() {
        sent = null
        handOver(force = true)
        askNews()
    }

    /** A screen of n0te is in front (after being away: Weitermachen). */
    fun resumed() {
        N0te.main.removeCallbacks(away)
        if (front) return
        front = true
        N0te.main.removeCallbacks(ticker)
        N0te.main.post(ticker)
        askNews { offer = if (state.continueOffer) cont.front(mine, used(), others(), now().toULong()) else null }
    }

    /** A screen went; none came for a moment: n0te was left (the others see that nothing is open here). */
    fun paused() {
        N0te.main.removeCallbacks(away)
        N0te.main.postDelayed(away, 1500)
    }

    private val away = Runnable {
        front = false
        N0te.main.removeCallbacks(ticker)
        tell(news(closed = true))
    }

    /** The library is on screen: no notebook open. */
    fun inLibrary() {
        if (mine != null) { mine = null; moved = now(); tellNow() }
    }

    /** A finger or the pen was here. */
    fun touched() { input = now() }

    private fun now() = System.currentTimeMillis()
    private fun used() = maxOf(moved, input).toULong()
    private fun others() = nows.map { FfiNow(it.key, it.value) }

    private val ticker = object : Runnable {
        override fun run() {
            tellNow()
            pair?.let { p -> if (lostAt != 0L && now() - lostAt > 30_000) { endPair(tell = false); toast("${p.name} ist weg") } }
            N0te.main.postDelayed(this, 1000)
        }
    }

    // --- the news --------------------------------------------------------------------------------

    private fun readBattery() {
        if (battery != null && now() - batteryAt < 60_000) return
        batteryAt = now()
        val i = runCatching { app?.registerReceiver(null, android.content.IntentFilter(Intent.ACTION_BATTERY_CHANGED)) }.getOrNull() ?: return
        val level = i.getIntExtra(android.os.BatteryManager.EXTRA_LEVEL, -1)
        val scale = i.getIntExtra(android.os.BatteryManager.EXTRA_SCALE, 100)
        if (level >= 0 && scale > 0) battery = (level * 100 / scale) to (i.getIntExtra(android.os.BatteryManager.EXTRA_PLUGGED, 0) != 0)
    }

    val kind: String get() = if ((app?.resources?.configuration?.smallestScreenWidthDp ?: 800) < 600) "phone" else "tablet"

    private fun news(closed: Boolean) = uniffi.n0te_ffi.togetherNow(kind, if (closed) null else mine, last, battery?.first?.coerceIn(0, 100)?.toUByte(), battery?.second == true, moved.toULong(), closed)

    /** Where this tablet is, told when it changed: a move at once, a view moved on the page every few seconds. */
    private fun tellNow() {
        readBattery()
        val place = where?.invoke()
        val before = mine
        var went = false
        if (place != null) {
            went = before == null || before.notebook != place.notebook || before.sheet != place.sheet
            if (went) { moved = now(); cont.moved(); offer = null }
            // (To 10 s: writing doesn't send news every second.)
            mine = place.copy(at = maxOf(moved, input / 10_000 * 10_000).toULong())
            last = mine
        }
        val json = news(closed = false)
        if (json != sent && (went || now() - sentAt >= 3000)) tell(json)
    }

    private fun tell(json: String) {
        val e = SyncHub.engine ?: return
        sent = json
        sentAt = now()
        N0te.io.execute { runCatching { e.setNow(json) } }
    }

    /** The others' last news, also of those that are off. */
    private fun askNews(then: () -> Unit = {}) {
        val e = SyncHub.engine ?: return
        N0te.background({ e.nows() }) { r -> r.getOrNull()?.let { list -> nows = list.associate { it.device to it.data } }; then() }
    }

    /** The device page shows: what waits for each device. */
    fun refreshPage() {
        val e = SyncHub.engine ?: return
        readBattery()
        askNews()
        N0te.background({ e.waiting() }) { r -> r.getOrNull()?.let { list -> waiting = list.associate { it.device to it.count.toInt() } } }
    }

    // --- Weitermachen ----------------------------------------------------------------------------

    fun takeOffer() {
        val o = cont.take()
        offer = null
        if (o != null) openPlace(FfiPlace(o.notebook, o.title, o.sheet, o.page, o.viewport, o.zoom, 0uL))
    }

    fun dismissOffer() { cont.dismiss(); offer = null }

    /** Opens a place here: its notebook at its page, as it was seen there. */
    fun openPlace(p: FfiPlace) {
        val ctx = app ?: return
        N0te.background({ N0te.library.loadNotebook(p.notebook).use { it.sheetCount() } }) { r ->
            if (r.isFailure) return@background toast("Dieses Notizbuch ist noch nicht hier angekommen")
            moved = now(); cont.moved(); offer = null
            if (showHere?.invoke(p) == true) return@background
            runCatching {
                ctx.startActivity(Intent(ctx, NotebookActivity::class.java).putExtra(NotebookActivity.EXTRA_ID, p.notebook)
                    .apply { if (p.sheet.isNotEmpty()) putExtra(NotebookActivity.EXTRA_SHEET, p.sheet) }
                    .putExtra(NotebookActivity.EXTRA_VIEW, p.viewport.toFloatArray()).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            }.onFailure { Log.w(N0te.TAG, "open place: ${it.message}") }
        }
    }

    // --- the settings ----------------------------------------------------------------------------

    private val topics by lazy { uniffi.n0te_ffi.togetherTopics(false) }

    fun topicSame(id: String): Boolean = state.topics[id] ?: (topics.firstOrNull { it.id == id }?.same == true)

    /** Whether setting [key] is the same on every device ("Gilt für: Alle Geräte"). */
    fun keySame(key: String): Boolean = uniffi.n0te_ffi.togetherTopicOf(key)?.let { state.keys[key] ?: topicSame(it) } == true

    /** The settings of the shared topics as this app has them. */
    fun values(): Map<String, String> {
        val out = HashMap<String, String>()
        for (e in SettingsModel.entries) if (e.key != "spacing" && uniffi.n0te_ffi.togetherTopicOf(e.key) != null) SettingsModel.raw(e.key)?.let { out[e.key] = it }
        out["theme"] = Settings.theme
        for (k in moreKeys) more(k)?.let { out[k] = it }
        return out
    }

    private val moreKeys by lazy { uniffi.n0te_ffi.togetherMoreKeys() }
    private val floats = setOf("grid_size", "dot_spacing", "line_spacing", "laser_size", "web_say_speed")
    private val switches = setOf("hold_pen", "web_lookup")

    /** The values kept beside the index's rows, written as n0te Laptop writes them. */
    fun more(key: String): String? = when (key) {
        // The bar editor's bars (which one is in use stays here) and its own "Gilt für".
        "bars" -> uniffi.n0te_ffi.barsShared(Settings.barsJson)
        "bars_scope" -> Settings.barsScope
        "grid_size" -> SettingsModel.num(Settings.gridSize)
        "dot_spacing" -> SettingsModel.num(Settings.dotSpacing)
        "line_spacing" -> SettingsModel.num(Settings.lineSpacing)
        "new_size" -> Settings.newSize.let { (w, h) -> "${SettingsModel.num(w)}x${SettingsModel.num(h)}" }
        "new_cover" -> Settings.str("new_cover", "page")
        "laser_colour" -> "%08X".format(Laser.own.colour)
        "laser_size" -> SettingsModel.num(Laser.own.size)
        "laser_trail" -> Laser.own.trail
        "hold_tiles" -> Settings.holdTiles
        "hold_pen" -> if (Settings.holdPen) "1" else "0"
        "web_reader_look" -> uniffi.n0te_ffi.webReaderLook(Settings.webReaderLook).key
        "web_lookup" -> if (Settings.webLookup) "1" else "0"
        "web_say_speed" -> SettingsModel.num(Settings.webSaySpeed)
        "web_block_off" -> Settings.webBlockOff
        "video_quality" -> Settings.videoQuality
        else -> if (Settings.has(key)) Settings.str(key, "") else null
    }

    /** A value chosen on another device, set here; true: the screen must be drawn anew. */
    private fun take(ctx: Context, key: String, v: String): Boolean {
        when {
            key == "theme" -> return SettingsModel.apply(ctx, key, v)
            key == "folder_rules" -> { Settings.set(key, v); return Looks.follow(null, ctx) }
            key == "bars" -> takeBars(v)
            key == "new_size" -> size(v)?.let { (w, h) -> Settings.setNewSize(w, h) }
            key in floats -> v.toFloatOrNull()?.takeIf { it.isFinite() }?.let { Settings.set(key, it) }
            key in switches -> Settings.set(key, v == "1")
            key == "web_block_off" -> { Settings.set(key, v); WebBlock.configure(ctx) }
            key == "bars_scope" -> Settings.setBarsScope(v == "all")
            key in moreKeys -> Settings.set(key, v)
            key == "spacing" || SettingsModel.raw(key) == null -> {}
            else -> return SettingsModel.apply(ctx, key, v)
        }
        return false
    }

    /** The bars chosen on another device: the notebook redraws with them, the bar in use here stays. */
    fun takeBars(v: String) { uniffi.n0te_ffi.barsTaken(Settings.barsJson, v)?.let { Settings.setBars(it); Settings.barsFrom.intValue++ } }

    /** "595x842" as a page's size, when it is one. */
    fun size(v: String): kotlin.Pair<Float, Float>? {
        val w = v.substringBefore('x').toFloatOrNull() ?: return null
        val h = v.substringAfter('x', "").toFloatOrNull() ?: return null
        return if (w in 50f..10_000f && h in 50f..10_000f) w to h else null
    }

    /** As handed over last: the values and the own designs. */
    private var put: kotlin.Pair<Map<String, String>, Map<String, String>?>? = null
    private var putting = false
    /** The engine took the settings once since the app started (core `Mine.start`). */
    @Volatile private var greeted = false
    private var again = false
    private val putSoon = Runnable { handOver() }

    /** A setting changed (from anywhere): handed over a moment later. */
    fun settingsSoon() {
        if (app == null) return
        N0te.main.removeCallbacks(putSoon)
        N0te.main.postDelayed(putSoon, 600)
    }

    /**
     * This app's settings to the engine; what was chosen elsewhere comes back and is applied.
     * Applied, they go over again at once: what the app made of them is the answer then, never a
     * choice of this device's.
     */
    private fun handOver(force: Boolean = false) {
        val e = SyncHub.engine ?: return
        if (putting) { again = true; return }
        val values = runCatching { values() }.getOrElse { Log.w(N0te.TAG, "settings: ${it.message}"); return }
        putting = true
        N0te.background({
            val what = values to uniffi.n0te_ffi.togetherDesigns(Themes.folder)
            if (!force && what == put) null else { put = what; uniffi.n0te_ffi.togetherApply(e.settingsPut(uniffi.n0te_ffi.togetherMine(what.first, what.second, !greeted))) }
        }) { r ->
            putting = false
            if (!known) { r.getOrNull()?.let { state = it.copy(values = emptyMap(), designs = emptyMap()) }; known = true; Browser.pushNow() }
            r.onFailure { put = null; Log.w(N0te.TAG, "settings put: ${it.message}") }
            val a = r.getOrNull()
            if (a != null) {
                greeted = true
                state = a.copy(values = emptyMap(), designs = emptyMap())
                if (a.values.isNotEmpty() || a.designs.isNotEmpty()) { apply(a, values); again = false; return@background handOver(force = true) }
            }
            if (again) { again = false; handOver() }
        }
    }

    private fun apply(a: FfiApply, handed: Map<String, String>) {
        val ctx = app ?: return
        val had = values()
        var anew = false
        for ((id, file) in a.designs) uniffi.n0te_ffi.togetherDesign(Themes.folder, id, file)
        if (a.designs.isNotEmpty()) {
            Themes.reloadImported()
            val t = Themes.byId(Settings.theme)
            if (t.json != Ui.theme.json || t.id != Ui.theme.id) { Ui.theme = t; anew = true }
        }
        // Changed here meanwhile: the person's newer choice stays (it goes over next).
        for ((k, v) in a.values) if (had[k] == handed[k]) anew = runCatching { take(ctx, k, v) }.getOrDefault(false) || anew
        applied?.invoke() ?: run { missed = true }
        if (anew) redraw()
    }

    /** The screen in front in its new look, once the pen is off the page. */
    private fun redraw() {
        if (writing?.invoke() == true) { N0te.main.postDelayed({ redraw() }, 1000); return }
        SyncHub.inFront?.recreate()
    }

    /** "Überall gleich" / "Je Gerät" for a topic. */
    fun setTopic(id: String, same: Boolean) {
        // The bar editor's own switch is this topic.
        if (id == "bars") Settings.setBarsScope(same)
        if (topicSame(id) == same) return
        state = state.copy(topics = state.topics + (id to same))
        if (SyncHub.devices.isNotEmpty()) say(Note(if (same) applies() else "Ab jetzt hat jedes Gerät seine eigenen", null))
        // Made the same here: this tablet's values lead (handed over first).
        ask { e, v -> e.settingsPut(uniffi.n0te_ffi.togetherMine(v, uniffi.n0te_ffi.togetherDesigns(Themes.folder), !greeted)); e.settingsTopic(id, same) }
        // The browser's lists go with the topic.
        if (id == "browser") Browser.changed()
    }

    /** "Gilt für" of one setting: all devices, or this tablet's own. */
    fun setKey(key: String, all: Boolean) {
        if (keySame(key) == all) return
        state = state.copy(keys = state.keys + (key to all))
        ask { e, v -> e.settingsPut(uniffi.n0te_ffi.togetherMine(v, uniffi.n0te_ffi.togetherDesigns(Themes.folder), !greeted)); e.settingsKey(key, all) }
    }

    fun setContinue(on: Boolean) {
        state = state.copy(continueOffer = on)
        if (!on) { cont.moved(); offer = null }
        ask { e, _ -> e.settingsSwitch("continue_offer", on) }
    }

    fun setClipEverywhere(on: Boolean) {
        state = state.copy(clipEverywhere = on)
        ask { e, _ -> e.settingsSwitch("clip_everywhere", on) }
    }

    private fun ask(f: (uniffi.n0te_ffi.SyncEngine, Map<String, String>) -> String) {
        val e = SyncHub.engine ?: return
        val values = values()
        N0te.background({ uniffi.n0te_ffi.togetherApply(f(e, values)) }) { r ->
            r.getOrNull()?.let { a -> state = a.copy(values = emptyMap(), designs = emptyMap()) }
            handOver(force = true)
        }
    }

    // --- "Gilt auf 4 Geräten · Rückgängig" --------------------------------------------------------

    private fun applies() = uniffi.n0te_ffi.togetherAppliesLine((SyncHub.devices.size + 1).toUInt(), false)
    private val noteGone = Runnable { note = null }

    private fun say(n: Note) {
        note = n
        N0te.main.removeCallbacks(noteGone)
        N0te.main.postDelayed(noteGone, 8000)
    }

    /** Setting [key] was changed here in the settings (it had [old]): said when it goes everywhere. */
    fun changed(key: String, old: String) {
        if (app == null || SyncHub.devices.isEmpty() || !keySame(key)) return
        say(Note(applies(), key to old))
    }

    /** "Rückgängig": the old value again, here and there. */
    fun undoNote() {
        val (key, old) = note?.undo ?: return
        note = null
        val ctx = app ?: return
        val anew = SettingsModel.apply(ctx, key, old)
        applied?.invoke()
        if (anew) redraw()
    }

    // --- device actions ---------------------------------------------------------------------------

    fun knock(device: String, name: String) {
        val e = SyncHub.engine ?: return
        N0te.background({ e.knock(device) }) { r -> toast(if (r.isSuccess) "Bei $name angeklopft" else "$name ist gerade nicht erreichbar") }
    }

    fun rename(device: String, name: String) {
        val e = SyncHub.engine ?: return
        val n = name.trim().ifEmpty { return }
        N0te.background({ e.renameDevice(device, n) }) { r ->
            r.onFailure { toast("Umbenennen ging nicht: ${it.message}") }
            SyncHub.refreshDevices()
        }
    }

    /** What is open here (or was last), for "dort öffnen". */
    val here: FfiPlace? get() = mine ?: last

    fun openThere(device: String, name: String) {
        val e = SyncHub.engine ?: return
        val p = here ?: return toast("Hier ist gerade kein Notizbuch offen")
        N0te.background({ e.openAt(device, p.notebook, p.sheet, p.viewport, p.zoom) }) { r -> toast(if (r.isSuccess) "$name öffnet „${p.title}“" else "$name ist gerade nicht erreichbar") }
    }

    // --- Kopieren hier, einfügen dort ---------------------------------------------------------------

    /** Whether something copied here goes to the other devices now. */
    fun sharesCopies() = state.clipEverywhere && SyncHub.devices.any { it.online }

    /** Something copied here, to the own devices connected: [png] for any program, the words in it, the ink ([w] × [h] points). */
    fun copied(png: ByteArray, text: String, ink: List<FfiStrokeData>, w: Float, h: Float) {
        val e = SyncHub.engine ?: return
        if (png.isEmpty() && text.isEmpty() && ink.isEmpty()) return
        // (Its own thread: a big picture must not hold up a save.)
        N0te.aside("n0te-copied", { e.sendCopied(png, text, ink, w, h) }) { r -> r.onFailure { Log.w(N0te.TAG, "copied: ${it.message}") } }
    }

    /** Copied on another device: n0te's paste here and Android's clipboard take it (picture and words). */
    private fun took(e: FfiSyncEvent.Copied) {
        val ctx = app ?: return
        if (e.ink.isNotEmpty()) { N0te.clip = Clip(e.ink, RectF(0f, 0f, e.w, e.h)); pasted?.invoke() }
        N0te.background({
            val uri = if (e.png.isEmpty()) null else {
                val f = java.io.File(java.io.File(ctx.cacheDir, "share").apply { mkdirs() }, "n0te-kopiert.png")
                f.writeBytes(e.png)
                androidx.core.content.FileProvider.getUriForFile(ctx, "${ctx.packageName}.files", f)
            }
            val image = if (e.ink.isNotEmpty() || e.png.isEmpty()) null else {
                val o = android.graphics.BitmapFactory.Options().apply { inJustDecodeBounds = true }
                android.graphics.BitmapFactory.decodeByteArray(e.png, 0, e.png.size, o)
                val (w, h) = if (e.w > 0f && e.h > 0f) e.w to e.h else o.outWidth * 0.75f to o.outHeight * 0.75f
                if (o.outWidth > 0) ClipImage(N0te.library.putBlob(e.png), w, h) else null
            }
            uri to image
        }) { r ->
            r.onFailure { Log.w(N0te.TAG, "copied: ${it.message}") }
            val (uri, image) = r.getOrNull() ?: return@background
            image?.let { N0te.clip = Clip(emptyList(), RectF(0f, 0f, it.w, it.h), it); pasted?.invoke() }
            val item = when {
                uri != null -> android.content.ClipData.Item(e.text.ifEmpty { null }, null, uri)
                e.text.isNotEmpty() -> android.content.ClipData.Item(e.text)
                else -> return@background
            }
            val types = listOfNotNull("image/png".takeIf { uri != null }, "text/plain".takeIf { e.text.isNotEmpty() }).toTypedArray()
            runCatching {
                (ctx.getSystemService(Context.CLIPBOARD_SERVICE) as android.content.ClipboardManager).setPrimaryClip(android.content.ClipData("n0te", types, item))
            }.onFailure { Log.w(N0te.TAG, "clipboard: ${it.message}") }
            toast("Von ${e.name} kopiert · in jedem Programm einfügen")
        }
    }

    // --- two views together -------------------------------------------------------------------------

    /** When the pair's other device went (0: it is there). */
    private var lostAt = 0L

    /** [notebook] here and on [device] together from now on; [role] is this tablet's. */
    fun startPair(device: String, name: String, notebook: String, role: Int) {
        val e = SyncHub.engine ?: return
        N0te.io.execute {
            // It opens the notebook; told what it is to do (an n0te before 1.0: it follows).
            runCatching { e.requestOpen(device, notebook); e.setTogether(device, notebook, uniffi.n0te_ffi.togetherMode(role.toUByte()), true); e.setFollow(device, true) }
                .onFailure { Log.w(N0te.TAG, "pair: ${it.message}") }
        }
        lostAt = 0L
        pair = Pair(device, name, notebook, role)
        toast(when (role) { SCREEN -> "$name wird dein Stift: dort schreiben, hier groß"; PEN -> "Schreibfläche für $name: hier schreiben, dort groß"; else -> "Mit $name: ihr folgt einander" })
    }

    fun endPair(tell: Boolean) {
        val p = pair ?: return
        pair = null
        lostAt = 0L
        val e = SyncHub.engine ?: return
        if (tell) N0te.io.execute { runCatching { e.setTogether(p.device, p.notebook, 0u, false); e.setFollow(p.device, false) } }
    }

    private fun asked(e: FfiSyncEvent.Together) {
        val name = SyncHub.nameOf(e.device)
        if (!e.on) {
            if (pair?.device == e.device) { endPair(tell = false); toast("$name: wieder getrennt") }
            return
        }
        N0te.background({ N0te.library.loadNotebook(e.notebook).use { it.sheetCount() } }) { r ->
            if (r.isFailure) {
                toast("Dieses Notizbuch ist noch nicht hier angekommen")
                SyncHub.engine?.let { en -> N0te.io.execute { runCatching { en.setTogether(e.device, e.notebook, 0u, false) } } }
                return@background
            }
            val role = uniffi.n0te_ffi.togetherRole(e.mode).toInt()
            lostAt = 0L
            pair = Pair(e.device, name, e.notebook, role)
            if (e.notebook !in SyncHub.openNotebooks) openPlace(FfiPlace(e.notebook, "", "", 0u, listOf(0f, 0f, 0f, 0f), 0f, 0uL))
            toast(when (role) { PEN -> "Schreibfläche für $name: hier schreiben, dort groß"; SCREEN -> "$name ist jetzt dein Stift"; else -> "Mit $name: ihr folgt einander" })
        }
    }

    // --- the engine's events (SyncHub, main thread) ---------------------------------------------------

    fun onEvent(e: FfiSyncEvent) {
        when (e) {
            is FfiSyncEvent.Now -> {
                nows = nows + (e.device to e.data)
                if (state.continueOffer && pair == null && front) offer = cont.heard(mine, used(), others(), now().toULong(), input.toULong())
            }
            // Chosen on another device: ours over again, what comes back is applied.
            is FfiSyncEvent.Settings -> handOver(force = true)
            is FfiSyncEvent.Knock -> {
                toast("${e.name} klopft an")
                runCatching { SyncHub.inFront?.window?.decorView?.performHapticFeedback(android.view.HapticFeedbackConstants.LONG_PRESS) }
            }
            is FfiSyncEvent.Renamed -> { Settings.set("display_name", e.name); toast("${e.by} hat dieses Gerät „${e.name}“ genannt") }
            is FfiSyncEvent.OpenAt -> {
                toast("${SyncHub.nameOf(e.device)} hat hier ein Notizbuch geöffnet")
                openPlace(FfiPlace(e.notebook, "", e.sheet, 0u, e.viewport, e.zoom, 0uL))
            }
            is FfiSyncEvent.Copied -> took(e)
            is FfiSyncEvent.Together -> asked(e)
            is FfiSyncEvent.DeviceOnline -> { if (pair?.device == e.device.id) lostAt = 0L; sent = null }
            is FfiSyncEvent.DeviceOffline -> if (pair?.device == e.id) lostAt = now()
            else -> {}
        }
    }

    private fun toast(text: String) {
        val ctx = app ?: return
        android.widget.Toast.makeText(ctx, text, android.widget.Toast.LENGTH_SHORT).show()
    }
}
