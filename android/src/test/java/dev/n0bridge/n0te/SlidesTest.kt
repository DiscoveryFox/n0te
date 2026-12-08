package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** Slide mode: which pages are slides, in what order, and stepping through them. */
class SlidesTest {
    private fun page(id: String, main: String, side: Int, @Suppress("UNUSED_PARAMETER") n: Int) = Slides.Page(id, "n-$main", side)

    private val placed = listOf(
        page("p1", "p1", 0, 1),
        page("l2", "p2", -1, 2), page("ll2", "p2", -2, 2), page("p2", "p2", 0, 2), page("r2", "p2", 1, 2),
        page("p3", "p3", 0, 3),
    )

    @Test
    fun onlyMainPagesUnlessSidePagesAreSlides() {
        assertEquals(listOf("p1", "p2", "p3"), Slides.order(placed, false))
        assertEquals(listOf("p1", "ll2", "l2", "p2", "r2", "p3"), Slides.order(placed, true))
    }

    @Test
    fun steppingStopsAtTheEnds() {
        val s = Slides.order(placed, false)
        assertEquals("p2", Slides.step(s, "p1", 1))
        assertEquals("p1", Slides.step(s, "p2", -1))
        assertNull(Slides.step(s, "p3", 1))
        assertNull(Slides.step(s, "p1", -1))
        assertEquals("p1", Slides.step(s, "gone", 1))
        assertEquals("2 / 3", Slides.counter(s, "p2"))
    }

    /** Presenting (core present via the bindings): the five fits, and the controls never over the slide. */
    @Test
    fun presentingFitsAsChosenAndTheControlsStayOffTheSlide() {
        val screen = listOf(0f, 0f, 2560f, 1600f)
        val (w, h) = 595f to 842f
        fun overlap(a: List<Float>, b: List<Float>) = maxOf(0f, minOf(a[2], b[2]) - maxOf(a[0], b[0])) * maxOf(0f, minOf(a[3], b[3]) - maxOf(a[1], b[1]))
        for ((fit, _) in Slides.fits) {
            val st = Slides.stage(screen, w, h, fit, false, 2f)
            val shown = listOf(maxOf(st.slide[0], st.area[0]), maxOf(st.slide[1], st.area[1]), minOf(st.slide[2], st.area[2]), minOf(st.slide[3], st.area[3]))
            assertEquals("$fit: controls beside the slide", 0f, overlap(shown, st.controls), 0.01f)
            assertTrue("$fit: on the screen", st.controls[0] >= 0f && st.controls[1] >= 0f && st.controls[2] <= 2560f && st.controls[3] <= 1600f)
            when (fit) {
                "fit" -> { assertEquals(1600f, st.slide[3] - st.slide[1], 0.5f); assertTrue("a page on a wide screen: the column beside it", st.right) }
                "width" -> { assertEquals(st.area[2] - st.area[0], st.slide[2] - st.slide[0], 0.5f); assertEquals("from its top", st.area[1], st.slide[1], 0.5f) }
                "height" -> assertEquals(st.area[3] - st.area[1], st.slide[3] - st.slide[1], 0.5f)
                "fill" -> assertTrue(st.slide[0] <= st.area[0] + 0.5f && st.slide[2] >= st.area[2] - 0.5f && st.slide[1] <= st.area[1] + 0.5f && st.slide[3] >= st.area[3] - 0.5f)
                "stretch" -> { assertTrue("distorted", kotlin.math.abs(st.scaleX - st.scaleY) > 0.1f); for (i in 0..3) assertEquals("exactly the area", st.area[i], st.slide[i], 0.5f) }
            }
        }
        // An unknown fit (a newer app's) fits whole; hidden controls leave the whole screen.
        assertEquals(Slides.stage(screen, w, h, "fit", false, 2f).slide, Slides.stage(screen, w, h, "later", false, 2f).slide)
        assertEquals(screen, Slides.stage(screen, w, h, "fit", true, 2f).area)
    }

    @Test
    fun theClustersSizeAddsUp() {
        // 7 buttons of 38, the counter 64, two dividers 9, 9 gaps of 2, padding 6 each side.
        assertEquals(378f, Slides.row.first, 0.01f)
        assertEquals(46f, Slides.row.second, 0.01f)
        assertEquals(46f, Slides.column.first, 0.01f)
        assertEquals(336f, Slides.column.second, 0.01f)
    }

    @Test
    fun keysTurnAndEscLeaves() {
        assertEquals(1, Slides.key(android.view.KeyEvent.KEYCODE_PAGE_DOWN))
        assertEquals(-1, Slides.key(android.view.KeyEvent.KEYCODE_DPAD_LEFT))
        assertEquals(0, Slides.key(android.view.KeyEvent.KEYCODE_ESCAPE))
        assertNull(Slides.key(android.view.KeyEvent.KEYCODE_A))
    }
}
