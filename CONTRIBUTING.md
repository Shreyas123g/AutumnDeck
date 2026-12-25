# Creating & Submitting a Skin to AutumnDeck

Anyone can create an original desktop skin (clock, music player, turntable, weather widget, audio visualizer, or system monitor) and submit it to **AutumnDeck → Custom → Online**.

No native code or `.dll` plugins required — AutumnDeck renders declarative skins natively on Windows with Direct2D & DirectWrite.

---

## Two Ways to Submit

### Option A — Easiest (No Git required)
1. Test your skin locally in AutumnDeck via **Custom → Online → Import**.
2. Zip your skin folder (`skin.ini`, optional `assets/` PNGs/fonts, and a `preview.jpg`).
3. Open a **[New GitHub Issue](https://github.com/Shreyas123g/AutumnDeck/issues/new)** titled `Skin Submission: <Your Skin Name>`, drag-and-drop your `.zip` and a screenshot, and we'll review and publish it to the catalog for you.

### Option B — Direct Pull Request (Fastest)
1. Add your skin under `skins/<kebab-case-id>/`:
   ```text
   skins/my-cool-clock/
     skin.ini          # Required — declarative skin layout
     preview.jpg       # Required — JPEG preview (~696x330)
     assets/           # Optional — .png, .jpg, .ttf, .otf, or .inc files (no @ in URLs)
   ```
2. Add your entry (with uppercase SHA-256 of LF-normalized `skin.ini` and any `assets`) to `catalog.json` (`schema: 2`).
3. Open a Pull Request targeting the **`catalog`** branch.

---

## Starter Templates & Visual Tools

- **Starter templates:** Copy `templates/minimal-clock/` or `templates/music-card/` in this branch and tweak colors, fonts, and positions.
- **Visual drag-and-drop editor:** You can design `.ini` layouts visually with open-source tools like [rainmeter-editor](https://github.com/kethakav/rainmeter-editor) and test them immediately using **Import** in AutumnDeck.
- **AI-assisted creation:** Paste the short cheat-sheet below into any AI assistant and ask it to generate a `skin.ini` for you, then drop it into **Import**.

---

## Supported AutumnDeck Engine Features

- **Metadata & Layout:** `[Rainmeter]` (`SkinWidth`, `SkinHeight`, `Update`, `Author`, `MouseOverAction`), `[Metadata]` (`Name`, `Author`, `Information`), `[Variables]`, `@Include`, relative coords (`r`/`R`), math formulas, `#CRLF#`
- **Live Color Customizer Hooks:** Define `TextColor=R,G,B` and `AccentColor=R,G,B` in `[Variables]` and use `#TextColor#` / `#AccentColor#` across meters so users can recolor your skin live in AutumnDeck
- **Measures:**
  - `Time` (`Format=%H:%M`, `%A`, `%B`, `%d`, etc.), `CPU`, `PhysicalMemory` / `Memory`, `Battery` / `PowerPlugin`, `Uptime`, `FreeDiskSpace`, `NetIn`, `NetOut`, `Calc`, `String`, `SysInfo`
  - `Weather` (`WeatherType=TempC | TempF | City | Condition`) — plus automatic live weather bridge for classic Weather `WebParser` skins
  - `NowPlaying` (`PlayerType=Title | Artist | Album | State | Progress | Position | Duration | Cover | Spin`)
  - `AudioLevel` (`Band`, `RMS` for smooth live visualizers)
  - Live conditions: `IfCondition`, `IfAboveValue`, `IfBelowValue`, `IfEqualValue`, `IfMatch`
- **Meters:**
  - `String` (custom `.ttf`/`.otf` fonts, `Angle=`, `InlineSetting=GradientColor | CharacterSpacing | Color`, `ClipString=1`, `StringEffect=Shadow|Border`)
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

Submissions are rejected if they contain:
- Native `.dll`, `.exe`, `.bat`, `.ps1`, `.vbs`, `.js`, or `.lua` files
- Arbitrary shell execution or external non-catalog asset URLs
- Re-uploaded third-party copyrighted skins without permission

---

## Copy-Paste AI Prompt (Create a Skin in 1 Minute)

```text
Create a standalone AutumnDeck desktop widget skin as a single `skin.ini` file.
Rules:
- Use `[Rainmeter]` with explicit `SkinWidth` and `SkinHeight` and `[Metadata]` (`Name`, `Author=YourName`).
- Define `TextColor` and `AccentColor` in `[Variables]` and use `#TextColor#` and `#AccentColor#` so live recoloring works.
- Only use built-in declarative measures (`Time`, `CPU`, `PhysicalMemory`, `Battery`, `Weather`, `NowPlaying`, `AudioLevel`, `Calc`) and meters (`String`, `Image`, `Shape`, `Bar`, `Roundline`, `Rotator`, `Line`, `Histogram`, `Bitmap`, `Button`).
- Do NOT use Lua scripts, `.dll` plugins, or shell commands.
Design I want: <describe your clock / music / weather / stats widget here>
```
