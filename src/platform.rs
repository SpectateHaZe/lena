use super::*;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::AtomicU32;
use wasapi::*;
use windows::Win32::{
    Foundation::{CloseHandle, FILETIME},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        Threading::{
            GetProcessTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            QueryFullProcessImageNameW,
        },
    },
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

fn process_name(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 260];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            h,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(h);
        if !ok || len == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        let file = full.rsplit(['\\', '/']).next().unwrap_or(&full);
        let stem = file
            .strip_suffix(".exe")
            .or_else(|| file.strip_suffix(".EXE"))
            .unwrap_or(file);
        (!stem.is_empty()).then(|| stem.to_string())
    }
}

pub fn apply_window_icon() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> isize;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn LoadImageW(
            hinst: isize,
            name: usize,
            img_type: u32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> isize;
        fn SendMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
        fn EnumWindows(
            cb: unsafe extern "system" fn(isize, isize) -> i32,
            lparam: isize,
        ) -> i32;
        fn GetWindowThreadProcessId(hwnd: isize, pid: *mut u32) -> u32;
    }
    unsafe extern "system" fn set_icon_cb(hwnd: isize, lparam: isize) -> i32 {
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == std::process::id() {
                let icons = &*(lparam as *const (isize, isize));
                if icons.0 != 0 {
                    SendMessageW(hwnd, 0x0080, 0, icons.0); // WM_SETICON ICON_SMALL
                }
                if icons.1 != 0 {
                    SendMessageW(hwnd, 0x0080, 1, icons.1); // WM_SETICON ICON_BIG
                }
            }
        }
        1
    }
    thread::spawn(|| {
        // Retry briefly until GPUI finishes creating the top-level HWND.
        for _ in 0..10 {
            unsafe {
                let hinst = GetModuleHandleW(std::ptr::null());
                let small = LoadImageW(hinst, 1, 1, 0, 0, 0x0040); // LR_DEFAULTSIZE
                let big = LoadImageW(hinst, 1, 1, 256, 256, 0);
                if small != 0 || big != 0 {
                    let icons = (small, big);
                    EnumWindows(set_icon_cb, (&icons as *const (isize, isize)) as isize);
                }
            }
            thread::sleep(Duration::from_millis(120));
        }
    });
}

pub fn foreground() -> String {
    static LAST_PID: AtomicU32 = AtomicU32::new(0);
    static LAST_NAME: Mutex<String> = Mutex::new(String::new());
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
    }
    if pid == 0 {
        return "Desktop".into();
    }
    if pid == LAST_PID.load(Ordering::Relaxed)
        && let Ok(guard) = LAST_NAME.lock()
        && !guard.is_empty()
    {
        return guard.clone();
    }
    let name = process_name(pid).unwrap_or_else(|| "Desktop".into());
    LAST_PID.store(pid, Ordering::Relaxed);
    if let Ok(mut guard) = LAST_NAME.lock() {
        *guard = name.clone();
    }
    name
}
pub fn hotkeys(shared: Shared) {
    thread::spawn(move || unsafe {
        let mut prev = Vec::new();
        let mut m = MSG::default();
        loop {
            let keys = {
                let s = shared.lock().unwrap();
                if s.rebinding || !s.cfg.enabled {
                    vec![]
                } else {
                    s.cfg.keys.clone()
                }
            };
            if keys != prev {
                for i in 0..prev.len() {
                    let _ = UnregisterHotKey(None, i as i32 + 1);
                }
                for (i, (key, _)) in keys.iter().enumerate() {
                    if RegisterHotKey(
                        None,
                        i as i32 + 1,
                        MOD_NOREPEAT | HOT_KEY_MODIFIERS((key >> 8) & 7),
                        *key & 255,
                    )
                    .is_err()
                    {
                        shared.lock().unwrap().notice =
                            format!("Shortcut {} unavailable", key_name(*key));
                    }
                }
                prev = keys;
            }
            while PeekMessageW(&mut m, None, WM_HOTKEY, WM_HOTKEY, PM_REMOVE).as_bool() {
                if let Some((_, secs)) = prev.get(m.wParam.0.wrapping_sub(1)) {
                    shared.lock().unwrap().queue_clip(*secs);
                }
            }
            // Wake as soon as a shortcut arrives, even between config checks.
            MsgWaitForMultipleObjects(None, false, 250, QS_HOTKEY);
        }
    });
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
    pub default: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AudioConfig {
    pub mic: bool,
    pub mic_device: String,
    pub mic_gain: u32,
    pub mic_mono: bool,
    pub mic_gate: u8,
    pub mic_ns: u8,
    pub mic_hpf: u16,
    pub mic_comp: u8,
    pub output_device: String,
    pub track_desktop: bool,
    pub track_discord: bool,
    pub track_spotify: bool,
}

impl AudioConfig {
    pub fn from_cfg(cfg: &Config) -> Self {
        Self {
            mic: cfg.mic,
            mic_device: cfg.mic_device.clone(),
            mic_gain: cfg.mic_gain,
            mic_mono: cfg.mic_mono,
            mic_gate: cfg.mic_gate,
            mic_ns: cfg.mic_ns,
            mic_hpf: cfg.mic_hpf,
            mic_comp: cfg.mic_comp,
            output_device: cfg.output_device.clone(),
            track_desktop: cfg.track_desktop,
            track_discord: cfg.track_discord,
            track_spotify: cfg.track_spotify,
        }
    }
}

fn list_devices(dir: Direction) -> Vec<AudioDevice> {
    let _ = initialize_mta();
    let Ok(en) = DeviceEnumerator::new() else {
        return Vec::new();
    };
    let default_id = en
        .get_default_device(&dir)
        .ok()
        .and_then(|d| d.get_id().ok())
        .unwrap_or_default();
    let Ok(col) = en.get_device_collection(&dir) else {
        return Vec::new();
    };
    let count = col.get_nbr_devices().unwrap_or(0);
    let mut out = Vec::new();
    for i in 0..count {
        let Ok(dev) = col.get_device_at_index(i) else {
            continue;
        };
        let Ok(id) = dev.get_id() else {
            continue;
        };
        let name = dev
            .get_friendlyname()
            .unwrap_or_else(|_| format!("Audio device {}", i + 1));
        let default = !default_id.is_empty() && id == default_id;
        out.push(AudioDevice { id, name, default });
    }
    out.sort_by(|a, b| b.default.cmp(&a.default).then_with(|| a.name.cmp(&b.name)));
    out
}

pub fn list_mics() -> Vec<AudioDevice> {
    list_devices(Direction::Capture)
}

pub fn list_outputs() -> Vec<AudioDevice> {
    list_devices(Direction::Render)
}

pub fn open_url(url: &str) {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::core::PCWSTR;
    let op: Vec<u16> = "open\0".encode_utf16().collect();
    let target: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        ShellExecuteW(
            None,
            PCWSTR(op.as_ptr()),
            PCWSTR(target.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

pub fn autostart_enabled() -> bool {
    Command::new("reg")
        .creation_flags(0x08000000)
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
            "/v",
            "Lena",
        ])
        .output()
        .is_ok_and(|o| o.status.success())
}

pub fn set_autostart(enable: bool) -> bool {
    if enable {
        let Ok(exe) = std::env::current_exe() else {
            return false;
        };
        let cmd = format!("\"{}\" --background", exe.display());
        Command::new("reg")
            .creation_flags(0x08000000)
            .args([
                "add",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "Lena",
                "/t",
                "REG_SZ",
                "/d",
                &cmd,
                "/f",
            ])
            .output()
            .is_ok_and(|o| o.status.success())
    } else {
        Command::new("reg")
            .creation_flags(0x08000000)
            .args([
                "delete",
                r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                "/v",
                "Lena",
                "/f",
            ])
            .output()
            .is_ok_and(|o| o.status.success())
    }
}

const NS_N: usize = 512;
const NS_HOP: usize = 256;
const NS_BINS: usize = NS_N / 2 + 1;

fn fft_512(re: &mut [f32; NS_N], im: &mut [f32; NS_N], inverse: bool) {
    // Bit-reversal permutation
    let mut j = 0usize;
    for i in 1..NS_N {
        let mut bit = NS_N >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let sign = if inverse { 1.0f32 } else { -1.0f32 };
    let mut len = 2usize;
    while len <= NS_N {
        let half = len >> 1;
        let ang = sign * std::f32::consts::TAU / len as f32;
        let (wlen_s, wlen_c) = ang.sin_cos();
        let mut start = 0;
        while start < NS_N {
            let mut wr = 1.0f32;
            let mut wi = 0.0f32;
            for k in 0..half {
                let u = start + k;
                let v = u + half;
                let tr = re[v] * wr - im[v] * wi;
                let ti = re[v] * wi + im[v] * wr;
                re[v] = re[u] - tr;
                im[v] = im[u] - ti;
                re[u] += tr;
                im[u] += ti;
                let nwr = wr * wlen_c - wi * wlen_s;
                wi = wr * wlen_s + wi * wlen_c;
                wr = nwr;
            }
            start += len;
        }
        len <<= 1;
    }
    if inverse {
        let inv = 1.0 / NS_N as f32;
        for i in 0..NS_N {
            re[i] *= inv;
            im[i] *= inv;
        }
    }
}

struct BiquadHpf {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: [f32; 2],
    z2: [f32; 2],
}
impl BiquadHpf {
    fn new(cutoff_hz: u16) -> Option<Self> {
        if cutoff_hz == 0 {
            return None;
        }
        let w0 = std::f32::consts::TAU * (cutoff_hz as f32) / 48000.0;
        let (sin_w, cos_w) = w0.sin_cos();
        let alpha = sin_w / (2.0 * std::f32::consts::FRAC_1_SQRT_2);
        let a0 = 1.0 + alpha;
        let b0 = ((1.0 + cos_w) * 0.5) / a0;
        let b1 = -(1.0 + cos_w) / a0;
        let b2 = b0;
        let a1 = (-2.0 * cos_w) / a0;
        let a2 = (1.0 - alpha) / a0;
        Some(Self {
            b0,
            b1,
            b2,
            a1,
            a2,
            z1: [0.0; 2],
            z2: [0.0; 2],
        })
    }
    #[inline]
    fn step(&mut self, ch: usize, x: f32) -> f32 {
        let y = self.b0 * x + self.z1[ch];
        self.z1[ch] = self.b1 * x - self.a1 * y + self.z2[ch];
        self.z2[ch] = self.b2 * x - self.a2 * y;
        y
    }
}

struct SpectralSuppressor {
    over_sub: f32,
    floor: f32,
    win: [f32; NS_N],
    in_buf: [[f32; NS_N]; 2],
    ola_buf: [[f32; NS_N]; 2],
    out_q: VecDeque<(f32, f32)>,
    in_fill: usize,
    noise_psd: [f32; NS_BINS],
    smooth_mag2: [f32; NS_BINS],
    prev_gain: [f32; NS_BINS],
    calib_frames: u32,
    last_nr_db: f32,
}
impl SpectralSuppressor {
    fn new(level: u8) -> Option<Self> {
        let (over_sub, floor) = match level {
            1 => (1.15, 0.316), // Light (-10 dB)
            2 => (1.55, 0.126), // Balanced (-18 dB)
            3 => (2.05, 0.040), // Strong (-28 dB)
            4 => (2.65, 0.010), // Maximum (-40 dB)
            _ => return None,
        };
        let win = std::array::from_fn(|i| {
            (std::f32::consts::PI * i as f32 / NS_N as f32).sin()
        });
        Some(Self {
            over_sub,
            floor,
            win,
            in_buf: [[0.0; NS_N]; 2],
            ola_buf: [[0.0; NS_N]; 2],
            out_q: VecDeque::with_capacity(1024),
            in_fill: 0,
            noise_psd: [1e-7; NS_BINS],
            smooth_mag2: [1e-7; NS_BINS],
            prev_gain: [1.0; NS_BINS],
            calib_frames: 0,
            last_nr_db: 0.0,
        })
    }
    fn reset_noise(&mut self) {
        self.noise_psd.fill(1e-7);
        self.smooth_mag2.fill(1e-7);
        self.calib_frames = 0;
    }
    fn process_hop(&mut self) {
        let mut re = [[0.0f32; NS_N]; 2];
        let mut im = [[0.0f32; NS_N]; 2];
        for ch in 0..2 {
            for i in 0..NS_N {
                re[ch][i] = self.in_buf[ch][i] * self.win[i];
            }
            fft_512(&mut re[ch], &mut im[ch], false);
        }

        // Compute joint stereo power spectrum and update adaptive noise floor.
        let mut raw_gain = [1.0f32; NS_BINS];
        let calibrating = self.calib_frames < 24;
        for k in 0..NS_BINS {
            let p0 = re[0][k] * re[0][k] + im[0][k] * im[0][k];
            let p1 = re[1][k] * re[1][k] + im[1][k] * im[1][k];
            let mag2 = (p0 + p1) * 0.5;
            self.smooth_mag2[k] = if self.calib_frames == 0 {
                mag2
            } else {
                self.smooth_mag2[k] * 0.65 + mag2 * 0.35
            };
            let sm = self.smooth_mag2[k];
            if calibrating {
                let a = 1.0 / (self.calib_frames as f32 + 1.0).min(8.0);
                self.noise_psd[k] = self.noise_psd[k] * (1.0 - a) + mag2 * a;
            } else {
                let post_snr = sm / self.noise_psd[k].max(1e-12);
                let alpha = if sm < self.noise_psd[k] {
                    0.08
                } else if post_snr < 2.2 {
                    0.03
                } else {
                    0.0012
                };
                self.noise_psd[k] = self.noise_psd[k] * (1.0 - alpha) + mag2 * alpha;
            }
            let clean = (sm - self.over_sub * self.noise_psd[k]).max(0.0);
            raw_gain[k] = (clean / sm.max(1e-12)).sqrt().clamp(self.floor, 1.0);
        }
        self.calib_frames = self.calib_frames.saturating_add(1);

        // Smooth across adjacent bins and over time to prevent musical-noise artifacts.
        let mut gain_sum = 0.0f32;
        for k in 0..NS_BINS {
            let g_prev = if k > 0 { raw_gain[k - 1] } else { raw_gain[k] };
            let g_next = if k + 1 < NS_BINS {
                raw_gain[k + 1]
            } else {
                raw_gain[k]
            };
            let freq_smooth = 0.2 * g_prev + 0.6 * raw_gain[k] + 0.2 * g_next;
            let time_alpha = if freq_smooth > self.prev_gain[k] {
                0.72 // Fast attack so voice transients pass cleanly
            } else {
                0.28 // Smooth release so background doesn't warble
            };
            let g = self.prev_gain[k] * (1.0 - time_alpha) + freq_smooth * time_alpha;
            self.prev_gain[k] = g;
            gain_sum += g;
            for ch in 0..2 {
                re[ch][k] *= g;
                im[ch][k] *= g;
                if k > 0 && k < NS_N / 2 {
                    re[ch][NS_N - k] *= g;
                    im[ch][NS_N - k] *= g;
                }
            }
        }
        let avg_g = (gain_sum / NS_BINS as f32).clamp(0.01, 1.0);
        let nr = (-20.0 * avg_g.log10()).clamp(0.0, 40.0);
        self.last_nr_db = self.last_nr_db * 0.8 + nr * 0.2;

        for ch in 0..2 {
            fft_512(&mut re[ch], &mut im[ch], true);
            for i in 0..NS_N {
                self.ola_buf[ch][i] += re[ch][i] * self.win[i];
            }
        }
        for i in 0..NS_HOP {
            self.out_q.push_back((self.ola_buf[0][i], self.ola_buf[1][i]));
        }
        for ch in 0..2 {
            self.ola_buf[ch].copy_within(NS_HOP..NS_N, 0);
            self.ola_buf[ch][NS_HOP..NS_N].fill(0.0);
            self.in_buf[ch].copy_within(NS_HOP..NS_N, 0);
        }
        self.in_fill = NS_HOP;
    }
    fn process_block(&mut self, samples: &mut [f32; 960]) {
        for pair in samples.chunks_exact(2) {
            self.in_buf[0][self.in_fill] = pair[0];
            self.in_buf[1][self.in_fill] = pair[1];
            self.in_fill += 1;
            if self.in_fill == NS_N {
                self.process_hop();
            }
        }
        for pair in samples.chunks_exact_mut(2) {
            if let Some((l, r)) = self.out_q.pop_front() {
                pair[0] = l;
                pair[1] = r;
            } else {
                pair[0] = 0.0;
                pair[1] = 0.0;
            }
        }
    }
}

struct VoiceComp {
    thresh: f32,
    inv_ratio: f32,
    makeup: f32,
    env: f32,
}
impl VoiceComp {
    fn new(mode: u8) -> Option<Self> {
        match mode {
            1 => Some(Self {
                thresh: 0.125, // -18 dBFS
                inv_ratio: 1.0 / 3.0,
                makeup: 1.38,
                env: 0.0,
            }),
            2 => Some(Self {
                thresh: 0.063, // -24 dBFS
                inv_ratio: 1.0 / 5.0,
                makeup: 1.85,
                env: 0.0,
            }),
            _ => None,
        }
    }
    #[inline]
    fn step(&mut self, l: f32, r: f32) -> (f32, f32) {
        let lvl = l.abs().max(r.abs());
        let coeff = if lvl > self.env { 0.005 } else { 0.00025 };
        self.env += (lvl - self.env) * coeff;
        let gain = if self.env > self.thresh {
            let over = self.env / self.thresh;
            let reduced = over.powf(self.inv_ratio);
            (reduced / over) * self.makeup
        } else {
            self.makeup
        };
        // Gentle soft-clip ceiling at 0.96 so sudden shouts never clip harshly.
        let soft = |x: f32| {
            let y = x * gain;
            if y.abs() <= 0.85 {
                y
            } else {
                0.85 * y.signum() + 0.13 * ((y - 0.85 * y.signum()) / 0.13).tanh()
            }
        };
        (soft(l), soft(r))
    }
}

type AudioResult<T> = Result<T, Box<dyn std::error::Error>>;
struct Tap {
    client: AudioClient,
    capture: AudioCaptureClient,
    _event: Handle,
    buf: VecDeque<u8>,
    primed: bool,
    channel: usize,
    gain: f32,
    mono: bool,
    gate_thresh: f32,
    gate_env: f32,
    gate_hold: u8,
    l_env: f32,
    r_env: f32,
    hpf: Option<BiquadHpf>,
    ns: Option<SpectralSuppressor>,
    comp: Option<VoiceComp>,
}
impl Tap {
    fn open(pid: u32, channel: usize, cfg: &AudioConfig) -> AudioResult<Self> {
        let mut client = if pid == 0 {
            let en = DeviceEnumerator::new()?;
            let dev = if !cfg.mic_device.is_empty() {
                en.get_device(&cfg.mic_device)
                    .or_else(|_| en.get_default_device(&Direction::Capture))?
            } else {
                en.get_default_device(&Direction::Capture)?
            };
            dev.get_iaudioclient()?
        } else {
            AudioClient::new_application_loopback_client(pid, true)?
        };
        client.initialize_client(
            &WaveFormat::new(32, 32, &SampleType::Float, 48000, 2, None),
            &Direction::Capture,
            &StreamMode::EventsShared {
                autoconvert: true,
                buffer_duration_hns: 0,
            },
        )?;
        let event = client.set_get_eventhandle()?;
        let capture = client.get_audiocaptureclient()?;
        client.start_stream()?;
        let is_mic = pid == 0;
        let gate_thresh = if is_mic {
            match cfg.mic_gate {
                1 => 0.006,
                2 => 0.015,
                3 => 0.035,
                _ => 0.0,
            }
        } else {
            0.0
        };
        Ok(Self {
            client,
            capture,
            _event: event,
            buf: VecDeque::new(),
            primed: false,
            channel,
            gain: if is_mic {
                cfg.mic_gain.clamp(25, 250) as f32 / 100.0
            } else {
                1.0
            },
            mono: is_mic && cfg.mic_mono,
            gate_thresh,
            gate_env: if gate_thresh > 0.0 { 0.0 } else { 1.0 },
            gate_hold: 0,
            l_env: 0.0,
            r_env: 0.0,
            hpf: is_mic.then(|| BiquadHpf::new(cfg.mic_hpf)).flatten(),
            ns: is_mic.then(|| SpectralSuppressor::new(cfg.mic_ns)).flatten(),
            comp: is_mic.then(|| VoiceComp::new(cfg.mic_comp)).flatten(),
        })
    }
    fn read(&mut self, out: &mut [f32]) -> AudioResult<()> {
        while self.capture.get_next_packet_size()?.unwrap_or(0) > 0 {
            self.capture.read_from_device_to_deque(&mut self.buf)?;
        }
        // WASAPI delivers packets in bursts, sometimes after a scheduler tick.
        // Keep a small reserve and never consume a partial 10 ms block.
        if !ready(&mut self.buf, &mut self.primed) {
            return Ok(());
        }
        let mut samples = [0f32; 960];
        for pair in samples.chunks_exact_mut(2) {
            let mut l = f32::from_le_bytes(std::array::from_fn(|_| self.buf.pop_front().unwrap()))
                * self.gain;
            let mut r = f32::from_le_bytes(std::array::from_fn(|_| self.buf.pop_front().unwrap()))
                * self.gain;
            if self.mono {
                self.l_env = self.l_env * 0.995 + l.abs() * 0.005;
                self.r_env = self.r_env * 0.995 + r.abs() * 0.005;
                let m = if self.r_env < self.l_env * 0.05 {
                    l
                } else if self.l_env < self.r_env * 0.05 {
                    r
                } else {
                    (l + r) * 0.5
                };
                l = m;
                r = m;
            }
            if let Some(hpf) = &mut self.hpf {
                l = hpf.step(0, l);
                r = hpf.step(1, r);
            }
            pair[0] = l;
            pair[1] = r;
        }
        if let Some(ns) = &mut self.ns {
            if MIC_NS_RESET.swap(false, Ordering::Relaxed) {
                ns.reset_noise();
            }
            ns.process_block(&mut samples);
        }
        if let Some(comp) = &mut self.comp {
            for pair in samples.chunks_exact_mut(2) {
                let (l, r) = comp.step(pair[0], pair[1]);
                pair[0] = l;
                pair[1] = r;
            }
        }
        if self.gate_thresh > 0.0 {
            let blk_peak = samples.iter().fold(0f32, |m, x| m.max(x.abs()));
            if blk_peak >= self.gate_thresh {
                self.gate_hold = 18;
            } else {
                self.gate_hold = self.gate_hold.saturating_sub(1);
            }
            let target = if self.gate_hold > 0 { 1.0 } else { 0.0 };
            let coeff = if target > self.gate_env { 0.008 } else { 0.0005 };
            for pair in samples.chunks_exact_mut(2) {
                self.gate_env += (target - self.gate_env) * coeff;
                pair[0] *= self.gate_env;
                pair[1] *= self.gate_env;
            }
        }
        for (frame, pair) in out.chunks_exact_mut(8).zip(samples.chunks_exact(2)) {
            frame[2 * self.channel] += pair[0];
            frame[2 * self.channel + 1] += pair[1];
        }
        Ok(())
    }
}
const BLOCK: usize = 480 * 2 * 4;
fn ready(buf: &mut VecDeque<u8>, primed: &mut bool) -> bool {
    if buf.len() > BLOCK * 50 {
        buf.drain(..buf.len() - BLOCK * 5);
    }
    if !*primed && buf.len() < BLOCK * 4 {
        return false;
    }
    *primed = buf.len() >= BLOCK;
    *primed
}
impl Drop for Tap {
    fn drop(&mut self) {
        let _ = self.client.stop_stream();
    }
}
fn process_creation_time(pid: u32) -> Option<u64> {
    if pid == 0 {
        return None;
    }
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut creation = FILETIME::default();
        let mut exit = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        let ok = GetProcessTimes(h, &mut creation, &mut exit, &mut kernel, &mut user).is_ok();
        let _ = CloseHandle(h);
        ok.then_some(((creation.dwHighDateTime as u64) << 32) | creation.dwLowDateTime as u64)
    }
}

fn classify_process(pid: u32, my_pid: u32, name: &str) -> Option<usize> {
    if pid == 0 || pid == my_pid || name.eq_ignore_ascii_case("ffplay") {
        None
    } else if name.len() >= 7 && name[..7].eq_ignore_ascii_case("discord") {
        Some(1)
    } else if name.eq_ignore_ascii_case("spotify") {
        Some(2)
    } else {
        Some(0)
    }
}

fn snapshot_processes(my_pid: u32) -> HashMap<u32, (u32, Option<usize>)> {
    let mut map = HashMap::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return map;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let file = String::from_utf16_lossy(&entry.szExeFile[..len]);
                let stem = file
                    .strip_suffix(".exe")
                    .or_else(|| file.strip_suffix(".EXE"))
                    .unwrap_or(&file);
                let pid = entry.th32ProcessID;
                map.insert(
                    pid,
                    (
                        entry.th32ParentProcessID,
                        classify_process(pid, my_pid, stem),
                    ),
                );
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    map
}

/// Deduplicates WASAPI process-tree loopback targets so no process is captured twice
/// (e.g. `steam.exe` + child `deadlock.exe`) and no ancestor tap leaks Discord, Spotify,
/// or Lena/ffplay into another track.
fn resolve_taps(
    session_pids: &[(u32, usize)],
    tree: &HashMap<u32, (u32, Option<usize>)>,
) -> HashMap<u32, usize> {
    let ancestors = |start: u32| -> Vec<u32> {
        let mut out = Vec::new();
        let mut cur = start;
        for _ in 0..32 {
            let Some(&(ppid, _)) = tree.get(&cur) else {
                break;
            };
            if ppid == 0 || ppid == cur || !tree.contains_key(&ppid) || out.contains(&ppid) {
                break;
            }
            out.push(ppid);
            cur = ppid;
        }
        out
    };

    // Any ancestor of an excluded process (Lena, ffplay) must never be tree-tapped.
    // Any ancestor of a dedicated track (Discord=1, Spotify=2) must not be tapped on a different track.
    let mut tainted_all = HashSet::<u32>::new();
    let mut tainted_non_track = HashMap::<u32, HashSet<usize>>::new();
    for (&pid, &(_, cat)) in tree {
        match cat {
            None => {
                tainted_all.insert(pid);
                for anc in ancestors(pid) {
                    tainted_all.insert(anc);
                }
            }
            Some(ch @ (1 | 2)) => {
                for anc in ancestors(pid) {
                    tainted_non_track.entry(anc).or_default().insert(ch);
                }
            }
            Some(_) => {}
        }
    }

    let mut candidates = HashMap::<u32, usize>::new();
    for &(pid, ch) in session_pids {
        if tainted_all.contains(&pid) {
            continue;
        }
        if ancestors(pid)
            .iter()
            .any(|anc| tree.get(anc).is_some_and(|(_, cat)| cat.is_none()))
        {
            continue;
        }
        if tainted_non_track
            .get(&pid)
            .is_some_and(|child_tracks| child_tracks.iter().any(|&c| c != ch))
        {
            continue;
        }
        candidates.insert(pid, ch);
    }

    // Drop any candidate whose strict ancestor is already being tapped on the same channel,
    // because PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE captures the entire subtree.
    candidates
        .iter()
        .filter(|&(&pid, &ch)| {
            !ancestors(pid)
                .iter()
                .any(|anc| candidates.get(anc) == Some(&ch))
        })
        .map(|(&pid, &ch)| (pid, ch))
        .collect()
}

fn sessions_excluding(my_pid: u32, cfg: &AudioConfig) -> AudioResult<HashMap<u32, usize>> {
    let en = DeviceEnumerator::new()?;
    let dev = if !cfg.output_device.is_empty() {
        en.get_device(&cfg.output_device)
            .or_else(|_| en.get_default_device(&Direction::Render))?
    } else {
        en.get_default_device(&Direction::Render)?
    };
    let list = dev
        .get_iaudiosessionmanager()?
        .get_audiosessionenumerator()?;
    let raw = snapshot_processes(my_pid);
    let mut session_pids = Vec::new();
    let mut seen = HashSet::new();
    for i in 0..list.get_count()? {
        let Ok(session) = list.get_session(i) else {
            continue;
        };
        if session
            .get_state()
            .is_ok_and(|st| st == SessionState::Expired)
        {
            continue;
        }
        let Ok(pid) = session.get_process_id() else {
            continue;
        };
        if pid == 0 || pid == my_pid || !seen.insert(pid) {
            continue;
        }
        let cat = if let Some(&(_, cat)) = raw.get(&pid) {
            cat
        } else if let Some(name) = process_name(pid) {
            classify_process(pid, my_pid, &name)
        } else {
            None
        };
        if let Some(ch) = cat {
            let enabled = match ch {
                0 => cfg.track_desktop,
                1 => cfg.track_discord,
                2 => cfg.track_spotify,
                _ => true,
            };
            if enabled {
                session_pids.push((pid, ch));
            }
        }
    }

    // Verify parent links only for relevant processes (sessions + excluded/dedicated tracks)
    // using creation times so recycled Windows PIDs never form false ancestor chains.
    let mut times = HashMap::<u32, Option<u64>>::new();
    let mut get_time = |pid: u32| -> Option<u64> {
        *times
            .entry(pid)
            .or_insert_with(|| process_creation_time(pid))
    };
    let mut verified = HashMap::<u32, (u32, Option<usize>)>::new();
    let mut seeds: Vec<u32> = session_pids.iter().map(|&(pid, _)| pid).collect();
    for (&pid, &(_, cat)) in &raw {
        if matches!(cat, None | Some(1) | Some(2)) {
            seeds.push(pid);
        }
    }
    for seed in seeds {
        let mut cur = seed;
        for _ in 0..32 {
            if verified.contains_key(&cur) {
                break;
            }
            let Some(&(ppid, cat)) = raw.get(&cur) else {
                break;
            };
            let valid_parent = if ppid != 0 && ppid != cur && raw.contains_key(&ppid) {
                match (get_time(ppid), get_time(cur)) {
                    (Some(tp), Some(tc)) => tp <= tc,
                    _ => true,
                }
            } else {
                false
            };
            let linked_ppid = if valid_parent { ppid } else { 0 };
            verified.insert(cur, (linked_ppid, cat));
            if linked_ppid == 0 {
                break;
            }
            cur = linked_ppid;
        }
    }

    Ok(resolve_taps(&session_pids, &verified))
}
pub fn audio(
    mut pipe: std::process::ChildStdin,
    cfg: AudioConfig,
    shared: Shared,
    stop: Arc<AtomicBool>,
) {
    // Encoder backpressure must never stall the WASAPI packet pump; recycle buffers for zero heap churn.
    let (tx, rx) = std::sync::mpsc::sync_channel::<Box<[f32; 3840]>>(200);
    let (pool_tx, pool_rx) = std::sync::mpsc::sync_channel::<Box<[f32; 3840]>>(16);
    thread::spawn(move || {
        while let Ok(block) = rx.recv() {
            let bytes = unsafe {
                std::slice::from_raw_parts(
                    block.as_ptr().cast::<u8>(),
                    std::mem::size_of_val(&*block),
                )
            };
            if pipe.write_all(bytes).is_err() {
                break;
            }
            let _ = pool_tx.try_send(block);
        }
    });
    thread::spawn(move || {
        let _ = initialize_mta();
        let mut taps = HashMap::<u32, Tap>::new();
        let mut tick = 0u64;
        let mut peak_hold = 0f32;
        let mut next = Instant::now();
        while !stop.load(Ordering::Relaxed) {
            if tick % 200 == 0 {
                let mut active = sessions_excluding(std::process::id(), &cfg).unwrap_or_default();
                if cfg.mic {
                    active.insert(0, 3);
                }
                taps.retain(|pid, _| active.contains_key(pid));
                let mut failed = false;
                for (pid, ch) in active {
                    if let std::collections::hash_map::Entry::Vacant(e) = taps.entry(pid) {
                        match Tap::open(pid, ch, &cfg) {
                            Ok(t) => {
                                e.insert(t);
                            }
                            Err(_) => failed = true,
                        }
                    }
                }
                shared.lock().unwrap().audio_error = failed;
            }
            let mut out = pool_rx.try_recv().unwrap_or_else(|_| Box::new([0f32; 3840]));
            out.fill(0.);
            taps.retain(|_, t| t.read(&mut *out).is_ok());
            peak_hold = out.iter().fold(peak_hold, |peak, x| peak.max(x.abs()));
            if tick % 4 == 0
                && let Ok(mut s) = shared.try_lock()
            {
                s.levels
                    .push_back((now(), (peak_hold.sqrt().min(1.) * 255.) as u8));
                peak_hold = 0.;
                while s.levels.len() > 500 {
                    s.levels.pop_front();
                }
                if LIVE_VISIBLE.load(Ordering::Relaxed)
                    || AUDIO_METER_VISIBLE.load(Ordering::Relaxed)
                {
                    for i in 0..4 {
                        let peak = out
                            .chunks_exact(8)
                            .map(|f| f[i * 2].abs().max(f[i * 2 + 1].abs()))
                            .fold(0f32, f32::max);
                        s.peaks[i] = (s.peaks[i] * 0.79).max(peak.sqrt().min(1.));
                    }
                    s.mic_nr_db = taps
                        .get(&0)
                        .and_then(|t| t.ns.as_ref())
                        .map_or(0.0, |ns| ns.last_nr_db);
                }
            }
            if tx.send(out).is_err() {
                break;
            }
            tick += 1;
            next += Duration::from_millis(10);
            thread::sleep(next.saturating_duration_since(Instant::now()));
        }
    });
}
#[cfg(test)]
mod tests {
    use super::{BLOCK, BiquadHpf, HashMap, SpectralSuppressor, VecDeque, ready, resolve_taps};
    #[test]
    fn spectral_noise_suppressor_attenuates_steady_noise_and_preserves_voice() {
        let mut ns = SpectralSuppressor::new(3).unwrap(); // Strong (-28 dB)
        let mut rng = 0x9e37_79b9_7f4a_7c15u64;
        let mut next_noise = || -> f32 {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            (((rng >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0) * 0.05
        };
        // Feed 400 ms of steady fan noise so it learns the floor
        let mut blk = [0f32; 960];
        let mut quiet_out_sq = 0.0f32;
        for step in 0..40 {
            for p in blk.chunks_exact_mut(2) {
                let n = next_noise();
                p[0] = n;
                p[1] = n;
            }
            ns.process_block(&mut blk);
            if step >= 30 {
                quiet_out_sq += blk.iter().map(|v| v * v).sum::<f32>();
            }
        }
        let noise_rms = (quiet_out_sq / (10.0 * 960.0)).sqrt();
        // Now inject a 440 Hz voice tone on top of the same noise
        let mut voice_out_sq = 0.0f32;
        let mut phase = 0.0f32;
        for step in 0..20 {
            for p in blk.chunks_exact_mut(2) {
                let n = next_noise();
                let v = (phase * std::f32::consts::TAU * 440.0 / 48000.0).sin() * 0.35;
                phase += 1.0;
                p[0] = n + v;
                p[1] = n + v;
            }
            ns.process_block(&mut blk);
            if step >= 8 {
                voice_out_sq += blk.iter().map(|v| v * v).sum::<f32>();
            }
        }
        let voice_rms = (voice_out_sq / (12.0 * 960.0)).sqrt();
        assert!(noise_rms < 0.008, "steady noise should be heavily suppressed, got rms={noise_rms}");
        assert!(voice_rms > 0.15, "voice tone should pass cleanly, got rms={voice_rms}");
    }

    #[test]
    fn high_pass_removes_rumble_and_keeps_voice() {
        let mut hpf = BiquadHpf::new(120).unwrap();
        let mut low_e = 0.0f32;
        let mut hi_e = 0.0f32;
        for i in 0..4800 {
            let low = (i as f32 * std::f32::consts::TAU * 25.0 / 48000.0).sin();
            let y = hpf.step(0, low);
            if i >= 1200 {
                low_e += y * y;
            }
        }
        let mut hpf2 = BiquadHpf::new(120).unwrap();
        for i in 0..4800 {
            let hi = (i as f32 * std::f32::consts::TAU * 1000.0 / 48000.0).sin();
            let y = hpf2.step(0, hi);
            if i >= 1200 {
                hi_e += y * y;
            }
        }
        assert!(low_e < hi_e * 0.02, "25 Hz rumble should be attenuated vs 1 kHz voice");
    }

    #[test]
    fn packet_bursts_keep_contiguous_audio() {
        let mut q = VecDeque::new();
        let mut primed = false;
        for i in 0..100 {
            if i % 4 == 0 {
                q.extend(std::iter::repeat_n(1u8, 4 * BLOCK));
            }
            assert!(ready(&mut q, &mut primed));
            q.drain(..BLOCK);
        }
        assert!(q.is_empty());
    }

    #[test]
    fn deduplicates_launcher_and_game_subtree() {
        // steam.exe (100) -> deadlock.exe (200) and steamwebhelper (300) -> steamwebhelper (301)
        let tree = HashMap::from([
            (100, (0, Some(0))),
            (200, (100, Some(0))),
            (300, (100, Some(0))),
            (301, (300, Some(0))),
            (400, (0, Some(1))), // Discord
        ]);
        let taps = resolve_taps(&[(100, 0), (200, 0), (300, 0), (301, 0), (400, 1)], &tree);
        assert_eq!(taps, HashMap::from([(100, 0), (400, 1)]));
    }

    #[test]
    fn skips_shell_ancestor_of_lena_discord_or_spotify() {
        // explorer.exe (10) -> steam.exe (100) -> deadlock.exe (200)
        // explorer.exe (10) -> lena.exe (50, excluded)
        // explorer.exe (10) -> Discord.exe (400, ch 1)
        // explorer.exe (10) -> Spotify.exe (500, ch 2) -> Spotify child (501, ch 2)
        let tree = HashMap::from([
            (10, (0, Some(0))),
            (50, (10, None)),
            (51, (50, Some(0))), // helper spawned by Lena
            (100, (10, Some(0))),
            (200, (100, Some(0))),
            (400, (10, Some(1))),
            (500, (10, Some(2))),
            (501, (500, Some(2))),
        ]);
        let taps = resolve_taps(
            &[
                (10, 0),
                (51, 0),
                (100, 0),
                (200, 0),
                (400, 1),
                (500, 2),
                (501, 2),
            ],
            &tree,
        );
        assert_eq!(taps, HashMap::from([(100, 0), (400, 1), (500, 2)]));
    }

    #[test]
    fn cross_channel_taint_without_lena_still_isolates_discord() {
        // explorer.exe (10, ch 0) -> Discord.exe (400, ch 1) and chrome.exe (300, ch 0)
        let tree = HashMap::from([
            (10, (0, Some(0))),
            (300, (10, Some(0))),
            (400, (10, Some(1))),
        ]);
        let taps = resolve_taps(&[(10, 0), (300, 0), (400, 1)], &tree);
        assert_eq!(taps, HashMap::from([(300, 0), (400, 1)]));
    }

    #[test]
    #[ignore]
    fn live_parent_child_loopback_no_double_audio() {
        use std::os::windows::process::CommandExt;
        use std::process::Command;
        use wasapi::*;

        let _ = initialize_mta();
        let role = std::env::var("LENA_AUDIO_TEST_ROLE").unwrap_or_default();
        if role == "child" {
            // Render a -48 dB deterministic white-noise burst for 1.6s (inaudible, high SNR in f32).
            let dev = DeviceEnumerator::new()
                .unwrap()
                .get_default_device(&Direction::Render)
                .unwrap();
            let mut client = dev.get_iaudioclient().unwrap();
            let fmt = WaveFormat::new(32, 32, &SampleType::Float, 48000, 2, None);
            client
                .initialize_client(
                    &fmt,
                    &Direction::Render,
                    &StreamMode::EventsShared {
                        autoconvert: true,
                        buffer_duration_hns: 0,
                    },
                )
                .unwrap();
            let event = client.set_get_eventhandle().unwrap();
            let render = client.get_audiorenderclient().unwrap();
            let buf_frames = client.get_buffer_size().unwrap();
            client.start_stream().unwrap();
            let mut rng = 0x1234_5678_9abc_def0u64;
            let start = std::time::Instant::now();
            while start.elapsed() < std::time::Duration::from_millis(1600) {
                let _ = event.wait_for_event(50);
                let pad = client.get_current_padding().unwrap_or(buf_frames);
                let avail = buf_frames.saturating_sub(pad) as usize;
                if avail == 0 {
                    continue;
                }
                let mut bytes = Vec::with_capacity(avail * 8);
                for _ in 0..avail {
                    rng ^= rng << 13;
                    rng ^= rng >> 7;
                    rng ^= rng << 17;
                    let s = (((rng >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0) * 0.004;
                    bytes.extend_from_slice(&s.to_le_bytes());
                    bytes.extend_from_slice(&s.to_le_bytes());
                }
                let _ = render.write_to_device(avail, &bytes, None);
            }
            let _ = client.stop_stream();
            return;
        }
        if role == "intermediate" {
            let exe = std::env::current_exe().unwrap();
            let grandchild = Command::new(exe)
                .args([
                    "--exact",
                    "platform::tests::live_parent_child_loopback_no_double_audio",
                    "--ignored",
                    "--nocapture",
                ])
                .env("LENA_AUDIO_TEST_ROLE", "child")
                .creation_flags(0x08000000)
                .spawn()
                .unwrap();
            println!("GRANDCHILD_PID={}", grandchild.id());
            // Exit immediately so grandchild is orphaned from intermediate!
            return;
        }
        if role == "parent" {
            // Open an inactive audio session on parent (just like steam.exe does!),
            // then spawn child (or intermediate->grandchild) that plays noise.
            let dev = DeviceEnumerator::new()
                .unwrap()
                .get_default_device(&Direction::Render)
                .unwrap();
            let mut client = dev.get_iaudioclient().unwrap();
            let fmt = WaveFormat::new(32, 32, &SampleType::Float, 48000, 2, None);
            client
                .initialize_client(
                    &fmt,
                    &Direction::Render,
                    &StreamMode::EventsShared {
                        autoconvert: true,
                        buffer_duration_hns: 0,
                    },
                )
                .unwrap();
            let exe = std::env::current_exe().unwrap();
            let child_role = std::env::var("LENA_AUDIO_CHILD_ROLE").unwrap_or("child".into());
            let mut child = Command::new(exe)
                .args([
                    "--exact",
                    "platform::tests::live_parent_child_loopback_no_double_audio",
                    "--ignored",
                    "--nocapture",
                ])
                .env("LENA_AUDIO_TEST_ROLE", &child_role)
                .creation_flags(0x08000000)
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            println!("CHILD_PID={}", child.id());
            if child_role == "intermediate" {
                let out = child.wait_with_output().unwrap();
                print!("{}", String::from_utf8_lossy(&out.stdout));
                std::thread::sleep(std::time::Duration::from_millis(1900));
            } else {
                let _ = child.wait();
            }
            return;
        }

        // Orchestrator: print live sessions() first.
        let default_audio = super::AudioConfig::from_cfg(&super::Config::default());
        let live = super::sessions_excluding(std::process::id(), &default_audio).unwrap();
        println!("Live resolved sessions ({}): {:?}", live.len(), live);

        // Helper to measure max autocorrelation for lags 5ms..50ms on a 48kHz mono slice
        let max_echo_corr = |samples: &[f32]| -> (f32, f32) {
            let e0: f64 = samples.iter().map(|&v| (v as f64) * (v as f64)).sum();
            if e0 < 1e-9 {
                return (0.0, 0.0);
            }
            let mut best_c = 0.0f32;
            let mut best_ms = 0.0f32;
            for lag in (240..2400).step_by(48) {
                let s: f64 = samples[..samples.len() - lag]
                    .iter()
                    .zip(&samples[lag..])
                    .map(|(&a, &b)| (a as f64) * (b as f64))
                    .sum();
                let c = (s / e0) as f32;
                if c.abs() > best_c.abs() {
                    best_c = c;
                    best_ms = lag as f32 / 48.0;
                }
            }
            (best_c, best_ms)
        };

        // 1. Test direct parent -> child: verify sessions() deduplicates child and parent tap captures clean single audio
        let exe = std::env::current_exe().unwrap();
        let parent = Command::new(&exe)
            .args([
                "--exact",
                "platform::tests::live_parent_child_loopback_no_double_audio",
                "--ignored",
                "--nocapture",
            ])
            .env("LENA_AUDIO_TEST_ROLE", "parent")
            .env("LENA_AUDIO_CHILD_ROLE", "child")
            .creation_flags(0x08000000)
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let parent_pid = parent.id();
        std::thread::sleep(std::time::Duration::from_millis(350));
        let resolved = super::sessions_excluding(0, &default_audio).unwrap();
        println!("Direct parent={parent_pid}: resolved has parent={}", resolved.contains_key(&parent_pid));
        assert!(resolved.contains_key(&parent_pid), "parent should be tapped");

        // Capture ONLY from parent tap for 1.0s
        let mut tap_p = super::Tap::open(parent_pid, 0, &default_audio).unwrap();
        let mut mono = Vec::with_capacity(48000);
        let mut out = [0f32; 3840];
        for _ in 0..100 {
            out.fill(0.0);
            let _ = tap_p.read(&mut out);
            for f in out.chunks_exact(8) {
                mono.push(f[0]);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let output = parent.wait_with_output().unwrap();
        let stdout = String::from_utf8_lossy(&output.stdout);
        let child_pid: u32 = stdout
            .lines()
            .find_map(|l| l.strip_prefix("CHILD_PID="))
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        assert!(
            !resolved.contains_key(&child_pid),
            "child {child_pid} must be deduplicated when parent {parent_pid} is tapped!"
        );
        let rms = (mono.iter().map(|v| v * v).sum::<f32>() / mono.len() as f32).sqrt();
        let (corr, lag_ms) = max_echo_corr(&mono);
        println!("Direct parent-only tap: rms={rms:.6} max_echo_corr={corr:+.4} at {lag_ms:.1}ms");
        assert!(rms > 0.0005, "parent tap must capture child audio! rms={rms}");
        assert!(corr.abs() < 0.12, "parent-only tap must have no echo! corr={corr} at {lag_ms}ms");

        // 2. Empirical check: parent -> exited intermediate -> grandchild
        let parent2 = Command::new(&exe)
            .args([
                "--exact",
                "platform::tests::live_parent_child_loopback_no_double_audio",
                "--ignored",
                "--nocapture",
            ])
            .env("LENA_AUDIO_TEST_ROLE", "parent")
            .env("LENA_AUDIO_CHILD_ROLE", "intermediate")
            .creation_flags(0x08000000)
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let parent2_pid = parent2.id();
        std::thread::sleep(std::time::Duration::from_millis(450));
        let mut tap_p2 = super::Tap::open(parent2_pid, 0, &default_audio).unwrap();
        let mut mono2 = Vec::with_capacity(48000);
        for _ in 0..80 {
            out.fill(0.0);
            let _ = tap_p2.read(&mut out);
            for f in out.chunks_exact(8) {
                mono2.push(f[0]);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let out2 = parent2.wait_with_output().unwrap();
        let rms2 = (mono2.iter().map(|v| v * v).sum::<f32>() / mono2.len() as f32).sqrt();
        println!(
            "Orphaned grandchild via parent tap: rms={rms2:.6}, stdout={}",
            String::from_utf8_lossy(&out2.stdout).trim()
        );
    }
}
