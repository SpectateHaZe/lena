//! Memory-bounded thumbnail images.
//!
//! GPUI's `img(path)` decodes during layout and caches every image (RAM plus a GPU
//! atlas copy) for the life of the app. The Library builds a card for every clip, so
//! a big imported library decoded every full-size thumbnail at once and memory grew
//! into the gigabytes. Thumbnails drawn with [`thumb`] instead:
//! - only load while on screen (or about to scroll into view),
//! - decode on background threads at card size,
//! - are freed with `drop_image` once off screen for a while.

use gpui::{
    App, Bounds, ContentMask, Corners, IntoElement, Pixels, RenderImage, Styled, Window, canvas,
    point, px, size,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::thread;
use std::time::{Duration, Instant};

/// Decoded size; cards are at most ~480 px wide, timeline tiles much smaller.
const MAX_W: u32 = 480;
const MAX_H: u32 = 270;
/// Thumbnails kept decoded before off-screen ones are evicted (~0.5 MB each).
const KEEP: usize = 160;
/// An off-screen thumbnail must be unused this long before it can be evicted.
const GRACE: Duration = Duration::from_secs(4);
const MAX_INFLIGHT: usize = 4;
/// Load thumbnails this far outside the visible area so scrolling stays smooth.
const MARGIN: f32 = 600.;

#[derive(Clone, Copy)]
pub enum Fit {
    Cover,
    Contain,
}

struct Entry {
    img: Option<Arc<RenderImage>>,
    last_used: Instant,
    loading: bool,
    failed_at: Option<Instant>,
}

static CACHE: LazyLock<Mutex<HashMap<PathBuf, Entry>>> = LazyLock::new(Default::default);
static INFLIGHT: AtomicUsize = AtomicUsize::new(0);

fn decode(path: &Path) -> Option<Arc<RenderImage>> {
    let img = image::open(path).ok()?;
    let img = if img.width() > MAX_W || img.height() > MAX_H {
        img.thumbnail(MAX_W, MAX_H)
    } else {
        img
    };
    let mut buf = img.to_rgba8();
    // RenderImage expects BGRA.
    for px in buf.pixels_mut() {
        px.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buf)])))
}

/// Get a decoded thumbnail if ready; otherwise start loading it (bounded concurrency).
fn request(path: &Path) -> Option<Arc<RenderImage>> {
    let mut cache = CACHE.lock().unwrap();
    let now = Instant::now();
    if let Some(e) = cache.get_mut(path) {
        e.last_used = now;
        if let Some(img) = &e.img {
            return Some(img.clone());
        }
        if e.loading || e.failed_at.is_some_and(|t| t.elapsed() < Duration::from_secs(5)) {
            return None;
        }
    }
    if INFLIGHT.load(Ordering::Relaxed) >= MAX_INFLIGHT {
        return None; // retried on a later frame (each finished decode re-renders)
    }
    INFLIGHT.fetch_add(1, Ordering::Relaxed);
    cache.insert(
        path.to_path_buf(),
        Entry {
            img: None,
            last_used: now,
            loading: true,
            failed_at: None,
        },
    );
    let path = path.to_path_buf();
    thread::spawn(move || {
        let img = decode(&path);
        {
            let mut cache = CACHE.lock().unwrap();
            if let Some(e) = cache.get_mut(&path) {
                e.loading = false;
                e.failed_at = img.is_none().then(Instant::now);
                e.img = img;
            }
        }
        INFLIGHT.fetch_sub(1, Ordering::Relaxed);
        crate::touch_state();
    });
    None
}

fn fit_bounds(bounds: Bounds<Pixels>, img: &RenderImage, fit: Fit) -> Bounds<Pixels> {
    let s = img.size(0);
    let (iw, ih) = (s.width.0 as f32, s.height.0 as f32);
    let (bw, bh) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    if iw <= 0. || ih <= 0. || bw <= 0. || bh <= 0. {
        return bounds;
    }
    let scale = match fit {
        Fit::Cover => (bw / iw).max(bh / ih),
        Fit::Contain => (bw / iw).min(bh / ih),
    };
    let (w, h) = (iw * scale, ih * scale);
    Bounds::new(
        bounds.origin + point(px((bw - w) / 2.), px((bh - h) / 2.)),
        size(px(w), px(h)),
    )
}

/// A thumbnail that fills its parent and only holds memory while near the viewport.
pub fn thumb(path: PathBuf, fit: Fit, radius: f32) -> impl IntoElement + Styled {
    canvas(
        move |bounds: Bounds<Pixels>, window: &mut Window, _: &mut App| {
            let mask = window.content_mask().bounds;
            let m = px(MARGIN);
            let near = bounds.bottom() > mask.top() - m
                && bounds.top() < mask.bottom() + m
                && bounds.right() > mask.left() - m
                && bounds.left() < mask.right() + m;
            if near { request(&path) } else { None }
        },
        move |bounds, img, window: &mut Window, _: &mut App| {
            let Some(img) = img else { return };
            let target = fit_bounds(bounds, &img, fit);
            window.with_content_mask(Some(ContentMask { bounds }), |window| {
                let _ = window.paint_image(target, Corners::all(px(radius)), img, 0, false);
            });
        },
    )
    .size_full()
}

/// Free thumbnails that have been off screen for a while once over budget.
/// Call once per frame from the root view's render.
pub fn sweep(window: &mut Window) {
    let evicted: Vec<Arc<RenderImage>> = {
        let mut cache = CACHE.lock().unwrap();
        if cache.len() <= KEEP {
            return;
        }
        let mut old: Vec<(PathBuf, Instant)> = cache
            .iter()
            .filter(|(_, e)| !e.loading && e.last_used.elapsed() > GRACE)
            .map(|(p, e)| (p.clone(), e.last_used))
            .collect();
        old.sort_by_key(|(_, t)| *t);
        let excess = cache.len() - KEEP;
        old.into_iter()
            .take(excess)
            .filter_map(|(p, _)| cache.remove(&p).and_then(|e| e.img))
            .collect()
    };
    for img in evicted {
        let _ = window.drop_image(img);
    }
}

/// Forget a thumbnail (e.g. after it was regenerated on disk).
#[allow(dead_code)]
pub fn invalidate(path: &Path) {
    CACHE.lock().unwrap().remove(path);
}
