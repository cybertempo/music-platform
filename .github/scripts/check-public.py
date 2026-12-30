"""Check Git's index without exposing matched content in public CI logs."""
import re
import subprocess
from pathlib import PurePosixPath
from urllib.parse import urlsplit


def git(*args):
    return subprocess.check_output(["git", *args])


def problem(path, data):
    name = path.name.lower()
    if name in {"cookies.txt", "key.properties", "local.properties", ".env"} or (
        name.startswith(".env.") and name != ".env.example"
    ) or path.suffix.lower() in {
        ".jks", ".keystore", ".p12", ".pfx", ".key", ".pem", ".har",
        ".apk", ".aab", ".sqlite", ".sqlite3", ".db",
    }:
        return "private or generated file"
    if path.suffix.lower() in {
        ".mp3", ".mp4", ".wav", ".flac", ".opus", ".ogg", ".webm", ".m4a", ".aac",
    } or data.startswith((b"ID3", b"fLaC", b"OggS")) or data[4:8] == b"ftyp" or (
        data.startswith(b"RIFF") and data[8:12] == b"WAVE"
    ):
        return "media file requires explicit provenance review"
    if re.search(rb"-----BEGIN (?:[A-Z0-9]+ )*PRIVATE KEY-----", data):
        return "private key"
    if re.search(rb"data:(?:audio|video)/[^,]{1,90},[A-Za-z0-9+/]{4096}", data):
        return "embedded recording"
    for raw in re.findall(rb'''https?://[^\s"'<>()\\]+''', data):
        try:
            url = urlsplit(raw.decode("utf-8", "ignore"))
        except ValueError:
            continue
        if url.password:
            return "credentials in URL"
        if (url.hostname or "").endswith(".googlevideo.com") or url.path == "/videoplayback":
            # Redaction tests use deliberately invalid short placeholders.
            if re.search(r"(?:^|&)(?:sig|signature|lsig|expire|ip|s|id)=(?!SECRET(?:&|$)|…)[^&\s]+", url.query):
                return "possible signed playback URL"


def indexed_files():
    # Read index objects directly, including filenames containing newlines.
    for record in git("ls-files", "--stage", "-z").split(b"\0"):
        if record:
            info, name = record.split(b"\t", 1)
            mode, oid, stage = info.split()
            if stage != b"0":
                raise SystemExit("Resolve index conflicts first")
            if mode != b"160000":
                yield name.decode(), oid


def blobs(paths):
    with subprocess.Popen(
        ["git", "cat-file", "--batch"], stdin=subprocess.PIPE, stdout=subprocess.PIPE
    ) as process:
        for name, oid in paths.items():
            process.stdin.write(oid + b"\n")
            process.stdin.flush()
            _, kind, size = process.stdout.readline().split()
            if kind != b"blob":
                raise SystemExit("Expected a Git blob")
            data = process.stdout.read(int(size))
            if process.stdout.read(1) != b"\n":
                raise SystemExit("Incomplete Git response")
            yield name, data


def main():
    paths = dict(indexed_files())
    errors = []
    assets = "packages/ui/assets/"
    copies = {}
    for name, data in blobs(paths):
        reason = problem(PurePosixPath(name), data)
        if reason:
            errors.append(f"{name!r} - {reason}")
        if name == "LICENSE" or name.startswith(assets):
            copies[name] = data
        if name.endswith(".ttf") and name.startswith(assets):
            if name[:-4] + "-OFL.txt" not in paths:
                errors.append(f"{name!r} - missing font licence")
    if not copies.get("LICENSE") or copies.get(assets + "GPL-3.0.txt") != copies["LICENSE"]:
        errors.append("Bundled GPL text must match LICENSE")
    for notice in ["NOTICES.txt", "Xendale-NOTICES.txt"]:
        if not copies.get(assets + notice):
            errors.append("Missing " + notice)
    if errors:
        raise SystemExit("\n".join(errors))
    print(f"Checked {len(paths)} tracked files and bundled notices.")


if __name__ == "__main__":
    main()
