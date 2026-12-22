"""Warm yt-dlp worker for the desktop StreamResolver.

Protocol: newline-delimited JSON on stdin/stdout.
  -> first line: {"ready": true, "version": "<yt-dlp version>", "ms": <startup ms>}
  <- request:    {"id": 1, "video": "<11-char id>", "clients": ["visionos"]}
  -> response:   {"id": 1, "ok": true, "client": "...", "duration": 429, "formats": [...]}
              or {"id": 1, "ok": false, "kind": "<error kind>", "message": "<redacted>"}
Stream URLs are written only to stdout for the engine. Nothing is logged, and error
messages are stripped of URLs. Clients are tried in order, then yt-dlp's defaults.
"""
import json
import re
import sys
import time

T0 = time.perf_counter()
import yt_dlp  # noqa: E402


class _Quiet:
    def debug(self, m): pass
    def info(self, m): pass
    def warning(self, m): pass
    def error(self, m): pass


def _redact(text):
    return re.sub(r"https?://\S+", "[url]", str(text))[:300]


def _kind(message):
    m = message.lower()
    table = [
        ("sign in to confirm your age", "age_restricted"), ("age-restricted", "age_restricted"),
        ("private video", "private"), ("video has been removed", "removed"),
        ("account associated with this video has been terminated", "removed"),
        ("members-only", "premium_only"), ("premium", "premium_only"),
        ("not available in your country", "region"), ("blocked it in your country", "region"),
        ("not a bot", "rate_limited"), ("http error 429", "rate_limited"), ("too many requests", "rate_limited"),
        ("video unavailable", "unavailable"), ("this video is not available", "unavailable"),
        ("requested format is not available", "no_formats"),
        ("signature", "extractor"), ("nsig", "extractor"), ("challenge", "extractor"),
        ("unable to extract", "extractor"), ("js runtime", "extractor"),
        ("timed out", "network"), ("name or service not known", "network"),
        ("nodename nor servname", "network"), ("network is unreachable", "network"),
        ("connection", "network"), ("urlopen error", "network"),
        ("incomplete youtube id", "not_found"), ("not a valid url", "not_found"),
    ]
    for needle, kind in table:
        if needle in m:
            return kind
    return "other"


def _formats(info):
    out = []
    for f in info.get("formats") or []:
        if f.get("vcodec") not in (None, "none") or f.get("acodec") in (None, "none"):
            continue
        if not f.get("url") or f.get("protocol") not in ("https", "http"):
            continue
        out.append({
            "format_id": str(f.get("format_id")),
            "acodec": f.get("acodec"),
            "ext": f.get("ext"),
            "abr": f.get("abr"),
            "filesize": f.get("filesize"),
            "url": f["url"],
            "headers": f.get("http_headers") or {},
        })
    return out


def _send(obj):
    sys.stdout.write(json.dumps(obj) + "\n")
    sys.stdout.flush()


def main():
    cache_dir = sys.argv[1] if len(sys.argv) > 1 else None
    base = {"quiet": True, "no_warnings": True, "noplaylist": True, "skip_download": True,
            "logger": _Quiet(), "format": "bestaudio/best"}
    if cache_dir:
        base["cachedir"] = cache_dir
    instances = {}

    def ydl_for(client):
        if client not in instances:
            opts = dict(base)
            if client:
                opts["extractor_args"] = {"youtube": {"player_client": [client]}}
            instances[client] = yt_dlp.YoutubeDL(opts)
        return instances[client]

    ydl_for(None)
    _send({"ready": True, "version": yt_dlp.version.__version__,
           "ms": round((time.perf_counter() - T0) * 1000)})

    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            req = json.loads(line)
            rid, video = req["id"], str(req["video"])
        except Exception:
            continue
        if not re.fullmatch(r"[A-Za-z0-9_-]{11}", video):
            _send({"id": rid, "ok": False, "kind": "not_found", "message": "bad video id"})
            continue
        clients = [c for c in req.get("clients") or [] if isinstance(c, str)] + [None]
        last = ("other", "no attempt")
        done = False
        for client in clients:
            try:
                info = ydl_for(client).extract_info(
                    "https://music.youtube.com/watch?v=" + video, download=False, process=True)
                formats = _formats(info)
                if not formats:
                    last = ("no_formats", "no audio formats")
                    continue
                _send({"id": rid, "ok": True, "client": client or "default",
                       "duration": info.get("duration"), "formats": formats})
                done = True
                break
            except Exception as e:  # yt-dlp raises many types; classify by message
                msg = _redact(e)
                last = (_kind(msg), msg)
                # Stop early when another client cannot help: the item itself is blocked,
                # the network is down, or YouTube's bot check has flagged this IP (asking
                # again with every client would only make the flag worse).
                if last[0] in ("private", "removed", "age_restricted", "region",
                               "premium_only", "not_found", "network", "rate_limited"):
                    break
        if not done:
            _send({"id": rid, "ok": False, "kind": last[0], "message": last[1]})


if __name__ == "__main__":
    main()
