package dev.n0bridge.n0te

import android.content.Context
import android.content.Intent
import android.net.Uri
import java.io.File

/**
 * A notebook as a `.n0te` file (n0te's own format: every page with its history, the pictures;
 * the library's "Importieren" takes it back, merged with a copy that is already there): saved
 * where the user picks (the system's file dialog) or handed to another app.
 */
object NotebookFile {
    const val MIME = "application/octet-stream"

    /** The name the save dialog suggests: the title as it is ("Analysis 1.n0te"), only what file systems refuse replaced. */
    fun suggestedName(title: String): String =
        title.trim().ifBlank { "Notizbuch" }.replace(Regex("[\\\\/:*?\"<>|\\p{Cntrl}]"), "_") + ".n0te"

    /** The name of the file packed for sharing: letters, digits, "-" and "_" only (some apps choke on the rest). */
    fun shareName(title: String): String =
        title.ifBlank { "Notizbuch" }.replace(Regex("[^\\p{L}\\p{N} _-]"), "_").trim().replace(' ', '_').ifBlank { "Notizbuch" } + ".n0te"

    /** Packs notebook [id] into the share folder (the FileProvider's `share/`), I/O thread. */
    fun pack(ctx: Context, id: String, title: String): File {
        val dir = File(ctx.cacheDir, "share").apply { mkdirs() }
        return File(dir, shareName(title)).also { N0te.library.exportBundle(id, it.path) }
    }

    /** Writes notebook [id] as `.n0te` to [uri] (from the save dialog) in the background; [done] on the main thread. */
    fun save(ctx: Context, id: String, title: String, uri: Uri, done: (Result<Unit>) -> Unit) {
        val app = ctx.applicationContext
        N0te.background({
            val f = pack(app, id, title)
            try {
                app.contentResolver.openOutputStream(uri, "wt")?.use { out -> f.inputStream().use { it.copyTo(out) } } ?: error("nicht beschreibbar")
            } finally { f.delete() }
        }, done)
    }

    /** Offers notebook [id] as `.n0te` to the system's share sheet (packed in the background); [done] gets failures. */
    fun share(ctx: Context, id: String, title: String, done: (Result<Unit>) -> Unit) {
        N0te.background({ pack(ctx.applicationContext, id, title) }) { r ->
            done(r.mapCatching { f ->
                val uri = androidx.core.content.FileProvider.getUriForFile(ctx, "${ctx.packageName}.files", f)
                val send = Intent(Intent.ACTION_SEND).setType(MIME).putExtra(Intent.EXTRA_STREAM, uri).putExtra(Intent.EXTRA_TITLE, f.name)
                    .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                ctx.startActivity(Intent.createChooser(send, f.name))
            })
        }
    }
}
