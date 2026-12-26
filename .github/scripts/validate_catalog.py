#!/usr/bin/env python3
"""Automated safety & integrity validator for the AutumnDeck `catalog` branch."""

from __future__ import annotations

import hashlib
import json
import re
import sys
from pathlib import Path

RAW_PREFIX = "https://raw.githubusercontent.com/Shreyas123g/AutumnDeck/catalog/"
MAX_FILE_BYTES = 2 * 1024 * 1024
MAX_AVATAR_BYTES = 200 * 1024
ALLOWED_ASSET_EXTS = {".png", ".jpg", ".jpeg", ".ttf", ".otf", ".inc"}
ALLOWED_AVATAR_EXTS = {".png", ".jpg", ".jpeg"}
BLOCKED_EXTS = {
    ".dll", ".exe", ".bat", ".ps1", ".vbs", ".js", ".lua",
    ".cmd", ".scr", ".msi", ".py", ".sh", ".com", ".jar",
}
SAFE_ID_RE = re.compile(r"^[a-z0-9][a-z0-9-]{1,62}[a-z0-9]$")
SAFE_HANDLE_RE = re.compile(r"^[a-z0-9][a-z0-9-]{0,47}$")
HEX64_RE = re.compile(r"^[0-9A-Fa-f]{64}$")
BAD_INI_RE = re.compile(
    r"(?im)(^\s*Measure\s*=\s*Script\b|^\s*Plugin\s*=\s*RunCommand\b|\bShellExecute\b)"
)
EXT_URL_RE = re.compile(r"(?i)https?://")


def fail(msg: str) -> None:
    print(f"ERROR: {msg}", file=sys.stderr)
    raise SystemExit(1)


def is_safe_url(url: str) -> bool:
    if not isinstance(url, str) or not url.startswith(RAW_PREFIX):
        return False
    rest = url[len(RAW_PREFIX):]
    return bool(rest) and not any(tok in rest for tok in ("..", "\\", "?", "#", "@", " "))


def sha256_upper(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest().upper()


def url_to_local(root: Path, url: str) -> Path:
    rel = url[len(RAW_PREFIX):]
    p = (root / rel).resolve()
    if root.resolve() not in p.parents:
        fail(f"URL escapes catalog root: {url}")
    return p


def main() -> None:
    root = Path(__file__).resolve().parents[2]
    catalog_path = root / "catalog.json"
    if not catalog_path.is_file():
        fail("catalog.json not found")

    # 1. Scan skins/ and creators/ directories for forbidden files or oversized binaries
    skins_dir = root / "skins"
    if skins_dir.is_dir():
        for fp in skins_dir.rglob("*"):
            if not fp.is_file():
                continue
            ext = fp.suffix.lower()
            if ext in BLOCKED_EXTS:
                fail(f"Forbidden file type in skins/: {fp.relative_to(root)}")
            if fp.stat().st_size > MAX_FILE_BYTES:
                fail(f"File exceeds 2 MB limit: {fp.relative_to(root)}")

    creators_dir = root / "creators"
    if creators_dir.is_dir():
        for fp in creators_dir.rglob("*"):
            if not fp.is_file():
                continue
            ext = fp.suffix.lower()
            if ext in BLOCKED_EXTS or ext not in ALLOWED_AVATAR_EXTS:
                fail(f"Disallowed file type in creators/: {fp.relative_to(root)}")
            if fp.stat().st_size > MAX_AVATAR_BYTES:
                fail(f"Creator avatar exceeds 200 KB limit: {fp.relative_to(root)}")
            hdr = fp.read_bytes()[:8]
            if not (hdr[:3] == b"\xff\xd8\xff" or hdr == b"\x89PNG\r\n\x1a\n"):
                fail(f"Creator avatar is not a valid JPEG/PNG: {fp.relative_to(root)}")

    # 2. Validate catalog.json schema & every entry
    data = json.loads(catalog_path.read_text(encoding="utf-8"))
    if data.get("schema") != 2:
        fail(f"Expected schema == 2, got {data.get('schema')!r}")

    skins = data.get("skins")
    if not isinstance(skins, list) or not skins:
        fail("catalog.json 'skins' must be a non-empty list")

    seen_ids: set[str] = set()
    for entry in skins:
        sid = entry.get("id", "")
        if not SAFE_ID_RE.match(sid):
            fail(f"Invalid skin id: {sid!r}")
        if sid in seen_ids:
            fail(f"Duplicate skin id: {sid!r}")
        seen_ids.add(sid)

        for field in ("name", "preview_url", "ini_url", "sha256"):
            if not entry.get(field):
                fail(f"{sid}: missing required field '{field}'")

        preview_url = entry["preview_url"]
        ini_url = entry["ini_url"]
        ini_sha = entry["sha256"]

        if not is_safe_url(preview_url):
            fail(f"{sid}: disallowed preview_url: {preview_url}")
        if not is_safe_url(ini_url):
            fail(f"{sid}: disallowed ini_url: {ini_url}")
        if not HEX64_RE.match(ini_sha):
            fail(f"{sid}: invalid sha256: {ini_sha}")

        preview_path = url_to_local(root, preview_url)
        if not preview_path.is_file():
            fail(f"{sid}: preview missing: {preview_path.relative_to(root)}")
        if preview_path.stat().st_size > MAX_FILE_BYTES:
            fail(f"{sid}: preview exceeds 2 MB")
        hdr = preview_path.read_bytes()[:8]
        if not (hdr[:3] == b"\xff\xd8\xff" or hdr == b"\x89PNG\r\n\x1a\n"):
            fail(f"{sid}: preview is not a valid JPEG/PNG")

        ini_path = url_to_local(root, ini_url)
        if not ini_path.is_file():
            fail(f"{sid}: skin.ini missing: {ini_path.relative_to(root)}")
        if ini_path.stat().st_size > MAX_FILE_BYTES:
            fail(f"{sid}: skin.ini exceeds 2 MB")
        ini_bytes = ini_path.read_bytes()
        if b"\r\n" in ini_bytes:
            fail(f"{sid}: skin.ini must use LF line endings")
        actual_sha = hashlib.sha256(ini_bytes).hexdigest().upper()
        if actual_sha != ini_sha.upper():
            fail(f"{sid}: skin.ini sha256 mismatch (expected {ini_sha}, got {actual_sha})")

        ini_text = ini_bytes.decode("utf-8", errors="replace")
        if BAD_INI_RE.search(ini_text):
            fail(f"{sid}: forbidden directive found in skin.ini")
        # Reject non-catalog URLs inside skin.ini
        for line in ini_text.splitlines():
            stripped = line.strip()
            if stripped.startswith(";"):
                continue
            if EXT_URL_RE.search(stripped) and RAW_PREFIX not in stripped:
                fail(f"{sid}: external URL disallowed in skin.ini: {stripped}")

        # Validate optional creator handle & DP avatar
        author_handle = entry.get("author_handle")
        if author_handle:
            if not isinstance(author_handle, str) or not SAFE_HANDLE_RE.match(author_handle):
                fail(f"{sid}: invalid author_handle: {author_handle!r}")

        avatar_url = entry.get("avatar_url")
        avatar_sha = entry.get("avatar_sha256")
        if avatar_url:
            if not is_safe_url(avatar_url) or not avatar_url.startswith(RAW_PREFIX + "creators/"):
                fail(f"{sid}: disallowed avatar_url: {avatar_url}")
            av_path = url_to_local(root, avatar_url)
            if not av_path.is_file():
                fail(f"{sid}: avatar missing: {av_path.relative_to(root)}")
            if av_path.stat().st_size > MAX_AVATAR_BYTES:
                fail(f"{sid}: avatar exceeds 200 KB")
            av_hdr = av_path.read_bytes()[:8]
            if not (av_hdr[:3] == b"\xff\xd8\xff" or av_hdr == b"\x89PNG\r\n\x1a\n"):
                fail(f"{sid}: avatar is not a valid JPEG/PNG")
            if avatar_sha:
                if not isinstance(avatar_sha, str) or not HEX64_RE.match(avatar_sha):
                    fail(f"{sid}: invalid avatar_sha256: {avatar_sha!r}")
                actual_av_sha = sha256_upper(av_path)
                if actual_av_sha != avatar_sha.upper():
                    fail(f"{sid}: avatar_sha256 mismatch (expected {avatar_sha}, got {actual_av_sha})")

        # Validate optional assets
        for asset in entry.get("assets", []):
            rel = asset.get("path", "")
            aurl = asset.get("url", "")
            asha = asset.get("sha256", "")
            if not rel or rel.startswith("/") or ".." in rel or ":" in rel or "\\" in rel:
                fail(f"{sid}: unsafe asset path: {rel!r}")
            if Path(rel).suffix.lower() not in ALLOWED_ASSET_EXTS:
                fail(f"{sid}: disallowed asset extension: {rel!r}")
            if not is_safe_url(aurl):
                fail(f"{sid}: disallowed asset url: {aurl}")
            if not HEX64_RE.match(asha):
                fail(f"{sid}: invalid asset sha256 for {rel}")
            apath = url_to_local(root, aurl)
            if not apath.is_file():
                fail(f"{sid}: asset missing: {apath.relative_to(root)}")
            if apath.stat().st_size > MAX_FILE_BYTES:
                fail(f"{sid}: asset exceeds 2 MB: {rel}")
            actual_asha = sha256_upper(apath)
            if actual_asha != asha.upper():
                fail(f"{sid}: asset sha256 mismatch for {rel} (expected {asha}, got {actual_asha})")

    print(f"OK: validated {len(skins)} catalog skins cleanly.")


if __name__ == "__main__":
    main()
