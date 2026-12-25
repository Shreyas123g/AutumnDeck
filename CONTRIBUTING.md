# Submitting a Setup to the AutumnDeck Catalog

Thanks for sharing your desktop setup!

## Requirements

1. **Original work only** — do not upload third-party copyrighted skins or assets you do not have permission to share.
2. **Safe settings only** — `setup.ini` may only include declarative AutumnDeck visual settings (no executables, scripts, DLLs, or shell commands).
3. **Target the `catalog` branch** (not `main`) when opening your Pull Request.

## Steps

1. Create a folder: `packs/<your-pack-id>/` (lowercase letters, numbers, and hyphens only).
2. Add two files inside it:
   - `setup.ini` — your exported AutumnDeck setup profile (`schema=5`, UTF-8, LF line endings).
   - `preview.jpg` — a clean 16:9 screenshot of your setup (`~800 px` wide, under `150 KB`).
3. Compute the SHA-256 hash of `setup.ini`:
   - PowerShell: `Get-FileHash .\packs\<your-pack-id>\setup.ini -Algorithm SHA256`
4. Add one entry to `catalog.json` pointing to `https://raw.githubusercontent.com/Shreyas123g/AutumnDeck/catalog/packs/<your-pack-id>/...` with the exact `sha256`.
5. Open a Pull Request against branch **`catalog`** of `Shreyas123g/AutumnDeck`.
