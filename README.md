<p align="center">
  <img src="assets/logo.png" alt="Lena" width="84" />
</p>

<h1 align="center">lena</h1>

<p align="center">
  A lightweight, zero-copy Windows 11 game replay recorder, clip library, and NLE built in Rust &amp; GPUI.
</p>

---

## Download & Install (Windows 11 x64)

1. Go to the [**Latest Release**](https://github.com/SpectateHaZe/lena/releases/latest).
2. Download **Setup-Lena-v*-x64.exe**. Quit any running copy from the system tray.
3. Run Setup and open Lena from the Start menu. FFmpeg is included.

Setup installs under %LOCALAPPDATA%\Programs\Lena for your Windows account. It keeps existing clips, settings and startup preferences. Uninstall from Windows Settings under Installed apps. Your library stays on disk.

**Trim a clip** by choosing **Trim clip**, dragging the two handles or using **Start here** and **End here**, then choosing **Save trim as copy**. The copy appears in your Library as an MP4. Use **Export MP4** for a shareable file with your crop and size settings.

---

## Highlights

- **Ultra-low-overhead capture**: Zero-copy DXGI Desktop Duplication → D3D11 scaling → Media Foundation hardware H.264 encode (`< 2%` GPU usage), muxed cleanly into 2-second Rewind segments.
- **4-track isolated audio**: Separate **Desktop/Game**, **Discord**, **Spotify**, and **Microphone** tracks in every clip, with per-track volume sliders and mute in playback and MP4 export.
- **Built-in Mic DSP**: Real-time 512-point STFT spectral noise suppression (`Off` → `Max`), Butterworth high-pass rumble filter (`80` / `120` / `160 Hz`), noise gate, and voice compressor.
- **Fast Library & Importer**: Import clips from Medal, ShadowPlay, OBS, or entire secondary drives in seconds (pure-Rust MP4 header indexing, newest-first HD `960×540` thumbnails, inline clip renaming, favorites, collections, and game filters).
- **Rewind & Clip Editor**: Scrub hours of rolling history, trim in/out, remove interior cuts, export `16:9` / `9:16` / `1:1` MP4s with target file size or quality presets, and copy clips straight to clipboard.
- **Built-in Auto-Updater**: Checks GitHub Releases automatically via native Windows WinHTTP, verifies `SHA256SUMS.txt`, and performs an atomic binary swap & restart without touching your clips or settings.

## Default Shortcuts

| Shortcut | Action |
| --- | --- |
| `F8` | Save last 30 seconds |
| `F9` | Save last 2 minutes |
| `F10` | Save last 5 minutes |
| `F11` | Save last 15 minutes |
| `Ctrl+K` | Command Palette |
| `Space` | Play / Pause (Editor & Rewind) |
| `Left` / `Right` | Seek 5s (`Shift` for 1s) |
| `I` / `O` | Set selection start / end |
| `M` | Toggle bookmark |
| `F2` | Rename current clip |
| `F` | Toggle wide player |

All capture hotkeys and durations are customizable under **Settings → Shortcuts & privacy**.

## Storage & Privacy

Settings, logs, Rewind buffer, and saved clips live locally in `%LOCALAPPDATA%\Lena` (or any drive/folder you choose in **Settings → Import & storage**). Lena never uploads footage or telemetry.

## Building from Source

Requirements: Windows 11, stable Rust (MSVC), Visual Studio C++ Build Tools, Windows SDK, and `ffmpeg.exe`, `ffprobe.exe`, `ffplay.exe` placed in `tools\` (or alongside `lena.exe`).

```powershell
cargo test --locked
cargo build --release --locked
```

To package locally, install Inno Setup 6 and put the FFmpeg executables and their LICENSE in the tools directory.

```powershell
.\scripts\release.ps1
# Or publish directly to GitHub Releases:
.\scripts\release.ps1 -Publish
```

Pushing a tag (`git tag v0.2.0; git push origin v0.2.0`) also triggers [`.github/workflows/release.yml`](.github/workflows/release.yml) to build and publish a GitHub Release automatically.

## License

Source code is licensed under [MIT](LICENSE). Windows installers bundle [Gyan FFmpeg Essentials](https://www.gyan.dev/ffmpeg/builds/) as external executables under their respective licenses.
