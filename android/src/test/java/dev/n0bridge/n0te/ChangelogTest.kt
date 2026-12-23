package dev.n0bridge.n0te

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File

class ChangelogTest {
    @Test
    fun newestFirstNoDuplicatesNothingEmpty() {
        val all = Changelog.all
        all.zipWithNext().forEach { (a, b) -> assertTrue("${a.version} must come before ${b.version}", Updater.newer(a.version, b.version)) }
        all.forEach { assertTrue("${it.version} has changes", it.items.isNotEmpty() && it.title.isNotBlank()) }
    }

    /** The version being built has its entry on top (else the "new" dialog shows an old one). */
    @Test
    fun theAppsVersionIsTheNewestEntry() {
        val gradle = File("build.gradle.kts").takeIf { it.exists() } ?: File("n0te/build.gradle.kts")
        val version = Regex("versionName = \"([^\"]+)\"").find(gradle.readText())!!.groupValues[1]
        assertEquals(version, Changelog.all.first().version)
    }
}
