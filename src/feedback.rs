use std::{
    os::windows::ffi::OsStrExt,
    path::Path,
    sync::atomic::{AtomicUsize, Ordering},
};
pub const SOUNDS: [&str; 5] = ["Off", "Ripple", "Pop", "Arcade", "Chime"];
pub static SOUND: AtomicUsize = AtomicUsize::new(1);
pub fn saved() {
    let mode = SOUND.load(Ordering::Relaxed);
    play(mode);
}
pub fn failed() {
    if SOUND.load(Ordering::Relaxed) != 0 {
        play(5);
    }
}
fn play(mode: usize) {
    if mode > 0 {
        std::thread::spawn(move || {
            let wav = tone(mode);
            // SND_MEMORY | SND_NODEFAULT, synchronous so the buffer stays alive.
            unsafe {
                PlaySoundW(wav.as_ptr(), 0, 6);
            }
        });
    }
}
fn tone(mode: usize) -> Vec<u8> {
    let notes: &[(f32, f32, f32)] = match mode {
        5 => &[(0., 330., 0.17), (0.13, 196., 0.32)],
        2 => &[(0., 840., 0.10)],
        3 => &[(0., 523., 0.09), (0.072, 659., 0.09), (0.144, 1046., 0.15)],
        4 => &[(0., 784., 0.55), (0.05, 1175., 0.5), (0.095, 1568., 0.47)],
        _ => &[(0., 587., 0.20), (0.085, 880., 0.26)],
    };
    let n = (notes.iter().map(|(t, _, d)| t + d).fold(0f32, f32::max) * 44100.) as u32;
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + n * 2).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    for v in [16u32, 65537, 44100, 88200, 1048578] {
        wav.extend(v.to_le_bytes());
    }
    wav.extend(b"data");
    wav.extend((n * 2).to_le_bytes());
    for i in 0..n {
        let mut x = 0.;
        for &(start, f, d) in notes {
            let t = i as f32 / 44100. - start;
            if t >= 0. && t < d {
                let a = std::f32::consts::TAU * t * (f - if mode == 2 { 2800. * t } else { 0. });
                x += (a.sin() + 0.14 * (a * 2.).sin()) * (t * 260.).min(1.) * (1. - t / d).powi(3);
            }
        }
        wav.extend(((x * 7300.) as i16).to_le_bytes());
    }
    wav
}
#[link(name = "winmm")]
unsafe extern "system" {
    fn PlaySoundW(data: *const u8, module: usize, flags: u32) -> i32;
}
#[link(name = "user32")]
unsafe extern "system" {
    fn OpenClipboard(owner: usize) -> i32;
    fn GetActiveWindow() -> usize;
    fn EmptyClipboard() -> i32;
    fn SetClipboardData(format: u32, mem: usize) -> usize;
    fn CloseClipboard() -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalAlloc(flags: u32, len: usize) -> usize;
    fn GlobalLock(mem: usize) -> *mut u8;
    fn GlobalUnlock(mem: usize) -> i32;
    fn GlobalFree(mem: usize) -> usize;
}
fn file_drop(path: &Path) -> Vec<u8> {
    // DROPFILES followed by a double-NUL-terminated UTF-16 file list.
    let mut data = vec![0; 20];
    data[0] = 20;
    data[16] = 1;
    data.extend(
        path.as_os_str()
            .encode_wide()
            .chain([0, 0])
            .flat_map(u16::to_le_bytes),
    );
    data
}
pub fn copy(path: &Path) -> bool {
    let Ok(path) = std::path::absolute(path) else {
        return false;
    };
    if !path.is_file() {
        return false;
    }
    let data = file_drop(&path);
    // CF_HDROP transfers ownership of the movable allocation to Windows on success.
    unsafe {
        let owner = GetActiveWindow();
        let h = GlobalAlloc(2, data.len());
        if h == 0 {
            return false;
        }
        let p = GlobalLock(h);
        if p.is_null() {
            GlobalFree(h);
            return false;
        }
        p.copy_from_nonoverlapping(data.as_ptr(), data.len());
        GlobalUnlock(h);
        if OpenClipboard(owner) == 0 {
            GlobalFree(h);
            return false;
        }
        let ok = EmptyClipboard() != 0 && SetClipboardData(15, h) != 0;
        CloseClipboard();
        if !ok {
            GlobalFree(h);
        }
        ok
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn unicode_drop() {
        let d = super::file_drop(std::path::Path::new("ç.mkv"));
        assert_eq!(&d[20..24], &[231, 0, 46, 0]);
        assert!(d.ends_with(&[0; 4]));
    }
    #[test]
    fn distinct_sounds() {
        let mut waves = std::collections::HashSet::new();
        for i in 1..5 {
            let w = super::tone(i);
            assert_eq!(
                u32::from_le_bytes(w[40..44].try_into().unwrap()) as usize,
                w.len() - 44
            );
            assert!(waves.insert(w));
        }
    }
}
