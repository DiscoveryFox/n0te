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
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableDoubleStateOf
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.io.File
import java.util.concurrent.atomic.AtomicBoolean
import uniffi.n0te_ffi.FfiYtFile
import uniffi.n0te_ffi.FfiYtInfo

/** One download: its card in the notebook and the notification while it runs. */
class VideoJob(val id: Int, val title: String, val stop: AtomicBoolean) {
    var fraction by mutableFloatStateOf(0f)
    /** Bytes per second (0: unknown); seconds still (-1: unknown). */
    var speed by mutableDoubleStateOf(0.0)
    var eta by mutableLongStateOf(-1L)
    /** Picture and sound are being joined (MediaMuxer). */
    var joining by mutableStateOf(false)
    /** The finished file, or why not. */
    var file by mutableStateOf<File?>(null)
    var error by mutableStateOf<String?>(null)
    var bytes by mutableLongStateOf(0L)
    val running get() = file == null && error == null
    /** Started from a video's panel: (notebook, video) the file goes to when done. */
    var target: Pair<String, String>? = null
    /** Being put into a notebook; put there: (notebook, video). */
    var attaching by mutableStateOf(false)
    var attached by mutableStateOf<Pair<String, String>?>(null)
}

/** "Video herunterladen": where the dialog is. */
sealed class DlStep {
    object Notice : DlStep()
    object Tools : DlStep()
    class Asking(val since: Long, val updating: Boolean) : DlStep()
    class Choose(val json: ByteArray, val info: FfiYtInfo, val dir: File, val picked: Int) : DlStep()
    class Failed(val message: String) : DlStep()
}

class VideoDlDialog(val url: String, val title: String) {
    var step by mutableStateOf<DlStep>(DlStep.Notice)
    var retried = false
    val stop = AtomicBoolean(false)
    /** From a video's panel: (notebook, video) the file goes to. */
    var target: Pair<String, String>? = null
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

    /** Why a step failed, for people ("" from the core: taken). */
    fun problem(key: String): String = when (key) {
        "playlist" -> "Das ist eine Playlist oder ein Kanal: öffne ein einzelnes Video"
        "live" -> "Live-Videos lassen sich erst nach dem Ende herunterladen"
        "protected" -> "Dieses Video ist kopiergeschützt (DRM)"
        "not_web" -> "Nur Webseiten (http, https)"
        "no_format" -> "Kein passendes Format gefunden"
        "missing" -> "Keine Videodatei angekommen"
        "not_media" -> "Die Datei ist kein Video"
        "too_short" -> "Das Video ist unvollständig"
        else -> "Die Antwort von yt-dlp war nicht lesbar"
    }
}

/**
 * Video downloads on the tablet: the dialog's steps, the downloads (they go on when the notebook
 * closes: a foreground service with a notification keeps the app alive), the tools. What is
 * decided comes from the core (FFI `ytdlp*`); YtDlp runs it.
 */
object VideoDl {
    var dialog by mutableStateOf<VideoDlDialog?>(null)
    val jobs = mutableStateListOf<VideoJob>()
    /** The tools being downloaded: bytes so far and in all (null: not now). */
    var tools by mutableStateOf<Pair<Long, Long>?>(null)
    private var toolsStop = AtomicBoolean(false)
    var status by mutableStateOf<YtDlp.Status?>(null)
    /** The settings screen redraws when this changes. */
    var tick by mutableIntStateOf(0)
    private var next = 0
    private lateinit var app: Context
    /** The notebook screen puts a finished download into a notebook (set while it is shown). */
    var attacher: ((VideoJob) -> Unit)? = null

    private fun now() = System.currentTimeMillis()

    fun refresh(ctx: Context) {
        app = ctx.applicationContext
        // Older yt-dlp copies after an update (none is in use while nothing downloads).
        if (jobs.none { it.running } && dialog == null && tools == null) YtDlp.tidy(app)
        status = YtDlp.status(app)
        tick++
    }

    private fun toast(s: String) = android.widget.Toast.makeText(app, s, android.widget.Toast.LENGTH_SHORT).show()

    /** "Video herunterladen" for the page `url`. */
    fun open(ctx: Context, url: String, title: String) {
        refresh(ctx)
        if (!uniffi.n0te_ffi.ytdlpUrlOk(url)) { toast("Nur Webseiten (http, https)"); return }
        val d = VideoDlDialog(url, title)
        dialog = d
        if (Settings.videoNotice) afterNotice(d)
    }

    /** The same from a video's panel: the file goes to video [videoId] of notebook [nbId] when done. */
    fun openFor(ctx: Context, url: String, title: String, nbId: String, videoId: String) {
        open(ctx, url, title)
        dialog?.target = nbId to videoId
    }

    fun understood() {
        Settings.set("video_notice", true)
        dialog?.let { afterNotice(it) }
    }

    private fun afterNotice(d: VideoDlDialog) {
        val st = status ?: YtDlp.status(app)
        if (!st.ready) { d.step = DlStep.Tools; return }
        // Weekly: a newer yt-dlp in the background (this download uses the one there).
        if (uniffi.n0te_ffi.ytdlpUpdateDue(st.checked.toULong(), now().toULong())) loadTools(quiet = true)
        ask(d, false)
    }

    fun close() {
        val d = dialog ?: return
        d.stop.set(true)
        (d.step as? DlStep.Choose)?.dir?.deleteRecursively()
        dialog = null
    }

    /** The tools (yt-dlp's zipapp); `quiet`: no word unless it fails while the dialog waits. */
    fun loadTools(quiet: Boolean = false) {
        if (tools != null) return
        tools = 0L to 0L
        val stop = AtomicBoolean(false).also { toolsStop = it }
        var shown = 0L
        N0te.aside("yt-dlp laden", {
            YtDlp.install(app, { done, all -> if (done - shown >= (1 shl 18) || done == all) { shown = done; N0te.main.post { if (tools != null) tools = done to all } } }, stop)
        }) { r ->
            tools = null
            status = YtDlp.status(app)
            tick++
            val d = dialog
            r.onSuccess { v ->
                if (d != null && d.step is DlStep.Tools) ask(d, false) else if (!quiet) toast("yt-dlp ist aktuell ($v)")
            }.onFailure { e ->
                if (stop.get()) return@onFailure
                val msg = "Laden fehlgeschlagen: ${e.message ?: e.javaClass.simpleName}"
                if (d != null && d.step is DlStep.Tools) d.step = DlStep.Failed(msg) else if (!quiet) toast(msg)
            }
        }
    }

    fun stopTools() { toolsStop.set(true) }

    fun removeTools() {
        if (tools != null) return
        YtDlp.remove(app)
        refresh(app)
        toast("Werkzeuge entfernt")
    }

    /** A new job's folder. */
    private fun newDir(): File = File(YtDlp.incoming(app), "${now()}-${next + 1}").apply { mkdirs() }

    /** yt-dlp asks the site (after updating itself when `update`). */
    private fun ask(d: VideoDlDialog, update: Boolean) {
        d.step = DlStep.Asking(android.os.SystemClock.uptimeMillis(), update)
        N0te.aside("yt-dlp fragen", {
            if (update) runCatching { YtDlp.install(app, { _, _ -> }, AtomicBoolean(false)) }
            val dir = newDir()
            try {
                val argv = uniffi.n0te_ffi.ytdlpInfoArgs(d.url, YtDlp.qjsPath(app), YtDlp.cache(app)) ?: throw DlFail("Nur Webseiten (http, https)", false)
                val sink = YtSink({}, d.stop)
                val (code, json) = YtDlp.run(app, argv, sink)
                if (d.stop.get()) throw DlFail("", false)
                if (code != 0) throw fail(sink, code)
                val bytes = json.toByteArray()
                File(dir, "info.json").writeBytes(bytes)
                val info = uniffi.n0te_ffi.ytdlpInfo(bytes, Settings.videoQuality, "de")
                if (info.problem.isNotEmpty()) throw DlFail(VideoDlText.problem(info.problem), false)
                Triple(bytes, info, dir)
            } catch (e: Throwable) {
                dir.deleteRecursively()
                throw e
            }
        }) { r ->
            if (dialog !== d) { r.onSuccess { it.third.deleteRecursively() }; return@aside }
            r.onSuccess { (json, info, dir) -> d.step = DlStep.Choose(json, info, dir, info.preferred.toInt()) }
                .onFailure { e ->
                    val f = e as? DlFail
                    when {
                        f != null && f.message.isNullOrEmpty() -> dialog = null
                        f != null && f.update && !d.retried -> { d.retried = true; ask(d, true) }
                        else -> d.step = DlStep.Failed(f?.message ?: "Fehler: ${e.message ?: e.javaClass.simpleName}")
                    }
                }
        }
    }

    private class DlFail(message: String, val update: Boolean) : Exception(message)

    private fun fail(sink: YtSink, code: Int): DlFail {
        val out = sink.output()
        return DlFail("yt-dlp: " + (uniffi.n0te_ffi.ytdlpErrorLine(out) ?: "Fehler $code"), uniffi.n0te_ffi.ytdlpWorthUpdating(out))
    }

    fun pick(i: Int) {
        val d = dialog ?: return
        val c = d.step as? DlStep.Choose ?: return
        if (i in c.info.choices.indices) d.step = DlStep.Choose(c.json, c.info, c.dir, i)
    }

    /** "Herunterladen": the dialog closes, the download runs (card + notification). */
    fun start(activity: Activity) {
        val d = dialog ?: return
        val c = d.step as? DlStep.Choose ?: return
        dialog = null
        val choice = c.info.choices[c.picked.coerceIn(0, c.info.choices.size - 1)]
        val job = VideoJob(++next, c.info.title, AtomicBoolean(false))
        job.target = d.target
        jobs.add(job)
        // The notification needs asking on Android 13+ (the download runs either way).
        if (Build.VERSION.SDK_INT >= 33 && activity.checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS) != android.content.pm.PackageManager.PERMISSION_GRANTED) {
            activity.requestPermissions(arrayOf(android.Manifest.permission.POST_NOTIFICATIONS), 7711)
        }
        YtDlpService.start(app)
        var last = 0L
        N0te.aside("yt-dlp laden", {
            val p = uniffi.n0te_ffi.YtProgress(choice.size.toULong())
            val sink = YtSink({ line ->
                if (p.feed(line)) {
                    val t = android.os.SystemClock.uptimeMillis()
                    if (t - last >= 200) {
                        last = t
                        val (f, s, e) = Triple(p.fraction(), p.speed(), p.eta())
                        N0te.main.post { job.fraction = f; job.speed = s; job.eta = e }
                    }
                }
            }, job.stop)
            download(c, choice.quality, d.url, job, sink)
        }) { r ->
            r.onSuccess { f ->
                job.file = f; job.fraction = 1f; job.bytes = f.length(); toast("Video geladen: ${c.info.title.take(50)}")
                // In ⋮ › Downloads' list too; from a video's panel straight into that video.
                Browser.downloaded(uniffi.n0te_ffi.FfiDownload(f.name, f.absolutePath, d.url, f.length(), System.currentTimeMillis()))
                if (job.target != null) attacher?.invoke(job)
            }
                .onFailure { e ->
                    c.dir.deleteRecursively()
                    if (job.stop.get()) { jobs.remove(job); return@onFailure }
                    job.error = e.message ?: e.javaClass.simpleName
                    // A site changed: a newer yt-dlp for the next try.
                    if ((e as? DlFail)?.update == true) loadTools(quiet = true)
                }
            YtDlpService.update(app)
        }
    }

    /** The download itself (a worker thread): yt-dlp, then picture and sound joined, checked. */
    private fun download(c: DlStep.Choose, quality: String, url: String, job: VideoJob, sink: YtSink): File {
        val dir = c.dir
        val argv = uniffi.n0te_ffi.ytdlpDownloadArgs(c.json, quality, dir.absolutePath, c.info.subtitles, YtDlp.qjsPath(app), YtDlp.cache(app)) ?: throw DlFail("Kein passendes Format gefunden", false)
        val (code, _) = YtDlp.run(app, argv, sink)
        if (job.stop.get()) throw InterruptedException("abgebrochen")
        if (code != 0) throw fail(sink, code)
        fun names() = dir.list()?.toList() ?: emptyList()
        val heads = names().filter { it.startsWith("video.") && it.substringAfterLast('.') in setOf("mp4", "m4a", "webm", "ts", "mkv", "mp3") }.take(6).map { FfiYtFile(it, YtDlp.head(File(dir, it))) }
        val plan = uniffi.n0te_ffi.ytdlpMuxPlan(c.json, quality, names(), heads)
        val made: File = when (plan.kind) {
            "keep" -> File(dir, plan.from)
            "remux", "join" -> {
                N0te.main.post { job.joining = true }
                val tmp = File(dir, ".joined.${plan.container}")
                if (plan.kind == "join") YtDlp.join(File(dir, plan.video), File(dir, plan.audio), tmp, plan.container == "webm", job.stop)
                else YtDlp.remux(File(dir, plan.from), tmp, job.stop)
                listOf(plan.video, plan.audio, plan.from).filter { it.isNotEmpty() }.forEach { File(dir, it).delete() }
                File(dir, plan.to).also { tmp.renameTo(it) }
            }
            else -> throw DlFail("Keine Videodatei angekommen", false)
        }
        val ext = made.name.substringAfterLast('.', "mp4")
        val named = File(dir, uniffi.n0te_ffi.ytdlpFileName(c.info.title, ext)).let { if (made.renameTo(it)) it else made }
        val why = uniffi.n0te_ffi.ytdlpFinish(c.json, quality, url, dir.absolutePath, named.name, named.length().toULong(), YtDlp.head(named), YtDlp.duration(named), names(), now().toULong())
        if (why.isNotEmpty()) throw DlFail(VideoDlText.problem(why), false)
        return named
    }

    fun stop(id: Int) { jobs.firstOrNull { it.id == id }?.stop?.set(true) }

    fun stopAll() { jobs.filter { it.running }.forEach { it.stop.set(true) } }

    fun dismiss(id: Int) { jobs.removeAll { it.id == id && !it.running } }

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

/**
 * Keeps the app alive while videos download (Android stops background apps), with a
 * notification: how far, "Abbrechen".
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
            val j = running.firstOrNull()
            val title = if (running.size > 1) "${running.size} Videos werden geladen" else j?.title ?: "Video wird geladen"
            val stop = PendingIntent.getService(ctx, 1, Intent(ctx, YtDlpService::class.java).setAction(STOP), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            val open = ctx.packageManager.getLaunchIntentForPackage(ctx.packageName)?.let { PendingIntent.getActivity(ctx, 2, it, PendingIntent.FLAG_IMMUTABLE) }
            return Notification.Builder(ctx, CHANNEL)
                .setSmallIcon(android.R.drawable.stat_sys_download)
                .setContentTitle(title)
                .setContentText(j?.let { VideoDlText.progress(it.fraction, it.speed, it.eta, it.joining) } ?: "")
                .setProgress(100, ((j?.fraction ?: 0f) * 100).toInt(), j == null || j.fraction <= 0f)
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
    Box(Modifier.fillMaxWidth().height(6.dp).clip(RoundedCornerShape(3.dp)).background(Ui.Chalk.copy(alpha = 0.12f))) {
        Box(Modifier.fillMaxWidth(fraction.coerceIn(0f, 1f)).height(6.dp).clip(RoundedCornerShape(3.dp)).background(Ui.Red))
    }
}

/** "Video herunterladen": notice, tools, searching, the choices, or why not. */
@Composable
fun VideoDlDialogView(d: VideoDlDialog, onStart: () -> Unit) {
    androidx.compose.ui.window.Dialog(onDismissRequest = { VideoDl.close() }) {
        N0teType {
            Column(Modifier.width(540.dp).panel().padding(24.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Heading("Video herunterladen", 22.sp, Modifier.weight(1f))
                    Btn("Schließen", BtnKind.QUIET) { VideoDl.close() }
                }
                Text("${d.title.take(70)} · ${WebLinks.shown(d.url)}", color = Ui.Muted, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                when (val s = d.step) {
                    is DlStep.Notice -> {
                        Text(uniffi.n0te_ffi.ytdlpNotice(), color = Ui.Chalk, fontSize = 15.sp, lineHeight = 21.sp)
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Btn("Abbrechen", BtnKind.QUIET) { VideoDl.close() }
                            Spacer(Modifier.weight(1f))
                            Btn("Verstanden", BtnKind.PRIMARY) { VideoDl.understood() }
                        }
                    }
                    is DlStep.Tools -> {
                        Text("Zum Herunterladen braucht n0te yt-dlp, ein freies Programm (etwa 3 MB).", color = Ui.Chalk, fontSize = 15.sp, lineHeight = 21.sp)
                        Text("Einmalig direkt von GitHub (nicht von n0te), geprüft. Es bleibt getrennt von n0te und lässt sich in den Einstellungen entfernen.", color = Ui.Muted, fontSize = 13.sp, lineHeight = 18.sp)
                        val t = VideoDl.tools
                        if (t != null) ToolsProgress(t) else Row(verticalAlignment = Alignment.CenterVertically) {
                            Btn("Abbrechen", BtnKind.QUIET) { VideoDl.close() }
                            Spacer(Modifier.weight(1f))
                            Btn("Laden", BtnKind.PRIMARY) { VideoDl.loadTools() }
                        }
                    }
                    is DlStep.Asking -> {
                        var waited by androidx.compose.runtime.remember { mutableLongStateOf(0L) }
                        LaunchedEffect(s) { while (true) { waited = android.os.SystemClock.uptimeMillis() - s.since; kotlinx.coroutines.delay(500) } }
                        Text(if (s.updating) "yt-dlp wird aktualisiert, dann wird es noch einmal versucht …" else "Video wird gesucht …", color = Ui.Chalk, fontSize = 15.sp)
                        Bar((waited / 60_000f).coerceIn(0.03f, 0.9f))
                        if (waited >= 8000) Text("YouTube braucht etwas länger (bis zu einer Minute).", color = Ui.Muted, fontSize = 13.sp)
                        Row { Btn("Abbrechen", BtnKind.QUIET) { VideoDl.close() } }
                    }
                    is DlStep.Choose -> Choices(s, onStart)
                    is DlStep.Failed -> {
                        Text(s.message, color = Ui.Chalk, fontSize = 15.sp, lineHeight = 21.sp)
                        Row { Spacer(Modifier.weight(1f)); Btn("Schließen") { VideoDl.close() } }
                    }
                }
            }
        }
    }
}

@Composable
private fun ToolsProgress(t: Pair<Long, Long>) {
    val (done, all) = t
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(if (all > 0) "yt-dlp wird geladen … ${done * 100 / all} %" else "yt-dlp wird geladen …", color = Ui.Chalk, fontSize = 13.sp, modifier = Modifier.weight(1f))
        Btn("Abbrechen", BtnKind.QUIET) { VideoDl.stopTools() }
    }
    Bar(if (all > 0) done.toFloat() / all else 0f)
}

@Composable
private fun Choices(s: DlStep.Choose, onStart: () -> Unit) {
    val info = s.info
    Text(info.title, color = Ui.Chalk, fontSize = 17.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
    val meta = listOfNotNull(info.uploader.takeIf { it.isNotEmpty() }, info.duration.takeIf { it > 0 }?.let { VideoDlText.clock(it.toLong()) })
    if (meta.isNotEmpty()) Text(meta.joinToString(" · "), color = Ui.Muted, fontSize = 13.sp)
    Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
        info.choices.forEachIndexed { i, c ->
            val on = i == s.picked
            Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).clickable { VideoDl.pick(i) }.padding(horizontal = 12.dp, vertical = 9.dp), verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(16.dp).clip(CircleShape).border(1.5.dp, Ui.Muted, CircleShape), contentAlignment = Alignment.Center) {
                    if (on) Box(Modifier.size(10.dp).clip(CircleShape).background(Ui.Red))
                }
                Column(Modifier.weight(1f).padding(start = 12.dp)) {
                    Text(c.label, color = Ui.Chalk, fontSize = 15.sp)
                    if (!c.everywhere && c.quality != "audio") Text("nicht auf jedem Gerät abspielbar", color = Ui.Muted, fontSize = 12.sp)
                }
                Text(if (c.size > 0u) uniffi.n0te_ffi.ytdlpSizeText(c.size) else "Größe unbekannt", color = Ui.Muted, fontSize = 14.sp, fontFamily = Voice.metaFont)
            }
        }
    }
    val extra = listOfNotNull(info.subtitles.takeIf { it.isNotEmpty() }?.let { "Untertitel: ${it.joinToString(", ")}" }, info.chapters.takeIf { it > 0u }?.let { "$it Kapitel" })
    if (extra.isNotEmpty()) Text(extra.joinToString(" · "), color = Ui.Muted, fontSize = 13.sp)
    Row(verticalAlignment = Alignment.CenterVertically) {
        Btn("Abbrechen", BtnKind.QUIET) { VideoDl.close() }
        Spacer(Modifier.weight(1f))
        Btn("Herunterladen", BtnKind.PRIMARY) { onStart() }
    }
}

/** The downloads' cards (bottom right of the notebook): how far, ✕; done: size, "In dieses Notizbuch" ([canAttach]: a notebook can take it; [onAction] "attach", "page", "player"), then "Als Video-Seite" / "Im Mini-Player"; or why not. */
@Composable
fun VideoDlCards(modifier: Modifier = Modifier, canAttach: Boolean = false, onAction: (VideoJob, String) -> Unit = { _, _ -> }) {
    if (VideoDl.jobs.isEmpty()) return
    Column(modifier.width(340.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        VideoDl.jobs.forEach { j ->
            Column(Modifier.fillMaxWidth().panel().padding(start = 14.dp, end = 6.dp, top = 8.dp, bottom = 12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    GlyphIcon(if (j.file != null) Glyph.CHECK else if (j.error != null) Glyph.CLOSE else Glyph.DOWN, if (j.file != null) Ui.Red else Ui.Chalk, 16.dp)
                    Text(j.title, color = Ui.Chalk, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f).padding(start = 8.dp))
                    Box(Modifier.size(30.dp).clip(CircleShape).clickable(onClickLabel = if (j.running) "Abbrechen" else "Schließen") { if (j.running) VideoDl.stop(j.id) else VideoDl.dismiss(j.id) }, contentAlignment = Alignment.Center) {
                        GlyphIcon(Glyph.CLOSE, Ui.Muted, 14.dp)
                    }
                }
                when {
                    j.running -> { Box(Modifier.padding(end = 8.dp)) { Bar(j.fraction) }; Text(VideoDlText.progress(j.fraction, j.speed, j.eta, j.joining), color = Ui.Muted, fontSize = 12.sp) }
                    j.attached != null -> Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        Text("Im Notizbuch", color = Ui.Muted, fontSize = 12.sp, modifier = Modifier.weight(1f))
                        Btn("Als Video-Seite", BtnKind.QUIET) { onAction(j, "page") }
                        Btn("Im Mini-Player") { onAction(j, "player") }
                    }
                    j.attaching -> Text("Kommt ins Notizbuch …", color = Ui.Muted, fontSize = 12.sp)
                    j.file != null -> Row(verticalAlignment = Alignment.CenterVertically) {
                        Text("Fertig · ${uniffi.n0te_ffi.ytdlpSizeText(j.bytes.toULong())}", color = Ui.Muted, fontSize = 12.sp, modifier = Modifier.weight(1f))
                        if (canAttach) Btn("In dieses Notizbuch") { onAction(j, "attach") }
                    }
                    else -> Text(j.error ?: "", color = Ui.Muted, fontSize = 12.sp, lineHeight = 16.sp)
                }
            }
        }
    }
}
