#![windows_subsystem = "windows"]
use chrono::{Local, TimeZone};
use gpui::RenderImage;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
mod capture;
mod feedback;
mod import;
mod media;
mod platform;
mod thumbs;
mod tray;
mod ui;
mod updater;
type Shared = Arc<Mutex<State>>;
pub static LIVE_VISIBLE: AtomicBool = AtomicBool::new(false);
pub static AUDIO_METER_VISIBLE: AtomicBool = AtomicBool::new(false);
pub static MIC_NS_RESET: AtomicBool = AtomicBool::new(false);
pub static CLOCK_12H: AtomicBool = AtomicBool::new(false);
pub static STATE_REV: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
pub fn touch_state() {
    STATE_REV.fetch_add(1, Ordering::Relaxed);
}
fn now() -> i64 {
    Local::now().timestamp_millis()
}
fn clock(ms: i64) -> String {
    let fmt = if CLOCK_12H.load(Ordering::Relaxed) {
        "%I:%M:%S %p"
    } else {
        "%H:%M:%S"
    };
    Local
        .timestamp_millis_opt(ms)
        .unwrap()
        .format(fmt)
        .to_string()
}
fn key_name(code: u32) -> String {
    let k = code & 255;
    let mut name = String::new();
    for (mask, label) in [(512, "Ctrl+"), (1024, "Shift+"), (256, "Alt+")] {
        if code & mask != 0 {
            name += label;
        }
    }
    name + &if (112..=135).contains(&k) {
        format!("F{}", k - 111)
    } else {
        char::from_u32(k).unwrap_or('?').to_string()
    }
}
#[derive(Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
struct Config {
    enabled: bool,
    hours: u64,
    gb: u64,
    fps: u32,
    height: u32,
    rate: u32,
    encoder: usize,
    hw_capture: bool,
    mic: bool,
    mic_device: String,
    mic_gain: u32,
    mic_mono: bool,
    mic_gate: u8,
    mic_ns: u8,
    mic_hpf: u16,
    mic_comp: u8,
    output_device: String,
    track_desktop: bool,
    track_discord: bool,
    track_spotify: bool,
    eco: bool,
    hide_cursor: bool,
    audio_kbps: u32,
    preview_fps: u32,
    quick_mp4: bool,
    auto_copy: bool,
    keys: Vec<(u32, i64)>,
    folder: PathBuf,
    clips_dir: PathBuf,
    min_free_gb: u64,
    privacy: Vec<String>,
    monitor: u32,
    auto_update: bool,
    auto_install: bool,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: false,
            hours: 24,
            gb: 150,
            fps: 60,
            height: 1080,
            rate: 15,
            encoder: 0,
            hw_capture: true,
            mic: false,
            mic_device: String::new(),
            mic_gain: 100,
            mic_mono: false,
            mic_gate: 0,
            mic_ns: 0,
            mic_hpf: 0,
            mic_comp: 0,
            output_device: String::new(),
            track_desktop: true,
            track_discord: true,
            track_spotify: true,
            eco: true,
            hide_cursor: false,
            audio_kbps: 160,
            preview_fps: 15,
            quick_mp4: false,
            auto_copy: false,
            keys: vec![(119, 30), (120, 120), (121, 300), (122, 900)],
            folder: PathBuf::from("Rewind"),
            clips_dir: PathBuf::from("Clips"),
            min_free_gb: 5,
            privacy: vec![],
            monitor: 0,
            auto_update: true,
            auto_install: false,
        }
    }
}
impl Config {
    fn estimate(&self) -> f64 {
        (self.gb as f64 * 8000. / (self.rate as f64 + self.audio_kbps as f64 * 0.004) / 3600.)
            .min(self.hours as f64)
    }
    fn save(&self) {
        let _ = fs::write("settings.json", serde_json::to_vec_pretty(self).unwrap());
    }
}
fn default_streams() -> u8 {
    4
}
#[derive(Clone, Serialize, Deserialize, Debug)]
struct Part {
    start: i64,
    end: i64,
    path: PathBuf,
    app: String,
    bytes: u64,
    #[serde(default)]
    wave: Vec<u8>,
    #[serde(default)]
    thumb: Option<PathBuf>,
    #[serde(default)]
    meta: Option<PathBuf>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    imported: bool,
    #[serde(default = "default_streams")]
    streams: u8,
}
impl State {
    fn queue_clip(&mut self, secs: i64) {
        if !self.cfg.enabled || self.closing {
            self.notice = "Start recording to save a clip".into();
            feedback::failed();
        } else if matches!(self.status.as_str(), "Privacy pause" | "Low disk space")
            || self.status.starts_with("Capture failed") {
            self.notice = format!("Clip unavailable \u{b7} {}", self.status);
            feedback::failed();
        } else {
            self.quick.push((now(), secs));
            self.notice = format!("Saving the last {secs}s...");
            feedback::saved();
        }
        touch_state();
    }
}
impl Part {
    fn has_thumb(&self) -> bool {
        !self.imported || self.thumb.is_some()
    }
    fn thumb_path(&self) -> PathBuf {
        self.thumb.clone().unwrap_or_else(|| {
            if self.imported {
                self.meta_path().with_extension("jpg")
            } else {
                self.path.with_extension("jpg")
            }
        })
    }
    fn meta_path(&self) -> PathBuf {
        self.meta
            .clone()
            .unwrap_or_else(|| self.path.with_extension("json"))
    }
    fn save(&self) {
        let _ = fs::write(self.meta_path(), serde_json::to_vec(self).unwrap());
    }
}
fn scan(dir: &Path) -> Vec<Part> {
    let _ = fs::create_dir_all(dir);
    let mut parts: Vec<Part> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| {
            let path = f.path();
            if path.extension()? != "json" {
                return None;
            }
            let mut part: Part = serde_json::from_slice(&fs::read(&path).ok()?).ok()?;
            if part.imported {
                part.meta = Some(path.clone());
                let expected = part
                    .thumb
                    .clone()
                    .unwrap_or_else(|| path.with_extension("jpg"));
                part.thumb = expected.is_file().then_some(expected);
            } else {
                let mp4 = part.path.extension().is_some_and(|x| x == "mp4");
                part.path = path.with_extension(if mp4 { "mp4" } else { "mkv" });
            }
            if part.path.is_file() && part.end > part.start {
                Some(part)
            } else {
                None
            }
        })
        .collect();
    parts.sort_by_key(|p| p.start);
    parts
}
#[derive(Default)]
struct State {
    levels: std::collections::VecDeque<(i64, u8)>,
    peaks: [f32; 4],
    mic_nr_db: f32,
    aspect: usize,
    quality: usize,
    target_mb: u32,
    export_title: Option<String>,
    closing: bool,
    stopped: bool,
    rebinding: bool,
    cfg: Config,
    parts: Vec<Part>,
    total_bytes: u64,
    clips: Vec<Part>,
    status: String,
    notice: String,
    last_saved: Option<PathBuf>,
    app: String,
    quick: Vec<(i64, i64)>,
    audio_error: bool,
    live: Option<Arc<RenderImage>>,
    preview: Option<Arc<RenderImage>>,
    generation: u64,
    exporting: usize,
    importing: usize,
    import_total: usize,
    import_done: usize,
    playing: bool,
    pos: i64,
    update: updater::UpdateStatus,
}
fn prune(s: &mut State, time: i64) {
    if s.exporting > 0 {
        return;
    }
    let mut bytes: u64 = s.total_bytes;
    let min = time - s.cfg.hours as i64 * 3600000;
    let mut n = 0;
    for p in &s.parts {
        if p.end > min && bytes <= s.cfg.gb * 1_000_000_000 {
            break;
        }
        if fs::remove_file(&p.path).is_err() && p.path.exists() {
            break;
        }
        for ext in ["json", "jpg"] {
            let _ = fs::remove_file(p.path.with_extension(ext));
        }
        bytes = bytes.saturating_sub(p.bytes);
        n += 1;
    }
    if n > 0 {
        s.parts.drain(..n);
        s.total_bytes = bytes;
        touch_state();
    }
}
fn scan_clips(clips_dir: &Path) -> Vec<Part> {
    let mut parts = scan(Path::new("Clips"));
    if clips_dir != Path::new("Clips") {
        let mut seen: std::collections::HashSet<PathBuf> = parts
            .iter()
            .filter_map(|p| std::path::absolute(&p.path).ok())
            .collect();
        for p in scan(clips_dir) {
            if let Ok(abs) = std::path::absolute(&p.path)
                && seen.insert(abs)
            {
                parts.push(p);
            }
        }
        parts.sort_by_key(|p| p.start);
    }
    parts
}
fn main() {
    let just_updated = std::env::args().any(|a| a == "--updated");
    let home = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("Lena");
    fs::create_dir_all(&home).unwrap();
    std::env::set_current_dir(home).unwrap();
    use std::os::windows::fs::OpenOptionsExt;
    let mut instance = None;
    let attempts = if just_updated { 200 } else { 1 };
    for _ in 0..attempts {
        if let Ok(lock) = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open("instance.lock")
        {
            instance = Some(lock);
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    let Some(_instance) = instance else {
        if !just_updated && !std::env::args().any(|a| a == "--background") {
            tray::open_existing();
        }
        return;
    };
    updater::cleanup_stale_files();
    let mut cfg: Config = fs::read("settings.json")
        .ok()
        .and_then(|v| serde_json::from_slice(&v).ok())
        .unwrap_or_default();
    cfg.hours = cfg.hours.clamp(1, 24);
    cfg.gb = cfg.gb.clamp(1, 100_000);
    cfg.encoder = cfg.encoder.min(media::ENCODERS.len() - 1);
    cfg.mic_gain = cfg.mic_gain.clamp(25, 250);
    cfg.mic_gate = cfg.mic_gate.min(3);
    cfg.mic_ns = cfg.mic_ns.min(4);
    cfg.mic_hpf = match cfg.mic_hpf {
        80 | 120 | 160 => cfg.mic_hpf,
        _ => 0,
    };
    cfg.mic_comp = cfg.mic_comp.min(2);
    cfg.min_free_gb = cfg.min_free_gb.clamp(1, 500);
    if cfg.clips_dir.as_os_str().is_empty() {
        cfg.clips_dir = PathBuf::from("Clips");
    }
    for (_, seconds) in &mut cfg.keys {
        *seconds = (*seconds).clamp(1, 86400);
    }
    let clips = scan_clips(&cfg.clips_dir);
    let notice = if just_updated {
        format!("Updated to Lena v{}", updater::CURRENT_VERSION)
    } else {
        String::new()
    };
    let state = Arc::new(Mutex::new(State {
        parts: Vec::new(),
        total_bytes: 0,
        clips,
        cfg,
        notice,
        ..Default::default()
    }));
    platform::hotkeys(state.clone());
    media::start(state.clone());
    updater::start(state.clone());
    ui::run(state);
}
#[cfg(test)]
mod checks {
    use super::*;
    #[test]
    fn key_combinations() {
        assert_eq!(key_name(119), "F8");
        assert_eq!(key_name(512 + 1024 + 67), "Ctrl+Shift+C");
    }
    #[test]
    fn duration_budget() {
        let mut cfg = Config::default();
        assert!((cfg.estimate() - 21.31).abs() < 0.02);
        cfg.gb = 300;
        assert_eq!(cfg.estimate(), 24.);
    }
    #[test]
    fn simulate_full_day() {
        let mut state = State::default();
        for i in 0..43201 {
            state.parts.push(Part {
                path: PathBuf::from(format!("target/missing-fixture/{i}.mkv")),
                start: i * 2000,
                end: (i + 1) * 2000,
                app: "sample".into(),
                bytes: 1000000,
                wave: vec![],
                thumb: None,
                meta: None,
                title: None,
                imported: false,
                streams: 4,
            });
        }
        state.total_bytes = state.parts.iter().map(|p| p.bytes).sum();
        prune(&mut state, 86402000);
        assert_eq!(state.parts.len(), 43200);
        state.cfg.gb = 43;
        prune(&mut state, 86402000);
        assert_eq!(state.parts.len(), 43000);
    }
    #[test]
    fn legacy_settings_upgrade_preserves_defaults() {
        let old_json = r#"{"enabled":true,"fps":30,"height":720,"mic":true}"#;
        let cfg: Config = serde_json::from_str(old_json).unwrap();
        assert!(cfg.enabled);
        assert_eq!(cfg.fps, 30);
        assert_eq!(cfg.height, 720);
        assert!(cfg.mic);
        assert_eq!(cfg.mic_device, "");
        assert_eq!(cfg.mic_gain, 100);
        assert!(!cfg.mic_mono);
        assert_eq!(cfg.mic_gate, 0);
        assert!(cfg.track_desktop);
        assert!(cfg.track_discord);
        assert!(cfg.track_spotify);
        assert!(cfg.hw_capture);
        assert_eq!(cfg.clips_dir, PathBuf::from("Clips"));
        assert_eq!(cfg.min_free_gb, 5);
    }
}
