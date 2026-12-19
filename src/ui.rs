use super::*;
use gpui::{div, prelude::*, *};

// Midnight indigo-obsidian palette calibrated to the Lena infinity logo
const CANVAS: u32 = 0x090912; // recessed wells: video viewport, inputs, segmented tracks, timeline
const SHELL: u32 = 0x0f0e19; // unified app chrome, sidebar, workspace ground
const SURFACE: u32 = 0x171526; // secondary controls, tonal buttons, inspector cards
const SURFACE_2: u32 = 0x221f36; // active segmented items, pressed/selected controls
const ELEVATED: u32 = 0x1a182b; // floating overlays: command palette, import sheet, hover preview

// Four-tier text hierarchy (subtle lavender-tinted silver for cohesion on midnight indigo)
const TEXT: u32 = 0xf2effb; // primary titles, active labels, values
const TEXT_2: u32 = 0xa8a3c2; // secondary labels, descriptions, nav text
const DIM: u32 = 0x968fb2; // metadata, timestamps, file sizes, section headers
const MUTED: u32 = 0x827c9e; // placeholders, disabled hints, minor ticks

// Semantic studio tokens
const LIVE_RED: u32 = 0xef4444;
const SIDEBAR_W: f32 = 224.;
const TITLEBAR_H: f32 = 40.;

const PALETTE: [u32; 6] = [0xa78bfa, 0xc4b5fd, 0x818cf8, 0x5eead4, 0xfb7185, 0xf2effb];
const PALETTE_NAMES: [&str; 6] = ["Iris", "Lavender", "Periwinkle", "Mint", "Coral", "Chalk"];

thread_local! {
    static TINT: std::cell::Cell<u32> = const { std::cell::Cell::new(PALETTE[0]) };
}

fn logo_image() -> Arc<gpui::Image> {
    static LOGO: std::sync::OnceLock<Arc<gpui::Image>> = std::sync::OnceLock::new();
    LOGO.get_or_init(|| {
        Arc::new(gpui::Image::from_bytes(
            ImageFormat::Png,
            include_bytes!("../assets/logo.png").to_vec(),
        ))
    })
    .clone()
}

fn accent() -> u32 {
    TINT.get()
}
fn soft(alpha: u32) -> Rgba {
    rgba((accent() << 8) | alpha)
}
fn hairline() -> Rgba {
    rgba(0xd8ccf812)
}
fn hairline_strong() -> Rgba {
    rgba(0xd8ccf824)
}
fn hover_fill() -> Rgba {
    rgba(0xb7a4ff0e)
}
fn active_fill() -> Rgba {
    rgba(0xb7a4ff1a)
}

fn video_time(ms: i64) -> String {
    let s = ms.max(0) / 1000;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// Windows 11 ships "Segoe Fluent Icons"; Windows 10 only has "Segoe MDL2 Assets"
/// (same codepoints for everything we use). Pick whichever is installed.
fn icon_font() -> &'static str {
    static FONT: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
    FONT.get_or_init(|| {
        let dir = std::env::var_os("WINDIR")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| r"C:\Windows".into())
            .join("Fonts");
        if dir.join("SegoeIcons.ttf").exists() {
            "Segoe Fluent Icons"
        } else {
            "Segoe MDL2 Assets"
        }
    })
}

fn glyph(code: u32) -> Div {
    div()
        .font_family(icon_font())
        .text_size(px(15.))
        .child(char::from_u32(code).unwrap().to_string())
}

fn row() -> Div {
    div().flex().items_center().gap(px(8.))
}
fn col() -> Div {
    div().flex().flex_col().gap(px(10.))
}
fn fill() -> Div {
    div().flex_1()
}

fn label(s: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.))
        .text_color(rgb(DIM))
        .child(s.into())
}

fn muted(s: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(12.))
        .text_color(rgb(TEXT_2))
        .child(s.into())
}

fn heading(s: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(15.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(TEXT))
        .child(s.into())
}

fn keycap(s: impl Into<SharedString>) -> Div {
    div()
        .rounded(px(5.))
        .border_1()
        .border_color(hairline_strong())
        .bg(rgb(SURFACE))
        .px(px(6.))
        .py(px(1.5))
        .font_family("Consolas")
        .text_size(px(11.))
        .text_color(rgb(TEXT_2))
        .child(s.into())
}

fn brand_mark(size_px: f32) -> Div {
    div()
        .size(px(size_px))
        .flex_shrink_0()
        .child(
            img(logo_image())
                .size_full()
                .object_fit(ObjectFit::Contain),
        )
}

fn welcome_logo(phase: f32) -> Div {
    let glow = ((0x18 as f32) + (0x1c as f32) * phase.clamp(0.0, 1.0)) as u32;
    div()
        .size(px(84.))
        .rounded(px(22.))
        .flex()
        .items_center()
        .justify_center()
        .bg(soft(glow))
        .border_1()
        .border_color(soft(0x38))
        .child(
            img(logo_image())
                .size(px(72.))
                .object_fit(ObjectFit::Contain),
        )
}

fn session_color(name: &str) -> u32 {
    let hash = name
        .bytes()
        .fold(0usize, |v, b| v.wrapping_mul(31).wrapping_add(b as usize));
    [0x60a5fa, 0xa78bfa, 0x34d399, 0xfb923c, 0xf472b6, 0xfbbf24][hash % 6]
}

fn calendar_group(ms: i64, today: chrono::NaiveDate) -> String {
    let date = Local.timestamp_millis_opt(ms).unwrap().date_naive();
    match (today - date).num_days() {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        2..=6 => "Earlier this week".into(),
        _ => date.format("%B %Y").to_string(),
    }
}

fn wave_bins(parts: &[Part], start: i64, duration: i64, n: usize) -> Vec<u8> {
    let mut bins = vec![0; n];
    if n == 0 || duration <= 0 {
        return bins;
    }
    let end = start + duration;
    for p in &parts[parts.partition_point(|p| p.end <= start)..] {
        if p.start >= end {
            break;
        }
        let len = p.wave.len() as i64;
        if len == 0 {
            continue;
        }
        let span = (p.end - p.start).max(1);
        let lo = ((start - p.start) * len / span).clamp(0, len);
        let hi = (((end - p.start) * len / span) + 1).clamp(0, len);
        for j in lo..hi {
            let time = p.start + j * span / len;
            if time < start || time >= end {
                continue;
            }
            let idx = ((time - start) * n as i64 / duration) as usize;
            bins[idx] = bins[idx].max(p.wave[j as usize]);
        }
    }
    bins
}

fn tile_size(total: f32, level: usize) -> f32 {
    let target = [248., 316., 412.][level.min(2)];
    let gap = 18.;
    let cols = ((total + gap) / (target + gap)).floor().max(1.);
    ((total + gap) / cols - gap).floor().min(target + 110.)
}

// Button primitives — restrained, zero border-soup
fn primary_btn(
    s: impl Into<SharedString>,
    icon: u32,
    f: impl Fn(&mut Studio) + 'static,
    cx: &mut Context<Studio>,
) -> Div {
    row()
        .gap(px(7.))
        .h(px(32.))
        .px(px(14.))
        .rounded(px(8.))
        .justify_center()
        .bg(rgb(TEXT))
        .text_color(rgb(CANVAS))
        .text_size(px(13.))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(|x| x.bg(rgb(0xe2e5ea)))
        .child(glyph(icon).text_size(px(14.)))
        .child(s.into())
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |u, _, _, cx| {
                f(u);
                cx.notify();
            }),
        )
}

fn tonal_btn(
    s: impl Into<SharedString>,
    active: bool,
    f: impl Fn(&mut Studio) + 'static,
    cx: &mut Context<Studio>,
) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .h(px(30.))
        .px(px(11.))
        .rounded(px(7.))
        .cursor_pointer()
        .bg(if active { active_fill() } else { rgb(SURFACE) })
        .border_1()
        .border_color(if active { hairline_strong() } else { hairline() })
        .text_size(px(12.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(if active { TEXT } else { TEXT_2 }))
        .hover(|x| x.bg(rgb(SURFACE_2)).text_color(rgb(TEXT)))
        .child(s.into())
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |u, _, _, cx| {
                f(u);
                cx.notify();
            }),
        )
}

fn ghost_btn(
    s: impl Into<SharedString>,
    active: bool,
    f: impl Fn(&mut Studio) + 'static,
    cx: &mut Context<Studio>,
) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .h(px(28.))
        .px(px(9.))
        .rounded(px(6.))
        .cursor_pointer()
        .when(active, |x| x.bg(active_fill()))
        .text_size(px(12.5))
        .font_weight(if active {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        })
        .text_color(rgb(if active { TEXT } else { TEXT_2 }))
        .hover(|x| x.bg(hover_fill()).text_color(rgb(TEXT)))
        .child(s.into())
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |u, _, _, cx| {
                f(u);
                cx.notify();
            }),
        )
}

fn seg_item(
    s: impl Into<SharedString>,
    on: bool,
    f: impl Fn(&mut Studio) + 'static,
    cx: &mut Context<Studio>,
) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .h(px(26.))
        .px(px(10.))
        .rounded(px(6.))
        .cursor_pointer()
        .text_size(px(12.))
        .font_weight(if on {
            FontWeight::MEDIUM
        } else {
            FontWeight::NORMAL
        })
        .when(on, |x| {
            x.bg(rgb(SURFACE_2))
                .border_1()
                .border_color(hairline_strong())
                .text_color(rgb(TEXT))
        })
        .when(!on, |x| {
            x.text_color(rgb(DIM))
                .hover(|d| d.bg(hover_fill()).text_color(rgb(TEXT_2)))
        })
        .child(s.into())
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |u, _, _, cx| {
                f(u);
                cx.notify();
            }),
        )
}

fn setting_toggle(
    title_text: &'static str,
    detail: &'static str,
    on: bool,
    f: impl Fn(&mut Studio) + 'static,
    cx: &mut Context<Studio>,
) -> Div {
    row()
        .py(px(12.))
        .border_b_1()
        .border_color(hairline())
        .cursor_pointer()
        .child(
            col()
                .gap(px(2.))
                .flex_1()
                .child(
                    div()
                        .text_size(px(13.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(TEXT))
                        .child(title_text),
                )
                .child(label(detail)),
        )
        .child(
            div()
                .relative()
                .w(px(36.))
                .h(px(20.))
                .rounded_full()
                .bg(if on { rgb(accent()) } else { rgb(SURFACE_2) })
                .border_1()
                .border_color(if on {
                    rgba((accent() << 8) | 0xcc)
                } else {
                    hairline_strong()
                })
                .child(
                    div()
                        .absolute()
                        .top(px(2.))
                        .left(px(if on { 18. } else { 2. }))
                        .size(px(14.))
                        .rounded_full()
                        .bg(rgb(if on { CANVAS } else { TEXT_2 })),
                ),
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |u, _, _, cx| {
                f(u);
                cx.notify();
            }),
        )
}

/// Set by the "Quit Lena" command; the UI loop then stops recording and exits.
static QUIT_REQUESTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

const ACTIONS: [(&str, u32, u32); 12] = [
    ("Open Library", 0xe8f1, 0x38bdf8),
    ("Open Rewind", 0xe81c, 0xef4444),
    ("Import clips, folders, or drives", 0xe8b5, 0x5eead4),
    ("Show favorites", 0xe734, 0xfbbf24),
    ("Search clips", 0xe721, 0x38bdf8),
    ("Recording settings", 0xe714, 0xef4444),
    ("Clip shortcuts & privacy", 0xe765, 0x34d399),
    ("Appearance settings", 0xe790, 0xa78bfa),
    ("Open clips folder", 0xe8b7, 0x38bdf8),
    ("Audio & microphone settings", 0xe720, 0xfbbf24),
    ("Check for updates", 0xe895, 0xa78bfa),
    ("Quit Lena (stops recording)", 0xe711, 0xfb7185),
];

fn action_icon(i: usize) -> Div {
    let (_, id, c) = ACTIONS[i];
    div()
        .size(px(26.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .bg(rgba((c << 8) | 28))
        .text_color(rgb(c))
        .child(glyph(id).text_size(px(14.)))
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Prefs {
    sound: Option<usize>,
    tint: usize,
    quiet: bool,
    hide_mix: bool,
    hover_play: Option<bool>,
    start_page: Option<usize>,
    clock_12h: bool,
    stars: Vec<PathBuf>,
    names: std::collections::HashMap<PathBuf, String>,
    marks: Vec<i64>,
    sort: usize,
    side: usize,
    aspect: usize,
    quality: usize,
    target_mb: u32,
    small: bool,
    tile: Option<usize>,
    collections: std::collections::BTreeMap<String, Vec<PathBuf>>,
    vol: Option<[u32; 4]>,
}

impl Prefs {
    fn save(&self) {
        let _ = fs::write("studio.json", serde_json::to_vec_pretty(self).unwrap());
    }
    fn load() -> Self {
        let mut prefs: Self = fs::read("studio.json")
            .ok()
            .and_then(|v| serde_json::from_slice(&v).ok())
            .unwrap_or_default();
        prefs.tint = prefs.tint.min(PALETTE.len() - 1);
        prefs.sort = prefs.sort.min(3);
        prefs.side = prefs.side.min(2);
        prefs.aspect = prefs.aspect.min(2);
        prefs.quality = prefs.quality.min(2);
        prefs
    }
}

struct Visit {
    page: usize,
    section: usize,
    clip: Option<PathBuf>,
    position: i64,
    live: bool,
    a: i64,
    b: i64,
    cut: Option<(i64, i64)>,
    wheel: Option<i64>,
    zoom: usize,
    collection: String,
    filter: String,
    stars: bool,
    only_imported: bool,
}

#[derive(Clone, Copy)]
struct SeekTrack {
    left: f32,
    width: f32,
    start: i64,
    length: i64,
    resume: bool,
}

impl SeekTrack {
    fn time(self, mouse: f32) -> i64 {
        let ratio = ((mouse - self.left) / self.width.max(1.)).clamp(0., 1.);
        self.start + (ratio as f64 * self.length as f64).round() as i64
    }

    fn handle(self, mouse: f32, a: i64, b: i64) -> u8 {
        let distance = |t| {
            if t < self.start || t > self.start + self.length { return f32::INFINITY; }
            let x = (t - self.start) as f32 * self.width / self.length.max(1) as f32;
            (mouse - self.left - x).abs()
        };
        let (l, r) = (distance(a), distance(b));
        if l.min(r) > 16. { 3 } else if l <= r { 1 } else { 2 }
    }
}

struct Studio {
    monitors: Vec<(u32, u32)>,
    mics: Arc<Mutex<Vec<platform::AudioDevice>>>,
    outputs: Arc<Mutex<Vec<platform::AudioDevice>>>,
    autostart: bool,
    confirm_clear_rewind: bool,
    update_dismissed: Option<String>,
    lib_scroll: ScrollHandle,
    settings_scroll: ScrollHandle,
    sidebar_scroll: ScrollHandle,
    scroll_drag: Option<(u8, f32, f32, f32, f32)>,
    speed: f32,
    import_sources: Arc<Mutex<Vec<import::ImportSource>>>,
    import_open: bool,
    confirm_clear_imported: bool,
    only_imported: bool,
    copied: Option<(PathBuf, Instant)>,
    last_rev: u64,
    strip: Option<(PathBuf, media::Strip)>,
    back: Vec<Visit>,
    forward: Vec<Visit>,
    selecting: bool,
    checked: Vec<PathBuf>,
    collection: String,
    creating: bool,
    wheel: Option<i64>,
    commands: bool,
    command_text: String,
    cursor: usize,
    scrubbing: Option<(PathBuf, usize)>,
    prefs: Prefs,
    stars: bool,
    search: bool,
    query: String,
    edit: Option<PathBuf>,
    draft: String,
    menu: Option<PathBuf>,
    confirm_delete: Option<PathBuf>,
    vol_drag: bool,
    data: Shared,
    page: usize,
    section: usize,
    selected: Option<Part>,
    live: bool,
    vol: [u32; 4],
    a: i64,
    b: i64,
    cut: Option<(i64, i64)>,
    zoom: usize,
    hover: Option<i64>,
    anchor: i64,
    drag: u8,
    track: Option<SeekTrack>,
    last_scrub: Instant,
    drag_origin: f32,
    trimming: bool,
    filter: String,
    entered: Instant,
    last_render: Instant,
    shown: Option<Arc<RenderImage>>,
    focus: FocusHandle,
    binding: Option<usize>,
}

impl Studio {
    fn refresh_import_sources(&self) {
        let dest = self.import_sources.clone();
        thread::spawn(move || {
            import::detect_import_sources_progressive(dest);
        });
    }

    fn refresh_audio_devices(&self) {
        let mics = self.mics.clone();
        let outputs = self.outputs.clone();
        thread::spawn(move || {
            let m = platform::list_mics();
            let o = platform::list_outputs();
            *mics.lock().unwrap() = m;
            *outputs.lock().unwrap() = o;
            touch_state();
        });
    }

    fn pick_clips_dir(&self) {
        let shared = self.data.clone();
        thread::spawn(move || {
            if let Some(dir) = import::pick_folder() {
                let mut s = shared.lock().unwrap();
                s.cfg.clips_dir = dir;
                s.cfg.save();
                touch_state();
            }
        });
    }

    fn pick_rewind_dir(&self) {
        let shared = self.data.clone();
        thread::spawn(move || {
            if let Some(dir) = import::pick_folder() {
                let mut s = shared.lock().unwrap();
                s.cfg.folder = dir;
                s.cfg.save();
                touch_state();
            }
        });
    }

    fn clear_all_imported(&mut self) {
        let imported: Vec<Part> = {
            let s = self.data.lock().unwrap();
            s.clips.iter().filter(|p| p.imported).cloned().collect()
        };
        let n = imported.len();
        for p in &imported {
            let _ = fs::remove_file(p.meta_path());
            let _ = fs::remove_file(p.thumb_path());
            self.prefs.stars.retain(|x| x != &p.path);
            self.checked.retain(|x| x != &p.path);
            self.prefs.names.remove(&p.path);
            self.prefs.collections.retain(|_, g| {
                g.retain(|x| x != &p.path);
                !g.is_empty()
            });
        }
        self.prefs.save();
        if self.selected.as_ref().is_some_and(|p| p.imported) {
            self.selected = None;
        }
        self.confirm_clear_imported = false;
        let mut s = self.data.lock().unwrap();
        s.clips.retain(|p| !p.imported);
        s.notice = format!("Removed {n} imported clips (original files untouched)");
        touch_state();
    }

    fn open_import_files(&self) {
        let shared = self.data.clone();
        thread::spawn(move || {
            let files = import::pick_video_files();
            if !files.is_empty() {
                import::import_paths(shared, files);
            }
        });
    }

    fn open_import_folder(&self) {
        let shared = self.data.clone();
        thread::spawn(move || {
            if let Some(dir) = import::pick_folder() {
                import::import_paths(shared, vec![dir]);
            }
        });
    }

    fn matched(query: &str) -> Vec<usize> {
        let q = query.trim().to_lowercase();
        (0..ACTIONS.len())
            .filter(|&i| {
                let name = ACTIONS[i].0.to_lowercase();
                q.split_whitespace().all(|word| name.contains(word))
            })
            .collect()
    }

    fn toggle_commands(&mut self) {
        self.commands = !self.commands;
        self.import_open = false;
        self.command_text.clear();
        self.cursor = 0;
        self.hover = None;
    }

    fn execute(&mut self, i: usize) {
        self.commands = false;
        match i {
            0 => {
                self.reset(1);
                self.clear_library_filters();
            }
            1 => {
                self.reset(0);
            }
            2 => {
                self.import_open = true;
                self.refresh_import_sources();
            }
            3 => {
                self.reset(1);
                self.clear_library_filters();
                self.stars = true;
            }
            4 => {
                self.reset(1);
                self.search = true;
            }
            5 => {
                self.reset(2);
                self.section = 0;
            }
            6 => {
                self.reset(2);
                self.section = 2;
            }
            7 => {
                self.reset(2);
                self.section = 3;
            }
            8 => {
                let dir = {
                    let s = self.data.lock().unwrap();
                    let d = s.cfg.clips_dir.clone();
                    if d.is_relative() {
                        std::env::current_dir().unwrap().join(d)
                    } else {
                        d
                    }
                };
                let _ = fs::create_dir_all(&dir);
                let _ = Command::new("explorer.exe").arg(dir).spawn();
            }
            9 => {
                self.reset(2);
                self.section = 1;
                self.refresh_audio_devices();
            }
            10 => {
                self.reset(2);
                self.section = 5;
                updater::check_now(self.data.clone());
            }
            _ => QUIT_REQUESTED.store(true, Ordering::SeqCst),
        }
    }

    fn clear_library_filters(&mut self) {
        self.stars = false;
        self.only_imported = false;
        self.filter.clear();
        self.collection.clear();
        self.query.clear();
        self.search = false;
    }

    fn display_name(&self, p: &Part) -> String {
        self.prefs
            .names
            .get(&p.path)
            .cloned()
            .or_else(|| p.title.clone())
            .unwrap_or_else(|| p.app.clone())
    }

    fn change(&mut self, f: impl FnOnce(&mut Config)) {
        let mut s = self.data.lock().unwrap();
        f(&mut s.cfg);
        s.cfg.save();
    }

    fn visit(&self) -> Visit {
        Visit {
            page: self.page,
            section: self.section,
            clip: self.selected.as_ref().map(|p| p.path.clone()),
            position: self.data.lock().unwrap().pos,
            live: self.live,
            a: self.a,
            b: self.b,
            cut: self.cut,
            wheel: self.wheel,
            zoom: self.zoom,
            collection: self.collection.clone(),
            filter: self.filter.clone(),
            stars: self.stars,
            only_imported: self.only_imported,
        }
    }

    fn remember(&mut self) {
        self.back.push(self.visit());
        if self.back.len() > 64 {
            self.back.remove(0);
        }
        self.forward.clear();
    }

    fn navigate(&mut self, forward: bool) {
        let Some(v) = (if forward {
            self.forward.pop()
        } else {
            self.back.pop()
        }) else {
            return;
        };
        let current = self.visit();
        if forward {
            self.back.push(current);
        } else {
            self.forward.push(current);
        }
        self.commands = false;
        self.import_open = false;
        self.show_page(v.page);
        self.section = v.section;
        self.collection = v.collection;
        self.filter = v.filter;
        self.stars = v.stars;
        self.only_imported = v.only_imported;
        if let Some(path) = v.clip {
            self.selected = self
                .data
                .lock()
                .unwrap()
                .clips
                .iter()
                .find(|p| p.path == path)
                .cloned();
            if self.selected.is_none() {
                self.show_page(1);
                return;
            }
        }
        if v.page == 0 && !v.live {
            self.a = v.a;
            self.b = v.b;
            self.cut = v.cut;
            self.wheel = v.wheel;
            self.zoom = v.zoom;
            self.seek(v.position, false);
        }
    }

    fn copy_clip(&mut self, path: &std::path::Path) {
        let ok = feedback::copy(path);
        if ok {
            self.copied = Some((path.to_path_buf(), Instant::now()));
        }
        self.data.lock().unwrap().notice = if ok {
            "Clip copied · Paste with Ctrl+V"
        } else {
            "Couldn't copy file · Try again"
        }
        .into();
    }

    fn reset(&mut self, page: usize) {
        if self.page != page || self.selected.is_some() {
            self.remember();
        }
        self.show_page(page);
    }

    fn show_page(&mut self, page: usize) {
        self.menu = None;
        self.scrubbing = None;
        self.page = page;
        self.selecting = false;
        self.checked.clear();
        self.creating = false;
        self.wheel = None;
        self.track = None;
        self.drag = 0;
        self.trimming = false;
        self.search = false;
        self.edit = None;
        self.confirm_delete = None;
        self.vol_drag = false;
        self.entered = Instant::now();
        self.live = true;
        self.selected = None;
        self.a = 0;
        self.b = 0;
        self.cut = None;
        self.hover = None;
        self.binding = None;
        let mut s = self.data.lock().unwrap();
        s.rebinding = false;
        s.generation += 1;
        s.playing = false;
        s.preview = None;
        s.notice.clear();
    }

    fn delete_clip(&mut self, path: PathBuf) {
        self.menu = None;
        let target = {
            let s = self.data.lock().unwrap();
            s.clips.iter().find(|p| p.path == path).cloned()
        };
        let was_imported = target.as_ref().is_some_and(|p| p.imported);
        if let Some(p) = &target {
            if p.imported {
                // Imported clips: NEVER delete the user's original video file on their drive!
                let _ = fs::remove_file(p.meta_path());
                let _ = fs::remove_file(p.thumb_path());
            } else {
                let _ = fs::remove_file(&p.path);
                let _ = fs::remove_file(p.meta_path());
                let _ = fs::remove_file(p.thumb_path());
            }
        }
        self.prefs.stars.retain(|p| p != &path);
        self.checked.retain(|p| p != &path);
        self.prefs.collections.retain(|_, g| {
            g.retain(|p| p != &path);
            !g.is_empty()
        });
        if !self.prefs.collections.contains_key(&self.collection) {
            self.collection.clear();
        }
        self.prefs.names.remove(&path);
        self.prefs.save();
        if self.selected.as_ref().is_some_and(|p| p.path == path) {
            self.selected = None;
        }
        if self.edit.as_ref() == Some(&path) {
            self.edit = None;
        }
        if self.scrubbing.as_ref().is_some_and(|x| x.0 == path) {
            self.scrubbing = None;
        }
        self.confirm_delete = None;
        let mut s = self.data.lock().unwrap();
        s.clips.retain(|p| p.path != path);
        s.last_saved = None;
        s.notice = if was_imported {
            "Removed from library (original file kept)".into()
        } else {
            "Clip deleted".into()
        };
    }

    fn clamp_cut(&mut self) {
        if let Some((x, y)) = self.cut
            && (x <= self.a || (y > 0 && (y <= x || y >= self.b)) || x >= self.b)
        {
            self.cut = None;
        }
    }

    fn parts(&self, s: &State) -> Vec<Part> {
        self.selected
            .clone()
            .map(|p| vec![p])
            .unwrap_or_else(|| s.parts.clone())
    }

    fn scroll_handle(&self, slot: u8) -> &ScrollHandle {
        match slot {
            0 => &self.sidebar_scroll,
            2 => &self.settings_scroll,
            _ => &self.lib_scroll,
        }
    }

    fn v_scrollbar(&self, slot: u8, handle: ScrollHandle, cx: &mut Context<Self>) -> Div {
        let dragging = self.scroll_drag.is_some_and(|d| d.0 == slot);
        let h_paint = handle.clone();
        let h_down = handle;
        div()
            .absolute()
            .top(px(4.))
            .bottom(px(4.))
            .right(px(2.))
            .w(px(12.))
            .cursor_pointer()
            .child(
                canvas(
                    move |bounds, _, _| bounds,
                    move |bounds, _, window, _| {
                        let max_y = f32::from(h_paint.max_offset().height);
                        if max_y <= 1.0 {
                            return;
                        }
                        let view_h = f32::from(h_paint.bounds().size.height).max(1.0);
                        let track_h = f32::from(bounds.size.height).max(24.0);
                        let scroll_y = (-f32::from(h_paint.offset().y)).clamp(0.0, max_y);
                        let thumb_h = ((view_h / (view_h + max_y)) * track_h).clamp(32.0, track_h);
                        let ratio = (scroll_y / max_y).clamp(0.0, 1.0);
                        let thumb_y = f32::from(bounds.origin.y) + ratio * (track_h - thumb_h);
                        let bar_x = f32::from(bounds.origin.x) + 3.0;
                        if dragging {
                            window.paint_quad(gpui::fill(
                                Bounds::new(
                                    point(px(bar_x), bounds.origin.y),
                                    size(px(6.0), bounds.size.height),
                                ),
                                rgba(0xffffff10),
                            ));
                        }
                        let thumb_color = if dragging {
                            rgb(accent())
                        } else {
                            rgba(0xffffff38)
                        };
                        let mut quad = gpui::fill(
                            Bounds::new(
                                point(px(bar_x), px(thumb_y)),
                                size(px(6.0), px(thumb_h)),
                            ),
                            thumb_color,
                        );
                        quad.corner_radii = Corners::all(px(3.0));
                        window.paint_quad(quad);
                    },
                )
                .size_full(),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |u, e: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    let max_y = f32::from(h_down.max_offset().height);
                    if max_y <= 1.0 {
                        return;
                    }
                    let b = h_down.bounds();
                    let view_h = f32::from(b.size.height).max(1.0);
                    let track_top = f32::from(b.origin.y) + 4.0;
                    let track_h = (view_h - 8.0).max(24.0);
                    let thumb_h = ((view_h / (view_h + max_y)) * track_h).clamp(32.0, track_h);
                    let scroll_y = (-f32::from(h_down.offset().y)).clamp(0.0, max_y);
                    let thumb_top = track_top + (scroll_y / max_y) * (track_h - thumb_h);
                    let click_y = f32::from(e.position.y);
                    let grab = if click_y >= thumb_top && click_y <= thumb_top + thumb_h {
                        click_y - thumb_top
                    } else {
                        let ratio =
                            ((click_y - track_top - thumb_h * 0.5) / (track_h - thumb_h).max(1.0))
                                .clamp(0.0, 1.0);
                        h_down.set_offset(point(px(0.), px(-ratio * max_y)));
                        thumb_h * 0.5
                    };
                    u.scroll_drag = Some((slot, track_top, track_h, thumb_h, grab));
                    cx.notify();
                }),
            )
    }

    fn seek(&mut self, t: i64, play: bool) {
        if self.selected.is_none() && self.data.lock().unwrap().parts.is_empty() {
            return;
        }
        self.live = false;
        let mut s = self.data.lock().unwrap();
        let parts = if play {
            self.parts(&s)
        } else if let Some(p) = &self.selected {
            vec![p.clone()]
        } else {
            let idx = s
                .parts
                .partition_point(|p| p.end <= t)
                .min(s.parts.len().saturating_sub(1));
            s.parts.get(idx).cloned().into_iter().collect()
        };
        let speed = if self.selected.is_some() {
            self.speed
        } else {
            1.0
        };
        media::preview_speed(
            &mut s,
            self.data.clone(),
            parts,
            t,
            play,
            self.vol,
            self.selected.is_some(),
            speed,
        );
    }

    fn save(&mut self, mode: media::SaveMode) {
        let mut s = self.data.lock().unwrap();
        let parts = self.parts(&s);
        s.aspect = self.prefs.aspect;
        s.quality = self.prefs.quality;
        s.target_mb = self.prefs.target_mb;
        if mode == media::SaveMode::Trim && self.b - self.a < 200 {
            s.notice = "Select at least 0.2 seconds to trim".into();
            return;
        }
        if matches!(self.cut, Some((_, 0))) {
            s.notice = "Finish the cut before saving".into();
            return;
        }
        s.export_title = self.selected.as_ref().map(|p| {
            let name = self.display_name(p);
            if mode == media::SaveMode::Trim { format!("{name} - Trim") } else { name }
        });
        media::export(
            &mut s,
            self.data.clone(),
            parts,
            self.a,
            self.b,
            self.cut,
            self.vol,
            mode,
        );
    }

    fn toggle_menu(&mut self, p: &PathBuf) {
        self.confirm_delete = None;
        self.menu = (self.menu.as_ref() != Some(p)).then(|| p.clone());
    }

    fn check(&mut self, p: PathBuf) {
        if self.checked.contains(&p) {
            self.checked.retain(|v| v != &p);
        } else {
            self.checked.push(p);
        }
    }

    fn finish_text(&mut self) {
        if self.creating {
            let name = self.draft.trim().to_string();
            if name.is_empty() {
                return;
            }
            let group = self.prefs.collections.entry(name.clone()).or_default();
            for p in self.checked.drain(..) {
                if !group.contains(&p) {
                    group.push(p);
                }
            }
            self.prefs.save();
            self.creating = false;
            self.selecting = false;
            self.collection = name;
            self.stars = false;
            self.only_imported = false;
            self.query.clear();
            self.filter.clear();
            return;
        }
        if let Some(path) = self.edit.take() {
            let trimmed = self.draft.trim().to_owned();
            if !trimmed.is_empty() {
                self.prefs.names.insert(path.clone(), trimmed.clone());
                self.prefs.save();
                let mut s = self.data.lock().unwrap();
                if let Some(c) = s.clips.iter_mut().find(|c| c.path == path) {
                    c.title = Some(trimmed.clone());
                    c.save();
                }
                if let Some(sel) = &mut self.selected
                    && sel.path == path
                {
                    sel.title = Some(trimmed);
                }
                touch_state();
            }
        }
        self.search = false;
    }

    fn reset_clip_title(&mut self) {
        if let Some(path) = self.edit.take() {
            self.prefs.names.remove(&path);
            self.prefs.save();
            let mut s = self.data.lock().unwrap();
            if let Some(c) = s.clips.iter_mut().find(|c| c.path == path) {
                c.title = None;
                c.save();
            }
            if let Some(sel) = &mut self.selected
                && sel.path == path
            {
                sel.title = None;
            }
            touch_state();
        }
    }

    fn volume(&mut self, i: usize, v: u32, pos: i64, commit: bool) {
        self.vol[i] = v.min(100);
        if commit {
            self.prefs.vol = Some(self.vol);
            self.prefs.save();
            if s_playing(self) {
                self.seek(pos, true);
            }
        }
    }

    fn commit_volume(&mut self) {
        if !self.vol_drag {
            return;
        }
        self.vol_drag = false;
        self.prefs.vol = Some(self.vol);
        self.prefs.save();
        let (playing, pos) = {
            let s = self.data.lock().unwrap();
            (s.playing, s.pos)
        };
        if playing {
            self.seek(pos, true);
        }
    }

    fn mark(&mut self, pos: i64) {
        if let Some(i) = self.prefs.marks.iter().position(|t| (pos - t).abs() < 500) {
            self.prefs.marks.remove(i);
        } else {
            self.prefs.marks.push(pos);
            self.prefs.marks.sort();
        }
        self.prefs.save();
    }

    fn jump(&mut self, next: bool, pos: i64, first: i64, end: i64) {
        let mut points = self
            .prefs
            .marks
            .iter()
            .copied()
            .filter(|t| *t >= first && *t <= end);
        let point = if next {
            points.find(|t| *t > pos + 500)
        } else {
            points.rfind(|t| *t < pos - 500)
        };
        if let Some(t) = point {
            self.seek(t, false);
        }
    }

    fn begin_seek(&mut self, track: SeekTrack, mouse: f32, handles: bool) {
        self.track = Some(track);
        self.drag_origin = mouse;
        self.last_scrub = Instant::now();
        self.anchor = if handles { track.start } else { 0 };
        self.drag = if handles { track.handle(mouse, self.a, self.b) } else { 3 };
        if self.drag != 3 {
            self.trimming = true;
            self.scrub(if self.drag == 1 { self.a } else { self.b });
        } else {
            self.scrub(track.time(mouse));
        }
    }

    fn scrub(&mut self, mut t: i64) {
        match self.drag {
            1 => {
                self.a = t.min(self.b - 100);
                self.clamp_cut();
                t = self.a;
            }
            2 => {
                self.b = t.max(self.a + 100);
                self.clamp_cut();
                t = self.b - 50;
            }
            _ => {}
        }
        self.seek(t, false);
    }

    // -------------------------------------------------------------------------
    // Unified Frameless Studio Titlebar
    // -------------------------------------------------------------------------
    fn titlebar(&self, s: &State, window: &Window, cx: &mut Context<Self>) -> Div {
        let recording_active = s.cfg.enabled && s.parts.last().is_some_and(|p| now().abs_diff(p.end) < 6000)
            && !matches!(s.status.as_str(), "Privacy pause" | "Low disk space" | "Paused");
        let can_back = !self.back.is_empty();
        let can_fwd = !self.forward.is_empty();
        let is_max = window.is_maximized();

        row()
            .h(px(TITLEBAR_H))
            .w_full()
            .flex_shrink_0()
            .gap_0()
            .bg(rgb(SHELL))
            .border_b_1()
            .border_color(hairline())
            // Left brand + nav history aligned with sidebar width
            .child(
                row()
                    .w(px(SIDEBAR_W))
                    .h_full()
                    .px(px(14.))
                    .gap(px(8.))
                    .border_r_1()
                    .border_color(hairline())
                    .window_control_area(WindowControlArea::Drag)
                    .child(brand_mark(24.))
                    .child(
                        div()
                            .text_size(px(15.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(TEXT))
                            .child("lena"),
                    )
                    .child(fill())
                    .child(
                        row()
                            .gap(px(2.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .size(px(24.))
                                    .rounded(px(6.))
                                    .text_color(rgb(if can_back { TEXT_2 } else { MUTED }))
                                    .when(can_back, |d| {
                                        d.cursor_pointer()
                                            .hover(|h| h.bg(hover_fill()).text_color(rgb(TEXT)))
                                    })
                                    .child(glyph(0xe76b).text_size(px(11.)))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|u, _, _, cx| {
                                            cx.stop_propagation();
                                            u.navigate(false);
                                            cx.notify();
                                        }),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .size(px(24.))
                                    .rounded(px(6.))
                                    .text_color(rgb(if can_fwd { TEXT_2 } else { MUTED }))
                                    .when(can_fwd, |d| {
                                        d.cursor_pointer()
                                            .hover(|h| h.bg(hover_fill()).text_color(rgb(TEXT)))
                                    })
                                    .child(glyph(0xe76c).text_size(px(11.)))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|u, _, _, cx| {
                                            cx.stop_propagation();
                                            u.navigate(true);
                                            cx.notify();
                                        }),
                                    ),
                            ),
                    ),
            )
            // Center draggable bar + command palette trigger
            .child(
                row()
                    .flex_1()
                    .h_full()
                    .px(px(16.))
                    .gap(px(12.))
                    .window_control_area(WindowControlArea::Drag)
                    .child(
                        row()
                            .gap(px(6.))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(TEXT))
                                    .child(if let Some(clip) = &self.selected {
                                        self.display_name(clip)
                                    } else {
                                        ["Rewind", "Library", "Settings"][self.page].into()
                                    }),
                            )
                            .when(self.page == 0 && self.selected.is_some(), |r| {
                                r.child(label("Clip editor"))
                            }),
                    )
                    .child(fill())
                    // Compact recessed command palette trigger
                    .child(
                        row()
                            .h(px(26.))
                            .px(px(10.))
                            .gap(px(8.))
                            .rounded(px(6.))
                            .bg(rgb(CANVAS))
                            .border_1()
                            .border_color(hairline())
                            .cursor_pointer()
                            .hover(|d| d.border_color(hairline_strong()).bg(rgb(SURFACE)))
                            .child(glyph(0xe721).text_size(px(12.)).text_color(rgb(DIM)))
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .text_color(rgb(DIM))
                                    .child("Commands"),
                            )
                            .child(
                                div()
                                    .font_family("Consolas")
                                    .text_size(px(10.5))
                                    .text_color(rgb(MUTED))
                                    .child("Ctrl K"),
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|u, _, _, cx| {
                                    cx.stop_propagation();
                                    u.toggle_commands();
                                    cx.notify();
                                }),
                            ),
                    )
                    // Quiet hardware telemetry readout (no extra pill box!)
                    .child(
                        row()
                            .gap(px(6.))
                            .px(px(6.))
                            .child(
                                div()
                                    .size(px(6.))
                                    .rounded_full()
                                    .bg(rgb(if recording_active {
                                        LIVE_RED
                                    } else {
                                        MUTED
                                    })),
                            )
                            .child(
                                div()
                                    .font_family("Consolas")
                                    .text_size(px(11.5))
                                    .text_color(rgb(TEXT_2))
                                    .child(format!(
                                        "{}p {}fps",
                                        s.cfg.height, s.cfg.fps
                                    )),
                            )
                            .when(!s.status.is_empty(), |r| {
                                r.child(
                                    div()
                                        .text_size(px(11.5))
                                        .text_color(rgb(DIM))
                                        .max_w(px(110.))
                                        .truncate()
                                        .child(if s.exporting + s.quick.len() > 0 { format!("Saving ({})", s.exporting + s.quick.len()) } else { s.status.clone() }),
                                )
                            }),
                    )
                    // Crisp capture toggle
                    .child(
                        row()
                            .h(px(26.))
                            .px(px(10.))
                            .gap(px(6.))
                            .rounded(px(6.))
                            .cursor_pointer()
                            .bg(if s.cfg.enabled {
                                rgba(0xef444422)
                            } else {
                                rgb(SURFACE)
                            })
                            .border_1()
                            .border_color(if s.cfg.enabled {
                                rgba(0xef444455)
                            } else {
                                hairline()
                            })
                            .text_size(px(12.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(if s.cfg.enabled { 0xfca5a5 } else { TEXT_2 }))
                            .hover(|d| {
                                d.bg(if s.cfg.enabled {
                                    rgba(0xef444434)
                                } else {
                                    rgb(SURFACE_2)
                                })
                                .text_color(rgb(TEXT))
                            })
                            .child(div().size(px(6.5)).rounded_full().bg(rgb(LIVE_RED)))
                            .child(if s.cfg.enabled { "Pause" } else { "Record" })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|u, _, _, cx| {
                                    cx.stop_propagation();
                                    u.change(|c| c.enabled = !c.enabled);
                                    cx.notify();
                                }),
                            ),
                    ),
            )
            // Native-feel Windows caption buttons
            .child(
                row()
                    .gap_0()
                    .h_full()
                    .child(
                        div()
                            .w(px(44.))
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(rgb(TEXT_2))
                            .window_control_area(WindowControlArea::Min)
                            .hover(|d| d.bg(hover_fill()).text_color(rgb(TEXT)))
                            .child(glyph(0xe921).text_size(px(10.))),
                    )
                    .child(
                        div()
                            .w(px(44.))
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(rgb(TEXT_2))
                            .window_control_area(WindowControlArea::Max)
                            .hover(|d| d.bg(hover_fill()).text_color(rgb(TEXT)))
                            .child(glyph(if is_max { 0xe923 } else { 0xe922 }).text_size(px(10.))),
                    )
                    .child(
                        div()
                            .w(px(46.))
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(rgb(TEXT_2))
                            .window_control_area(WindowControlArea::Close)
                            .hover(|d| d.bg(rgb(0xc42b1c)).text_color(rgb(TEXT)))
                            .child(glyph(0xe8bb).text_size(px(10.))),
                    ),
            )
    }

    // -------------------------------------------------------------------------
    // Unified 224px Studio Sidebar
    // -------------------------------------------------------------------------
    fn sidebar(&self, s: &State, cx: &mut Context<Self>) -> Div {
        let imported_count = s.clips.iter().filter(|p| p.imported).count();
        let fav_count = s
            .clips
            .iter()
            .filter(|p| self.prefs.stars.contains(&p.path))
            .count();
        let mut apps = std::collections::BTreeMap::<String, usize>::new();
        for p in &s.clips {
            *apps.entry(p.app.clone()).or_insert(0) += 1;
        }
        let mut app_list: Vec<(String, usize)> = apps.into_iter().collect();
        app_list.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

        let nav_row = |icon: u32,
                       name: &'static str,
                       active: bool,
                       trailing: Option<Div>,
                       f: Box<dyn Fn(&mut Studio)>,
                       cx: &mut Context<Self>| {
            row()
                .h(px(32.))
                .px(px(10.))
                .gap(px(9.))
                .rounded(px(7.))
                .cursor_pointer()
                .when(active, |d| d.bg(active_fill()))
                .hover(|d| d.bg(hover_fill()))
                .child(
                    glyph(icon)
                        .text_size(px(14.))
                        .text_color(rgb(if active { accent() } else { DIM })),
                )
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .text_size(px(13.))
                        .font_weight(if active {
                            FontWeight::MEDIUM
                        } else {
                            FontWeight::NORMAL
                        })
                        .text_color(rgb(if active { TEXT } else { TEXT_2 }))
                        .child(name),
                )
                .when_some(trailing, |r, t| r.child(t))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |u, _, _, cx| {
                        f(u);
                        cx.notify();
                    }),
                )
        };

        let is_all_clips = self.page == 1
            && self.selected.is_none()
            && !self.stars
            && !self.only_imported
            && self.filter.is_empty()
            && self.collection.is_empty();

        let primary_nav = col()
            .gap(px(2.))
            .child(nav_row(
                0xe8f1,
                "Library",
                is_all_clips,
                (!s.clips.is_empty()).then(|| {
                    div()
                        .font_family("Consolas")
                        .text_size(px(11.))
                        .text_color(rgb(DIM))
                        .child(s.clips.len().to_string())
                }),
                Box::new(|u| {
                    u.reset(1);
                    u.clear_library_filters();
                }),
                cx,
            ))
            .child(nav_row(
                0xe81c,
                "Rewind",
                self.page == 0 && self.selected.is_none(),
                (s.cfg.enabled && s.live.is_some()).then(|| {
                    div()
                        .size(px(6.5))
                        .rounded_full()
                        .bg(rgb(LIVE_RED))
                }),
                Box::new(|u| u.reset(0)),
                cx,
            ))
            .child(nav_row(
                0xe713,
                "Settings",
                self.page == 2,
                matches!(
                    s.update,
                    updater::UpdateStatus::Available(_) | updater::UpdateStatus::Downloading { .. }
                )
                .then(|| {
                    div()
                        .size(px(6.5))
                        .rounded_full()
                        .bg(rgb(accent()))
                }),
                Box::new(|u| {
                    u.reset(2);
                    u.refresh_audio_devices();
                }),
                cx,
            ));

        // Quick filters (Favorites / Imported)
        let mut views_section = col().gap(px(2.));
        if !s.clips.is_empty() {
            views_section = views_section
                .child(
                    div()
                        .px(px(10.))
                        .pt(px(10.))
                        .pb(px(3.))
                        .text_size(px(11.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(DIM))
                        .child("Views"),
                )
                .child(nav_row(
                    0xe734,
                    "Favorites",
                    self.page == 1 && self.stars,
                    (fav_count > 0).then(|| {
                        div()
                            .font_family("Consolas")
                            .text_size(px(11.))
                            .text_color(rgb(DIM))
                            .child(fav_count.to_string())
                    }),
                    Box::new(|u| {
                        u.reset(1);
                        u.clear_library_filters();
                        u.stars = true;
                    }),
                    cx,
                ));
            if imported_count > 0 {
                views_section = views_section.child(nav_row(
                    0xe8b5,
                    "Imported",
                    self.page == 1 && self.only_imported,
                    Some(
                        div()
                            .font_family("Consolas")
                            .text_size(px(11.))
                            .text_color(rgb(DIM))
                            .child(imported_count.to_string()),
                    ),
                    Box::new(|u| {
                        u.reset(1);
                        u.clear_library_filters();
                        u.only_imported = true;
                    }),
                    cx,
                ));
            }
        }

        // Games + Collections scrollable list
        let mut middle = col().gap(px(2.)).pr(px(2.));
        if !app_list.is_empty() {
            middle = middle.child(
                div()
                    .px(px(10.))
                    .pt(px(10.))
                    .pb(px(3.))
                    .text_size(px(11.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(DIM))
                    .child("Games"),
            );
            for (app, app_count) in app_list {
                let is_on = self.page == 1 && self.filter == app && self.collection.is_empty();
                let filter_app = app.clone();
                let dot_color = session_color(&app);
                middle = middle.child(
                    row()
                        .h(px(30.))
                        .px(px(10.))
                        .gap(px(9.))
                        .rounded(px(7.))
                        .cursor_pointer()
                        .when(is_on, |d| d.bg(active_fill()))
                        .hover(|d| d.bg(hover_fill()))
                        .child(div().size(px(7.)).rounded_full().bg(rgb(dot_color)))
                        .child(
                            div()
                                .flex_1()
                                .truncate()
                                .text_size(px(12.5))
                                .text_color(rgb(if is_on { TEXT } else { TEXT_2 }))
                                .font_weight(if is_on {
                                    FontWeight::MEDIUM
                                } else {
                                    FontWeight::NORMAL
                                })
                                .child(app),
                        )
                        .child(
                            div()
                                .font_family("Consolas")
                                .text_size(px(11.))
                                .text_color(rgb(DIM))
                                .child(app_count.to_string()),
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |u, _, _, cx| {
                                u.reset(1);
                                u.clear_library_filters();
                                u.filter = filter_app.clone();
                                cx.notify();
                            }),
                        ),
                );
            }
        }

        if !self.prefs.collections.is_empty() {
            middle = middle.child(
                div()
                    .px(px(10.))
                    .pt(px(12.))
                    .pb(px(3.))
                    .text_size(px(11.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(DIM))
                    .child("Collections"),
            );
            for (name, items) in &self.prefs.collections {
                let is_on = self.page == 1 && self.collection == *name;
                let cname = name.clone();
                middle = middle.child(
                    row()
                        .h(px(30.))
                        .px(px(10.))
                        .gap(px(9.))
                        .rounded(px(7.))
                        .cursor_pointer()
                        .when(is_on, |d| d.bg(active_fill()))
                        .hover(|d| d.bg(hover_fill()))
                        .child(
                            glyph(0xe8b7)
                                .text_size(px(13.))
                                .text_color(rgb(if is_on { accent() } else { DIM })),
                        )
                        .child(
                            div()
                                .flex_1()
                                .truncate()
                                .text_size(px(12.5))
                                .text_color(rgb(if is_on { TEXT } else { TEXT_2 }))
                                .child(name.clone()),
                        )
                        .child(
                            div()
                                .font_family("Consolas")
                                .text_size(px(11.))
                                .text_color(rgb(DIM))
                                .child(items.len().to_string()),
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |u, _, _, cx| {
                                u.reset(1);
                                u.clear_library_filters();
                                u.collection = cname.clone();
                                cx.notify();
                            }),
                        ),
                );
            }
        }

        let used_gb = s.total_bytes as f64 / 1e9;
        let fill_ratio = (used_gb / s.cfg.gb.max(1) as f64).clamp(0., 1.) as f32;

        // Compact update card (only shown when an update is available, downloading, or installing)
        let update_card: Option<Div> = match &s.update {
            updater::UpdateStatus::Available(info)
                if self.update_dismissed.as_deref() != Some(info.version.as_str()) =>
            {
                let info_dl = info.clone();
                let ver_dismiss = info.version.clone();
                Some(
                    col()
                        .mx(px(12.))
                        .mb(px(8.))
                        .p(px(10.))
                        .gap(px(8.))
                        .rounded(px(9.))
                        .bg(rgb(SURFACE))
                        .border_1()
                        .border_color(rgba((accent() << 8) | 96))
                        .child(
                            row()
                                .gap(px(6.))
                                .child(
                                    div()
                                        .size(px(7.))
                                        .rounded_full()
                                        .bg(rgb(accent())),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(TEXT))
                                        .child(format!("Update v{}", info.version)),
                                )
                                .child(fill())
                                .child(
                                    div()
                                        .size(px(20.))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .rounded(px(4.))
                                        .cursor_pointer()
                                        .text_color(rgb(DIM))
                                        .hover(|h| h.bg(hover_fill()).text_color(rgb(TEXT)))
                                        .child(glyph(0xe711).text_size(px(9.)))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |u, _, _, cx| {
                                                cx.stop_propagation();
                                                u.update_dismissed = Some(ver_dismiss.clone());
                                                cx.notify();
                                            }),
                                        ),
                                ),
                        )
                        .child(
                            row()
                                .gap(px(6.))
                                .child(
                                    div()
                                        .flex_1()
                                        .h(px(26.))
                                        .rounded(px(6.))
                                        .bg(rgb(accent()))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .text_size(px(11.5))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(0x090912))
                                        .hover(|h| h.opacity(0.9))
                                        .child("Update & restart")
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |u, _, _, cx| {
                                                cx.stop_propagation();
                                                updater::download_and_install(
                                                    u.data.clone(),
                                                    info_dl.clone(),
                                                );
                                                cx.notify();
                                            }),
                                        ),
                                )
                                .child(
                                    div()
                                        .h(px(26.))
                                        .px(px(8.))
                                        .rounded(px(6.))
                                        .bg(rgb(SURFACE_2))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .text_size(px(11.))
                                        .text_color(rgb(TEXT_2))
                                        .hover(|h| h.text_color(rgb(TEXT)))
                                        .child("Details")
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|u, _, _, cx| {
                                                cx.stop_propagation();
                                                u.reset(2);
                                                u.section = 5;
                                                cx.notify();
                                            }),
                                        ),
                                ),
                        ),
                )
            }
            updater::UpdateStatus::Downloading { info } => {
                let dl = updater::UPDATE_DOWNLOADED.load(Ordering::Relaxed);
                let tot = updater::UPDATE_TOTAL.load(Ordering::Relaxed).max(1);
                let frac = (dl as f32 / tot as f32).clamp(0.0, 1.0);
                let pct = (frac * 100.0).round() as u32;
                Some(
                    col()
                        .mx(px(12.))
                        .mb(px(8.))
                        .p(px(10.))
                        .gap(px(6.))
                        .rounded(px(9.))
                        .bg(rgb(SURFACE))
                        .border_1()
                        .border_color(rgba((accent() << 8) | 96))
                        .child(
                            row()
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(rgb(TEXT))
                                        .child(format!("Downloading v{}", info.version)),
                                )
                                .child(fill())
                                .child(
                                    div()
                                        .font_family("Consolas")
                                        .text_size(px(11.))
                                        .text_color(rgb(accent()))
                                        .child(format!("{pct}%")),
                                ),
                        )
                        .child(
                            div()
                                .h(px(3.))
                                .w_full()
                                .rounded_full()
                                .bg(rgb(SURFACE_2))
                                .overflow_hidden()
                                .child(
                                    div()
                                        .h_full()
                                        .w(relative(frac.max(0.04)))
                                        .rounded_full()
                                        .bg(rgb(accent())),
                                ),
                        ),
                )
            }
            updater::UpdateStatus::Installing { version } => Some(
                row()
                    .mx(px(12.))
                    .mb(px(8.))
                    .px(px(10.))
                    .py(px(8.))
                    .gap(px(8.))
                    .rounded(px(9.))
                    .bg(rgb(SURFACE))
                    .border_1()
                    .border_color(rgba((accent() << 8) | 96))
                    .child(glyph(0xe895).text_size(px(12.)).text_color(rgb(accent())))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(TEXT))
                            .child(format!("Installing v{version}…")),
                    ),
            ),
            _ => None,
        };

        col()
            .w(px(SIDEBAR_W))
            .flex_shrink_0()
            .h_full()
            .gap_0()
            .bg(rgb(SHELL))
            .border_r_1()
            .border_color(hairline())
            .child(col().p(px(10.)).gap(px(2.)).child(primary_nav).child(views_section))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(
                        div()
                            .id("sidebar-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.sidebar_scroll)
                            .px(px(10.))
                            .pr(px(14.))
                            .pb(px(10.))
                            .child(middle),
                    )
                    .child(self.v_scrollbar(0, self.sidebar_scroll.clone(), cx)),
            )
            .when_some(update_card, |c, card| c.child(card))
            // Bottom pinned Import + Storage meter
            .child(
                col()
                    .p(px(12.))
                    .gap(px(10.))
                    .border_t_1()
                    .border_color(hairline())
                    .child(
                        row()
                            .h(px(32.))
                            .px(px(10.))
                            .gap(px(8.))
                            .rounded(px(7.))
                            .bg(rgb(SURFACE))
                            .border_1()
                            .border_color(hairline())
                            .cursor_pointer()
                            .hover(|d| d.bg(rgb(SURFACE_2)).border_color(hairline_strong()))
                            .child(glyph(0xe8b5).text_size(px(14.)).text_color(rgb(accent())))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(TEXT))
                                    .child("Import clips"),
                            )
                            .child(fill())
                            .child(label("Drives & files"))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|u, _, _, cx| {
                                    u.import_open = true;
                                    u.refresh_import_sources();
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(
                        col()
                            .gap(px(5.))
                            .cursor_pointer()
                            .child(
                                row()
                                    .child(label("Rewind"))
                                    .child(fill())
                                    .child(
                                        div()
                                            .font_family("Consolas")
                                            .text_size(px(11.))
                                            .text_color(rgb(TEXT_2))
                                            .child(if used_gb < 1. {
                                                format!("{:.0} MB / {} GB", s.total_bytes as f64 / 1e6, s.cfg.gb)
                                            } else {
                                                format!("{used_gb:.1} / {} GB", s.cfg.gb)
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .h(px(3.))
                                    .w_full()
                                    .rounded_full()
                                    .bg(rgb(SURFACE_2))
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .h_full()
                                            .w(relative(fill_ratio))
                                            .rounded_full()
                                            .bg(rgb(accent())),
                                    ),
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|u, _, _, cx| {
                                    u.reset(2);
                                    u.section = 3;
                                    cx.notify();
                                }),
                            ),
                    ),
            )
    }

    // -------------------------------------------------------------------------
    // Import Clips Modal Sheet (Drives, Medal, Any Folder, Individual Files)
    // -------------------------------------------------------------------------
    fn import_sheet(&self, s: &State, cx: &mut Context<Self>) -> Div {
        let sources = self.import_sources.lock().unwrap().clone();
        let all_roots: Vec<PathBuf> = sources.iter().map(|src| src.path.clone()).collect();
        let mut source_rows = col().gap(px(6.));
        if sources.is_empty() {
            source_rows = source_rows.child(
                row()
                    .p(px(12.))
                    .rounded(px(8.))
                    .bg(rgb(CANVAS))
                    .border_1()
                    .border_color(hairline())
                    .child(label(
                        "Scanning drives… or pick any folder or video files below.",
                    )),
            );
        } else {
            for src in sources {
                let path = src.path.clone();
                let icon_code = match src.kind {
                    import::SourceKind::Drive => 0xeda2,
                    import::SourceKind::Medal => 0xe8b7,
                    import::SourceKind::Folder => 0xe8b7,
                };
                let count_label = if src.count >= 5000 {
                    "5000+ clips".into()
                } else {
                    format!("{} clips", src.count)
                };
                source_rows = source_rows.child(
                    row()
                        .px(px(12.))
                        .py(px(9.))
                        .rounded(px(8.))
                        .bg(rgb(CANVAS))
                        .border_1()
                        .border_color(hairline())
                        .child(
                            div()
                                .size(px(30.))
                                .rounded(px(7.))
                                .bg(if src.kind == import::SourceKind::Drive {
                                    rgba(0x38bdf824)
                                } else {
                                    soft(24)
                                })
                                .text_color(rgb(if src.kind == import::SourceKind::Drive {
                                    0x38bdf8
                                } else {
                                    accent()
                                }))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(glyph(icon_code).text_size(px(14.))),
                        )
                        .child(
                            col()
                                .gap(px(2.))
                                .flex_1()
                                .min_w_0()
                                .child(
                                    row()
                                        .gap(px(8.))
                                        .child(
                                            div()
                                                .text_size(px(13.))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(TEXT))
                                                .child(src.label),
                                        )
                                        .child(
                                            div()
                                                .font_family("Consolas")
                                                .text_size(px(11.))
                                                .text_color(rgb(accent()))
                                                .child(count_label),
                                        ),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(11.5))
                                        .text_color(rgb(DIM))
                                        .child(if src.kind == import::SourceKind::Drive {
                                            format!(
                                                "{} · Scans all clip folders (skips Steam/Windows/Programs)",
                                                src.path.display()
                                            )
                                        } else {
                                            src.path.display().to_string()
                                        }),
                                ),
                        )
                        .child(tonal_btn(
                            "Import",
                            true,
                            move |u| {
                                u.import_open = false;
                                u.reset(1);
                                import::import_paths(u.data.clone(), vec![path.clone()]);
                            },
                            cx,
                        )),
                );
            }
        }

        let browse_card = |icon: u32,
                           title_str: &'static str,
                           desc: &'static str,
                           f: Box<dyn Fn(&mut Studio)>,
                           cx: &mut Context<Self>| {
            col()
                .flex_1()
                .min_w_0()
                .p(px(14.))
                .gap(px(5.))
                .rounded(px(9.))
                .bg(rgb(SURFACE))
                .border_1()
                .border_color(hairline())
                .cursor_pointer()
                .hover(|d| d.bg(rgb(SURFACE_2)).border_color(hairline_strong()))
                .child(glyph(icon).text_size(px(18.)).text_color(rgb(TEXT)))
                .child(
                    div()
                        .text_size(px(13.5))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(TEXT))
                        .child(title_str),
                )
                .child(label(desc))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |u, _, _, cx| {
                        u.import_open = false;
                        f(u);
                        cx.notify();
                    }),
                )
        };

        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000099))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|u, _, _, cx| {
                    u.import_open = false;
                    cx.notify();
                }),
            )
            .child(
                col()
                    .w(px(580.))
                    .gap(px(16.))
                    .p(px(22.))
                    .rounded(px(14.))
                    .bg(rgb(ELEVATED))
                    .border_1()
                    .border_color(hairline_strong())
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        row()
                            .child(
                                col()
                                    .gap(px(3.))
                                    .flex_1()
                                    .child(
                                        div()
                                            .text_size(px(16.))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(TEXT))
                                            .child("Import clips"),
                                    )
                                    .child(label(
                                        "Import from entire drives, Medal, ShadowPlay, OBS, or any folder — linked in place.",
                                    )),
                            )
                            .child(
                                div()
                                    .size(px(28.))
                                    .rounded(px(6.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .text_color(rgb(DIM))
                                    .hover(|d| d.bg(hover_fill()).text_color(rgb(TEXT)))
                                    .child(glyph(0xe8bb).text_size(px(11.)))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|u, _, _, cx| {
                                            u.import_open = false;
                                            cx.notify();
                                        }),
                                    ),
                            ),
                    )
                    .child(
                        col()
                            .gap(px(8.))
                            .child(
                                row()
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(rgb(TEXT_2))
                                            .child("Detected drives & clip libraries"),
                                    )
                                    .child(fill())
                                    .when(all_roots.len() > 1, |r| {
                                        let roots = all_roots.clone();
                                        r.child(tonal_btn(
                                            "Import all detected",
                                            true,
                                            move |u| {
                                                u.import_open = false;
                                                u.reset(1);
                                                import::import_paths(
                                                    u.data.clone(),
                                                    roots.clone(),
                                                );
                                            },
                                            cx,
                                        ))
                                    })
                                    .child(ghost_btn(
                                        "Rescan",
                                        false,
                                        |u| u.refresh_import_sources(),
                                        cx,
                                    )),
                            )
                            .child(
                                div()
                                    .id("import-sources-scroll")
                                    .max_h(px(250.))
                                    .overflow_y_scroll()
                                    .child(source_rows),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .w_full()
                            .gap(px(10.))
                            .child(browse_card(
                                0xe8b7,
                                "Choose folder or drive…",
                                "Scan an entire HDD or folder for video clips",
                                Box::new(|u| u.open_import_folder()),
                                cx,
                            ))
                            .child(browse_card(
                                0xe714,
                                "Choose video files…",
                                "Pick MP4, MKV, MOV, WebM, AVI, or FLV clips",
                                Box::new(|u| u.open_import_files()),
                                cx,
                            )),
                    )
                    .when(s.importing > 0, |c| {
                        let ratio = if s.import_total > 0 {
                            (s.import_done as f32 / s.import_total as f32).clamp(0.03, 1.0)
                        } else {
                            0.1
                        };
                        c.child(
                            col()
                                .gap(px(6.))
                                .child(
                                    row()
                                        .child(label(if s.import_total > 0 {
                                            format!(
                                                "Importing {} / {} clips…",
                                                s.import_done, s.import_total
                                            )
                                        } else {
                                            "Scanning folders for clips…".into()
                                        }))
                                        .child(fill())
                                        .child(ghost_btn(
                                            "Stop",
                                            false,
                                            |_| import::cancel_import(),
                                            cx,
                                        )),
                                )
                                .child(
                                    div()
                                        .h(px(4.))
                                        .w_full()
                                        .rounded_full()
                                        .bg(rgb(CANVAS))
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .h_full()
                                                .w(relative(ratio))
                                                .rounded_full()
                                                .bg(rgb(accent())),
                                        ),
                                ),
                        )
                    })
                    .child(
                        row()
                            .pt(px(4.))
                            .border_t_1()
                            .border_color(hairline())
                            .child(label(
                                "Tip: Drag and drop any drive, folder, or video files straight onto Lena.",
                            )),
                    ),
            )
    }

    // -------------------------------------------------------------------------
    // Command Palette (0ms instant — per Emil Kowalski keyboard rule)
    // -------------------------------------------------------------------------
    fn palette(&self, cx: &mut Context<Self>) -> Div {
        let mut results = col().p(px(6.)).gap(px(2.));
        let matches = Self::matched(&self.command_text);
        if matches.is_empty() {
            results = results.child(label("No matching commands").p(px(14.)));
        }
        for (j, i) in matches.into_iter().enumerate() {
            let selected = self.cursor == j;
            results = results.child(
                row()
                    .h(px(40.))
                    .px(px(10.))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .gap(px(10.))
                    .when(selected, |x| x.bg(active_fill()))
                    .hover(|x| x.bg(hover_fill()))
                    .child(action_icon(i))
                    .child(
                        div()
                            .text_size(px(13.5))
                            .text_color(rgb(if selected { TEXT } else { TEXT_2 }))
                            .child(ACTIONS[i].0),
                    )
                    .child(fill())
                    .when(selected, |x| x.child(keycap("Enter")))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |u, _, _, cx| {
                            u.execute(i);
                            cx.notify();
                        }),
                    ),
            );
        }
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .justify_center()
            .items_start()
            .pt(px(88.))
            .bg(rgba(0x00000090))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|u, _, _, cx| {
                    u.commands = false;
                    cx.notify();
                }),
            )
            .child(
                col()
                    .gap_0()
                    .w(px(540.))
                    .bg(rgb(ELEVATED))
                    .border_1()
                    .border_color(hairline_strong())
                    .rounded(px(12.))
                    .shadow_lg()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        row()
                            .h(px(50.))
                            .px(px(16.))
                            .gap(px(10.))
                            .border_b_1()
                            .border_color(hairline())
                            .child(glyph(0xe721).text_size(px(14.)).text_color(rgb(DIM)))
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(15.))
                                    .text_color(rgb(if self.command_text.is_empty() {
                                        DIM
                                    } else {
                                        TEXT
                                    }))
                                    .child(if self.command_text.is_empty() {
                                        "Type a command…".to_owned()
                                    } else {
                                        format!("{}│", self.command_text)
                                    }),
                            )
                            .child(keycap("Esc")),
                    )
                    .child(results)
                    .child(
                        row()
                            .px(px(14.))
                            .h(px(36.))
                            .border_t_1()
                            .border_color(hairline())
                            .child(label("lena"))
                            .child(fill())
                            .child(keycap("↑"))
                            .child(keycap("↓"))
                            .child(label("Navigate")),
                    ),
            )
    }

    // -------------------------------------------------------------------------
    // Welcome / Empty Library
    // -------------------------------------------------------------------------
    fn welcome(&self, s: &State, cx: &mut Context<Self>) -> Div {
        let mut actions = row().justify_center().gap(px(10.));
        if s.cfg.enabled {
            actions = actions.child(primary_btn("Open Rewind", 0xe81c, |u| u.reset(0), cx));
        } else {
            actions = actions.child(primary_btn(
                "Start recording",
                0xe7c8,
                |u| u.change(|c| c.enabled = true),
                cx,
            ));
        }
        actions = actions.child(tonal_btn(
            "Import clips from drive",
            false,
            |u| {
                u.import_open = true;
                u.refresh_import_sources();
            },
            cx,
        ));

        let key = s
            .cfg
            .keys
            .first()
            .map(|(k, n)| {
                format!(
                    "Press {} while playing to save the last {} seconds, or import your existing clips.",
                    key_name(*k),
                    n
                )
            })
            .unwrap_or_else(|| "Select a moment in Rewind or import existing video clips.".into());

        let phase = if self.prefs.quiet {
            1.
        } else {
            1. - (1. - (self.entered.elapsed().as_secs_f32() / 0.45).min(1.)).powi(4)
        };

        let mut quick = col()
            .w(px(460.))
            .gap_0()
            .rounded(px(10.))
            .bg(rgb(SURFACE))
            .border_1()
            .border_color(hairline())
            .overflow_hidden();

        for (idx, (action_i, detail)) in [
            (2, "Scan Medal folders or browse drive"),
            (1, "Scrub desktop history"),
            (6, "Configure hotkeys and privacy"),
            (5, "Tune resolution, fps, and storage"),
        ]
        .into_iter()
        .enumerate()
        {
            quick = quick.child(
                row()
                    .h(px(44.))
                    .px(px(12.))
                    .gap(px(10.))
                    .when(idx > 0, |r| r.border_t_1().border_color(hairline()))
                    .cursor_pointer()
                    .hover(|d| d.bg(hover_fill()))
                    .child(action_icon(action_i))
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(TEXT))
                            .child(ACTIONS[action_i].0),
                    )
                    .child(fill())
                    .child(label(detail))
                    .child(glyph(0xe76c).text_size(px(10.)).text_color(rgb(MUTED)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |u, _, _, cx| {
                            u.execute(action_i);
                            cx.notify();
                        }),
                    ),
            );
        }

        col()
            .size_full()
            .items_center()
            .justify_center()
            .gap(px(14.))
            .p(px(28.))
            .child(welcome_logo(phase))
            .child(
                div()
                    .text_size(px(24.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(TEXT))
                    .child(if s.cfg.enabled {
                        "Ready for your first clip"
                    } else {
                        "Save the moment after it happens"
                    }),
            )
            .child(muted(key))
            .child(div().pt(px(4.)).child(actions))
            .child(div().pt(px(12.)).child(quick))
    }

    // -------------------------------------------------------------------------
    // Library — Cinema Contact-Sheet Grid (Zero Card Bloat)
    // -------------------------------------------------------------------------
    fn library(&self, viewport: f32, s: &State, cx: &mut Context<Self>) -> Div {
        let has_filters = self.stars
            || self.only_imported
            || !self.filter.is_empty()
            || !self.collection.is_empty()
            || !self.query.is_empty();

        if s.clips.is_empty() && !self.search && !has_filters && s.importing == 0 {
            return self.welcome(s, cx);
        }

        let mut clips = s
            .clips
            .iter()
            .filter(|p| {
                let name = self.display_name(p);
                (self.collection.is_empty()
                    || self
                        .prefs
                        .collections
                        .get(&self.collection)
                        .is_some_and(|g| g.contains(&p.path)))
                    && (!self.stars || self.prefs.stars.contains(&p.path))
                    && (!self.only_imported || p.imported)
                    && (self.filter.is_empty() || p.app == self.filter)
                    && (self.query.is_empty()
                        || format!("{} {} {}", p.app, name, clock(p.start))
                            .to_lowercase()
                            .contains(&self.query.to_lowercase()))
            })
            .collect::<Vec<_>>();

        clips.sort_by_key(|p| match self.prefs.sort {
            1 => p.start,
            2 => p.start - p.end,
            3 => -(p.bytes as i64),
            _ => -p.start,
        });

        let count = clips.len();
        let level = self
            .prefs
            .tile
            .unwrap_or(if self.prefs.small { 0 } else { 1 });
        let content_w = (viewport - SIDEBAR_W - 48.).max(320.);
        let width = tile_size(content_w, level);
        let thumb_h = (width * 0.5625).round();

        let view_title = if !self.collection.is_empty() {
            self.collection.clone()
        } else if !self.filter.is_empty() {
            self.filter.clone()
        } else if self.stars {
            "Favorites".into()
        } else if self.only_imported {
            "Imported".into()
        } else {
            "All clips".into()
        };

        // Single clean compact toolbar row
        let toolbar = row()
            .h(px(52.))
            .px(px(24.))
            .flex_shrink_0()
            .gap(px(10.))
            .border_b_1()
            .border_color(hairline())
            .child(
                row()
                    .gap(px(8.))
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(TEXT))
                            .child(view_title),
                    )
                    .child(
                        div()
                            .font_family("Consolas")
                            .text_size(px(12.))
                            .text_color(rgb(DIM))
                            .child(count.to_string()),
                    )
                    .when(has_filters, |r| {
                        r.child(ghost_btn(
                            "Reset",
                            false,
                            |u| u.clear_library_filters(),
                            cx,
                        ))
                    }),
            )
            .child(fill())
            // Recessed search well
            .child(
                row()
                    .w(px(228.))
                    .h(px(30.))
                    .px(px(10.))
                    .gap(px(7.))
                    .rounded(px(7.))
                    .bg(rgb(CANVAS))
                    .border_1()
                    .border_color(if self.search {
                        soft(0xb0)
                    } else {
                        hairline()
                    })
                    .cursor_text()
                    .child(glyph(0xe721).text_size(px(12.)).text_color(rgb(DIM)))
                    .child(
                        div()
                            .flex_1()
                            .truncate()
                            .text_size(px(12.5))
                            .text_color(rgb(if self.query.is_empty() && !self.search {
                                MUTED
                            } else {
                                TEXT
                            }))
                            .child(if self.search {
                                format!("{}│", self.query)
                            } else if self.query.is_empty() {
                                "Filter clips…".into()
                            } else {
                                self.query.clone()
                            }),
                    )
                    .when(!self.query.is_empty(), |r| {
                        r.child(
                            div()
                                .cursor_pointer()
                                .text_color(rgb(DIM))
                                .hover(|d| d.text_color(rgb(TEXT)))
                                .child(glyph(0xe8bb).text_size(px(9.)))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|u, _, _, cx| {
                                        u.query.clear();
                                        u.search = false;
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        )
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|u, _, _, cx| {
                            u.search = true;
                            u.creating = false;
                            u.edit = None;
                            u.confirm_delete = None;
                            cx.notify();
                        }),
                    ),
            )
            // Sort cycle button
            .child(ghost_btn(
                ["Newest", "Oldest", "Longest", "Largest"][self.prefs.sort.min(3)],
                false,
                |u| {
                    u.prefs.sort = (u.prefs.sort + 1) % 4;
                    u.prefs.save();
                },
                cx,
            ))
            // Recessed S/M/L density segmented control
            .child(
                row()
                    .gap(px(2.))
                    .bg(rgb(CANVAS))
                    .border_1()
                    .border_color(hairline())
                    .p(px(2.))
                    .rounded(px(7.))
                    .children((0..3).map(|n| {
                        seg_item(
                            ["S", "M", "L"][n],
                            level == n,
                            move |u| {
                                u.prefs.tile = Some(n);
                                u.prefs.save();
                            },
                            cx,
                        )
                        .h(px(24.))
                        .px(px(8.))
                    })),
            )
            // Multi-select toggle
            .child(ghost_btn(
                if self.selecting { "Done" } else { "Select" },
                self.selecting,
                |u| {
                    u.selecting = !u.selecting;
                    u.menu = None;
                    u.confirm_delete = None;
                    u.creating = false;
                    u.edit = None;
                    u.checked.clear();
                },
                cx,
            ))
            // Import trigger
            .child(
                row()
                    .h(px(30.))
                    .px(px(11.))
                    .gap(px(6.))
                    .rounded(px(7.))
                    .bg(rgb(SURFACE))
                    .border_1()
                    .border_color(hairline())
                    .cursor_pointer()
                    .text_size(px(12.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(TEXT))
                    .hover(|d| d.bg(rgb(SURFACE_2)).border_color(hairline_strong()))
                    .child(glyph(0xe8b5).text_size(px(13.)).text_color(rgb(accent())))
                    .child("Import")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|u, _, _, cx| {
                            u.import_open = true;
                            u.refresh_import_sources();
                            cx.notify();
                        }),
                    ),
            )
            // Open folder icon button
            .child(
                div()
                    .size(px(30.))
                    .rounded(px(7.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .text_color(rgb(TEXT_2))
                    .hover(|d| d.bg(hover_fill()).text_color(rgb(TEXT)))
                    .child(glyph(0xe8b7).text_size(px(14.)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|_, _, _, _| {
                            let _ = Command::new("explorer.exe")
                                .arg(std::env::current_dir().unwrap().join("Clips"))
                                .spawn();
                        }),
                    ),
            );

        let mut groups = col().gap(px(14.));
        let mut previous = String::new();
        let today = Local::now().date_naive();
        let mut grid = row().items_start().flex_wrap().gap(px(18.));

        for (grid_index, p) in clips.into_iter().enumerate() {
            let hover_path = p.path.clone();
            let path = p.path.clone();
            let part = p.clone();
            let fav = self.prefs.stars.contains(&path);
            let name = self.display_name(p);
            let edit_path = path.clone();
            let reveal_path = path.clone();
            let del_path = path.clone();
            let right_path = path.clone();
            let more_path = path.clone();
            let copy_path = path.clone();
            let copy_menu_path = path.clone();
            let menu_open = !self.selecting && self.menu.as_ref() == Some(&path);
            let confirming_del = self.confirm_delete.as_ref() == Some(&path);
            let active = self.scrubbing.as_ref().is_some_and(|x| x.0 == p.path);
            let checked = self.checked.contains(&p.path);
            let card_copied = self
                .copied
                .as_ref()
                .is_some_and(|(cp, at)| cp == &p.path && at.elapsed() < Duration::from_millis(1800));

            let group = if self.prefs.sort < 2 {
                calendar_group(p.start, today)
            } else {
                String::new()
            };
            if !group.is_empty() && group != previous {
                if !previous.is_empty() {
                    groups = groups.child(grid);
                    grid = row().items_start().flex_wrap().gap(px(18.));
                }
                let is_first = previous.is_empty();
                groups = groups.child(
                    div()
                        .when(!is_first, |d| d.pt(px(12.)))
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(TEXT_2))
                        .child(group.clone()),
                );
                previous = group;
            }

            let scrub_bounds = std::rc::Rc::new(std::cell::Cell::new((0f32, width.max(1.))));
            let scrub_measure = scrub_bounds.clone();
            let lane_part = Arc::new(p.clone());

            let scrub_overlay = div()
                .absolute()
                .left_0()
                .top_0()
                .w(px(width))
                .h(px(thumb_h))
                .child(
                    canvas(
                        |_, _, _| (),
                        move |b, _, win, _| {
                            scrub_measure.set((
                                f32::from(b.origin.x),
                                f32::from(b.size.width).max(1.),
                            ));
                            let h = f32::from(b.size.height);
                            let w = f32::from(b.size.width);
                            for (frac, alpha) in [(0.34f32, 0x22u32), (0.20, 0x42), (0.10, 0x64)] {
                                let sh = h * frac;
                                win.paint_quad(gpui::fill(
                                    Bounds::new(
                                        b.origin + point(px(0.), px(h - sh)),
                                        size(px(w), px(sh)),
                                    ),
                                    rgba(0x05060800 | alpha),
                                ));
                            }
                        },
                    )
                    .size_full(),
                )
                .on_mouse_move(cx.listener(move |u, e: &MouseMoveEvent, _, cx| {
                    let (ox, ow) = scrub_bounds.get();
                    let j = ((((f32::from(e.position.x) - ox) / ow).clamp(0., 0.999)) * 16.)
                        as usize;
                    if u.scrubbing
                        .as_ref()
                        .is_some_and(|x| x.0 == lane_part.path && x.1 == j)
                    {
                        return;
                    }
                    let mut s = u.data.lock().unwrap();
                    if !u.scrubbing.as_ref().is_some_and(|x| x.0 == lane_part.path) {
                        s.preview = None;
                    }
                    u.scrubbing = Some((lane_part.path.clone(), j));
                    media::preview(
                        &mut s,
                        u.data.clone(),
                        vec![lane_part.as_ref().clone()],
                        lane_part.start + (lane_part.end - lane_part.start) * j as i64 / 16,
                        !u.prefs.quiet && u.prefs.hover_play.unwrap_or(true),
                        [0; 4],
                        false,
                    );
                    cx.notify();
                }));

            let hover_part = p.clone();
            let thumb_path = p.thumb_path();

            // Clean borderless 16:9 cinema frame
            let frame = div()
                .id(("preview", grid_index))
                .relative()
                .w(px(width))
                .h(px(thumb_h))
                .rounded(px(10.))
                .overflow_hidden()
                .bg(rgb(CANVAS))
                .border_1()
                .border_color(if checked {
                    rgb(accent())
                } else if active {
                    hairline_strong()
                } else {
                    rgba(0xffffff14)
                })
                .cursor_pointer()
                .on_hover(cx.listener(move |u, over: &bool, _, cx| {
                    if *over && u.scrubbing.is_none() {
                        let mut s = u.data.lock().unwrap();
                        s.preview = None;
                        u.scrubbing = Some((hover_path.clone(), 0));
                        media::preview(
                            &mut s,
                            u.data.clone(),
                            vec![hover_part.clone()],
                            hover_part.start,
                            !u.prefs.quiet && u.prefs.hover_play.unwrap_or(true),
                            [0; 4],
                            false,
                        );
                        cx.notify();
                    } else if !over
                        && u.scrubbing.as_ref().is_some_and(|x| x.0 == hover_path)
                    {
                        let mut s = u.data.lock().unwrap();
                        s.generation += 1;
                        s.preview = None;
                        u.scrubbing = None;
                        cx.notify();
                    }
                }))
                .when(p.has_thumb(), |d| {
                    d.child(crate::thumbs::thumb(thumb_path, crate::thumbs::Fit::Cover, 10.))
                })
                .when(!p.has_thumb(), |d| {
                    d.child(
                        div()
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(rgb(0x131120))
                            .child(glyph(0xe714).text_size(px(22.)).text_color(rgb(MUTED))),
                    )
                })
                .when(active, |d| {
                    let mut d = d;
                    if let Some(pic) = s.preview.clone() {
                        d = d.child(
                            img(pic)
                                .absolute()
                                .top_0()
                                .left_0()
                                .size_full()
                                .object_fit(ObjectFit::Cover),
                        );
                    }
                    d.child(
                        div()
                            .absolute()
                            .bottom_0()
                            .left_0()
                            .w(relative(
                                (s.pos - p.start).clamp(0, (p.end - p.start).max(1)) as f32
                                    / (p.end - p.start).max(1) as f32,
                            ))
                            .h(px(2.5))
                            .bg(rgb(accent())),
                    )
                })
                .child(scrub_overlay)
                // Top-left minimal game badge
                .child(
                    row()
                        .absolute()
                        .top(px(8.))
                        .left(px(8.))
                        .gap(px(6.))
                        .px(px(8.))
                        .py(px(3.))
                        .rounded(px(6.))
                        .bg(rgba(0x090a0cc8))
                        .child(
                            div()
                                .size(px(6.))
                                .rounded_full()
                                .bg(rgb(session_color(&p.app))),
                        )
                        .child(
                            div()
                                .text_size(px(11.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(0xe8ebf0))
                                .max_w(px((width - 116.).max(60.)))
                                .truncate()
                                .child(p.app.clone()),
                        ),
                )
                // Top-right selection checkbox OR quiet hover quick actions (Copy + Star + More)
                .when(self.selecting, |d| {
                    d.child(
                        div()
                            .absolute()
                            .right(px(8.))
                            .top(px(8.))
                            .size(px(24.))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(if checked {
                                rgb(accent())
                            } else {
                                rgba(0x090a0cc8)
                            })
                            .border_1()
                            .border_color(if checked {
                                rgb(accent())
                            } else {
                                hairline_strong()
                            })
                            .text_color(rgb(if checked { CANVAS } else { TEXT }))
                            .child(glyph(if checked { 0xe73e } else { 0xe739 }).text_size(px(12.))),
                    )
                })
                .when(!self.selecting && (active || card_copied || menu_open || fav), |d| {
                    d.child(
                        row()
                            .absolute()
                            .top(px(8.))
                            .right(px(8.))
                            .gap(px(4.))
                            .when(active || card_copied, |r| {
                                r.child(
                                    row()
                                        .h(px(24.))
                                        .px(px(7.))
                                        .gap(px(4.))
                                        .rounded(px(6.))
                                        .bg(if card_copied {
                                            rgb(accent())
                                        } else {
                                            rgba(0x090a0cd6)
                                        })
                                        .text_color(rgb(if card_copied { CANVAS } else { TEXT }))
                                        .text_size(px(11.))
                                        .font_weight(FontWeight::MEDIUM)
                                        .cursor_pointer()
                                        .hover(|x| {
                                            x.bg(if card_copied {
                                                rgb(accent())
                                            } else {
                                                rgb(SURFACE_2)
                                            })
                                        })
                                        .child(
                                            glyph(if card_copied { 0xe73e } else { 0xe8c8 })
                                                .text_size(px(11.)),
                                        )
                                        .child(if card_copied { "Copied" } else { "Copy" })
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |u, _, _, cx| {
                                                cx.stop_propagation();
                                                u.copy_clip(&copy_path);
                                                cx.notify();
                                            }),
                                        ),
                                )
                            })
                            .when(active || fav, |r| {
                                let star_path = path.clone();
                                r.child(
                                    div()
                                        .size(px(24.))
                                        .rounded(px(6.))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .bg(rgba(0x090a0cd6))
                                        .text_color(rgb(if fav { 0xfbbf24 } else { TEXT_2 }))
                                        .cursor_pointer()
                                        .hover(|x| x.bg(rgb(SURFACE_2)).text_color(rgb(TEXT)))
                                        .child(
                                            glyph(if fav { 0xe735 } else { 0xe734 })
                                                .text_size(px(12.)),
                                        )
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |u, _, _, cx| {
                                                cx.stop_propagation();
                                                if fav {
                                                    u.prefs.stars.retain(|x| x != &star_path);
                                                } else {
                                                    u.prefs.stars.push(star_path.clone());
                                                }
                                                u.prefs.save();
                                                cx.notify();
                                            }),
                                        ),
                                )
                            })
                            .when(active || menu_open, |r| {
                                r.child(
                                    div()
                                        .size(px(24.))
                                        .rounded(px(6.))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .bg(if menu_open {
                                            rgb(SURFACE_2)
                                        } else {
                                            rgba(0x090a0cd6)
                                        })
                                        .text_color(rgb(TEXT))
                                        .cursor_pointer()
                                        .hover(|x| x.bg(rgb(SURFACE_2)))
                                        .child(glyph(0xe712).text_size(px(12.)))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |u, _, _, cx| {
                                                cx.stop_propagation();
                                                u.toggle_menu(&more_path);
                                                cx.notify();
                                            }),
                                        ),
                                )
                            }),
                    )
                })
                // Bottom-right crisp tabular duration badge
                .child(
                    div()
                        .absolute()
                        .bottom(px(8.))
                        .right(px(8.))
                        .rounded(px(5.))
                        .px(px(6.))
                        .py(px(2.))
                        .bg(rgba(0x090a0cd8))
                        .font_family("Consolas")
                        .text_size(px(11.))
                        .text_color(rgb(TEXT))
                        .child(if active {
                            format!(
                                "{} / {}",
                                video_time(s.pos - p.start),
                                video_time(p.end - p.start)
                            )
                        } else {
                            video_time(p.end - p.start)
                        }),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |u, _, _, cx| {
                        if u.selecting {
                            u.check(part.path.clone());
                            cx.notify();
                            return;
                        }
                        u.reset(0);
                        u.selected = Some(part.clone());
                        u.a = part.start;
                        u.b = part.end;
                        u.seek(part.start, true);
                        cx.notify();
                    }),
                );

            // Minimal 2-line caption beneath frame (zero card chrome!)
            let quick_edit_path = path.clone();
            let quick_edit_name = name.clone();
            let caption = col()
                .pt(px(8.))
                .px(px(2.))
                .gap(px(2.))
                .child(
                    row()
                        .gap(px(6.))
                        .child(
                            div()
                                .flex_1()
                                .truncate()
                                .cursor_pointer()
                                .text_size(px(13.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(TEXT))
                                .hover(|d| d.text_color(rgb(accent())))
                                .child(name.clone())
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |u, _, _, cx| {
                                        u.edit = Some(quick_edit_path.clone());
                                        u.menu = None;
                                        u.draft = quick_edit_name.clone();
                                        u.search = false;
                                        u.creating = false;
                                        cx.notify();
                                    }),
                                ),
                        )
                        .when(p.imported, |r| {
                            r.child(
                                div()
                                    .px(px(5.))
                                    .py(px(1.))
                                    .rounded(px(4.))
                                    .bg(rgb(SURFACE))
                                    .text_size(px(10.))
                                    .text_color(rgb(DIM))
                                    .child("Imported"),
                            )
                        }),
                )
                .child(
                    row()
                        .gap(px(6.))
                        .child(label(Local.timestamp_millis_opt(p.start).unwrap()
                            .format("%d %b, %H:%M").to_string()))
                        .child(fill())
                        .child(label(format!("{:.1} MB", p.bytes as f64 / 1e6)))
                        .when(!p.imported, |r| r.child(
                            div().font_weight(FontWeight::MEDIUM).text_size(px(11.))
                                .text_color(rgb(TEXT_2))
                                .child(if p.path.extension().is_some_and(|e| e == "mp4") { "MP4" } else { "MKV" })
                        )),
                )
                .when(menu_open, |c| {
                    let del_label = if confirming_del {
                        "Confirm?"
                    } else if p.imported {
                        "Remove"
                    } else {
                        "Delete"
                    };
                    c.child(
                        row()
                            .mt(px(6.))
                            .p(px(4.))
                            .gap(px(4.))
                            .rounded(px(8.))
                            .bg(rgb(ELEVATED))
                            .border_1()
                            .border_color(hairline_strong())
                            .child(
                                ghost_btn(
                                    "Rename",
                                    false,
                                    move |u| {
                                        u.edit = Some(edit_path.clone());
                                        u.menu = None;
                                        u.draft = name.clone();
                                        u.search = false;
                                    },
                                    cx,
                                )
                                .h(px(26.))
                                .px(px(8.)),
                            )
                            .child(
                                ghost_btn(
                                    "Copy",
                                    false,
                                    move |u| {
                                        u.menu = None;
                                        u.copy_clip(&copy_menu_path);
                                    },
                                    cx,
                                )
                                .h(px(26.))
                                .px(px(8.)),
                            )
                            .child(
                                ghost_btn(
                                    "Reveal",
                                    false,
                                    move |u| {
                                        u.menu = None;
                                        if let Ok(abs) = std::path::absolute(&reveal_path) {
                                            let _ = Command::new("explorer.exe")
                                                .arg(format!("/select,{}", abs.display()))
                                                .spawn();
                                        }
                                    },
                                    cx,
                                )
                                .h(px(26.))
                                .px(px(8.)),
                            )
                            .child(fill())
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .h(px(26.))
                                    .px(px(8.))
                                    .rounded(px(6.))
                                    .text_size(px(12.))
                                    .cursor_pointer()
                                    .bg(if confirming_del {
                                        rgba(0xf43f5e36)
                                    } else {
                                        rgba(0x00000000)
                                    })
                                    .text_color(rgb(if confirming_del { 0xfda4af } else { DIM }))
                                    .hover(|x| x.bg(rgba(0xf43f5e24)).text_color(rgb(0xfda4af)))
                                    .child(del_label)
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |u, _, _, cx| {
                                            if u.confirm_delete.as_ref() == Some(&del_path) {
                                                u.delete_clip(del_path.clone());
                                            } else {
                                                u.confirm_delete = Some(del_path.clone());
                                            }
                                            cx.notify();
                                        }),
                                    ),
                            ),
                    )
                });

            grid = grid.child(
                col()
                    .w(px(width))
                    .gap_0()
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |u, _, _, cx| {
                            if !u.selecting {
                                u.toggle_menu(&right_path);
                                cx.notify();
                            }
                        }),
                    )
                    .child(frame)
                    .child(caption),
            );
        }
        groups = groups.child(grid);

        let mut content = col().p(px(24.)).gap(px(16.));

        if s.importing > 0 {
            let ratio = if s.import_total > 0 {
                (s.import_done as f32 / s.import_total as f32).clamp(0.03, 1.0)
            } else {
                0.1
            };
            content = content.child(
                col()
                    .p(px(12.))
                    .gap(px(6.))
                    .rounded(px(9.))
                    .bg(rgb(SURFACE))
                    .border_1()
                    .border_color(hairline())
                    .child(
                        row()
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(TEXT))
                                    .child(if !s.notice.is_empty() {
                                        s.notice.clone()
                                    } else if s.import_total > 0 {
                                        format!(
                                            "Importing clips ({} / {})…",
                                            s.import_done, s.import_total
                                        )
                                    } else {
                                        "Scanning folders for clips…".into()
                                    }),
                            )
                            .child(fill())
                            .child(label("Clips are playable immediately"))
                            .child(ghost_btn(
                                "Stop",
                                false,
                                |_| import::cancel_import(),
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .h(px(3.))
                            .w_full()
                            .rounded_full()
                            .bg(rgb(CANVAS))
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(ratio))
                                    .rounded_full()
                                    .bg(rgb(accent())),
                            ),
                    ),
            );
        }

        if self.edit.is_some() {
            content = content.child(
                row()
                    .p(px(10.))
                    .rounded(px(9.))
                    .bg(rgb(SURFACE))
                    .border_1()
                    .border_color(hairline_strong())
                    .child(muted("Rename clip"))
                    .child(
                        div()
                            .flex_1()
                            .px(px(10.))
                            .py(px(5.))
                            .rounded(px(6.))
                            .bg(rgb(CANVAS))
                            .border_1()
                            .border_color(soft(0x99))
                            .truncate()
                            .text_color(rgb(TEXT))
                            .child(format!("{}│", self.draft)),
                    )
                    .child(ghost_btn("Reset", false, |u| u.reset_clip_title(), cx))
                    .child(ghost_btn("Cancel", false, |u| u.edit = None, cx))
                    .child(tonal_btn("Save", true, |u| u.finish_text(), cx)),
            );
        }

        if self.selecting {
            let mut bar = row()
                .p(px(10.))
                .rounded(px(9.))
                .bg(rgb(SURFACE))
                .border_1()
                .border_color(hairline_strong())
                .child(
                    div()
                        .text_size(px(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(TEXT))
                        .child(format!("{} selected", self.checked.len())),
                )
                .child(fill());
            if !self.checked.is_empty() {
                bar = bar
                    .child(ghost_btn(
                        "Favorite",
                        false,
                        |u| {
                            for p in &u.checked {
                                if !u.prefs.stars.contains(p) {
                                    u.prefs.stars.push(p.clone());
                                }
                            }
                            u.prefs.save();
                        },
                        cx,
                    ))
                    .child(tonal_btn(
                        "Add to collection",
                        true,
                        |u| {
                            u.search = false;
                            u.edit = None;
                            u.draft.clear();
                            u.creating = true;
                        },
                        cx,
                    ));
                if !self.collection.is_empty() {
                    bar = bar.child(ghost_btn(
                        "Remove from collection",
                        false,
                        |u| {
                            if let Some(group) = u.prefs.collections.get_mut(&u.collection) {
                                group.retain(|p| !u.checked.contains(p));
                                if group.is_empty() {
                                    u.prefs.collections.remove(&u.collection);
                                    u.collection.clear();
                                }
                            }
                            u.checked.clear();
                            u.prefs.save();
                        },
                        cx,
                    ));
                }
            }
            content = content.child(bar);
            if self.creating {
                content = content.child(
                    row()
                        .p(px(10.))
                        .rounded(px(9.))
                        .bg(rgb(SURFACE))
                        .border_1()
                        .border_color(hairline_strong())
                        .child(muted("Collection name"))
                        .child(
                            div()
                                .flex_1()
                                .px(px(10.))
                                .py(px(5.))
                                .rounded(px(6.))
                                .bg(rgb(CANVAS))
                                .border_1()
                                .border_color(soft(0x99))
                                .child(format!("{}│", self.draft)),
                        )
                        .child(ghost_btn("Cancel", false, |u| u.creating = false, cx))
                        .child(tonal_btn("Save", true, |u| u.finish_text(), cx)),
                );
            }
        }

        if count == 0 {
            content = content.child(
                col()
                    .py(px(48.))
                    .items_center()
                    .gap(px(8.))
                    .child(heading("No matching clips"))
                    .child(label("Try clearing your search or game filter, or import clips from your drive."))
                    .child(
                        row()
                            .pt(px(6.))
                            .child(tonal_btn("Clear filters", false, |u| u.clear_library_filters(), cx))
                            .child(tonal_btn(
                                "Import clips",
                                true,
                                |u| {
                                    u.import_open = true;
                                    u.refresh_import_sources();
                                },
                                cx,
                            )),
                    ),
            );
        } else {
            content = content.child(groups);
        }

        col()
            .size_full()
            .gap_0()
            .child(toolbar)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(
                        div()
                            .id("library-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.lib_scroll)
                            .pr(px(10.))
                            .child(content),
                    )
                    .child(self.v_scrollbar(1, self.lib_scroll.clone(), cx)),
            )
    }

    // -------------------------------------------------------------------------
    // Settings — Clean Linear-Style Editorial Layout (Zero Nested Card Soup)
    // -------------------------------------------------------------------------
    fn settings(&self, s: &State, cx: &mut Context<Self>) -> Div {
        let cfg = &s.cfg;

        let setting_row = |name: &'static str, detail: &'static str, control: Div| {
            row()
                .py(px(12.))
                .gap(px(16.))
                .border_b_1()
                .border_color(hairline())
                .child(
                    col()
                        .gap(px(2.))
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(13.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(TEXT))
                                .child(name),
                        )
                        .when(!detail.is_empty(), |c| c.child(label(detail))),
                )
                .child(control)
        };

        let seg_track = || {
            row()
                .gap(px(2.))
                .bg(rgb(CANVAS))
                .border_1()
                .border_color(hairline())
                .p(px(2.))
                .rounded(px(8.))
        };

        // Top section tabs
        let mut tabbar = row()
            .h(px(48.))
            .px(px(28.))
            .flex_shrink_0()
            .gap(px(4.))
            .border_b_1()
            .border_color(hairline());

        for (i, name) in [
            "Recording",
            "Audio",
            "Shortcuts & privacy",
            "Appearance",
            "Import & storage",
            "Updates",
        ]
        .into_iter()
        .enumerate()
        {
            let active = self.section == i;
            tabbar = tabbar.child(
                div()
                    .h(px(30.))
                    .px(px(12.))
                    .rounded(px(7.))
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .text_size(px(13.))
                    .font_weight(if active {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::NORMAL
                    })
                    .when(active, |d| d.bg(active_fill()).text_color(rgb(TEXT)))
                    .when(!active, |d| {
                        d.text_color(rgb(TEXT_2))
                            .hover(|h| h.bg(hover_fill()).text_color(rgb(TEXT)))
                    })
                    .child(name)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |u, _, _, cx| {
                            if u.section != i {
                                u.remember();
                                u.section = i;
                                u.confirm_clear_rewind = false;
                                u.confirm_clear_imported = false;
                                if i == 1 {
                                    u.refresh_audio_devices();
                                } else if i == 4 {
                                    u.refresh_import_sources();
                                }
                            }
                            cx.notify();
                        }),
                    ),
            );
        }

        let body = match self.section {
            // 1: Audio & Microphone
            1 => {
                let mics = self.mics.lock().unwrap().clone();
                let outputs = self.outputs.lock().unwrap().clone();
                let default_mic_name = mics
                    .iter()
                    .find(|d| d.default)
                    .map(|d| d.name.clone())
                    .unwrap_or_else(|| "Windows default".into());
                let default_out_name = outputs
                    .iter()
                    .find(|d| d.default)
                    .map(|d| d.name.clone())
                    .unwrap_or_else(|| "Windows default".into());

                // Live 4-channel level meters so users can test mic + track routing in real time
                let mut meters = row().gap(px(10.)).py(px(10.));
                let track_specs = [
                    ("Desktop", 0x60a5fa_u32, cfg.track_desktop),
                    ("Discord", 0xf87171_u32, cfg.track_discord),
                    ("Spotify", 0x34d399_u32, cfg.track_spotify),
                    ("Mic", 0xfbbf24_u32, cfg.mic),
                ];
                for (i, (tname, tcolor, enabled)) in track_specs.into_iter().enumerate() {
                    let level = if enabled && cfg.enabled {
                        s.peaks[i].clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    meters = meters.child(
                        col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(5.))
                            .p(px(10.))
                            .rounded(px(8.))
                            .bg(rgb(SURFACE))
                            .border_1()
                            .border_color(hairline())
                            .child(
                                row()
                                    .gap(px(6.))
                                    .child(
                                        div()
                                            .size(px(7.))
                                            .rounded_full()
                                            .bg(rgb(if enabled { tcolor } else { MUTED })),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(rgb(if enabled { TEXT } else { DIM }))
                                            .child(tname),
                                    )
                                    .child(fill())
                                    .child(
                                        div()
                                            .font_family("Consolas")
                                            .text_size(px(10.5))
                                            .text_color(rgb(DIM))
                                            .child(if !enabled {
                                                "Off".into()
                                            } else if !cfg.enabled {
                                                "Paused".into()
                                            } else {
                                                format!("{}%", (level * 100.).round() as u32)
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .h(px(4.))
                                    .w_full()
                                    .rounded_full()
                                    .bg(rgb(CANVAS))
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .h_full()
                                            .w(relative(level.max(if enabled { 0.01 } else { 0.0 })))
                                            .rounded_full()
                                            .bg(rgb(tcolor)),
                                    ),
                            ),
                    );
                }

                // Microphone device selector rows
                let mut mic_list = col().gap(px(4.)).pt(px(4.));
                let mic_is_default = cfg.mic_device.is_empty();
                mic_list = mic_list.child(
                    row()
                        .px(px(12.))
                        .py(px(9.))
                        .rounded(px(8.))
                        .cursor_pointer()
                        .bg(if mic_is_default {
                            rgb(SURFACE_2)
                        } else {
                            rgb(SURFACE)
                        })
                        .border_1()
                        .border_color(if mic_is_default {
                            rgb(accent())
                        } else {
                            hairline()
                        })
                        .hover(|d| d.bg(rgb(SURFACE_2)))
                        .child(
                            div()
                                .size(px(7.))
                                .rounded_full()
                                .bg(rgb(if mic_is_default { accent() } else { MUTED })),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(13.))
                                .font_weight(if mic_is_default {
                                    FontWeight::MEDIUM
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(rgb(if mic_is_default { TEXT } else { TEXT_2 }))
                                .child(format!("System default · {default_mic_name}")),
                        )
                        .when(mic_is_default, |r| {
                            r.child(
                                div()
                                    .font_family("Consolas")
                                    .text_size(px(11.))
                                    .text_color(rgb(accent()))
                                    .child("Active"),
                            )
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|u, _, _, cx| {
                                u.change(|c| c.mic_device.clear());
                                cx.notify();
                            }),
                        ),
                );
                for dev in &mics {
                    let id = dev.id.clone();
                    let selected = cfg.mic_device == id;
                    mic_list = mic_list.child(
                        row()
                            .px(px(12.))
                            .py(px(9.))
                            .rounded(px(8.))
                            .cursor_pointer()
                            .bg(if selected {
                                rgb(SURFACE_2)
                            } else {
                                rgb(SURFACE)
                            })
                            .border_1()
                            .border_color(if selected { rgb(accent()) } else { hairline() })
                            .hover(|d| d.bg(rgb(SURFACE_2)))
                            .child(
                                div()
                                    .size(px(7.))
                                    .rounded_full()
                                    .bg(rgb(if selected { accent() } else { MUTED })),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(13.))
                                    .font_weight(if selected {
                                        FontWeight::MEDIUM
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(rgb(if selected { TEXT } else { TEXT_2 }))
                                    .child(dev.name.clone()),
                            )
                            .when(dev.default, |r| {
                                r.child(
                                    div()
                                        .font_family("Consolas")
                                        .text_size(px(10.5))
                                        .text_color(rgb(DIM))
                                        .child("Default"),
                                )
                            })
                            .when(selected, |r| {
                                r.child(
                                    div()
                                        .font_family("Consolas")
                                        .text_size(px(11.))
                                        .text_color(rgb(accent()))
                                        .child("Active"),
                                )
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |u, _, _, cx| {
                                    u.change(|c| {
                                        c.mic = true;
                                        c.mic_device = id.clone();
                                    });
                                    cx.notify();
                                }),
                            ),
                    );
                }

                // Mic gain & noise gate controls
                let mut gain_seg = seg_track();
                for v in [50u32, 75, 100, 125, 150, 200] {
                    gain_seg = gain_seg.child(seg_item(
                        format!("{v}%"),
                        cfg.mic_gain == v,
                        move |u| u.change(|c| c.mic_gain = v),
                        cx,
                    ));
                }

                let mut gate_seg = seg_track();
                for (i, label_txt) in ["Off", "Light", "Medium", "Strong"].into_iter().enumerate() {
                    gate_seg = gate_seg.child(seg_item(
                        label_txt,
                        cfg.mic_gate as usize == i,
                        move |u| u.change(|c| c.mic_gate = i as u8),
                        cx,
                    ));
                }

                let mut ns_seg = seg_track();
                for (i, label_txt) in ["Off", "Light", "Balanced", "Strong", "Max"]
                    .into_iter()
                    .enumerate()
                {
                    ns_seg = ns_seg.child(seg_item(
                        label_txt,
                        cfg.mic_ns as usize == i,
                        move |u| u.change(|c| c.mic_ns = i as u8),
                        cx,
                    ));
                }

                let mut hpf_seg = seg_track();
                for (hz, label_txt) in [
                    (0u16, "Off"),
                    (80, "80 Hz"),
                    (120, "120 Hz"),
                    (160, "160 Hz"),
                ] {
                    hpf_seg = hpf_seg.child(seg_item(
                        label_txt,
                        cfg.mic_hpf == hz,
                        move |u| u.change(|c| c.mic_hpf = hz),
                        cx,
                    ));
                }

                let mut comp_seg = seg_track();
                for (i, label_txt) in ["Off", "Gentle", "Broadcast"].into_iter().enumerate() {
                    comp_seg = comp_seg.child(seg_item(
                        label_txt,
                        cfg.mic_comp as usize == i,
                        move |u| u.change(|c| c.mic_comp = i as u8),
                        cx,
                    ));
                }

                // Desktop output device selector rows
                let mut out_list = col().gap(px(4.)).pt(px(4.));
                let out_is_default = cfg.output_device.is_empty();
                out_list = out_list.child(
                    row()
                        .px(px(12.))
                        .py(px(9.))
                        .rounded(px(8.))
                        .cursor_pointer()
                        .bg(if out_is_default {
                            rgb(SURFACE_2)
                        } else {
                            rgb(SURFACE)
                        })
                        .border_1()
                        .border_color(if out_is_default {
                            rgb(accent())
                        } else {
                            hairline()
                        })
                        .hover(|d| d.bg(rgb(SURFACE_2)))
                        .child(
                            div()
                                .size(px(7.))
                                .rounded_full()
                                .bg(rgb(if out_is_default { accent() } else { MUTED })),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_size(px(13.))
                                .font_weight(if out_is_default {
                                    FontWeight::MEDIUM
                                } else {
                                    FontWeight::NORMAL
                                })
                                .text_color(rgb(if out_is_default { TEXT } else { TEXT_2 }))
                                .child(format!("System default · {default_out_name}")),
                        )
                        .when(out_is_default, |r| {
                            r.child(
                                div()
                                    .font_family("Consolas")
                                    .text_size(px(11.))
                                    .text_color(rgb(accent()))
                                    .child("Active"),
                            )
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|u, _, _, cx| {
                                u.change(|c| c.output_device.clear());
                                cx.notify();
                            }),
                        ),
                );
                for dev in &outputs {
                    let id = dev.id.clone();
                    let selected = cfg.output_device == id;
                    out_list = out_list.child(
                        row()
                            .px(px(12.))
                            .py(px(9.))
                            .rounded(px(8.))
                            .cursor_pointer()
                            .bg(if selected {
                                rgb(SURFACE_2)
                            } else {
                                rgb(SURFACE)
                            })
                            .border_1()
                            .border_color(if selected { rgb(accent()) } else { hairline() })
                            .hover(|d| d.bg(rgb(SURFACE_2)))
                            .child(
                                div()
                                    .size(px(7.))
                                    .rounded_full()
                                    .bg(rgb(if selected { accent() } else { MUTED })),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(13.))
                                    .font_weight(if selected {
                                        FontWeight::MEDIUM
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(rgb(if selected { TEXT } else { TEXT_2 }))
                                    .child(dev.name.clone()),
                            )
                            .when(dev.default, |r| {
                                r.child(
                                    div()
                                        .font_family("Consolas")
                                        .text_size(px(10.5))
                                        .text_color(rgb(DIM))
                                        .child("Default"),
                                )
                            })
                            .when(selected, |r| {
                                r.child(
                                    div()
                                        .font_family("Consolas")
                                        .text_size(px(11.))
                                        .text_color(rgb(accent()))
                                        .child("Active"),
                                )
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |u, _, _, cx| {
                                    u.change(|c| c.output_device = id.clone());
                                    cx.notify();
                                }),
                            ),
                    );
                }

                let mut kbps_seg = seg_track();
                for v in [96u32, 128, 160, 192, 256, 320] {
                    kbps_seg = kbps_seg.child(seg_item(
                        format!("{v}k"),
                        cfg.audio_kbps == v,
                        move |u| u.change(|c| c.audio_kbps = v),
                        cx,
                    ));
                }

                col()
                    .gap(px(24.))
                    .child(
                        col()
                            .gap(px(4.))
                            .child(
                                row()
                                    .child(heading("Live monitor"))
                                    .child(fill())
                                    .child(ghost_btn(
                                        "Refresh devices",
                                        false,
                                        |u| u.refresh_audio_devices(),
                                        cx,
                                    )),
                            )
                            .child(label("Real-time peak activity across all four isolated recording tracks."))
                            .child(meters),
                    )
                    .child(
                        col()
                            .gap_0()
                            .child(heading("Microphone").pb(px(4.)))
                            .child(setting_toggle(
                                "Record microphone",
                                "Captures your microphone onto Track 4 for independent volume mixing",
                                cfg.mic,
                                |u| u.change(|c| c.mic = !c.mic),
                                cx,
                            ))
                            .child(
                                col()
                                    .py(px(12.))
                                    .gap(px(6.))
                                    .border_b_1()
                                    .border_color(hairline())
                                    .child(
                                        div()
                                            .text_size(px(13.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(rgb(TEXT))
                                            .child("Input device"),
                                    )
                                    .child(label("Select any active Windows microphone or audio interface."))
                                    .child(mic_list),
                            )
                            .child(setting_row(
                                "Microphone gain",
                                "Pre-encode boost or attenuation applied to Track 4",
                                gain_seg,
                            ))
                            .child(
                                row()
                                    .py(px(12.))
                                    .gap(px(16.))
                                    .border_b_1()
                                    .border_color(hairline())
                                    .child(
                                        col()
                                            .gap(px(2.))
                                            .flex_1()
                                            .min_w_0()
                                            .child(
                                                row()
                                                    .gap(px(8.))
                                                    .child(
                                                        div()
                                                            .text_size(px(13.5))
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(rgb(TEXT))
                                                            .child("Noise suppression"),
                                                    )
                                                    .when(cfg.mic && cfg.mic_ns > 0, |r| {
                                                        r.child(
                                                            div()
                                                                .px(px(6.))
                                                                .py(px(1.))
                                                                .rounded(px(4.))
                                                                .bg(soft(0x28))
                                                                .font_family("Consolas")
                                                                .text_size(px(10.5))
                                                                .text_color(rgb(accent()))
                                                                .child(format!(
                                                                    "-{:.0} dB",
                                                                    s.mic_nr_db
                                                                )),
                                                        )
                                                    }),
                                            )
                                            .child(label(
                                                "Real-time spectral suppression removes PC fan, AC hum, and room hiss",
                                            )),
                                    )
                                    .child(
                                        row()
                                            .gap(px(6.))
                                            .child(ns_seg)
                                            .when(cfg.mic && cfg.mic_ns > 0, |r| {
                                                r.child(ghost_btn(
                                                    "Re-learn",
                                                    false,
                                                    |u| {
                                                        MIC_NS_RESET.store(true, Ordering::Relaxed);
                                                        u.data.lock().unwrap().notice =
                                                            "Re-learning room noise floor…".into();
                                                    },
                                                    cx,
                                                ))
                                            }),
                                    ),
                            )
                            .child(setting_row(
                                "High-pass rumble filter",
                                "Cuts low-frequency desk bumps, mic pops, and PC vibration",
                                hpf_seg,
                            ))
                            .child(setting_row(
                                "Voice compressor",
                                "Evens out quiet callouts and prevents hype shouts from clipping",
                                comp_seg,
                            ))
                            .child(setting_row(
                                "Noise gate",
                                "Silences keyboard clicks and fan noise between phrases",
                                gate_seg,
                            ))
                            .child(setting_toggle(
                                "Force mono microphone",
                                "Centers single-channel XLR / USB interfaces across both left and right ears",
                                cfg.mic_mono,
                                |u| u.change(|c| c.mic_mono = !c.mic_mono),
                                cx,
                            )),
                    )
                    .child(
                        col()
                            .gap_0()
                            .child(heading("Desktop & isolated tracks").pb(px(4.)))
                            .child(
                                col()
                                    .py(px(12.))
                                    .gap(px(6.))
                                    .border_b_1()
                                    .border_color(hairline())
                                    .child(
                                        div()
                                            .text_size(px(13.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(rgb(TEXT))
                                            .child("Playback output source"),
                                    )
                                    .child(label(
                                        "Choose which Windows output endpoint Lena monitors for game, Discord, and Spotify sessions.",
                                    ))
                                    .child(out_list),
                            )
                            .child(setting_toggle(
                                "Capture game & desktop audio",
                                "Records games, browsers, and apps onto Track 1",
                                cfg.track_desktop,
                                |u| u.change(|c| c.track_desktop = !c.track_desktop),
                                cx,
                            ))
                            .child(setting_toggle(
                                "Capture Discord track",
                                "Isolates Discord voice chat onto Track 2",
                                cfg.track_discord,
                                |u| u.change(|c| c.track_discord = !c.track_discord),
                                cx,
                            ))
                            .child(setting_toggle(
                                "Capture Spotify track",
                                "Isolates Spotify onto Track 3 (turn off for copyright-clean clips)",
                                cfg.track_spotify,
                                |u| u.change(|c| c.track_spotify = !c.track_spotify),
                                cx,
                            ))
                            .child(setting_row(
                                "Audio bitrate",
                                "AAC bitrate per track across all 4 isolated streams",
                                kbps_seg,
                            )),
                    )
            }
            // 2: Shortcuts & privacy
            2 => {
                let mut sounds = seg_track();
                for (i, name) in feedback::SOUNDS.into_iter().enumerate() {
                    sounds = sounds.child(seg_item(
                        name,
                        self.prefs.sound.unwrap_or(1) == i,
                        move |u| {
                            u.prefs.sound = Some(i);
                            u.prefs.save();
                            feedback::SOUND.store(i, Ordering::Relaxed);
                            feedback::saved();
                        },
                        cx,
                    ));
                }

                let quick_fmt = seg_track()
                    .child(seg_item(
                        "Instant MKV (4 tracks)",
                        !cfg.quick_mp4,
                        |u| u.change(|c| c.quick_mp4 = false),
                        cx,
                    ))
                    .child(seg_item(
                        "Shareable MP4 (mixed)",
                        cfg.quick_mp4,
                        |u| u.change(|c| c.quick_mp4 = true),
                        cx,
                    ));

                let mut keys_list = col().gap(px(6.));
                for (i, &(key, secs)) in cfg.keys.iter().enumerate() {
                    keys_list = keys_list.child(
                        row()
                            .px(px(12.))
                            .py(px(8.))
                            .rounded(px(8.))
                            .bg(rgb(SURFACE))
                            .border_1()
                            .border_color(hairline())
                            .child(tonal_btn(
                                if self.binding == Some(i) {
                                    "Press key…".into()
                                } else {
                                    key_name(key)
                                },
                                self.binding == Some(i),
                                move |u| {
                                    u.binding = Some(i);
                                    u.data.lock().unwrap().rebinding = true;
                                },
                                cx,
                            ))
                            .child(label("Save last"))
                            .child(fill())
                            .child(ghost_btn(
                                "−",
                                false,
                                move |u| {
                                    u.change(|c| {
                                        c.keys[i].1 =
                                            (secs - if secs > 60 { 30 } else { 5 }).max(5);
                                    });
                                },
                                cx,
                            ))
                            .child(
                                div()
                                    .w(px(52.))
                                    .text_center()
                                    .font_family("Consolas")
                                    .text_size(px(12.5))
                                    .text_color(rgb(TEXT))
                                    .child(format!("{secs}s")),
                            )
                            .child(ghost_btn(
                                "+",
                                false,
                                move |u| {
                                    u.change(|c| {
                                        c.keys[i].1 =
                                            (secs + if secs >= 60 { 30 } else { 5 }).min(86400);
                                    });
                                },
                                cx,
                            ))
                            .child(ghost_btn(
                                "×",
                                false,
                                move |u| {
                                    u.change(|c| {
                                        c.keys.remove(i);
                                    });
                                },
                                cx,
                            )),
                    );
                }
                if cfg.keys.len() < 12 {
                    keys_list = keys_list.child(
                        row().pt(px(4.)).child(tonal_btn(
                            "+ Add shortcut",
                            false,
                            |u| {
                                u.change(|c| {
                                    if let Some(k) =
                                        (112..124).find(|k| !c.keys.iter().any(|x| x.0 == *k))
                                    {
                                        c.keys.push((k, 60));
                                    }
                                });
                            },
                            cx,
                        )),
                    );
                }

                let mut apps = cfg.privacy.clone();
                for p in s.parts.iter().rev() {
                    if !p.app.eq_ignore_ascii_case("lena")
                        && !apps.contains(&p.app)
                        && apps.len() < 14
                    {
                        apps.push(p.app.clone());
                    }
                }
                for preset in ["1Password", "Bitwarden", "KeePassXC", "Telegram", "Signal"] {
                    let s = preset.to_string();
                    if !apps.contains(&s) && apps.len() < 14 {
                        apps.push(s);
                    }
                }
                let mut privacy_chips = row().flex_wrap().gap(px(6.));
                for app in apps {
                    let on = cfg.privacy.contains(&app);
                    privacy_chips = privacy_chips.child(tonal_btn(
                        app.clone(),
                        on,
                        move |u| {
                            u.change(|c| {
                                if c.privacy.contains(&app) {
                                    c.privacy.retain(|x| x != &app);
                                } else {
                                    c.privacy.push(app.clone());
                                }
                            });
                        },
                        cx,
                    ));
                }

                col()
                    .gap(px(24.))
                    .child(
                        col()
                            .gap_0()
                            .child(heading("Feedback & quick clips").pb(px(4.)))
                            .child(setting_row(
                                "Clip sound",
                                "Plays on shortcut press. A falling tone means the save failed.",
                                sounds,
                            ))
                            .child(setting_row(
                                "Quick-clip format",
                                "Choose lossless instant MKV or ready-to-share mixed MP4 for hotkeys",
                                quick_fmt,
                            )),
                    )
                    .child(
                        col()
                            .gap(px(8.))
                            .child(heading("Global clip shortcuts"))
                            .child(label(
                                "Press F1–F12 or a modifier + key during gameplay to save instantly.",
                            ))
                            .child(keys_list),
                    )
                    .child(
                        col()
                            .gap(px(8.))
                            .child(
                                row()
                                    .child(heading("Privacy pause"))
                                    .child(fill())
                                    .when(!cfg.privacy.is_empty(), |r| {
                                        r.child(ghost_btn(
                                            "Clear all",
                                            false,
                                            |u| u.change(|c| c.privacy.clear()),
                                            cx,
                                        ))
                                    }),
                            )
                            .child(label(
                                "Automatically pause desktop capture while any selected app is focused.",
                            ))
                            .child(privacy_chips),
                    )
            }
            // 3: Appearance
            3 => {
                let mut colors = row().flex_wrap().gap(px(8.));
                for (i, c) in PALETTE.into_iter().enumerate() {
                    let selected = i == self.prefs.tint;
                    colors = colors.child(
                        row()
                            .gap(px(7.))
                            .px(px(11.))
                            .h(px(32.))
                            .rounded(px(8.))
                            .cursor_pointer()
                            .bg(if selected {
                                rgb(SURFACE_2)
                            } else {
                                rgb(SURFACE)
                            })
                            .border_1()
                            .border_color(if selected { rgb(c) } else { hairline() })
                            .hover(|d| d.bg(rgb(SURFACE_2)))
                            .child(div().size(px(10.)).rounded_full().bg(rgb(c)))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(if selected {
                                        FontWeight::MEDIUM
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .text_color(rgb(if selected { TEXT } else { TEXT_2 }))
                                    .child(PALETTE_NAMES[i]),
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |u, _, _, cx| {
                                    u.prefs.tint = i;
                                    u.prefs.save();
                                    cx.notify();
                                }),
                            ),
                    );
                }

                let start_seg = seg_track()
                    .child(seg_item(
                        "Library",
                        self.prefs.start_page.unwrap_or(1) == 1,
                        |u| {
                            u.prefs.start_page = Some(1);
                            u.prefs.save();
                        },
                        cx,
                    ))
                    .child(seg_item(
                        "Rewind",
                        self.prefs.start_page.unwrap_or(1) == 0,
                        |u| {
                            u.prefs.start_page = Some(0);
                            u.prefs.save();
                        },
                        cx,
                    ));

                let tile_level = self
                    .prefs
                    .tile
                    .unwrap_or(if self.prefs.small { 0 } else { 1 });
                let density_seg = seg_track()
                    .child(seg_item(
                        "Compact",
                        tile_level == 0,
                        |u| {
                            u.prefs.tile = Some(0);
                            u.prefs.save();
                        },
                        cx,
                    ))
                    .child(seg_item(
                        "Comfortable",
                        tile_level == 1,
                        |u| {
                            u.prefs.tile = Some(1);
                            u.prefs.save();
                        },
                        cx,
                    ))
                    .child(seg_item(
                        "Large",
                        tile_level == 2,
                        |u| {
                            u.prefs.tile = Some(2);
                            u.prefs.save();
                        },
                        cx,
                    ));

                col()
                    .gap(px(20.))
                    .child(
                        col()
                            .gap(px(10.))
                            .child(heading("Accent color"))
                            .child(label("Used sparingly for active timelines, selections, and toggles."))
                            .child(colors),
                    )
                    .child(
                        col()
                            .gap_0()
                            .child(heading("Interface & library").pb(px(4.)))
                            .child(setting_row(
                                "Startup view",
                                "Which workspace opens first when launching Lena",
                                start_seg,
                            ))
                            .child(setting_row(
                                "Library grid density",
                                "Default thumbnail card size in the clip contact sheet",
                                density_seg,
                            ))
                            .child(setting_toggle(
                                "Hover video preview",
                                "Scrubs and plays clips silently when hovering Library thumbnails",
                                self.prefs.hover_play.unwrap_or(true),
                                |u| {
                                    let next = !u.prefs.hover_play.unwrap_or(true);
                                    u.prefs.hover_play = Some(next);
                                    u.prefs.save();
                                },
                                cx,
                            ))
                            .child(setting_toggle(
                                "12-hour clock",
                                "Displays timestamps with AM/PM instead of 24-hour time",
                                self.prefs.clock_12h,
                                |u| {
                                    u.prefs.clock_12h = !u.prefs.clock_12h;
                                    CLOCK_12H.store(u.prefs.clock_12h, Ordering::Relaxed);
                                    u.prefs.save();
                                },
                                cx,
                            ))
                            .child(setting_toggle(
                                "Reduce motion",
                                "Disables entrance transitions and automatic hover video playback",
                                self.prefs.quiet,
                                |u| {
                                    u.prefs.quiet = !u.prefs.quiet;
                                    u.prefs.save();
                                },
                                cx,
                            ))
                            .child(setting_toggle(
                                "Wide player by default",
                                "Collapses the right-hand mixer & export dock when opening clips",
                                self.prefs.hide_mix,
                                |u| {
                                    u.prefs.hide_mix = !u.prefs.hide_mix;
                                    u.prefs.save();
                                },
                                cx,
                            )),
                    )
            }
            // 4: Import & storage
            4 => {
                let used_gb = s.total_bytes as f64 / 1e9;
                let fill_ratio = (used_gb / cfg.gb.max(1) as f64).clamp(0., 1.) as f32;
                let sources = self.import_sources.lock().unwrap().clone();
                let imported_count = s.clips.iter().filter(|p| p.imported).count();

                let mut drives = seg_track();
                for drive in 'C'..='Z' {
                    let root = PathBuf::from(format!("{drive}:/"));
                    if root.exists() {
                        let folder = if drive == 'C' {
                            PathBuf::from("Rewind")
                        } else {
                            root.join("Lena/Rewind")
                        };
                        drives = drives.child(seg_item(
                            format!("{drive}:"),
                            cfg.folder == folder,
                            move |u| u.change(|c| c.folder = folder.clone()),
                            cx,
                        ));
                    }
                }

                let mut storage_seg = seg_track();
                for v in [10, 25, 50, 100, 150, 300] {
                    storage_seg = storage_seg.child(seg_item(
                        format!("{v} GB"),
                        cfg.gb == v,
                        move |u| u.change(|c| c.gb = v),
                        cx,
                    ));
                }

                let mut reserve_seg = seg_track();
                for v in [5u64, 10, 20, 50] {
                    reserve_seg = reserve_seg.child(seg_item(
                        format!("{v} GB"),
                        cfg.min_free_gb == v,
                        move |u| u.change(|c| c.min_free_gb = v),
                        cx,
                    ));
                }

                let mut source_list = col().gap(px(6.));
                for src in sources {
                    let path = src.path.clone();
                    let count_label = if src.count >= 5000 {
                        "5000+ clips".into()
                    } else {
                        format!("{} clips", src.count)
                    };
                    source_list = source_list.child(
                        row()
                            .px(px(12.))
                            .py(px(10.))
                            .rounded(px(8.))
                            .bg(rgb(SURFACE))
                            .border_1()
                            .border_color(hairline())
                            .child(
                                col()
                                    .gap(px(2.))
                                    .flex_1()
                                    .min_w_0()
                                    .child(
                                        row()
                                            .child(
                                                div()
                                                    .text_size(px(13.))
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(rgb(TEXT))
                                                    .child(src.label),
                                            )
                                            .child(
                                                div()
                                                    .font_family("Consolas")
                                                    .text_size(px(11.5))
                                                    .text_color(rgb(accent()))
                                                    .child(count_label),
                                            ),
                                    )
                                    .child(label(src.path.display().to_string())),
                            )
                            .child(tonal_btn(
                                "Import",
                                true,
                                move |u| {
                                    u.reset(1);
                                    import::import_paths(u.data.clone(), vec![path.clone()]);
                                },
                                cx,
                            )),
                    );
                }

                let clips_dir_display = if cfg.clips_dir == std::path::Path::new("Clips") {
                    std::env::current_dir()
                        .unwrap_or_default()
                        .join("Clips")
                        .display()
                        .to_string()
                } else {
                    cfg.clips_dir.display().to_string()
                };
                let rewind_dir_display = if cfg.folder.is_relative() {
                    std::env::current_dir()
                        .unwrap_or_default()
                        .join(&cfg.folder)
                        .display()
                        .to_string()
                } else {
                    cfg.folder.display().to_string()
                };

                col()
                    .gap(px(24.))
                    .child(
                        col()
                            .gap(px(10.))
                            .child(heading("Import existing clips"))
                            .child(label(
                                "Import entire HDDs, Medal libraries, ShadowPlay, OBS, or individual videos in-place.",
                            ))
                            .child(
                                row()
                                    .flex_wrap()
                                    .gap(px(8.))
                                    .child(primary_btn(
                                        "Import folder or drive…",
                                        0xe8b7,
                                        |u| u.open_import_folder(),
                                        cx,
                                    ))
                                    .child(tonal_btn(
                                        "Import video files…",
                                        false,
                                        |u| u.open_import_files(),
                                        cx,
                                    ))
                                    .child(ghost_btn(
                                        "Rescan drives",
                                        false,
                                        |u| u.refresh_import_sources(),
                                        cx,
                                    ))
                                    .when(imported_count > 0, |r| {
                                        r.child(fill()).child(ghost_btn(
                                            if self.confirm_clear_imported {
                                                "Confirm remove all imported?"
                                            } else {
                                                "Clear imported links"
                                            },
                                            self.confirm_clear_imported,
                                            |u| {
                                                if u.confirm_clear_imported {
                                                    u.clear_all_imported();
                                                } else {
                                                    u.confirm_clear_imported = true;
                                                }
                                            },
                                            cx,
                                        ))
                                    }),
                            )
                            .child(source_list),
                    )
                    .child(
                        col()
                            .gap(px(4.))
                            .child(heading("Rewind buffer & folders"))
                            .child(
                                col()
                                    .py(px(12.))
                                    .gap(px(8.))
                                    .border_b_1()
                                    .border_color(hairline())
                                    .child(
                                        row()
                                            .child(muted(format!(
                                                "{used_gb:.2} / {} GB used",
                                                cfg.gb
                                            )))
                                            .child(fill())
                                            .child(label(format!(
                                                "~{:.1}h history · {} GB free reserve",
                                                cfg.estimate(),
                                                cfg.min_free_gb
                                            ))),
                                    )
                                    .child(
                                        div()
                                            .h(px(5.))
                                            .w_full()
                                            .rounded_full()
                                            .bg(rgb(CANVAS))
                                            .overflow_hidden()
                                            .child(
                                                div()
                                                    .h_full()
                                                    .w(relative(fill_ratio.max(0.015)))
                                                    .rounded_full()
                                                    .bg(rgb(accent())),
                                            ),
                                    ),
                            )
                            .child(setting_row("Max buffer size", "", storage_seg))
                            .child(setting_row(
                                "Minimum free disk reserve",
                                "Auto-pauses recording when free drive space drops below this limit",
                                reserve_seg,
                            ))
                            .child(setting_row(
                                "Rewind drive",
                                "Quick-switch which drive stores continuous replay segments",
                                drives,
                            ))
                            .child(
                                row()
                                    .py(px(12.))
                                    .gap(px(16.))
                                    .border_b_1()
                                    .border_color(hairline())
                                    .child(
                                        col()
                                            .gap(px(2.))
                                            .flex_1()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .text_size(px(13.5))
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(rgb(TEXT))
                                                    .child("Rewind folder"),
                                            )
                                            .child(label(rewind_dir_display)),
                                    )
                                    .child(
                                        row()
                                            .gap(px(6.))
                                            .child(tonal_btn(
                                                "Choose folder…",
                                                false,
                                                |u| u.pick_rewind_dir(),
                                                cx,
                                            ))
                                            .when(cfg.folder != std::path::Path::new("Rewind"), |r| {
                                                r.child(ghost_btn(
                                                    "Reset",
                                                    false,
                                                    |u| u.change(|c| c.folder = PathBuf::from("Rewind")),
                                                    cx,
                                                ))
                                            }),
                                    ),
                            )
                            .child(
                                row()
                                    .py(px(12.))
                                    .gap(px(16.))
                                    .border_b_1()
                                    .border_color(hairline())
                                    .child(
                                        col()
                                            .gap(px(2.))
                                            .flex_1()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .text_size(px(13.5))
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .text_color(rgb(TEXT))
                                                    .child("Saved clips folder"),
                                            )
                                            .child(label(clips_dir_display)),
                                    )
                                    .child(
                                        row()
                                            .gap(px(6.))
                                            .child(tonal_btn(
                                                "Choose folder…",
                                                false,
                                                |u| u.pick_clips_dir(),
                                                cx,
                                            ))
                                            .when(cfg.clips_dir != std::path::Path::new("Clips"), |r| {
                                                r.child(ghost_btn(
                                                    "Reset",
                                                    false,
                                                    |u| u.change(|c| c.clips_dir = PathBuf::from("Clips")),
                                                    cx,
                                                ))
                                            }),
                                    ),
                            )
                            .child(
                                row()
                                    .pt(px(12.))
                                    .flex_wrap()
                                    .gap(px(8.))
                                    .child(tonal_btn(
                                        "Open clips folder",
                                        false,
                                        |u| {
                                            let dir = {
                                                let s = u.data.lock().unwrap();
                                                let d = s.cfg.clips_dir.clone();
                                                if d.is_relative() {
                                                    std::env::current_dir().unwrap().join(d)
                                                } else {
                                                    d
                                                }
                                            };
                                            let _ = fs::create_dir_all(&dir);
                                            let _ = Command::new("explorer.exe").arg(dir).spawn();
                                        },
                                        cx,
                                    ))
                                    .child(ghost_btn(
                                        "Open data folder",
                                        false,
                                        |_| {
                                            let _ = Command::new("explorer.exe")
                                                .arg(std::env::current_dir().unwrap())
                                                .spawn();
                                        },
                                        cx,
                                    ))
                                    .when(!s.parts.is_empty(), |r| {
                                        r.child(fill()).child(ghost_btn(
                                            if self.confirm_clear_rewind {
                                                "Confirm wipe rewind buffer?"
                                            } else {
                                                "Clear rewind buffer"
                                            },
                                            self.confirm_clear_rewind,
                                            |u| {
                                                if u.confirm_clear_rewind {
                                                    u.confirm_clear_rewind = false;
                                                    media::clear_rewind(u.data.clone());
                                                } else {
                                                    u.confirm_clear_rewind = true;
                                                }
                                            },
                                            cx,
                                        ))
                                    }),
                            ),
                    )
            }
            // 5: Updates & About
            5 => {
                let repo = updater::repo_slug();
                let releases_url = updater::releases_page_url();
                let repo_url = updater::repo_page_url();

                let (status_badge, status_color, detail_text, action_area, notes_block) =
                    match &s.update {
                        updater::UpdateStatus::Idle => (
                            "Not checked yet".to_string(),
                            DIM,
                            "Check GitHub Releases for newer builds of Lena.".to_string(),
                            row()
                                .gap(px(8.))
                                .child(primary_btn(
                                    "Check for updates",
                                    0xe895,
                                    |u| updater::check_now(u.data.clone()),
                                    cx,
                                )),
                            None,
                        ),
                        updater::UpdateStatus::Checking => (
                            "Checking…".to_string(),
                            accent(),
                            "Querying GitHub Releases for the latest version…".to_string(),
                            row().gap(px(8.)).child(
                                row()
                                    .h(px(32.))
                                    .px(px(14.))
                                    .rounded(px(7.))
                                    .bg(rgb(SURFACE))
                                    .border_1()
                                    .border_color(hairline())
                                    .child(label("Checking…")),
                            ),
                            None,
                        ),
                        updater::UpdateStatus::UpToDate { checked_at } => (
                            "Up to date".to_string(),
                            0x34d399,
                            format!(
                                "You are running the latest version · last checked at {}",
                                clock(*checked_at)
                            ),
                            row()
                                .gap(px(8.))
                                .child(tonal_btn(
                                    "Check again",
                                    false,
                                    |u| updater::check_now(u.data.clone()),
                                    cx,
                                )),
                            None,
                        ),
                        updater::UpdateStatus::Available(info) => {
                            let info_dl = info.clone();
                            let html = info.html_url.clone();
                            let size_mb = if info.asset_size > 0 {
                                format!(" · {:.1} MB", info.asset_size as f64 / 1_048_576.0)
                            } else {
                                String::new()
                            };
                            let notes = (!info.notes.is_empty()).then(|| {
                                let preview: String = info
                                    .notes
                                    .lines()
                                    .take(16)
                                    .collect::<Vec<_>>()
                                    .join("\n");
                                col()
                                    .p(px(14.))
                                    .gap(px(6.))
                                    .rounded(px(10.))
                                    .bg(rgb(SURFACE))
                                    .border_1()
                                    .border_color(hairline())
                                    .child(
                                        row()
                                            .child(
                                                div()
                                                    .text_size(px(12.5))
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(rgb(TEXT))
                                                    .child(format!("What's new in {}", info.tag)),
                                            )
                                            .child(fill())
                                            .child(
                                                div()
                                                    .text_size(px(12.))
                                                    .text_color(rgb(accent()))
                                                    .cursor_pointer()
                                                    .hover(|h| h.underline())
                                                    .child("View full notes")
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(move |_, _, _, _| {
                                                            platform::open_url(&html);
                                                        }),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .text_color(rgb(TEXT_2))
                                            .child(preview),
                                    )
                            });
                            (
                                format!("v{} available", info.version),
                                accent(),
                                format!(
                                    "Lena v{} is ready to install{size_mb}. Your clips and settings are kept intact.",
                                    info.version
                                ),
                                row()
                                    .gap(px(8.))
                                    .child(primary_btn(
                                        "Download & restart",
                                        0xe896,
                                        move |u| {
                                            u.update_dismissed = None;
                                            updater::download_and_install(
                                                u.data.clone(),
                                                info_dl.clone(),
                                            );
                                        },
                                        cx,
                                    ))
                                    .child(tonal_btn(
                                        "Check again",
                                        false,
                                        |u| updater::check_now(u.data.clone()),
                                        cx,
                                    )),
                                notes,
                            )
                        }
                        updater::UpdateStatus::Downloading { info } => {
                            let dl = updater::UPDATE_DOWNLOADED.load(Ordering::Relaxed);
                            let tot = updater::UPDATE_TOTAL.load(Ordering::Relaxed).max(1);
                            let frac = (dl as f32 / tot as f32).clamp(0.0, 1.0);
                            let pct = (frac * 100.0).round() as u32;
                            let progress = col()
                                .p(px(14.))
                                .gap(px(8.))
                                .rounded(px(10.))
                                .bg(rgb(SURFACE))
                                .border_1()
                                .border_color(rgba((accent() << 8) | 96))
                                .child(
                                    row()
                                        .child(
                                            div()
                                                .text_size(px(12.5))
                                                .font_weight(FontWeight::MEDIUM)
                                                .text_color(rgb(TEXT))
                                                .child(format!(
                                                    "Downloading {} ({:.1} / {:.1} MB)",
                                                    info.asset_name,
                                                    dl as f64 / 1_048_576.0,
                                                    tot as f64 / 1_048_576.0
                                                )),
                                        )
                                        .child(fill())
                                        .child(
                                            div()
                                                .font_family("Consolas")
                                                .text_size(px(12.))
                                                .text_color(rgb(accent()))
                                                .child(format!("{pct}%")),
                                        ),
                                )
                                .child(
                                    div()
                                        .h(px(5.))
                                        .w_full()
                                        .rounded_full()
                                        .bg(rgb(SURFACE_2))
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .h_full()
                                                .w(relative(frac.max(0.03)))
                                                .rounded_full()
                                                .bg(rgb(accent())),
                                        ),
                                );
                            (
                                format!("Downloading {pct}%"),
                                accent(),
                                "Verifying SHA-256 checksum and preparing atomic restart…"
                                    .to_string(),
                                row(),
                                Some(progress),
                            )
                        }
                        updater::UpdateStatus::Installing { version } => (
                            "Installing…".to_string(),
                            accent(),
                            format!("Swapping to Lena v{version} and restarting cleanly…"),
                            row(),
                            None,
                        ),
                        updater::UpdateStatus::Error(err) => {
                            let rel_open = releases_url.clone();
                            (
                                "Check failed".to_string(),
                                LIVE_RED,
                                err.clone(),
                                row()
                                    .gap(px(8.))
                                    .child(tonal_btn(
                                        "Retry",
                                        true,
                                        |u| updater::check_now(u.data.clone()),
                                        cx,
                                    ))
                                    .child(tonal_btn(
                                        "Open Releases",
                                        false,
                                        move |_| platform::open_url(&rel_open),
                                        cx,
                                    )),
                                None,
                            )
                        }
                    };

                let open_repo = repo_url.clone();
                let open_releases = releases_url.clone();

                col()
                    .gap(px(22.))
                    .child(
                        col()
                            .gap(px(14.))
                            .child(heading("Software updates"))
                            .child(
                                row()
                                    .p(px(16.))
                                    .gap(px(14.))
                                    .rounded(px(12.))
                                    .bg(rgb(SURFACE))
                                    .border_1()
                                    .border_color(hairline())
                                    .child(brand_mark(38.))
                                    .child(
                                        col()
                                            .flex_1()
                                            .min_w_0()
                                            .gap(px(4.))
                                            .child(
                                                row()
                                                    .gap(px(8.))
                                                    .child(
                                                        div()
                                                            .text_size(px(15.))
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_color(rgb(TEXT))
                                                            .child("lena"),
                                                    )
                                                    .child(
                                                        div()
                                                            .px(px(7.))
                                                            .py(px(2.))
                                                            .rounded(px(5.))
                                                            .bg(rgb(SURFACE_2))
                                                            .font_family("Consolas")
                                                            .text_size(px(11.5))
                                                            .text_color(rgb(TEXT_2))
                                                            .child(format!(
                                                                "v{}",
                                                                updater::CURRENT_VERSION
                                                            )),
                                                    )
                                                    .child(
                                                        div()
                                                            .px(px(7.))
                                                            .py(px(2.))
                                                            .rounded(px(5.))
                                                            .bg(rgba((status_color << 8) | 34))
                                                            .text_size(px(11.5))
                                                            .font_weight(FontWeight::MEDIUM)
                                                            .text_color(rgb(status_color))
                                                            .child(status_badge),
                                                    ),
                                            )
                                            .child(label(detail_text)),
                                    )
                                    .child(action_area),
                            )
                            .when_some(notes_block, |c, block| c.child(block)),
                    )
                    .child(
                        col()
                            .gap_0()
                            .child(heading("Preferences").pb(px(4.)))
                            .child(setting_toggle(
                                "Check for updates automatically",
                                "Silently checks GitHub Releases on launch and every 4 hours",
                                cfg.auto_update,
                                |u| u.change(|c| c.auto_update = !c.auto_update),
                                cx,
                            ))
                            .child(setting_toggle(
                                "Install updates at tray startup",
                                "Check for updates and install before you open Lena",
                                cfg.auto_update && cfg.auto_install,
                                |u| u.change(|c| {
                                    c.auto_install = !(c.auto_update && c.auto_install);
                                    c.auto_update |= c.auto_install;
                                }),
                                cx,
                            ))
                            .child(setting_row(
                                "GitHub repository",
                                "Releases, changelog, and Windows installer",
                                row()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .font_family("Consolas")
                                            .text_size(px(12.))
                                            .text_color(rgb(TEXT_2))
                                            .child(repo),
                                    )
                                    .child(tonal_btn(
                                        "GitHub",
                                        false,
                                        move |_| platform::open_url(&open_repo),
                                        cx,
                                    ))
                                    .child(tonal_btn(
                                        "Releases",
                                        false,
                                        move |_| platform::open_url(&open_releases),
                                        cx,
                                    )),
                            ))
                            .child(setting_row(
                                "Install method",
                                "Downloads only lena.exe, verifies SHA-256, and restarts cleanly without touching clips or FFmpeg tools",
                                div()
                                    .font_family("Consolas")
                                    .text_size(px(11.5))
                                    .text_color(rgb(DIM))
                                    .child("WinHTTP · SHA-256"),
                            )),
                    )
            }
            // 0: Recording
            _ => {
                let mut presets = seg_track();
                for (name, h, f, b) in [
                    ("Economy", 720, 30, 5),
                    ("Balanced", 1080, 60, 15),
                    ("Ultra", 1440, 60, 30),
                    ("Motion", 1080, 120, 50),
                ] {
                    presets = presets.child(seg_item(
                        name,
                        (cfg.height, cfg.fps, cfg.rate) == (h, f, b),
                        move |u| {
                            u.change(|c| {
                                c.height = h;
                                c.fps = f;
                                c.rate = b;
                            });
                        },
                        cx,
                    ));
                }

                let mut display_tray = seg_track();
                let disp_count = self.monitors.len().max(1);
                for i in 0..disp_count {
                    let text = if let Some((mw, mh)) = self.monitors.get(i) {
                        format!("{} ({}×{})", i + 1, mw, mh)
                    } else {
                        (i + 1).to_string()
                    };
                    display_tray = display_tray.child(seg_item(
                        text,
                        cfg.monitor == i as u32,
                        move |u| u.change(|c| c.monitor = i as u32),
                        cx,
                    ));
                }

                macro_rules! choice_seg {
                    ($key:ident, $values:expr, $unit:expr) => {{
                        let mut r = seg_track();
                        for v in $values {
                            r = r.child(seg_item(
                                format!("{}{}", v, $unit),
                                cfg.$key == v,
                                move |u| u.change(|c| c.$key = v),
                                cx,
                            ));
                        }
                        r
                    }};
                }

                let mut enc_tray = seg_track();
                for (i, v) in ["Auto", "NVENC", "AMD", "Intel", "CPU"]
                    .into_iter()
                    .enumerate()
                {
                    enc_tray = enc_tray.child(seg_item(
                        v,
                        cfg.encoder == i,
                        move |u| u.change(|c| c.encoder = i),
                        cx,
                    ));
                }

                let pipe_seg = seg_track()
                    .child(seg_item(
                        "Zero-copy D3D11",
                        cfg.hw_capture,
                        |u| u.change(|c| c.hw_capture = true),
                        cx,
                    ))
                    .child(seg_item(
                        "FFmpeg fallback",
                        !cfg.hw_capture,
                        |u| u.change(|c| c.hw_capture = false),
                        cx,
                    ));

                let mut exp_quality = seg_track();
                for (i, v) in ["High", "Balanced", "Compact"].into_iter().enumerate() {
                    exp_quality = exp_quality.child(seg_item(
                        v,
                        self.prefs.quality == i,
                        move |u| {
                            u.prefs.quality = i;
                            u.prefs.save();
                        },
                        cx,
                    ));
                }

                let mut exp_aspect = seg_track();
                for (i, v) in ["16:9", "9:16", "1:1"].into_iter().enumerate() {
                    exp_aspect = exp_aspect.child(seg_item(
                        v,
                        self.prefs.aspect == i,
                        move |u| {
                            u.prefs.aspect = i;
                            u.prefs.save();
                        },
                        cx,
                    ));
                }

                col()
                    .gap(px(22.))
                    .child(
                        col()
                            .gap_0()
                            .child(heading("Video capture").pb(px(2.)))
                            .child(label("Changes apply immediately on the next 2-second segment.").pb(px(6.)))
                            .child(setting_row("Quick preset", "Sets resolution, fps, and bitrate together", presets))
                            .child(setting_row("Display", "", display_tray))
                            .child(setting_row(
                                "Resolution",
                                "",
                                choice_seg!(height, [720, 1080, 1440, 2160], "p"),
                            ))
                            .child(setting_row(
                                "Frame rate",
                                "",
                                choice_seg!(fps, [24, 30, 60, 90, 120], ""),
                            ))
                            .child(setting_row(
                                "Bitrate",
                                "Maximum Mbps for VBR/CBR capture",
                                choice_seg!(rate, [5, 10, 15, 20, 30, 50], " Mbps"),
                            ))
                            .child(setting_row("Encoder", "", enc_tray))
                            .child(setting_row(
                                "Capture pipeline",
                                "Zero-copy D3D11 + Media Foundation keeps GPU usage under 2%",
                                pipe_seg,
                            )),
                    )
                    .child(
                        col()
                            .gap_0()
                            .child(heading("History & behavior").pb(px(4.)))
                            .child(setting_row(
                                "Rewind window",
                                "",
                                choice_seg!(hours, [1, 3, 6, 12, 24], "h"),
                            ))
                            .child(setting_row(
                                "Live preview fps",
                                "Only active while viewing Rewind Live",
                                choice_seg!(preview_fps, [5, 10, 15, 24, 30], ""),
                            ))
                            .child(setting_toggle(
                                "Storage saver",
                                "Quality-based VBR shrinks static scenes without dropping frames",
                                cfg.eco,
                                |u| u.change(|c| c.eco = !c.eco),
                                cx,
                            ))
                            .child(setting_toggle(
                                "Hide cursor",
                                "Excludes the mouse pointer from captured desktop and gameplay",
                                cfg.hide_cursor,
                                |u| u.change(|c| c.hide_cursor = !c.hide_cursor),
                                cx,
                            ))
                            .child(setting_toggle(
                                "Start with Windows",
                                "Launches Lena silently in the background when you sign in",
                                self.autostart,
                                |u| {
                                    let target = !u.autostart;
                                    if platform::set_autostart(target) {
                                        u.autostart = target;
                                    }
                                },
                                cx,
                            )),
                    )
                    .child(
                        col()
                            .gap_0()
                            .child(heading("Export defaults").pb(px(4.)))
                            .child(setting_row(
                                "Default MP4 quality",
                                "Used when exporting clips from the editor",
                                exp_quality,
                            ))
                            .child(setting_row(
                                "Default aspect ratio",
                                "Choose widescreen, vertical 9:16, or square 1:1 crop",
                                exp_aspect,
                            ))
                            .child(setting_toggle(
                                "Auto-copy saved clips",
                                "Places every newly exported clip onto your clipboard for instant paste",
                                cfg.auto_copy,
                                |u| u.change(|c| c.auto_copy = !c.auto_copy),
                                cx,
                            )),
                    )
            }
        };

        col()
            .size_full()
            .gap_0()
            .child(tabbar)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(
                        div()
                            .id("settings-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.settings_scroll)
                            .pr(px(10.))
                            .child(div().px(px(28.)).py(px(22.)).max_w(px(780.)).child(body)),
                    )
                    .child(self.v_scrollbar(2, self.settings_scroll.clone(), cx)),
            )
    }

    // -------------------------------------------------------------------------
    // Rewind & Clip Editor — Docked Studio NLE
    // -------------------------------------------------------------------------
    fn studio(&mut self, s: &State, w: f32, cx: &mut Context<Self>) -> Div {
        let parts = if let Some(p) = &self.selected {
            std::slice::from_ref(p)
        } else {
            &s.parts
        };
        let end = parts.last().map_or_else(now, |p| p.end);
        let first = parts.first().map_or(end - 60000, |p| p.start);
        let pos = if self.live {
            end
        } else {
            s.pos.clamp(first, end)
        };
        let scales = [60000, 300000, 3600000, 21600000, 86400000, i64::MAX];
        let length = self
            .wheel
            .unwrap_or(scales[self.zoom])
            .min(end - first)
            .max(1);
        let start = if self.drag != 0 && self.anchor > 0 {
            self.anchor
        } else {
            (pos - length / 2).max(first).min(end - length)
        };
        if self.live {
            self.b = end;
            self.a = if parts.is_empty() {
                end
            } else {
                (end - 30000).max(first)
            };
        }

        // Cinema video viewport (full-bleed obsidian well)
        let mut viewer = col()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .bg(rgb(CANVAS))
            .items_center()
            .justify_center();

        if let Some(pic) = self.shown.clone() {
            viewer = viewer.child(
                img(pic)
                    .absolute()
                    .size_full()
                    .object_fit(ObjectFit::Contain),
            );
        } else if self.live && !s.cfg.enabled && !parts.is_empty() {
            let p = parts.last().unwrap();
            let from = self.a;
            let thumb = p.thumb_path();
            let mut poster = div().absolute().size_full().bg(rgb(CANVAS));
            if p.has_thumb() && thumb.exists() {
                poster = poster.child(
                    img(thumb)
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                        .opacity(0.38),
                );
            }
            viewer = viewer
                .child(poster)
                .child(
                    col()
                        .relative()
                        .items_center()
                        .gap(px(12.))
                        .cursor_pointer()
                        .child(
                            div()
                                .size(px(56.))
                                .rounded_full()
                                .bg(rgb(TEXT))
                                .text_color(rgb(CANVAS))
                                .flex()
                                .items_center()
                                .justify_center()
                                .hover(|d| d.bg(rgb(accent())))
                                .child(glyph(0xe768).text_size(px(22.)).ml(px(2.))),
                        )
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .text_size(px(14.))
                                .text_color(rgb(TEXT))
                                .child("Replay selection"),
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |u, _, _, cx| {
                                u.seek(from, true);
                                cx.notify();
                            }),
                        ),
                )
                .child(
                    col()
                        .absolute()
                        .left(px(20.))
                        .bottom(px(18.))
                        .gap(px(2.))
                        .child(heading(p.app.clone()))
                        .child(
                            div()
                                .font_family("Consolas")
                                .text_size(px(12.))
                                .text_color(rgb(TEXT_2))
                                .child(format!("{} – {}", clock(from), clock(end))),
                        ),
                );
        } else if let Some(clip) = &self.selected
            && clip.has_thumb()
            && clip.thumb_path().exists()
        {
            viewer = viewer.child(
                div().absolute().size_full().child(crate::thumbs::thumb(
                    clip.thumb_path(),
                    crate::thumbs::Fit::Contain,
                    0.,
                )),
            );
        } else {
            viewer = viewer
                .gap(px(10.))
                .child(glyph(0xe714).text_size(px(28.)).text_color(rgb(DIM)))
                .child(heading(if !self.live {
                    "Loading preview…".into()
                } else if s.cfg.enabled {
                    s.status.clone()
                } else {
                    "Capture is paused".into()
                }))
                .when(self.live && !s.cfg.enabled, |d| {
                    d.child(label(format!(
                        "Continuously buffer up to {} hours of desktop history.",
                        s.cfg.hours
                    )))
                    .child(div().pt(px(4.)).child(primary_btn(
                        "Start recording",
                        0xe7c8,
                        |u| u.change(|c| c.enabled = true),
                        cx,
                    )))
                });
        }

        // Aspect crop guide overlay
        if self.prefs.aspect != 0 && self.shown.is_some() {
            let aspect = self.prefs.aspect;
            let tint = accent();
            viewer = viewer
                .child(
                    canvas(
                        |_, _, _| (),
                        move |b, _, window, _| {
                            let bw = f32::from(b.size.width);
                            let bh = f32::from(b.size.height);
                            let vw = bw.min(bh * 16. / 9.);
                            let vh = vw * 9. / 16.;
                            let cw = if aspect == 1 {
                                (vh * 9. / 16.).min(vw)
                            } else {
                                vh.min(vw)
                            };
                            let vx = f32::from(b.origin.x) + (bw - vw) * 0.5;
                            let vy = f32::from(b.origin.y) + (bh - vh) * 0.5;
                            let cx0 = f32::from(b.origin.x) + (bw - cw) * 0.5;
                            let side_w = (cx0 - vx).max(0.);
                            if side_w > 1. {
                                window.paint_quad(gpui::fill(
                                    Bounds::new(point(px(vx), px(vy)), size(px(side_w), px(vh))),
                                    rgba(0x05060ab4),
                                ));
                                window.paint_quad(gpui::fill(
                                    Bounds::new(
                                        point(px(cx0 + cw), px(vy)),
                                        size(px(side_w), px(vh)),
                                    ),
                                    rgba(0x05060ab4),
                                ));
                            }
                            let mut border = PathBuilder::stroke(px(1.5));
                            border.move_to(point(px(cx0), px(vy)));
                            border.line_to(point(px(cx0 + cw), px(vy)));
                            border.line_to(point(px(cx0 + cw), px(vy + vh)));
                            border.line_to(point(px(cx0), px(vy + vh)));
                            border.line_to(point(px(cx0), px(vy)));
                            if let Ok(path) = border.build() {
                                window.paint_path(path, rgba((tint << 8) | 0xcc));
                            }
                        },
                    )
                    .absolute()
                    .size_full(),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(12.))
                        .right(px(12.))
                        .bg(rgba(0x090a0cd8))
                        .border_1()
                        .border_color(soft(0x88))
                        .rounded(px(6.))
                        .px(px(8.))
                        .py(px(3.))
                        .font_family("Consolas")
                        .text_size(px(11.))
                        .text_color(rgb(accent()))
                        .child(if self.prefs.aspect == 1 {
                            "9:16"
                        } else {
                            "1:1"
                        }),
                );
        }

        // Clip playback overlay vs Rewind status badge
        if let Some(clip) = &self.selected {
            let copy = clip.path.clone();
            let play = !s.playing;
            let resume = if pos >= end - 120 { first } else { pos };
            let progress = (pos - first) as f32 / (end - first).max(1) as f32;
            let bounds = std::rc::Rc::new(std::cell::Cell::new((0f32, 1f32)));
            let measured = bounds.clone();
            let seekbar = div()
                .w_full()
                .h(px(34.))
                .flex_shrink_0()
                .occlude()
                .cursor_pointer()
                .child(
                    canvas(
                        |_, _, _| (),
                        move |b, _, win, _| {
                            let width = f32::from(b.size.width).max(1.);
                            measured.set((b.origin.x.into(), width));
                            let origin = b.origin + point(px(0.), px(15.));
                            win.paint_quad(
                                gpui::fill(
                                    Bounds::new(origin, size(px(width), px(3.5))),
                                    rgba(0xffffff40),
                                )
                                .corner_radii(px(2.)),
                            );
                            win.paint_quad(
                                gpui::fill(
                                    Bounds::new(origin, size(px(width * progress), px(3.5))),
                                    rgb(accent()),
                                )
                                .corner_radii(px(2.)),
                            );
                            win.paint_quad(
                                gpui::fill(
                                    Bounds::new(
                                        origin + point(px(width * progress - 5.5), px(-3.75)),
                                        size(px(11.), px(11.)),
                                    ),
                                    rgb(TEXT),
                                )
                                .corner_radii(px(5.5)),
                            );
                        },
                    )
                    .size_full(),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |u, e: &MouseDownEvent, _, cx| {
                        let (x, w) = bounds.get();
                        cx.stop_propagation();
                        u.begin_seek(SeekTrack { left: x, width: w, start: first,
                            length: end - first, resume: !play }, e.position.x.into(), false);
                        cx.notify();
                    }),
                );

            viewer = viewer
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom(px(74.))
                        .w_full()
                        .cursor_pointer()
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(play, |d| {
                            d.child(
                                div()
                                    .size(px(56.))
                                    .rounded_full()
                                    .bg(rgba(0x090a0cc8))
                                    .border_1()
                                    .border_color(hairline_strong())
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(glyph(0xe768).text_size(px(22.)).ml(px(2.))),
                            )
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |u, _, _, cx| {
                                u.seek(resume, play);
                                cx.notify();
                            }),
                        ),
                )
                .child(
                    col()
                        .absolute()
                        .bottom_0()
                        .w_full()
                        .bg(rgba(0x090a0cd6))
                        .px(px(16.))
                        .pt(px(2.))
                        .pb(px(8.))
                        .gap_0()
                        .child(seekbar)
                        .child(
                            row()
                                .child(
                                    div()
                                        .size(px(26.))
                                        .rounded(px(6.))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .hover(|d| d.bg(hover_fill()))
                                        .child(
                                            glyph(if play { 0xe768 } else { 0xe769 })
                                                .text_size(px(14.)),
                                        )
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |u, _, _, cx| {
                                                u.seek(resume, play);
                                                cx.notify();
                                            }),
                                        ),
                                )
                                .child(
                                    div()
                                        .font_family("Consolas")
                                        .text_size(px(12.))
                                        .text_color(rgb(TEXT))
                                        .child(format!(
                                            "{} / {}",
                                            video_time(pos - first),
                                            video_time(end - first)
                                        )),
                                )
                                .child(fill())
                                .child(ghost_btn(
                                    "Copy clip",
                                    false,
                                    move |u| u.copy_clip(&copy),
                                    cx,
                                ))
                                .child(ghost_btn(
                                    if self.prefs.hide_mix {
                                        "Inspector"
                                    } else {
                                        "Theater"
                                    },
                                    false,
                                    |u| {
                                        u.prefs.hide_mix = !u.prefs.hide_mix;
                                        u.prefs.save();
                                    },
                                    cx,
                                )),
                        ),
                );
        } else {
            viewer = viewer.child(
                row()
                    .absolute()
                    .top(px(12.))
                    .left(px(12.))
                    .gap(px(6.))
                    .bg(rgba(0x090a0cd0))
                    .border_1()
                    .border_color(hairline())
                    .rounded(px(6.))
                    .px(px(8.))
                    .py(px(3.))
                    .text_size(px(11.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(TEXT))
                    .child(div().size(px(6.)).rounded_full().bg(rgb(if !self.live {
                        accent()
                    } else if s.live.is_some() {
                        LIVE_RED
                    } else {
                        DIM
                    })))
                    .child(if !self.live {
                        "Playback"
                    } else if s.live.is_some() {
                        "Live"
                    } else {
                        "Standby"
                    }),
            );
        }

        // Right Docked Inspector (seamless hairline separation — zero floating box waste)
        let inspector_w = 276f32;
        let mut tabs = row()
            .gap(px(2.))
            .bg(rgb(CANVAS))
            .border_1()
            .border_color(hairline())
            .p(px(2.))
            .rounded(px(8.));
        for (i, t) in ["Mixer", "Clipping", "Export"].into_iter().enumerate() {
            tabs = tabs.child(
                seg_item(
                    t,
                    self.prefs.side == i,
                    move |u| {
                        u.prefs.side = i;
                        u.prefs.save();
                    },
                    cx,
                )
                .flex_1(),
            );
        }

        let clip_streams = self
            .selected
            .as_ref()
            .map_or(4u8, |p| p.streams.min(4));

        let mut inspector = col()
            .w(px(inspector_w))
            .flex_shrink_0()
            .h_full()
            .p(px(14.))
            .gap(px(14.))
            .bg(rgb(SHELL))
            .border_l_1()
            .border_color(hairline())
            .child(tabs);

        if self.prefs.side == 0 {
            if clip_streams == 0 {
                inspector = inspector
                    .child(
                        col()
                            .p(px(12.))
                            .rounded(px(8.))
                            .bg(rgb(SURFACE))
                            .gap(px(4.))
                            .child(muted("No audio stream"))
                            .child(label("This imported video has no audio track.")),
                    )
                    .child(fill());
            } else {
                let track_defs: &[(&str, u32, u32)] = if clip_streams == 1 {
                    &[("Clip audio", 0x60a5fa, 0xe767)]
                } else {
                    &[
                        ("Game & desktop", 0x60a5fa, 0xe7fc),
                        ("Discord", 0xf87171, 0xe8bd),
                        ("Spotify", 0x34d399, 0xe8d6),
                        ("Microphone", 0xfbbf24, 0xe720),
                    ]
                };

                for (i, &(name, color, icon_code)) in track_defs
                    .iter()
                    .take(clip_streams as usize)
                    .enumerate()
                {
                    let v = self.vol[i];
                    let meter = if s.live.is_some() && self.selected.is_none() {
                        s.peaks[i]
                    } else {
                        0.
                    };
                    let muted_track = v == 0;
                    let slider_bounds = std::rc::Rc::new(std::cell::Cell::new((0f32, 1f32)));
                    let slider_measure = slider_bounds.clone();
                    let slider_down = slider_bounds.clone();
                    let frac = (v as f32 / 100.).clamp(0., 1.);

                    let slider = div()
                        .w_full()
                        .h(px(18.))
                        .cursor_pointer()
                        .child(
                            canvas(
                                |_, _, _| (),
                                move |b, _, win, _| {
                                    let w = f32::from(b.size.width).max(1.);
                                    slider_measure.set((f32::from(b.origin.x), w));
                                    let cy = b.origin.y + px(7.);
                                    win.paint_quad(
                                        gpui::fill(
                                            Bounds::new(point(b.origin.x, cy), size(px(w), px(4.))),
                                            rgb(SURFACE_2),
                                        )
                                        .corner_radii(px(2.)),
                                    );
                                    if frac > 0. {
                                        win.paint_quad(
                                            gpui::fill(
                                                Bounds::new(
                                                    point(b.origin.x, cy),
                                                    size(px(w * frac), px(4.)),
                                                ),
                                                if muted_track {
                                                    rgba((color << 8) | 80)
                                                } else {
                                                    rgb(color)
                                                },
                                            )
                                            .corner_radii(px(2.)),
                                        );
                                    }
                                    let tx = (w * frac).clamp(5.5, (w - 5.5).max(5.5));
                                    win.paint_quad(
                                        gpui::fill(
                                            Bounds::new(
                                                point(b.origin.x + px(tx - 5.5), cy - px(3.5)),
                                                size(px(11.), px(11.)),
                                            ),
                                            rgb(TEXT),
                                        )
                                        .corner_radii(px(5.5)),
                                    );
                                },
                            )
                            .size_full(),
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |u, e: &MouseDownEvent, _, cx| {
                                let (ox, ow) = slider_down.get();
                                let pct = ((((f32::from(e.position.x) - ox) / ow).clamp(0., 1.))
                                    * 100.)
                                    .round() as u32;
                                u.vol_drag = true;
                                u.volume(i, pct, pos, false);
                                cx.notify();
                            }),
                        )
                        .on_mouse_move(cx.listener(move |u, e: &MouseMoveEvent, _, cx| {
                            if e.pressed_button == Some(MouseButton::Left) {
                                let (ox, ow) = slider_bounds.get();
                                let pct = ((((f32::from(e.position.x) - ox) / ow).clamp(0., 1.))
                                    * 100.)
                                    .round() as u32;
                                if u.vol[i] != pct {
                                    u.vol_drag = true;
                                    u.volume(i, pct, pos, false);
                                    cx.notify();
                                }
                            }
                        }));

                    inspector = inspector.child(
                        col()
                            .gap(px(5.))
                            .pb(px(10.))
                            .border_b_1()
                            .border_color(hairline())
                            .child(
                                row()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .size(px(24.))
                                            .rounded(px(6.))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .bg(if muted_track {
                                                rgb(SURFACE)
                                            } else {
                                                rgba((color << 8) | 26)
                                            })
                                            .text_color(rgb(if muted_track { DIM } else { color }))
                                            .cursor_pointer()
                                            .child(
                                                glyph(if muted_track { 0xe74f } else { icon_code })
                                                    .text_size(px(13.)),
                                            )
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |u, _, _, cx| {
                                                    u.volume(
                                                        i,
                                                        if v == 0 { 100 } else { 0 },
                                                        pos,
                                                        true,
                                                    );
                                                    cx.notify();
                                                }),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(rgb(if muted_track { DIM } else { TEXT }))
                                            .child(name),
                                    )
                                    .child(fill())
                                    .child(
                                        div()
                                            .font_family("Consolas")
                                            .text_size(px(11.5))
                                            .text_color(rgb(DIM))
                                            .child(if muted_track {
                                                "Muted".into()
                                            } else {
                                                format!("{v}%")
                                            }),
                                    ),
                            )
                            .child(slider)
                            .when(self.selected.is_none(), |c| {
                                c.child(
                                    div()
                                        .h(px(2.5))
                                        .w_full()
                                        .rounded_full()
                                        .bg(rgb(CANVAS))
                                        .overflow_hidden()
                                        .child(
                                            div()
                                                .h_full()
                                                .w(relative(meter))
                                                .rounded_full()
                                                .bg(rgb(color)),
                                        ),
                                )
                            }),
                    );
                }

                if clip_streams == 1 {
                    inspector = inspector.child(label(
                        "Single-track clip. Lena recordings capture 4 separate app audio tracks.",
                    ));
                }

                inspector = inspector.child(fill()).child(
                    row()
                        .pt(px(8.))
                        .border_t_1()
                        .border_color(hairline())
                        .when(self.selected.is_none(), |r| {
                            r.child(tonal_btn(
                                if s.audio_error {
                                    "Audio issue"
                                } else if s.cfg.mic {
                                    "Mic on"
                                } else {
                                    "Mic off"
                                },
                                s.cfg.mic && !s.audio_error,
                                |u| u.change(|c| c.mic = !c.mic),
                                cx,
                            ))
                        })
                        .child(fill())
                        .child(ghost_btn(
                            "Reset",
                            false,
                            move |u| {
                                u.vol = [100; 4];
                                u.volume(0, 100, pos, true);
                            },
                            cx,
                        )),
                );
            }
        } else if self.prefs.side == 1 {
            let mut items = col().gap(px(6.));
            for &(key, sec) in &s.cfg.keys {
                items = items.child(
                    row()
                        .px(px(10.))
                        .py(px(7.))
                        .rounded(px(7.))
                        .bg(rgb(SURFACE))
                        .border_1()
                        .border_color(hairline())
                        .cursor_pointer()
                        .hover(|d| d.bg(rgb(SURFACE_2)))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .text_color(rgb(TEXT))
                                .child(format!("Save last {sec}s")),
                        )
                        .child(fill())
                        .child(keycap(key_name(key)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |u, _, _, cx| {
                                let mut s = u.data.lock().unwrap();
                                if s.cfg.enabled {
                                    s.queue_clip(sec);
                                } else {
                                    s.notice = "Start recording to use quick clips".into();
                                }
                                cx.notify();
                            }),
                        ),
                );
            }
            inspector = inspector
                .child(div().id("quick").flex_1().overflow_y_scroll().child(items))
                .child(tonal_btn(
                    "Edit shortcuts",
                    false,
                    |u| {
                        u.reset(2);
                        u.section = 2;
                    },
                    cx,
                ));
        } else {
            let mut aspects = col().gap(px(6.));
            for (i, (title_s, sub)) in [
                ("Original (16:9)", "Full source resolution"),
                ("Vertical (9:16)", "Center crop for Shorts / TikTok"),
                ("Square (1:1)", "Center crop for feeds"),
            ]
            .into_iter()
            .enumerate()
            {
                let on = self.prefs.aspect == i;
                aspects = aspects.child(
                    col()
                        .px(px(10.))
                        .py(px(8.))
                        .gap(px(1.))
                        .rounded(px(8.))
                        .cursor_pointer()
                        .bg(if on { rgb(SURFACE_2) } else { rgb(SURFACE) })
                        .border_1()
                        .border_color(if on { soft(0x99) } else { hairline() })
                        .hover(|d| d.bg(rgb(SURFACE_2)))
                        .child(
                            div()
                                .text_size(px(12.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(if on { TEXT } else { TEXT_2 }))
                                .child(title_s),
                        )
                        .child(label(sub))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |u, _, _, cx| {
                                u.prefs.aspect = i;
                                u.prefs.save();
                                cx.notify();
                            }),
                        ),
                );
            }

            let mut qual = row()
                .gap(px(2.))
                .bg(rgb(CANVAS))
                .border_1()
                .border_color(hairline())
                .p(px(2.))
                .rounded(px(8.));
            for (i, t) in ["High", "Medium", "Small"].into_iter().enumerate() {
                qual = qual.child(
                    seg_item(
                        t,
                        self.prefs.quality == i,
                        move |u| {
                            u.prefs.quality = i;
                            u.prefs.save();
                        },
                        cx,
                    )
                    .flex_1(),
                );
            }

            let mut target_seg = row()
                .gap(px(2.))
                .bg(rgb(CANVAS))
                .border_1()
                .border_color(hairline())
                .p(px(2.))
                .rounded(px(8.));
            for (mb, lbl) in [(0u32, "Auto"), (10, "10 MB"), (25, "25 MB"), (50, "50 MB")] {
                target_seg = target_seg.child(
                    seg_item(
                        lbl,
                        self.prefs.target_mb == mb,
                        move |u| {
                            u.prefs.target_mb = mb;
                            u.prefs.save();
                        },
                        cx,
                    )
                    .flex_1(),
                );
            }

            inspector = inspector
                .child(
                    col()
                        .gap(px(6.))
                        .child(muted("MP4 framing"))
                        .child(aspects),
                )
                .child(
                    col()
                        .gap(px(6.))
                        .child(muted("File size target (Discord)"))
                        .child(target_seg)
                        .child(label(if self.prefs.target_mb > 0 {
                            format!(
                                "Fits cleanly under {} MB for direct Discord upload.",
                                self.prefs.target_mb
                            )
                        } else {
                            "Uses quality CRF below without a size cap.".into()
                        })),
                )
                .when(self.prefs.target_mb == 0, |c| {
                    c.child(
                        col()
                            .gap(px(6.))
                            .child(muted("Export quality"))
                            .child(qual),
                    )
                })
                .child(fill())
                .child(label(
                    "Exports apply your current audio mix, trim points, cut segment, and clip title.",
                ));
        }

        // Timeline transport bar
        let mut controls = if let Some(clip) = &self.selected {
            let clip_path = clip.path.clone();
            let clip_name = self.display_name(clip);
            let editing_this = self.edit.as_ref() == Some(&clip.path);
            let frame_ms = (1000 / s.cfg.fps.clamp(15, 120) as i64).max(16);
            let mut speeds = row()
                .gap(px(1.))
                .bg(rgb(CANVAS))
                .border_1()
                .border_color(hairline())
                .p(px(2.))
                .rounded(px(7.));
            for (sp, lbl) in [
                (0.25f32, "0.25×"),
                (0.5, "0.5×"),
                (1.0, "1×"),
                (1.5, "1.5×"),
                (2.0, "2×"),
            ] {
                speeds = speeds.child(
                    seg_item(
                        lbl,
                        (self.speed - sp).abs() < 0.01,
                        move |u| {
                            u.speed = sp;
                            let (playing, cur) = {
                                let s = u.data.lock().unwrap();
                                (s.playing, s.pos)
                            };
                            if playing {
                                u.seek(cur, true);
                            }
                        },
                        cx,
                    )
                    .h(px(22.))
                    .px(px(6.)),
                );
            }
            let title_ctrl = if editing_this {
                row()
                    .gap(px(5.))
                    .child(
                        div()
                            .w(px(210.))
                            .px(px(8.))
                            .py(px(3.))
                            .rounded(px(6.))
                            .bg(rgb(CANVAS))
                            .border_1()
                            .border_color(soft(0x99))
                            .truncate()
                            .text_size(px(12.5))
                            .text_color(rgb(TEXT))
                            .child(format!("{}│", self.draft)),
                    )
                    .child(tonal_btn("Save", true, |u| u.finish_text(), cx).h(px(24.)).px(px(8.)))
                    .child(ghost_btn("Reset", false, |u| u.reset_clip_title(), cx).h(px(24.)).px(px(6.)))
                    .child(ghost_btn("×", false, |u| u.edit = None, cx).h(px(24.)).px(px(6.)))
            } else {
                row()
                    .gap(px(5.))
                    .px(px(6.))
                    .h(px(26.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|d| d.bg(hover_fill()))
                    .child(
                        div()
                            .truncate()
                            .max_w(px(210.))
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(TEXT))
                            .child(clip_name.clone()),
                    )
                    .child(glyph(0xe70f).text_size(px(11.)).text_color(rgb(DIM)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |u, _, _, cx| {
                            u.edit = Some(clip_path.clone());
                            u.draft = clip_name.clone();
                            u.search = false;
                            u.creating = false;
                            cx.notify();
                        }),
                    )
            };
            row()
                .h(px(34.))
                .gap(px(6.))
                .child(ghost_btn("‹ Library", false, |u| u.reset(1), cx))
                .child(title_ctrl)
                .child(fill())
                .child(
                    ghost_btn(
                        "‹1f",
                        false,
                        move |u| u.seek((pos - frame_ms).max(first), false),
                        cx,
                    )
                    .px(px(6.)),
                )
                .child(
                    ghost_btn(
                        "1f›",
                        false,
                        move |u| u.seek((pos + frame_ms).min(end - 50), false),
                        cx,
                    )
                    .px(px(6.)),
                )
                .child(speeds)
        } else {
            row()
                .h(px(34.))
                .gap(px(4.))
                .child(ghost_btn(
                    "−5s",
                    false,
                    move |u| u.seek((pos - 5000).max(first), false),
                    cx,
                ))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(30.))
                        .rounded_full()
                        .cursor_pointer()
                        .bg(rgb(TEXT))
                        .text_color(rgb(CANVAS))
                        .hover(|d| d.bg(rgb(accent())))
                        .child(glyph(if s.playing { 0xe769 } else { 0xe768 }).text_size(px(13.)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |u, _, _, cx| {
                                u.seek(if pos >= end - 100 { u.a } else { pos }, !s_playing(u));
                                cx.notify();
                            }),
                        ),
                )
                .child(ghost_btn(
                    "+5s",
                    false,
                    move |u| u.seek((pos + 5000).min(end - 100), false),
                    cx,
                ))
                .child(
                    div()
                        .px(px(8.))
                        .font_family("Consolas")
                        .text_size(px(13.))
                        .text_color(rgb(TEXT))
                        .child(clock(pos)),
                )
                .child(ghost_btn(
                    if s.live.is_some() { "Live" } else { "Latest" },
                    self.live,
                    |u| u.reset(0),
                    cx,
                ))
                .child(fill())
        };

        for (id, dir) in [(0xe76b, -1), (0xe7c1, 0), (0xe76c, 1)] {
            let marked = self.prefs.marks.iter().any(|m| (m - pos).abs() < 500);
            controls = controls.child(
                row()
                    .px(px(8.))
                    .h(px(26.))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .text_size(px(12.))
                    .text_color(rgb(if dir == 0 && marked {
                        accent()
                    } else {
                        TEXT_2
                    }))
                    .hover(|d| d.bg(hover_fill()).text_color(rgb(TEXT)))
                    .child(glyph(id).text_size(px(12.)))
                    .when(dir == 0, |d| d.child(if marked { "Unmark" } else { "Mark" }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |u, _, _, cx| {
                            if dir == 0 {
                                u.mark(pos);
                            } else {
                                u.jump(dir > 0, pos, first, end);
                            }
                            cx.notify();
                        }),
                    ),
            );
        }

        controls = controls.child(fill());

        let mut zoom_track = row()
            .gap(px(2.))
            .bg(rgb(CANVAS))
            .border_1()
            .border_color(hairline())
            .p(px(2.))
            .rounded(px(7.));
        for (i, t) in ["1m", "5m", "1h", "6h", "24h"].iter().enumerate() {
            if scales[i] < end - first {
                zoom_track = zoom_track.child(
                    seg_item(
                        *t,
                        length == scales[i],
                        move |u| {
                            u.wheel = None;
                            u.zoom = i;
                        },
                        cx,
                    )
                    .h(px(22.))
                    .px(px(7.)),
                );
            }
        }
        zoom_track = zoom_track.child(
            seg_item(
                "Fit",
                length >= end - first,
                |u| {
                    u.wheel = None;
                    u.zoom = 5;
                },
                cx,
            )
            .h(px(22.))
            .px(px(7.)),
        );
        controls = controls.child(zoom_track);

        if self.selected.is_none() {
            controls = controls.child(ghost_btn(
                if self.prefs.hide_mix { "Inspector" } else { "Wide" },
                self.prefs.hide_mix,
                |u| {
                    u.prefs.hide_mix = !u.prefs.hide_mix;
                    u.prefs.save();
                },
                cx,
            ));
        }

        // Precision timeline width
        let deck_pad = 20f32;
        let width = (w - deck_pad * 2.).max(240.);
        let x = |t: i64| px((((t - start) as f32 / length as f32).clamp(0., 1.)) * width);

        // Measure the deck in window coordinates. The ruler, overview and strip share its width.
        let bounds = std::rc::Rc::new(std::cell::Cell::new((SIDEBAR_W + deck_pad, width)));
        let measured = bounds.clone();
        let track_at = move |start, length| {
            let (left, width) = bounds.get();
            SeekTrack { left, width, start, length, resume: false }
        };
        let overview_at = track_at.clone();
        let ruler_at = track_at.clone();
        let mut strip = div()
            .relative()
            .w_full()
            .h(px(64.))
            .rounded(px(9.))
            .border_1()
            .border_color(hairline())
            .bg(rgb(CANVAS))
            .overflow_hidden()
            .flex()
            .cursor_pointer();

        let sample = |p: &Part, t: i64| {
            let index = ((t - first) * 12 / (end - first).max(1)).clamp(0, 11) as usize;
            if let Some((_, frames)) = &self.strip
                && let Some(pic) = frames.lock().unwrap().get(index).cloned()
            {
                return div()
                    .overflow_hidden()
                    .child(img(pic).size_full().object_fit(ObjectFit::Cover));
            }
            div()
                .overflow_hidden()
                .child(crate::thumbs::thumb(p.thumb_path(), crate::thumbs::Fit::Cover, 0.))
        };

        let timestamp = |t: i64| {
            if self.selected.is_some() {
                format!(
                    "{}.{:01}",
                    video_time(t - first),
                    (t - first).max(0) / 100 % 10
                )
            } else {
                clock(t)
            }
        };

        let count = (width / 108.).ceil().max(1.) as i64;
        for i in 0..count {
            let t = start + i * length / count;
            let mut cell = div()
                .flex_1()
                .h_full()
                .overflow_hidden()
                .border_r_1()
                .border_color(rgb(CANVAS));
            if let Some(p) = parts
                .get(parts.partition_point(|p| p.end <= t))
                .filter(|p| p.start <= t + 100)
            {
                cell = cell.child(
                    sample(p, t).w_full().h(px(42.)),
                );
            }
            strip = strip.child(cell);
        }

        let wave = wave_bins(parts, start, length, (width / 3.).floor().max(1.) as usize);
        let tint = accent();
        let from = self.a;
        let to = self.b;
        let waveform = canvas(
            |_, _, _| (),
            move |b, _, win, _| {
                for (i, &level) in wave.iter().enumerate() {
                    let t = start + length * i as i64 / wave.len() as i64;
                    let height = 1. + (level as f32 / 255.) * 18.;
                    let color = if level == 0 {
                        0x262a33
                    } else if t >= from && t <= to {
                        tint
                    } else {
                        DIM
                    };
                    win.paint_quad(gpui::fill(
                        Bounds::new(
                            b.origin + point(px(i as f32 * 3.), px((21. - height) * 0.5)),
                            size(px(2.), px(height)),
                        ),
                        rgb(color),
                    ));
                }
            },
        )
        .absolute()
        .left_0()
        .bottom_0()
        .w_full()
        .h(px(21.));
        strip = strip.child(waveform).child(
            canvas(|_, _, _| (), move |b, _, _, _| {
                measured.set((b.origin.x.into(), b.size.width.into()));
            }).absolute().size_full()
        );

        let mut sessions: Vec<(i64, i64, u32)> = vec![];
        for p in parts {
            if let Some(last) = sessions.last_mut()
                && p.start - last.1 < 1200
                && last.2 == session_color(&p.app)
            {
                last.1 = p.end;
            } else {
                sessions.push((p.start, p.end, session_color(&p.app)));
            }
        }

        let span = (end - first).max(1);
        let overview = div()
            .w_full()
            .relative()
            .h(px(26.))
            .py(px(6.))
            .rounded(px(4.))
            .bg(rgb(CANVAS))
            .border_1()
            .border_color(hairline())
            .cursor_pointer()
            .child(
                canvas(
                    |_, _, _| (),
                    move |b, _, win, _| {
                        let width = f32::from(b.size.width).max(1.);
                        let at = |time| width * (time - first) as f32 / span as f32;
                        for (a, z, color) in &sessions {
                            win.paint_quad(gpui::fill(
                                Bounds::new(
                                    b.origin + point(px(at(*a)), px(3.)),
                                    size(px((at(*z) - at(*a)).max(1.)), px(5.)),
                                ),
                                rgba((color << 8) | 175),
                            ));
                        }
                        win.paint_quad(gpui::fill(
                            Bounds::new(
                                b.origin + point(px(at(start)), px(0.)),
                                size(px((at(start + length) - at(start)).max(2.)), px(12.)),
                            ),
                            rgba(0xffffff24),
                        ));
                        win.paint_quad(gpui::fill(
                            Bounds::new(
                                b.origin + point(px(at(pos).min(width - 2.)), px(0.)),
                                size(px(2.), px(12.)),
                            ),
                            rgb(TEXT),
                        ));
                    },
                )
                .size_full(),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |u, e: &MouseDownEvent, _, cx| {
                    u.begin_seek(overview_at(first, span), e.position.x.into(), false);
                    cx.notify();
                }),
            );

        // Dim discarded footage, leaving the kept range clear.
        for (left, right) in [(start, self.a), (self.b, start + length)] {
            strip = strip.child(div().absolute().h_full().left(x(left))
                .w(x(right) - x(left)).bg(rgba(0x050511a8)));
        }
        // Trim range highlight + grab handles
        strip = strip.child(
            div()
                .absolute()
                .h_full()
                .left(x(self.a))
                .w(x(self.b) - x(self.a))
                .border_2()
                .border_color(rgb(accent()))
                .rounded(px(8.))
                .bg(rgba((accent() << 8) | 22)),
        );
        for (index, t) in [self.a, self.b].into_iter().enumerate() {
            if t >= start && t <= start + length {
                let grabbed = self.drag as usize == index + 1;
                let grip = if grabbed { 16. } else { 13. };
                strip = strip.child(
                    div()
                        .absolute()
                        .left((x(t) - px(grip / 2.)).clamp(px(0.), px(width - grip)))
                        .w(px(grip))
                        .h_full()
                        .rounded(px(5.))
                        .bg(rgb(if grabbed { TEXT } else { accent() }))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(div().w(px(2.)).h(px(16.)).rounded_full().bg(rgb(CANVAS))),
                );
            }
        }
        if let Some((a, b)) = self.cut {
            strip = strip.child(
                div()
                    .absolute()
                    .left(x(a))
                    .w(x(b.max(a)) - x(a))
                    .h_full()
                    .bg(rgba(0xf43f5e88)),
            );
        }
        strip = strip.child(
            div()
                .absolute()
                .left(x(pos) - px(1.))
                .w(px(2.))
                .h_full()
                .bg(rgb(TEXT)),
        );

        let lane = track_at.clone();
        strip = strip
            .on_scroll_wheel(cx.listener(move |u, e: &ScrollWheelEvent, _, cx| {
                let dy = f32::from(e.delta.pixel_delta(px(24.)).y);
                if dy.abs() > 0.1 && u.drag == 0 {
                    let scale =
                        (length as f64 * (-(dy.clamp(-120., 120.) as f64) * 0.008).exp()) as i64;
                    u.wheel = Some(scale.clamp(span.min(1000), span));
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |u, e: &MouseDownEvent, _, cx| {
                    u.begin_seek(lane(start, length), e.position.x.into(), true);
                    cx.notify();
                }),
            )
            .on_mouse_move(cx.listener(move |u, e: &MouseMoveEvent, _, cx| {
                u.hover = Some(track_at(start, length).time(e.position.x.into()));
                cx.notify();
            }));

        if self.selected.is_none() {
            let mut previous = "";
            let mut last_marker = start - 1000;
            for p in &parts[parts.partition_point(|p| p.end <= start)..] {
                if p.start > start + length {
                    break;
                }
                if previous != p.app && p.start > start && p.start - last_marker > length / 160 {
                    strip = strip.child(
                        div()
                            .absolute()
                            .left(x(p.start))
                            .top_0()
                            .w(px(3.))
                            .h(px(10.))
                            .bg(rgb(session_color(&p.app))),
                    );
                    last_marker = p.start;
                }
                previous = &p.app;
            }
            for p in s
                .clips
                .iter()
                .filter(|p| !p.imported && p.start >= start && p.start <= start + length)
            {
                strip = strip.child(
                    div()
                        .absolute()
                        .left(x(p.start) - px(3.5))
                        .bottom(px(4.))
                        .size(px(7.))
                        .rounded_full()
                        .bg(rgb(accent())),
                );
            }
        }

        for &t in self
            .prefs
            .marks
            .iter()
            .filter(|&&t| t >= start && t <= start + length)
        {
            strip = strip.child(
                div()
                    .absolute()
                    .left(x(t) - px(2.5))
                    .top_0()
                    .w(px(5.))
                    .h(px(16.))
                    .rounded_b(px(3.))
                    .bg(rgb(accent())),
            );
        }

        let mut timeline =
            div()
                .relative()
                .child(strip.id("timeline-strip").on_hover(cx.listener(
                    |u, over: &bool, _, cx| {
                        if !over && u.hover.take().is_some() {
                            cx.notify();
                        }
                    },
                )));

        if parts.is_empty() {
            timeline = timeline.child(
                row()
                    .absolute()
                    .size_full()
                    .justify_center()
                    .child(label("Recorded footage will appear here")),
            );
        }

        if let Some(t) = self.hover
            && let Some(p) = parts
                .get(parts.partition_point(|p| p.end <= t))
                .filter(|p| p.start <= t + 100)
        {
            timeline = timeline.child(
                col()
                    .absolute()
                    .bottom(px(74.))
                    .left((x(t) - px(88.)).max(px(0.)).min(px((width - 176.).max(0.))))
                    .w(px(176.))
                    .p(px(5.))
                    .rounded(px(9.))
                    .border_1()
                    .border_color(hairline_strong())
                    .bg(rgb(ELEVATED))
                    .shadow_lg()
                    .gap(px(4.))
                    .child(
                        sample(p, t).w_full().h(px(92.)).rounded(px(6.)),
                    )
                    .child(
                        row()
                            .px(px(3.))
                            .child(
                                div()
                                    .font_family("Consolas")
                                    .text_size(px(11.))
                                    .text_color(rgb(TEXT))
                                    .child(timestamp(t)),
                            )
                            .child(fill())
                            .child(label(p.app.clone()).truncate().max_w(px(92.))),
                    ),
            );
        }

        let still = parts
            .get(parts.partition_point(|p| p.start <= pos).saturating_sub(1))
            .cloned();
        let cut_ms = self
            .cut
            .filter(|(x, y)| *x > self.a && *y > *x && *y < self.b)
            .map_or(0, |(x, y)| y - x);
        let sel_label = if cut_ms > 0 {
            format!(
                "{:.1}s (−{:.1}s cut)",
                (self.b - self.a - cut_ms).max(0) as f64 / 1000.,
                cut_ms as f64 / 1000.
            )
        } else {
            format!("{:.1}s", (self.b - self.a).max(0) as f64 / 1000.)
        };

        let changed = self.selected.is_some() && (self.a > first || self.b < end);
        let trimming = self.trimming || changed || self.cut.is_some();
        let mut footer = row()
            .gap(px(6.))
            .child(tonal_btn(if trimming { "Reset trim" } else { "Trim clip" }, trimming,
                move |u| {
                    if trimming {
                        u.a = if u.selected.is_some() { first } else { (end - 30000).max(first) };
                        u.b = end;
                        u.cut = None;
                        u.trimming = false;
                    } else {
                        u.trimming = true;
                        u.live = false;
                        u.wheel = Some(if u.selected.is_some() { span } else { length });
                        u.seek(pos.clamp(u.a, u.b), false);
                    }
                }, cx))
            .child(tonal_btn(
                "Start here",
                false,
                move |u| {
                    u.live = false;
                    u.trimming = true;
                    u.a = pos.min(u.b - 100);
                    u.clamp_cut();
                    u.seek(u.a, false);
                },
                cx,
            ))
            .child(tonal_btn(
                "End here",
                false,
                move |u| {
                    u.live = false;
                    u.trimming = true;
                    u.b = pos.max(u.a + 100);
                    u.clamp_cut();
                    u.seek(u.b - 50, false);
                },
                cx,
            ))
            .child(
                div()
                    .px(px(6.))
                    .font_family("Consolas")
                    .text_size(px(12.))
                    .text_color(rgb(TEXT_2))
                    .child(sel_label),
            )
            .child(tonal_btn(
                match self.cut {
                    None => "Cut out",
                    Some((_, 0)) => "End cut",
                    _ => "Clear cut",
                },
                self.cut.is_some(),
                move |u| match u.cut {
                    None => {
                        if u.a < pos && pos < u.b {
                            u.cut = Some((pos, 0));
                        } else {
                            u.data.lock().unwrap().notice =
                                "Move playhead inside trim range to start a cut".into();
                        }
                    }
                    Some((t, 0)) => {
                        if pos > t && pos < u.b {
                            u.cut = Some((t, pos));
                        } else {
                            u.data.lock().unwrap().notice =
                                "Seek past cut start before ending cut".into();
                        }
                    }
                    _ => {
                        u.cut = None;
                    }
                },
                cx,
            ))
            .child(fill());

        if let Some(p) = still && w > 1000. {
            footer = footer.child(ghost_btn(
                "Save frame",
                false,
                move |u| media::still(u.data.clone(), p.clone(), pos),
                cx,
            ));
        }
        if parts.is_empty() {
            footer = footer.opacity(0.4);
        }
        if self.selected.is_none() && !trimming {
            footer = footer.child(tonal_btn("Save MKV", false, |u| u.save(media::SaveMode::Raw), cx));
        }
        if trimming {
            footer = footer.child(tonal_btn("Export MP4", false, |u| u.save(media::SaveMode::Export), cx))
                .child(primary_btn("Save trim as copy", 0xe74e, |u| u.save(media::SaveMode::Trim), cx));
        } else {
            footer = footer.child(primary_btn("Export MP4", 0xe74e, |u| u.save(media::SaveMode::Export), cx));
        }

        let deck = col()
            .flex_shrink_0()
            .px(px(deck_pad))
            .py(px(12.))
            .gap(px(8.))
            .bg(rgb(SHELL))
            .border_t_1()
            .border_color(hairline())
            .child(controls)
            .when(trimming, |d| d.child(row().child(muted("Drag the handles to trim. Saving a copy keeps the original unchanged."))
                .child(fill()).child(label(format!("{}  -  {}", timestamp(self.a), timestamp(self.b))))))
            .child({
                let mut ruler = div().relative().h(px(20.)).w_full();
                let n = (width / 135.).floor().max(1.) as i64;
                for j in 0..=n * 5 {
                    let t = start + j * length / (n * 5);
                    let offset = width * j as f32 / (n * 5) as f32;
                    ruler = ruler.child(
                        div()
                            .absolute()
                            .left(px(offset))
                            .bottom_0()
                            .w(px(1.))
                            .h(px(if j % 5 == 0 { 7. } else { 3.5 }))
                            .bg(rgb(MUTED)),
                    );
                    if j % 5 == 0 {
                        ruler = ruler.child(
                            div()
                                .font_family("Consolas")
                                .text_size(px(10.5))
                                .text_color(rgb(DIM))
                                .absolute()
                                .left(px((offset - 26.).clamp(0., (width - 52.).max(0.))))
                                .top_0()
                                .child(timestamp(t)),
                        );
                    }
                }
                ruler.cursor_pointer().on_mouse_down(MouseButton::Left,
                    cx.listener(move |u, e: &MouseDownEvent, _, cx| {
                        u.begin_seek(ruler_at(start, length), e.position.x.into(), false);
                        cx.notify();
                    }))
            })
            .child(timeline)
            .when(self.selected.is_none() && !parts.is_empty(), |d| {
                d.child(overview)
            })
            .child(footer);

        col()
            .size_full()
            .gap_0()
            .child(
                row()
                    .flex_1()
                    .min_h_0()
                    .gap_0()
                    .child(viewer)
                    .when(!self.prefs.hide_mix, |x| x.child(inspector)),
            )
            .child(deck)
    }
}

fn s_playing(u: &Studio) -> bool {
    u.data.lock().unwrap().playing
}

impl Render for Studio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.strip.as_ref().map(|v| &v.0) != self.selected.as_ref().map(|v| &v.path) {
            if let Some((_, old)) = self.strip.take() {
                for pic in old.lock().unwrap().drain(..) {
                    let _ = window.drop_image(pic);
                }
            }
            if let Some(p) = &self.selected
                && p.wave.is_empty()
                && p.streams > 0
            {
                import::ensure_waveform(self.data.clone(), p.clone());
            }
            self.strip = self
                .selected
                .as_ref()
                .map(|p| (p.path.clone(), media::filmstrip(p)));
        }

        crate::thumbs::sweep(window);
        self.last_render = Instant::now();
        self.last_rev = STATE_REV.load(Ordering::Relaxed);
        LIVE_VISIBLE.store(
            self.page == 0 && self.live && self.selected.is_none(),
            Ordering::Relaxed,
        );

        let data = self.data.clone();
        let s = data.lock().unwrap();
        if let Some(sel) = &mut self.selected
            && (sel.wave.is_empty() || sel.thumb.is_none())
            && let Some(fresh) = s.clips.iter().find(|c| c.path == sel.path)
        {
            if sel.wave.is_empty() && !fresh.wave.is_empty() {
                sel.wave = fresh.wave.clone();
            }
            if sel.thumb.is_none() && fresh.thumb.is_some() {
                sel.thumb = fresh.thumb.clone();
            }
        }
        let pic = if self.live && self.page == 0 {
            &s.live
        } else if self.page != 2 {
            &s.preview
        } else {
            &None
        };
        if self.shown.as_ref().map(|p| p.id) != pic.as_ref().map(|p| p.id) {
            if let Some(old) = self.shown.take() {
                let _ = window.drop_image(old);
            }
            self.shown = pic.clone();
        }

        TINT.set(PALETTE[self.prefs.tint.min(PALETTE.len() - 1)]);
        let elapsed = self.entered.elapsed().as_secs_f32();
        let ease = if self.prefs.quiet {
            1.
        } else {
            1. - (1. - (elapsed / 0.18).min(1.)).powi(3)
        };

        let viewport_w: f32 = window.viewport_size().width.into();
        let titlebar = self.titlebar(&s, window, cx);
        let sidebar = self.sidebar(&s, cx);
        let body = match self.page {
            1 => self.library(viewport_w, &s, cx),
            2 => self.settings(&s, cx),
            _ => self.studio(&s, viewport_w - SIDEBAR_W, cx),
        };

        // Toast bar only appears when there's an active notice (zero persistent debug footer!)
        let toast = if !s.notice.is_empty() {
            let saved_file = s.last_saved.clone().filter(|_| s.notice.starts_with("Saved"));
            Some(
                row()
                    // Top-center, clear of the editor's Save/Export buttons, and
                    // occluding so clicks on Copy/Reveal never reach what's underneath.
                    .occlude()
                    .px(px(12.))
                    .h(px(36.))
                    .gap(px(10.))
                    .rounded(px(9.))
                    .bg(rgb(ELEVATED))
                    .border_1()
                    .border_color(hairline_strong())
                    .shadow_lg()
                    .when(saved_file.is_some(), |r| r.child(glyph(0xe73e).text_color(rgb(0x5eead4))))
                    .when(s.notice.starts_with("Saving"), |r| r.child(glyph(0xe823).text_color(rgb(accent()))))
                    .child(
                        div()
                            .max_w(px(400.))
                            .truncate()
                            .text_size(px(12.5))
                            .text_color(rgb(TEXT))
                            .child(s.notice.clone()),
                    )
                    .when_some(saved_file, |r, path| {
                        let copy = path.clone();
                        r.child(
                            ghost_btn("Copy", false, move |u| u.copy_clip(&copy), cx).h(px(24.)),
                        )
                        .child(
                            div()
                                .px(px(8.))
                                .h(px(24.))
                                .rounded(px(6.))
                                .flex()
                                .items_center()
                                .bg(soft(32))
                                .text_size(px(11.5))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(accent()))
                                .cursor_pointer()
                                .hover(|x| x.bg(soft(52)))
                                .child("Reveal")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |_, _, _, _| {
                                        if let Ok(abs) = std::path::absolute(&path) {
                                            let _ = Command::new("explorer.exe")
                                                .arg(format!("/select,{}", abs.display()))
                                                .spawn();
                                        }
                                    }),
                                ),
                        )
                    })
                    .child(
                        div()
                            .size(px(20.))
                            .rounded(px(5.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .text_color(rgb(DIM))
                            .hover(|d| d.bg(hover_fill()).text_color(rgb(TEXT)))
                            .child(glyph(0xe8bb).text_size(px(9.)))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|u, _, _, cx| {
                                    u.data.lock().unwrap().notice.clear();
                                    cx.notify();
                                }),
                            ),
                    ),
            )
        } else {
            None
        };

        let workspace = row()
            .relative()
            .flex_1()
            .min_h_0()
            .gap_0()
            .track_focus(&self.focus)
            .on_mouse_move(cx.listener(|u, e: &MouseMoveEvent, _, cx| {
                if let Some(track) = u.track {
                    if e.pressed_button == Some(MouseButton::Left) {
                        if (f32::from(e.position.x) - u.drag_origin).abs() >= 1. && u.last_scrub.elapsed() >= Duration::from_millis(16) {
                            u.last_scrub = Instant::now();
                            u.scrub(track.time(e.position.x.into()));
                        }
                    } else {
                        u.track = None;
                        u.drag = 0;
                    }
                    cx.notify();
                }
                if let Some((slot, track_top, track_h, thumb_h, grab)) = u.scroll_drag {
                    if e.pressed_button == Some(MouseButton::Left) {
                        let handle = u.scroll_handle(slot).clone();
                        let max_y = f32::from(handle.max_offset().height);
                        if max_y > 1.0 {
                            let ratio = ((f32::from(e.position.y) - track_top - grab)
                                / (track_h - thumb_h).max(1.0))
                                .clamp(0.0, 1.0);
                            handle.set_offset(point(px(0.), px(-ratio * max_y)));
                            cx.notify();
                        }
                    } else {
                        u.scroll_drag = None;
                        cx.notify();
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|u, e: &MouseUpEvent, _, cx| {
                    if let Some(track) = u.track.take() {
                        let t = track.time(e.position.x.into());
                        if track.resume {
                            u.seek(t, true);
                        } else if (f32::from(e.position.x) - u.drag_origin).abs() >= 1. {
                            u.scrub(t);
                        }
                    }
                    let changed = u.drag != 0 || u.vol_drag || u.scroll_drag.is_some();
                    u.drag = 0;
                    u.scroll_drag = None;
                    u.commit_volume();
                    if changed {
                        cx.notify();
                    }
                }),
            )
            .on_key_down(cx.listener(|u, e: &KeyDownEvent, window, cx| {
                let k = e.keystroke.key.as_str();
                if k == "f11" && u.binding.is_none() {
                    window.toggle_fullscreen();
                    cx.notify();
                    return;
                }
                if e.keystroke.modifiers.alt && matches!(k, "left" | "right") {
                    u.navigate(k == "right");
                    cx.notify();
                    return;
                }
                if e.keystroke.modifiers.control
                    && k == "c"
                    && !u.commands
                    && !u.import_open
                    && !u.search
                    && !u.creating
                    && u.edit.is_none()
                    && u.binding.is_none()
                {
                    let path = u
                        .selected
                        .as_ref()
                        .map(|p| p.path.clone())
                        .or_else(|| u.scrubbing.as_ref().map(|x| x.0.clone()))
                        .or_else(|| u.data.lock().unwrap().last_saved.clone());
                    if let Some(p) = path {
                        u.copy_clip(&p);
                        cx.notify();
                    }
                    return;
                }
                if e.keystroke.modifiers.control && k == "k" && u.binding.is_none() {
                    u.toggle_commands();
                    cx.notify();
                    return;
                }
                if u.import_open {
                    if k == "escape" {
                        u.import_open = false;
                        cx.notify();
                    }
                    return;
                }
                if u.commands {
                    let matches = Self::matched(&u.command_text);
                    let n = matches.len().max(1);
                    match k {
                        "escape" => u.commands = false,
                        "enter" => {
                            if let Some(i) = matches.get(u.cursor) {
                                u.execute(*i);
                            }
                        }
                        "up" => u.cursor = (u.cursor + n - 1) % n,
                        "down" => u.cursor = (u.cursor + 1) % n,
                        "backspace" => {
                            u.command_text.pop();
                            u.cursor = 0;
                        }
                        _ if u.command_text.len() < 55 => {
                            if k == "space" {
                                u.command_text.push(' ');
                            } else if k.chars().count() == 1 {
                                u.command_text.push_str(k);
                            }
                            u.cursor = 0;
                        }
                        _ => {}
                    }
                    cx.notify();
                    return;
                }
                if u.creating || u.search || u.edit.is_some() {
                    let k = &e.keystroke.key;
                    if k == "enter" {
                        u.finish_text();
                        cx.notify();
                        return;
                    }
                    if k == "escape" {
                        u.edit = None;
                        u.creating = false;
                        u.search = false;
                        cx.notify();
                        return;
                    }
                    let dst = if u.search { &mut u.query } else { &mut u.draft };
                    if k == "backspace" {
                        if e.keystroke.modifiers.control {
                            dst.clear();
                        } else {
                            dst.pop();
                        }
                    } else if dst.chars().count() < 65 {
                        if let Some(ch) = &e.keystroke.key_char
                            && !e.keystroke.modifiers.control
                            && !e.keystroke.modifiers.alt
                            && !ch.chars().any(char::is_control)
                        {
                            dst.push_str(ch);
                        } else if k == "space" {
                            dst.push(' ');
                        } else if k.chars().count() == 1
                            && !e.keystroke.modifiers.control
                            && !e.keystroke.modifiers.alt
                        {
                            if e.keystroke.modifiers.shift {
                                dst.push_str(&k.to_uppercase());
                            } else {
                                dst.push_str(k);
                            }
                        }
                    }
                    cx.notify();
                    return;
                }
                if u.page == 1 && e.keystroke.key == "escape" {
                    u.menu = None;
                    u.confirm_delete = None;
                    u.selecting = false;
                    u.checked.clear();
                    cx.notify();
                    return;
                }
                if u.page == 0 {
                    let (pos, first, end, playing) = {
                        let s = u.data.lock().unwrap();
                        let Some(last) = u.selected.as_ref().or(s.parts.last()) else {
                            return;
                        };
                        (
                            if u.live { last.end } else { s.pos },
                            u.selected
                                .as_ref()
                                .unwrap_or_else(|| s.parts.first().unwrap())
                                .start,
                            last.end,
                            s.playing,
                        )
                    };
                    let step = if e.keystroke.modifiers.shift {
                        1000
                    } else {
                        5000
                    };
                    let frame_ms = (1000 / u.data.lock().unwrap().cfg.fps.clamp(15, 120) as i64).max(16);
                    match e.keystroke.key.as_str() {
                        "f2" if u.selected.is_some() => {
                            if let Some(clip) = u.selected.clone() {
                                u.draft = u.display_name(&clip);
                                u.edit = Some(clip.path);
                                u.search = false;
                                u.creating = false;
                            }
                        }
                        "space" | "k" => {
                            u.seek(if pos >= end - 120 { u.a } else { pos }, !playing)
                        }
                        "," => u.seek((pos - frame_ms).max(first), false),
                        "." => u.seek((pos + frame_ms).min(end - 50), false),
                        "j" => u.seek((pos - 10000).max(first), playing),
                        "l" => u.seek((pos + 10000).min(end - 100), playing),
                        "left" => u.seek((pos - step).max(first), false),
                        "right" => u.seek((pos + step).min(end - 100), false),
                        "m" => u.mark(pos),
                        "i" if pos < u.b => {
                            u.live = false;
                            u.trimming = true;
                            u.a = pos.min(u.b - 100);
                            u.clamp_cut();
                        }
                        "o" if pos > u.a => {
                            u.live = false;
                            u.trimming = true;
                            u.b = pos.max(u.a + 100);
                            u.clamp_cut();
                        }
                        "escape" => {
                            let target = if u.selected.is_some() { 1 } else { 0 };
                            u.reset(target);
                        }
                        "f" => {
                            u.prefs.hide_mix = !u.prefs.hide_mix;
                            u.prefs.save();
                        }
                        _ => return,
                    }
                    cx.notify();
                    return;
                }
                if let Some(i) = u.binding.take() {
                    u.data.lock().unwrap().rebinding = false;
                    let key = &e.keystroke.key;
                    let m = e.keystroke.modifiers;
                    let mods =
                        256 * m.alt as u32 + 512 * m.control as u32 + 1024 * m.shift as u32;
                    let vk = key
                        .strip_prefix('f')
                        .and_then(|x| x.parse::<u32>().ok())
                        .filter(|x| (1..=12).contains(x))
                        .map(|n| 111 + n)
                        .or_else(|| {
                            if mods != 0
                                && key.len() == 1
                                && key.as_bytes()[0].is_ascii_alphanumeric()
                            {
                                Some(key.as_bytes()[0].to_ascii_uppercase() as u32)
                            } else {
                                None
                            }
                        });
                    if let Some(v) = vk {
                        let k = mods + v;
                        u.change(|c| {
                            if i < c.keys.len() && !c.keys.iter().any(|x| x.0 == k) {
                                c.keys[i].0 = k;
                            }
                        });
                    } else if key != "escape" {
                        u.data.lock().unwrap().notice =
                            "Use F1–F12 or a modifier + letter/number".into();
                    }
                    cx.notify();
                }
            }))
            .child(sidebar)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .opacity(0.84 + 0.16 * ease)
                    .child(body),
            )
            .when_some(toast, |d, t| {
                d.child(
                    div()
                        .absolute()
                        .top(px(60.))
                        .left_0()
                        .right_0()
                        .flex()
                        .justify_center()
                        .child(t),
                )
            })
            .when(self.import_open, |d| d.child(self.import_sheet(&s, cx)))
            .when(self.commands, |d| d.child(self.palette(cx)));

        col()
            .relative()
            .size_full()
            .gap_0()
            .bg(rgb(SHELL))
            .text_color(rgb(TEXT))
            .font({
                let mut f = font("Inter");
                f.features = FontFeatures(Arc::new(vec![
                    ("ss03".into(), 1),
                    ("calt".into(), 1),
                    ("kern".into(), 1),
                    ("liga".into(), 1),
                ]));
                f
            })
            .text_size(px(13.5))
            .on_drop::<ExternalPaths>(cx.listener(|u, paths: &ExternalPaths, _, cx| {
                let list: Vec<PathBuf> = paths.paths().to_vec();
                if !list.is_empty() {
                    u.import_open = false;
                    u.reset(1);
                    import::import_paths(u.data.clone(), list);
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|u, _, _, cx| {
                    u.navigate(false);
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|u, _, _, cx| {
                    u.navigate(true);
                    cx.notify();
                }),
            )
            .child(titlebar)
            .child(workspace)
    }
}

fn graceful_stop(data: &Shared) {
    crate::tray::remove();
    {
        let mut s = data.lock().unwrap();
        s.closing = true;
        s.cfg.enabled = false;
        s.generation += 1;
    }
    for _ in 0..100 {
        if data.lock().unwrap().stopped {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
}

pub fn run(data: Shared) {
    Application::new().run(move |cx| {
        cx.text_system()
            .add_fonts(vec![std::borrow::Cow::Borrowed(
                include_bytes!("../assets/inter/Inter.ttf").as_slice(),
            )])
            .expect("bundled Inter");
        let shutdown = data.clone();
        cx.on_window_closed(move |cx| {
            graceful_stop(&shutdown);
            cx.quit();
        })
        .detach();
        let background = std::env::args().any(|a| a == "--background");
        crate::tray::start(background);
        let bounds = Bounds::centered(None, size(px(1320.), px(840.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(1080.), px(720.))),
                focus: !background,
                titlebar: Some(TitlebarOptions {
                    title: Some("lena".into()),
                    appears_transparent: true,
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |window, cx| {
                let quit_data = data.clone();
                // The X button hides Lena into the system tray so recording keeps
                // running; real exits (tray Quit, Ctrl+K quit, updater) use cx.quit().
                window.on_window_should_close(cx, |_window, _cx| {
                    if updater::RESTART_REQUESTED.load(Ordering::SeqCst) {
                        return true;
                    }
                    crate::tray::hide_main();
                    false
                });
                cx.new(|cx| {
                    let focus = cx.focus_handle();
                    if !background {
                        focus.focus(window);
                    }
                    cx.spawn(async move |this, cx| {
                        loop {
                            if updater::RESTART_REQUESTED.load(Ordering::SeqCst) {
                                crate::tray::remove();
                                let _ = cx.update(|cx| cx.quit());
                                break;
                            }
                            if QUIT_REQUESTED.load(Ordering::SeqCst)
                                || crate::tray::QUIT_REQUESTED.load(Ordering::SeqCst)
                            {
                                let _ = cx.update(|cx| {
                                    graceful_stop(&quit_data);
                                    cx.quit();
                                });
                                break;
                            }
                            let delay = this.update(cx, |u: &mut Studio, cx| {
                                let animating =
                                    u.entered.elapsed().as_millis() < 480 && !u.prefs.quiet;
                                let copied_active = u
                                    .copied
                                    .as_ref()
                                    .is_some_and(|(_, at)| at.elapsed() < Duration::from_millis(2100));
                                if !copied_active && u.copied.is_some() {
                                    u.copied = None;
                                    cx.notify();
                                }
                                let active_live = u.page == 0
                                    && u.live
                                    && u.selected.is_none()
                                    && u.last_render.elapsed() < Duration::from_secs(2);
                                LIVE_VISIBLE.store(active_live, Ordering::Relaxed);
                                let audio_meter = u.page == 2
                                    && u.section == 1
                                    && u.last_render.elapsed() < Duration::from_secs(2);
                                AUDIO_METER_VISIBLE.store(audio_meter, Ordering::Relaxed);
                                let rev = STATE_REV.load(Ordering::Relaxed);
                                let (playing, importing, updating, fps, pfps) = {
                                    let s = u.data.lock().unwrap();
                                    (
                                        s.playing,
                                        s.importing > 0,
                                        matches!(
                                            s.update,
                                            updater::UpdateStatus::Checking
                                                | updater::UpdateStatus::Downloading { .. }
                                                | updater::UpdateStatus::Installing { .. }
                                        ),
                                        s.cfg.fps.clamp(1, 60) as u64,
                                        s.cfg.preview_fps.clamp(1, 30) as u64,
                                    )
                                };
                                let needs_redraw = animating
                                    || u.scrubbing.is_some()
                                    || playing
                                    || active_live
                                    || audio_meter
                                    || importing
                                    || updating
                                    || rev != u.last_rev;
                                if needs_redraw {
                                    cx.notify();
                                }
                                if animating {
                                    16
                                } else if u.scrubbing.is_some() {
                                    40
                                } else if playing {
                                    1000 / fps
                                } else if active_live {
                                    (1000 / pfps).max(33)
                                } else if audio_meter {
                                    55
                                } else if importing || updating || copied_active {
                                    160
                                } else {
                                    750
                                }
                            });
                            let Ok(delay) = delay else { break };
                            Timer::after(Duration::from_millis(delay)).await;
                        }
                    })
                    .detach();
                    let prefs = Prefs::load();
                    feedback::SOUND.store(prefs.sound.unwrap_or(1), Ordering::Relaxed);
                    CLOCK_12H.store(prefs.clock_12h, Ordering::Relaxed);
                    let start_page = prefs.start_page.unwrap_or(1).min(1);
                    let vol = prefs.vol.unwrap_or([100; 4]);
                    let import_sources = Arc::new(Mutex::new(Vec::new()));
                    let init_sources = import_sources.clone();
                    thread::spawn(move || {
                        import::detect_import_sources_progressive(init_sources);
                    });
                    let mics = Arc::new(Mutex::new(Vec::new()));
                    let outputs = Arc::new(Mutex::new(Vec::new()));
                    let init_mics = mics.clone();
                    let init_outputs = outputs.clone();
                    thread::spawn(move || {
                        *init_mics.lock().unwrap() = platform::list_mics();
                        *init_outputs.lock().unwrap() = platform::list_outputs();
                        touch_state();
                    });
                    Studio {
                        monitors: capture::monitors(),
                        mics,
                        outputs,
                        autostart: platform::autostart_enabled(),
                        confirm_clear_rewind: false,
                        update_dismissed: None,
                        lib_scroll: ScrollHandle::new(),
                        settings_scroll: ScrollHandle::new(),
                        sidebar_scroll: ScrollHandle::new(),
                        scroll_drag: None,
                        speed: 1.0,
                        import_sources,
                        import_open: false,
                        confirm_clear_imported: false,
                        only_imported: false,
                        copied: None,
                        last_rev: 0,
                        strip: None,
                        back: vec![],
                        forward: vec![],
                        commands: false,
                        selecting: false,
                        checked: vec![],
                        collection: String::new(),
                        creating: false,
                        wheel: None,
                        command_text: String::new(),
                        cursor: 0,
                        scrubbing: None,
                        prefs,
                        stars: false,
                        query: String::new(),
                        edit: None,
                        draft: String::new(),
                        menu: None,
                        confirm_delete: None,
                        vol_drag: false,
                        search: false,
                        data,
                        page: start_page,
                        section: 0,
                        selected: None,
                        live: true,
                        vol,
                        a: 0,
                        b: 0,
                        cut: None,
                        zoom: 1,
                        hover: None,
                        anchor: 0,
                        drag: 0,
                        track: None,
                        last_scrub: Instant::now(),
                        drag_origin: 0.,
                        trimming: false,
                        filter: String::new(),
                        entered: Instant::now(),
                        last_render: Instant::now(),
                        shown: None,
                        focus,
                        binding: None,
                    }
                })
            },
        )
        .unwrap();
        platform::apply_window_icon();
        if !background {
            cx.activate(true);
        }
    });
}

#[cfg(test)]
mod design_tests {
    use super::{Local, Part, PathBuf, SIDEBAR_W, TimeZone, calendar_group, tile_size, wave_bins};
    #[test]
    fn peak_envelope_keeps_gaps_and_zoom() {
        let part = |start, wave| Part {
            start,
            end: start + 160,
            path: PathBuf::new(),
            app: String::new(),
            bytes: 0,
            wave,
            thumb: None,
            meta: None,
            title: None,
            imported: false,
            streams: 4,
        };
        let parts = [part(0, vec![5, 50, 7, 3]), part(240, vec![8, 9, 20, 11])];
        assert_eq!(wave_bins(&parts, 0, 400, 5), vec![50, 7, 0, 9, 20]);
        assert_eq!(wave_bins(&parts, 40, 120, 3), vec![50, 7, 3]);
        assert!(wave_bins(&parts, 0, 400, 0).is_empty());
    }
    #[test]
    fn local_calendar_groups_cross_years() {
        let t = Local.with_ymd_and_hms(2025, 12, 31, 12, 0, 0).unwrap();
        assert_eq!(
            calendar_group(t.timestamp_millis(), t.date_naive().succ_opt().unwrap()),
            "Yesterday"
        );
    }
    #[test]
    fn seek_uses_measured_bounds_and_nearest_handle() {
        let track = super::SeekTrack { left: 340., width: 800., start: 2000, length: 4000, resume: false };
        assert_eq!(track.time(120.), 2000);
        assert_eq!(track.time(740.), 4000);
        assert_eq!(track.time(1200.), 6000);
        assert_eq!(track.handle(355., 2000, 6000), 1);
        assert_eq!(track.handle(1125., 2000, 6000), 2);
        assert_eq!(track.handle(740., 2000, 6000), 3);
        assert_eq!(track.handle(748., 4000, 4050), 2);
    }

    #[test]
    fn library_sizes_fit_supported_windows() {
        for w in [1080., 1260., 1440., 1920., 2560.] {
            let area = w - SIDEBAR_W - 48.;
            let sizes = [0, 1, 2].map(|i| tile_size(area, i));
            assert!(
                sizes[0] >= 220.
                    && sizes[0] <= sizes[1]
                    && sizes[1] <= sizes[2]
                    && sizes[2] <= area
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ACTIONS, Studio};
    #[test]
    fn palette_queries() {
        assert_eq!(Studio::matched("").len(), ACTIONS.len());
        assert_eq!(Studio::matched(" CLIP priv "), vec![6]);
        assert_eq!(Studio::matched("reWIND"), vec![1]);
        assert_eq!(Studio::matched("drives"), vec![2]);
        assert!(Studio::matched("nonexistent").is_empty());
    }
}
