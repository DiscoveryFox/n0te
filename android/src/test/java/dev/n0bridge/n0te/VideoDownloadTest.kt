package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import uniffi.n0te_ffi.FfiYtFile
import uniffi.n0te_ffi.YtProgress
import uniffi.n0te_ffi.videoGoes
import uniffi.n0te_ffi.videoSyncGet
import uniffi.n0te_ffi.videoSyncSet
import uniffi.n0te_ffi.ytdlpDownloadArgs
import uniffi.n0te_ffi.ytdlpFinish
import uniffi.n0te_ffi.ytdlpInfo
import uniffi.n0te_ffi.ytdlpInfoArgs
import uniffi.n0te_ffi.ytdlpMuxPlan
import uniffi.n0te_ffi.ytdlpTagFromLocation
import uniffi.n0te_ffi.ytdlpVerify
import java.io.File
import java.security.MessageDigest
import java.util.concurrent.atomic.AtomicBoolean

/** "Video herunterladen" on the tablet: what the core decides through the FFI, the texts, the tools' state. */
class VideoDownloadTest {
    private val json = """{"id":"x","title":"Vorlesung","duration":10,"language":"en","formats":[
        {"format_id":"136","ext":"mp4","vcodec":"avc1.4d401f","acodec":"none","height":720,"filesize":900},
        {"format_id":"247","ext":"webm","vcodec":"vp9","acodec":"none","height":1080,"filesize":2000},
        {"format_id":"140","ext":"m4a","vcodec":"none","acodec":"mp4a.40.2","filesize":100},
        {"format_id":"251","ext":"webm","vcodec":"none","acodec":"opus","filesize":120}],
        "automatic_captions":{"en-orig":[],"de":[]},"chapters":[{"start_time":0,"end_time":10,"title":"A"}]}""".toByteArray()

    @Test fun theChoicesAreOnlyPairsMediaMuxerCanJoin() {
        val i = ytdlpInfo(json, "1080", "de")
        assertEquals("", i.problem)
        assertEquals(listOf("720", "1080", "audio"), i.choices.map { it.quality })
        assertEquals(1, i.preferred.toInt())
        assertEquals("webm", i.choices[1].container)
        assertEquals(listOf("720p", "1080p", "Nur Ton"), i.choices.map { it.label })
        assertFalse("VP9 isn't for every device", i.choices[1].everywhere)
        assertEquals(1000uL, i.choices[0].size)
        assertEquals(listOf("en-orig", "de"), i.subtitles)
        val args = ytdlpDownloadArgs(json, "1080", "/d/j", i.subtitles, "/lib/libqjs.so", "/t/cache")!!
        assertTrue(args.windowed(2).any { it == listOf("-f", "247,251") })
        assertTrue(args.windowed(2).any { it == listOf("--js-runtimes", "quickjs:/lib/libqjs.so") })
        assertTrue(args.contains("--ignore-config"))
        assertEquals("playlist", ytdlpInfo("""{"_type":"playlist"}""".toByteArray(), "720", "de").problem)
        assertEquals("unreadable", ytdlpInfo("<html>".toByteArray(), "720", "de").problem)
        assertNull("not a web page", ytdlpInfoArgs("file:///sdcard/x", "", ""))
        assertEquals("https://y.t/w", ytdlpInfoArgs("https://y.t/w", "", "")!!.last())
    }

    @Test fun theFilesBecomeOneAndAreChecked() {
        val mp4 = byteArrayOf(0, 0, 0, 0x18) + "ftypisom".toByteArray() + ByteArray(8)
        val webm = byteArrayOf(0x1a, 0x45, 0xdf.toByte(), 0xa3.toByte(), 0, 0) + "webm".toByteArray()
        val names = listOf("video.f247.webm", "video.f251.webm", "video.en-orig.vtt", "video.webp", "info.json")
        val m = ytdlpMuxPlan(json, "1080", names, listOf(FfiYtFile("video.f247.webm", webm)))
        assertEquals(listOf("join", "video.f247.webm", "video.f251.webm", "video.webm", "webm"), listOf(m.kind, m.video, m.audio, m.to, m.container))
        assertEquals(listOf("video.en-orig.vtt"), m.subtitles)
        assertEquals("video.webp", m.thumbnail)
        // One HLS file (MPEG-TS): copied into an MP4.
        val ts = ByteArray(400).also { it[0] = 0x47; it[188] = 0x47 }
        val one = """{"id":"m","title":"T","duration":5,"formats":[{"format_id":"hls-720","ext":"mp4","vcodec":"avc1.4d401f","acodec":"mp4a.40.2","height":720,"protocol":"m3u8_native"}]}""".toByteArray()
        val r = ytdlpMuxPlan(one, "720", listOf("video.mp4"), listOf(FfiYtFile("video.mp4", ts)))
        assertEquals(listOf("remux", "video.mp4", "video.mp4"), listOf(r.kind, r.from, r.to))
        val dir = File(System.getProperty("java.io.tmpdir"), "n0te-ytdlp-${System.nanoTime()}").apply { mkdirs() }
        try {
            assertEquals("", ytdlpFinish(json, "720", "https://y.t/w", dir.path, "Vorlesung.mp4", 1000uL, mp4, 9.8, listOf("Vorlesung.mp4", "video.de.vtt"), 1uL))
            assertTrue(File(dir, "n0te-video.json").readText().contains("\"file\": \"Vorlesung.mp4\""))
            assertEquals("too_short", ytdlpFinish(json, "720", "", dir.path, "Vorlesung.mp4", 1000uL, mp4, 3.0, emptyList(), 1uL))
            assertEquals("not_media", ytdlpFinish(json, "720", "", dir.path, "Vorlesung.mp4", 1000uL, "<html>".toByteArray(), 0.0, emptyList(), 1uL))
        } finally { dir.deleteRecursively() }
    }

    @Test fun progressLinesFromPythonGiveTheCardItsLine() {
        val p = YtProgress(1000uL)
        assertTrue(p.feed("""n0te-progress {"status": "downloading", "downloaded_bytes": 450, "total_bytes": 900, "filename": "/d/video.f136.mp4", "speed": 2100000.0, "eta": 80}"""))
        assertFalse(p.feed("[info] Downloading 2 format(s): 136,140"))
        assertEquals(0.45f, p.fraction(), 1e-6f)
        assertEquals("45 % · 2,1 MB/s · noch 1:20", VideoDlText.progress(p.fraction(), p.speed(), p.eta(), false))
        assertEquals("Bild und Ton werden zusammengefügt …", VideoDlText.progress(1f, 0.0, -1, true))
        assertEquals("1:02:03", VideoDlText.clock(3723))
        assertTrue(VideoDlText.problem("protected").contains("DRM"))
    }

    @Test fun theToolsStateAndChecksums() {
        val st = YtDlp.parseState("ytdlp=2026.12.12\nfile=yt-dlp-2026.12.12.pyz\nchecked=5\njunk\n=x\n")
        assertEquals(mapOf("ytdlp" to "2026.12.12", "file" to "yt-dlp-2026.12.12.pyz", "checked" to "5"), st)
        assertEquals(st, YtDlp.parseState(YtDlp.stateText(st)))
        assertEquals("2026.12.12", ytdlpTagFromLocation("https://github.com/yt-dlp/yt-dlp/releases/tag/2026.12.12"))
        assertNull(ytdlpTagFromLocation("https://evil/releases/tag/../x"))
        val f = File.createTempFile("n0te-yt", ".pyz")
        try {
            f.writeText("zipapp")
            val hex = MessageDigest.getInstance("SHA-256").digest("zipapp".toByteArray()).joinToString("") { "%02x".format(it) }
            assertTrue(ytdlpVerify("$hex  yt-dlp\n", "yt-dlp", f.path))
            assertFalse(ytdlpVerify("$hex  yt-dlp.exe\n", "yt-dlp", f.path))
            assertFalse(ytdlpVerify("${"0".repeat(64)}  yt-dlp\n", "yt-dlp", f.path))
        } finally { f.delete() }
        assertEquals("abc", String(YtDlp.readUpTo("abcdef".byteInputStream(), 3)))
        val sink = YtSink({}, AtomicBoolean(true))
        sink.line("n0te-progress {}")
        sink.line("ERROR: x")
        assertEquals("ERROR: x", sink.output())
        assertTrue(sink.cancelled())
    }

    @Test fun aFinishedDownloadGoesIntoTheNotebooksVideo() {
        val dir = File(System.getProperty("java.io.tmpdir"), "n0te-ytdlp-attach-${System.nanoTime()}")
        try {
            val job = File(dir, "job").apply { mkdirs() }
            val mp4 = byteArrayOf(0, 0, 0, 0x18) + "ftypisom".toByteArray() + ByteArray(8)
            File(job, "Vorlesung.mp4").writeBytes(mp4)
            File(job, "video.de.vtt").writeText("WEBVTT\n\n00:00.000 --> 00:02.000\nHallo\n")
            assertEquals("", ytdlpFinish(json, "720", "https://www.youtube.com/watch?v=abcdefghijk", job.path, "Vorlesung.mp4", mp4.size.toULong(), mp4, 10.0, listOf("Vorlesung.mp4", "video.de.vtt"), 1uL))
            val lib = uniffi.n0te_ffi.NoteLibrary.open(File(dir, "lib").path)
            val stored = uniffi.n0te_ffi.ytdlpStore(lib, job.path, "de")!!
            assertEquals(listOf("Vorlesung.mp4", "video/mp4"), listOf(stored.name, stored.mime))
            assertEquals("de", stored.transcriptLang)
            val nb = lib.createNotebook("Analysis")
            val id = uniffi.n0te_ffi.ytdlpAttach(nb, job.path, stored)!!
            val v = nb.video(id)!!
            assertEquals(stored.blob, v.file?.blob)
            assertEquals("its chapters came along", 1, v.chapters.size)
            assertTrue(v.transcript.isNotEmpty())
            assertNull("no finished download there", uniffi.n0te_ffi.ytdlpStore(lib, dir.path, "de"))
        } finally { dir.deleteRecursively() }
    }

    @Test fun videosGoWhereTheSettingSaysNeverToGuests() {
        val root = File(System.getProperty("java.io.tmpdir"), "n0te-vsync-${System.nanoTime()}")
        try {
            assertEquals("selected", videoSyncGet(root.path))
            assertTrue(videoSyncSet(root.path, "none"))
            assertEquals("none", videoSyncGet(root.path))
        } finally { root.deleteRecursively() }
        assertTrue(videoGoes("selected", true, "cloud"))
        assertFalse(videoGoes("selected", false, "device"))
        assertFalse(videoGoes("all", true, "guest"))
        assertNotNull(uniffi.n0te_ffi.ytdlpNotice().takeIf { it.contains("YouTube") })
    }

    @Test fun aPageWithSeveralVideosIsOfferedAndTheLinesSayWhereADownloadIs() {
        val js = """{"v":[{"k":"embed","url":"https://www.youtube.com/embed/dQw4w9WgXcQ","w":560,"h":315,"y":400,"t":""},
            {"k":"own","i":0,"src":"https://cdn.example/a.mp4","d":75,"w":640,"h":360,"y":10,"t":"Versuch","p":true}]}"""
        val v = uniffi.n0te_ffi.videoParsePageVideos(js, "https://schule.example/kurs")
        assertEquals(listOf("own", "embed"), v.map { it.kind })
        assertEquals("https://cdn.example/a.mp4", v[0].downloadUrl)
        assertEquals("https://schule.example/kurs#n0te-video=0", v[0].playerUrl)
        assertEquals("https://www.youtube.com/watch?v=dQw4w9WgXcQ", v[1].playerUrl)
        assertEquals("Versuch", VideoDlText.name(v[0], 0, "Kurs"))
        assertEquals("Video 2", VideoDlText.name(v[1], 1, "Kurs"))
        assertEquals("1:15 · schule.example", VideoDlText.about(v[0]))
        val sheet = DlSheet(v, "https://schule.example/kurs", "Kurs")
        assertEquals(listOf(0), sheet.picked.toList())
        sheet.picked.add(1)
        assertEquals(listOf("https://cdn.example/a.mp4", "https://www.youtube.com/watch?v=dQw4w9WgXcQ"), sheet.items().map { it.first })
        assertEquals(listOf("https://y.t/w" to "Seite"), DlSheet(emptyList(), "https://y.t/w", "Seite").items())
        val e = uniffi.n0te_ffi.ytdlpEntries("""{"_type":"playlist","entries":[{"url":"https://a.example/1","title":"Eins","duration":5},{"url":"https://a.example/2"}]}""".toByteArray())
        assertEquals(listOf("Eins", ""), e.map { it.title })
        assertEquals("yt-dlp wird geladen …", VideoDlText.line(DlPhase.TOOLS, 0f, 0.0, -1, 0, 0, null))
        assertEquals("Video wird gesucht …", VideoDlText.line(DlPhase.SEARCH, 0f, 0.0, -1, 0, 0, null))
        assertEquals("3 Videos gefunden: wähle aus", VideoDlText.line(DlPhase.SEVERAL, 0f, 0.0, -1, 3, 0, null))
        assertEquals("Bild und Ton werden zusammengefügt …", VideoDlText.line(DlPhase.JOIN, 1f, 0.0, -1, 0, 0, null))
        assertEquals("nein", VideoDlText.line(DlPhase.FAILED, 0f, 0.0, -1, 0, 0, "nein"))
        assertTrue(VideoDlText.line(DlPhase.DONE, 1f, 0.0, -1, 0, 2_000_000, null).startsWith("Fertig · "))
        assertEquals("Beste", VideoDlText.qualityLabel("best"))
        val snd = uniffi.n0te_ffi.VideoSound()
        assertTrue("the page muted itself", snd.check(true, true, 0.0))
        snd.user(true)
        assertFalse("the person muted it", snd.check(true, true, 9000.0))
    }
}
