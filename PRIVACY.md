# Privacy Policy & Permissions Disclosure for AutumnDeck

**Effective Date:** December 5, 2026  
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

### Strictly Opt-In Features (Off Until Enabled by You)
- **Weather Widget (`Off` by default):** Only when you enable the Weather widget does AutumnDeck query coarse HTTPS IP geolocation (`https://ipwho.is`) and weather forecast (`https://api.open-meteo.com`, fallback `https://wttr.in`) to display temperature and forecast data. No personal data is sent.
- **Live Wallpaper & Custom Media (`Off` by default):** Includes 12 built-in offline D3D11 Live Themes. AutumnDeck **never** scans `Downloads`, `Videos`, `Pictures`, `OneDrive`, or external folders automatically; custom local videos/images are loaded only when you explicitly pick a file via **Browse Media...**.
- **Audio Visualizer / Audio React (`Opt-in` when enabled on dock/taskbar/wallpaper):** Captures desktop audio levels locally via Windows WASAPI loopback strictly in memory for real-time FFT spectrum rendering. Nothing is ever recorded or stored.
- **Clipboard History / Quick Notes Widgets (`Off` by default):** Accessed strictly locally in RAM / local config only while the corresponding desktop widget is enabled.

---

## 3. Local Storage
All user configuration, themes, widget layouts, and preferences are stored locally in `%APPDATA%\AutumnDeck\config.ini` (or inside `.\Data\config.ini` + `.\Data\Shortcuts\` in Portable Mode). AutumnDeck does **not** upload configuration or touch external folders without explicit action.

---

## 4. Distribution & Code Signing
Standalone GitHub Release binaries are currently unsigned. The Microsoft Store edition is digitally signed by Microsoft.
- **Maintainer & Committer:** [@Shreyas123g](https://github.com/Shreyas123g)

---

## 5. Contact
If you have questions regarding privacy or permissions, please open an issue on the [GitHub repository](https://github.com/Shreyas123g/AutumnDeck/issues).
