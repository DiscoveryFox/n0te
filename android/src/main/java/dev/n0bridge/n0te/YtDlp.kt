package dev.n0bridge.n0te

import android.content.Context
import android.media.MediaCodec
import android.media.MediaExtractor
import android.media.MediaFormat
import android.media.MediaMetadataRetriever
import android.media.MediaMuxer
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.nio.ByteBuffer
import java.util.concurrent.atomic.AtomicBoolean

/**
 * yt-dlp's messages and n0te's progress lines from the Python side (n0te_ytdlp.py), and whether
 * to stop. Called by name from Python (kept in proguard-rules.pro).
 */
class YtSink(private val each: (String) -> Unit, private val stop: AtomicBoolean) {
    private val tail = ArrayDeque<String>()

    fun line(s: String) {
        if (!s.startsWith("n0te-progress ")) synchronized(tail) { tail.addLast(s.take(2000)); while (tail.size > 200) tail.removeFirst() }
        each(s)
    }

    fun cancelled(): Boolean = stop.get()

    /** Its last messages (for the error and whether a newer yt-dlp may help). */
    fun output(): String = synchronized(tail) { tail.joinToString("\n") }
}

/**
 * Video downloads on the tablet (core `ytdlp` through the FFI decides; this runs it): yt-dlp's
 * platform-independent zipapp, downloaded at runtime from its GitHub releases and checked against
 * their SHA2-256SUMS, run in the app's Python (Chaquopy); QuickJS-ng's qjs (built into the APK as
 * libqjs.so: Android runs programs only from the app's native library folder) for YouTube; picture
 * and sound, downloaded as two files, joined with MediaMuxer (no FFmpeg on Android).
 */
object YtDlp {
    /** The tools' folder: the zipapp (`yt-dlp-<version>.pyz`), `state.txt`, yt-dlp's cache. */
    fun dir(ctx: Context) = File(ctx.filesDir, "tools")

    /** Where downloads wait until they become a notebook's videos (`<job>/…`, n0te-video.json). */
    fun incoming(ctx: Context) = File(ctx.filesDir, "videos/incoming")

    /** n0te's QuickJS-ng (in the APK). */
    fun qjs(ctx: Context) = File(ctx.applicationInfo.nativeLibraryDir, "libqjs.so")

    /** What is there. */
    data class Status(val version: String?, val checked: Long, val bytes: Long, val qjs: Boolean) {
        val ready get() = version != null && qjs
    }

    /** `state.txt` (`key=value` lines) as a map. */
    fun parseState(text: String): Map<String, String> =
        text.lines().mapNotNull { l -> l.indexOf('=').takeIf { it > 0 }?.let { l.substring(0, it).trim() to l.substring(it + 1).trim() } }.toMap()

    fun stateText(m: Map<String, String>): String = m.entries.joinToString("") { "${it.key}=${it.value.replace("\n", "")}\n" }

    private fun state(ctx: Context): Map<String, String> = runCatching { parseState(File(dir(ctx), "state.txt").readText()) }.getOrDefault(emptyMap())

    private fun setState(ctx: Context, vararg kv: Pair<String, String>) {
        val m = state(ctx).toMutableMap()
        kv.forEach { m[it.first] = it.second }
        dir(ctx).mkdirs()
        val tmp = File(dir(ctx), ".state.tmp")
        tmp.writeText(stateText(m))
        tmp.renameTo(File(dir(ctx), "state.txt"))
    }

    /** The zipapp in use (null: none). Only a plain file name from the state is taken. */
    fun zipapp(ctx: Context): File? = state(ctx)["file"]?.takeIf { it.matches(Regex("yt-dlp-[0-9.]+\\.pyz")) }?.let { File(dir(ctx), it) }?.takeIf { it.isFile }

    fun status(ctx: Context): Status {
        val z = zipapp(ctx)
        val bytes = dir(ctx).walkTopDown().filter { it.isFile }.sumOf { it.length() }
        return Status(if (z != null) state(ctx)["ytdlp"] ?: "?" else null, state(ctx)["checked"]?.toLongOrNull() ?: 0L, bytes, qjs(ctx).isFile)
    }

    private fun open(url: String, follow: Boolean): HttpURLConnection =
        (URL(url).openConnection() as HttpURLConnection).apply {
            instanceFollowRedirects = follow
            connectTimeout = 20_000
            readTimeout = 60_000
            setRequestProperty("User-Agent", "n0te")
        }

    /** The newest yt-dlp when newer than the one there (or none is there); its version. One at a time. */
    @Synchronized
    fun install(ctx: Context, progress: (Long, Long) -> Unit, stop: AtomicBoolean): String {
        val loc = open(uniffi.n0te_ffi.ytdlpLatestUrl(), false).run { try { getHeaderField("Location") ?: "" } finally { disconnect() } }
        val tag = uniffi.n0te_ffi.ytdlpTagFromLocation(loc) ?: throw IllegalStateException("GitHub: keine Version gefunden")
        val current = state(ctx)["ytdlp"]
        if (zipapp(ctx) != null && current != null && !uniffi.n0te_ffi.ytdlpNewer(tag, current)) {
            setState(ctx, "checked" to System.currentTimeMillis().toString())
            return current
        }
        val asset = uniffi.n0te_ffi.ytdlpAndroidAsset()
        val sums = open(uniffi.n0te_ffi.ytdlpReleaseUrl(tag, "SHA2-256SUMS"), true).run {
            try {
                if (responseCode != 200) throw IllegalStateException("GitHub: HTTP $responseCode")
                inputStream.use { String(readUpTo(it, 1 shl 20)) }
            } finally { disconnect() }
        }
        dir(ctx).mkdirs()
        val part = File(dir(ctx), ".yt-dlp.part")
        try {
            open(uniffi.n0te_ffi.ytdlpReleaseUrl(tag, asset), true).run {
                try {
                    if (responseCode != 200) throw IllegalStateException("yt-dlp: HTTP $responseCode")
                    val all = contentLengthLong
                    if (all > MAX_ZIPAPP) throw IllegalStateException("yt-dlp: zu groß")
                    part.outputStream().use { out ->
                        inputStream.use { inp ->
                            val buf = ByteArray(64 * 1024)
                            var got = 0L
                            while (true) {
                                if (stop.get()) throw InterruptedException("abgebrochen")
                                val n = inp.read(buf)
                                if (n < 0) break
                                got += n
                                if (got > MAX_ZIPAPP) throw IllegalStateException("yt-dlp: zu groß")
                                out.write(buf, 0, n)
                                progress(got, all)
                            }
                        }
                    }
                } finally { disconnect() }
            }
            if (!uniffi.n0te_ffi.ytdlpVerify(sums, asset, part.absolutePath)) throw IllegalStateException("yt-dlp: Prüfsumme stimmt nicht")
            val name = "yt-dlp-$tag.pyz"
            if (!part.renameTo(File(dir(ctx), name))) throw IllegalStateException("yt-dlp: nicht gespeichert")
            setState(ctx, "ytdlp" to tag, "file" to name, "checked" to System.currentTimeMillis().toString())
            return tag
        } finally {
            part.delete()
        }
    }

    /** Older zipapps (after an update; none is running at app start). */
    fun tidy(ctx: Context) {
        val keep = zipapp(ctx)?.name
        dir(ctx).listFiles()?.filter { it.name.startsWith("yt-dlp-") && it.name.endsWith(".pyz") && it.name != keep }?.forEach { it.delete() }
    }

    /** Takes the tools away (the zipapp, its cache). */
    fun remove(ctx: Context) { dir(ctx).deleteRecursively() }

    /** (One at a time: downloads start in parallel since 0.52.0, Python starts once.) */
    @Synchronized
    private fun python(ctx: Context): com.chaquo.python.Python {
        if (!com.chaquo.python.Python.isStarted()) com.chaquo.python.Python.start(com.chaquo.python.android.AndroidPlatform(ctx.applicationContext))
        return com.chaquo.python.Python.getInstance()
    }

    /** Runs yt-dlp with `argv` in Python: exit code and (for the question) its JSON. */
    fun run(ctx: Context, argv: List<String>, sink: YtSink): Pair<Int, String> {
        val z = zipapp(ctx) ?: throw IllegalStateException("yt-dlp fehlt")
        val r = python(ctx).getModule("n0te_ytdlp").callAttr("run", z.absolutePath, argv.toTypedArray(), sink).asList()
        return r[0].toInt() to r[1].toString()
    }

    /** yt-dlp's arguments' common part: n0te's QuickJS, the cache. */
    fun qjsPath(ctx: Context) = qjs(ctx).absolutePath
    fun cache(ctx: Context) = File(dir(ctx), "cache").absolutePath

    /** A file's first bytes (what it is). */
    fun head(f: File): ByteArray = runCatching { f.inputStream().use { readUpTo(it, 512) } }.getOrDefault(ByteArray(0))

    /** A media file's length (seconds; 0: unknown). */
    fun duration(f: File): Double = runCatching {
        val r = MediaMetadataRetriever()
        try { r.setDataSource(f.absolutePath); (r.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull() ?: 0L) / 1000.0 } finally { r.release() }
    }.getOrDefault(0.0)

    /**
     * Copies the tracks `tracks` (extractor, track index) into one file of `out` (MP4 or WebM),
     * interleaved by time. No re-encoding: picture and sound as they came.
     */
    fun mux(tracks: List<Pair<MediaExtractor, Int>>, out: File, webm: Boolean, stop: AtomicBoolean) {
        val muxer = MediaMuxer(out.absolutePath, if (webm) MediaMuxer.OutputFormat.MUXER_OUTPUT_WEBM else MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4)
        try {
            val ids = tracks.map { (ex, i) ->
                ex.selectTrack(i)
                val f = ex.getTrackFormat(i)
                if (f.containsKey(MediaFormat.KEY_ROTATION)) muxer.setOrientationHint(f.getInteger(MediaFormat.KEY_ROTATION))
                muxer.addTrack(f)
            }
            muxer.start()
            val size = tracks.maxOf { (ex, i) -> ex.getTrackFormat(i).let { f -> if (f.containsKey(MediaFormat.KEY_MAX_INPUT_SIZE)) f.getInteger(MediaFormat.KEY_MAX_INPUT_SIZE) else 0 } }.coerceIn(1 shl 20, 16 shl 20)
            val buf = ByteBuffer.allocateDirect(size)
            val info = MediaCodec.BufferInfo()
            val done = BooleanArray(tracks.size)
            while (!done.all { it }) {
                if (stop.get()) throw InterruptedException("abgebrochen")
                // The track whose next sample comes first.
                var k = -1
                var t = Long.MAX_VALUE
                tracks.forEachIndexed { j, (ex, _) ->
                    if (!done[j]) {
                        val st = ex.sampleTime
                        if (st < 0) done[j] = true else if (st < t) { t = st; k = j }
                    }
                }
                if (k < 0) break
                val ex = tracks[k].first
                buf.clear()
                val n = ex.readSampleData(buf, 0)
                if (n < 0) { done[k] = true; continue }
                info.set(0, n, ex.sampleTime, if (ex.sampleFlags and MediaExtractor.SAMPLE_FLAG_SYNC != 0) MediaCodec.BUFFER_FLAG_KEY_FRAME else 0)
                muxer.writeSampleData(ids[k], buf, info)
                ex.advance()
            }
            muxer.stop()
        } finally {
            muxer.release()
        }
    }

    private fun track(ex: MediaExtractor, prefix: String): Int = (0 until ex.trackCount).firstOrNull { ex.getTrackFormat(it).getString(MediaFormat.KEY_MIME)?.startsWith(prefix) == true } ?: -1

    /** Picture of `video` and sound of `audio` into `out`. */
    fun join(video: File, audio: File, out: File, webm: Boolean, stop: AtomicBoolean) {
        val v = MediaExtractor().apply { setDataSource(video.absolutePath) }
        val a = MediaExtractor().apply { setDataSource(audio.absolutePath) }
        try {
            val vi = track(v, "video/")
            val ai = track(a, "audio/")
            if (vi < 0 || ai < 0) throw IllegalStateException("Bild oder Ton fehlt")
            mux(listOf(v to vi, a to ai), out, webm, stop)
        } finally { v.release(); a.release() }
    }

    /** An MPEG-TS file (HLS) into an MP4 (its picture and sound). */
    fun remux(from: File, out: File, stop: AtomicBoolean) {
        val ex = MediaExtractor().apply { setDataSource(from.absolutePath) }
        val ex2 = MediaExtractor().apply { setDataSource(from.absolutePath) }
        try {
            val vi = track(ex, "video/")
            val ai = track(ex2, "audio/")
            val tracks = buildList { if (vi >= 0) add(ex to vi); if (ai >= 0) add(ex2 to ai) }
            if (tracks.isEmpty()) throw IllegalStateException("Keine Spuren")
            mux(tracks, out, false, stop)
        } finally { ex.release(); ex2.release() }
    }

    /** Up to `max` bytes of a stream (InputStream.readNBytes is API 33). */
    fun readUpTo(input: java.io.InputStream, max: Int): ByteArray {
        val out = java.io.ByteArrayOutputStream()
        val buf = ByteArray(8192)
        while (out.size() < max) {
            val n = input.read(buf, 0, minOf(buf.size, max - out.size()))
            if (n < 0) break
            out.write(buf, 0, n)
        }
        return out.toByteArray()
    }

    /** At most this big: yt-dlp's zipapp is ~3 MB. */
    private const val MAX_ZIPAPP = 50L shl 20
}
