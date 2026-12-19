use super::*;
use std::io::BufReader;
use std::sync::atomic::AtomicU64;
use windows::{
    Win32::Networking::WinHttp::*,
    core::{PCWSTR, PWSTR},
};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DEFAULT_REPO: &str = "SpectateHaZe/lena";

static CHECK_IN_FLIGHT: AtomicBool = AtomicBool::new(false);
static INSTALL_IN_FLIGHT: AtomicBool = AtomicBool::new(false);
pub static RESTART_REQUESTED: AtomicBool = AtomicBool::new(false);
pub static UPDATE_DOWNLOADED: AtomicU64 = AtomicU64::new(0);
pub static UPDATE_TOTAL: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
    pub pre: Option<String>,
}

impl Version {
    pub fn parse(raw: &str) -> Option<Self> {
        let s = raw.trim();
        let s = s.strip_prefix('v').or_else(|| s.strip_prefix('V')).unwrap_or(s);
        let s = s.split('+').next().unwrap_or(s);
        let (core, pre) = match s.split_once('-') {
            Some((c, p)) => (c, Some(p.to_string())),
            None => (s, None),
        };
        let mut parts = core.split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next().unwrap_or("0").parse().ok()?;
        let patch = parts.next().unwrap_or("0").parse().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
            pre,
        })
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.pre, &other.pre) {
                (None, None) => std::cmp::Ordering::Equal,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (Some(_), None) => std::cmp::Ordering::Less,
                (Some(a), Some(b)) => a.cmp(b),
            })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Clone, Debug)]
pub struct ReleaseInfo {
    pub version: String,
    pub tag: String,
    pub notes: String,
    pub html_url: String,
    pub asset_name: String,
    pub download_url: String,
    pub asset_size: u64,
    pub checksum_url: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    UpToDate {
        checked_at: i64,
    },
    Available(ReleaseInfo),
    Downloading {
        info: ReleaseInfo,
    },
    Installing {
        version: String,
    },
    Error(String),
}

pub fn repo_slug() -> String {
    std::env::var("LENA_UPDATE_REPO")
        .ok()
        .map(|s| s.trim().trim_matches('/').to_string())
        .filter(|s| s.contains('/'))
        .unwrap_or_else(|| DEFAULT_REPO.to_string())
}

pub fn releases_page_url() -> String {
    format!("https://github.com/{}/releases", repo_slug())
}

pub fn repo_page_url() -> String {
    format!("https://github.com/{}", repo_slug())
}

pub fn cleanup_stale_files() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let old = exe.with_extension("exe.old");
    let staging = exe.with_extension("exe.new");
    let _ = fs::remove_file(&old);
    let _ = fs::remove_file(&staging);
}

pub fn start(shared: Shared) {
    thread::spawn(move || {
        // Delay first check so startup stays instant with zero network stall.
        thread::sleep(Duration::from_secs(4));
        let mut startup = std::env::args().any(|a| a == "--background")
            && !std::env::args().any(|a| a == "--updated");
        loop {
            let (closing, enabled) = {
                let s = shared.lock().unwrap();
                (s.closing, s.cfg.auto_update)
            };
            if closing {
                break;
            }
            if enabled {
                check_inner(&shared, true);
                if startup && tray::hidden() {
                    let s = shared.lock().unwrap();
                    if s.cfg.auto_install && let UpdateStatus::Available(info) = &s.update {
                        install(shared.clone(), info.clone(), true);
                    }
                }
            }
            startup = false;
            // Re-check every 4 hours, waking up quickly on shutdown.
            for _ in 0..(4 * 60 * 60 / 5) {
                if shared.lock().unwrap().closing {
                    return;
                }
                thread::sleep(Duration::from_secs(5));
            }
        }
    });
}

pub fn check_now(shared: Shared) {
    thread::spawn(move || {
        check_inner(&shared, false);
    });
}

pub fn download_and_install(shared: Shared, info: ReleaseInfo) {
    install(shared, info, false);
}

fn install(shared: Shared, info: ReleaseInfo, automatic: bool) {
    if INSTALL_IN_FLIGHT.swap(true, Ordering::SeqCst) {
        return;
    }
    thread::spawn(move || {
        let res = run_install(&shared, &info, automatic);
        if let Err(err) = res {
            let mut s = shared.lock().unwrap();
            s.update = UpdateStatus::Error(err.clone());
            s.notice = format!("Update failed: {err}");
            touch_state();
        }
        INSTALL_IN_FLIGHT.store(false, Ordering::SeqCst);
    });
}

fn check_inner(shared: &Shared, silent: bool) {
    if INSTALL_IN_FLIGHT.load(Ordering::SeqCst) {
        return;
    }
    if CHECK_IN_FLIGHT.swap(true, Ordering::SeqCst) {
        return;
    }
    if !silent {
        let mut s = shared.lock().unwrap();
        s.update = UpdateStatus::Checking;
        touch_state();
    }
    let result = fetch_latest_release(&repo_slug());
    {
        let mut s = shared.lock().unwrap();
        match result {
            Ok(Some(info)) => {
                let current = Version::parse(CURRENT_VERSION);
                let remote = Version::parse(&info.version);
                if let (Some(cur), Some(rem)) = (current, remote)
                    && rem > cur
                {
                    s.update = UpdateStatus::Available(info);
                } else if !silent || matches!(s.update, UpdateStatus::Idle | UpdateStatus::Checking)
                {
                    s.update = UpdateStatus::UpToDate { checked_at: now() };
                }
            }
            Ok(None) => {
                if !silent {
                    s.update = UpdateStatus::UpToDate { checked_at: now() };
                }
            }
            Err(err) => {
                if !silent {
                    s.update = UpdateStatus::Error(err);
                }
            }
        }
        touch_state();
    }
    CHECK_IN_FLIGHT.store(false, Ordering::SeqCst);
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

fn fetch_latest_release(repo: &str) -> Result<Option<ReleaseInfo>, String> {
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let resp = http_get_bytes(&url, true)?;
    if resp.status == 404 {
        return Ok(None);
    }
    if resp.status == 403 {
        return Err("GitHub API rate limit reached — try again later".into());
    }
    if resp.status != 200 {
        return Err(format!("GitHub returned HTTP {}", resp.status));
    }
    let rel: GhRelease =
        serde_json::from_slice(&resp.body).map_err(|_| "Invalid release metadata".to_string())?;
    if rel.draft || rel.prerelease {
        return Ok(None);
    }
    let version = rel
        .tag_name
        .trim()
        .strip_prefix('v')
        .or_else(|| rel.tag_name.trim().strip_prefix('V'))
        .unwrap_or(rel.tag_name.trim())
        .to_string();

    let exe_asset = select_exe_asset(&rel.assets)
        .ok_or_else(|| "Release is missing a Windows lena.exe asset".to_string())?;

    let checksum_url = rel
        .assets
        .iter()
        .find(|a| {
            let n = a.name.to_ascii_lowercase();
            n == "sha256sums.txt"
                || n == "checksums.txt"
                || n == format!("{}.sha256", exe_asset.name.to_ascii_lowercase())
        })
        .map(|a| a.browser_download_url.clone());

    Ok(Some(ReleaseInfo {
        version,
        tag: rel.tag_name,
        notes: rel.body.unwrap_or_default().trim().to_string(),
        html_url: if rel.html_url.is_empty() {
            releases_page_url()
        } else {
            rel.html_url
        },
        asset_name: exe_asset.name.clone(),
        download_url: exe_asset.browser_download_url.clone(),
        asset_size: exe_asset.size,
        checksum_url,
    }))
}

fn select_exe_asset(assets: &[GhAsset]) -> Option<&GhAsset> {
    assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("lena.exe"))
        .or_else(|| {
            assets.iter().find(|a| {
                let n = a.name.to_ascii_lowercase();
                n.starts_with("lena") && n.ends_with(".exe")
            })
        })
}

fn run_install(shared: &Shared, info: &ReleaseInfo, automatic: bool) -> Result<(), String> {
    let exe_path =
        std::env::current_exe().map_err(|e| format!("Cannot locate current executable: {e}"))?;
    let exe_dir = exe_path
        .parent()
        .ok_or_else(|| "Cannot determine executable folder".to_string())?;

    // Check write permission before spending bandwidth downloading the binary.
    let probe = exe_dir.join(".lena-update-write-test");
    fs::write(&probe, b"ok").map_err(|_| {
        "Cannot write to Lena's install folder. Move Lena to a writable folder or download from GitHub."
            .to_string()
    })?;
    let _ = fs::remove_file(&probe);

    let staging = exe_path.with_extension("exe.new");
    let backup = exe_path.with_extension("exe.old");
    let _ = fs::remove_file(&staging);

    UPDATE_DOWNLOADED.store(0, Ordering::Relaxed);
    UPDATE_TOTAL.store(info.asset_size, Ordering::Relaxed);
    {
        let mut s = shared.lock().unwrap();
        s.update = UpdateStatus::Downloading { info: info.clone() };
        touch_state();
    }

    // Download the new executable with live progress reporting.
    if let Err(e) = http_download_file(&info.download_url, &staging, info.asset_size) {
        let _ = fs::remove_file(&staging);
        return Err(e);
    }

    // Sanity check: must be a real Windows PE executable (>= 512 KB, starts with "MZ").
    let meta = fs::metadata(&staging).map_err(|e| format!("Downloaded file missing: {e}"))?;
    if meta.len() < 512 * 1024 {
        let _ = fs::remove_file(&staging);
        return Err("Downloaded update looks incomplete or corrupted".into());
    }
    {
        let mut f = fs::File::open(&staging).map_err(|e| format!("Cannot verify update: {e}"))?;
        let mut magic = [0u8; 2];
        f.read_exact(&mut magic)
            .map_err(|_| "Cannot read update header".to_string())?;
        if &magic != b"MZ" {
            let _ = fs::remove_file(&staging);
            return Err("Downloaded file is not a valid Windows executable".into());
        }
    }

    let url = info.checksum_url.as_ref().ok_or("Missing release checksums")?;
    let resp = http_get_bytes(url, false)?;
    let expected = parse_sha256_for(&String::from_utf8_lossy(&resp.body), &info.asset_name);
    let actual = sha256_file(&staging)?;
    if resp.status != 200 || !expected.is_some_and(|v| actual.eq_ignore_ascii_case(&v)) {
        let _ = fs::remove_file(&staging);
        return Err("Update checksum missing or invalid".into());
    }

    // Keep capture running if replacement or launch fails. The child waits for instance.lock.
    let mut state = shared.lock().unwrap();
    if state.closing || state.exporting > 0 || !state.quick.is_empty() || state.importing > 0
        || (automatic && (!state.cfg.auto_update || !state.cfg.auto_install || !tray::hidden())) {
        state.update = UpdateStatus::Available(info.clone());
        touch_state();
        return Ok(());
    }
    // Atomic binary replacement: Windows allows renaming a running .exe in place.
    let _ = fs::remove_file(&backup);
    if let Err(e) = fs::rename(&exe_path, &backup) {
        let _ = fs::remove_file(&staging);
        return Err(format!("Could not stage existing binary: {e}"));
    }
    if let Err(e) = fs::rename(&staging, &exe_path) {
        // Roll back immediately so the install is never left broken.
        let _ = fs::rename(&backup, &exe_path);
        let _ = fs::remove_file(&staging);
        return Err(format!("Could not install new binary: {e}"));
    }

    // Spawn the newly installed binary; `--updated` makes it wait briefly for our instance.lock.
    let mut launch = Command::new(&exe_path);
    launch.arg("--updated");
    if automatic { launch.arg("--background"); }
    if let Err(e) = launch.spawn() {
        // Roll back if launch fails.
        let _ = fs::remove_file(&exe_path);
        let _ = fs::rename(&backup, &exe_path);
        return Err(format!("Could not launch updated Lena: {e}"));
    }

    state.update = UpdateStatus::Installing { version: info.version.clone() };
    state.closing = true;
    state.cfg.enabled = false;
    state.generation += 1;
    drop(state);
    touch_state();
    for _ in 0..100 {
        if shared.lock().unwrap().stopped {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }

    // Tell the GPUI event loop to quit cleanly so instance.lock is released immediately.
    RESTART_REQUESTED.store(true, Ordering::SeqCst);
    touch_state();
    // Safety net: if the window is minimized/unfocused and GPUI doesn't pump immediately, exit cleanly.
    thread::sleep(Duration::from_millis(1200));
    std::process::exit(0);
}

// -----------------------------------------------------------------------------
// Native Windows WinHTTP client (zero external TLS/HTTP dependencies)
// -----------------------------------------------------------------------------
struct HttpResponse {
    status: u32,
    body: Vec<u8>,
}

struct WinHttpHandle(*mut core::ffi::c_void);
impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct ParsedUrl {
    host: Vec<u16>,
    path: Vec<u16>,
    port: u16,
    secure: bool,
}

fn crack_url(url: &str) -> Result<ParsedUrl, String> {
    let url_w = wide(url);
    let mut host_buf = vec![0u16; 256];
    let mut path_buf = vec![0u16; 2048];
    let mut comps = URL_COMPONENTS {
        dwStructSize: std::mem::size_of::<URL_COMPONENTS>() as u32,
        lpszHostName: PWSTR(host_buf.as_mut_ptr()),
        dwHostNameLength: host_buf.len() as u32,
        lpszUrlPath: PWSTR(path_buf.as_mut_ptr()),
        dwUrlPathLength: path_buf.len() as u32,
        ..Default::default()
    };
    unsafe {
        WinHttpCrackUrl(&url_w[..url_w.len() - 1], 0, &mut comps)
            .map_err(|_| "Invalid update URL".to_string())?;
    }
    host_buf.truncate(comps.dwHostNameLength as usize);
    host_buf.push(0);
    path_buf.truncate(comps.dwUrlPathLength as usize);
    path_buf.push(0);
    Ok(ParsedUrl {
        host: host_buf,
        path: path_buf,
        port: comps.nPort,
        secure: comps.nScheme == WINHTTP_INTERNET_SCHEME(2), // INTERNET_SCHEME_HTTPS
    })
}

fn open_winhttp_request(
    url: &str,
    github_api: bool,
) -> Result<(WinHttpHandle, WinHttpHandle, WinHttpHandle, u32, u64), String> {
    let parsed = crack_url(url)?;
    let ua = wide(&format!("lena/{CURRENT_VERSION}"));
    let session = unsafe {
        let mut h = WinHttpOpen(
            PCWSTR(ua.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if h.is_null() {
            h = WinHttpOpen(
                PCWSTR(ua.as_ptr()),
                WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            );
        }
        if h.is_null() {
            return Err("Could not initialize Windows HTTP client".into());
        }
        let _ = WinHttpSetTimeouts(h, 10_000, 10_000, 15_000, 30_000);
        WinHttpHandle(h)
    };

    let connect = unsafe {
        let h = WinHttpConnect(session.0, PCWSTR(parsed.host.as_ptr()), parsed.port, 0);
        if h.is_null() {
            return Err("Could not connect to GitHub".into());
        }
        WinHttpHandle(h)
    };

    let verb = wide("GET");
    let flags = if parsed.secure {
        WINHTTP_FLAG_SECURE
    } else {
        WINHTTP_OPEN_REQUEST_FLAGS(0)
    };
    let request = unsafe {
        let h = WinHttpOpenRequest(
            connect.0,
            PCWSTR(verb.as_ptr()),
            PCWSTR(parsed.path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            flags,
        );
        if h.is_null() {
            return Err("Could not create HTTP request".into());
        }
        WinHttpHandle(h)
    };

    unsafe {
        // Follow GitHub release redirects (github.com -> objects.githubusercontent.com).
        let policy = WINHTTP_OPTION_REDIRECT_POLICY_ALWAYS;
        let _ = WinHttpSetOption(
            Some(request.0),
            WINHTTP_OPTION_REDIRECT_POLICY,
            Some(&policy.to_ne_bytes()),
        );

        let headers = if github_api {
            wide("Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n")
        } else {
            wide("Accept: application/octet-stream\r\n")
        };
        let _ = WinHttpAddRequestHeaders(
            request.0,
            &headers[..headers.len() - 1],
            WINHTTP_ADDREQ_FLAG_ADD,
        );

        WinHttpSendRequest(request.0, None, None, 0, 0, 0)
            .map_err(|_| "Could not reach GitHub — check your internet connection".to_string())?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())
            .map_err(|_| "No response from GitHub".to_string())?;

        let mut status: u32 = 0;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut status as *mut u32).cast()),
            &mut status_len,
            std::ptr::null_mut(),
        )
        .map_err(|_| "Could not read HTTP status".to_string())?;

        let mut content_len: u64 = 0;
        let mut cl_buf = [0u16; 32];
        let mut cl_bytes = (cl_buf.len() * 2) as u32;
        if WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_CONTENT_LENGTH,
            PCWSTR::null(),
            Some(cl_buf.as_mut_ptr().cast()),
            &mut cl_bytes,
            std::ptr::null_mut(),
        )
        .is_ok()
        {
            let chars = (cl_bytes as usize) / 2;
            let s = String::from_utf16_lossy(&cl_buf[..chars]);
            if let Ok(n) = s.trim().parse::<u64>() {
                content_len = n;
            }
        }
        Ok((session, connect, request, status, content_len))
    }
}

fn http_get_bytes(url: &str, github_api: bool) -> Result<HttpResponse, String> {
    let (_session, _connect, request, status, content_len) =
        open_winhttp_request(url, github_api)?;
    let mut body = Vec::with_capacity((content_len as usize).min(2 * 1024 * 1024));
    let mut buf = [0u8; 16 * 1024];
    loop {
        let mut read = 0u32;
        unsafe {
            WinHttpReadData(
                request.0,
                buf.as_mut_ptr().cast(),
                buf.len() as u32,
                &mut read,
            )
            .map_err(|_| "Interrupted while reading response".to_string())?;
        }
        if read == 0 {
            break;
        }
        body.extend_from_slice(&buf[..read as usize]);
        if body.len() > 8 * 1024 * 1024 {
            return Err("Response too large".into());
        }
    }
    Ok(HttpResponse { status, body })
}

fn http_download_file(url: &str, dest: &Path, fallback_total: u64) -> Result<(), String> {
    let (_session, _connect, request, status, content_len) = open_winhttp_request(url, false)?;
    if status != 200 {
        return Err(format!("Download failed with HTTP {status}"));
    }
    let total = if content_len > 0 {
        content_len
    } else {
        fallback_total
    };
    UPDATE_TOTAL.store(total, Ordering::Relaxed);
    let mut file = fs::File::create(dest).map_err(|e| format!("Cannot create staging file: {e}"))?;
    let mut buf = vec![0u8; 64 * 1024];
    let mut downloaded = 0u64;
    let mut last_notify = Instant::now();
    loop {
        let mut read = 0u32;
        unsafe {
            WinHttpReadData(
                request.0,
                buf.as_mut_ptr().cast(),
                buf.len() as u32,
                &mut read,
            )
            .map_err(|_| "Download interrupted — please try again".to_string())?;
        }
        if read == 0 {
            break;
        }
        file.write_all(&buf[..read as usize])
            .map_err(|e| format!("Failed writing update: {e}"))?;
        downloaded += read as u64;
        UPDATE_DOWNLOADED.store(downloaded, Ordering::Relaxed);
        if last_notify.elapsed() >= Duration::from_millis(120) {
            last_notify = Instant::now();
            touch_state();
        }
    }
    file.flush()
        .map_err(|e| format!("Failed flushing update: {e}"))?;
    UPDATE_DOWNLOADED.store(downloaded, Ordering::Relaxed);
    touch_state();
    Ok(())
}

// -----------------------------------------------------------------------------
// Pure-Rust SHA-256 (FIPS 180-4) for verifying release downloads
// -----------------------------------------------------------------------------
const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

struct Sha256 {
    h: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_bytes: u64,
}

impl Sha256 {
    fn new() -> Self {
        Self {
            h: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buf: [0; 64],
            buf_len: 0,
            total_bytes: 0,
        }
    }

    fn compress(h: &mut [u32; 8], block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = *h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (dst, add) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *dst = dst.wrapping_add(add);
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_bytes += data.len() as u64;
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                Self::compress(&mut self.h, &block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let block: &[u8; 64] = data[..64].try_into().unwrap();
            Self::compress(&mut self.h, block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finalize_hex(mut self) -> String {
        let bits = self.total_bytes * 8;
        self.update(&[0x80]);
        let pad = if self.buf_len <= 56 {
            56 - self.buf_len
        } else {
            120 - self.buf_len
        };
        let zeros = [0u8; 64];
        let mut rem = pad;
        while rem > 0 {
            let n = rem.min(64);
            self.update(&zeros[..n]);
            rem -= n;
        }
        self.update(&bits.to_be_bytes());
        let mut out = String::with_capacity(64);
        for word in self.h {
            use std::fmt::Write;
            let _ = write!(&mut out, "{word:08x}");
        }
        out
    }
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let file = fs::File::open(path).map_err(|e| format!("Cannot read file for SHA-256: {e}"))?;
    let mut reader = BufReader::new(file);
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("Failed hashing update: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize_hex())
}

pub fn parse_sha256_for(text: &str, filename: &str) -> Option<String> {
    let target = filename.to_ascii_lowercase();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let hash = parts.next()?;
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        match parts.next() {
            Some(name) => {
                let clean = name.trim_start_matches('*').rsplit(['/', '\\']).next().unwrap_or(name);
                if clean.to_ascii_lowercase() == target {
                    return Some(hash.to_ascii_lowercase());
                }
            }
            None => {
                // Single-hash `.sha256` file without filename.
                return Some(hash.to_ascii_lowercase());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_ordering_handles_v_prefix_and_prerelease() {
        let v010 = Version::parse("v0.1.0").unwrap();
        let v020_rc = Version::parse("v0.2.0-rc.1").unwrap();
        let v020 = Version::parse("0.2.0").unwrap();
        let v0100 = Version::parse("v0.10.0").unwrap();
        let v100 = Version::parse("1.0.0+build42").unwrap();
        assert!(v010 < v020_rc);
        assert!(v020_rc < v020);
        assert!(v020 < v0100);
        assert!(v0100 < v100);
        assert_eq!(Version::parse("v0.2.0"), Version::parse("0.2.0"));
        assert!(Version::parse("not-a-version").is_none());
    }

    #[test]
    fn sha256_matches_nist_vectors() {
        let h_empty = Sha256::new().finalize_hex();
        assert_eq!(
            h_empty,
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        let mut h_abc = Sha256::new();
        h_abc.update(b"abc");
        assert_eq!(
            h_abc.finalize_hex(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let mut h_long = Sha256::new();
        h_long.update(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq");
        assert_eq!(
            h_long.finalize_hex(),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn parses_sha256sums_lines() {
        let sums = "\
e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  Lena-v0.2.0-windows-x64.zip
BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD *lena.exe
";
        assert_eq!(
            parse_sha256_for(sums, "lena.exe").as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
        assert_eq!(
            parse_sha256_for(sums, "missing.exe"),
            None
        );
        assert_eq!(
            parse_sha256_for(
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
                "lena.exe"
            )
            .as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
    }
}
