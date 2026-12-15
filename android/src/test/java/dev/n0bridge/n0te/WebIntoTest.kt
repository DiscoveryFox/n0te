package dev.n0bridge.n0te

import java.io.File
import java.net.InetAddress
import java.net.ServerSocket
import java.util.concurrent.atomic.AtomicBoolean
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import uniffi.n0te_ffi.webWalk
import uniffi.n0te_ffi.webWholeFormats
import uniffi.n0te_ffi.webWholePlan

/** Into the notebook from the web pane (WebInto.kt): PDFs downloaded by n0te, the chip's words, the core's walk and plan. */
class WebIntoTest {
    /** Serves on 127.0.0.1 (never the internet): a redirect, a PDF only with the cookie, a page that isn't one, one too big. */
    private fun serve(): String {
        val server = ServerSocket(0, 50, InetAddress.getLoopbackAddress())
        Thread {
            while (true) {
                val s = runCatching { server.accept() }.getOrNull() ?: break
                Thread {
                    s.use { sock ->
                        val head = sock.getInputStream().bufferedReader().let { r -> generateSequence { r.readLine()?.takeIf { it.isNotEmpty() } }.toList() }
                        val path = head.firstOrNull()?.split(" ")?.getOrNull(1) ?: "/"
                        val cookie = head.any { it.startsWith("Cookie:", ignoreCase = true) && it.contains("s=42") }
                        val pdf = "%PDF-1.4\n1 0 obj<<>>endobj\n%%EOF\n".toByteArray()
                        val (status, extra, body) = when {
                            path == "/go" -> Triple("302 Found", "Location: /get?id=3\r\n", ByteArray(0))
                            path.startsWith("/get") && cookie -> Triple("200 OK", "Content-Type: application/pdf\r\nContent-Disposition: attachment; filename*=UTF-8''%C3%9Cbung%201.pdf\r\n", pdf)
                            path.startsWith("/get") -> Triple("403 Forbidden", "", "no".toByteArray())
                            path == "/page" -> Triple("200 OK", "Content-Type: text/html\r\n", "<html>no pdf</html>".toByteArray())
                            path == "/huge" -> Triple("200 OK", "Content-Type: application/pdf\r\n", ByteArray(0))
                            else -> Triple("404 Not Found", "", ByteArray(0))
                        }
                        val length = if (path == "/huge") "300000000" else body.size.toString()
                        val out = sock.getOutputStream()
                        out.write("HTTP/1.1 $status\r\n${extra}Content-Length: $length\r\nConnection: close\r\n\r\n".toByteArray())
                        out.write(body)
                        out.flush()
                    }
                }.start()
            }
        }.apply { isDaemon = true }.start()
        return "http://127.0.0.1:${server.localPort}"
    }

    private fun tmp(): File = File(System.getProperty("java.io.tmpdir"), "n0te-webinto-${System.nanoTime()}").apply { mkdirs() }

    private fun failure(f: () -> Unit): String = try { f(); fail("no failure"); "" } catch (e: Exception) { e.message ?: "" }

    @Test fun aPdfIsDownloadedWithThePagesCookiesThroughARedirectAndNamedByTheServer() {
        val base = serve()
        val dir = tmp()
        var last = 0f
        val asked = ArrayList<String>()
        val f = WebInto.download("$base/go", { u -> asked += u; "s=42" }, "TestAgent", "$base/page", dir, { last = it })
        assertEquals("Übung 1.pdf", f.name)
        assertTrue(f.readBytes().copyOfRange(0, 5).contentEquals("%PDF-".toByteArray()))
        assertEquals(1f, last)
        assertEquals("the cookies for every address on the way", listOf("$base/go", "$base/get?id=3"), asked)
        // Once more: a free name, nothing left half done.
        assertEquals("Übung 1 (2).pdf", WebInto.download("$base/go", { "s=42" }, null, null, dir).name)
        assertFalse(dir.listFiles()!!.any { it.name.endsWith(".part") })
        dir.deleteRecursively()
    }

    @Test fun aPdfThatCantBeHadSaysWhyInGermanAndLeavesNothing() {
        val base = serve()
        val dir = tmp()
        assertEquals("Keine Webadresse: file:///etc/passwd", failure { WebInto.download("file:///etc/passwd", { null }, null, null, dir) })
        assertEquals("Der Server sagt 403", failure { WebInto.download("$base/go", { null }, null, null, dir) })
        assertEquals("Das ist kein PDF", failure { WebInto.download("$base/page", { null }, null, null, dir) })
        assertTrue(failure { WebInto.download("$base/huge", { null }, null, null, dir) }.startsWith("Das PDF ist zu groß"))
        val stop = AtomicBoolean(true)
        assertEquals("Abgebrochen", failure { WebInto.download("$base/go", { "s=42" }, null, null, dir, stop = stop) })
        assertTrue(dir.listFiles()!!.isEmpty())
        dir.deleteRecursively()
    }

    @Test fun pdfsAreKnownAndAskedAboutOneAtATime() {
        assertTrue(WebInto.isPdf("https://x.org/get?id=1", "application/pdf", ""))
        assertTrue(WebInto.isPdf("https://x.org/get?id=1", "application/octet-stream", "attachment; filename=\"Blatt.pdf\""))
        assertTrue(WebInto.isPdf("https://x.org/Folien.pdf", "", ""))
        assertFalse(WebInto.isPdf("https://x.org/a.zip", "application/zip", "attachment; filename=\"a.zip\""))
        val s = WebIntoState()
        val a = PdfAsk("https://x.org/a.pdf", "", "", "application/pdf")
        s.ask(a, now = 10)
        s.ask(a.copy(url = "https://x.org/b.pdf"), now = 10)
        assertEquals("https://x.org/a.pdf", s.pdf?.url)
        // "Abbrechen": quiet for a moment.
        s.pdf = null
        s.quietUntil = 3010
        s.ask(a, now = 2000)
        assertNull(s.pdf)
        s.ask(a, now = 3010)
        assertEquals(a, s.pdf)
        // Not while something runs.
        s.pdf = null
        s.busy = IntoBusy(false, "x")
        s.ask(a, now = 9999)
        assertNull(s.pdf)
    }

    @Test fun theChipSaysHowFarItIs() {
        assertEquals("Ganze Seite wird aufgenommen … 40 %", WebInto.chipText(IntoBusy(true, ""), 0.4f))
        assertEquals("Blatt 1.pdf wird geladen … 100 %", WebInto.chipText(IntoBusy(false, "Blatt 1"), 1.2f))
        assertEquals("1 Seite eingefügt", WebInto.insertedText(1, false))
        assertEquals("3 Seiten eingefügt", WebInto.insertedText(3, false))
        assertEquals("20 Seiten eingefügt · die Seite war länger, der Rest fehlt", WebInto.insertedText(20, true))
        val d = tmp()
        File(d, "a.pdf").writeText("x")
        assertEquals("a (2).pdf", WebInto.freeFile(d, "a").name)
        d.deleteRecursively()
    }

    @Test fun theWalkAndThePlanComeFromTheCore() {
        assertEquals(listOf("a4", "a4-quer", "tablet", "lang"), webWholeFormats().map { it.key })
        assertEquals(WebInto.PAPERS.first().second, "Leer")
        // A page 1000 CSS px long, 400 visible, pictures at 2 px per CSS px.
        val w = webWalk("[0,400,800,1000]")!!
        assertEquals(0f, w.next())
        w.take(0f, 800u)
        w.take(400f, 800u)
        val last = w.take(600f, 800u)
        assertEquals(400u, last.from)
        assertNull(w.next())
        assertFalse(w.cut())
        // 3000 rows, every one different: A4 pages at the picture's width, room on the first for the title.
        val plan = webWholePlan("a4", 1000u, 3000u, (0uL until 3000uL).toList())
        assertTrue(plan.pages.size >= 2)
        assertEquals(34f, plan.pages[0].tiles[0].y)
        assertEquals(3000u, plan.pages.flatMap { it.tiles }.sumOf { it.srcH })
    }
}
