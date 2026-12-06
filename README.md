# Lucid Shutter（《清醒快门》）

A first-person 3D Liminal Space / Dreamcore game built in **Rust + Bevy**, where an external AI dynamically weaves the dream world around you in real time.

> **Spot 5 flaws with your handheld Lucid Camera to shatter the dream — or manage your stamina and sprint fast enough to outrun the AI's generation frontier and force an awakening.**

---

## Core Gameplay

- **AI-Woven Non-Euclidean Liminal World**: Rooms (tiled poolrooms, fluorescent hallways, stairwells, office lobbies, checkered atriums, misty courtyards) stream in dynamically as you explore. Turning away lets the dream subtly rewrite geometry behind your back.
- **Handheld Lucid Camera & Hybrid Smart Judging**:
  - Raise the camera (`Right-Click` / `Q`, or Mobile `CAMERA` button) to scan props, wall plaques, clocks, and frontier terrain seams.
  - **Catch Generation In-Progress**: Photographing a room while it is still visibly materializing (`Weaving` wireframe phase) or snapping the ungenerated void frontier counts as an instant **Terrain Generating Glitch** flaw.
  - **4 Flaw Categories**: Terrain Generating Glitch, Physics/Spatial Error (floating chairs, ceiling staircases, backwards clocks, inverted shadows, upside-down desks), Behind-My-Back Non-Euclidean Mutation, and Absurd Signage / Semantic Logic Error.
  - **Hybrid Judge**: Mid-weave seams, hard physical anomalies, and mutations verify instantly; semantic signage and custom player-typed reasons are evaluated by your configured AI model (with optional live PNG screenshot Vision support!).
- **Realistic Human Stamina & Breathing Physiology**:
  - Sprinting drains stamina and raises heart rate (`BPM`); standing still recovers faster than walking, with realistic post-sprint oxygen-debt delay, lactic slowdown below 25%, and an exhaustion cooldown threshold.
  - High heart rate introduces subtle handheld camera breathing sway — pause for a moment to steady your hands before taking a precise shot.
  - Sprinting into an ungenerated frontier chunk before the AI finishes weaving triggers **Void Breach Awakening** (*"You Outran the Dreamer"*).
- **Dream Assimilation & Difficulty**:
  - False captures raise **Assimilation** (`0% -> 100%`) and trigger **Dream Backlash** (FOV distortion, fog surge, drag, and an immediate behind-the-back mutation).
  - Three difficulty tiers: **Lucid (Easy)**, **Liminal (Normal)**, and **Abyss (Hard)**.
- **Dual Awakening + Hidden 6th Flaw Epilogue**:
  - Both **Lucid Awakening (5/5 Flaws)** and **Void Breach Awakening** transition into a sunlit 3D **Reality Morning Bedroom** — where a subtle **6th flaw** quietly waits for observant players.
- **Tiered Maintenance Logging (`F3` / `LOG`)**:
  - Built-in `ERROR / WARN / INFO / DEBUG / TRACE` tiered logging with automatic secret redaction, in-game log viewer, and size-rotated local log files (`maintenance.log`).
  - Set initial verbosity via `LUCID_LOG_LEVEL=debug` or change it anytime from the Title screen / `F3` overlay.

---

## Controls

| Action | Desktop (Windows / macOS / Linux) | Mobile (Android / iOS) |
| :--- | :--- | :--- |
| **Move** | `W / A / S / D` or Arrow Keys | Bottom-left virtual touch joystick |
| **Look** | Click viewport to lock mouse (`Esc` unlocks) | Drag right half of screen |
| **Sprint** | Hold `Left Shift` | Tap `SPRINT` toggle button |
| **Raise / Lower Camera** | `Right-Click` or `Q` | Tap `CAMERA` button |
| **Shutter / Capture** | `Left-Click` or `Space` (while camera raised) | Tap `SNAP SHUTTER` button |
| **Maintenance Logs** | `F3` | Tap `LOG (F3)` button |

---

## AI Configuration & Security (Zero Hardcoded Secrets)

Because this is a **Public** repository, **no API keys, OAuth Client Secrets, or tokens are ever stored in source control or CI**. All credentials are supplied by the player at runtime and saved strictly in private OS user config storage.

1. **Offline Procedural Dream Mode (Default)**: Works immediately with zero configuration, simulating realistic chunk-weaving latency so both mid-weave photography and outrunning the dreamer are playable out of the box.
2. **API Key Mode** (Open `AI & OAUTH SETTINGS` in-game):
   - **OpenAI-Compatible**: OpenAI, OpenRouter, DeepSeek, Groq, or keyless local proxies like **Ollama** (`http://127.0.0.1:11434/v1`) and **LM Studio**.
   - **Google Gemini**: Direct `generativelanguage.googleapis.com` API key + Vision support.
   - **Anthropic Claude**: Direct `api.anthropic.com/v1/messages` + Vision support.
   - Optional runtime environment overrides: `LUCID_AI_API_KEY`, `LUCID_AI_BASE_URL`, `LUCID_AI_MODEL`.
3. **OAuth 2.0 Mode (Player-Provided Credentials)**:
   - **OpenRouter (PKCE)**: Click `START OAUTH LOGIN` to authorize in browser via `127.0.0.1` loopback (or paste the callback code manually on mobile) — no Client Secret required.
   - **GitHub Models (Device Flow)**: Supply your own GitHub OAuth App Client ID; works identically across Desktop, Android, and iOS via RFC 8628 user code entry.
   - **Google Gemini (PKCE)** & **Custom OAuth 2.0**: Supply your own Client ID and endpoints; PKCE (`S256`) + loopback + manual callback code exchange are handled locally.

---

## Five-Platform Downloads (CI/CD Releases)

All builds are compiled, verified, and packaged exclusively via **GitHub Actions** (`ci.yml` & `release.yml`):

| Platform | Target | Release Package | Notes |
| :--- | :--- | :--- | :--- |
| **Windows** | `x86_64-pc-windows-msvc` | `lucid-shutter-windows-x86_64.zip` | Unzip and run `lucid-shutter.exe` |
| **macOS** | `aarch64-apple-darwin` | `lucid-shutter-macos-arm64.tar.gz` | Extract and launch `LucidShutter.app` |
| **Linux** | `x86_64-unknown-linux-gnu` | `lucid-shutter-linux-x86_64.tar.gz` | Extract and run `./lucid-shutter` |
| **Android** | `aarch64-linux-android` | `lucid-shutter-android-arm64.apk` | Direct installable arm64 APK (`GameActivity`) |
| **iOS** | `aarch64-apple-ios` | `lucid-shutter-ios-arm64-unsigned.ipa` | Unsigned arm64 IPA for AltStore / Sideloadly / Xcode re-signing |

---

## Architecture

- `crates/dream-core`: Pure Rust library (zero GPU dependency) containing chunk blueprints, resilient LLM JSON parsers, Non-Euclidean `DreamDirector`, 4-category hybrid flaw judge, realistic human stamina/heart-rate model, tiered maintenance logger, OAuth 2.0 PKCE/Device Flow, multi-provider AI clients (`rustls` pure-Rust TLS), and offline procedural fallback.
- `crates/lucid-shutter`: Bevy 0.15 3D application (`lib` + `bin`) with procedural liminal PBR geometry/textures, weaving animations, handheld camera viewmodel & PNG capture, procedural WAV audio, dual desktop/mobile inputs, Reality Bedroom epilogue, and native `bevy_ui` menus/HUD.
- `mobile/android` & `mobile/ios`: Gradle (`GameActivity`) and XcodeGen wrappers built cleanly in GitHub Actions.
