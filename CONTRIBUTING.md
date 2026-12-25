# Contributing a Skin to the AutumnDeck Online Catalog

Anyone can submit an original floating desktop skin (clock, music player, audio visualizer, system monitor, weather readout, or minimalist widget) to appear in **AutumnDeck → Studio → Custom → Online**.

## 1. Skin Folder Layout

Create a lowercase kebab-case folder under `skins/<your-skin-id>/`:

```text
skins/my-cool-clock/
  skin.ini          # Required — Rainmeter-compatible declarative skin
  preview.jpg       # Required — JPEG preview (~696x330)
  @Resources/       # Optional — only .png, .jpg, .ttf, .otf, or .inc files
```

## 2. Supported Declarative Features

AutumnDeck renders skins natively with Direct2D & DirectWrite and supports:

- **Sections:** `[Rainmeter]` (`SkinWidth`, `SkinHeight`, `Update`), `[Metadata]` (`Name`, `Author`, `Information`), `[Variables]`, and `@Include`
- **Live Customizer Hooks:** define `TextColor=R,G,B` and `AccentColor=R,G,B` in `[Variables]` and reference `#TextColor#` / `#AccentColor#` across your meters so users can recolor your skin live from the Customizer bar
- **Measures:** `Time`, `CPU`, `Memory` / `PhysicalMemory`, `Battery` / `PowerPlugin`, `Uptime`, `FreeDiskSpace`, `Calc`, `String`, `Weather` / `AutumnWeather`, plus built-in safe shims for `Plugin=NowPlaying` (`Title`, `Artist`, `State`, `Progress`, `Cover`) and `Plugin=AudioLevel` (`Band`, `RMS`)
- **Meters:** `String`, `Image`, `Shape` (`Rectangle`, `Ellipse`, `Line`, `Arc`), `Bar`, `Roundline`, `Rotator`
- **Safe Click Actions:** media transport commands (`[!CommandMeasure <m> "PlayPause" | "Next" | "Previous"]`)

## 3. Strict Security Policy

Submissions containing any of the following will be rejected automatically:
- Native `.dll` plugins, `.exe` binaries, `.ps1`/`.bat`/`.vbs`/`.js` scripts, or `.lua` scripts
- Shell execution actions or external non-catalog URLs
- Copied or re-uploaded copyrighted Rainmeter skins without original creator license

## 4. Update `catalog.json`

Compute the uppercase SHA-256 of your LF-normalized `skin.ini` (and any files listed in `assets`) and add an entry to `"skins"` in `catalog.json` (schema `2`), then open a pull request targeting the **`catalog`** branch.
