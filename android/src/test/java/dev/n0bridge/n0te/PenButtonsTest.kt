package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Test

/** The pen's buttons and eraser end: which one an event comes from, what each does, what the pen test says. */
class PenButtonsTest {
    private val stylus = 2 // MotionEvent.TOOL_TYPE_STYLUS

    @Test fun eachButtonHasTwoWaysToReportIt() {
        assertEquals(PenButtons.Input.TIP, PenButtons.input(stylus, 0))
        assertEquals(PenButtons.Input.BUTTON1, PenButtons.input(stylus, PenButtons.BUTTON_STYLUS_PRIMARY))
        assertEquals(PenButtons.Input.BUTTON1, PenButtons.input(stylus, PenButtons.BUTTON_SECONDARY))
        assertEquals(PenButtons.Input.BUTTON2, PenButtons.input(stylus, PenButtons.BUTTON_STYLUS_SECONDARY))
        assertEquals(PenButtons.Input.BUTTON2, PenButtons.input(stylus, PenButtons.BUTTON_TERTIARY))
        // Both held: button 1 wins; the eraser end wins over any button.
        assertEquals(PenButtons.Input.BUTTON1, PenButtons.input(stylus, PenButtons.BUTTON_STYLUS_PRIMARY or PenButtons.BUTTON_STYLUS_SECONDARY))
        assertEquals(PenButtons.Input.ERASER_END, PenButtons.input(PenButtons.TOOL_TYPE_ERASER, PenButtons.BUTTON_STYLUS_PRIMARY))
        // The primary mouse button (a mouse used as a pen) is no pen button.
        assertEquals(PenButtons.Input.TIP, PenButtons.input(stylus, 1))
    }

    @Test fun eachInputDoesWhatItsSettingSays() {
        assertEquals("none", PenButtons.action(PenButtons.Input.TIP, "erase", "mark", "laser"))
        assertEquals("erase", PenButtons.action(PenButtons.Input.BUTTON1, "erase", "mark", "laser"))
        assertEquals("mark", PenButtons.action(PenButtons.Input.BUTTON2, "erase", "mark", "laser"))
        assertEquals("laser", PenButtons.action(PenButtons.Input.ERASER_END, "erase", "mark", "laser"))
        assertEquals("select", PenButtons.action(PenButtons.Input.BUTTON2, "none", "select", "erase"))
        // Something unknown stored (a newer version's choice): nothing of its own.
        assertEquals("none", PenButtons.action(PenButtons.Input.BUTTON1, "zoom", "mark", "erase"))
        // The settings list every input once, with a choice of five each.
        assertEquals(listOf("pen_button", "pen_button2", "pen_eraser_end"), PenButtons.INPUTS.map { it.second })
        assertEquals(listOf("erase", "mark", "select", "laser", "none"), PenButtons.CHOICES.map { it.first })
    }

    @Test fun thePenTestSaysWhatN0teDoes() {
        assertEquals("schreibt damit", PenButtons.describe(PenButtons.Input.TIP, "none"))
        assertEquals("Stifttaste 1: radiert damit", PenButtons.describe(PenButtons.Input.BUTTON1, "erase"))
        assertEquals("Stifttaste 2: markiert damit", PenButtons.describe(PenButtons.Input.BUTTON2, "mark"))
        assertEquals("Radierer-Ende: zeigt mit dem Laserpointer", PenButtons.describe(PenButtons.Input.ERASER_END, "laser"))
        assertEquals("Stifttaste 1: wählt damit aus", PenButtons.describe(PenButtons.Input.BUTTON1, "select"))
        assertEquals("Stifttaste 2: nichts (schreibt damit)", PenButtons.describe(PenButtons.Input.BUTTON2, "none"))
    }
}
