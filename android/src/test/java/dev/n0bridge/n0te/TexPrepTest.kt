package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Test

/** LaTeX as JLaTeXMath reads it: amsmath's commands it lacks, written its way (TexPrep). */
class TexPrepTest {
    @Test
    fun commandsJLaTeXMathLacksAreWrittenItsWay() {
        assertEquals("\\mathrm{rank}(A) := n", TexPrep.prepare("\\operatorname{rank}(A) \\coloneqq n"))
        assertEquals("\\| x \\| = | y|", TexPrep.prepare("\\lVert x \\rVert = \\lvert y\\rvert"))
        assertEquals("a \\Longrightarrow b \\Longleftrightarrow c", TexPrep.prepare("a \\implies b \\iff c"))
        assertEquals("1, \\ldots, n \\quad a+\\cdots+z", TexPrep.prepare("1, \\dots, n \\quad a+\\dotsb+z"))
        assertEquals("E = mc^2", TexPrep.prepare("E = mc^2 \\tag{1}"))
        // Whole commands only.
        assertEquals("\\impliesx \\dotsabc", TexPrep.prepare("\\impliesx \\dotsabc"))
    }

    @Test
    fun theFormulasTheLaptopSetsStayAsTheyAre() {
        // The list the desktop's built-in engine (Typst) is tested with, and amsmath basics.
        listOf(
            "\\int_0^1 x^2\\,dx = \\frac{1}{3}",
            "\\sum_{k=1}^{n} k = \\frac{n(n+1)}{2}",
            "f(x) = \\sqrt{x^2+1} \\cdot \\sin\\alpha",
            "\\begin{pmatrix} a & b \\\\ c & d \\end{pmatrix}",
            "\\lim_{x\\to\\infty} \\left(1+\\frac1x\\right)^x = e",
            "\\mathbb{R}\\setminus\\{0\\}",
            "a \\xrightarrow{f} b",
            "\\text{Fläche } A = \\pi r^2",
            "\\begin{cases} x & x \\ge 0 \\\\ -x & x < 0 \\end{cases}",
            "\\binom{n}{k} = \\frac{n!}{k!(n-k)!}",
            "\\vec{v} \\cdot \\vec{w} = |v||w|\\cos\\varphi",
        ).forEach { assertEquals(it, TexPrep.prepare(it)) }
    }
}
