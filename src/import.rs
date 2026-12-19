use super::*;
use std::collections::HashSet;
use std::sync::atomic::AtomicUsize;

pub static CANCEL_IMPORT: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceKind {
    Medal,
    Drive,
    Folder,
}

#[derive(Clone, Debug)]
pub struct ImportSource {
    pub label: String,
    pub path: PathBuf,
    pub count: usize,
    pub kind: SourceKind,
}

const VIDEO_EXTS: &[&str] = &["mp4", "mkv", "mov", "webm", "avi", "m4v", "ts", "flv"];

// Always skipped anywhere (temp/thumbnail/cache/system dirs)
const SKIP_DIRS_ALWAYS: &[&str] = &[
    ".thumbnails",
    "thumbnails",
    "temp",
    "tmp",
    "editor",
    "$recycle.bin",
    "system volume information",
    "cache",
    "node_modules",
    ".git",
    ".nuke",
    "windows",
    "windowsapps",
    "program files",
    "program files (x86)",
    "programdata",
    "appdata",
    "msocache",
    "recovery",
    "perflogs",
];

// Skipped when scanning an entire drive root so game installs / OS folders don't pollute clips
const SKIP_DIRS_DRIVE_ROOT: &[&str] = &[
    "steamlibrary",
    "steamapps",
    "steam",
    "epic games",
    "epic game",
    "riot games",
    "xboxgames",
    "ea games",
    "ubisoft",
    "battle.net",
    "gog galaxy",
    "oyunlar",
    "games",
    "genshin impact game",
    "playcover",
    "lena",
    "rewind",
    "system",
    "system64",
    "servers",
    "aftereffects",
    "ae plugins",
    "windows 11.pvm",
    "fotograflar",
    "pictures",
    "photos",
    "images",
];

const GENERIC_PARENTS: &[&str] = &[
    "clips",
    "edits",
    "medal",
    "videos",
    "video",
    "desktop",
    "downloads",
    "documents",
    "captures",
    "recordings",
    "rewind",
    "lena",
    "harddisk",
    "galeri",
    "gallery",
    "vidofoto",
    "screen recording",
];

fn is_video(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    VIDEO_EXTS.iter().any(|&v| ext.eq_ignore_ascii_case(v))
}

fn is_drive_root(path: &Path) -> bool {
    let s = path.to_string_lossy();
    let trimmed = s.trim_end_matches(['\\', '/']);
    trimmed.len() == 2 && trimmed.ends_with(':')
}

fn should_skip_dir(name: &str, drive_scan: bool) -> bool {
    let low = name.to_lowercase();
    if low.starts_with('.') || SKIP_DIRS_ALWAYS.contains(&low.as_str()) {
        return true;
    }
    if drive_scan && SKIP_DIRS_DRIVE_ROOT.contains(&low.as_str()) {
        return true;
    }
    if drive_scan && (low.ends_with(".pvm") || low.contains("steamlibrary")) {
        return true;
    }
    false
}

pub fn collect_videos(roots: &[PathBuf]) -> Vec<PathBuf> {
    collect_videos_limited(roots, usize::MAX, 10)
}

fn collect_videos_limited(roots: &[PathBuf], limit: usize, max_depth: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut stack: Vec<(PathBuf, usize, bool)> = roots
        .iter()
        .cloned()
        .map(|p| {
            let drv = is_drive_root(&p);
            (p, 0, drv)
        })
        .collect();
    while let Some((cur, depth, drive_scan)) = stack.pop() {
        if out.len() >= limit || depth > max_depth {
            continue;
        }
        if cur.is_file() {
            if is_video(&cur)
                && cur.metadata().is_ok_and(|m| m.len() >= 16_384)
                && let Ok(abs) = std::path::absolute(&cur)
            {
                let key = abs.to_string_lossy().to_lowercase();
                if seen.insert(key) {
                    out.push(abs);
                }
            }
            continue;
        }
        // Skip Lena's own continuous Rewind segment folders
        if depth > 0 && cur.join("current.csv").is_file() {
            continue;
        }
        let Ok(entries) = fs::read_dir(&cur) else {
            continue;
        };
        for entry in entries.flatten() {
            if out.len() >= limit {
                break;
            }
            let p = entry.path();
            if p.is_dir() {
                let name = entry.file_name().to_string_lossy().to_string();
                if !should_skip_dir(&name, drive_scan) {
                    stack.push((p, depth + 1, drive_scan));
                }
            } else if is_video(&p)
                && p.metadata().is_ok_and(|m| m.len() >= 16_384)
                && let Ok(abs) = std::path::absolute(&p)
            {
                let key = abs.to_string_lossy().to_lowercase();
                if seen.insert(key) {
                    out.push(abs);
                }
            }
        }
    }
    out.sort();
    out
}

pub fn detect_import_sources_progressive(dest: Arc<Mutex<Vec<ImportSource>>>) {
    let mut candidates: Vec<(String, PathBuf, SourceKind)> = Vec::new();

    // 1. Medal configured folder
    if let Some(appdata) = std::env::var_os("APPDATA") {
        let cfg = PathBuf::from(appdata).join("Medal/store/settings.json");
        if let Ok(raw) = fs::read_to_string(&cfg)
            && let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw)
        {
            for key in ["clipFolder", "clipsFolder", "recorderClipFolder"] {
                if let Some(s) = val.get(key).and_then(|v| v.as_str()) {
                    let p = PathBuf::from(s);
                    if p.is_dir() {
                        candidates.push(("Medal (Configured)".into(), p, SourceKind::Medal));
                    }
                }
            }
        }
    }

    // 2. Secondary / HDD / SSD drives: detect Medal folders AND full-drive clip scans
    for drive in 'C'..='Z' {
        let root = PathBuf::from(format!("{drive}:\\"));
        if !root.is_dir() {
            continue;
        }
        let medal_root = root.join("Medal");
        if medal_root.is_dir() {
            let mut found_sub = false;
            for sub in ["Clips", "Edits"] {
                let p = medal_root.join(sub);
                if p.is_dir() {
                    candidates.push((format!("Medal {sub} ({drive}:)"), p, SourceKind::Medal));
                    found_sub = true;
                }
            }
            if !found_sub {
                candidates.push((format!("Medal ({drive}:)"), medal_root, SourceKind::Medal));
            }
        }
        // Offer whole-drive scan for every non-OS drive (D:, E:, F:, etc.)
        if drive != 'C' {
            candidates.push((
                format!("All clips on {drive}:\\"),
                root,
                SourceKind::Drive,
            ));
        }
    }

    // 3. Standard Windows Videos / Captures / Medal folders
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        let videos = PathBuf::from(&profile).join("Videos");
        for (lbl, rel, kind) in [
            ("Medal Clips (Videos)", "Medal/Clips", SourceKind::Medal),
            ("Medal Edits (Videos)", "Medal/Edits", SourceKind::Medal),
            ("Windows Captures", "Captures", SourceKind::Folder),
            ("Videos folder", "", SourceKind::Folder),
        ] {
            let p = if rel.is_empty() {
                videos.clone()
            } else {
                videos.join(rel)
            };
            if p.is_dir() {
                candidates.push((lbl.into(), p, kind));
            }
        }
    }

    let mut seen = HashSet::new();
    let mut results = Vec::new();
    for (label, path, kind) in candidates {
        let Ok(abs) = std::path::absolute(&path) else {
            continue;
        };
        let key = abs.to_string_lossy().to_lowercase();
        if !seen.insert(key) {
            continue;
        }
        // Fast preview count (depth 4, capped at 5000) so UI populates immediately;
        // actual import still walks full depth 10 with no cap.
        let count = collect_videos_limited(std::slice::from_ref(&abs), 5000, 4).len();
        if count > 0 {
            results.push(ImportSource {
                label,
                path: abs,
                count,
                kind,
            });
            results.sort_by_key(|s| match s.kind {
                SourceKind::Drive => 0,
                SourceKind::Medal => 1,
                SourceKind::Folder => 2,
            });
            *dest.lock().unwrap() = results.clone();
            touch_state();
        }
    }
    *dest.lock().unwrap() = results;
    touch_state();
}

fn split_camel_case(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    let chars: Vec<char> = s.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if i > 0 {
            let prev = chars[i - 1];
            let next_lower = chars.get(i + 1).is_some_and(|n| n.is_lowercase());
            if c.is_uppercase() && (prev.is_lowercase() || prev.is_ascii_digit() || next_lower) {
                out.push(' ');
            } else if c.is_ascii_digit() && prev.is_alphabetic() {
                out.push(' ');
            }
        }
        out.push(c);
    }
    out.replace("of ", " of ").replace("  ", " ").trim().to_string()
}

pub fn infer_timestamp_ms(path: &Path) -> i64 {
    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
        // Match MedalTV...YYYYMMDDHHMMSS (14 consecutive digits)
        let bytes = stem.as_bytes();
        for i in 0..bytes.len() {
            if i + 14 <= bytes.len()
                && bytes[i..i + 14].iter().all(|b| b.is_ascii_digit())
                && (i == 0 || !bytes[i - 1].is_ascii_digit())
                && (i + 14 == bytes.len() || !bytes[i + 14].is_ascii_digit())
            {
                let s = &stem[i..i + 14];
                if let (Ok(y), Ok(mo), Ok(d), Ok(h), Ok(mi), Ok(se)) = (
                    s[0..4].parse::<i32>(),
                    s[4..6].parse::<u32>(),
                    s[6..8].parse::<u32>(),
                    s[8..10].parse::<u32>(),
                    s[10..12].parse::<u32>(),
                    s[12..14].parse::<u32>(),
                ) && (2015..=2035).contains(&y)
                    && let Some(dt) = Local.with_ymd_and_hms(y, mo, d, h, mi, se).earliest()
                {
                    return dt.timestamp_millis();
                }
            }
        }
        // Match ShadowPlay: YYYY.MM.DD - HH.MM.SS
        if bytes.len() >= 21 {
            for i in 0..=bytes.len() - 21 {
                let s = &stem[i..i + 21];
                let b = s.as_bytes();
                if b[4] == b'.'
                    && b[7] == b'.'
                    && &b[10..13] == b" - "
                    && b[15] == b'.'
                    && b[18] == b'.'
                    && let (Ok(y), Ok(mo), Ok(d), Ok(h), Ok(mi), Ok(se)) = (
                        s[0..4].parse::<i32>(),
                        s[5..7].parse::<u32>(),
                        s[8..10].parse::<u32>(),
                        s[13..15].parse::<u32>(),
                        s[16..18].parse::<u32>(),
                        s[19..21].parse::<u32>(),
                    )
                    && (2015..=2035).contains(&y)
                    && let Some(dt) = Local.with_ymd_and_hms(y, mo, d, h, mi, se).earliest()
                {
                    return dt.timestamp_millis();
                }
            }
        }
        // Match YYYY-MM-DD[ _.]HH-MM-SS (OBS / Windows Game Bar / Steam)
        if bytes.len() >= 19 {
            for i in 0..=bytes.len() - 19 {
                let s = &stem[i..i + 19];
                let b = s.as_bytes();
                if matches!(b[4], b'-' | b'.')
                    && matches!(b[7], b'-' | b'.')
                    && matches!(b[10], b' ' | b'_' | b'-' | b'T')
                    && matches!(b[13], b'-' | b'.' | b':')
                    && matches!(b[16], b'-' | b'.' | b':')
                    && let (Ok(y), Ok(mo), Ok(d), Ok(h), Ok(mi), Ok(se)) = (
                        s[0..4].parse::<i32>(),
                        s[5..7].parse::<u32>(),
                        s[8..10].parse::<u32>(),
                        s[11..13].parse::<u32>(),
                        s[14..16].parse::<u32>(),
                        s[17..19].parse::<u32>(),
                    )
                    && (2015..=2035).contains(&y)
                    && let Some(dt) = Local.with_ymd_and_hms(y, mo, d, h, mi, se).earliest()
                {
                    return dt.timestamp_millis();
                }
            }
        }
    }
    if let Ok(meta) = path.metadata()
        && let Ok(modified) = meta.modified()
        && let Ok(dur) = modified.duration_since(std::time::UNIX_EPOCH)
    {
        return dur.as_millis() as i64;
    }
    now()
}

fn shadowplay_game(stem: &str) -> Option<String> {
    // Matches "<Game Name> 2025.07.10 - 19.25.20..." or "<Game Name> 2025-07-10 19-25-20..."
    let bytes = stem.as_bytes();
    for i in 2..bytes.len().saturating_sub(9) {
        if bytes[i - 1] == b' '
            && bytes[i..i + 4].iter().all(|b| b.is_ascii_digit())
            && matches!(bytes[i + 4], b'.' | b'-')
            && bytes[i + 5..i + 7].iter().all(|b| b.is_ascii_digit())
        {
            let prefix = stem[..i].trim().trim_end_matches(['-', '_', ' ']);
            if !prefix.is_empty()
                && !prefix.eq_ignore_ascii_case("desktop")
                && !prefix.eq_ignore_ascii_case("replay")
            {
                return Some(prefix.to_string());
            }
        }
    }
    None
}

pub fn infer_game_and_title(path: &Path) -> (String, Option<String>) {
    let parent_game = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .map(str::trim)
        .filter(|n| !n.is_empty() && !GENERIC_PARENTS.contains(&n.to_lowercase().as_str()))
        .map(ToOwned::to_owned);

    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Clip")
        .trim();

    let is_medal_auto = stem.starts_with("MedalTV") || stem.starts_with("medal_");
    let game_from_stem = if let Some(rest) = stem.strip_prefix("MedalTV") {
        let trimmed = rest.trim_end_matches(|c: char| c.is_ascii_digit() || c == '-' || c == '_');
        let cleaned = split_camel_case(trimmed);
        (!cleaned.is_empty()).then_some(cleaned)
    } else {
        shadowplay_game(stem)
    };

    let game = parent_game
        .or(game_from_stem.clone())
        .unwrap_or_else(|| "Imported".into());

    let is_auto_dated = is_medal_auto
        || stem.starts_with("Lena-")
        || stem.ends_with(".DVR")
        || shadowplay_game(stem).is_some();

    let custom_title = if is_auto_dated {
        None
    } else {
        let clean = stem.replace('_', " ").trim().to_string();
        if clean.is_empty() || clean.eq_ignore_ascii_case(&game) {
            None
        } else {
            Some(clean)
        }
    };
    (game, custom_title)
}

fn path_hash(path: &Path) -> u64 {
    let s = path.to_string_lossy().to_lowercase();
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn parse_mp4_boxes(buf: &[u8], mut f: impl FnMut([u8; 4], &[u8])) {
    let mut pos = 0usize;
    while pos + 8 <= buf.len() {
        let size32 = u32::from_be_bytes([buf[pos], buf[pos + 1], buf[pos + 2], buf[pos + 3]]);
        let kind = [buf[pos + 4], buf[pos + 5], buf[pos + 6], buf[pos + 7]];
        let (hdr, total) = if size32 == 1 {
            if pos + 16 > buf.len() {
                break;
            }
            let s64 = u64::from_be_bytes(buf[pos + 8..pos + 16].try_into().unwrap()) as usize;
            (16usize, s64)
        } else if size32 == 0 {
            (8usize, buf.len() - pos)
        } else {
            (8usize, size32 as usize)
        };
        if total < hdr || pos.saturating_add(total) > buf.len() {
            break;
        }
        f(kind, &buf[pos + hdr..pos + total]);
        pos += total;
    }
}

/// Ultra-fast pure-Rust MP4/MOV/M4V header probe (~0.2 ms, zero subprocesses).
/// Seeks past `mdat` and parses only `moov` (`mvhd` duration + `trak`/`mdia`/`hdlr` streams).
fn fast_probe_mp4(path: &Path) -> Option<(i64, u8)> {
    use std::io::{Seek, SeekFrom};
    let ext = path.extension()?.to_str()?;
    if !(ext.eq_ignore_ascii_case("mp4")
        || ext.eq_ignore_ascii_case("mov")
        || ext.eq_ignore_ascii_case("m4v"))
    {
        return None;
    }
    let mut file = fs::File::open(path).ok()?;
    let file_len = file.metadata().ok()?.len();
    if file_len < 32 {
        return None;
    }
    let mut pos = 0u64;
    let mut moov_buf: Option<Vec<u8>> = None;
    let mut hdr = [0u8; 16];
    for _ in 0..64 {
        if pos + 8 > file_len {
            break;
        }
        file.seek(SeekFrom::Start(pos)).ok()?;
        file.read_exact(&mut hdr[..8]).ok()?;
        let size32 = u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]);
        let kind = [hdr[4], hdr[5], hdr[6], hdr[7]];
        let (hdr_len, box_size) = if size32 == 1 {
            if pos + 16 > file_len {
                break;
            }
            file.read_exact(&mut hdr[8..16]).ok()?;
            (16u64, u64::from_be_bytes(hdr[8..16].try_into().unwrap()))
        } else if size32 == 0 {
            (8u64, file_len - pos)
        } else {
            (8u64, u64::from(size32))
        };
        if box_size < hdr_len || pos.saturating_add(box_size) > file_len {
            break;
        }
        if &kind == b"moov" {
            let payload_len = (box_size - hdr_len) as usize;
            if payload_len > 32 * 1024 * 1024 {
                return None;
            }
            let mut buf = vec![0u8; payload_len];
            file.read_exact(&mut buf).ok()?;
            moov_buf = Some(buf);
            break;
        }
        pos += box_size;
    }
    let moov = moov_buf?;
    let mut duration_ms = 0i64;
    let mut has_video = false;
    let mut audio_streams = 0u8;
    parse_mp4_boxes(&moov, |kind, data| {
        if &kind == b"mvhd" && data.len() >= 20 {
            let ver = data[0];
            let (ts, dur) = if ver == 1 && data.len() >= 32 {
                (
                    u32::from_be_bytes(data[20..24].try_into().unwrap()),
                    u64::from_be_bytes(data[24..32].try_into().unwrap()),
                )
            } else if ver == 0 {
                (
                    u32::from_be_bytes(data[12..16].try_into().unwrap()),
                    u64::from(u32::from_be_bytes(data[16..20].try_into().unwrap())),
                )
            } else {
                (0, 0)
            };
            if ts > 0 && dur > 0 {
                duration_ms = ((dur as u128 * 1000) / ts as u128) as i64;
            }
        } else if &kind == b"trak" {
            parse_mp4_boxes(data, |tk, td| {
                if &tk == b"mdia" {
                    parse_mp4_boxes(td, |mk, md| {
                        if &mk == b"hdlr" && md.len() >= 12 {
                            match &md[8..12] {
                                b"vide" => has_video = true,
                                b"soun" => audio_streams = audio_streams.saturating_add(1).min(4),
                                _ => {}
                            }
                        }
                    });
                }
            });
        }
    });
    (has_video && duration_ms >= 200).then_some((duration_ms, audio_streams))
}

pub(crate) fn probe_media(path: &Path) -> Option<(i64, u8)> {
    if let Some(res) = fast_probe_mp4(path) {
        return Some(res);
    }
    let out = media::tool("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration:stream=codec_type",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let dur_secs = json
        .get("format")
        .and_then(|f| f.get("duration"))
        .and_then(|d| d.as_str())
        .and_then(|s| s.parse::<f64>().ok())
        .unwrap_or(0.0);
    let duration_ms = (dur_secs * 1000.0).round() as i64;
    if duration_ms < 200 {
        return None;
    }
    let mut has_video = false;
    let mut audio_streams = 0u8;
    if let Some(streams) = json.get("streams").and_then(|v| v.as_array()) {
        for s in streams {
            match s.get("codec_type").and_then(|t| t.as_str()) {
                Some("video") => has_video = true,
                Some("audio") => audio_streams = audio_streams.saturating_add(1).min(4),
                _ => {}
            }
        }
    }
    has_video.then_some((duration_ms, audio_streams))
}

/// Lazily computes a clip's waveform the first time it is opened in the editor,
/// keeping bulk imports 10-50x faster by avoiding full-file audio decoding up front.
pub fn ensure_waveform(shared: Shared, clip: Part) {
    static IN_FLIGHT: std::sync::OnceLock<Mutex<HashSet<PathBuf>>> = std::sync::OnceLock::new();
    let set = IN_FLIGHT.get_or_init(|| Mutex::new(HashSet::new()));
    if !clip.wave.is_empty() || clip.streams == 0 {
        return;
    }
    if !set.lock().unwrap().insert(clip.path.clone()) {
        return;
    }
    thread::spawn(move || {
        let wave = extract_wave(&clip.path, clip.end - clip.start, clip.streams);
        if !wave.is_empty() {
            let mut s = shared.lock().unwrap();
            if let Some(c) = s.clips.iter_mut().find(|c| c.path == clip.path) {
                c.wave = wave;
                c.save();
            }
            touch_state();
        }
        set.lock().unwrap().remove(&clip.path);
    });
}

fn extract_wave(src: &Path, duration_ms: i64, streams: u8) -> Vec<u8> {
    if streams == 0 || duration_ms > 300_000 {
        return Vec::new();
    }
    let Ok(out) = media::tool("ffmpeg")
        .args(["-i"])
        .arg(src)
        .args([
            "-vn",
            "-map",
            "0:a:0",
            "-ac",
            "1",
            "-ar",
            "4000",
            "-f",
            "s16le",
            "pipe:1",
        ])
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() || out.stdout.len() < 4 {
        return Vec::new();
    }
    let samples = out.stdout.len() / 2;
    let target_bins = ((duration_ms / 40) as usize).clamp(24, 240);
    let chunk = (samples / target_bins).max(1);
    let mut wave = Vec::with_capacity(target_bins);
    for c in out.stdout.chunks(chunk * 2) {
        let mut peak = 0i32;
        for pair in c.chunks_exact(2) {
            let v = i16::from_le_bytes([pair[0], pair[1]]) as i32;
            peak = peak.max(v.abs());
        }
        let norm = (peak as f32 / 32768.0).sqrt().min(1.0);
        wave.push((norm * 255.0) as u8);
    }
    wave
}

pub fn cancel_import() {
    CANCEL_IMPORT.store(true, Ordering::Relaxed);
}

pub fn import_paths(shared: Shared, roots: Vec<PathBuf>) {
    if roots.is_empty() {
        return;
    }
    CANCEL_IMPORT.store(false, Ordering::Relaxed);
    thread::spawn(move || {
        {
            let mut s = shared.lock().unwrap();
            s.importing += 1;
            s.import_total = 0;
            s.import_done = 0;
            s.notice = "Scanning folders for video clips…".into();
            touch_state();
        }
        let videos = collect_videos(&roots);
        if videos.is_empty() {
            let mut s = shared.lock().unwrap();
            s.importing = s.importing.saturating_sub(1);
            s.notice = "No video files found in selection".into();
            touch_state();
            return;
        }
        let existing: HashSet<String> = {
            let s = shared.lock().unwrap();
            s.clips
                .iter()
                .filter_map(|p| std::path::absolute(&p.path).ok())
                .map(|p| p.to_string_lossy().to_lowercase())
                .collect()
        };
        let mut todo = Vec::new();
        let mut skipped = 0usize;
        for v in videos {
            let key = v.to_string_lossy().to_lowercase();
            if existing.contains(&key) {
                skipped += 1;
            } else {
                todo.push(v);
            }
        }
        if todo.is_empty() {
            let mut s = shared.lock().unwrap();
            s.importing = s.importing.saturating_sub(1);
            s.notice = if skipped == 1 {
                "Clip already in library".into()
            } else {
                format!("All {skipped} clips already in library")
            };
            touch_state();
            return;
        }
        let _ = fs::create_dir_all("Clips");
        // Order oldest-at-front, newest-at-back so `pop()` processes newest clips first!
        let mut todo_timed: Vec<(i64, PathBuf)> = todo
            .into_iter()
            .map(|p| (infer_timestamp_ms(&p), p))
            .collect();
        todo_timed.sort_by_key(|(ts, _)| *ts);
        let total = todo_timed.len();
        {
            let mut s = shared.lock().unwrap();
            s.import_total = total;
            s.import_done = 0;
            s.notice = format!("Indexing 0 / {total} clips…");
            touch_state();
        }

        // Phase 1: Instant parallel indexing (pure-Rust MP4 probe, zero waveform decode).
        // Clips appear in Library immediately in batches and are playable right away.
        let queue = Arc::new(Mutex::new(todo_timed));
        let thumb_jobs = Arc::new(Mutex::new(Vec::<(i64, PathBuf, PathBuf, i64)>::new()));
        let imported_count = Arc::new(AtomicUsize::new(0));
        let done_count = Arc::new(AtomicUsize::new(0));
        let workers = total.min(8);
        let mut handles = Vec::with_capacity(workers);
        for _ in 0..workers {
            let q = queue.clone();
            let tq = thumb_jobs.clone();
            let sh = shared.clone();
            let imp = imported_count.clone();
            let done = done_count.clone();
            handles.push(thread::spawn(move || {
                let mut batch = Vec::new();
                let mut last_flush = Instant::now();
                let flush = |batch: &mut Vec<Part>, d: usize| {
                    if !batch.is_empty() {
                        let mut s = sh.lock().unwrap();
                        s.clips.append(batch);
                        s.clips.sort_by_key(|p| p.start);
                        s.import_done = d;
                        s.notice = format!("Indexing {d} / {total} clips…");
                        touch_state();
                    }
                };
                loop {
                    if CANCEL_IMPORT.load(Ordering::Relaxed) {
                        break;
                    }
                    let next = { q.lock().unwrap().pop() };
                    let Some((start, path)) = next else { break };
                    if let Some((dur_ms, streams)) = probe_media(&path) {
                        let hash = path_hash(&path);
                        let meta_path = PathBuf::from(format!("Clips/imp-{hash:016x}.json"));
                        let thumb_path = PathBuf::from(format!("Clips/imp-{hash:016x}.jpg"));
                        let already_hd = image::image_dimensions(&thumb_path)
                            .is_ok_and(|(w, _)| w >= 640);
                        let (app, title) = infer_game_and_title(&path);
                        let bytes = path.metadata().map_or(0, |m| m.len());
                        let part = Part {
                            start,
                            end: start + dur_ms,
                            path: path.clone(),
                            app,
                            bytes,
                            wave: Vec::new(),
                            thumb: already_hd.then(|| thumb_path.clone()),
                            meta: Some(meta_path),
                            title,
                            imported: true,
                            streams,
                        };
                        part.save();
                        if !already_hd {
                            tq.lock().unwrap().push((start, path, thumb_path, dur_ms));
                        }
                        batch.push(part);
                        imp.fetch_add(1, Ordering::Relaxed);
                        let d = done.fetch_add(1, Ordering::Relaxed) + 1;
                        if batch.len() >= 25 || last_flush.elapsed() >= Duration::from_millis(120) {
                            flush(&mut batch, d);
                            last_flush = Instant::now();
                        }
                    } else {
                        let d = done.fetch_add(1, Ordering::Relaxed) + 1;
                        if d % 25 == 0 || last_flush.elapsed() >= Duration::from_millis(120) {
                            flush(&mut batch, d);
                            let mut s = sh.lock().unwrap();
                            s.import_done = d;
                            touch_state();
                            last_flush = Instant::now();
                        }
                    }
                }
                flush(&mut batch, done.load(Ordering::Relaxed));
            }));
        }
        for h in handles {
            let _ = h.join();
        }

        // Phase 2: Fast keyframe-only HD thumbnails (newest clips first, while Library is live).
        let mut thumbs = std::mem::take(&mut *thumb_jobs.lock().unwrap());
        if !thumbs.is_empty() && !CANCEL_IMPORT.load(Ordering::Relaxed) {
            thumbs.sort_by_key(|(start, _, _, _)| *start);
            let thumb_total = thumbs.len();
            {
                let mut s = shared.lock().unwrap();
                s.import_total = thumb_total;
                s.import_done = 0;
                s.notice = format!("Thumbnails 0 / {thumb_total}…");
                touch_state();
            }
            let tqueue = Arc::new(Mutex::new(thumbs));
            let tdone = Arc::new(AtomicUsize::new(0));
            let tworkers = thumb_total.min(6);
            let mut thandles = Vec::with_capacity(tworkers);
            for _ in 0..tworkers {
                let q = tqueue.clone();
                let sh = shared.clone();
                let td = tdone.clone();
                thandles.push(thread::spawn(move || {
                    let mut ready = Vec::<(PathBuf, PathBuf)>::new();
                    let mut last_flush = Instant::now();
                    let flush_thumbs = |ready: &mut Vec<(PathBuf, PathBuf)>, d: usize| {
                        let mut s = sh.lock().unwrap();
                        if !ready.is_empty() {
                            let map: std::collections::HashMap<PathBuf, PathBuf> =
                                ready.drain(..).collect();
                            for clip in &mut s.clips {
                                if let Some(tp) = map.get(&clip.path) {
                                    clip.thumb = Some(tp.clone());
                                    clip.save();
                                }
                            }
                        }
                        s.import_done = d;
                        s.notice = format!("Thumbnails {d} / {thumb_total}…");
                        touch_state();
                    };
                    loop {
                        if CANCEL_IMPORT.load(Ordering::Relaxed) {
                            break;
                        }
                        let next = { q.lock().unwrap().pop() };
                        let Some((_, src, dst, dur)) = next else { break };
                        if media::extract_clip_thumb(&src, &dst, dur) {
                            ready.push((src, dst));
                        }
                        let d = td.fetch_add(1, Ordering::Relaxed) + 1;
                        if ready.len() >= 6 || last_flush.elapsed() >= Duration::from_millis(160) {
                            flush_thumbs(&mut ready, d);
                            last_flush = Instant::now();
                        }
                    }
                    flush_thumbs(&mut ready, td.load(Ordering::Relaxed));
                }));
            }
            for h in thandles {
                let _ = h.join();
            }
        }
        let added = imported_count.load(Ordering::Relaxed);
        let cancelled = CANCEL_IMPORT.swap(false, Ordering::Relaxed);
        let mut s = shared.lock().unwrap();
        s.importing = s.importing.saturating_sub(1);
        s.import_total = 0;
        s.import_done = 0;
        if added > 0 {
            feedback::saved();
            s.notice = if cancelled {
                format!("Import stopped · added {added} clips")
            } else if skipped > 0 {
                format!(
                    "Imported {added} {} · {skipped} already in library",
                    if added == 1 { "clip" } else { "clips" }
                )
            } else {
                format!(
                    "Imported {added} {}",
                    if added == 1 { "clip" } else { "clips" }
                )
            };
        } else if cancelled {
            s.notice = "Import cancelled".into();
        } else {
            s.notice = "No readable video clips could be imported".into();
        }
        touch_state();
    });
}

pub fn pick_video_files() -> Vec<PathBuf> {
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoTaskMemFree, CoUninitialize,
    };
    use windows::Win32::UI::Shell::{
        Common::COMDLG_FILTERSPEC, FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FileOpenDialog,
        IFileOpenDialog, SIGDN_FILESYSPATH,
    };
    use windows::core::{PCWSTR, w};

    unsafe {
        let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let mut out = Vec::new();
        if let Ok(dialog) =
            CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
        {
            let _ = dialog.SetTitle(w!("Import video clips into Lena"));
            if let Ok(opts) = dialog.GetOptions() {
                let _ = dialog.SetOptions(opts | FOS_ALLOWMULTISELECT | FOS_FILEMUSTEXIST);
            }
            let spec = [
                COMDLG_FILTERSPEC {
                    pszName: w!("Video clips"),
                    pszSpec: w!("*.mp4;*.mkv;*.mov;*.webm;*.avi;*.m4v;*.flv"),
                },
                COMDLG_FILTERSPEC {
                    pszName: w!("All files"),
                    pszSpec: w!("*.*"),
                },
            ];
            let _ = dialog.SetFileTypes(&spec);
            if dialog.Show(None).is_ok()
                && let Ok(items) = dialog.GetResults()
                && let Ok(count) = items.GetCount()
            {
                for i in 0..count {
                    if let Ok(item) = items.GetItemAt(i)
                        && let Ok(ptr) = item.GetDisplayName(SIGDN_FILESYSPATH)
                    {
                        if let Ok(s) = ptr.to_string() {
                            out.push(PathBuf::from(s));
                        }
                        CoTaskMemFree(Some(ptr.0 as *const _));
                    }
                }
            }
            let _ = PCWSTR::null();
        }
        if init {
            CoUninitialize();
        }
        out
    }
}

pub fn pick_folder() -> Option<PathBuf> {
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoTaskMemFree, CoUninitialize,
    };
    use windows::Win32::UI::Shell::{
        FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH,
    };
    use windows::core::w;

    unsafe {
        let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let mut out = None;
        if let Ok(dialog) =
            CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
        {
            let _ = dialog.SetTitle(w!("Choose any clips folder or drive"));
            if let Ok(opts) = dialog.GetOptions() {
                let _ = dialog.SetOptions(opts | FOS_PICKFOLDERS | FOS_PATHMUSTEXIST);
            }
            if dialog.Show(None).is_ok()
                && let Ok(item) = dialog.GetResult()
                && let Ok(ptr) = item.GetDisplayName(SIGDN_FILESYSPATH)
            {
                if let Ok(s) = ptr.to_string() {
                    out = Some(PathBuf::from(s));
                }
                CoTaskMemFree(Some(ptr.0 as *const _));
            }
        }
        if init {
            CoUninitialize();
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Datelike;

    #[test]
    fn parses_medal_game_and_timestamp() {
        let p = Path::new(r"E:\Medal\Clips\Honkai Star Rail\MedalTVHonkaiStarRail20250710192520.mp4");
        let (game, title) = infer_game_and_title(p);
        assert_eq!(game, "Honkai Star Rail");
        assert!(title.is_none());
        let ts = infer_timestamp_ms(p);
        let dt = Local.timestamp_millis_opt(ts).unwrap();
        assert_eq!((dt.year(), dt.month(), dt.day()), (2025, 7, 10));
    }

    #[test]
    fn parses_medal_filename_without_game_folder() {
        let p = Path::new(r"D:\Clips\MedalTVDeathStranding20250728232530.mp4");
        let (game, title) = infer_game_and_title(p);
        assert_eq!(game, "Death Stranding");
        assert!(title.is_none());
    }

    #[test]
    fn parses_shadowplay_game_and_timestamp() {
        let p = Path::new(r"D:\Videos\Valorant 2025.07.10 - 19.25.20.04.DVR.mp4");
        let (game, title) = infer_game_and_title(p);
        assert_eq!(game, "Valorant");
        assert!(title.is_none());
        let ts = infer_timestamp_ms(p);
        let dt = Local.timestamp_millis_opt(ts).unwrap();
        assert_eq!((dt.year(), dt.month(), dt.day()), (2025, 7, 10));
    }

    #[test]
    fn preserves_custom_clip_title() {
        let p = Path::new(r"E:\Medal\Clips\Deadlock\insane_1v5_dynamo_ult.mp4");
        let (game, title) = infer_game_and_title(p);
        assert_eq!(game, "Deadlock");
        assert_eq!(title.as_deref(), Some("insane 1v5 dynamo ult"));
    }

    #[test]
    fn skips_game_installs_on_drive_scan() {
        assert!(should_skip_dir(".Thumbnails", false));
        assert!(should_skip_dir("Temp", false));
        assert!(should_skip_dir("$RECYCLE.BIN", false));
        assert!(should_skip_dir("SteamLibrary", true));
        assert!(should_skip_dir("Program Files", true));
        assert!(should_skip_dir("Oyunlar", true));
        assert!(should_skip_dir("XboxGames", true));
        assert!(!should_skip_dir("Elden Ring", true));
        assert!(!should_skip_dir("FINAL FANTASY VII REMAKE", true));
    }

    #[test]
    fn fast_mp4_probe_reads_duration_and_streams() {
        fn make_box(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
            let mut out = ((payload.len() + 8) as u32).to_be_bytes().to_vec();
            out.extend_from_slice(kind);
            out.extend_from_slice(payload);
            out
        }
        let mut mvhd = vec![0u8; 24];
        mvhd[12..16].copy_from_slice(&1000u32.to_be_bytes());
        mvhd[16..20].copy_from_slice(&31500u32.to_be_bytes());
        let mut hdlr_v = vec![0u8; 16];
        hdlr_v[8..12].copy_from_slice(b"vide");
        let mut hdlr_a = vec![0u8; 16];
        hdlr_a[8..12].copy_from_slice(b"soun");
        let trak_v = make_box(b"trak", &make_box(b"mdia", &make_box(b"hdlr", &hdlr_v)));
        let trak_a1 = make_box(b"trak", &make_box(b"mdia", &make_box(b"hdlr", &hdlr_a)));
        let trak_a2 = make_box(b"trak", &make_box(b"mdia", &make_box(b"hdlr", &hdlr_a)));
        let mut moov_body = make_box(b"mvhd", &mvhd);
        moov_body.extend_from_slice(&trak_v);
        moov_body.extend_from_slice(&trak_a1);
        moov_body.extend_from_slice(&trak_a2);
        let mut mp4 = make_box(b"ftyp", b"isom\0\0\0\0");
        mp4.extend_from_slice(&make_box(b"mdat", &[0u8; 64]));
        mp4.extend_from_slice(&make_box(b"moov", &moov_body));

        let path = std::env::temp_dir().join(format!("lena-mp4-probe-{}.mp4", now()));
        fs::write(&path, mp4).unwrap();
        let probed = fast_probe_mp4(&path);
        let _ = fs::remove_file(&path);
        assert_eq!(probed, Some((31500, 2)));
    }
}
