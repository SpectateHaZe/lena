# Lena Design System

Open on **Library**. Put footage edge-to-edge first. Pair the lowercase wordmark (`lena`) with the luminous violet infinity squircle mark (`assets/logo.png` / `assets/lena.ico`).

## Visual World — Midnight Indigo Studio Darkroom

A calibrated darkroom editing desk anchored to the logo's deep midnight-indigo squircle and glowing iris-lavender infinity ribbon. Hierarchy comes from whisper-quiet indigo tonal surface shifts and lavender-tinted hairlines rather than opaque card outlines or neon borders.

### Surfaces & Borders
- `CANVAS`: `#090912` — deep recessed wells (video viewport, search inputs, segmented control tracks, timeline strip)
- `SHELL`: `#0F0E19` — unified frameless titlebar, 224 px sidebar, and main workspace ground
- `SURFACE`: `#171526` — secondary buttons, tonal tiles, settings rows
- `SURFACE_2`: `#221F36` — active segmented items, hovered buttons
- `ELEVATED`: `#1A182B` — floating overlays (Command Palette, Import Clips sheet, hover scrub preview, toast)
- `HAIRLINE`: `rgba(216, 204, 248, 0.07)` — structural dividers that recede when squinting
- `HAIRLINE_STRONG`: `rgba(216, 204, 248, 0.14)` — focused inputs, active segments, 1 px inset media outlines

### Text Hierarchy (Four Levels)
- `TEXT`: `#F2EFFB` — primary titles, clip names, active labels
- `TEXT_2`: `#A8A3C2` — secondary controls, nav items, descriptions
- `DIM`: `#716B8E` — metadata, timestamps, file sizes, section headers
- `MUTED`: `#4B4666` — placeholders, disabled states, minor ticks

### Accent & Semantic Color
- Default accent: **Iris** `#A78BFA` (user-selectable in Settings → Appearance: Iris `#A78BFA`, Lavender `#C4B5FD`, Periwinkle `#818CF8`, Mint `#5EEAD4`, Coral `#FB7185`, Chalk `#F2EFFB`). Reserved strictly for active trim ranges, playhead scrub bars, toggles, and active markers.
- Recording live crimson: `#EF4444`
- Audio track channels: Game/Desktop `#60A5FA`, Discord `#F87171`, Spotify `#34D399`, Mic `#FBBF24`.

## Typography
- Primary UI face: bundled `Inter` (`ss03`, `calt`, `kern`, `liga`)
- Tabular numeric / timecode face: `Consolas` (durations, timecodes, counts, keycaps only)

## Layout & Surfaces
- **Frameless Titlebar (`40 px`)**: Infinity brand mark, back/forward history chevrons, view title, `Ctrl K` command trigger, compact capture telemetry, Record/Pause toggle, and native caption controls.
- **Unified Sidebar (`224 px`)**: Shares `#0F0E19` ground with workspace; holds Library / Rewind / Settings, quick views (Favorites, Imported), auto-populated Games and Collections with tabular counts, Import clips trigger, and Rewind buffer meter.
- **Library**: Single compact toolbar + borderless 16:9 cinema contact-sheet grid with hover video scrubbing, inline title renaming, draggable obsidian scrollbar, and crisp 960×540 thumbnails.
- **Rewind & Clip Editor**: Seamless edge-to-edge docked split — full-bleed `#090912` video viewport, `276 px` hairline-docked Inspector (`Mixer | Clipping | Export` with Discord size targets), and bottom NLE timeline deck with inline title edit, playback speed, frame step, filmstrip, waveform peaks, trim handles, and session overview bar.
- **Settings**: 5-tab editorial single-column layout (`Recording`, `Audio`, `Shortcuts & privacy`, `Appearance`, `Import & storage`) with live 4-track monitor, customizable mic noise suppression, and draggable scrollbar.
