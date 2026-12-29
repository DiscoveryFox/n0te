package dev.n0bridge.n0te

import android.content.Context
import android.content.SharedPreferences
import android.util.Log
import org.json.JSONArray
import org.json.JSONObject
import uniffi.n0te_ffi.SyncEngine

/**
 * This app's configuration for the cloud: the settings, the pens and favourites, the own designs,
 * which videos sync, how the cloud itself is set. It goes to the sync engine whenever it changed
 * (n0te-cloud puts it into this device's sealed head and into every backup) and comes back at a
 * first start ([Welcome]) or out of a backup (Einstellungen › Cloud & Backup).
 */
object AppConfig {
    /** Only configurations of this app are taken over (core n0te-cloud `AppConfig::kind`). */
    const val KIND = "android"
    private val FILES = listOf("settings", "tools")

    /**
     * What stays on this device: keys to accounts, what n0te did here (updates found, news seen,
     * questions asked), where the browser was, files of this device's storage.
     */
    private val HERE = setOf(
        "update_token", "update_found", "update_last", "changelog_seen", "welcome_done", "welcome_begun", "settings_log", "pdf_used", "diag_minutes",
        "friends_looked", "friends_refused", "friends_notify_asked", "web_history", "web_recent", "web_tabs", "web_downloads", "welcome_after",
    )
    /** Of these, what comes back with the whole device ([DEVICE]), not with the configuration. */
    private val WHOLE = setOf("friends_looked", "friends_refused", "friends_notify_asked", "pdf_used", "web_history", "web_recent", "web_tabs", "web_downloads")
    private const val DEVICE = "device"
    private val SECRET = Regex("token|secret|passw|credential|api_?key", RegexOption.IGNORE_CASE)

    /** Whether preference [key] belongs to the configuration. */
    fun goes(key: String) = key !in HERE && !SECRET.containsMatchIn(key)

    /** A preference with its type, as text ("b1", "f0.5", "i3", "l9", "sWort"); null: not one of these. */
    fun pack(v: Any?): String? = when (v) {
        is Boolean -> if (v) "b1" else "b0"
        is Float -> "f$v"
        is Int -> "i$v"
        is Long -> "l$v"
        is String -> "s$v"
        else -> null
    }

    fun unpack(s: String): Any? {
        val v = s.drop(1)
        return when (s.firstOrNull()) {
            'b' -> v == "1"
            'f' -> v.toFloatOrNull()?.takeIf { it.isFinite() }
            'i' -> v.toIntOrNull()
            'l' -> v.toLongOrNull()
            's' -> v
            else -> null
        }
    }

    /** What has to change in preferences [now] so they are the configuration's [then]: null takes a key out. */
    fun changes(now: Map<String, Any?>, then: Map<String, String>): Map<String, Any?> {
        val out = LinkedHashMap<String, Any?>()
        for (k in now.keys) if (goes(k) && k !in then) out[k] = null
        for ((k, s) in then) if (goes(k)) unpack(s)?.let { if (now[k] != it) out[k] = it }
        return out
    }

    // --- to the cloud ----------------------------------------------------------------------------

    private var app: Context? = null
    // (Android keeps only weak references to listeners.)
    private val listener = SharedPreferences.OnSharedPreferenceChangeListener { _, _ -> soon() }
    private val later = Runnable { val e = SyncHub.engine; if (e != null) N0te.aside("n0te-config", { send(e) }) { } }

    /** What n0te-cloud saves of this app beside the library (`repo::whole`): folders below filesDir. */
    fun folders(files: java.io.File) = mapOf(DEVICE to DEVICE, "webmarks" to "webmarks", "thumbs" to "thumbs", "web-pdfs" to "web-pdfs", "videos" to "videos/incoming").mapValues { java.io.File(files, it.value).path }

    /** Tells the engine of them; from then on everything of this device can go to the cloud, or come from there. */
    fun whole(e: SyncEngine) {
        val ctx = app ?: return
        runCatching { e.cloudCommand(listOf("whole", JSONObject().put("model", android.os.Build.MODEL).put("dirs", JSONObject(folders(ctx.filesDir))).toString())) }
            .onFailure { Log.w(N0te.TAG, "whole: ${it.message}") }
    }

    private fun wholeFile(ctx: Context) = java.io.File(ctx.filesDir, "$DEVICE/prefs.json")

    private fun writeWhole(ctx: Context) {
        val text = sorted(prefs(ctx, FILES[0]).all.filterKeys { it in WHOLE }.mapNotNull { (k, v) -> pack(v)?.let { k to it } }.toMap()).toString()
        val f = wholeFile(ctx)
        if (f.isFile && f.readText() == text) return
        f.parentFile?.mkdirs()
        val half = java.io.File(f.path + ".tmp")
        half.writeText(text)
        half.renameTo(f)
    }

    /** First thing at the app's start: a device fetched from the cloud takes its place, before anything reads a file of it. */
    fun deviceInPlace(ctx: Context) {
        val came = runCatching { uniffi.n0te_ffi.deviceInPlace(java.io.File(ctx.filesDir, "library").path) }.onFailure { Log.e(N0te.TAG, "device: ${it.message}") }.getOrDefault(false)
        if (!came) return
        runCatching {
            val e = prefs(ctx, FILES[0]).edit()
            for ((k, s) in strings(JSONObject(wholeFile(ctx).readText()))) if (k in WHOLE) put(e, k, unpack(s) ?: continue)
            e.commit()
        }.onFailure { Log.w(N0te.TAG, "device prefs: ${it.message}") }
    }

    private fun put(e: SharedPreferences.Editor, k: String, v: Any?) {
        when (v) {
            null -> e.remove(k)
            is Boolean -> e.putBoolean(k, v)
            is Float -> e.putFloat(k, v)
            is Int -> e.putInt(k, v)
            is Long -> e.putLong(k, v)
            is String -> e.putString(k, v)
        }
    }

    /** At the app's start: follows the preferences from here on. */
    fun init(ctx: Context) {
        app = ctx.applicationContext
        for (f in FILES) prefs(ctx, f).registerOnSharedPreferenceChangeListener(listener)
    }

    private fun prefs(ctx: Context, file: String) = ctx.getSharedPreferences(file, Context.MODE_PRIVATE)

    /** Something of the configuration changed (from anywhere): handed over a few seconds later. */
    fun soon() {
        if (app == null) return
        N0te.main.removeCallbacks(later)
        N0te.main.postDelayed(later, 3_000)
    }

    /** Hands the configuration to the engine now (not on the main thread). Not before the first start's question is answered: a fresh app's defaults are nobody's configuration. */
    @Synchronized
    fun send(e: SyncEngine) {
        val ctx = app ?: return
        if (!Settings.welcomed) return
        runCatching {
            val cloud = JSONObject(e.cloudCommand(listOf("status")))
            // The first start was passed over before the engine ran: an account left waiting works from now on (its notebooks stay in the cloud).
            val accounts = cloud.optJSONArray("accounts")
            for (i in 0 until (accounts?.length() ?: 0)) accounts!!.getJSONObject(i).let { if (it.optBoolean("setup")) e.cloudCommand(listOf("setup", it.optString("id"), "off")) }
            e.cloudCommand(listOf("config", KIND, build(ctx, cloud)))
            writeWhole(ctx)
        }
            .onFailure { Log.w(N0te.TAG, "config: ${it.message}"); Diag.log("cloud", "Einstellungen nicht gesichert: ${it.message}") }
    }

    private fun sorted(m: Map<String, String>) = JSONObject().apply { m.toSortedMap().forEach { (k, v) -> put(k, v) } }

    private fun build(ctx: Context, cloud: JSONObject): String {
        val o = JSONObject().put("v", 1)
        for (f in FILES) o.put(f, sorted(prefs(ctx, f).all.filterKeys(::goes).mapNotNull { (k, v) -> pack(v)?.let { k to it } }.toMap()))
        uniffi.n0te_ffi.togetherDesigns(Themes.folder)?.let { o.put("designs", sorted(it)) }
        o.put("videos", uniffi.n0te_ffi.videoSyncGet(N0te.root.absolutePath))
        val accounts = cloud.optJSONArray("accounts") ?: JSONArray()
        o.put("accounts", JSONArray().apply {
            for (i in 0 until accounts.length()) {
                val a = accounts.getJSONObject(i)
                put(JSONObject().apply { for (k in listOf("kind", "label") + ACCOUNT) put(k, a.opt(k)) })
            }
        })
        val g = cloud.optJSONObject("settings") ?: JSONObject()
        o.put("cloud", JSONObject().apply { for (k in CLOUD) put(k, g.opt(k)) })
        return o.toString()
    }

    private val ACCOUNT = listOf("sync", "backup", "blobs", "backup_on_update", "every_h", "retention")
    private val CLOUD = listOf("share_accounts", "wifi_only", "pull_every_s", "push_after_s")

    // --- from the cloud --------------------------------------------------------------------------

    private fun strings(o: JSONObject?): Map<String, String> = o?.keys()?.asSequence()?.associateWith { o.optString(it) }.orEmpty()

    /**
     * Takes configuration [data] over (main thread); the caller draws its screen anew. How the
     * cloud was set comes back as commands for [cloud] (`status`'s accounts), "sync" last.
     */
    fun apply(ctx: Context, data: String, cloud: JSONObject?): List<List<String>> {
        val o = JSONObject(data)
        for (f in FILES) {
            val then = o.optJSONObject(f) ?: continue
            val p = prefs(ctx, f)
            val e = p.edit()
            for ((k, v) in changes(p.all, strings(then))) put(e, k, v)
            e.commit()
        }
        for ((id, file) in strings(o.optJSONObject("designs"))) if (file.isNotEmpty()) uniffi.n0te_ffi.togetherDesign(Themes.folder, id, file)
        o.optString("videos").takeIf { it.isNotEmpty() }?.let { v -> runCatching { uniffi.n0te_ffi.videoSyncSet(N0te.root.absolutePath, v) } }
        reload(ctx)
        val out = ArrayList<List<String>>()
        val g = o.optJSONObject("cloud") ?: JSONObject()
        fun word(v: Any) = when (v) { true -> "on"; false -> "off"; else -> v.toString() }
        for (k in CLOUD) if (!g.isNull(k)) out += listOf("set-global", k, word(g.get(k)))
        val was = o.optJSONArray("accounts") ?: JSONArray()
        val now = cloud?.optJSONArray("accounts") ?: JSONArray()
        for (i in 0 until now.length()) {
            val a = now.getJSONObject(i)
            val b = (0 until was.length()).map { was.getJSONObject(it) }.firstOrNull { it.optString("kind") == a.optString("kind") && it.optString("label") == a.optString("label") } ?: continue
            for (k in ACCOUNT.drop(1) + "sync") if (!b.isNull(k) && b.optString(k) != "custom") out += listOf("set", a.optString("id"), k, word(b.get(k)))
        }
        return out
    }

    /** Everything that keeps a setting in memory reads it again. */
    private fun reload(ctx: Context) {
        Settings.load(ctx)
        Settings.setLeftHanded(Settings.leftHanded)
        Settings.barsFrom.intValue++
        Tools.load(ctx)
        Pencil.refresh()
        Themes.reloadImported()
        Ui.plainFirst = Settings.plainFirst
        Ui.theme = Themes.byId(Settings.theme)
        Looks.follow(null, ctx)
        uniffi.n0te_ffi.webSourcesShown(Settings.webSources)
        runCatching { WebBlock.configure(ctx) }
        SyncHub.setShareView(Settings.shareView)
        PersonName.apply()
        Together.restored()
    }
}
