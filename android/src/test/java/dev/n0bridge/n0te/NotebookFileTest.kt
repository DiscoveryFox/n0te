package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Test

/** The names a notebook's `.n0te` file gets: as titled in the save dialog, plain when shared. */
class NotebookFileTest {
    @Test fun theSaveDialogSuggestsTheTitle() {
        assertEquals("Analysis 1.n0te", NotebookFile.suggestedName("Analysis 1"))
        assertEquals("Übung – Woche 3.n0te", NotebookFile.suggestedName(" Übung – Woche 3 "))
        assertEquals("Notizbuch.n0te", NotebookFile.suggestedName("  "))
        assertEquals("A_B_C_.n0te", NotebookFile.suggestedName("A/B:C?"))
    }

    @Test fun aSharedFileHasAPlainName() {
        assertEquals("Analysis_1.n0te", NotebookFile.shareName("Analysis 1"))
        assertEquals("Übung___Woche_3.n0te", NotebookFile.shareName("Übung – Woche 3"))
        assertEquals("Notizbuch.n0te", NotebookFile.shareName(""))
    }
}
