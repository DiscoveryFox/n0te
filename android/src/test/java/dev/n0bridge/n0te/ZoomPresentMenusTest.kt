package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Test
import uniffi.n0te_ffi.zoomStep

/** 0.53.0's zoom and Präsentieren menus: what their controls step through and name. */
class ZoomPresentMenusTest {
    /** The zoom menu's − / + (core layout::zoom_step): the next preset, nothing past the ends. */
    @Test fun theZoomStepperGoesThroughThePresets() {
        assertEquals(150f, zoomStep(100f, true))
        assertEquals(75f, zoomStep(100f, false))
        assertEquals(100f, zoomStep(118f, false))
        assertEquals(150f, zoomStep(118f, true))
        assertEquals(300f, zoomStep(300f, true))
        assertEquals(50f, zoomStep(50f, false))
        // From 100 up and back down lands on 100 again.
        var z = 100f
        repeat(3) { z = zoomStep(z, true) }
        assertEquals(300f, z)
        repeat(3) { z = zoomStep(z, false) }
        assertEquals(100f, z)
    }

    /** The Präsentieren menu's notes and submenus: every fit and transition has a name and the fit an icon. */
    @Test fun everyFitAndTransitionIsNamed() {
        assertEquals(listOf("fit", "width", "height", "fill", "stretch"), Slides.fits.map { it.first })
        assertEquals(5, Slides.fits.map { fitGlyph(it.first) }.size)
        assertEquals(listOf("none", "fade", "slide", "zoom"), Slides.transitions.map { it.first })
        assertEquals(3, Slides.speeds.size)
    }
}
