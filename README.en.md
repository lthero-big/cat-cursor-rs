# DeskPaw

[中文](README.md) | English

A lightweight desktop pet that runs alongside your mouse cursor by default, or sits anywhere on your desktop to lounge, dress up, eat dried fish, and chase a yarn ball. Targets Windows 10/11 first, with shared core logic separated from Windows code for future macOS support.

> **Live Website & Playground**: [https://lthero.cat/](https://lthero.cat/) · **Download Windows v1.0.0**: [GitHub Releases](https://github.com/lthero-big/deskpaw/releases/latest) (Windows 10/11 x64, unzip and run)

![DeskPaw live rendering preview: built-in animals, mix-and-match outfits, and idle animations](docs/assets/deskpaw-preview.gif)

## Key Features

- **Fluid Motion, Light on Resources**: Running, turning, rolling, stretching, and idle moves blend smoothly into one another with no hard cuts, and only the small area around your pet is redrawn to keep everyday resource usage low.
- **21 Built-In Animals**: Includes 21 built-in cats, dogs, Call Duck, Sleepy Duck, fox, bunny, bear, and hamster, with category filtering in Settings (Cats, Dogs, Ducks, Rabbits & Others).
- **46 Mix-and-Match Garments + Custom Coat & Outline Colors**: 46 individual outfit pieces across 7 areas (head, eyes, ears, neck, body, back, feet) and 6 built-in theme sets (Maid, Wizard, Pirate, Musketeer, Knight, Merchant). Supports visual click-to-wear cards, named saved looks, random outfits, per-area fur recoloring, outline width/color customization, and direct numeric/hex input.
- **Cursor-Follower & Desktop-Pet Modes**: Chases your cursor by default (paw taps on click, rolls on scroll, purrs when gently shaken, gets dizzy when shaken hard). Uncheck "Follow Cursor" to drag and park your pet anywhere on screen, with a custom-drawn right-click pet menu.
- **Lightweight Play & Footprints**: Feed dried fish, toss and fling a yarn ball, choose from 4 idle toys (yarn ball, wind-up mouse, feather, plush fish), individually toggle 6 idle moves (sway, wiggle pounce, rhythm nod, happy hop, spot spin, cozy loaf), and leave species-matched snow, wet, or mud footprints with configurable duration.
- **6 Customizable Global Hotkeys**: Record, clear, or reset 6 Windows global hotkeys in Settings → Hotkeys: show/hide pet (default `Ctrl+Alt+Shift+C`), open Settings, toggle Follow mode, Feed, Toss Yarn Ball, and Random Outfit.
- **Optional Privacy-First Keyboard Interaction**: Off by default—no keyboard listener is registered while disabled. When turned on, keystrokes map only to ~15 rough physical zones to animate the mini keyboard; the actual key is discarded immediately and never stored, logged, or uploaded.
- **7-Type Independent Content Updates**: Alongside app auto-updates (downloaded automatically and applied on restart), DeskPaw supports digitally verified content packs so animals, garments, theme sets, idle moves, sounds, idle toys, and footprint styles can all update without reinstalling the whole app; new content notifies first and downloads on click (with an optional "Auto-download new content" toggle in Settings). Network requests happen strictly when checking for or downloading updates, with zero telemetry; when auto-update is turned off in Settings, DeskPaw connects only when you manually click "Check for updates".

## Usage

### Quick Controls

- **Launch & Settings**: Download and unzip the Windows 10/11 x64 release archive from [GitHub Releases](https://github.com/lthero-big/deskpaw/releases/latest), then double-click `deskpaw.exe` to start; the settings window opens automatically (can be disabled under "Startup" on the Settings page; silent after an auto-update restart). Double-clicking while running brings up Settings instead of starting a second instance. You can also double-click or right-click the tray paw icon.
- **Launch at Startup**: Off by default. Toggle it under "Startup" on the Settings page—turning it off removes the startup entry immediately. It registers only for the current user (no administrator privileges required) and starts the pet quietly in the background without opening Settings. If disabled in Windows Task Manager's Startup Apps, Settings reflects it as off and toggling it back on restores it.
- **Global Hotkeys**: In Settings → Hotkeys, click any binding to record a new shortcut (saved and registered immediately; press `Esc` or switch windows to cancel, or clear/reset individually). Show/Hide Pet defaults to `Ctrl+Alt+Shift+C`; Open Settings, Toggle Follow, Feed, Toss Yarn Ball, and Random Outfit start unbound. Supports `Ctrl`/`Alt`/`Win` + key (optionally with `Shift`) or bare `F1–F12`; conflicts keep the previous binding. Shortcuts are registered with Windows and recording captures only keys delivered to the Settings window.
- **Desktop Pet Mode**: Uncheck "Follow Cursor" in the tray menu, then drag your pet anywhere on screen (position persists across restarts). Right-click the pet for the quick menu: Feed, Toss/Stow Yarn Ball, Random Outfit, Follow Cursor, or Settings.
- **Feeding & Yarn Ball**: "Feed" drops dried fish—move your cursor near it (or wait in desktop mode) and the pet walks over to eat. Tossing a yarn ball makes the pet chase, pounce, and swat it; you can also grab and fling the ball yourself.
- **Outfits & Coat Colors**: Click any garment thumbnail to put it on and click again to take it off; save named looks to reuse across characters. "Random Outfit" keeps your custom coat colors intact; "Take Off All" restores the character's default look.
- **Wake-Up Recovery**: After waking from a nap or dizzy fall, the pet lingers nearby briefly before running back to your cursor; wait durations and chase speed are configurable in Settings. Occasional cursor batting when idle can be toggled off.

### Command-Line Options

```text
deskpaw.exe [--display wgpu|layered] [--follow 24] [--follow-drag 40]
deskpaw.exe --background   Start without opening the Settings window (combinable with options above)
deskpaw.exe --quit         Exit the running instance
deskpaw.exe --restore      Exit and force-restore the system arrow cursor
```

- `--display wgpu` (default) uses DirectX 12 hardware acceleration on Windows (falling back automatically if no GPU is available); `--display layered` uses offscreen layered-window blitting for compatibility.
- Default follow rate is `24` (scaled by `40/24` while dragging).
- Settings are stored in `%LOCALAPPDATA%\DeskPaw` (automatically migrating from `%LOCALAPPDATA%\CatCursorRs` if present); startup/error logs are written to `%TEMP%\deskpaw.log`.

## Privacy, Attribution & License

- **Privacy**: Connects only to check for and download signed software/content updates (when auto-update is off, connects only on manual check); uploads no user data. Keyboard interaction is off by default and discards exact keys immediately.
- **Upstream Attribution**: Originally referenced and ported from [brocketdesign/cat-cursor](https://github.com/brocketdesign/cat-cursor) (baseline v1.4, commit `f4417f81`). Upstream declares no license; ported portions are excluded from this repository's license. See [NOTICE.md](NOTICE.md) and [docs/porting.md](docs/porting.md).
- **Audio**: `crates/audio/sounds/` contains no upstream audio. Animal sounds are edited from verified CC0 / public domain recordings and interaction sounds are synthesized; see [crates/audio/sounds/README.md](crates/audio/sounds/README.md).
- **License**: Original code written for DeskPaw is licensed under [MITNC-1.1](LICENSE) (MIT + No Capture; source-available, not an OSI open-source license).

---

## Architecture & Development

| Directory | Contents |
|---|---|
| `crates/core` | Platform-independent core: acts, rig, follower, characters, wardrobe, theme sets, idle moves, toys, and footprints (testable on Linux) |
| `crates/render` | `wgpu` renderer for textures/PNGs, plus build-time thumbnail atlas generator `web_thumbs` for the website |
| `crates/effects` | Vector effects, food, yarn ball, idle toys, and mini-keyboard rendering |
| `crates/audio` | Audio loading, synthesis, and playback |
| `crates/settings` | Local settings storage and legacy migration |
| `crates/app` | Entrypoint and OS layer: transparent window, cursor replacement, input, global hotkeys, tray, settings studio |
| `crates/update` | Signed app auto-update & Ed25519 content-pack updater (check, download, verify, swap, rollback) |
| `site` | Landing page powered by `cat-core` / `cat-render` compiled to WebAssembly + WebGL2 with a build-time thumbnail atlas, live at [lthero.cat](https://lthero.cat/) |

### Build & Test Commands

```sh
cargo test --workspace --locked                         # Render tests require a GPU or mesa-vulkan-drivers on Linux
cargo run -p cat-render --bin sheet -- sheet.png        # Render an overview sheet of all characters × all acts
cargo run -p cat-render --bin outfits                   # Render single-garment and mix-and-match overview sheets
npm --prefix site ci && npm --prefix site run build     # Build the landing page, WebAssembly, and thumbnail atlas (requires wasm-bindgen, ffmpeg + Vulkan/software renderer)
```

- Offscreen Settings window screenshots (on Linux with Noto Sans CJK installed): `STUDIO_SHOTS=./studio cargo test --locked -p cat-cursor studio::tests::screenshots`
- Real Windows desktop end-to-end test (moves the real cursor, ignored by default): `cargo test -p cat-cursor --test desktop -- --ignored --exact works_on_a_real_desktop`

### Developer Docs

- [Adding a New Character](docs/add-character.md)
- [Adding a New Garment](docs/add-outfit.md)
- [Adding an Idle Move](docs/add-move.md)
- [7-Type Content Packs: Packaging & Verification](docs/content.md)
- [Auto-Update Integration, Packaging & Testing](docs/update.md)
- [Upstream Relationship & Differences](docs/porting.md)
- [Performance Measurement & Regression Checks](docs/performance.md)
