package dev.n0bridge.n0te

/**
 * LaTeX as JLaTeXMath (1.0, the Android formula engine) reads it: a few commands that amsmath
 * and the laptop's engines (Typst/MiTeX, TeX) know but JLaTeXMath doesn't, written the way it
 * does. What it still can't read shows as its source with a warning sign (MathSpan), never
 * silently as plain text.
 */
object TexPrep {
    /** Command → what JLaTeXMath draws the same way (whole commands only: `\impliesx` stays). */
    private val SAME = listOf(
        "operatorname" to "\\mathrm",
        "coloneqq" to ":=",
        "eqqcolon" to "=:",
        "lVert" to "\\|",
        "rVert" to "\\|",
        "lvert" to "|",
        "rvert" to "|",
        "implies" to "\\Longrightarrow",
        "impliedby" to "\\Longleftarrow",
        "iff" to "\\Longleftrightarrow",
        "dotsc" to "\\ldots",
        "dotsb" to "\\cdots",
        "dotsm" to "\\cdots",
        "dotsi" to "\\cdots",
        "dots" to "\\ldots",
    )

    fun prepare(latex: String): String {
        var s = latex
        for ((cmd, by) in SAME) s = Regex("\\\\$cmd(?![A-Za-z])").replace(s) { by }
        // Equation numbers have no place in a note's formula.
        return Regex("\\\\tag\\*?\\{[^{}]*\\}").replace(s, "").trim()
    }
}
