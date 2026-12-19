use super::*;
pub const ENCODERS: [&str; 5] = ["Auto", "h264_nvenc", "h264_amf", "h264_qsv", "libx264"];
pub(crate) fn tool(name: &str) -> Command {
    let exe = format!("{name}.exe");
    let local = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .join(&exe);
    let dev = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tools")
        .join(&exe);
    let portable = local.parent().unwrap().join("tools").join(&exe);
    let appdata = std::env::var_os("LOCALAPPDATA")
        .map(|d| PathBuf::from(d).join("Lena").join("tools").join(&exe));
    let mut c = Command::new(if local.exists() {
        local
    } else if portable.exists() {
        portable
    } else if appdata.as_ref().is_some_and(|p| p.exists()) {
        appdata.unwrap()
    } else if dev.exists() {
        dev
    } else {
        exe.into()
    });
    c.creation_flags(0x08000000)
        .args(["-hide_banner", "-loglevel", "error"]);
    c
}
fn encoder(cfg: &Config) -> &'static str {
    if cfg.encoder != 0 {
        return ENCODERS[cfg.encoder];
    }
    static DETECTED: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
    *DETECTED.get_or_init(|| {
        for name in &ENCODERS[1..4] {
            if tool("ffmpeg")
                .args([
                    "-f",
                    "lavfi",
                    "-i",
                    "color=size=1280x720",
                    "-frames:v",
                    "1",
                    "-c:v",
                    name,
                    "-f",
                    "null",
                    "-",
                ])
                .output()
                .is_ok_and(|o| o.status.success())
            {
                return name;
            }
        }
        "libx264"
    })
}
const FIT: &str =
    "scale=640:360:force_original_aspect_ratio=decrease,pad=640:360:(ow-iw)/2:(oh-ih)/2";
pub(crate) fn mux_capture(cfg: &Config, id: i64, video_pipe: &str) -> Command {
    let mut c = tool("ffmpeg");
    c.current_dir(&cfg.folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .args([
            "-probesize",
            "65536",
            "-analyzeduration",
            "0",
            "-f",
            "mpegts",
            "-i",
            video_pipe,
            "-f",
            "f32le",
            "-ar",
            "48000",
            "-ac",
            "8",
            "-probesize",
            "32",
            "-analyzeduration",
            "0",
            "-i",
            "pipe:0",
            "-map",
            "0:v",
        ]);
    for (i, title) in ["Desktop", "Discord", "Spotify", "Mic"].iter().enumerate() {
        c.args([
            "-map",
            "1:a",
            &format!("-filter:a:{i}"),
            &format!("pan=stereo|c0=c{}|c1=c{}", i * 2, i * 2 + 1),
            &format!("-metadata:s:a:{i}"),
            &format!("title={title}"),
        ]);
    }
    c.args([
        "-c:v",
        "copy",
        "-c:a",
        "aac",
        "-b:a",
        &format!("{}k", cfg.audio_kbps),
        "-f",
        "segment",
        "-segment_time",
        "2",
        "-reset_timestamps",
        "1",
        "-segment_list",
        "current.csv",
        "-segment_list_size",
        "8",
        &format!("{id}-%06d.mkv"),
    ]);
    c
}
fn capture(cfg: &Config, enc: &str, id: i64, legacy: bool) -> Command {
    let mut c = tool("ffmpeg");
    c.current_dir(&cfg.folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    let use_d3d_upload = enc == "h264_nvenc" || enc == "h264_amf";
    if use_d3d_upload {
        c.args(["-init_hw_device", "d3d11va=d3d", "-filter_hw_device", "d3d"]);
    }
    if legacy {
        c.args([
            "-f",
            "gdigrab",
            "-draw_mouse",
            if cfg.hide_cursor { "0" } else { "1" },
            "-framerate",
            &cfg.fps.to_string(),
            "-i",
            "desktop",
        ]);
    } else {
        c.args([
            "-f",
            "lavfi",
            "-i",
            &format!(
                "ddagrab=output_idx={}:framerate={}:draw_mouse={},hwdownload,format=bgra",
                cfg.monitor,
                cfg.fps,
                u8::from(!cfg.hide_cursor)
            ),
        ]);
    }
    c.args([
        "-f",
        "f32le",
        "-ar",
        "48000",
        "-ac",
        "8",
        "-probesize",
        "32",
        "-analyzeduration",
        "0",
        "-i",
        "pipe:0",
    ]);
    // Preserve small movements. Let the encoder compress static blocks instead
    // of discarding frames before they reach the encoder.
    let target = match (cfg.eco, enc) {
        (true, "h264_nvenc") => "0".to_owned(), // quality-based VBR, capped below
        (true, "h264_amf" | "h264_qsv") => format!("{}k", cfg.rate * 750),
        _ => format!("{}M", cfg.rate),
    };
    let v_tail = if use_d3d_upload {
        "format=nv12,hwupload"
    } else {
        "format=yuv420p"
    };
    c.args([
        "-filter_complex",
        &format!(
            "[0:v]fps={},scale=-2:{}:flags=fast_bilinear,setsar=1,split=2[a][b];[a]{v_tail}[v];[b]fps={},{FIT},format=bgra[l]",
            cfg.fps, cfg.height, cfg.preview_fps
        ),
        "-map",
        "[v]",
    ]);
    for (i, title) in ["Desktop", "Discord", "Spotify", "Mic"].iter().enumerate() {
        c.args([
            "-map",
            "1:a",
            &format!("-filter:a:{i}"),
            &format!("pan=stereo|c0=c{}|c1=c{}", i * 2, i * 2 + 1),
            &format!("-metadata:s:a:{i}"),
            &format!("title={title}"),
        ]);
    }
    c.args([
        "-c:v",
        enc,
        "-b:v",
        &target,
        "-maxrate",
        &format!("{}M", cfg.rate),
        "-bufsize",
        &format!("{}M", cfg.rate * 2),
    ]);
    if enc == "libx264" {
        c.args([
            "-preset",
            "veryfast",
            "-tune",
            "zerolatency",
            "-crf",
            if cfg.eco { "23" } else { "22" },
        ]);
    }
    if enc == "h264_nvenc" {
        c.args([
            "-preset",
            "p1",
            "-tune",
            "ll",
            "-forced-idr",
            "1",
            "-delay",
            "0",
            "-bf",
            "0",
            "-rc",
            "vbr",
            "-cq",
            "21",
        ]);
    }
    if enc == "h264_amf" {
        c.args(["-usage", "ultralowlatency", "-quality", "speed"]);
    }
    if enc == "h264_qsv" {
        c.args(["-preset", "veryfast"]);
    }
    c.args([
        "-fps_mode",
        "cfr",
        "-force_key_frames",
        "expr:gte(t,n_forced*2)",
        "-c:a",
        "aac",
        "-b:a",
        &format!("{}k", cfg.audio_kbps),
        "-f",
        "segment",
        "-segment_time",
        "2",
        "-reset_timestamps",
        "1",
        "-segment_list",
        "current.csv",
        "-segment_list_size",
        "8",
        &format!("{id}-%06d.mkv"),
        "-map",
        "[l]",
        "-an",
        "-c:v",
        "rawvideo",
        "-threads",
        "1",
        "-f",
        "rawvideo",
        "pipe:1",
    ]);
    c
}
fn frame(r: &mut impl Read, w: u32, h: u32) -> Option<Arc<RenderImage>> {
    let mut bytes = vec![0; (w * h * 4) as usize];
    r.read_exact(&mut bytes).ok()?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(
        image::RgbaImage::from_raw(w, h, bytes)?,
    )])))
}
pub fn extract_clip_thumb(src: &Path, dst: &Path, duration_ms: i64) -> bool {
    let seek_s = ((duration_ms.max(0) as f64 / 1000.0) * 0.15).clamp(0.0, 5.0);
    let tmp = dst.with_extension("tmp.jpg");
    let vf = "scale=960:540:flags=lanczos:force_original_aspect_ratio=increase,crop=960:540";
    let run = |seek: Option<f64>| {
        let mut c = tool("ffmpeg");
        c.args(["-y", "-probesize", "1M", "-analyzeduration", "1M"]);
        if let Some(s) = seek {
            c.args(["-noaccurate_seek", "-ss", &format!("{s:.2}")]);
        }
        c.arg("-i")
            .arg(src)
            .args([
                "-an",
                "-sn",
                "-dn",
                "-threads",
                "2",
                "-frames:v",
                "1",
                "-vf",
                vf,
                "-q:v",
                "2",
            ])
            .arg(&tmp)
            .output()
            .is_ok_and(|o| o.status.success() && tmp.is_file())
    };
    let ok = (seek_s > 0.05 && run(Some(seek_s))) || run(None);
    if ok {
        let _ = fs::remove_file(dst);
        if fs::rename(&tmp, dst).is_ok() {
            return true;
        }
    }
    let _ = fs::remove_file(&tmp);
    false
}
fn save_jpeg(im: &image::RgbImage, path: &Path, quality: u8) {
    if let Ok(mut f) = fs::File::create(path) {
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut f, quality);
        let _ = enc.encode(
            im.as_raw(),
            im.width(),
            im.height(),
            image::ExtendedColorType::Rgb8,
        );
    }
}
fn thumbnail(pic: &RenderImage, path: PathBuf) {
    if let Some(b) = pic.as_bytes(0) {
        let sz = pic.size(0);
        let (w, h) = (sz.width.0 as u32, sz.height.0 as u32);
        if w == 0 || h == 0 || b.len() != (w * h * 4) as usize {
            return;
        }
        let mut rgb = Vec::with_capacity((w * h * 3) as usize);
        for p in b.chunks_exact(4) {
            rgb.extend_from_slice(&[p[2], p[1], p[0]]);
        }
        let Some(im) = image::RgbImage::from_raw(w, h, rgb) else {
            return;
        };
        let dst = path.with_extension("jpg");
        if w <= 384 && h <= 216 {
            save_jpeg(&im, &dst, 88);
        } else {
            let scaled = image::imageops::resize(
                &im,
                384,
                216,
                image::imageops::FilterType::Triangle,
            );
            save_jpeg(&scaled, &dst, 88);
        }
    }
}
fn low_space(dir: &Path, min_free_gb: u64) -> bool {
    use windows::{Win32::Storage::FileSystem::GetDiskFreeSpaceExW, core::HSTRING};
    let mut free = 0;
    let threshold = min_free_gb.clamp(1, 500) * 1_000_000_000;
    unsafe {
        GetDiskFreeSpaceExW(&HSTRING::from(dir.as_os_str()), Some(&mut free), None, None).is_ok()
            && free < threshold
    }
}
pub fn clear_rewind(shared: Shared) {
    let parts = {
        let mut s = shared.lock().unwrap();
        if s.exporting > 0 {
            s.notice = "Wait for current export to finish first".into();
            touch_state();
            return;
        }
        let drained = std::mem::take(&mut s.parts);
        s.total_bytes = 0;
        s.notice = format!("Cleared {} rewind segments", drained.len());
        touch_state();
        drained
    };
    thread::spawn(move || {
        for p in parts {
            let _ = fs::remove_file(&p.path);
            for ext in ["json", "jpg"] {
                let _ = fs::remove_file(p.path.with_extension(ext));
            }
        }
    });
}
pub fn start(shared: Shared) {
    let lowres_clips: Vec<_> = {
        let s = shared.lock().unwrap();
        let mut clips: Vec<_> = s
            .clips
            .iter()
            .filter_map(|p| {
                let thumb = p.thumb_path();
                let needs_hd =
                    !p.has_thumb() || image::image_dimensions(&thumb).map_or(true, |(w, _)| w < 640);
                needs_hd.then(|| (p.start, p.path.clone(), thumb, p.end - p.start))
            })
            .collect();
        clips.sort_by_key(|(start, _, _, _)| *start);
        clips
    };
    let thumb_shared = shared.clone();
    thread::spawn(move || {
        if !lowres_clips.is_empty() {
            let queue = Arc::new(Mutex::new(lowres_clips));
            let mut handles = Vec::new();
            for _ in 0..4 {
                let q = queue.clone();
                let sh = thumb_shared.clone();
                handles.push(thread::spawn(move || {
                    loop {
                        let next = q.lock().unwrap().pop();
                        let Some((_, src, dst, dur)) = next else { break };
                        if extract_clip_thumb(&src, &dst, dur) {
                            let mut s = sh.lock().unwrap();
                            if let Some(clip) = s.clips.iter_mut().find(|c| c.path == src) {
                                if clip.imported && clip.thumb.is_none() {
                                    clip.thumb = Some(dst.clone());
                                    clip.save();
                                }
                            }
                            touch_state();
                        }
                    }
                }));
            }
            for h in handles {
                let _ = h.join();
            }
        }
    });
    // Load existing Rewind history asynchronously so the window opens instantly even with 10k+ segments.
    let rewind_shared = shared.clone();
    thread::spawn(move || {
        let initial_folder = rewind_shared.lock().unwrap().cfg.folder.clone();
        let scanned = scan(&initial_folder);
        let missing: Vec<_> = scanned
            .iter()
            .rev()
            .take(100)
            .map(|p| p.path.clone())
            .filter(|p| !p.with_extension("jpg").exists())
            .collect();
        if !scanned.is_empty() {
            let mut s = rewind_shared.lock().unwrap();
            if s.cfg.folder == initial_folder {
                let mut existing: std::collections::HashSet<PathBuf> =
                    s.parts.iter().map(|p| p.path.clone()).collect();
                for p in scanned {
                    if existing.insert(p.path.clone()) {
                        s.total_bytes += p.bytes;
                        s.parts.push(p);
                    }
                }
                s.parts.sort_by_key(|p| p.start);
                touch_state();
            }
        }
        for path in missing {
            let _ = tool("ffmpeg")
                .args(["-n", "-i"])
                .arg(&path)
                .args([
                    "-frames:v",
                    "1",
                    "-vf",
                    "scale=384:-2:flags=lanczos",
                    "-q:v",
                    "3",
                ])
                .arg(path.with_extension("jpg"))
                .output();
        }
    });
    thread::spawn(move || {
        let (mut folder, mut clips_dir) = {
            let s = shared.lock().unwrap();
            (s.cfg.folder.clone(), s.cfg.clips_dir.clone())
        };
        let mut recording: Option<(
            std::process::Child,
            Config,
            i64,
            Arc<AtomicBool>,
            String,
            Option<(String, Arc<AtomicBool>)>,
        )> = None;
        let mut legacy = false;
        let mut hw_disabled = false;
        let mut last = 0;
        let mut csv_mtime: Option<std::time::SystemTime> = None;
        let mut retry = Instant::now();
        loop {
            thread::sleep(Duration::from_millis(350));
            let app = platform::foreground();
            let cfg = shared.lock().unwrap().cfg.clone();
            let reason = if !cfg.enabled {
                "Paused"
            } else if cfg.privacy.contains(&app) {
                "Privacy pause"
            } else if low_space(&cfg.folder, cfg.min_free_gb) {
                "Low disk space"
            } else {
                ""
            };
            let mut s = shared.lock().unwrap();
            s.app = app.clone();
            if let Some((child, old, id, stop, tag, hw)) = &mut recording {
                if !app.eq_ignore_ascii_case("lena") {
                    *tag = app.clone();
                }
                let stalled = now() - last.max(*id) > 15000;
                let hw_err = hw
                    .as_ref()
                    .is_some_and(|(_, f)| f.load(Ordering::Relaxed));
                let dead = child.try_wait().ok().flatten().is_some() || stalled || hw_err;
                let changed = old != &cfg || !reason.is_empty();
                if changed || dead {
                    stop.store(true, Ordering::Relaxed);
                    if let Some((pipe_name, _)) = hw {
                        capture::unblock_pipe(pipe_name);
                    }
                    let _ = child.kill();
                    let _ = child.wait();
                    if dead && !changed {
                        if hw.is_some() && now() - *id < 30_000 {
                            // Hardware capture failed right after starting: fall back.
                            hw_disabled = true;
                        } else if hw.is_some() {
                            // Ran fine, then lost the display (mode change, GPU reset):
                            // rebuild the hardware pipeline shortly.
                            retry = Instant::now() + Duration::from_secs(2);
                        } else if !legacy && cfg.monitor == 0 {
                            legacy = true;
                        } else {
                            retry = Instant::now() + Duration::from_secs(8);
                        }
                        s.status = "Capture failed · see capture.log".into();
                        touch_state();
                    }
                }
                let csv_path = old.folder.join("current.csv");
                let cur_mtime = csv_path.metadata().and_then(|m| m.modified()).ok();
                if changed || dead || cur_mtime != csv_mtime {
                    csv_mtime = cur_mtime;
                    for line in fs::read_to_string(&csv_path)
                        .unwrap_or_default()
                        .lines()
                    {
                        let v: Vec<_> = line.split(',').collect();
                        if v.len() != 3 || !v[0].starts_with(&id.to_string()) {
                            continue;
                        }
                        let (Ok(a), Ok(b)) = (v[1].parse::<f64>(), v[2].parse::<f64>()) else {
                            continue;
                        };
                        let end = *id + (b * 1000.) as i64;
                        if end <= last {
                            continue;
                        }
                        let path = old.folder.join(v[0]);
                        let Ok(meta) = path.metadata() else { continue };
                        let start = *id + (a * 1000.) as i64;
                        if let Some(prev) = s.parts.last_mut()
                            && prev.end <= start
                            && start - prev.end < 600
                            && prev.start >= *id
                        {
                            prev.end = start;
                            prev.save();
                        }
                        let bytes = meta.len();
                        let p = Part {
                            start,
                            end,
                            path,
                            bytes,
                            wave: s
                                .levels
                                .iter()
                                .filter(|(t, _)| *t >= start && *t < end)
                                .map(|(_, v)| *v)
                                .collect(),
                            app: tag.clone(),
                            thumb: None,
                            meta: None,
                            title: None,
                            imported: false,
                            streams: 4,
                        };
                        if let Some(pic) = s.live.clone() {
                            let path = p.path.clone();
                            thread::spawn(move || thumbnail(&pic, path));
                        }
                        p.save();
                        s.parts.push(p);
                        s.total_bytes += bytes;
                        touch_state();
                        last = end;
                    }
                }
                if changed || dead {
                    s.live = None;
                    csv_mtime = None;
                    touch_state();
                    if let Ok(files) = fs::read_dir(&old.folder) {
                        for f in files.flatten() {
                            let p = f.path();
                            if f.file_name()
                                .to_string_lossy()
                                .starts_with(&format!("{id}-"))
                                && p.extension().is_some_and(|x| x == "mkv")
                                && !p.with_extension("json").exists()
                            {
                                let _ = fs::remove_file(p);
                            }
                        }
                    }
                    recording = None;
                }
            }
            if s.closing && recording.is_none() {
                s.stopped = true;
                break;
            }
            if folder != cfg.folder {
                folder = cfg.folder.clone();
                s.parts = scan(&folder);
                s.total_bytes = s.parts.iter().map(|p| p.bytes).sum();
                touch_state();
            }
            if clips_dir != cfg.clips_dir {
                clips_dir = cfg.clips_dir.clone();
                s.clips = scan_clips(&clips_dir);
                touch_state();
            }
            prune(&mut s, now());
            let pending = std::mem::take(&mut s.quick);
            for (t, n) in pending {
                if last < t && recording.is_some() && now() - t < 6000 {
                    s.quick.push((t, n));
                    continue;
                }
                let end = s.parts.last().map_or(t, |p| p.end.min(t));
                let begin = end - n * 1000;
                let first = s.parts.partition_point(|p| p.end <= begin);
                let parts = s.parts[first..].to_vec();
                if t - end > 10000 || parts.is_empty() {
                    feedback::failed();
                    touch_state();
                    s.notice = "No recent footage".into();
                    continue;
                }
                export(
                    &mut s,
                    shared.clone(),
                    parts,
                    begin,
                    end,
                    None,
                    [100; 4],
                    if cfg.quick_mp4 { SaveMode::QuickMp4 } else { SaveMode::QuickRaw },
                );
            }
            if !reason.is_empty() {
                s.status = reason.into();
                continue;
            }
            if recording.is_none() && Instant::now() >= retry {
                s.status = "Starting capture".into();
                drop(s);
                let id = now();
                if shared.lock().unwrap().cfg != cfg {
                    continue;
                }
                let initial_tag = if app.eq_ignore_ascii_case("lena") {
                    "Desktop".to_string()
                } else {
                    app
                };
                // Try zero-copy D3D11 + Media Foundation hardware capture first.
                let mut started_hw = false;
                if cfg.hw_capture && !hw_disabled && !legacy && cfg.encoder != 4 {
                    let pipe_name = format!(r"\\.\pipe\lena-v-{}-{id}", std::process::id());
                    if let Ok(pipe_handle) = capture::create_video_pipe(&pipe_name) {
                        let stop = Arc::new(AtomicBool::new(false));
                        match capture::start_hw(
                            cfg.clone(),
                            pipe_handle,
                            shared.clone(),
                            stop.clone(),
                        ) {
                            Ok((hw_tag, hw_failed)) => {
                                let mut c = mux_capture(&cfg, id, &pipe_name);
                                if let Ok(f) = fs::File::create("capture.log") {
                                    c.stderr(f);
                                }
                                match c.spawn() {
                                    Ok(mut child) => {
                                        platform::audio(
                                            child.stdin.take().unwrap(),
                                            platform::AudioConfig::from_cfg(&cfg),
                                            shared.clone(),
                                            stop.clone(),
                                        );
                                        recording = Some((
                                            child,
                                            cfg.clone(),
                                            id,
                                            stop,
                                            initial_tag.clone(),
                                            Some((pipe_name, hw_failed)),
                                        ));
                                        shared.lock().unwrap().status = hw_tag;
                                        touch_state();
                                        started_hw = true;
                                    }
                                    Err(e) => {
                                        stop.store(true, Ordering::Relaxed);
                                        capture::unblock_pipe(&pipe_name);
                                        shared.lock().unwrap().status = format!("FFmpeg · {e}");
                                        retry = Instant::now() + Duration::from_secs(8);
                                        started_hw = true;
                                    }
                                }
                            }
                            Err(err) => {
                                let _ = fs::write("capture.log", format!("hw init fallback: {err}\n"));
                            }
                        }
                    }
                }
                if started_hw {
                    continue;
                }
                let enc = encoder(&cfg);
                if shared.lock().unwrap().cfg != cfg {
                    continue;
                }
                let mut c = capture(&cfg, enc, id, legacy && cfg.monitor == 0);
                if let Ok(f) = fs::File::create("capture.log") {
                    c.stderr(f);
                }
                match c.spawn() {
                    Ok(mut child) => {
                        let stop = Arc::new(AtomicBool::new(false));
                        platform::audio(
                            child.stdin.take().unwrap(),
                            platform::AudioConfig::from_cfg(&cfg),
                            shared.clone(),
                            stop.clone(),
                        );
                        let mut pipe = child.stdout.take().unwrap();
                        let st = shared.clone();
                        let done = stop.clone();
                        thread::spawn(move || {
                            while let Some(pic) = frame(&mut pipe, 640, 360) {
                                if done.load(Ordering::Relaxed) {
                                    break;
                                }
                                st.lock().unwrap().live = Some(pic);
                            }
                        });
                        recording = Some((child, cfg, id, stop, initial_tag, None));
                        shared.lock().unwrap().status = enc.replace("h264_", "").to_uppercase();
                        touch_state();
                    }
                    Err(e) => {
                        shared.lock().unwrap().status = format!("FFmpeg · {e}");
                        retry = Instant::now() + Duration::from_secs(8);
                    }
                }
            }
        }
    });
}

static SERIAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
fn list(parts: &[Part]) -> Option<PathBuf> {
    let mut body = String::new();
    for p in parts {
        let path = std::path::absolute(&p.path)
            .ok()?
            .to_str()?
            .replace('\\', "/")
            .replace('\'', "'\\''");
        body += &format!(
            "file '{path}'\nduration {:.3}\n",
            (p.end - p.start) as f64 / 1000.
        );
    }
    let path = PathBuf::from(format!(
        "job-{}-{}.txt",
        now(),
        SERIAL.fetch_add(1, Ordering::Relaxed)
    ));
    fs::write(&path, body).ok()?;
    Some(path)
}
fn mix(vol: [u32; 4], streams: u8) -> Option<String> {
    let n = (streams as usize).min(4);
    if n == 0 {
        return None;
    }
    if n == 1 {
        return Some(format!(
            "[0:a:0]volume={:.4},alimiter=limit=0.98",
            vol[0] as f32 / 100.
        ));
    }
    let mut g = String::new();
    let mut labels = String::new();
    for (i, v) in vol.iter().take(n).enumerate() {
        g += &format!("[0:a:{i}]volume={:.4}[a{i}];", *v as f32 / 100.);
        labels += &format!("[a{i}]");
    }
    Some(format!(
        "{g}{labels}amix=inputs={n}:normalize=0,alimiter=limit=0.98"
    ))
}
fn input(c: &mut Command, path: &Path, offset: i64) {
    c.args([
        "-ss",
        &format!("{:.3}", offset.max(0) as f64 / 1000.),
        "-f",
        "concat",
        "-safe",
        "0",
        "-i",
    ])
    .arg(path);
}
pub fn still(shared: Shared, p: Part, t: i64) {
    let dir = shared.lock().unwrap().cfg.clips_dir.clone();
    thread::spawn(move || {
        let _ = fs::create_dir_all(&dir);
        let file = dir.join(format!("Frame-{}.png", now()));
        let offset = (t - p.start).min(p.end - p.start - 100).max(0);
        let ok = [offset, (offset - 550).max(0)].into_iter().any(|ms| {
            tool("ffmpeg")
                .args(["-ss", &format!("{:.3}", ms as f64 / 1000.), "-i"])
                .arg(&p.path)
                .args(["-frames:v", "1", "-update", "1"])
                .arg(&file)
                .output()
                .is_ok_and(|o| o.status.success())
                && file.is_file()
        });
        let mut s = shared.lock().unwrap();
        if ok {
            let label = file.display().to_string();
            s.last_saved = Some(file);
            s.notice = format!("Saved    ·    {label}");
        } else {
            s.last_saved = None;
            s.notice = "Could not save this frame".into();
        }
        touch_state();
    });
}
fn span(parts: &[Part], time: i64) -> i64 {
    parts
        .iter()
        .map(|p| (time - p.start).clamp(0, p.end - p.start))
        .sum()
}
fn sanitize_filename(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '-',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let collapsed = cleaned
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_matches('.')
        .trim()
        .to_string();
    collapsed.chars().take(64).collect()
}

#[derive(Clone, Copy, PartialEq)]
pub enum SaveMode { Raw, QuickRaw, QuickMp4, Trim, Export }

pub fn export(
    s: &mut State,
    shared: Shared,
    mut parts: Vec<Part>,
    a: i64,
    b: i64,
    cut: Option<(i64, i64)>,
    vol: [u32; 4],
    mode: SaveMode,
) {
    let keep = matches!(mode, SaveMode::Raw | SaveMode::QuickRaw);
    let quick = matches!(mode, SaveMode::QuickRaw | SaveMode::QuickMp4);
    let trim = mode == SaveMode::Trim;
    parts.retain(|p| p.start < b && p.end > a);
    if parts.is_empty() || b <= a {
        s.notice = "Select recorded footage first".into();
        if quick { feedback::failed(); }
        touch_state();
        return;
    }
    let crop = match if quick || trim { 0 } else { s.aspect } {
        1 => Some("crop='trunc(min(iw,ih*9/16)/2)*2':'trunc(min(ih,iw*16/9)/2)*2'"),
        2 => Some("crop='trunc(min(iw,ih)/2)*2':'trunc(min(iw,ih)/2)*2'"),
        _ => None,
    };
    let crf = ["18", "23", "28"][if quick { 1 } else { s.quality.min(2) }];
    let target_mb = if keep || quick || trim { 0 } else { s.target_mb };
    let custom_title = if quick { None } else { s.export_title.take() };
    let enc_cfg = s.cfg.clone();
    s.exporting += 1;
    s.notice = "Saving…".into();
    touch_state();
    thread::spawn(move || {
        let id = now();
        let _ = fs::create_dir_all(&enc_cfg.clips_dir);
        let ext = if keep { "mkv" } else { "mp4" };
        let stem = custom_title.as_deref().map(sanitize_filename)
            .filter(|s| !s.is_empty()).unwrap_or_else(|| format!("Lena-{id}"));
        // Both formats share a thumbnail and metadata stem.
        let mut n = 1u32;
        let file = loop {
            let name = if n == 1 { stem.clone() } else { format!("{stem} ({n})") };
            let file = enc_cfg.clips_dir.join(format!("{name}.{ext}"));
            n += 1;
            if ["mkv", "mp4", "json", "jpg"].iter().any(|e| file.with_extension(e).exists()) {
                continue;
            }
            match fs::File::create_new(&file) {
                Ok(_) => break file,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => {
                    let mut s = shared.lock().unwrap();
                    s.exporting -= 1;
                    s.notice = format!("Could not create clip: {e}");
                    feedback::failed();
                    touch_state();
                    return;
                }
            }
        };
        let mut success = false;
        let mut indexed = true;
        let mut result = None;
        if let Some(path) = list(&parts) {
            let start = if keep { 0 } else { span(&parts, a) };
            let duration = span(&parts, b) - start;
            let streams = parts.iter().map(|p| p.streams).min().unwrap_or(0);
            let build_export = |vcodec: &str| {
                let mut c = tool("ffmpeg");
                input(&mut c, &path, start);
                if keep {
                    c.args([
                        "-map",
                        "0",
                        "-c",
                        "copy",
                        "-t",
                        &format!("{}", duration as f64 / 1000.),
                    ]);
                } else {
                    let end = duration as f64 / 1000.;
                    let has_cut = cut.filter(|(x, y)| a < *x && x < y && *y < b);
                    let audio_graph = mix(vol, streams);
                    match (audio_graph, has_cut) {
                        (Some(mut graph), Some((x, y))) => {
                            let x = (span(&parts, x) - start) as f64 / 1000.;
                            let y = (span(&parts, y) - start) as f64 / 1000.;
                            graph += &format!(
                                ",asplit=2[l][r];[0:v]split=2[u][v];[u]trim=end={x},setpts=PTS-STARTPTS[p];[v]trim=start={y}:end={end},setpts=PTS-STARTPTS[q];[l]atrim=end={x},asetpts=PTS-STARTPTS[m];[r]atrim=start={y}:end={end},asetpts=PTS-STARTPTS[n];[p][m][q][n]concat=n=2:v=1:a=1[video][audio]"
                            );
                            if let Some(filter) = crop {
                                graph += &format!(";[video]{filter}[cropped]");
                                c.args(["-map", "[cropped]"]);
                            } else {
                                c.args(["-map", "[video]"]);
                            }
                            c.args(["-filter_complex", &graph, "-map", "[audio]"]);
                        }
                        (Some(mut graph), None) => {
                            graph += "[audio]";
                            if let Some(filter) = crop {
                                c.args(["-vf", filter]);
                            }
                            c.args([
                                "-map",
                                "0:v",
                                "-t",
                                &format!("{end}"),
                                "-filter_complex",
                                &graph,
                                "-map",
                                "[audio]",
                            ]);
                        }
                        (None, Some((x, y))) => {
                            let x = (span(&parts, x) - start) as f64 / 1000.;
                            let y = (span(&parts, y) - start) as f64 / 1000.;
                            let mut graph = format!(
                                "[0:v]split=2[u][v];[u]trim=end={x},setpts=PTS-STARTPTS[p];[v]trim=start={y}:end={end},setpts=PTS-STARTPTS[q];[p][q]concat=n=2:v=1:a=0[video]"
                            );
                            if let Some(filter) = crop {
                                graph += &format!(";[video]{filter}[cropped]");
                                c.args(["-filter_complex", &graph, "-map", "[cropped]"]);
                            } else {
                                c.args(["-filter_complex", &graph, "-map", "[video]"]);
                            }
                        }
                        (None, None) => {
                            if let Some(filter) = crop {
                                c.args(["-vf", filter]);
                            }
                            c.args(["-map", "0:v", "-an", "-t", &format!("{end}")]);
                        }
                    }
                    c.args(["-c:v", vcodec]);
                    let has_cut_for_budget = cut.filter(|(x, y)| a < *x && x < y && *y < b);
                    let eff_secs = if let Some((x, y)) = has_cut_for_budget {
                        let cut_ms = (span(&parts, y) - span(&parts, x)).max(0);
                        ((duration - cut_ms).max(500) as f64) / 1000.0
                    } else {
                        (duration.max(500) as f64) / 1000.0
                    };
                    let audio_kbps = if target_mb > 0 && target_mb <= 10 && eff_secs > 45.0 {
                        96
                    } else {
                        128
                    };
                    if target_mb > 0 {
                        // Reserve 7% for MP4 container/audio overhead so exports always fit under the Discord cap.
                        let total_kbps = (target_mb as f64 * 0.93 * 8192.0) / eff_secs;
                        let v_kbps = (total_kbps - if streams > 0 { audio_kbps as f64 } else { 0.0 })
                            .clamp(220.0, 45_000.0) as u32;
                        let b_str = format!("{v_kbps}k");
                        let max_str = format!("{}k", (v_kbps as f64 * 1.15) as u32);
                        let buf_str = format!("{}k", (v_kbps as f64 * 1.5) as u32);
                        match vcodec {
                            "h264_nvenc" => {
                                c.args([
                                    "-preset",
                                    "p4",
                                    "-rc",
                                    "vbr",
                                    "-b:v",
                                    &b_str,
                                    "-maxrate",
                                    &max_str,
                                    "-bufsize",
                                    &buf_str,
                                    "-pix_fmt",
                                    "yuv420p",
                                ]);
                            }
                            "h264_amf" => {
                                c.args([
                                    "-quality",
                                    "balanced",
                                    "-b:v",
                                    &b_str,
                                    "-maxrate",
                                    &max_str,
                                    "-bufsize",
                                    &buf_str,
                                    "-pix_fmt",
                                    "yuv420p",
                                ]);
                            }
                            "h264_qsv" => {
                                c.args([
                                    "-preset",
                                    "fast",
                                    "-b:v",
                                    &b_str,
                                    "-maxrate",
                                    &max_str,
                                    "-bufsize",
                                    &buf_str,
                                ]);
                            }
                            _ => {
                                c.args([
                                    "-preset",
                                    "veryfast",
                                    "-b:v",
                                    &b_str,
                                    "-maxrate",
                                    &max_str,
                                    "-bufsize",
                                    &buf_str,
                                ]);
                            }
                        }
                    } else {
                        match vcodec {
                            "h264_nvenc" => {
                                c.args([
                                    "-preset",
                                    "p4",
                                    "-rc",
                                    "vbr",
                                    "-cq",
                                    crf,
                                    "-b:v",
                                    "0",
                                    "-pix_fmt",
                                    "yuv420p",
                                ]);
                            }
                            "h264_amf" => {
                                c.args(["-quality", "balanced", "-pix_fmt", "yuv420p"]);
                            }
                            "h264_qsv" => {
                                c.args(["-preset", "fast", "-global_quality", crf]);
                            }
                            _ => {
                                c.args(["-preset", "veryfast", "-crf", crf]);
                            }
                        }
                    }
                    if streams > 0 {
                        let ab = format!("{audio_kbps}k");
                        c.args([
                            "-fps_mode",
                            "vfr",
                            "-c:a",
                            "aac",
                            "-b:a",
                            &ab,
                            "-movflags",
                            "+faststart",
                        ]);
                    } else {
                        c.args(["-fps_mode", "vfr", "-movflags", "+faststart"]);
                    }
                }
                c.arg("-y").arg(&file);
                c
            };

            let preferred = if keep || enc_cfg.encoder == 4 {
                "libx264"
            } else {
                encoder(&enc_cfg)
            };
            let mut output = build_export(preferred).output();
            if !keep
                && preferred != "libx264"
                && !output
                    .as_ref()
                    .is_ok_and(|o| o.status.success() && file.metadata().is_ok_and(|m| m.len() > 1000))
            {
                output = build_export("libx264").output();
            }
            let _ = fs::remove_file(path);
            if let Ok(o) = output {
                if o.status.success() && file.metadata().is_ok_and(|m| m.len() > 1000) {
                    let mut tags = std::collections::BTreeMap::new();
                    for p in &parts {
                        *tags.entry(p.app.clone()).or_insert(0i64) += p.end - p.start;
                    }
                    let app = tags
                        .into_iter()
                        .max_by_key(|(_, duration)| *duration)
                        .unwrap()
                        .0;
                    let probe = if keep { Some((duration, streams)) } else { import::probe_media(&file) };
                    success = probe.is_some();
                    if let Some((duration, streams)) = probe.filter(|_| mode != SaveMode::Export) {
                        let p = Part {
                            path: file.clone(),
                            start: parts[0].start + start,
                            end: parts[0].start + start + duration,
                            app,
                            bytes: file.metadata().map_or(0, |m| m.len()),
                            wave: if trim { Vec::new() } else { parts
                                .iter()
                                .flat_map(|p| p.wave.iter().copied())
                                .skip((start.max(0) / 40) as usize)
                                .take((duration.max(0) as usize).div_ceil(40))
                                .collect() },
                            thumb: None,
                            meta: None,
                            title: if trim {
                                Some(custom_title.clone().unwrap_or_else(|| "Rewind trim".into()))
                            } else { None },
                            imported: false,
                            streams,
                        };
                        let thumb_dst = file.with_extension("jpg");
                        if !extract_clip_thumb(&file, &thumb_dst, duration) {
                            let _ = fs::copy(parts[0].thumb_path(), &thumb_dst);
                        }
                        indexed = fs::write(p.meta_path(), serde_json::to_vec(&p).unwrap()).is_ok();
                        result = Some(p);
                    }
                } else {
                    let _ = fs::write("export.log", o.stderr);
                    let _ = fs::remove_file(&file);
                }
            }
        }
        if !success { let _ = fs::remove_file(&file); }
        let copied = success && enc_cfg.auto_copy && feedback::copy(&file);
        let mut s = shared.lock().unwrap();
        s.exporting -= 1;
        if let Some(p) = result {
            s.clips.push(p);
        }
        if success {
            s.last_saved = Some(file.clone());
            if !indexed { feedback::failed(); } else if !quick { feedback::saved(); }
            let name = file.file_name().unwrap().to_string_lossy();
            s.notice = if !indexed {
                format!("Saved · Library index failed · {name}")
            } else if copied {
                format!("Saved & copied   ·   {name}")
            } else {
                format!("Saved   ·   {name}")
            };
        } else {
            s.last_saved = None;
            feedback::failed();
            s.notice = "Clip failed · check storage and export.log".into();
        }
        touch_state();
    });
}
pub type Strip = Arc<Mutex<Vec<Arc<RenderImage>>>>;
pub fn filmstrip(clip: &Part) -> Strip {
    let frames = Strip::default();
    let target = Arc::downgrade(&frames);
    let path = clip.path.clone();
    let duration = ((clip.end - clip.start) as f64 / 1000.).max(0.2);
    thread::spawn(move || {
        if duration > 90.0 {
            // Long clips: a single pass would decode the whole file (minutes of CPU for an
            // hour-long clip, starving playback). Seek to 12 spots and grab one frame each.
            for i in 0..12 {
                let Some(dest) = target.upgrade() else {
                    return;
                };
                let at = duration * (i as f64 + 0.5) / 12.0;
                if let Ok(mut child) = tool("ffmpeg")
                    .args(["-v", "error", "-noaccurate_seek", "-ss", &format!("{at:.2}"), "-i"])
                    .arg(&path)
                    .args([
                        "-an",
                        "-sn",
                        "-frames:v",
                        "1",
                        "-vf",
                        "scale=192:108:flags=fast_bilinear,format=bgra",
                        "-f",
                        "rawvideo",
                        "pipe:1",
                    ])
                    .stdout(Stdio::piped())
                    .spawn()
                {
                    if let Some(mut pipe) = child.stdout.take()
                        && let Some(pic) = frame(&mut pipe, 192, 108)
                    {
                        dest.lock().unwrap().push(pic);
                        touch_state();
                    }
                    let _ = child.kill();
                    let _ = child.wait();
                }
            }
            return;
        }
        // Extract all 12 filmstrip thumbnails in a single fast ffmpeg pass instead of 12 spawns.
        let rate = (12.0 / duration).clamp(0.05, 30.0);
        if let Ok(mut child) = tool("ffmpeg")
            .args(["-threads", "2", "-i"])
            .arg(&path)
            .args([
                "-an",
                "-vf",
                &format!("fps={rate:.4},scale=192:108:flags=fast_bilinear,format=bgra"),
                "-frames:v",
                "12",
                "-f",
                "rawvideo",
                "pipe:1",
            ])
            .stdout(Stdio::piped())
            .spawn()
        {
            if let Some(mut pipe) = child.stdout.take() {
                while let Some(pic) = frame(&mut pipe, 192, 108) {
                    let Some(dest) = target.upgrade() else {
                        break;
                    };
                    dest.lock().unwrap().push(pic);
                    touch_state();
                }
            }
            let _ = child.kill();
            let _ = child.wait();
        }
    });
    frames
}
pub fn preview(
    s: &mut State,
    shared: Shared,
    parts: Vec<Part>,
    pos: i64,
    play: bool,
    vol: [u32; 4],
    hd: bool,
) {
    preview_speed(s, shared, parts, pos, play, vol, hd, 1.0);
}
pub fn preview_speed(
    s: &mut State,
    shared: Shared,
    mut parts: Vec<Part>,
    pos: i64,
    play: bool,
    vol: [u32; 4],
    hd: bool,
    speed: f32,
) {
    let speed = speed.clamp(0.25, 2.0);
    s.generation += 1;
    let generation = s.generation;
    let pos = if let Some(last) = parts.last() {
        pos.min((last.end - 100).max(last.start))
    } else {
        s.notice = "No recording yet".into();
        return;
    };
    parts.retain(|p| p.end > pos);
    let pos = parts.first().map_or(pos, |p| p.start.max(pos));
    s.playing = play;
    let fps = u64::from(s.cfg.fps.clamp(1, 60));
    s.pos = pos;
    if !play {
        parts.truncate(1)
    }
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(65));
        if shared.lock().unwrap().generation != generation {
            return;
        }
        let mut audio = None;
        let mut decoder = None;
        if let Some(first) = parts.first()
            && let Some(path) = list(&parts)
        {
            let mut c = tool("ffmpeg");
            input(&mut c, &path, pos - first.start);
            let (w, h) = if hd { (1280, 720) } else { (640, 360) };
            let fit = FIT.replace("640:360", &format!("{w}:{h}"));
            let vf = if play && (speed - 1.0).abs() > 0.01 {
                format!("setpts=PTS/{speed:.4},fps={fps},{fit}")
            } else {
                format!("fps={fps},{fit}")
            };
            c.args([
                "-an",
                "-vf",
                &vf,
                "-pix_fmt",
                "bgra",
                "-f",
                "rawvideo",
                "pipe:1",
            ])
            .stdout(Stdio::piped());
            if let Ok(mut child) = c.spawn() {
                let mut pipe = child.stdout.take().unwrap();
                let mut origin = None;
                let mut n = 0;
                while let Some(pic) = frame(&mut pipe, w, h) {
                    if shared.lock().unwrap().generation != generation {
                        break;
                    }
                    let preview_streams = parts.iter().map(|p| p.streams).min().unwrap_or(0);
                    if origin.is_none()
                        && play
                        && vol != [0; 4]
                        && let Some(mut audio_graph) = mix(vol, preview_streams)
                    {
                        if (speed - 1.0).abs() > 0.01 {
                            if speed < 0.5 {
                                audio_graph += &format!(",atempo=0.5,atempo={:.4}", speed / 0.5);
                            } else {
                                audio_graph += &format!(",atempo={speed:.4}");
                            }
                        }
                        let mut d = tool("ffmpeg");
                        input(&mut d, &path, pos - first.start);
                        d.args([
                            "-filter_complex",
                            &format!("{audio_graph}[out]"),
                            "-map",
                            "[out]",
                            "-f",
                            "s16le",
                            "-ar",
                            "48000",
                            "-ac",
                            "2",
                            "pipe:1",
                        ])
                        .stdout(Stdio::piped());
                        if let Ok(mut child) = d.spawn() {
                            let mut a = tool("ffplay");
                            a.args([
                                "-nodisp",
                                "-autoexit",
                                "-f",
                                "s16le",
                                "-ar",
                                "48000",
                                "-ch_layout",
                                "stereo",
                                "-probesize",
                                "32",
                                "-analyzeduration",
                                "0",
                                "pipe:0",
                            ])
                            .stdin(child.stdout.take().unwrap());
                            audio = a.spawn().ok();
                            decoder = Some(child);
                        }
                    }
                    let target = *origin.get_or_insert_with(Instant::now)
                        + Duration::from_micros(n * 1_000_000 / fps);
                    thread::sleep(target.saturating_duration_since(Instant::now()));
                    let mut s = shared.lock().unwrap();
                    if s.generation != generation {
                        break;
                    }
                    s.preview = Some(pic);
                    touch_state();
                    let mut t = ((n as f64 * 1000.0 * speed as f64) / fps as f64).round() as i64
                        + (pos - first.start).max(0);
                    for p in &parts {
                        if t < p.end - p.start {
                            s.pos = p.start + t;
                            break;
                        }
                        t -= p.end - p.start;
                    }
                    n += 1;
                    if !play {
                        break;
                    }
                }
                let _ = child.kill();
                let _ = child.wait();
            }
            if let Some(mut a) = audio {
                let _ = a.kill();
                let _ = a.wait();
            }
            if let Some(mut d) = decoder {
                let _ = d.kill();
                let _ = d.wait();
            }
            let _ = fs::remove_file(path);
        }
        let mut s = shared.lock().unwrap();
        if s.generation == generation {
            s.playing = false;
            touch_state();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mix_handles_variable_stream_counts() {
        assert!(mix([100, 100, 100, 100], 0).is_none());
        let one = mix([80, 0, 0, 0], 1).unwrap();
        assert!(one.contains("[0:a:0]volume=0.8000"));
        assert!(!one.contains("amix"));
        let two = mix([100, 50, 0, 0], 2).unwrap();
        assert!(two.contains("amix=inputs=2"));
        let four = mix([100, 100, 100, 100], 4).unwrap();
        assert!(four.contains("amix=inputs=4"));
    }
    #[test]
    fn storage_saver_preserves_cadence() {
        for fps in [30, 60, 120] {
            for enc in &ENCODERS[1..] {
                let cfg = Config {
                    eco: true,
                    fps,
                    ..Config::default()
                };
                let cmd = capture(&cfg, enc, 42, false);
                let args = cmd
                    .get_args()
                    .map(|a| a.to_string_lossy())
                    .collect::<Vec<_>>()
                    .join(" ");
                assert!(!args.contains("mpdecimate"));
                assert!(args.contains(&format!("[0:v]fps={fps},")));
                assert!(args.contains("-fps_mode cfr"));
            }
        }
    }
    #[test]
    fn pipeline() {
        let dir = std::env::current_dir()
            .unwrap()
            .join("target")
            .join(format!("fixture{}", now()));
        fs::create_dir_all(&dir).unwrap();
        std::env::set_current_dir(&dir).unwrap();
        fs::create_dir("Clips").unwrap();
        let cfg = Config {
            folder: dir.clone(),
            height: 360,
            fps: 30,
            ..Default::default()
        };
        let cmd = capture(&cfg, "libx264", 123, false);
        let args: Vec<_> = cmd
            .get_args()
            .map(|v| v.to_string_lossy().to_string())
            .collect();
        let mut c = tool("ffmpeg");
        c.args([
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=640x360:rate=30:duration=6",
            "-f",
            "lavfi",
            "-i",
            "aevalsrc=sin(440*t)|0|sin(880*t)|0|0|0|0|0:s=48000:d=6",
        ])
        .args(&args[args.iter().position(|a| a == "-filter_complex").unwrap()..])
        .stdout(Stdio::null());
        let o = c.output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let mut parts = vec![];
        for line in fs::read_to_string("current.csv").unwrap().lines() {
            let v: Vec<_> = line.split(',').collect();
            parts.push(Part {
                start: (v[1].parse::<f64>().unwrap() * 1000.) as _,
                end: (v[2].parse::<f64>().unwrap() * 1000.) as _,
                path: v[0].into(),
                app: "test".into(),
                bytes: 500,
                wave: vec![32; 50],
                thumb: None,
                meta: None,
                title: None,
                imported: false,
                streams: 4,
            });
        }
        assert!(parts.len() >= 3);
        let shared = Arc::new(Mutex::new(State::default()));
        still(shared.clone(), parts[0].clone(), 500);
        for _ in 0..100 {
            if !shared.lock().unwrap().notice.is_empty() {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        assert!(shared.lock().unwrap().notice.contains(".png"));
        for (keep, aspect) in [(true, 0), (false, 0), (false, 1), (false, 2)] {
            // A hotkey must ignore crop settings left by the editor.
            shared.lock().unwrap().aspect = if !keep && aspect == 0 { 2 } else { aspect };
            export(
                &mut shared.lock().unwrap(),
                shared.clone(),
                parts.clone(),
                500,
                5100,
                if aspect == 2 {
                    None
                } else {
                    Some((1500, 2400))
                },
                [100, 0, 80, 100],
                if keep { SaveMode::Raw } else if aspect == 0 {
                    SaveMode::QuickMp4
                } else { SaveMode::Export },
            );
            while shared.lock().unwrap().exporting > 0 {
                thread::sleep(Duration::from_millis(50));
            }
            assert!(
                shared.lock().unwrap().notice.starts_with("Saved"),
                "{:?}",
                fs::read_to_string("export.log")
            );
            if !keep && aspect == 0 {
                let clips = scan_clips(Path::new("Clips"));
                assert_eq!(clips.len(), 2);
                assert!(clips.iter().any(|p| p.streams == 1 && p.path.ends_with(shared.lock().unwrap().last_saved.as_ref().unwrap())));
            }
            if !keep {
                let path = fs::read_dir("Clips")
                    .unwrap()
                    .flatten()
                    .map(|f| f.path())
                    .filter(|p| p.extension().is_some_and(|x| x == "mp4"))
                    .max()
                    .unwrap();
                let out = tool("ffprobe")
                    .args([
                        "-select_streams",
                        "v:0",
                        "-show_entries",
                        "stream=width,height",
                        "-of",
                        "csv=p=0",
                    ])
                    .arg(path)
                    .output()
                    .unwrap();
                assert_eq!(
                    String::from_utf8_lossy(&out.stdout).trim(),
                    ["640,360", "202,360", "360,360"][aspect]
                );
            }
        }
        preview(
            &mut shared.lock().unwrap(),
            shared.clone(),
            parts.clone(),
            2700,
            false,
            [100; 4],
            true,
        );
        for _ in 0..50 {
            if shared.lock().unwrap().preview.is_some() {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        assert!(shared.lock().unwrap().preview.is_some());
        export(&mut shared.lock().unwrap(), shared.clone(), parts.clone(), 500, 5100,
            Some((1500, 2400)), [100; 4], SaveMode::Trim);
        while shared.lock().unwrap().exporting > 0 {
            thread::sleep(Duration::from_millis(50));
        }
        let mut s = shared.lock().unwrap();
        let saved = s.clips.last().unwrap();
        assert_eq!(saved.start, 500);
        assert!((saved.end - saved.start - 3700).abs() < 150);
        assert!(parts.iter().all(|p| p.path.exists()));
        s.total_bytes = parts.iter().map(|p| p.bytes).sum();
        s.parts = parts;
        prune(&mut s, 100000000);
        assert!(s.parts.is_empty());
        // Editor MP4 exports stay separate. Saved clips and the trimmed copy survive pruning.
        assert_eq!(scan(Path::new("Clips")).len(), 3);
        assert_eq!(s.clips.len(), 3);
    }
}

#[test]
#[ignore]
fn desktop_test() {
    let dir = std::env::current_dir()
        .unwrap()
        .join("target")
        .join(format!("live{}", now()));
    fs::create_dir_all(&dir).unwrap();
    let cfg = Config {
        folder: dir.clone(),
        ..Default::default()
    };
    let enc = encoder(&cfg);
    println!("using {enc}");
    let mut c = capture(&cfg, enc, 123, false);
    c.stdout(Stdio::null())
        .stderr(fs::File::create(dir.join("log")).unwrap());
    let mut child = c.spawn().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    platform::audio(
        child.stdin.take().unwrap(),
        platform::AudioConfig::from_cfg(&cfg),
        Arc::new(Mutex::new(State::default())),
        stop.clone(),
    );
    thread::sleep(Duration::from_secs(9));
    stop.store(true, Ordering::Relaxed);
    let _ = child.kill();
    let _ = child.wait();
    let result = fs::read_to_string(dir.join("current.csv"));
    println!("{result:?} {:?}", fs::read_to_string(dir.join("log")));
    for f in fs::read_dir(&dir).unwrap().flatten() {
        if f.path().extension().is_some_and(|x| x == "mkv") {
            let _ = fs::remove_file(f.path());
        }
    }
    assert!(result.is_ok());
}
