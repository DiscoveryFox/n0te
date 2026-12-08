package dev.n0bridge.n0te

import uniffi.n0te_ffi.FfiOcrLine
import uniffi.n0te_ffi.FfiOcrPage
import uniffi.n0te_ffi.NotebookHandle

/**
 * Text in PDF pages without a text layer (scanned slides, photos of a board), so the search
 * finds it: ML Kit's text recognition (Latin script), on the device, its model from Google Play
 * services (the APK stays small; until the model is there a page is simply read next time).
 * What is read is stored in the sheet, which syncs: every device (also the laptop on Linux)
 * searches it, and no page is read twice. One notebook at a time, in the background.
 */
object PdfOcr {
    private val running = java.util.concurrent.atomic.AtomicBoolean(false)

    /** Reads the scanned PDF pages of [nb] nobody read yet; [done] (main thread) once something was stored. */
    fun start(nb: NotebookHandle, done: () -> Unit = {}) {
        val pdf = N0te.pdf ?: return
        if (!running.compareAndSet(false, true)) return
        Thread {
            var stored = 0
            try {
                val pages = runCatching { nb.ocrWanted(pdf) }.getOrDefault(emptyList())
                if (pages.isNotEmpty()) {
                    val rec = com.google.mlkit.vision.text.TextRecognition.getClient(com.google.mlkit.vision.text.latin.TextRecognizerOptions.DEFAULT_OPTIONS)
                    try {
                        for (p in pages) {
                            val lines = read(rec, pdf, p) ?: break
                            if (runCatching { nb.setOcr(p.sheetId, lines) }.isSuccess) stored++
                        }
                    } finally {
                        rec.close()
                    }
                }
            } finally {
                running.set(false)
                if (stored > 0) N0te.main.post(done)
            }
        }.apply { isDaemon = true; name = "n0te-pdf-ocr"; priority = Thread.MIN_PRIORITY }.start()
    }

    /** One page drawn and read (null: ML Kit can't read yet, e.g. its model is still coming). */
    private fun read(rec: com.google.mlkit.vision.text.TextRecognizer, pdf: uniffi.n0te_ffi.PdfService, p: FfiOcrPage): List<FfiOcrLine>? {
        val px = OcrRules.widthFor(p.width, p.height)
        val img = runCatching { pdf.renderPage(p.blob, p.page, px.toUInt()) }.getOrNull() ?: return emptyList()
        val bmp = android.graphics.Bitmap.createBitmap(img.width.toInt(), img.height.toInt(), android.graphics.Bitmap.Config.ARGB_8888)
        bmp.copyPixelsFromBuffer(java.nio.ByteBuffer.wrap(img.data))
        val text = try {
            com.google.android.gms.tasks.Tasks.await(rec.process(com.google.mlkit.vision.common.InputImage.fromBitmap(bmp, 0)))
        } catch (e: Exception) {
            return null
        } finally {
            bmp.recycle()
        }
        val k = OcrRules.scale(p.width, img.width.toInt())
        return text.textBlocks.flatMap { it.lines }.mapNotNull { l ->
            val b = l.boundingBox ?: return@mapNotNull null
            l.text.trim().takeIf { it.isNotEmpty() }?.let { FfiOcrLine(it, b.left * k, b.top * k, b.right * k, b.bottom * k) }
        }
    }
}

/** How pages are drawn for OCR, without any screen (JVM tests). */
object OcrRules {
    /** Pixels wide a `w` × `h` pt page is drawn: sharp enough for slide text, the longer side at most 2600 px. */
    fun widthFor(w: Float, h: Float): Int {
        val max = 2600f
        val wide = minOf(2000f, max)
        val atH = wide * h / w.coerceAtLeast(1f)
        return (if (atH > max) max * w / h.coerceAtLeast(1f) else wide).coerceAtLeast(64f).toInt()
    }

    /** Page points per pixel of a page `w` pt wide drawn `px` pixels wide. */
    fun scale(w: Float, px: Int) = w / px.coerceAtLeast(1)
}
