use super::*;
use std::ffi::c_void;
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::sync::mpsc;
use windows::Win32::{
    Foundation::{HANDLE, INVALID_HANDLE_VALUE, RECT},
    Graphics::{
        Direct3D::{D3D_DRIVER_TYPE_UNKNOWN, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1},
        Direct3D11::*,
        Dxgi::{Common::*, *},
    },
    Media::MediaFoundation::*,
    Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_OUTBOUND},
    System::{
        Com::{COINIT_MULTITHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize},
        Pipes::{ConnectNamedPipe, CreateNamedPipeW, PIPE_TYPE_BYTE, PIPE_WAIT},
        Variant::VARIANT,
    },
};
use windows::core::{HSTRING, Interface};

const RING: usize = 8;
const MF_VERSION_VAL: u32 = (2 << 16) | 0x0070;

fn mpeg_crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= (b as u32) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 != 0 {
                (crc << 1) ^ 0x04C1_1DB7
            } else {
                crc << 1
            };
        }
    }
    crc
}

/// Minimal single-program H.264 MPEG-TS muxer so FFmpeg receives exact 90 kHz PTS
/// and keyframe flags directly on the video pipe (keeping perfect lockstep with audio).
struct TsWriter<W: Write> {
    out: W,
    cc_pat: u8,
    cc_pmt: u8,
    cc_vid: u8,
    buf: Vec<u8>,
    payload: Vec<u8>,
}

impl<W: Write> TsWriter<W> {
    fn new(out: W) -> Self {
        Self {
            out,
            cc_pat: 0,
            cc_pmt: 0,
            cc_vid: 0,
            buf: Vec::with_capacity(64 * 1024),
            payload: Vec::with_capacity(64 * 1024),
        }
    }

    fn push_psi(&mut self, pid: u16, cc: &mut u8, section: &[u8]) {
        let mut pkt = [0xFFu8; 188];
        pkt[0] = 0x47;
        pkt[1] = 0x40 | ((pid >> 8) as u8 & 0x1F);
        pkt[2] = (pid & 0xFF) as u8;
        pkt[3] = 0x10 | (*cc & 0x0F);
        *cc = (*cc + 1) & 0x0F;
        pkt[4] = 0x00; // pointer_field
        let n = section.len();
        pkt[5..5 + n].copy_from_slice(section);
        let crc = mpeg_crc32(section).to_be_bytes();
        pkt[5 + n..9 + n].copy_from_slice(&crc);
        self.buf.extend_from_slice(&pkt);
    }

    fn write_tables(&mut self) {
        let pat = [
            0x00, 0xB0, 0x0D, 0x00, 0x01, 0xC1, 0x00, 0x00, 0x00, 0x01, 0xF0, 0x00,
        ];
        let pmt = [
            0x02, 0xB0, 0x12, 0x00, 0x01, 0xC1, 0x00, 0x00, 0xE1, 0x00, 0xF0, 0x00, 0x1B, 0xE1,
            0x00, 0xF0, 0x00,
        ];
        let mut c_pat = self.cc_pat;
        let mut c_pmt = self.cc_pmt;
        self.push_psi(0x0000, &mut c_pat, &pat);
        self.push_psi(0x1000, &mut c_pmt, &pmt);
        self.cc_pat = c_pat;
        self.cc_pmt = c_pmt;
    }

    fn write_frame(&mut self, annexb: &[u8], pts_90k: u64, keyframe: bool) -> std::io::Result<()> {
        self.buf.clear();
        if keyframe || self.cc_pat == 0 {
            self.write_tables();
        }
        let pts = pts_90k & 0x1_FFFF_FFFF;
        let pes_hdr = [
            0x00,
            0x00,
            0x01,
            0xE0,
            0x00,
            0x00,
            0x80,
            0x80,
            0x05,
            (0x21 | (((pts >> 30) & 0x07) << 1)) as u8,
            ((pts >> 22) & 0xFF) as u8,
            (0x01 | (((pts >> 15) & 0x7F) << 1)) as u8,
            ((pts >> 7) & 0xFF) as u8,
            (0x01 | ((pts & 0x7F) << 1)) as u8,
        ];
        let has_aud = annexb.starts_with(&[0, 0, 0, 1, 9]) || annexb.starts_with(&[0, 0, 1, 9]);
        let aud: &[u8] = if has_aud {
            &[]
        } else {
            &[0x00, 0x00, 0x00, 0x01, 0x09, 0xF0]
        };

        self.payload.clear();
        self.payload.extend_from_slice(&pes_hdr);
        self.payload.extend_from_slice(aud);
        self.payload.extend_from_slice(annexb);

        let mut offset = 0usize;
        let mut first = true;
        while offset < self.payload.len() {
            let mut pkt = [0xFFu8; 188];
            let rem = self.payload.len() - offset;
            let need_rai = first && keyframe;
            let (afc, data_start) = if need_rai && rem >= 182 {
                pkt[4] = 1; // adaptation_field_length
                pkt[5] = 0x40; // random_access_indicator
                (0x30u8, 6usize)
            } else if rem < 184 {
                let pad = 184 - rem;
                pkt[4] = (pad - 1) as u8;
                if pad >= 2 {
                    pkt[5] = if need_rai { 0x40 } else { 0x00 };
                }
                (0x30u8, 4 + pad)
            } else {
                (0x10u8, 4usize)
            };
            pkt[0] = 0x47;
            pkt[1] = if first { 0x41 } else { 0x01 };
            pkt[2] = 0x00; // PID 0x0100
            pkt[3] = afc | (self.cc_vid & 0x0F);
            self.cc_vid = (self.cc_vid + 1) & 0x0F;
            let take = 188 - data_start;
            pkt[data_start..188].copy_from_slice(&self.payload[offset..offset + take]);
            self.buf.extend_from_slice(&pkt);
            offset += take;
            first = false;
        }
        self.out.write_all(&self.buf)
    }
}

struct ComMfGuard;
impl ComMfGuard {
    fn init() -> Result<Self, String> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION_VAL, MFSTARTUP_LITE)
                .map_err(|e| format!("MFStartup: {e}"))?;
        }
        Ok(Self)
    }
}
impl Drop for ComMfGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
            CoUninitialize();
        }
    }
}

pub fn create_video_pipe(name: &str) -> Result<OwnedHandle, String> {
    let wide = HSTRING::from(name);
    let handle = unsafe {
        CreateNamedPipeW(
            &wide,
            PIPE_ACCESS_OUTBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_WAIT,
            1,
            2 * 1024 * 1024,
            0,
            0,
            None,
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(format!(
            "CreateNamedPipeW failed: {}",
            std::io::Error::last_os_error()
        ));
    }
    Ok(unsafe { OwnedHandle::from_raw_handle(handle.0) })
}

pub fn unblock_pipe(name: &str) {
    let _ = std::fs::OpenOptions::new().read(true).open(name);
}

fn pack_u64(hi: u32, lo: u32) -> u64 {
    ((hi as u64) << 32) | (lo as u64)
}

fn target_size(src_w: u32, src_h: u32, height: u32) -> (u32, u32) {
    let out_h = (height & !1).max(2);
    let out_w = ((((src_w as u64 * out_h as u64) + (src_h as u64 / 2)) / src_h.max(1) as u64) as u32
        & !1)
        .max(2);
    (out_w, out_h)
}

fn fit_rect(src_w: u32, src_h: u32, dst_w: u32, dst_h: u32) -> RECT {
    let scale = (dst_w as f64 / src_w.max(1) as f64).min(dst_h as f64 / src_h.max(1) as f64);
    let w = ((src_w as f64 * scale).round() as i32).clamp(2, dst_w as i32);
    let h = ((src_h as f64 * scale).round() as i32).clamp(2, dst_h as i32);
    let x = (dst_w as i32 - w) / 2;
    let y = (dst_h as i32 - h) / 2;
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}

pub fn monitors() -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    unsafe {
        if let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() {
            let mut a = 0u32;
            while let Ok(adapter) = factory.EnumAdapters1(a) {
                let mut o = 0u32;
                while let Ok(output) = adapter.EnumOutputs(o) {
                    if let Ok(desc) = output.GetDesc() {
                        let w = (desc.DesktopCoordinates.right - desc.DesktopCoordinates.left)
                            .max(2) as u32;
                        let h = (desc.DesktopCoordinates.bottom - desc.DesktopCoordinates.top)
                            .max(2) as u32;
                        out.push((w, h));
                    }
                    o += 1;
                }
                a += 1;
            }
        }
    }
    out
}

fn pick_output(monitor: u32) -> Result<(IDXGIAdapter1, IDXGIOutput1, u32, u32), String> {
    unsafe {
        let factory: IDXGIFactory1 =
            CreateDXGIFactory1().map_err(|e| format!("CreateDXGIFactory1: {e}"))?;
        let mut idx = 0u32;
        let mut a = 0u32;
        while let Ok(adapter) = factory.EnumAdapters1(a) {
            let mut o = 0u32;
            while let Ok(output) = adapter.EnumOutputs(o) {
                if idx == monitor {
                    let desc = output.GetDesc().map_err(|e| format!("GetDesc: {e}"))?;
                    let w = (desc.DesktopCoordinates.right - desc.DesktopCoordinates.left).max(2)
                        as u32;
                    let h = (desc.DesktopCoordinates.bottom - desc.DesktopCoordinates.top).max(2)
                        as u32;
                    let out1: IDXGIOutput1 =
                        output.cast().map_err(|e| format!("IDXGIOutput1: {e}"))?;
                    return Ok((adapter, out1, w, h));
                }
                idx += 1;
                o += 1;
            }
            a += 1;
        }
        Err(format!("monitor {monitor} not found"))
    }
}

/// Every duplication costs a full-screen surface that the driver frees late, so
/// recreating a lost one each frame fills the graphics card and stalls the game.
const RETRY: Duration = Duration::from_millis(250);
const RETRY_UNSTABLE: Duration = Duration::from_secs(1);
const LOSS_WINDOW: Duration = Duration::from_millis(3500);

/// Counts recent losses; true once duplication clearly cannot hold on.
#[derive(Default)]
struct LossTracker(std::collections::VecDeque<Instant>);

impl LossTracker {
    fn lost(&mut self, now: Instant) -> bool {
        self.0.push_back(now);
        while self
            .0
            .front()
            .is_some_and(|t| now.duration_since(*t) > LOSS_WINDOW)
        {
            self.0.pop_front();
        }
        self.0.len() >= 3
    }
}

/// An OpenGL window that covers a monitor exactly is flipped straight to the display,
/// which ends every duplication within milliseconds (or stalls it on the last frame)
/// and also freezes Discord screen share. One extra row past the bottom edge turns
/// direct-flip off while the game keeps looking and running the same.
/// Only touches GLFW and LWJGL windows (Minecraft). True if a window was resized.
const UNLOCK_COOLDOWN: Duration = Duration::from_secs(5);

#[derive(Default)]
struct UnlockState {
    last: Option<(isize, Instant)>,
}

impl UnlockState {
    fn can_try(&self, hwnd: isize, now: Instant) -> bool {
        match self.last {
            Some((prev, at)) if prev == hwnd && now.duration_since(at) < UNLOCK_COOLDOWN => false,
            _ => true,
        }
    }

    fn mark(&mut self, hwnd: isize, now: Instant) {
        self.last = Some((hwnd, now));
    }
}

struct DpiV2Guard(isize);
impl DpiV2Guard {
    fn enter() -> Self {
        const PER_MONITOR_AWARE_V2: isize = -4;
        #[link(name = "user32")]
        unsafe extern "system" {
            fn SetThreadDpiAwarenessContext(dpi_context: isize) -> isize;
        }
        Self(unsafe { SetThreadDpiAwarenessContext(PER_MONITOR_AWARE_V2) })
    }
}
impl Drop for DpiV2Guard {
    fn drop(&mut self) {
        if self.0 != 0 {
            #[link(name = "user32")]
            unsafe extern "system" {
                fn SetThreadDpiAwarenessContext(dpi_context: isize) -> isize;
            }
            unsafe {
                SetThreadDpiAwarenessContext(self.0);
            }
        }
    }
}

fn opengl_fullscreen_hwnd_on_monitor(mon: RECT) -> Option<windows::Win32::Foundation::HWND> {
    use windows::Win32::Foundation::{HWND, LPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetForegroundWindow, GetWindowRect, IsIconic, IsWindowVisible,
    };
    use windows::core::BOOL;

    unsafe fn matches(hwnd: HWND, mon: RECT) -> bool {
        if hwnd.0.is_null() {
            return false;
        }
        unsafe {
            if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                return false;
            }
            let mut class = [0u16; 64];
            let len = GetClassNameW(hwnd, &mut class).max(0) as usize;
            if !is_opengl_game(&String::from_utf16_lossy(&class[..len])) {
                return false;
            }
            let mut rect = RECT::default();
            GetWindowRect(hwnd, &mut rect).is_ok() && rect == mon
        }
    }

    let fg = unsafe { GetForegroundWindow() };
    if unsafe { matches(fg, mon) } {
        return Some(fg);
    }

    struct Search {
        mon: RECT,
        found: Option<HWND>,
    }
    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let search = &mut *(lparam.0 as *mut Search);
            if matches(hwnd, search.mon) {
                search.found = Some(hwnd);
                return BOOL(0);
            }
        }
        BOOL(1)
    }
    let mut search = Search { mon, found: None };
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut search as *mut Search as isize));
    }
    search.found
}

fn unlock_fullscreen_game(output: &IDXGIOutput1, unlocks: &mut UnlockState, now: Instant) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowRect, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, SetWindowPos,
    };
    let _dpi = DpiV2Guard::enter();
    let Ok(desc) = (unsafe { output.GetDesc() }) else {
        return false;
    };
    let Some(hwnd) = opengl_fullscreen_hwnd_on_monitor(desc.DesktopCoordinates) else {
        return false;
    };
    if !unlocks.can_try(hwnd.0 as isize, now) {
        return false;
    }
    let mut rect = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut rect) }.is_err() || rect != desc.DesktopCoordinates {
        return false;
    }
    let ok = unsafe {
        SetWindowPos(
            hwnd,
            None,
            0,
            0,
            rect.right - rect.left,
            rect.bottom - rect.top + 1,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        )
        .is_ok()
    };
    if ok {
        unlocks.mark(hwnd.0 as isize, now);
    }
    ok
}

fn is_opengl_game(class: &str) -> bool {
    class.starts_with("GLFW") || class == "LWJGL"
}

fn create_d3d_device(
    adapter: &IDXGIAdapter1,
) -> Result<(ID3D11Device, ID3D11DeviceContext), String> {
    unsafe {
        let levels = [D3D_FEATURE_LEVEL_11_1, D3D_FEATURE_LEVEL_11_0];
        let mut dev = None;
        let mut ctx = None;
        D3D11CreateDevice(
            adapter,
            D3D_DRIVER_TYPE_UNKNOWN,
            Default::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut dev),
            None,
            Some(&mut ctx),
        )
        .map_err(|e| format!("D3D11CreateDevice: {e}"))?;
        let dev = dev.ok_or("null D3D11Device")?;
        let ctx = ctx.ok_or("null D3D11DeviceContext")?;
        if let Ok(mt) = dev.cast::<ID3D11Multithread>() {
            let _ = mt.SetMultithreadProtected(true);
        }
        Ok((dev, ctx))
    }
}

fn activate_hw_h264_encoder(encoder_choice: usize) -> Result<(IMFTransform, String), String> {
    if encoder_choice == 4 {
        return Err("software encoder requested".into());
    }
    unsafe {
        let out_info = MFT_REGISTER_TYPE_INFO {
            guidMajorType: MFMediaType_Video,
            guidSubtype: MFVideoFormat_H264,
        };
        let mut raw_list: *mut Option<IMFActivate> = std::ptr::null_mut();
        let mut count = 0u32;
        MFTEnumEx(
            MFT_CATEGORY_VIDEO_ENCODER,
            MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER,
            None,
            Some(&out_info),
            &mut raw_list,
            &mut count,
        )
        .map_err(|e| format!("MFTEnumEx: {e}"))?;
        if count == 0 || raw_list.is_null() {
            return Err("no hardware H.264 MFT found".into());
        }
        let mut activates = Vec::with_capacity(count as usize);
        for i in 0..count as usize {
            if let Some(act) = std::ptr::read(raw_list.add(i)) {
                activates.push(act);
            }
        }
        CoTaskMemFree(Some(raw_list as *const c_void));

        let want = match encoder_choice {
            1 => Some("nvidia"),
            2 => Some("amd"),
            3 => Some("intel"),
            _ => None,
        };

        for act in activates {
            let mut buf = [0u16; 256];
            let name = match act.GetString(&MFT_FRIENDLY_NAME_Attribute, &mut buf, None) {
                Ok(()) => {
                    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                    String::from_utf16_lossy(&buf[..len])
                }
                Err(_) => String::new(),
            };
            let lower = name.to_lowercase();
            if let Some(w) = want
                && !lower.contains(w)
            {
                continue;
            }
            if let Ok(mft) = act.ActivateObject::<IMFTransform>() {
                let tag = if lower.contains("nvidia") {
                    "NVENC"
                } else if lower.contains("amd") {
                    "AMF"
                } else if lower.contains("intel") {
                    "QSV"
                } else {
                    "HW"
                };
                return Ok((mft, tag.into()));
            }
        }
        Err("no matching hardware H.264 MFT activated".into())
    }
}

fn configure_mft(
    mft: &IMFTransform,
    device: &ID3D11Device,
    out_w: u32,
    out_h: u32,
    cfg: &Config,
) -> Result<(IMFDXGIDeviceManager, bool, bool, u32), String> {
    unsafe {
        let mut is_async = false;
        if let Ok(attrs) = mft.GetAttributes() {
            if attrs.GetUINT32(&MF_TRANSFORM_ASYNC).unwrap_or(0) != 0 {
                let _ = attrs.SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1);
                is_async = true;
            }
            let _ = attrs.SetUINT32(&MF_LOW_LATENCY, 1);
        }

        let mut token = 0u32;
        let mut mgr = None;
        MFCreateDXGIDeviceManager(&mut token, &mut mgr)
            .map_err(|e| format!("MFCreateDXGIDeviceManager: {e}"))?;
        let mgr = mgr.ok_or("null IMFDXGIDeviceManager")?;
        mgr.ResetDevice(device, token)
            .map_err(|e| format!("ResetDevice: {e}"))?;
        mft.ProcessMessage(
            MFT_MESSAGE_SET_D3D_MANAGER,
            mgr.as_raw() as usize,
        )
        .map_err(|e| format!("MFT_MESSAGE_SET_D3D_MANAGER: {e}"))?;

        let bitrate = (cfg.rate.max(1) as u32) * 1_000_000;
        let gop = cfg.fps.clamp(1, 240) * 2;
        if let Ok(codec) = mft.cast::<ICodecAPI>() {
            let _ = codec.SetValue(&CODECAPI_AVEncCommonLowLatency, &VARIANT::from(true));
            let _ = codec.SetValue(&CODECAPI_AVEncCommonRealTime, &VARIANT::from(true));
            let _ = codec.SetValue(&CODECAPI_AVEncMPVDefaultBPictureCount, &VARIANT::from(0u32));
            let _ = codec.SetValue(&CODECAPI_AVEncMPVGOPSize, &VARIANT::from(gop));
            let _ = codec.SetValue(&CODECAPI_AVEncCommonQualityVsSpeed, &VARIANT::from(20u32));
            if cfg.eco {
                let _ = codec.SetValue(
                    &CODECAPI_AVEncCommonRateControlMode,
                    &VARIANT::from(eAVEncCommonRateControlMode_Quality.0 as u32),
                );
                let _ = codec.SetValue(&CODECAPI_AVEncCommonQuality, &VARIANT::from(72u32));
                let _ = codec.SetValue(&CODECAPI_AVEncCommonMaxBitRate, &VARIANT::from(bitrate));
            } else {
                let _ = codec.SetValue(
                    &CODECAPI_AVEncCommonRateControlMode,
                    &VARIANT::from(eAVEncCommonRateControlMode_PeakConstrainedVBR.0 as u32),
                );
                let _ = codec.SetValue(&CODECAPI_AVEncCommonMeanBitRate, &VARIANT::from(bitrate));
                let _ = codec.SetValue(&CODECAPI_AVEncCommonMaxBitRate, &VARIANT::from(bitrate));
            }
        }

        // Output type MUST be configured before input type on H.264 MFTs.
        let out_type: IMFMediaType =
            MFCreateMediaType().map_err(|e| format!("MFCreateMediaType(out): {e}"))?;
        out_type
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .map_err(|e| format!("out major: {e}"))?;
        out_type
            .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)
            .map_err(|e| format!("out subtype: {e}"))?;
        out_type
            .SetUINT32(&MF_MT_AVG_BITRATE, bitrate)
            .map_err(|e| format!("out bitrate: {e}"))?;
        out_type
            .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
            .map_err(|e| format!("out interlace: {e}"))?;
        out_type
            .SetUINT64(&MF_MT_FRAME_SIZE, pack_u64(out_w, out_h))
            .map_err(|e| format!("out frame_size: {e}"))?;
        out_type
            .SetUINT64(&MF_MT_FRAME_RATE, pack_u64(cfg.fps, 1))
            .map_err(|e| format!("out frame_rate: {e}"))?;
        out_type
            .SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u64(1, 1))
            .map_err(|e| format!("out par: {e}"))?;
        let _ = out_type.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_Main.0 as u32);
        mft.SetOutputType(0, &out_type, 0)
            .map_err(|e| format!("SetOutputType: {e}"))?;

        let in_type: IMFMediaType =
            MFCreateMediaType().map_err(|e| format!("MFCreateMediaType(in): {e}"))?;
        in_type
            .SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)
            .map_err(|e| format!("in major: {e}"))?;
        in_type
            .SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)
            .map_err(|e| format!("in subtype: {e}"))?;
        in_type
            .SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)
            .map_err(|e| format!("in interlace: {e}"))?;
        in_type
            .SetUINT64(&MF_MT_FRAME_SIZE, pack_u64(out_w, out_h))
            .map_err(|e| format!("in frame_size: {e}"))?;
        in_type
            .SetUINT64(&MF_MT_FRAME_RATE, pack_u64(cfg.fps, 1))
            .map_err(|e| format!("in frame_rate: {e}"))?;
        in_type
            .SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u64(1, 1))
            .map_err(|e| format!("in par: {e}"))?;
        mft.SetInputType(0, &in_type, 0)
            .map_err(|e| format!("SetInputType: {e}"))?;

        let out_info = mft
            .GetOutputStreamInfo(0)
            .map_err(|e| format!("GetOutputStreamInfo: {e}"))?;
        let provides_samples = (out_info.dwFlags
            & (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 as u32
                | MFT_OUTPUT_STREAM_CAN_PROVIDE_SAMPLES.0 as u32))
            != 0;
        let out_buf_size = out_info.cbSize.max(512 * 1024);

        mft.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)
            .map_err(|e| format!("BEGIN_STREAMING: {e}"))?;
        mft.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)
            .map_err(|e| format!("START_OF_STREAM: {e}"))?;

        Ok((mgr, is_async, provides_samples, out_buf_size))
    }
}

struct CursorState {
    visible: bool,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    /// Decoded cursor image, BGRA with straight alpha.
    pix: Vec<u8>,
    buf: Vec<u8>,
}

impl Default for CursorState {
    fn default() -> Self {
        Self {
            visible: false,
            x: 0,
            y: 0,
            w: 0,
            h: 0,
            pix: Vec::new(),
            buf: Vec::new(),
        }
    }
}

impl CursorState {
    fn update(
        &mut self,
        dupl: &IDXGIOutputDuplication,
        info: &DXGI_OUTDUPL_FRAME_INFO,
    ) -> bool {
        if info.LastMouseUpdateTime == 0 {
            return false;
        }
        let mut changed = false;
        let vis = info.PointerPosition.Visible.as_bool();
        if self.visible != vis
            || self.x != info.PointerPosition.Position.x
            || self.y != info.PointerPosition.Position.y
        {
            self.visible = vis;
            self.x = info.PointerPosition.Position.x;
            self.y = info.PointerPosition.Position.y;
            changed = true;
        }
        if info.PointerShapeBufferSize > 0 {
            self.buf.resize(info.PointerShapeBufferSize as usize, 0);
            let mut required = 0u32;
            let mut shape = DXGI_OUTDUPL_POINTER_SHAPE_INFO::default();
            let ok = unsafe {
                dupl.GetFramePointerShape(
                    info.PointerShapeBufferSize,
                    self.buf.as_mut_ptr() as *mut c_void,
                    &mut required,
                    &mut shape,
                )
                .is_ok()
            };
            if ok && shape.Width > 0 && shape.Height > 0 {
                let (w, h, rgba) = decode_pointer(&self.buf[..required as usize], &shape);
                if w > 0 && h > 0 {
                    self.w = w;
                    self.h = h;
                    self.pix = rgba;
                    changed = true;
                }
            }
        }
        changed
    }
}

fn decode_pointer(data: &[u8], info: &DXGI_OUTDUPL_POINTER_SHAPE_INFO) -> (u32, u32, Vec<u8>) {
    let w = info.Width;
    let pitch = info.Pitch as usize;
    match info.Type {
        // DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MONOCHROME = 1
        1 => {
            let h = (info.Height / 2).max(1);
            let mut out = vec![0u8; (w * h * 4) as usize];
            for y in 0..h as usize {
                for x in 0..w as usize {
                    let byte_idx = y * pitch + (x / 8);
                    let xor_idx = (y + h as usize) * pitch + (x / 8);
                    let mask = 0x80u8 >> (x & 7);
                    let and_bit = data.get(byte_idx).copied().unwrap_or(0xff) & mask != 0;
                    let xor_bit = data.get(xor_idx).copied().unwrap_or(0) & mask != 0;
                    let dst = (y * w as usize + x) * 4;
                    let px = match (and_bit, xor_bit) {
                        (true, false) => [0, 0, 0, 0],
                        (false, false) => [0, 0, 0, 255],
                        (false, true) => [255, 255, 255, 255],
                        (true, true) => [230, 230, 230, 255],
                    };
                    out[dst..dst + 4].copy_from_slice(&px);
                }
            }
            (w, h, out)
        }
        // DXGI_OUTDUPL_POINTER_SHAPE_TYPE_COLOR = 2
        2 => {
            let h = info.Height;
            let mut out = vec![0u8; (w * h * 4) as usize];
            for y in 0..h as usize {
                let row = y * pitch;
                let dst = y * w as usize * 4;
                if row + w as usize * 4 <= data.len() {
                    out[dst..dst + w as usize * 4]
                        .copy_from_slice(&data[row..row + w as usize * 4]);
                }
            }
            (w, h, out)
        }
        // DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MASKED_COLOR = 4
        4 => {
            let h = info.Height;
            let mut out = vec![0u8; (w * h * 4) as usize];
            for y in 0..h as usize {
                for x in 0..w as usize {
                    let src = y * pitch + x * 4;
                    let dst = (y * w as usize + x) * 4;
                    if src + 4 <= data.len() {
                        let [b, g, r, a] = [
                            data[src],
                            data[src + 1],
                            data[src + 2],
                            data[src + 3],
                        ];
                        if a == 0 {
                            out[dst..dst + 4].copy_from_slice(&[b, g, r, 255]);
                        } else if b != 0 || g != 0 || r != 0 {
                            out[dst..dst + 4].copy_from_slice(&[b, g, r, 255]);
                        }
                    }
                }
            }
            (w, h, out)
        }
        _ => (0, 0, Vec::new()),
    }
}

/// Largest cursor area we composite (cursors are normally 32-128 px).
const CURSOR_MAX: u32 = 256;

/// Alpha-blend the cursor into `comp` on the CPU, touching only the cursor's box.
/// Done in software because many AMD/Intel video processors ignore per-pixel alpha
/// when blending a second stream, which drew the cursor as a solid square.
fn blend_cursor(
    ctx: &ID3D11DeviceContext,
    comp: &ID3D11Texture2D,
    staging: &ID3D11Texture2D,
    cursor: &CursorState,
    src_w: u32,
    src_h: u32,
    scratch: &mut Vec<u8>,
) {
    if cursor.w == 0 || cursor.h == 0 || cursor.pix.len() < (cursor.w * cursor.h * 4) as usize {
        return;
    }
    let x0 = cursor.x.max(0);
    let y0 = cursor.y.max(0);
    let x1 = (cursor.x + cursor.w.min(CURSOR_MAX) as i32).min(src_w as i32);
    let y1 = (cursor.y + cursor.h.min(CURSOR_MAX) as i32).min(src_h as i32);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let (bw, bh) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let bx = D3D11_BOX {
        left: x0 as u32,
        top: y0 as u32,
        front: 0,
        right: x1 as u32,
        bottom: y1 as u32,
        back: 1,
    };
    unsafe {
        ctx.CopySubresourceRegion(staging, 0, 0, 0, 0, comp, 0, Some(&bx));
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        if ctx.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).is_err() {
            return;
        }
        scratch.resize(bw * bh * 4, 0);
        let src = mapped.pData as *const u8;
        for row in 0..bh {
            std::ptr::copy_nonoverlapping(
                src.add(row * mapped.RowPitch as usize),
                scratch.as_mut_ptr().add(row * bw * 4),
                bw * 4,
            );
        }
        ctx.Unmap(staging, 0);
    }
    let ox = (x0 - cursor.x) as usize;
    let oy = (y0 - cursor.y) as usize;
    let cw = cursor.w as usize;
    for row in 0..bh {
        for col in 0..bw {
            let c = ((oy + row) * cw + ox + col) * 4;
            let a = cursor.pix[c + 3] as u32;
            if a == 0 {
                continue;
            }
            let d = (row * bw + col) * 4;
            for k in 0..3 {
                let fg = cursor.pix[c + k] as u32;
                let bg = scratch[d + k] as u32;
                scratch[d + k] = ((fg * a + bg * (255 - a) + 127) / 255) as u8;
            }
            scratch[d + 3] = 255;
        }
    }
    unsafe {
        ctx.UpdateSubresource(comp, 0, Some(&bx), scratch.as_ptr() as *const c_void, (bw * 4) as u32, 0);
    }
}

struct FrameMsg {
    tex: ID3D11Texture2D,
    pts_hns: i64,
    dur_hns: i64,
    keyframe: bool,
}

// ID3D11Texture2D is a multithread-protected COM interface on the D3D11 device.
unsafe impl Send for FrameMsg {}

fn create_nv12_pool(
    dev: &ID3D11Device,
    vdev: &ID3D11VideoDevice,
    vpenum: &ID3D11VideoProcessorEnumerator,
    w: u32,
    h: u32,
) -> Result<Vec<(ID3D11Texture2D, ID3D11VideoProcessorOutputView)>, String> {
    unsafe {
        let mut pool = Vec::with_capacity(RING);
        let desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_NV12,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let odesc = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
            ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
            Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 {
                Texture2D: D3D11_TEX2D_VPOV { MipSlice: 0 },
            },
        };
        for _ in 0..RING {
            let mut tex = None;
            dev.CreateTexture2D(&desc, None, Some(&mut tex))
                .map_err(|e| format!("NV12 CreateTexture2D: {e}"))?;
            let tex = tex.ok_or("null NV12 tex")?;
            let mut oview = None;
            vdev.CreateVideoProcessorOutputView(&tex, vpenum, &odesc, Some(&mut oview))
                .map_err(|e| format!("NV12 OutputView: {e}"))?;
            pool.push((tex, oview.ok_or("null NV12 oview")?));
        }
        Ok(pool)
    }
}

fn setup_vp_colorspace(vctx: &ID3D11VideoContext, vp: &ID3D11VideoProcessor, yuv_out: bool) {
    unsafe {
        // D3D11_VIDEO_PROCESSOR_COLOR_SPACE bitfield:
        // bit 0: Usage (0=Playback), bit 1: RGB_Range (0=Full), bit 2: YCbCr_Matrix (1=BT.709),
        // bit 3: YCbCr_xvYCC (0), bits 4..=5: Nominal_Range (1=16-235, 2=0-255)
        let in_cs = D3D11_VIDEO_PROCESSOR_COLOR_SPACE {
            _bitfield: (1 << 2) | (2 << 4),
        };
        vctx.VideoProcessorSetStreamColorSpace(vp, 0, &in_cs);
        vctx.VideoProcessorSetStreamColorSpace(vp, 1, &in_cs);
        vctx.VideoProcessorSetStreamAutoProcessingMode(vp, 0, false);

        let out_cs = D3D11_VIDEO_PROCESSOR_COLOR_SPACE {
            _bitfield: (1 << 2) | ((if yuv_out { 1 } else { 2 }) << 4),
        };
        vctx.VideoProcessorSetOutputColorSpace(vp, &out_cs);
    }
}

fn drain_output_sample<W: Write>(
    mft: &IMFTransform,
    provides_samples: bool,
    out_buf_size: u32,
    ts: &mut TsWriter<W>,
) -> Result<bool, String> {
    unsafe {
        let mut out_data = MFT_OUTPUT_DATA_BUFFER::default();
        if !provides_samples {
            let sample = MFCreateSample().map_err(|e| format!("MFCreateSample: {e}"))?;
            let buf = MFCreateMemoryBuffer(out_buf_size)
                .map_err(|e| format!("MFCreateMemoryBuffer: {e}"))?;
            sample
                .AddBuffer(&buf)
                .map_err(|e| format!("AddBuffer: {e}"))?;
            out_data.pSample = std::mem::ManuallyDrop::new(Some(sample));
        }
        let mut status = 0u32;
        let res = mft.ProcessOutput(0, std::slice::from_mut(&mut out_data), &mut status);
        if let Err(e) = res {
            let _ = std::mem::ManuallyDrop::into_inner(out_data.pSample);
            if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT {
                return Ok(false);
            }
            if e.code() == MF_E_TRANSFORM_STREAM_CHANGE {
                if let Ok(nt) = mft.GetOutputAvailableType(0, 0) {
                    let _ = mft.SetOutputType(0, &nt, 0);
                }
                return Ok(true);
            }
            return Err(format!("ProcessOutput: {e}"));
        }
        let sample = std::mem::ManuallyDrop::into_inner(out_data.pSample);
        if let Some(sample) = sample {
            let pts_hns = sample.GetSampleTime().unwrap_or(0).max(0) as u64;
            let pts_90k = (pts_hns * 9) / 1000;
            let keyframe = sample.GetUINT32(&MFSampleExtension_CleanPoint).unwrap_or(0) != 0;
            let buf = sample
                .ConvertToContiguousBuffer()
                .map_err(|e| format!("ConvertToContiguousBuffer: {e}"))?;
            let mut ptr = std::ptr::null_mut();
            let mut len = 0u32;
            buf.Lock(&mut ptr, None, Some(&mut len))
                .map_err(|e| format!("Buffer Lock: {e}"))?;
            let write_res = if !ptr.is_null() && len > 0 {
                let bytes = std::slice::from_raw_parts(ptr, len as usize);
                ts.write_frame(bytes, pts_90k, keyframe)
            } else {
                Ok(())
            };
            let _ = buf.Unlock();
            if let Err(e) = write_res {
                return Err(format!("video pipe write: {e}"));
            }
        }
        Ok(true)
    }
}

fn feed_input_sample(
    mft: &IMFTransform,
    codec: Option<&ICodecAPI>,
    msg: &FrameMsg,
) -> Result<(), String> {
    unsafe {
        if msg.keyframe
            && let Some(c) = codec
        {
            let _ = c.SetValue(&CODECAPI_AVEncVideoForceKeyFrame, &VARIANT::from(1u32));
        }
        let buf = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, &msg.tex, 0, false)
            .map_err(|e| format!("MFCreateDXGISurfaceBuffer: {e}"))?;
        if let Ok(b2d) = buf.cast::<IMF2DBuffer>()
            && let Ok(len) = b2d.GetContiguousLength()
        {
            let _ = buf.SetCurrentLength(len);
        }
        let sample = MFCreateSample().map_err(|e| format!("MFCreateSample: {e}"))?;
        sample
            .AddBuffer(&buf)
            .map_err(|e| format!("AddBuffer: {e}"))?;
        sample
            .SetSampleTime(msg.pts_hns)
            .map_err(|e| format!("SetSampleTime: {e}"))?;
        sample
            .SetSampleDuration(msg.dur_hns)
            .map_err(|e| format!("SetSampleDuration: {e}"))?;
        mft.ProcessInput(0, &sample, 0)
            .map_err(|e| format!("ProcessInput: {e}"))?;
        Ok(())
    }
}

/// Probe and launch the zero-copy D3D11 + Media Foundation hardware capture pipeline.
/// Returns `Ok((encoder_tag, failed_flag))` if D3D11 capture + hardware H.264 MFT initialized
/// cleanly; otherwise returns `Err(reason)` so the caller can fall back to FFmpeg capture.
pub fn start_hw(
    cfg: Config,
    pipe_handle: OwnedHandle,
    shared: Shared,
    stop: Arc<AtomicBool>,
) -> Result<(String, Arc<AtomicBool>), String> {
    let (init_tx, init_rx) = mpsc::channel::<Result<String, String>>();
    let failed = Arc::new(AtomicBool::new(false));
    let failed_flag = failed.clone();

    thread::spawn(move || {
        let _guard = match ComMfGuard::init() {
            Ok(g) => g,
            Err(e) => {
                let _ = init_tx.send(Err(e));
                failed_flag.store(true, Ordering::Relaxed);
                return;
            }
        };

        let setup = (|| -> Result<_, String> {
            let (adapter, out1, src_w, src_h) = pick_output(cfg.monitor)?;
            let (out_w, out_h) = target_size(src_w, src_h, cfg.height);
            let (dev, ctx) = create_d3d_device(&adapter)?;
            let dupl = unsafe {
                out1.DuplicateOutput(&dev)
                    .map_err(|e| format!("DuplicateOutput: {e}"))?
            };
            let (mft, tag) = activate_hw_h264_encoder(cfg.encoder)?;
            let (mgr, is_async, provides_samples, out_buf_size) =
                configure_mft(&mft, &dev, out_w, out_h, &cfg)?;

            let vdev: ID3D11VideoDevice = dev
                .cast()
                .map_err(|e| format!("ID3D11VideoDevice: {e}"))?;
            let vctx: ID3D11VideoContext = ctx
                .cast()
                .map_err(|e| format!("ID3D11VideoContext: {e}"))?;

            // Main VideoProcessor: src_w x src_h BGRA -> out_w x out_h NV12
            let content_desc = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
                InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
                InputFrameRate: DXGI_RATIONAL {
                    Numerator: cfg.fps,
                    Denominator: 1,
                },
                InputWidth: src_w,
                InputHeight: src_h,
                OutputFrameRate: DXGI_RATIONAL {
                    Numerator: cfg.fps,
                    Denominator: 1,
                },
                OutputWidth: out_w,
                OutputHeight: out_h,
                Usage: D3D11_VIDEO_USAGE_OPTIMAL_SPEED,
            };
            let vpenum = unsafe {
                vdev.CreateVideoProcessorEnumerator(&content_desc)
                    .map_err(|e| format!("CreateVideoProcessorEnumerator: {e}"))?
            };
            let vp = unsafe {
                vdev.CreateVideoProcessor(&vpenum, 0)
                    .map_err(|e| format!("CreateVideoProcessor: {e}"))?
            };
            setup_vp_colorspace(&vctx, &vp, true);

            // Preview VideoProcessor: src_w x src_h BGRA -> 640x360 BGRA (on-demand)
            let prev_desc = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
                InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
                InputFrameRate: DXGI_RATIONAL {
                    Numerator: cfg.fps,
                    Denominator: 1,
                },
                InputWidth: src_w,
                InputHeight: src_h,
                OutputFrameRate: DXGI_RATIONAL {
                    Numerator: cfg.fps,
                    Denominator: 1,
                },
                OutputWidth: 640,
                OutputHeight: 360,
                Usage: D3D11_VIDEO_USAGE_OPTIMAL_SPEED,
            };
            let prev_enum = unsafe {
                vdev.CreateVideoProcessorEnumerator(&prev_desc)
                    .map_err(|e| format!("CreateVideoProcessorEnumerator(prev): {e}"))?
            };
            let prev_vp = unsafe {
                vdev.CreateVideoProcessor(&prev_enum, 0)
                    .map_err(|e| format!("CreateVideoProcessor(prev): {e}"))?
            };
            setup_vp_colorspace(&vctx, &prev_vp, false);
            let prev_rect = fit_rect(src_w, src_h, 640, 360);
            unsafe {
                vctx.VideoProcessorSetStreamDestRect(&prev_vp, 0, true, Some(&prev_rect));
                let black = D3D11_VIDEO_COLOR {
                    Anonymous: D3D11_VIDEO_COLOR_0 {
                        RGBA: D3D11_VIDEO_COLOR_RGBA {
                            R: 0.,
                            G: 0.,
                            B: 0.,
                            A: 1.,
                        },
                    },
                };
                vctx.VideoProcessorSetOutputBackgroundColor(&prev_vp, false, &black);
            }

            // Persistent GPU desktop surface + input views
            let desk_desc = D3D11_TEXTURE2D_DESC {
                Width: src_w,
                Height: src_h,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let desktop_tex = unsafe {
                let mut t = None;
                dev.CreateTexture2D(&desk_desc, None, Some(&mut t))
                    .map_err(|e| format!("desktop CreateTexture2D: {e}"))?;
                t.ok_or("null desktop tex")?
            };
            let iv_desc = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
                FourCC: 0,
                ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
                Anonymous: D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 {
                    Texture2D: D3D11_TEX2D_VPIV {
                        MipSlice: 0,
                        ArraySlice: 0,
                    },
                },
            };
            let desktop_view = unsafe {
                let mut v = None;
                vdev.CreateVideoProcessorInputView(&desktop_tex, &vpenum, &iv_desc, Some(&mut v))
                    .map_err(|e| format!("desktop InputView: {e}"))?;
                v.ok_or("null desktop view")?
            };
            let prev_in_view = unsafe {
                let mut v = None;
                vdev.CreateVideoProcessorInputView(
                    &desktop_tex,
                    &prev_enum,
                    &iv_desc,
                    Some(&mut v),
                )
                .map_err(|e| format!("prev InputView: {e}"))?;
                v.ok_or("null prev in view")?
            };

            let nv12_pool = create_nv12_pool(&dev, &vdev, &vpenum, out_w, out_h)?;

            // 640x360 BGRA preview render target + staging texture
            let prev_rt_desc = D3D11_TEXTURE2D_DESC {
                Width: 640,
                Height: 360,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let prev_tex = unsafe {
                let mut t = None;
                dev.CreateTexture2D(&prev_rt_desc, None, Some(&mut t))
                    .map_err(|e| format!("prev CreateTexture2D: {e}"))?;
                t.ok_or("null prev tex")?
            };
            let prev_ov_desc = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 {
                    Texture2D: D3D11_TEX2D_VPOV { MipSlice: 0 },
                },
            };
            let prev_out_view = unsafe {
                let mut v = None;
                vdev.CreateVideoProcessorOutputView(
                    &prev_tex,
                    &prev_enum,
                    &prev_ov_desc,
                    Some(&mut v),
                )
                .map_err(|e| format!("prev OutputView: {e}"))?;
                v.ok_or("null prev out view")?
            };
            let mut prev_stage_desc = prev_rt_desc;
            prev_stage_desc.Usage = D3D11_USAGE_STAGING;
            prev_stage_desc.BindFlags = 0;
            prev_stage_desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            let prev_staging = unsafe {
                let mut t = None;
                dev.CreateTexture2D(&prev_stage_desc, None, Some(&mut t))
                    .map_err(|e| format!("prev staging CreateTexture2D: {e}"))?;
                t.ok_or("null prev staging")?
            };

            Ok((
                tag,
                out1,
                dev,
                ctx,
                dupl,
                mft,
                mgr,
                is_async,
                provides_samples,
                out_buf_size,
                vdev,
                vctx,
                vpenum,
                vp,
                prev_vp,
                desktop_tex,
                desktop_view,
                prev_in_view,
                nv12_pool,
                prev_tex,
                prev_out_view,
                prev_staging,
                src_w,
                src_h,
                out_w,
                out_h,
            ))
        })();

        let (
            tag,
            out1,
            dev,
            ctx,
            dupl,
            mft,
            _mgr,
            is_async,
            provides_samples,
            out_buf_size,
            _vdev,
            vctx,
            _vpenum,
            vp,
            prev_vp,
            desktop_tex,
            desktop_view,
            prev_in_view,
            nv12_pool,
            prev_tex,
            prev_out_view,
            prev_staging,
            src_w,
            src_h,
            _out_w,
            _out_h,
        ) = match setup {
            Ok(v) => v,
            Err(e) => {
                let _ = init_tx.send(Err(e));
                failed_flag.store(true, Ordering::Relaxed);
                return;
            }
        };

        let _ = init_tx.send(Ok(tag));

        // Connect named pipe to FFmpeg muxer before starting encode stream.
        let raw_pipe = HANDLE(std::os::windows::io::AsRawHandle::as_raw_handle(&pipe_handle));
        let connected = unsafe {
            match ConnectNamedPipe(raw_pipe, None) {
                Ok(()) => true,
                Err(e) => e.code().0 as u32 == 0x80070217, // ERROR_PIPE_CONNECTED
            }
        };
        if !connected || stop.load(Ordering::Relaxed) {
            failed_flag.store(true, Ordering::Relaxed);
            return;
        }
        let pipe_file = std::fs::File::from(pipe_handle);
        let mut ts = TsWriter::new(pipe_file);

        // Spawn dedicated MFT encoder event thread so capture pacing never stalls.
        let (tx, rx) = mpsc::sync_channel::<FrameMsg>(3);
        let enc_stop = stop.clone();
        let enc_failed = failed_flag.clone();
        let mft_raw = mft.as_raw() as usize;
        // Hold extra ref for the encoder thread.
        let mft_keep = mft.clone();
        let enc_thread = thread::spawn(move || {
            let _enc_guard = match ComMfGuard::init() {
                Ok(g) => g,
                Err(_) => {
                    enc_failed.store(true, Ordering::Relaxed);
                    return;
                }
            };
            let mft: IMFTransform = unsafe { IMFTransform::from_raw_borrowed(&(mft_raw as *mut c_void)).unwrap().clone() };
            let codec = mft.cast::<ICodecAPI>().ok();

            if is_async {
                let Ok(evgen) = mft.cast::<IMFMediaEventGenerator>() else {
                    enc_failed.store(true, Ordering::Relaxed);
                    return;
                };
                loop {
                    let Ok(ev) = (unsafe { evgen.GetEvent(MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS(0)) }) else {
                        break;
                    };
                    let Ok(ev_type) = (unsafe { ev.GetType() }) else {
                        break;
                    };
                    if ev_type == METransformNeedInput.0 as u32 {
                        if enc_stop.load(Ordering::Relaxed) {
                            let _ = unsafe { mft.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0) };
                            let _ = unsafe { mft.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0) };
                            break;
                        }
                        match rx.recv() {
                            Ok(msg) => {
                                if feed_input_sample(&mft, codec.as_ref(), &msg).is_err() {
                                    enc_failed.store(true, Ordering::Relaxed);
                                    break;
                                }
                            }
                            Err(_) => {
                                let _ = unsafe { mft.ProcessMessage(MFT_MESSAGE_NOTIFY_END_OF_STREAM, 0) };
                                let _ = unsafe { mft.ProcessMessage(MFT_MESSAGE_COMMAND_DRAIN, 0) };
                                break;
                            }
                        }
                    } else if ev_type == METransformHaveOutput.0 as u32 {
                        if drain_output_sample(&mft, provides_samples, out_buf_size, &mut ts)
                            .is_err()
                        {
                            enc_failed.store(true, Ordering::Relaxed);
                            break;
                        }
                    } else if ev_type == METransformDrainComplete.0 as u32 {
                        break;
                    }
                }
            } else {
                while let Ok(msg) = rx.recv() {
                    if enc_stop.load(Ordering::Relaxed) {
                        break;
                    }
                    if feed_input_sample(&mft, codec.as_ref(), &msg).is_err() {
                        enc_failed.store(true, Ordering::Relaxed);
                        break;
                    }
                    loop {
                        match drain_output_sample(&mft, provides_samples, out_buf_size, &mut ts) {
                            Ok(true) => continue,
                            Ok(false) => break,
                            Err(_) => {
                                enc_failed.store(true, Ordering::Relaxed);
                                return;
                            }
                        }
                    }
                }
            }
            drop(ts);
        });

        let fps = cfg.fps.clamp(1, 240);
        let frame_us = 1_000_000u64 / fps as u64;
        let dur_hns = 10_000_000i64 / fps as i64;
        let gop = (fps * 2) as u64;
        let mut cursor = CursorState::default();
        let mut ring_idx = 0usize;
        let mut has_blitted = false;
        let mut last_preview = Instant::now() - Duration::from_secs(10);
        let mut frame_num = 0u64;
        let start = Instant::now();
        // Desktop Duplication recovery state. The old duplication MUST be released
        // before DuplicateOutput can succeed again, so keep it in an Option.
        let mut dupl = Some(dupl);
        // `clean_tex` holds the raw desktop; `desktop_tex` (what both video processors
        // read) gets clean + cursor composited each time something changes.
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { desktop_tex.GetDesc(&mut desc) };
        let clean_tex = unsafe {
            let mut t = None;
            let _ = dev.CreateTexture2D(&desc, None, Some(&mut t));
            t
        };
        let cursor_staging = unsafe {
            let sdesc = D3D11_TEXTURE2D_DESC {
                Width: CURSOR_MAX,
                Height: CURSOR_MAX,
                MipLevels: 1,
                ArraySize: 1,
                Format: desc.Format,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_STAGING,
                BindFlags: 0,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                MiscFlags: 0,
            };
            let mut t = None;
            let _ = dev.CreateTexture2D(&sdesc, None, Some(&mut t));
            t
        };
        let (Some(clean_tex), Some(cursor_staging)) = (clean_tex, cursor_staging) else {
            failed_flag.store(true, Ordering::Relaxed);
            return;
        };
        let mut cursor_scratch = Vec::new();
        let mut last_new_frame = Instant::now();
        let mut last_recreate = Instant::now();
        let mut lost_since: Option<Instant> = None;
        let mut losses = LossTracker::default();
        let mut unlocks = UnlockState::default();
        let mut retry = RETRY;

        while !stop.load(Ordering::Relaxed) && !failed_flag.load(Ordering::Relaxed) {
            let mut dirty = false;
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut res = None;
            let acquire = match &dupl {
                Some(d) => unsafe {
                    d.AcquireNextFrame(if frame_num == 0 { 100 } else { 0 }, &mut info, &mut res)
                },
                None => Err(windows::core::Error::from(DXGI_ERROR_ACCESS_LOST)),
            };
            match acquire {
                Ok(()) => {
                    if info.AccumulatedFrames > 0
                        && let Some(r) = res
                        && let Ok(tex) = r.cast::<ID3D11Texture2D>()
                    {
                        unsafe {
                            ctx.CopyResource(&clean_tex, &tex);
                        }
                        dirty = true;
                        last_new_frame = Instant::now();
                    }
                    let d = dupl.as_ref().unwrap();
                    if !cfg.hide_cursor && cursor.update(d, &info) {
                        dirty = true;
                    }
                    let _ = unsafe { d.ReleaseFrame() };
                }
                Err(e) => {
                    // Lost access (desktop switch, UAC, lock screen, fullscreen game or
                    // resolution change), or no new frame for a while, which can mean
                    // duplication silently stalled. Recreate it instead of re-encoding the
                    // last frame forever.
                    let lost = e.code() != DXGI_ERROR_WAIT_TIMEOUT;
                    let stale = last_new_frame.elapsed() > Duration::from_secs(5)
                        && last_recreate.elapsed() > Duration::from_secs(5);
                    let now = Instant::now();
                    // Count each lost duplication once, not every tick spent without one.
                    if lost && dupl.take().is_some() {
                        retry = RETRY;
                        if losses.lost(now) {
                            if unlock_fullscreen_game(&out1, &mut unlocks, now) {
                                losses = LossTracker::default();
                            } else {
                                retry = RETRY_UNSTABLE;
                            }
                        }
                    }
                    if stale {
                        let _ = unlock_fullscreen_game(&out1, &mut unlocks, now);
                    }
                    if stale || (lost && last_recreate.elapsed() >= retry) {
                        last_recreate = Instant::now();
                        dupl = None; // release before re-duplicating
                        match unsafe { out1.DuplicateOutput(&dev) } {
                            Ok(new_dupl) => {
                                let desc = unsafe { new_dupl.GetDesc() };
                                if desc.ModeDesc.Width != src_w || desc.ModeDesc.Height != src_h {
                                    // Display mode changed: restart the whole pipeline
                                    // with correctly sized textures.
                                    failed_flag.store(true, Ordering::Relaxed);
                                    break;
                                }
                                dupl = Some(new_dupl);
                                lost_since = None;
                                last_new_frame = Instant::now();
                            }
                            Err(_) => {
                                let since = *lost_since.get_or_insert_with(Instant::now);
                                if since.elapsed() > Duration::from_secs(3) {
                                    // Output gone (monitor unplugged, adapter reset):
                                    // let the supervisor rebuild capture from scratch.
                                    failed_flag.store(true, Ordering::Relaxed);
                                    break;
                                }
                                thread::sleep(Duration::from_millis(50));
                            }
                        }
                    }
                }
            }

            if dirty || !has_blitted {
                if has_blitted {
                    ring_idx = (ring_idx + 1) % RING;
                }
                unsafe {
                    ctx.CopyResource(&desktop_tex, &clean_tex);
                }
                if !cfg.hide_cursor && cursor.visible {
                    blend_cursor(
                        &ctx,
                        &desktop_tex,
                        &cursor_staging,
                        &cursor,
                        src_w,
                        src_h,
                        &mut cursor_scratch,
                    );
                }
                let (_, oview) = &nv12_pool[ring_idx];
                unsafe {
                    let mut streams = [
                        D3D11_VIDEO_PROCESSOR_STREAM {
                            Enable: true.into(),
                            pInputSurface: std::mem::ManuallyDrop::new(Some(desktop_view.clone())),
                            ..Default::default()
                        },
                        D3D11_VIDEO_PROCESSOR_STREAM::default(),
                    ];
                    let count = 1usize;
                    let _ = vctx.VideoProcessorBlt(&vp, oview, frame_num as u32, &streams[..count]);
                    for s in &mut streams[..count] {
                        let _ = std::mem::ManuallyDrop::take(&mut s.pInputSurface);
                    }
                }
                has_blitted = true;
            }

            // On-demand preview/thumbnail: 0.5 fps (384x216) when hidden/Library,
            // full 640x360 at preview_fps only when watching Rewind Live.
            let live_vis = LIVE_VISIBLE.load(Ordering::Relaxed);
            let preview_interval = if live_vis {
                Duration::from_millis(1000 / cfg.preview_fps.clamp(1, 30) as u64)
            } else {
                Duration::from_millis(2000)
            };
            if last_preview.elapsed() >= preview_interval && (dirty || frame_num == 0) {
                last_preview = Instant::now();
                let (pw, ph) = if live_vis { (640u32, 360u32) } else { (384u32, 216u32) };
                let dst_rect = fit_rect(src_w, src_h, pw, ph);
                let target_rect = RECT {
                    left: 0,
                    top: 0,
                    right: pw as i32,
                    bottom: ph as i32,
                };
                unsafe {
                    vctx.VideoProcessorSetOutputTargetRect(&prev_vp, true, Some(&target_rect));
                    vctx.VideoProcessorSetStreamDestRect(&prev_vp, 0, true, Some(&dst_rect));
                    let mut stream = D3D11_VIDEO_PROCESSOR_STREAM {
                        Enable: true.into(),
                        pInputSurface: std::mem::ManuallyDrop::new(Some(prev_in_view.clone())),
                        ..Default::default()
                    };
                    if vctx
                        .VideoProcessorBlt(&prev_vp, &prev_out_view, 0, std::slice::from_ref(&stream))
                        .is_ok()
                    {
                        let src_box = D3D11_BOX {
                            left: 0,
                            top: 0,
                            front: 0,
                            right: pw,
                            bottom: ph,
                            back: 1,
                        };
                        ctx.CopySubresourceRegion(&prev_staging, 0, 0, 0, 0, &prev_tex, 0, Some(&src_box));
                        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
                        if ctx
                            .Map(&prev_staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                            .is_ok()
                        {
                            let mut bytes = vec![0u8; (pw * ph * 4) as usize];
                            let src = mapped.pData as *const u8;
                            let pitch = mapped.RowPitch as usize;
                            let row_bytes = (pw * 4) as usize;
                            for y in 0..ph as usize {
                                std::ptr::copy_nonoverlapping(
                                    src.add(y * pitch),
                                    bytes.as_mut_ptr().add(y * row_bytes),
                                    row_bytes,
                                );
                            }
                            ctx.Unmap(&prev_staging, 0);
                            if let Some(im) = image::RgbaImage::from_raw(pw, ph, bytes) {
                                shared.lock().unwrap().live = Some(Arc::new(RenderImage::new(vec![
                                    image::Frame::new(im),
                                ])));
                            }
                        }
                    }
                    let _ = std::mem::ManuallyDrop::take(&mut stream.pInputSurface);
                }
            }

            let msg = FrameMsg {
                tex: nv12_pool[ring_idx].0.clone(),
                pts_hns: frame_num as i64 * dur_hns,
                dur_hns,
                keyframe: frame_num % gop == 0,
            };
            if tx.send(msg).is_err() {
                break;
            }
            frame_num += 1;

            let next = start + Duration::from_micros(frame_num * frame_us);
            let rem = next.saturating_duration_since(Instant::now());
            if !rem.is_zero() {
                thread::sleep(rem);
            }
        }

        drop(tx);
        let _ = enc_thread.join();
        drop(mft_keep);
    });

    match init_rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(tag)) => Ok((tag, failed)),
        Ok(Err(e)) => Err(e),
        Err(_) => Err("hardware capture init timed out".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_repeated_losses_count_as_unstable() {
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);
        let mut game = LossTracker::default();
        assert!(!game.lost(at(0)));
        assert!(!game.lost(at(250)));
        assert!(game.lost(at(500)));
        // Stays unstable at the slower retry pace.
        assert!((1..20).all(|i| game.lost(at(500 + i * 1033))));
        // An alt-tab or UAC prompt now and then does not count.
        let mut rare = LossTracker::default();
        assert!((0..20).all(|i| !rare.lost(at(i * 2000))));
    }

    #[test]
    fn unlock_cooldown_prevents_spamming_same_window() {
        let t = Instant::now();
        let mut unlocks = UnlockState::default();
        assert!(unlocks.can_try(100, t));
        unlocks.mark(100, t);
        assert!(!unlocks.can_try(100, t + Duration::from_secs(1)));
        assert!(!unlocks.can_try(100, t + Duration::from_secs(4)));
        assert!(unlocks.can_try(100, t + Duration::from_secs(5)));
        // A different window handle can be unlocked immediately.
        assert!(unlocks.can_try(200, t + Duration::from_secs(1)));
    }

    #[test]
    fn only_opengl_game_windows_are_resized() {
        assert!(is_opengl_game("GLFW30"));
        assert!(is_opengl_game("LWJGL"));
        for other in ["SDL_app", "Chrome_WidgetWin_1", "UnrealWindow", "Progman", ""] {
            assert!(!is_opengl_game(other));
        }
    }

    #[test]
    fn target_dimensions_preserve_aspect_and_even() {
        assert_eq!(target_size(2560, 1440, 720), (1280, 720));
        assert_eq!(target_size(1920, 1080, 720), (1280, 720));
        assert_eq!(target_size(3440, 1440, 720), (1720, 720));
        assert_eq!(target_size(2560, 1440, 1080), (1920, 1080));
    }

    #[test]
    fn preview_fit_centers_letterbox() {
        let r16_9 = fit_rect(2560, 1440, 640, 360);
        assert_eq!((r16_9.left, r16_9.top, r16_9.right, r16_9.bottom), (0, 0, 640, 360));
        let r21_9 = fit_rect(3440, 1440, 640, 360);
        assert_eq!(r21_9.left, 0);
        assert_eq!(r21_9.right, 640);
        assert!(r21_9.top > 0 && r21_9.bottom < 360);
    }

    #[test]
    fn ts_writer_emits_valid_188_byte_packets() {
        let mut out = Vec::new();
        let mut ts = TsWriter::new(&mut out);
        ts.write_frame(&[0, 0, 0, 1, 0x65, 0x88, 0x84], 0, true)
            .unwrap();
        ts.write_frame(&[0, 0, 0, 1, 0x41, 0x9a, 0x01], 3000, false)
            .unwrap();
        assert!(out.len() >= 188 * 4);
        assert_eq!(out.len() % 188, 0);
        for pkt in out.chunks_exact(188) {
            assert_eq!(pkt[0], 0x47);
        }
        // First two packets must be PAT (PID 0) and PMT (PID 0x1000).
        assert_eq!(((out[1] as u16 & 0x1F) << 8) | out[2] as u16, 0x0000);
        assert_eq!(((out[189] as u16 & 0x1F) << 8) | out[190] as u16, 0x1000);
    }

    #[test]
    #[ignore]
    fn hw_capture_smoke() {
        let dir = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("hwcap{}", now()));
        fs::create_dir_all(&dir).unwrap();
        let cfg = Config {
            folder: dir.clone(),
            fps: 30,
            height: 720,
            rate: 15,
            eco: true,
            ..Default::default()
        };
        let id = now();
        let pipe_name = format!(r"\\.\pipe\lena-test-{}-{id}", std::process::id());
        let pipe_handle = create_video_pipe(&pipe_name).unwrap();
        let shared = Arc::new(Mutex::new(State::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let (tag, failed) = start_hw(cfg.clone(), pipe_handle, shared.clone(), stop.clone())
            .expect("start_hw failed");
        println!("HW encoder tag: {tag}");
        let mut c = media::mux_capture(&cfg, id, &pipe_name);
        c.stderr(fs::File::create(dir.join("mux.log")).unwrap());
        let mut child = c.spawn().unwrap();
        platform::audio(
            child.stdin.take().unwrap(),
            platform::AudioConfig::from_cfg(&cfg),
            shared.clone(),
            stop.clone(),
        );
        thread::sleep(Duration::from_secs(7));
        stop.store(true, Ordering::Relaxed);
        unblock_pipe(&pipe_name);
        let _ = child.kill();
        let _ = child.wait();
        let csv = fs::read_to_string(dir.join("current.csv")).unwrap_or_default();
        let log = fs::read_to_string(dir.join("mux.log")).unwrap_or_default();
        println!("failed={} csv={csv:?} log={log:?}", failed.load(Ordering::Relaxed));
        assert!(!failed.load(Ordering::Relaxed), "hw failed; log={log}");
        assert!(csv.lines().count() >= 2, "expected segments in current.csv, got: {csv:?}, log: {log}");
        assert!(shared.lock().unwrap().live.is_some(), "expected live preview thumbnail");
        // Leave dir path printed for ffprobe inspection or clean up
        println!("SMOKE_DIR={}", dir.display());
    }
}
