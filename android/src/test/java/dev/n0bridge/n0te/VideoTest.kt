package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** pkg2 V: the video player's geometry (VideoGeometry) and what it asks of the core. */
class VideoTest {
    @Test fun theFloatingPlayerSnapsToTheNearestCorner() {
        // A 1000 × 800 room, 16 off the sides, 80 below the top (the tool bar).
        assertEquals(16f to 80f, VideoGeometry.snap(100f, 100f, 300f, 200f, 1000f, 800f, 16f, 80f))
        assertEquals(684f to 584f, VideoGeometry.snap(600f, 500f, 300f, 200f, 1000f, 800f, 16f, 80f))
        assertEquals(684f to 80f, VideoGeometry.snap(900f, 10f, 300f, 200f, 1000f, 800f, 16f, 80f))
        // Kept in the room.
        assertEquals(16f to 80f, VideoGeometry.keep(-50f, -50f, 300f, 200f, 1000f, 800f, 16f, 80f))
        assertEquals(684f to 584f, VideoGeometry.keep(5000f, 5000f, 300f, 200f, 1000f, 800f, 16f, 80f))
        // The pen near it: the other side.
        assertEquals(80f, VideoGeometry.away(584f, 200f, 800f, 16f, 80f))
        assertEquals(584f, VideoGeometry.away(80f, 200f, 800f, 16f, 80f))
    }

    @Test fun thePicturePartFillsTheFrame() {
        // The video at (0, 56) 1280 × 720 CSS px of a page at 2 px per CSS px, into 320 × 180.
        val (s, dx, dy) = VideoGeometry.crop(320f, 180f, listOf(0f, 56f, 1280f, 720f), 2560f, 1600f, 2f)
        assertEquals(0.125f, s, 1e-5f)
        assertEquals(0f, dx, 1e-3f)
        assertEquals(-14f, dy, 1e-3f)
        // Not known yet: the whole page fits, centred.
        val (s2, dx2, dy2) = VideoGeometry.crop(320f, 180f, emptyList(), 2560f, 1600f, 2f)
        assertEquals(0.1125f, s2, 1e-5f)
        assertEquals((320f - 2560f * 0.1125f) / 2f, dx2, 1e-3f)
        assertEquals(0f, dy2, 1e-3f)
    }

    @Test fun aFrameDocksOnlyWhenMostlyInView() {
        assertTrue(VideoGeometry.dockable(100f, 100f, 600f, 381f, 0f, 0f, 1000f, 800f, 160f))
        assertFalse(VideoGeometry.dockable(100f, 700f, 600f, 981f, 0f, 0f, 1000f, 800f, 160f))
        assertFalse(VideoGeometry.dockable(100f, 100f, 200f, 156f, 0f, 0f, 1000f, 800f, 160f))
    }

    @Test fun thePlayersScriptAndAnswersComeFromTheCore() {
        assertTrue(uniffi.n0te_ffi.videoScript(uniffi.n0te_ffi.FfiPlayerCmd.Seek(12.0)).endsWith("('seek',12)"))
        val st = uniffi.n0te_ffi.videoParseState("\"{\\\"ok\\\":true,\\\"t\\\":3,\\\"p\\\":false,\\\"w\\\":160,\\\"h\\\":90,\\\"vw\\\":16,\\\"vh\\\":9,\\\"iw\\\":320,\\\"ih\\\":180}\"")!!
        assertTrue(st.playing)
        assertEquals(listOf(0f, 0f, 160f, 90f), st.picture)
        assertNull(uniffi.n0te_ffi.videoParseState("nonsense"))
        // A local file is answered in parts.
        val r = uniffi.n0te_ffi.videoByteRange("bytes=10-19", 100uL)
        assertEquals(206, r.status.toInt())
        assertEquals(10uL to 19uL, r.first to r.last)
        assertEquals(416, uniffi.n0te_ffi.videoByteRange("bytes=500-", 100uL).status.toInt())
        assertEquals("12:34", uniffi.n0te_ffi.videoFmtTime(754.0))
        assertEquals("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=754s", uniffi.n0te_ffi.videoLinkAt("https://youtu.be/dQw4w9WgXcQ", 754.0))
    }
}
