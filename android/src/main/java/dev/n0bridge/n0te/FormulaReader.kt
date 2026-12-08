package dev.n0bridge.n0te

import java.io.File

/**
 * The formula reader on the tablet itself (core n0te_formula: Pix2Text-MFR, about 120 MB, loaded
 * once with one tap, then offline): handwriting → LaTeX without a laptop. The download runs on
 * a thread of its own (not the I/O thread: it takes minutes); callbacks come on the main thread.
 */
object FormulaReader {
    val dir: String get() = File(N0te.root.parentFile ?: N0te.root, "models").path
    val sizeMb: Long get() = Math.round(uniffi.n0te_ffi.formulaSize().toDouble() / 1_000_000.0)

    fun installed(): Boolean = runCatching { uniffi.n0te_ffi.formulaInstalled(dir) }.getOrDefault(false)

    @Volatile var loading = false; private set

    /** Percent of the running download. */
    fun progress(): Int {
        val all = uniffi.n0te_ffi.formulaSize().toLong().coerceAtLeast(1)
        return (uniffi.n0te_ffi.formulaProgress().toLong() * 100 / all).toInt().coerceIn(0, 100)
    }

    /** Starts the download (no-op while one runs); [done] gets null or the error. */
    fun install(done: (Throwable?) -> Unit) {
        if (loading) return
        loading = true
        Thread({
            val r = runCatching { uniffi.n0te_ffi.formulaInstall(dir) }
            N0te.main.post { loading = false; done(r.exceptionOrNull()) }
        }, "n0te-formula-download").start()
    }

    fun cancel() = uniffi.n0te_ffi.formulaCancel()

    fun remove() = runCatching { uniffi.n0te_ffi.formulaRemove(dir) }

    /** Reads the formula in [png] on a thread of its own; [done] gets the LaTeX or the error. */
    fun read(png: ByteArray, done: (Result<String>) -> Unit) {
        Thread({
            val r = runCatching { uniffi.n0te_ffi.formulaRead(dir, png) }
            N0te.main.post { done(r) }
        }, "n0te-formula").start()
    }
}
