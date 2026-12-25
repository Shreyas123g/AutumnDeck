# AutumnDeck Online Skins Catalog (`catalog` branch)

This is an **empty orphan branch** hosting downloadable floating desktop skins for [AutumnDeck](https://github.com/Shreyas123g/AutumnDeck) (`Custom → Online`). No app source code or desktop suite packs live on this branch.

## Structure

```text
catalog.json              # Master skin index (schema 2) fetched via raw.githubusercontent.com
CONTRIBUTING.md           # How to author and submit a declarative AutumnDeck skin
LICENSE                   # CC0-1.0 for starter skins in this catalog
skins/
  <skin-id>/
    skin.ini              # Declarative Rainmeter-compatible skin definition
    preview.jpg           # Rendered skin preview (~696×330 JPEG)
    @Resources/           # Optional static PNG/JPG images, TTF/OTF fonts, or .inc variables
```

## Live Feed URL

```text
https://raw.githubusercontent.com/Shreyas123g/AutumnDeck/catalog/catalog.json
```

Serving over `raw.githubusercontent.com` avoids GitHub REST API rate limits and lets new community skins appear immediately in **Studio → Custom → Online** without shipping a new app release.

## Safety Rules

- Skins are **100% declarative** (`skin.ini` + optional `.png`/`.jpg`/`.ttf`/`.otf`/`.inc` assets) — never `.dll` plugins, `.exe` binaries, `.lua` scripts, PowerShell/Batch commands, or external URL fetches.
- Every `skin.ini` and asset in `catalog.json` includes an exact `sha256` digest verified by AutumnDeck before installing into `%APPDATA%\AutumnDeck\UserSkins\<id>\`.
- Every installed skin supports live desktop dragging, Scale, Opacity, Text Ink (`#TextColor#`), Accent Color (`#AccentColor#`), and Drop Shadow directly inside AutumnDeck.
- Do **not** submit third-party copyrighted Rainmeter skins or scraped gallery files without permission.
