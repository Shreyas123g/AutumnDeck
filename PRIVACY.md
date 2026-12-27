# Privacy Policy & Permissions Disclosure for AutumnDeck

**Effective Date:** December 27, 2026  
**Project:** AutumnDeck  
**Maintainer:** Shreyas ([@Shreyas123g](https://github.com/Shreyas123g))  
**Repository:** [https://github.com/Shreyas123g/AutumnDeck](https://github.com/Shreyas123g/AutumnDeck)

---

## 1. No Telemetry or Data Collection
AutumnDeck is free and open-source desktop software. It does **not** collect, store, profile, or transmit any personally identifiable information, keystrokes, browsing history, device identifiers, or usage telemetry to the developer or any third party.

---

## 2. Feature & Permission Breakdown

### Core Features (Enabled for Taskbar & Dock Functionality)
- **Window & Taskbar Management (Win32 / UI Automation):** Enumerates open top-level windows, reads window titles/icons, and adjusts taskbar/work-area layout locally in memory so the replacement dock/taskbar works accurately.
- **Pinned Shortcuts & Launcher Grid:** Reads your Windows taskbar pinned `.lnk` / AppUserModelID shortcuts to mirror them in the dock. In **Portable Mode**, `.lnk` shortcuts are copied into `.\Data\Shortcuts\` with relative paths (`Data\Shortcuts\...`) so portable configs never store personal `C:\Users\...` paths.

### Optional Update Check (On by Default — Toggleable Anytime)
- **In-App Update Check (`On` by default, toggleable Off anytime in `⚙` App Settings):** Checks for new releases when Auto-Check Updates is enabled or when you click **Check Updates**:
  - **Microsoft Store Edition:** Official Windows Microsoft Store service (`Windows.Services.Store`) only — never contacts GitHub.
  - **Installer / Portable Editions:** HTTPS requests to `https://github.com/Shreyas123g/AutumnDeck/releases/latest` (`latest.json` SHA-256 manifest) solely to compare version numbers and download user-confirmed Setup `.exe` or Portable `.zip` updates. In Portable Mode, updates stage and replace binaries strictly inside the portable app folder (`.\Data\update_tmp\`, `.\Data\update_stage\`) without touching `%APPDATA%` or overwriting `.\Data\`.

### Strictly Local / On-Device Opt-In Features
- **Spotlight Search (`Alt + Space` — Only When Opened/Typed):** Indexes Start Menu apps, open windows, and searches your local user folders (`Desktop`, `Documents`, `Downloads`, `Pictures`, `Videos`, `Music`) purely on-device to show instant results, live image thumbnails, and Recent Launches (stored locally). Queries are **never** uploaded; pressing Enter on a web fallback simply opens your default browser.
- **Dynamic Notch Privacy Indicators & Utility Tools:**
  - **Camera & Microphone Privacy Dots:** Reads local Windows registry consent timestamps (`HKCU`/`HKLM`) and active WASAPI capture sessions (`IAudioSessionManager2`) solely to show whether a camera or mic is currently in use. Never records or inspects audio/video unless you click **Rec** or **Voice Memo**.
  - **Drop Shelf, Image OCR, File Converter & Recorders:** Everything runs locally on your PC using Windows Imaging/OCR APIs, local file I/O, and optional local FFmpeg. Files never leave your device.
  - **Audio Visualizer / Audio React (`Opt-in`):** Captures desktop audio levels locally via Windows WASAPI loopback strictly in memory for real-time FFT spectrum rendering. Nothing is ever recorded or stored.
  - **Clipboard History / Quick Snippets / Quick Notes (`Off` or On Action):** Accessed strictly locally in RAM / local config only when used or enabled.
- **AI Coding Agent Live Status Hook Server (`127.0.0.1:47831`):** Binds strictly to the local loopback interface (`127.0.0.1` — unreachable from external networks) to receive optional status events from local coding tools when configured by the user.
- **Phone Wi-Fi Drop / Remote Server (`On Action` Only):** Only when you explicitly open **Phone QR / Remote** inside the Dynamic Notch Drop Shelf does AutumnDeck start a temporary local-LAN HTTP server so your phone on the same Wi-Fi can send/receive files or control media. Closing it stops the listener.

### Network-Connected Opt-In Features (Off / Only When Used)
- **Community Online Skins & Wallpapers (`On Browse`):** When you open the **Online** tabs in Studio, AutumnDeck fetches public catalog JSON, preview images, and user-chosen skins/wallpapers over HTTPS from GitHub (`raw.githubusercontent.com/Shreyas123g/AutumnDeck/catalog/` and `Shreyas123g/AutumnDeck-Wallpapers`), verifying downloads by SHA-256.
- **Optional Catalog Star Ratings:** Community skin/wallpaper ratings use a lightweight anonymous HTTPS API (`autumndeck-ratings.autumndeck92.workers.dev`) without user accounts or personal data.
- **In-App Community Submissions (GitHub Device Flow — `Only When You Click Submit`):** Uses GitHub's official OAuth Device Flow (`public_repo` scope, no embedded `client_secret`) so you can fork and open a Pull Request directly from the app. Your OAuth token is encrypted locally using **Windows DPAPI** (`CryptProtectData`) tied to your Windows account and is never transmitted to the developer. Submitting creates a public GitHub Pull Request under your GitHub username.
- **Synced Lyrics (`lrclib.net` — `Off` / Only When Enabled):** Only when you open or toggle **Lyrics** inside the Dynamic Notch does AutumnDeck send the current track name and artist over HTTPS to `https://lrclib.net` to retrieve synced lyrics.
- **Weather Widget / Notch Weather (`Off` by default):** Only when you enable Weather does AutumnDeck query coarse HTTPS IP geolocation (`https://ipwho.is`) and weather forecast (`https://api.open-meteo.com`, fallback `https://wttr.in`) to display temperature and forecast data. No personal data is sent.
- **Live Wallpaper & Custom Media (`Off` by default):** Includes 41 built-in offline D3D11 Live Worlds and a bundled offline Depth Anything V2 Small (Apache 2.0) model for Spatial Photo 3D. Custom local videos/images load only when you explicitly pick them via **Browse Media...** (or open Spotlight Search to find local files).

---

## 3. Local Storage
All user configuration, themes, widget layouts, recent Spotlight launches, and DPAPI-protected optional GitHub tokens are stored locally in `%APPDATA%\AutumnDeck\` (or inside `.\Data\` in Portable Mode). AutumnDeck does **not** upload your configuration or personal files without your explicit action.

---

## 4. Distribution & Code Signing
Standalone GitHub Release binaries are currently unsigned. The Microsoft Store edition is digitally signed by Microsoft. The public `main` branch contains Free-only open-source code with no `Windows.Services.Store` purchase code or proprietary AutumnDeck Plus shaders/assets.
- **Maintainer & Committer:** [@Shreyas123g](https://github.com/Shreyas123g)

---

## 5. Contact
If you have questions regarding privacy, permissions, or community catalog reports, please open an issue on the [GitHub repository](https://github.com/Shreyas123g/AutumnDeck/issues).
