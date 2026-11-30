package dev.n0bridge.n0te

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PasteWaitingTest {
    private val at = 1_000_000L

    @Test fun justCopiedWaitsUntilPastedOnce() {
        assertTrue(PasteWaiting.now(clip = true, snipping = false, copiedAt = at, pasted = false, nowMs = at + 5_000))
        assertFalse("pasted once: a hold picks things up again", PasteWaiting.now(clip = true, snipping = false, copiedAt = at, pasted = true, nowMs = at + 5_000))
    }

    @Test fun anOldClipboardNoLongerChangesTheHold() {
        assertTrue(PasteWaiting.now(clip = true, snipping = false, copiedAt = at, pasted = false, nowMs = at + PasteWaiting.FRESH_MS - 1))
        assertFalse(PasteWaiting.now(clip = true, snipping = false, copiedAt = at, pasted = false, nowMs = at + PasteWaiting.FRESH_MS))
        assertFalse("a clock that went back counts as old", PasteWaiting.now(clip = true, snipping = false, copiedAt = at, pasted = false, nowMs = at - 1))
    }

    @Test fun aCutOutBeingTakenWaitsEvenWithAnOldOrNoClipboard() {
        assertTrue(PasteWaiting.now(clip = false, snipping = true, copiedAt = 0, pasted = false, nowMs = at))
        assertTrue(PasteWaiting.now(clip = true, snipping = true, copiedAt = 0, pasted = true, nowMs = at))
        assertFalse(PasteWaiting.now(clip = false, snipping = false, copiedAt = 0, pasted = false, nowMs = at))
    }
}
