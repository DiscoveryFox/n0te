package dev.n0bridge.n0te

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTrack
import android.widget.Toast
import java.util.Calendar

/**
 * 1.0: which design shows (core design_pick, the same as the laptop's looks::follow): the chosen
 * one, a folder's own ("Eigenes Design je Ordner") or the night's ("Tag und Nacht"). A design
 * that is hard to read is never shown silently (Lesbarkeits-Schutz).
 */
object Looks {
    /** The reason said last (once, not on every step). */
    private var told = ""

    /** Shows the design for [folder] (null: no folder on screen) now; true when it changed. */
    fun follow(folder: String?, ctx: Context? = null): Boolean {
        val chosen = Themes.byId(Settings.theme)
        var next = chosen
        if (Settings.folderDesigns || Settings.dayNight) {
            val c = Calendar.getInstance()
            val offset = java.util.TimeZone.getDefault().getOffset(c.timeInMillis) / 60_000
            val pick = runCatching {
                uniffi.n0te_ffi.designPick(
                    uniffi.n0te_ffi.FfiPlan(Settings.theme, Settings.folderDesigns, Settings.folderRules, Settings.dayNight, Settings.theme, Settings.nightDesign, Settings.nightWhen),
                    folder, (c.get(Calendar.HOUR_OF_DAY) * 60 + c.get(Calendar.MINUTE)).toUInt(), c.get(Calendar.DAY_OF_YEAR).toUInt(), offset, Themes.folder)
            }.getOrNull()
            if (pick != null) {
                next = Themes.byId(pick.id)
                if (pick.whyDe.isNotEmpty() && pick.whyDe != told && ctx != null) Toast.makeText(ctx, pick.whyDe, Toast.LENGTH_LONG).show()
                told = pick.whyDe
            }
        }
        val changed = next.id != Ui.theme.id || next != Ui.theme
        if (changed) Ui.theme = next
        return changed
    }
}

/**
 * The little sounds (core sounds): a tap, a switch, "gemerkt". Off unless the person turns
 * "Töne" on; the design says which kind.
 */
object Sounds {
    private val cache = HashMap<String, AudioTrack>()

    /** [cue]: "tap", "toggle", "saved". */
    fun play(cue: String) {
        if (!Settings.soundsOn) return
        hear(Ui.look.sounds, cue)
    }

    /** Plays [kind]'s sound whatever the switch says (the Werkstatt's "Anhören"). */
    fun hear(kind: String, cue: String) {
        if (kind == "none" || kind.isEmpty()) return
        runCatching {
            val track = cache.getOrPut("$kind/$cue") {
                val pcm = uniffi.n0te_ffi.lookSound(kind, cue).toShortArray()
                if (pcm.isEmpty()) return
                AudioTrack.Builder()
                    .setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_ASSISTANCE_SONIFICATION).setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION).build())
                    .setAudioFormat(AudioFormat.Builder().setSampleRate(uniffi.n0te_ffi.lookSoundRate().toInt()).setEncoding(AudioFormat.ENCODING_PCM_16BIT).setChannelMask(AudioFormat.CHANNEL_OUT_MONO).build())
                    .setTransferMode(AudioTrack.MODE_STATIC)
                    .setBufferSizeInBytes(pcm.size * 2)
                    .build().also { it.write(pcm, 0, pcm.size) }
            }
            if (track.playState == AudioTrack.PLAYSTATE_PLAYING) track.stop()
            track.reloadStaticData()
            track.play()
        }
    }
}
