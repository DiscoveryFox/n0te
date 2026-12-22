package dev.n0bridge.n0te

import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.io.File
import java.util.concurrent.atomic.AtomicBoolean
import uniffi.n0te_ffi.FfiPageVideo
import uniffi.n0te_ffi.FfiYtEntry
import uniffi.n0te_ffi.FfiYtFile
import uniffi.n0te_ffi.FfiYtInfo

/** Where a download is (0.52.0: all of it in the background). */
enum class DlPhase { TOOLS, SEARCH, SEVERAL, LOAD, JOIN, DONE, FAILED }

/** One download: its line in the downloads' list (the ring) and its notifications. */
class VideoJob(val id: Int, title: String, val url: String, val quality: String, val stop: AtomicBoolean) {
    var title by mutableStateOf(title)
    var phase by mutableStateOf(DlPhase.SEARCH)
    var fraction by mutableFloatStateOf(0f)
    /** Bytes per second (0: unknown); seconds still (-1: unknown). */
    var speed by mutableDoubleStateOf(0.0)
    var eta by mutableLongStateOf(-1L)
    /** The finished file, or why not. */
    var file by mutableStateOf<File?>(null)
    var error by mutableStateOf<String?>(null)
    var bytes by mutableLongStateOf(0L)
    /** yt-dlp found several videos (a page with more than one, a playlist): to tick, then each its own download. */
    var entries by mutableStateOf<List<FfiYtEntry>>(emptyList())
    val picked = mutableStateListOf<Int>()
    /** Working (not waiting for a pick, not finished). */
    val running get() = phase == DlPhase.TOOLS || phase == DlPhase.SEARCH || phase == DlPhase.LOAD || phase == DlPhase.JOIN
    /** Started from a video's panel: (notebook, video) the file goes to when done. */
    var target: Pair<String, String>? = null
    /** Being put into a notebook; put there: (notebook, video). */
    var attaching by mutableStateOf(false)
    var attached by mutableStateOf<Pair<String, String>?>(null)
    /** yt-dlp was updated once for it (a site changed). */
    var retried = false
}

/** "Video herunterladen" (0.52.0): a small menu at its button — the page's videos to tick, the quality — then everything in the background. */
class DlSheet(val videos: List<FfiPageVideo>, val pageUrl: String, val pageTitle: String, val target: Pair<String, String>? = null) {
    val picked = mutableStateListOf<Int>().apply {
        if (videos.isNotEmpty()) add(videos.indexOfFirst { it.playing }.takeIf { it >= 0 } ?: 0)
    }
    var quality by mutableStateOf(Settings.videoQuality)
    /** "quality": its list is shown. */
    var page by mutableStateOf<String?>(null)
    var noticed by mutableStateOf(Settings.videoNotice)

    /** What goes to yt-dlp: (address, title) per ticked video; the page itself when it has none listed. */
    fun items(): List<Pair<String, String>> =
        if (videos.size <= 1) listOf((videos.firstOrNull()?.downloadUrl ?: pageUrl) to (videos.firstOrNull()?.title?.ifEmpty { null } ?: pageTitle))
        else picked.sorted().mapNotNull { i -> videos.getOrNull(i)?.let { v -> v.downloadUrl to VideoDlText.name(v, i, pageTitle) } }
}

/** Texts of a download (pure: JVM tests). */
object VideoDlText {
    fun clock(s: Long): String = if (s >= 3600) "%d:%02d:%02d".format(s / 3600, s / 60 % 60, s % 60) else "%d:%02d".format(s / 60, s % 60)

    /** The line under a running download's bar. */
    fun progress(fraction: Float, speed: Double, eta: Long, joining: Boolean): String {
        if (joining) return "Bild und Ton werden zusammengefügt …"
        val b = StringBuilder("${(fraction * 100).toInt()} %")
        if (speed > 0) b.append(" · ${uniffi.n0te_ffi.ytdlpSizeText(speed.toLong().toULong())}/s")
        if (eta >= 0) b.append(" · noch ${clock(eta)}")
        return b.toString()
    }

    /** What a download is at, in a word or a few (the list, the notification). */
    fun line(phase: DlPhase, fraction: Float, speed: Double, eta: Long, found: Int, bytes: Long, error: String?): String = when (phase) {
        DlPhase.TOOLS -> if (fraction > 0f) "yt-dlp wird geladen … ${(fraction * 100).toInt()} %" else "yt-dlp wird geladen …"
        DlPhase.SEARCH -> "Video wird gesucht …"
        DlPhase.SEVERAL -> "$found Videos gefunden: wähle aus"
        DlPhase.LOAD -> progress(fraction, speed, eta, false)
        DlPhase.JOIN -> progress(fraction, speed, eta, true)
        DlPhase.DONE -> "Fertig · ${uniffi.n0te_ffi.ytdlpSizeText(bytes.toULong())}"
        DlPhase.FAILED -> error ?: "Fehlgeschlagen"
    }

    fun line(j: VideoJob) = line(j.phase, j.fraction, j.speed, j.eta, j.entries.size, j.bytes, j.error)

    /** A page's video in the list: its title, else "Video 2". */
    fun name(v: FfiPageVideo, i: Int, page: String): String = v.title.ifEmpty { if (i == 0 && page.isNotEmpty()) page else "Video ${i + 1}" }

    /** The small line under it: how long, where from. */
    fun about(v: FfiPageVideo): String = listOfNotNull(v.duration.takeIf { it > 0 }?.let { clock(it.toLong()) }, v.host.takeIf { it.isNotEmpty() }).joinToString(" · ")

    /** Why a step failed, for people ("" from the core: taken). */
    fun problem(key: String): String = when (key) {
        "playlist" -> "Keine Videos in der Liste gefunden"
        "live" -> "Live-Videos lassen sich erst nach dem Ende herunterladen"
        "protected" -> "Dieses Video ist kopiergeschützt (DRM)"
        "not_web" -> "Nur Webseiten (http, https)"
        "no_format" -> "Kein passendes Format gefunden"
        "missing" -> "Keine Videodatei angekommen"
        "not_media" -> "Die Datei ist kein Video"
        "too_short" -> "Das Video ist unvollständig"
        else -> "Die Antwort von yt-dlp war nicht lesbar"
    }

    /** The qualities offered, as the core names them (key, label). */
    val qualities = listOf("360" to "360p", "720" to "720p", "1080" to "1080p", "best" to "Beste", "audio" to "Nur Ton")

    fun qualityLabel(key: String) = qualities.firstOrNull { it.first == key }?.second ?: key
}

/**
 * Video downloads on the tablet (0.52.0): started from a small menu, then all of it in the
 * background — the tools when missing, yt-dlp's question, the download, picture and sound
 * joined — shown by the ring (its list) and by notifications (how far; done or why not). A
 * foreground service keeps the app alive while one works. What is decided comes from the core
 * (FFI `ytdlp*`); YtDlp runs it.
 */
object VideoDl {
    val jobs = mutableStateListOf<VideoJob>()
    /** The tools being downloaded from the settings: bytes so far and in all (null: not now). */
    var tools by mutableStateOf<Pair<Long, Long>?>(null)
    private var toolsStop = AtomicBoolean(false)
    private val toolsLock = Any()
    var status by mutableStateOf<YtDlp.Status?>(null)
    /** The settings screen redraws when this changes. */
    var tick by mutableIntStateOf(0)
    /** Finished, failed or waiting downloads not looked at yet (the ring's dot). */
    var unseen by mutableIntStateOf(0)
    private var next = 0
    private lateinit var app: Context
    /** The notebook screen puts a finished download into a notebook (set while it is shown). */
    var attacher: ((VideoJob) -> Unit)? = null

    private fun now() = System.currentTimeMillis()
    private fun post(f: () -> Unit) { N0te.main.post(f) }

    fun refresh(ctx: Context) {
        app = ctx.applicationContext
        // Older yt-dlp copies after an update (none is in use while nothing downloads).
        if (jobs.none { it.running } && tools == null) YtDlp.tidy(app)
        status = YtDlp.status(app)
        tick++
    }

    private fun toast(s: String) = android.widget.Toast.makeText(app, s, android.widget.Toast.LENGTH_SHORT).show()

    fun understood() = Settings.set("video_notice", true)

    /** The ring was opened: what ended is seen. */
    fun seen() { unseen = 0 }

    /** "Laden": one download per video [items] (address, title), in quality [quality]; [target]: from a video's panel. */
    fun start(activity: Activity, items: List<Pair<String, String>>, quality: String, target: Pair<String, String>? = null) {
        refresh(activity)
        Settings.set("video_quality", quality)
        // The notifications need asking on Android 13+ (the downloads run either way).
        if (Build.VERSION.SDK_INT >= 33 && activity.checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS) != android.content.pm.PackageManager.PERMISSION_GRANTED) {
            activity.requestPermissions(arrayOf(android.Manifest.permission.POST_NOTIFICATIONS), 7711)
        }
        var n = 0
        for ((url, title) in items.distinctBy { it.first }) {
            if (!uniffi.n0te_ffi.ytdlpUrlOk(url)) continue
            val job = VideoJob(++next, title.ifEmpty { "Video" }.take(200), url, quality, AtomicBoolean(false))
            job.target = target
            jobs.add(job)
            run(job)
            n++
        }
        if (n == 0) { toast("Nur Webseiten (http, https)"); return }
        YtDlpService.start(app)
        toast(if (n == 1) "Download läuft im Hintergrund" else "$n Downloads laufen im Hintergrund")
    }

    private fun run(job: VideoJob) {
        N0te.aside("Video laden", { work(job) }) { r -> ended(job, r) }
    }

    private class DlFail(message: String, val update: Boolean) : Exception(message)

    private fun fail(sink: YtSink, code: Int): DlFail {
        val out = sink.output()
        return DlFail("yt-dlp: " + (uniffi.n0te_ffi.ytdlpErrorLine(out) ?: "Fehler $code"), uniffi.n0te_ffi.ytdlpWorthUpdating(out))
    }

    /** A new job's folder. */
    private fun newDir(): File = File(YtDlp.incoming(app), "${now()}-${next + 1}-${(Math.random() * 1e6).toInt()}").apply { mkdirs() }

    /** The tools, once for all jobs (the others wait); a newer yt-dlp weekly, quietly. */
    private fun tools(job: VideoJob) {
        synchronized(toolsLock) {
            val st = YtDlp.status(app)
            if (st.ready) {
                if (uniffi.n0te_ffi.ytdlpUpdateDue(st.checked.toULong(), now().toULong())) post { loadTools(quiet = true) }
                return
            }
            post { job.phase = DlPhase.TOOLS }
            YtDlp.install(app, { done, all -> if (all > 0) post { job.fraction = done.toFloat() / all } }, job.stop)
            post { status = YtDlp.status(app); tick++; job.fraction = 0f }
        }
    }

    /** yt-dlp's answer about [url] (its JSON). */
    private fun ask(job: VideoJob, url: String): ByteArray {
        val argv = uniffi.n0te_ffi.ytdlpInfoArgs(url, YtDlp.qjsPath(app), YtDlp.cache(app)) ?: throw DlFail("Nur Webseiten (http, https)", false)
        val sink = YtSink({}, job.stop)
        val (code, json) = YtDlp.run(app, argv, sink)
        if (job.stop.get()) throw InterruptedException("abgebrochen")
        if (code != 0) throw fail(sink, code)
        return json.toByteArray()
    }

    /** The whole download (a worker thread): the file; null when several videos were found (the job waits for a pick). */
    private fun work(job: VideoJob): File? {
        tools(job)
        if (job.stop.get()) throw InterruptedException("abgebrochen")
        post { job.phase = DlPhase.SEARCH }
        val json = try { ask(job, job.url) } catch (f: DlFail) {
            // A site changed: once with a newer yt-dlp.
            if (!f.update || job.retried) throw f
            job.retried = true
            runCatching { synchronized(toolsLock) { YtDlp.install(app, { _, _ -> }, job.stop) } }
            ask(job, job.url)
        }
        var info = uniffi.n0te_ffi.ytdlpInfo(json, job.quality, "de")
        var bytes = json
        if (info.problem == "playlist") {
            val found = uniffi.n0te_ffi.ytdlpEntries(json)
            when {
                found.size > 1 -> { post { job.entries = found; job.picked.clear(); job.picked.add(0); job.phase = DlPhase.SEVERAL }; return null }
                found.size == 1 -> { bytes = ask(job, found[0].url); info = uniffi.n0te_ffi.ytdlpInfo(bytes, job.quality, "de") }
                else -> throw DlFail(VideoDlText.problem("playlist"), false)
            }
        }
        if (info.problem.isNotEmpty()) throw DlFail(VideoDlText.problem(info.problem), false)
        val dir = newDir()
        try {
            File(dir, "info.json").writeBytes(bytes)
            val choice = info.choices[info.preferred.toInt().coerceIn(0, info.choices.size - 1)]
            val title = info.title
            post { if (title.isNotEmpty()) job.title = title; job.phase = DlPhase.LOAD; job.fraction = 0f }
            var last = 0L
            val p = uniffi.n0te_ffi.YtProgress(choice.size.toULong())
            val sink = YtSink({ line ->
                if (p.feed(line)) {
                    val t = android.os.SystemClock.uptimeMillis()
                    if (t - last >= 200) {
                        last = t
                        val (f, s, e) = Triple(p.fraction(), p.speed(), p.eta())
                        post { job.fraction = f; job.speed = s; job.eta = e }
                    }
                }
            }, job.stop)
            return download(dir, bytes, info, choice.quality, job, sink)
        } catch (e: Throwable) {
            dir.deleteRecursively()
            throw e
        }
    }

    /** The download itself: yt-dlp, then picture and sound joined, checked. */
    private fun download(dir: File, json: ByteArray, info: FfiYtInfo, quality: String, job: VideoJob, sink: YtSink): File {
        val argv = uniffi.n0te_ffi.ytdlpDownloadArgs(json, quality, dir.absolutePath, info.subtitles, YtDlp.qjsPath(app), YtDlp.cache(app)) ?: throw DlFail("Kein passendes Format gefunden", false)
        val (code, _) = YtDlp.run(app, argv, sink)
        if (job.stop.get()) throw InterruptedException("abgebrochen")
        if (code != 0) throw fail(sink, code)
        fun names() = dir.list()?.toList() ?: emptyList()
        val heads = names().filter { it.startsWith("video.") && it.substringAfterLast('.') in setOf("mp4", "m4a", "webm", "ts", "mkv", "mp3") }.take(6).map { FfiYtFile(it, YtDlp.head(File(dir, it))) }
        val plan = uniffi.n0te_ffi.ytdlpMuxPlan(json, quality, names(), heads)
        val made: File = when (plan.kind) {
            "keep" -> File(dir, plan.from)
            "remux", "join" -> {
                post { job.phase = DlPhase.JOIN }
                val tmp = File(dir, ".joined.${plan.container}")
                if (plan.kind == "join") YtDlp.join(File(dir, plan.video), File(dir, plan.audio), tmp, plan.container == "webm", job.stop)
                else YtDlp.remux(File(dir, plan.from), tmp, job.stop)
                listOf(plan.video, plan.audio, plan.from).filter { it.isNotEmpty() }.forEach { File(dir, it).delete() }
                File(dir, plan.to).also { tmp.renameTo(it) }
            }
            else -> throw DlFail("Keine Videodatei angekommen", false)
        }
        val ext = made.name.substringAfterLast('.', "mp4")
        val named = File(dir, uniffi.n0te_ffi.ytdlpFileName(info.title, ext)).let { if (made.renameTo(it)) it else made }
        val why = uniffi.n0te_ffi.ytdlpFinish(json, quality, job.url, dir.absolutePath, named.name, named.length().toULong(), YtDlp.head(named), YtDlp.duration(named), names(), now().toULong())
        if (why.isNotEmpty()) throw DlFail(VideoDlText.problem(why), false)
        return named
    }

    /** A job's work ended (main thread): done, several found, stopped or failed — said by a notification. */
    private fun ended(job: VideoJob, r: Result<File?>) {
        r.onSuccess { f ->
            if (f == null) {
                unseen++
                DlNotify.said(app, job)
                return@onSuccess
            }
            job.file = f; job.fraction = 1f; job.bytes = f.length(); job.phase = DlPhase.DONE
            unseen++
            // In ⋮ › Downloads' list too; from a video's panel straight into that video.
            Browser.downloaded(uniffi.n0te_ffi.FfiDownload(f.name, f.absolutePath, job.url, f.length(), System.currentTimeMillis()))
            DlNotify.said(app, job)
            if (job.target != null) attacher?.invoke(job)
        }.onFailure { e ->
            if (job.stop.get()) { jobs.remove(job); DlNotify.forget(app, job) }
            else {
                job.error = e.message ?: e.javaClass.simpleName
                job.phase = DlPhase.FAILED
                unseen++
                DlNotify.said(app, job)
                // A site changed: a newer yt-dlp for the next try.
                if ((e as? DlFail)?.update == true) loadTools(quiet = true)
            }
        }
        YtDlpService.update(app)
    }

    /** "Laden" for the videos ticked of a job that found several: each its own download. */
    fun takeEntries(activity: Activity, job: VideoJob) {
        val items = job.picked.sorted().mapNotNull { job.entries.getOrNull(it) }.map { it.url to it.title.ifEmpty { job.title } }
        if (items.isEmpty()) return
        jobs.remove(job)
        DlNotify.forget(app, job)
        start(activity, items, job.quality, job.target)
    }

    /** "Nochmal" after a failure. */
    fun again(activity: Activity, job: VideoJob) {
        jobs.remove(job)
        DlNotify.forget(app, job)
        start(activity, listOf(job.url to job.title), job.quality, job.target)
    }

    fun stop(id: Int) {
        val j = jobs.firstOrNull { it.id == id } ?: return
        if (j.running) j.stop.set(true) else { jobs.remove(j); DlNotify.forget(app, j) }
    }

    fun stopAll() { jobs.filter { it.running }.forEach { it.stop.set(true) } }

    fun dismiss(id: Int) { jobs.firstOrNull { it.id == id && !it.running }?.let { jobs.remove(it); DlNotify.forget(app, it) } }

    /** "Erledigte entfernen": what finished or failed goes from the list. */
    fun clearEnded() { jobs.filter { it.phase == DlPhase.DONE || it.phase == DlPhase.FAILED }.forEach { jobs.remove(it); DlNotify.forget(app, it) } }

    /** The ring: how far everything working is (null: searching, not known yet), and whether anything works. */
    fun overall(): Float? {
        val loading = jobs.filter { it.phase == DlPhase.LOAD || it.phase == DlPhase.JOIN }
        if (loading.isEmpty()) return if (jobs.any { it.running }) null else 1f
        return loading.map { if (it.phase == DlPhase.JOIN) 1f else it.fraction }.average().toFloat()
    }

    /** The tools (yt-dlp's zipapp) from the settings; `quiet`: no word unless it fails. */
    fun loadTools(quiet: Boolean = false) {
        if (tools != null) return
        tools = 0L to 0L
        val stop = AtomicBoolean(false).also { toolsStop = it }
        var shown = 0L
        N0te.aside("yt-dlp laden", {
            synchronized(toolsLock) { YtDlp.install(app, { done, all -> if (done - shown >= (1 shl 18) || done == all) { shown = done; post { if (tools != null) tools = done to all } } }, stop) }
        }) { r ->
            tools = null
            status = YtDlp.status(app)
            tick++
            r.onSuccess { v -> if (!quiet) toast("yt-dlp ist aktuell ($v)") }
                .onFailure { e -> if (!stop.get() && !quiet) toast("Laden fehlgeschlagen: ${e.message ?: e.javaClass.simpleName}") }
        }
    }

    fun stopTools() { toolsStop.set(true) }

    fun removeTools() {
        if (tools != null || jobs.any { it.running }) return
        YtDlp.remove(app)
        refresh(app)
        toast("Werkzeuge entfernt")
    }

    /** Puts finished download [j] into notebook [pane]: the file stored in the library (its own thread: a video can be big), then attached to the video of its page there; the job's folder and its line in ⋮ › Downloads go. */
    fun attach(j: VideoJob, pane: VideoPane, done: (String) -> Unit) {
        val file = j.file ?: return
        if (j.attaching || j.attached != null) return
        if (pane.readOnly) { toast("Nur lesen: hier kommt nichts dazu"); return }
        val dir = file.parentFile ?: return
        j.attaching = true
        N0te.aside("Video ins Notizbuch", { uniffi.n0te_ffi.ytdlpStore(N0te.library, dir.absolutePath, "de") ?: error("nicht gespeichert") }) { stored ->
            val s = stored.getOrNull() ?: run { j.attaching = false; toast("Nicht ins Notizbuch: ${stored.exceptionOrNull()?.message}"); return@aside }
            N0te.background({ (uniffi.n0te_ffi.ytdlpAttach(pane.model.nb, dir.absolutePath, s) ?: error("nicht angehängt")).also { pane.model.nb.save() } }) { r ->
                j.attaching = false
                val id = r.getOrNull() ?: run { toast("Nicht ins Notizbuch: ${r.exceptionOrNull()?.message}"); return@background }
                j.attached = pane.nbId to id
                Browser.forgetDownload(file.absolutePath)
                dir.deleteRecursively()
                toast("Das Video ist jetzt offline im Notizbuch")
                done(id)
            }
        }
    }
}

/** A download's own notification once it ended or waits: "Video geladen", "Mehrere Videos gefunden", or why it failed. Tapping opens n0te. */
object DlNotify {
    private const val CHANNEL = "downloads_done"
    private fun id(j: VideoJob) = 7800 + j.id % 1000

    fun said(ctx: Context, j: VideoJob) {
        val nm = ctx.getSystemService(NotificationManager::class.java) ?: return
        if (nm.getNotificationChannel(CHANNEL) == null) nm.createNotificationChannel(NotificationChannel(CHANNEL, "Fertige Downloads", NotificationManager.IMPORTANCE_DEFAULT))
        val (title, icon) = when (j.phase) {
            DlPhase.DONE -> "Video geladen" to android.R.drawable.stat_sys_download_done
            DlPhase.SEVERAL -> "Mehrere Videos gefunden" to android.R.drawable.stat_sys_download
            else -> "Download fehlgeschlagen" to android.R.drawable.stat_notify_error
        }
        val text = when (j.phase) {
            DlPhase.DONE -> "${j.title} · ${uniffi.n0te_ffi.ytdlpSizeText(j.bytes.toULong())}"
            DlPhase.SEVERAL -> "${j.entries.size} Videos: tippe, um auszuwählen"
            else -> "${j.title}: ${j.error ?: ""}"
        }
        val open = ctx.packageManager.getLaunchIntentForPackage(ctx.packageName)?.let { PendingIntent.getActivity(ctx, 3, it, PendingIntent.FLAG_IMMUTABLE) }
        val n = Notification.Builder(ctx, CHANNEL)
            .setSmallIcon(icon)
            .setContentTitle(title)
            .setContentText(text)
            .setStyle(Notification.BigTextStyle().bigText(text))
            .setAutoCancel(true)
            .setContentIntent(open)
            .build()
        runCatching { nm.notify(id(j), n) }
    }

    fun forget(ctx: Context, j: VideoJob) { runCatching { ctx.getSystemService(NotificationManager::class.java)?.cancel(id(j)) } }
}

/**
 * Keeps the app alive while videos download (Android stops background apps), with a
 * notification: how far, "Abbrechen" (each download's end gets its own: DlNotify).
 */
class YtDlpService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == STOP) VideoDl.stopAll()
        val n = notification(this)
        if (Build.VERSION.SDK_INT >= 29) startForeground(ID, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC) else startForeground(ID, n)
        tick()
        return START_NOT_STICKY
    }

    private val ticker = Runnable { tick() }

    private fun tick() {
        N0te.main.removeCallbacks(ticker)
        if (VideoDl.jobs.none { it.running }) {
            stopForeground(STOP_FOREGROUND_REMOVE)
            stopSelf()
            return
        }
        getSystemService(NotificationManager::class.java)?.notify(ID, notification(this))
        N0te.main.postDelayed(ticker, 1000)
    }

    override fun onDestroy() {
        N0te.main.removeCallbacks(ticker)
        super.onDestroy()
    }

    companion object {
        private const val ID = 7711
        private const val CHANNEL = "downloads"
        private const val STOP = "dev.n0bridge.n0te.STOP_DOWNLOADS"

        fun start(ctx: Context) {
            runCatching { ctx.startForegroundService(Intent(ctx, YtDlpService::class.java)) }
        }

        /** A download ended: the service looks again (and ends when none runs). */
        fun update(ctx: Context) {
            if (VideoDl.jobs.any { it.running }) runCatching { ctx.startForegroundService(Intent(ctx, YtDlpService::class.java)) }
        }

        fun notification(ctx: Context): Notification {
            val nm = ctx.getSystemService(NotificationManager::class.java)
            if (nm?.getNotificationChannel(CHANNEL) == null) nm?.createNotificationChannel(NotificationChannel(CHANNEL, "Downloads", NotificationManager.IMPORTANCE_LOW))
            val running = VideoDl.jobs.filter { it.running }
            val j = running.firstOrNull { it.phase == DlPhase.LOAD || it.phase == DlPhase.JOIN } ?: running.firstOrNull()
            val title = if (running.size > 1) "${running.size} Videos werden geladen" else j?.title ?: "Video wird geladen"
            val f = VideoDl.overall()
            val stop = PendingIntent.getService(ctx, 1, Intent(ctx, YtDlpService::class.java).setAction(STOP), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            val open = ctx.packageManager.getLaunchIntentForPackage(ctx.packageName)?.let { PendingIntent.getActivity(ctx, 2, it, PendingIntent.FLAG_IMMUTABLE) }
            return Notification.Builder(ctx, CHANNEL)
                .setSmallIcon(android.R.drawable.stat_sys_download)
                .setContentTitle(title)
                .setContentText(j?.let { VideoDlText.line(it) } ?: "")
                .setProgress(100, ((f ?: 0f) * 100).toInt(), f == null || f <= 0f)
                .setOngoing(true)
                .setOnlyAlertOnce(true)
                .setContentIntent(open)
                .addAction(Notification.Action.Builder(android.graphics.drawable.Icon.createWithResource(ctx, android.R.drawable.ic_menu_close_clear_cancel), "Abbrechen", stop).build())
                .build()
        }
    }
}


// --- how it looks (Compose) ------------------------------------------------------------------

@Composable
private fun Bar(fraction: Float) {
    Box(Modifier.fillMaxWidth().height(4.dp).clip(RoundedCornerShape(2.dp)).background(Ui.Chalk.copy(alpha = 0.12f))) {
        Box(Modifier.fillMaxWidth(fraction.coerceIn(0f, 1f)).height(4.dp).clip(RoundedCornerShape(2.dp)).background(Ui.Red))
    }
}

/** A row to tick (a page's video, a video yt-dlp found). */
@Composable
private fun TickRow(on: Boolean, title: String, about: String, onClick: () -> Unit) {
    Row(Modifier.fillMaxWidth().clickable(onClick = onClick).padding(horizontal = 14.dp, vertical = 7.dp), verticalAlignment = Alignment.CenterVertically) {
        Box(Modifier.size(18.dp).clip(RoundedCornerShape(4.dp)).border(1.5.dp, if (on) Ui.Red else Ui.Muted, RoundedCornerShape(4.dp)).background(if (on) Ui.Red else androidx.compose.ui.graphics.Color.Transparent), contentAlignment = Alignment.Center) {
            if (on) GlyphIcon(Glyph.CHECK, Ui.OnAccent, 12.dp)
        }
        Column(Modifier.weight(1f).padding(start = 12.dp)) {
            Text(title, color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (about.isNotEmpty()) Text(about, color = Ui.Muted, fontSize = 11.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** The menu's main button ("Laden (2)"): a full-width red row. */
@Composable
private fun GoRow(text: String, enabled: Boolean, onClick: () -> Unit) {
    Box(Modifier.padding(horizontal = 10.dp, vertical = 6.dp).fillMaxWidth().height(38.dp).clip(RoundedCornerShape(19.dp)).background(if (enabled) Ui.Red else Ui.Chalk.copy(alpha = 0.12f))
        .then(if (enabled) Modifier.clickable(onClick = onClick) else Modifier), contentAlignment = Alignment.Center) {
        Text(text, color = if (enabled) androidx.compose.ui.graphics.Color.White else Ui.Muted, fontSize = 14.sp)
    }
}

/**
 * "Video herunterladen" in a small menu (in ⋮, at a video panel's button): the notice once, the
 * page's videos to tick when there are several, the quality ("›": its list), "Laden". [onBack]:
 * "‹" back to the menu it came from; [onDone] closes it.
 */
@Composable
fun DownloadSheet(s: DlSheet, onBack: (() -> Unit)?, onDone: () -> Unit) {
    val activity = androidx.compose.ui.platform.LocalContext.current as? Activity
    if (s.page == "quality") {
        MenuBack("Qualität") { s.page = null }
        VideoDlText.qualities.forEach { (k, label) ->
            MenuRow(null, label, trailing = { if (s.quality == k) GlyphIcon(Glyph.CHECK, Ui.Red, 16.dp) }) { s.quality = k; s.page = null }
        }
        return
    }
    if (onBack != null) MenuBack("Video herunterladen", onBack)
    else Text(Voice.cased("Video herunterladen"), color = Ui.Muted, fontSize = 11.sp, fontFamily = Voice.metaFont, modifier = Modifier.padding(horizontal = 14.dp, vertical = 6.dp))
    if (!s.noticed) {
        Text(uniffi.n0te_ffi.ytdlpNotice(), color = Ui.Chalk, fontSize = 13.sp, lineHeight = 18.sp, modifier = Modifier.padding(horizontal = 14.dp, vertical = 4.dp))
        GoRow("Verstanden", true) { VideoDl.understood(); s.noticed = true }
        return
    }
    if (s.videos.size > 1) {
        Text("${s.videos.size} Videos auf der Seite", color = Ui.Muted, fontSize = 12.sp, modifier = Modifier.padding(horizontal = 14.dp, vertical = 2.dp))
        s.videos.forEachIndexed { i, v ->
            TickRow(i in s.picked, VideoDlText.name(v, i, ""), VideoDlText.about(v)) { if (i in s.picked) s.picked.remove(i) else s.picked.add(i) }
        }
        MenuLine()
    }
    MenuRow(Glyph.VIDEO, "Qualität", trailing = { MenuNote(VideoDlText.qualityLabel(s.quality)); MenuMore() }) { s.page = "quality" }
    val n = if (s.videos.size > 1) s.picked.size else 1
    GoRow(if (n > 1) "Laden ($n)" else "Laden", n > 0 && activity != null) {
        activity?.let { VideoDl.start(it, s.items(), s.quality, s.target) }
        onDone()
    }
}

/**
 * The downloads' ring (0.52.0, in the browser's bar or the notebook's): how far everything
 * working is (a turning arc while searching), a dot when something ended unseen; tap: the list.
 * [canAttach]: a notebook can take a finished video; [onAction] "attach", "page", "player".
 */
@Composable
fun DownloadRing(canAttach: Boolean, onAction: (VideoJob, String) -> Unit) {
    if (VideoDl.jobs.isEmpty()) return
    var open by remember { mutableStateOf(false) }
    val f = VideoDl.overall()
    Box {
        Box(Modifier.size(38.dp).clip(CircleShape).background(if (open) Ui.Chalk.copy(alpha = 0.14f) else androidx.compose.ui.graphics.Color.Transparent)
            .clickable(onClickLabel = "Downloads") { open = !open; VideoDl.seen() }, contentAlignment = Alignment.Center) {
            val turn = if (f == null) rememberInfiniteTransition(label = "dl").animateFloat(0f, 360f, infiniteRepeatable(tween(1100, easing = LinearEasing), RepeatMode.Restart), label = "dl").value else 0f
            val track = Ui.Chalk.copy(alpha = 0.18f)
            val red = Ui.Red
            Canvas(Modifier.size(28.dp)) {
                val w = 2.5.dp.toPx()
                drawCircle(track, style = Stroke(w))
                if (f == null) drawArc(red, turn - 90f, 90f, false, style = Stroke(w, cap = StrokeCap.Round))
                else if (f > 0f) drawArc(red, -90f, 360f * f.coerceIn(0f, 1f), false, style = Stroke(w, cap = StrokeCap.Round))
            }
            GlyphIcon(if (VideoDl.jobs.all { it.phase == DlPhase.DONE }) Glyph.CHECK else Glyph.DOWN, Ui.Chalk, 14.dp)
            if (VideoDl.unseen > 0) Box(Modifier.align(Alignment.TopEnd).offset(x = (-4).dp, y = 4.dp).size(8.dp).clip(CircleShape).background(Ui.Red))
        }
        if (open) androidx.compose.ui.window.Popup(alignment = Alignment.TopEnd, offset = androidx.compose.ui.unit.IntOffset(0, with(androidx.compose.ui.platform.LocalDensity.current) { 46.dp.roundToPx() }),
            onDismissRequest = { open = false }, properties = androidx.compose.ui.window.PopupProperties(focusable = true)) {
            MenuPanel(width = 300.dp) { DownloadList(canAttach, onAction) { open = false } }
        }
    }
}

/** The downloads (the ring's menu): how far, ✕; done: "In dieses Notizbuch", then "Als Video-Seite" / "Im Mini-Player"; several: tick and "Laden"; failed: why, "Nochmal". */
@Composable
fun DownloadList(canAttach: Boolean, onAction: (VideoJob, String) -> Unit, close: () -> Unit) {
    val activity = androidx.compose.ui.platform.LocalContext.current as? Activity
    Text(Voice.cased("Downloads"), color = Ui.Muted, fontSize = 11.sp, fontFamily = Voice.metaFont, modifier = Modifier.padding(horizontal = 14.dp, vertical = 6.dp))
    if (VideoDl.jobs.isEmpty()) { Text("Keine Downloads", color = Ui.Muted, fontSize = 13.sp, modifier = Modifier.padding(horizontal = 14.dp, vertical = 8.dp)); return }
    VideoDl.jobs.forEachIndexed { k, j ->
        if (k > 0) MenuLine()
        Column(Modifier.fillMaxWidth().padding(start = 14.dp, end = 4.dp, top = 4.dp, bottom = 6.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                val g = when (j.phase) { DlPhase.DONE -> Glyph.CHECK; DlPhase.FAILED -> Glyph.CLOSE; DlPhase.SEVERAL -> Glyph.LIST; else -> Glyph.DOWN }
                GlyphIcon(g, if (j.phase == DlPhase.DONE) Ui.Red else Ui.Chalk, 14.dp)
                Text(j.title, color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f).padding(start = 8.dp))
                Box(Modifier.size(32.dp).clip(CircleShape).clickable(onClickLabel = if (j.running) "Abbrechen" else "Entfernen") { VideoDl.stop(j.id) }, contentAlignment = Alignment.Center) {
                    GlyphIcon(Glyph.CLOSE, Ui.Muted, 13.dp)
                }
            }
            if (j.phase == DlPhase.LOAD || j.phase == DlPhase.JOIN || (j.phase == DlPhase.TOOLS && j.fraction > 0f)) Box(Modifier.padding(end = 10.dp)) { Bar(if (j.phase == DlPhase.JOIN) 1f else j.fraction) }
            val line = when {
                j.attached != null -> "Im Notizbuch"
                j.attaching -> "Kommt ins Notizbuch …"
                else -> VideoDlText.line(j)
            }
            Text(line, color = Ui.Muted, fontSize = 12.sp, lineHeight = 16.sp)
        }
        when {
            j.phase == DlPhase.SEVERAL -> {
                j.entries.forEachIndexed { i, e ->
                    TickRow(i in j.picked, e.title.ifEmpty { "Video ${i + 1}" }, e.duration.takeIf { it > 0 }?.let { VideoDlText.clock(it.toLong()) } ?: "") { if (i in j.picked) j.picked.remove(i) else j.picked.add(i) }
                }
                GoRow(if (j.picked.size > 1) "Laden (${j.picked.size})" else "Laden", j.picked.isNotEmpty() && activity != null) { activity?.let { VideoDl.takeEntries(it, j) } }
            }
            j.attached != null -> {
                MenuRow(Glyph.VIDEO, "Als Video-Seite") { close(); onAction(j, "page") }
                MenuRow(Glyph.PLAY, "Im Mini-Player") { close(); onAction(j, "player") }
            }
            j.phase == DlPhase.DONE && !j.attaching && canAttach -> MenuRow(Glyph.PLUS, "In dieses Notizbuch") { onAction(j, "attach") }
            j.phase == DlPhase.FAILED -> MenuRow(Glyph.RELOAD, "Nochmal") { activity?.let { VideoDl.again(it, j) } }
            else -> {}
        }
    }
    if (VideoDl.jobs.any { it.phase == DlPhase.DONE || it.phase == DlPhase.FAILED }) {
        MenuLine()
        MenuRow(Glyph.TRASH, "Erledigte entfernen") { VideoDl.clearEnded() }
    }
}
