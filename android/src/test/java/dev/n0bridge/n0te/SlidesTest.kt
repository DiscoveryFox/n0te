package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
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

    @Test
    fun keysTurnAndEscLeaves() {
        assertEquals(1, Slides.key(android.view.KeyEvent.KEYCODE_PAGE_DOWN))
        assertEquals(-1, Slides.key(android.view.KeyEvent.KEYCODE_DPAD_LEFT))
        assertEquals(0, Slides.key(android.view.KeyEvent.KEYCODE_ESCAPE))
        assertNull(Slides.key(android.view.KeyEvent.KEYCODE_A))
    }
}
