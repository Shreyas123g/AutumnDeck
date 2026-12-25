# Creating & Submitting a Skin to AutumnDeck

Anyone can design an original desktop skin (clock, music deck, weather widget, audio visualizer, or system monitor) and share it in **AutumnDeck → Custom → Online**.

No native code, `.dll` plugins, or `.lua` scripts required — AutumnDeck renders declarative skin bundles (`skin.ini` + `assets/`) natively on Windows with Direct2D & DirectWrite.

---

## Two Ways to Submit

### Option A — Drag-and-Drop Issue (No Git required)
1. Package your skin folder (`skin.ini`, optional `assets/` PNGs/fonts, and a `preview.jpg` around `696x330`).
2. Open a **[New GitHub Issue](https://github.com/Shreyas123g/AutumnDeck/issues/new)** titled `Skin Submission: <Your Skin Name>`.
3. Attach your `.zip` and a screenshot, and confirm:
   - `[x] I created this skin or have permission to share it (no copyrighted artwork or fonts without a license).`
4. We review it and publish it to the catalog. After 1–2 clean submissions, repeat creators can be marked **Trusted** for faster approvals.

### Option B — Direct Pull Request (Fastest)
1. Add your skin under `skins/<kebab-case-id>/`:
   ```text
   skins/my-cool-clock/
     skin.ini          # Required — AutumnDeck declarative skin layout
     preview.jpg       # Required — JPEG preview (~696x330)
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
