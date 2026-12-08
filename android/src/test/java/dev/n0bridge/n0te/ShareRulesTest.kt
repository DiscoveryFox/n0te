package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** "Wohin?": the title from the file, the folder preselected, a subfolder named in the dialog. */
class ShareRulesTest {
    @Test
    fun titlesComeFromTheFileName() {
        assertEquals("Vorlesung 03", ShareRules.titleOf("Vorlesung_03.pdf"))
        assertEquals("Skript", ShareRules.titleOf("Skript.PDF"))
        assertEquals("PDF", ShareRules.titleOf(null))
        assertEquals("PDF", ShareRules.titleOf(".pdf"))
    }

    @Test
    fun theFolderOpenLastIsPreselected() {
        assertEquals("Uni/WS26", ShareRules.preselected("Uni/WS26", "Privat"))
        assertEquals("Privat", ShareRules.preselected(null, "Privat"))
        assertEquals("", ShareRules.preselected(null, ""))
        assertEquals("Uni", ShareRules.preselected(" Uni / ", ""))
    }

    @Test
    fun aSubfolderGoesInsideTheOneChosen() {
        assertEquals("Uni/Mathe", ShareRules.joined("Uni", " Mathe "))
        assertEquals("Neu", ShareRules.joined("", "Neu"))
        assertEquals("Uni/A B", ShareRules.joined("Uni", "A/B"))
        assertNull(ShareRules.joined("Uni", "  "))
        assertEquals("Vorlesung über An…", ShareRules.short("Vorlesung über Analysis", 18))
    }
}
