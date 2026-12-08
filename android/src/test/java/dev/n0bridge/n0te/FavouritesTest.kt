package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class FavouritesTest {
    @Test fun aFavouriteSurvivesBeingStored() {
        val f = Tools.Favourite(marker = false, pen = PenType.FOUNTAIN, color = 0xFFD71921.toInt(), width = 1.6f)
        assertEquals(f, Tools.Favourite.decode(f.encode()))
        val m = Tools.Favourite(marker = true, pen = PenType.BRUSH, color = 0xFF30D158.toInt(), width = 3f)
        assertEquals(m, Tools.Favourite.decode(m.encode()))
    }

    @Test fun everyToolCanBeAFavouriteAndOldEntriesStillLoad() {
        val all = listOf(
            Tools.Favourite("E", mode = "area", width = 18f),
            Tools.Favourite("E", mode = "stroke", width = 0f),
            Tools.Favourite("S", mode = "rect"),
            Tools.Favourite("S", mode = "snip"),
            Tools.Favourite("S", mode = "space"),
            Tools.Favourite("T", color = 0xFFB8C4D6.toInt(), width = 20f),
            Tools.Favourite("F", color = 0xFF1E5BD8.toInt(), mode = "hatch"),
            Tools.Favourite("L"),
        )
        for (f in all) assertEquals(f.encode(), f, Tools.Favourite.decode(f.encode()))
        // As older versions kept pens (four and five fields).
        assertEquals(true, Tools.Favourite.decode("M|BRUSH|4281390936|3.0")?.marker)
        assertEquals(2, Tools.Favourite.decode("P|FOUNTAIN|4292286753|1.6|2")?.dash)
        // A kind a newer version may bring: dropped; nothing but the pens counts as a pen.
        assertNull(Tools.Favourite.decode("X|1|2"))
        assertNull(Tools.Favourite.decode("S|wave"))
        assertEquals(false, Tools.Favourite.decode("L")?.isPen)
        assertEquals(18, Tools.MAX_FAVOURITES)
    }

    @Test fun brokenEntriesAreSkippedAndWidthsStayInRange() {
        assertNull(Tools.Favourite.decode("P|NOPE|1|1"))
        assertNull(Tools.Favourite.decode("garbage"))
        assertNull(Tools.Favourite.decode("P|FOUNTAIN|x|1"))
        assertEquals(Tools.MAX_W, Tools.Favourite.decode("P|FOUNTAIN|4278190080|99")!!.width)
    }
}
