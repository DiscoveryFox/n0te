package dev.n0bridge.n0te

import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.net.Uri
import android.os.Environment
import android.provider.MediaStore
import java.io.ByteArrayOutputStream

/**
 * "Als Bild speichern": a part of a page (a cut-out, a selection) as a picture under
 * Pictures/n0te (the gallery shows it), then offered to the share sheet.
 */
object SavePicture {
    /** Where the pictures go, under the shared Pictures folder. */
    const val FOLDER = "n0te"

    /** The file name of a picture made [now]: n0te-2026-12-08-153012.png (or .jpg). */
    fun name(now: java.util.Date = java.util.Date(), ext: String = "png"): String =
        "n0te-" + java.text.SimpleDateFormat("yyyy-MM-dd-HHmmss", java.util.Locale.ROOT).format(now) + ".$ext"

    /** A picture as PNG bytes (no loss: handwriting stays crisp). */
    fun png(bmp: Bitmap): ByteArray = ByteArrayOutputStream().also { bmp.compress(Bitmap.CompressFormat.PNG, 100, it) }.toByteArray()

    /** Stores [bytes] ([mime]: image/png or image/jpeg) under Pictures/n0te in the background; [done] on the main thread. */
    fun save(ctx: Context, bytes: () -> ByteArray, mime: String, done: (Result<Uri>) -> Unit) {
        val app = ctx.applicationContext
        N0te.background({
            val values = ContentValues().apply {
                put(MediaStore.Images.Media.DISPLAY_NAME, name(ext = if (mime == "image/jpeg") "jpg" else "png"))
                put(MediaStore.Images.Media.MIME_TYPE, mime)
                put(MediaStore.Images.Media.RELATIVE_PATH, Environment.DIRECTORY_PICTURES + "/" + FOLDER)
                put(MediaStore.Images.Media.IS_PENDING, 1)
            }
            val r = app.contentResolver
            val uri = r.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values) ?: error("kein Platz für Bilder")
            try {
                r.openOutputStream(uri)?.use { it.write(bytes()) } ?: error("nicht beschreibbar")
                values.clear()
                values.put(MediaStore.Images.Media.IS_PENDING, 0)
                r.update(uri, values, null, null)
            } catch (e: Throwable) {
                r.delete(uri, null, null)
                throw e
            }
            uri
        }, done)
    }

    /** Offers a saved picture to the share sheet. */
    fun share(ctx: Context, uri: Uri, mime: String) {
        val send = Intent(Intent.ACTION_SEND).setType(mime).putExtra(Intent.EXTRA_STREAM, uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        runCatching { ctx.startActivity(Intent.createChooser(send, "Bild teilen")) }
    }
}
