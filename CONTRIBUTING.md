# Creating & Submitting a Skin to AutumnDeck

Anyone can design an original desktop skin (clock, music deck, weather widget, audio visualizer, or system monitor) and share it in **AutumnDeck → Custom → Online**.

No native code, `.dll` plugins, or `.lua` scripts required — AutumnDeck renders declarative skin bundles (`skin.ini` + `assets/`) natively on Windows with Direct2D & DirectWrite.

---

## Ways to Submit

### Option A — In-App Submit (Easiest)
1. Open **AutumnDeck → Custom → Online → Submit**.
2. Pick your skin folder, click **Test on Desktop** to inspect live rendering on Windows, fill in Name/Author/Category, and confirm the submission rules.
3. Click **Continue with GitHub** — AutumnDeck automatically renders your `696x246` preview, computes SHA-256 checksums, forks the catalog, and opens a Pull Request waiting for approval.

### Option B — Direct Pull Request
1. Add your skin under `skins/<kebab-case-id>/`:
   ```text
   skins/my-cool-clock/
     skin.ini          # Required — AutumnDeck declarative skin layout
     preview.jpg       # Required — JPEG preview (696x246)
     assets/           # Optional — .png, .jpg, .ttf, .otf, or .inc files (no @ in URLs)
   ```
2. Add your entry (with uppercase SHA-256 of LF-normalized `skin.ini` and every file in `assets/`) to `catalog.json` (`schema: 2`).
3. Open a Pull Request targeting the **`catalog`** branch. Automated checks will verify your bundle, file types, sizes, URLs, and SHA-256 checksums.

---

## Starter Templates & AI Prompt

- **Starter templates:** Copy `templates/minimal-clock/` or `templates/music-card/` in this branch and customize colors, fonts, images, and layout.
- **Reporting a skin:** Found a broken, copyrighted, or inappropriate skin? Click **Report** inside **AutumnDeck → Custom → Online** or open a GitHub Issue titled `Catalog Report: <skin-id>`.

---

## Supported AutumnDeck Engine Features

- **Metadata & Layout:** `[Rainmeter]` (`SkinWidth`, `SkinHeight`, `Update`, `Author`, `MouseOverAction`), `[Metadata]` (`Name`, `Author`, `Information`), `[Variables]`, `@Include`, relative coords (`r`/`R`), math formulas, `#CRLF#`
- **Live Color Customizer Hooks:** Define `TextColor=R,G,B` and `AccentColor=R,G,B` in `[Variables]` and use `#TextColor#` / `#AccentColor#` across meters so users can recolor your skin live in AutumnDeck
- **Creator-Defined Skin Options (`[AutumnDeckOptions]`):** Declare safe custom controls right inside `skin.ini` — AutumnDeck renders them automatically in an **Options** modal for your skin and saves per-user overrides live:
  ```ini
  [Variables]
  HourFormat=%H
  HideWeather=0
  BarHeight=6
  GlowColor=242,177,56

  [AutumnDeckOptions]
  HourFormat=Select|24h:%H,12h:%I|%H|Clock Format
  HideWeather=Toggle|0|Hide Weather Readout
  BarHeight=Slider|2,16,6,2|Bar Height
  GlowColor=Color|242,177,56|Glow Color
  ```
  Supported control types: `Toggle|0_or_1|Label`, `Select|Label1:Val1,Label2:Val2|Default|Label`, `Slider|min,max,default,step|Label`, and `Color|R,G,B|Label`.
- **Measures:**
  - `Time` (`Format=%H:%M`, `%A`, `%B`, `%d`, etc.), `CPU`, `PhysicalMemory` / `Memory`, `Battery` / `PowerPlugin`, `Uptime`, `FreeDiskSpace`, `NetIn`, `NetOut`, `Calc`, `String`, `SysInfo`
  - `Weather` (`WeatherType=TempC | TempF | City | Condition`)
  - `NowPlaying` (`PlayerType=Title | Artist | Album | State | Progress | Position | Duration | Cover | Spin`)
  - `AudioLevel` (`Band`, `RMS` for smooth live visualizers)
  - Live conditions: `IfCondition`, `IfAboveValue`, `IfBelowValue`, `IfEqualValue`, `IfMatch`
- **Meters:**
  - `String` (custom `.ttf`/`.otf` fonts, `Angle=`, `InlineSetting=GradientColor | CharacterSpacing | Color`, `ClipString=1`, `StringEffect=Shadow|Border|None`)
  - `Image` (`ImageName`, `Path`/`ImagePath`, `ImageTint`, `ImageAlpha`, `ImageCrop`, `PreserveAspectRatio`, `Tile=1`, `ImageRotate`, `CornerRadius`)
  - `Shape` (`Rectangle`, `Ellipse`, `Line`, `Arc`, `Path`, boolean `Combine` `Union|Intersect|Exclude|Xor`, `LinearGradient`, `RadialGradient`, `StrokeDashes`, `Rotate`/`Scale`/`Offset`, `Extend`, dynamic audio rects)
  - `Bar`, `Roundline`, `Rotator` (rotating PNG hands/vinyl platters), `Line`, `Histogram`
  - `Bitmap` (multi-frame sprite gauges & `BitmapExtend=1` digit strips for flip/Nixie clocks)
  - `Button` (3-frame normal/pressed/hover sprite buttons)
- **Safe Interactive Actions:**
  - Media controls: `[!CommandMeasure <m> "PlayPause" | "Next" | "Previous"]`
  - UI bangs: `[!ShowMeter]`, `[!HideMeter]`, `[!ToggleMeter]`, `[!ShowMeterGroup]`, `[!HideMeterGroup]`, `[!ToggleMeterGroup]`, `[!SetVariable]`, `[!SetOption]`

---

## Security & Quality Rules

Submissions are automatically rejected if they contain:
- Executable or script files (`.dll`, `.exe`, `.bat`, `.ps1`, `.vbs`, `.js`, `.lua`, `.cmd`, `.scr`, `.msi`, `.py`)
- Files larger than **2 MB**
- External non-catalog URLs, `@` characters in URLs, or `..` path traversal
- `Measure=Script`, `RunCommand`, `ShellExecute`, or mismatched SHA-256 hashes
- Re-uploaded third-party copyrighted skins, artwork, or unlicensed fonts

---

## Copy-Paste AI Prompt (Create a Skin Draft)

```text
Create a standalone AutumnDeck desktop widget skin as a single `skin.ini` file.
Rules:
- Use `[Rainmeter]` with explicit `SkinWidth` and `SkinHeight` and `[Metadata]` (`Name`, `Author=YourName`).
- Define `TextColor` and `AccentColor` in `[Variables]` and use `#TextColor#` and `#AccentColor#` so live recoloring works.
- Only use built-in declarative measures (`Time`, `CPU`, `PhysicalMemory`, `Battery`, `Weather`, `NowPlaying`, `AudioLevel`, `Calc`) and meters (`String`, `Image`, `Shape`, `Bar`, `Roundline`, `Rotator`, `Line`, `Histogram`, `Bitmap`, `Button`).
- Do NOT use Lua scripts, `.dll` plugins, shell commands, or external URLs.
Design I want: <describe your clock / music / weather / stats widget here>
```
