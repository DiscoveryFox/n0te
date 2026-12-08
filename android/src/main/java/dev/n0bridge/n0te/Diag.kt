package dev.n0bridge.n0te

import android.app.Activity
import android.app.Application
import android.content.Intent
import android.graphics.Bitmap
import android.os.Build
import android.os.Bundle
import android.util.Log
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.PixelCopy
import android.view.Window
import androidx.compose.ui.graphics.toArgb
import androidx.core.content.FileProvider
import java.io.ByteArrayOutputStream
import java.io.File
import java.lang.ref.WeakReference

/**
 * Test mode ("Testmodus" in Settings › Diagnose): a detailed record of what n0te does, to send
 * to the developer when something goes wrong only for this person. While it is on:
 *
 * - every touch and pen contact (down, up, a line per short stretch of moving: where, which
 *   tool, how hard), keys, which screen is in front, every button pressed (Btn), errors;
 * - a picture of the screen about once a second while it changes ([PixelCopy], at most 960 px
 *   wide), so the record plays back almost like a screen recording;
 * - the Rust side adds sync and cloud events (the same record, `n0te_platform::diag`).
 *
 * [share] packs it into one zip (with a viewer: open index.html) plus the device's facts, the
 * app's own log and crash reports, and opens the share sheet (WhatsApp, mail …).
 */
object Diag {
    @Volatile var on = false
        private set
    private lateinit var app: Application
    private var front: WeakReference<Activity>? = null
    private var lastFrameHash = 0L
    private var framing = false

    fun init(app: Application) {
        this.app = app
        runCatching { uniffi.n0te_ffi.diagInit(File(app.cacheDir, "diag").absolutePath) }.onFailure { Log.w(N0te.TAG, "diag: ${it.message}") }
        on = runCatching { uniffi.n0te_ffi.diagEnabled() }.getOrDefault(false)
        app.registerActivityLifecycleCallbacks(lifecycle)
        val previous = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { t, e ->
            if (on) runCatching { uniffi.n0te_ffi.diagLog("error:absturz", "${t.name}: ${Log.getStackTraceString(e).take(3000)}") }
            previous?.uncaughtException(t, e)
        }
        if (on) startFrames()
        startWatch()
    }

    /** How long test mode stays on when switched on (minutes; 0: until switched off). On already: the new limit counts from now. */
    var minutes: Int
        get() = Settings.str("diag_minutes", "60").toIntOrNull() ?: 60
        set(v) {
            Settings.set("diag_minutes", v.toString())
            if (on) runCatching { uniffi.n0te_ffi.diagSetEnabledFor(true, v.toUInt()) }
            refreshOverlay()
        }

    fun setEnabled(v: Boolean) {
        runCatching { uniffi.n0te_ffi.diagSetEnabledFor(v, minutes.toUInt()) }.onFailure { Log.w(N0te.TAG, "diag: ${it.message}") }
        on = v
        reminded = 0
        banner = null
        if (v) {
            log("diag", deviceFacts().replace("\n", " · "))
            startFrames()
            startWatch()
        }
        refreshOverlay()
    }

    /** While on: (started, ends) in unix ms, ends 0 without a limit. */
    fun times(): Pair<Long, Long>? = runCatching { uniffi.n0te_ffi.diagTimes() }.getOrNull()?.takeIf { it.size == 2 }?.let { it[0].toLong() to it[1].toLong() }

    // --- time limit, chip and reminders -----------------------------------------------------

    private var reminded = 0L
    private var watching = false
    /** The banner over every screen: what it says, and whether "Ausschalten" goes with it. */
    private var banner: Pair<String, Boolean>? = null
    private const val OVERLAY = "n0te-diag-overlay"

    /** Every 15 s while on: the chip's minutes, a reminder every five minutes, and when the time ran out (off for every process), the offer to share. */
    private fun startWatch() {
        if (watching) return
        watching = true
        N0te.main.post(object : Runnable {
            override fun run() {
                val t = times()
                if (t == null) {
                    on = false
                    watching = false
                    if (runCatching { uniffi.n0te_ffi.diagTakeExpired() }.getOrDefault(0uL) > 0uL) banner = "Testmodus ist abgelaufen und jetzt aus." to false
                    refreshOverlay()
                    return
                }
                val mark = (System.currentTimeMillis() - t.first) / 60_000 / 5 * 5
                if (mark >= 5 && mark > reminded) {
                    reminded = mark
                    banner = "Testmodus läuft seit $mark min – er zeichnet alles auf, was n0te tut" to true
                }
                refreshOverlay()
                N0te.main.postDelayed(this, 15_000)
            }
        })
    }

    /** The chip (while on) and the banner, laid over the screen in front (any activity). */
    fun refreshOverlay() {
        val a = front?.get() ?: return
        val root = a.window?.decorView as? android.widget.FrameLayout ?: return
        root.findViewWithTag<android.view.View>(OVERLAY)?.let { root.removeView(it) }
        val t = if (on) times() else null
        val b = banner
        if (t == null && b == null) return
        val dp = a.resources.displayMetrics.density
        fun px(v: Int) = (v * dp).toInt()
        fun pill(v: android.view.View) {
            v.background = android.graphics.drawable.GradientDrawable().apply { cornerRadius = px(18).toFloat(); setColor(Ui.Bar.toArgb()); setStroke(px(1), Ui.Border.toArgb()) }
        }
        fun label(text: String, size: Float, color: Int) = android.widget.TextView(a).apply { this.text = text; textSize = size; setTextColor(color) }
        fun action(text: String, strong: Boolean, onClick: () -> Unit) = label(text, 14f, if (strong) Ui.Red.toArgb() else Ui.Chalk.toArgb()).apply {
            setPadding(px(10), px(6), px(10), px(6))
            setOnClickListener { log("ui", "Testmodus-Hinweis: $text"); onClick() }
        }
        val box = android.widget.LinearLayout(a).apply { orientation = android.widget.LinearLayout.VERTICAL; tag = OVERLAY }
        if (b != null) {
            val row = android.widget.LinearLayout(a).apply {
                orientation = android.widget.LinearLayout.HORIZONTAL
                gravity = android.view.Gravity.CENTER_VERTICAL
                setPadding(px(16), px(4), px(6), px(4))
                pill(this)
            }
            row.addView(label(b.first, 13f, Ui.Chalk.toArgb()), android.widget.LinearLayout.LayoutParams(0, android.view.ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
            if (b.second) row.addView(action("Ausschalten", false) { setEnabled(false) })
            row.addView(action("Protokoll teilen", true) { banner = null; refreshOverlay(); share(a) { err -> if (err != null) android.widget.Toast.makeText(a, err, android.widget.Toast.LENGTH_LONG).show() } })
            row.addView(action("×", false) { banner = null; refreshOverlay() })
            box.addView(row, android.widget.LinearLayout.LayoutParams(px(560).coerceAtMost(root.width - px(32)).coerceAtLeast(px(200)), android.view.ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = px(8) })
        }
        if (t != null) {
            val left = if (t.second > 0) " · noch ${(t.second - System.currentTimeMillis()).coerceAtLeast(0) / 60_000 + 1} min" else ""
            val chip = label("● Testmodus$left", 12f, Ui.Chalk.toArgb()).apply {
                setPadding(px(12), px(5), px(12), px(5))
                pill(this)
                setOnClickListener { a.startActivity(Intent(a, SettingsActivity::class.java).putExtra(SettingsActivity.EXTRA_SECTION, "diag")) }
            }
            box.addView(chip, android.widget.LinearLayout.LayoutParams(android.view.ViewGroup.LayoutParams.WRAP_CONTENT, android.view.ViewGroup.LayoutParams.WRAP_CONTENT))
        }
        // Bottom left, clear of the system bars.
        val insets = androidx.core.view.ViewCompat.getRootWindowInsets(root)?.getInsets(androidx.core.view.WindowInsetsCompat.Type.systemBars())
        root.addView(box, android.widget.FrameLayout.LayoutParams(android.view.ViewGroup.LayoutParams.WRAP_CONTENT, android.view.ViewGroup.LayoutParams.WRAP_CONTENT, android.view.Gravity.BOTTOM or android.view.Gravity.START).apply {
            leftMargin = px(16) + (insets?.left ?: 0)
            bottomMargin = px(16) + (insets?.bottom ?: 0)
        })
    }

    fun log(category: String, message: String) {
        if (on) runCatching { uniffi.n0te_ffi.diagLog(category, message) }
    }

    /** (events, pictures, bytes) recorded so far. */
    fun summary(): List<Long> = runCatching { uniffi.n0te_ffi.diagSummary().map { it.toLong() } }.getOrDefault(listOf(0, 0, 0))

    private fun deviceFacts(): String {
        val version = runCatching { app.packageManager.getPackageInfo(app.packageName, 0).versionName }.getOrNull() ?: "?"
        val dm = app.resources.displayMetrics
        return "n0te $version\n${Build.MANUFACTURER} ${Build.MODEL} (${Build.DEVICE})\nAndroid ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT})\n" +
            "Bildschirm ${dm.widthPixels}×${dm.heightPixels} px, ${dm.densityDpi} dpi\nDesign ${Settings.theme}"
    }

    // --- what happens on screen ------------------------------------------------------------

    private val lifecycle = object : Application.ActivityLifecycleCallbacks {
        override fun onActivityCreated(a: Activity, b: Bundle?) {
            val w = a.window
            if (w.callback !is Watch) w.callback = Watch(w.callback, a.javaClass.simpleName)
            log("screen", "${a.javaClass.simpleName} geöffnet")
        }
        override fun onActivityResumed(a: Activity) {
            front = WeakReference(a)
            log("screen", "${a.javaClass.simpleName} vorne")
            // The chip and a banner follow to the screen in front.
            if (on || banner != null) a.window?.decorView?.post { refreshOverlay() }
        }
        override fun onActivityPaused(a: Activity) = log("screen", "${a.javaClass.simpleName} pausiert")
        override fun onActivityDestroyed(a: Activity) = log("screen", "${a.javaClass.simpleName} geschlossen")
        override fun onActivityStarted(a: Activity) {}
        override fun onActivityStopped(a: Activity) {}
        override fun onActivitySaveInstanceState(a: Activity, b: Bundle) {}
    }

    /** Passes everything on, noting touches and keys on the way. */
    private class Watch(private val inner: Window.Callback, private val screen: String) : Window.Callback by inner {
        private var lastMove = 0L
        private var moves = 0

        override fun dispatchTouchEvent(e: MotionEvent): Boolean {
            if (on) note(e)
            return inner.dispatchTouchEvent(e)
        }

        override fun dispatchKeyEvent(e: KeyEvent): Boolean {
            if (on && e.action == KeyEvent.ACTION_DOWN) log("key", "$screen ${KeyEvent.keyCodeToString(e.keyCode)}${if (e.isCtrlPressed) " +Strg" else ""}${if (e.isShiftPressed) " +Umschalt" else ""}")
            return inner.dispatchKeyEvent(e)
        }

        private fun note(e: MotionEvent) {
            val i = e.actionIndex
            val tool = when (e.getToolType(i)) {
                MotionEvent.TOOL_TYPE_STYLUS -> "Stift"
                MotionEvent.TOOL_TYPE_ERASER -> "Radierer-Ende"
                MotionEvent.TOOL_TYPE_FINGER -> "Finger"
                MotionEvent.TOOL_TYPE_MOUSE -> "Maus"
                else -> "?"
            }
            val what = when (e.actionMasked) {
                MotionEvent.ACTION_DOWN -> "runter"
                MotionEvent.ACTION_POINTER_DOWN -> "weiterer Finger runter"
                MotionEvent.ACTION_UP -> "hoch"
                MotionEvent.ACTION_POINTER_UP -> "ein Finger hoch"
                MotionEvent.ACTION_CANCEL -> "abgebrochen"
                MotionEvent.ACTION_MOVE -> {
                    moves += 1 + e.historySize
                    val now = e.eventTime
                    if (now - lastMove < 120) return
                    lastMove = now
                    "zieht (${moves} Punkte)".also { moves = 0 }
                }
                MotionEvent.ACTION_HOVER_MOVE -> return
                else -> return
            }
            val buttons = if (e.buttonState != 0) " Tasten=${e.buttonState}" else ""
            log("touch", "$screen $tool $what x=${e.getX(i).toInt()} y=${e.getY(i).toInt()} Druck=${"%.2f".format(e.getPressure(i))} Kontakte=${e.pointerCount}$buttons")
        }
    }

    // --- pictures of the screen ------------------------------------------------------------

    private fun startFrames() {
        if (framing) return
        framing = true
        N0te.main.postDelayed(object : Runnable {
            override fun run() {
                if (!on) {
                    framing = false
                    return
                }
                takeFrame()
                N0te.main.postDelayed(this, 1000)
            }
        }, 500)
    }

    private fun takeFrame() {
        val a = front?.get() ?: return
        if (a.isFinishing || a.isDestroyed || !a.hasWindowFocus()) return
        val v = a.window.decorView
        if (v.width <= 0 || v.height <= 0) return
        val k = minOf(1f, 960f / v.width)
        val bmp = Bitmap.createBitmap((v.width * k).toInt().coerceAtLeast(1), (v.height * k).toInt().coerceAtLeast(1), Bitmap.Config.ARGB_8888)
        runCatching {
            PixelCopy.request(a.window, bmp, { r ->
                if (r != PixelCopy.SUCCESS) { bmp.recycle(); return@request }
                Thread {
                    // Only a picture that changed is kept (most seconds nothing moves).
                    var h = 1469598103934665603L
                    val px = IntArray(bmp.width)
                    for (y in 0 until bmp.height step 7) {
                        bmp.getPixels(px, 0, bmp.width, 0, y, bmp.width, 1)
                        for (x in px.indices step 5) { h = (h xor px[x].toLong()) * 1099511628211L }
                    }
                    if (h != lastFrameHash) {
                        lastFrameHash = h
                        val out = ByteArrayOutputStream()
                        bmp.compress(Bitmap.CompressFormat.JPEG, 60, out)
                        runCatching { uniffi.n0te_ffi.diagFrame(out.toByteArray()) }
                    }
                    bmp.recycle()
                }.start()
            }, N0te.main)
        }.onFailure { bmp.recycle() }
    }

    // --- sharing ---------------------------------------------------------------------------

    /** Packs the record (plus device facts, the app's log, crash reports) and opens the share sheet. */
    fun share(a: Activity, done: (String?) -> Unit) {
        log("diag", "Protokoll wird geteilt")
        Thread {
            val r = runCatching {
                val names = ArrayList<String>()
                val contents = ArrayList<ByteArray>()
                names += "geraet.txt"; contents += deviceFacts().toByteArray()
                // The app's own log (this process only): what Android and the libraries said.
                runCatching {
                    val p = ProcessBuilder("logcat", "-d", "-v", "threadtime", "--pid=${android.os.Process.myPid()}").redirectErrorStream(true).start()
                    val bytes = p.inputStream.readBytes()
                    p.waitFor()
                    names += "logcat.txt"; contents += if (bytes.size > 4_000_000) bytes.copyOfRange(bytes.size - 4_000_000, bytes.size) else bytes
                }
                CrashLog.dir(a).listFiles()?.forEach { f -> names += "absturz/${f.name}"; contents += f.readBytes() }
                // The settings (not tokens or codes), to see what was switched on.
                names += "einstellungen.txt"; contents += Settings.dump().lines().filterNot { it.contains("token", true) || it.contains("code", true) }.joinToString("\n").toByteArray()
                SyncHub.engine?.let { e ->
                    runCatching { names += "cloud-status.json"; contents += redact(e.cloudCommand(listOf("status"))).toByteArray() }
                }
                val dir = File(a.cacheDir, "share").apply { mkdirs() }
                File(uniffi.n0te_ffi.diagExport(dir.absolutePath, names, contents))
            }
            N0te.main.post {
                r.onSuccess { f ->
                    val uri = FileProvider.getUriForFile(a, "${a.packageName}.files", f)
                    val send = Intent(Intent.ACTION_SEND).setType("application/zip")
                        .putExtra(Intent.EXTRA_STREAM, uri)
                        .putExtra(Intent.EXTRA_SUBJECT, "n0te Protokoll")
                        .putExtra(Intent.EXTRA_TEXT, "n0te-Protokoll aus dem Testmodus (${Build.MODEL}). Zum Ansehen: Zip öffnen, index.html im Browser.")
                        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                    runCatching { a.startActivity(Intent.createChooser(send, "Protokoll teilen")) }
                    done(null)
                }.onFailure { done(it.message ?: "Fehlgeschlagen") }
            }
        }.start()
    }

    /** No e-mail addresses or folder paths in a shared record. */
    private fun redact(json: String): String = runCatching {
        val o = org.json.JSONObject(json)
        val list = o.optJSONArray("accounts")
        if (list != null) for (i in 0 until list.length()) {
            val acc = list.getJSONObject(i)
            for (k in listOf("label", "path")) {
                val s = acc.optString(k)
                acc.put(k, if (s.contains('@')) "${s.first()}…@${s.substringAfter('@')}" else "…")
            }
        }
        o.toString()
    }.getOrDefault("")
}
