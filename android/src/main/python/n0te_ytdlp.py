"""n0te: runs yt-dlp inside the app's Python (Chaquopy).

yt-dlp itself is not part of the app: its platform-independent zipapp is downloaded at runtime
from yt-dlp's GitHub releases and checked against the release's SHA2-256SUMS (YtDlp.kt). The
arguments come from n0te's core (`ytdlp_info_args` / `ytdlp_download_args`: no config files, no
plugins, the address after `--`); this file only runs them and reports back to `sink`, a Kotlin
object with `line(str)` (yt-dlp's messages and n0te's progress lines) and `cancelled() -> bool`.
"""

import json
import sys

_loaded = None


def _load(zipapp):
    """yt-dlp from the zipapp at `zipapp` (a newer one after an update replaces the old)."""
    global _loaded
    if _loaded != zipapp:
        for name in [m for m in sys.modules if m.split(".")[0] in ("yt_dlp", "yt_dlp_ejs")]:
            del sys.modules[name]
        sys.path[:] = [p for p in sys.path if p != _loaded]
        sys.path.insert(0, zipapp)
        _loaded = zipapp
    import yt_dlp

    return yt_dlp


def version(zipapp):
    """The zipapp's yt-dlp version (it is importable and runs)."""
    _load(zipapp)
    from yt_dlp.version import __version__

    return __version__


class _Logger:
    """yt-dlp's messages to n0te (its own progress lines come from the hook)."""

    def __init__(self, sink):
        self.sink = sink

    def _say(self, msg):
        for line in str(msg).splitlines()[:50]:
            if not line.startswith("n0te-progress "):
                self.sink.line(line[:4000])

    def debug(self, msg):
        # yt-dlp's info lines come as debug without the "[debug] " prefix.
        if not str(msg).startswith("[debug] "):
            self._say(msg)

    def info(self, msg):
        self._say(msg)

    def warning(self, msg):
        self._say("WARNING: " + str(msg) if not str(msg).startswith("WARNING:") else msg)

    def error(self, msg):
        self._say(msg if str(msg).startswith("ERROR:") else "ERROR: " + str(msg))


_KEYS = ("status", "downloaded_bytes", "total_bytes", "total_bytes_estimate", "filename", "speed", "eta")


def run(zipapp, argv, sink):
    """Runs yt-dlp with `argv`. Returns [exit code, JSON about the video for --dump-single-json
    (else "")]; 130 when stopped."""
    yt_dlp = _load(zipapp)
    from yt_dlp.utils import DownloadCancelled, DownloadError

    parsed = yt_dlp.parse_options([str(a) for a in argv])
    opts = dict(parsed.ydl_opts)
    opts["logger"] = _Logger(sink)
    # Progress only through the hook (no text bars in the log).
    opts["progress_template"] = {}
    opts["noprogress"] = True

    def hook(d):
        if sink.cancelled():
            raise DownloadCancelled("stopped")
        p = {k: d.get(k) for k in _KEYS}
        sink.line("n0te-progress " + json.dumps(p, default=str))

    opts["progress_hooks"] = [hook]
    try:
        with yt_dlp.YoutubeDL(opts) as ydl:
            if parsed.options.dumpjson or getattr(parsed.options, "dump_single_json", False):
                if not parsed.urls:
                    return [2, ""]
                info = ydl.extract_info(parsed.urls[0], download=False)
                if sink.cancelled():
                    return [130, ""]
                return [0, json.dumps(ydl.sanitize_info(info), default=str)]
            if parsed.options.load_info_filename:
                code = ydl.download_with_info_file(parsed.options.load_info_filename)
                return [130 if sink.cancelled() else int(code or 0), ""]
            return [2, ""]
    except DownloadCancelled:
        return [130, ""]
    except DownloadError as e:
        if sink.cancelled():
            return [130, ""]
        msg = str(e)
        sink.line(msg if msg.startswith("ERROR:") else "ERROR: " + msg)
        return [1, ""]
    except Exception as e:  # noqa: BLE001 — anything else is reported, never crashes the app
        sink.line("ERROR: " + type(e).__name__ + ": " + str(e)[:2000])
        return [1, ""]
