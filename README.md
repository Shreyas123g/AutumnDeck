# AutumnDeck Online Presets Catalog (`catalog` branch)

This is an **empty orphan branch** holding only the online setup catalog for [AutumnDeck](https://github.com/Shreyas123g/AutumnDeck). No app source code lives on this branch.

## Structure

```text
catalog.json              # Master index fetched via raw.githubusercontent.com
CONTRIBUTING.md           # How to submit your own AutumnDeck setup
LICENSE                   # CC0-1.0 for starter setup presets
packs/
  <pack-id>/
    setup.ini             # Declarative AutumnDeck setup profile (schema 5)
    preview.jpg           # 16:9 desktop preview (~800px wide, JPEG)
```

## Live Feed URL

```text
https://raw.githubusercontent.com/Shreyas123g/AutumnDeck/catalog/catalog.json
```

Serving over `raw.githubusercontent.com` avoids GitHub REST API rate limits and lets new setups appear without shipping a new app release.

## Safety Rules

- `setup.ini` files contain **only declarative visual settings** (themes, colors, layout positions, built-in styles) — never executables, scripts, DLLs, or external shell commands.
- Every entry in `catalog.json` includes an exact `sha256` hash of `setup.ini` so clients verify integrity before applying.
- Do **not** submit third-party copyrighted Rainmeter skins or scraped gallery files.
