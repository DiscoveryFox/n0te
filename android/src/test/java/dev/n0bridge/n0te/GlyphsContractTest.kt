package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * The desktop draws n0te's icons from the core (crates/core/src/glyphs.rs, a copy of Icons.kt as
 * data). A glyph added or renamed here without the core would be missing there.
 */
class GlyphsContractTest {
    @Test fun theCoreKnowsTheSameGlyphs() {
        assertEquals(Glyph.values().map { it.name }, uniffi.n0te_ffi.glyphNames())
    }
}
