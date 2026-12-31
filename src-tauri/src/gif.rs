//! 把录像转成 GIF。只写每一帧里变了的部分：录屏大多数时候画面不动，这样文件小、颜色也够用。
use ::gif::{DisposalMethod, Encoder, Frame, Repeat};
use objc2::rc::{autoreleasepool, Retained};
use objc2_av_foundation::{AVAssetImageGenerator, AVURLAsset};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_core_graphics::{kCGColorSpaceSRGB, CGBitmapContextCreate, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo};
use objc2_core_media::CMTime;
use objc2_foundation::{NSString, NSURL};
use std::path::Path;

/// 长边最多这么多像素
const LONG: f64 = 960.0;
/// 每帧停留的百分之一秒数，即每秒 10 帧
const STEP: u16 = 10;
/// 颜色差得比这还小就当没变：录像压缩会让不动的画面也有细微抖动
const SAME: u8 = 10;
/// 一次同时处理几帧
const BATCH: usize = 4;

/// 画面里变了的部分
struct Patch { x: u16, y: u16, w: u16, h: u16, rgba: Vec<u8>, delay: u16 }

/// 和已经显示的画面比，取出变了的部分，没变的点设成透明；同时更新 shown。完全没变时为空。
fn changed(shown: &mut [u8], now: &[u8], width: usize) -> Option<Patch> {
    let differs = |a: &[u8], b: &[u8]| (0..3).any(|i| a[i].abs_diff(b[i]) > SAME);
    let (mut left, mut right, mut top, mut bottom) = (usize::MAX, 0, usize::MAX, 0);
    for (y, (a, b)) in shown.chunks_exact(width * 4).zip(now.chunks_exact(width * 4)).enumerate() {
        if a == b { continue; }
        for (x, (p, q)) in a.chunks_exact(4).zip(b.chunks_exact(4)).enumerate() {
            if differs(p, q) { (left, right, top, bottom) = (left.min(x), right.max(x), top.min(y), bottom.max(y)); }
        }
    }
    if left == usize::MAX { return None; }
    let (w, h) = (right - left + 1, bottom - top + 1);
    let mut rgba = vec![0; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let (from, to) = (((top + y) * width + left + x) * 4, (y * w + x) * 4);
            if !differs(&shown[from..from + 4], &now[from..from + 4]) { continue; }
            rgba[to..to + 3].copy_from_slice(&now[from..from + 3]);
            rgba[to + 3] = 255;
            shown[from..from + 4].copy_from_slice(&now[from..from + 4]);
        }
    }
    Some(Patch { x: left as u16, y: top as u16, w: w as u16, h: h as u16, rgba, delay: STEP })
}

/// 减到 256 色并压缩，几帧同时做
fn pack(batch: Vec<Patch>) -> Vec<Frame<'static>> {
    std::thread::scope(|s| {
        let jobs: Vec<_> = batch.into_iter().map(|mut p| s.spawn(move || {
            let mut frame = Frame::from_rgba_speed(p.w, p.h, &mut p.rgba, 8);
            (frame.left, frame.top, frame.delay, frame.dispose) = (p.x, p.y, p.delay, DisposalMethod::Keep);
            frame.make_lzw_pre_encoded();
            frame
        })).collect();
        jobs.into_iter().filter_map(|j| j.join().ok()).collect()
    })
}

fn pixels(image: &CGImage, w: usize, h: usize) -> Option<Vec<u8>> {
    let mut data = vec![0u8; w * h * 4];
    unsafe {
        let space = CGColorSpace::with_name(Some(kCGColorSpaceSRGB))?;
        let context = CGBitmapContextCreate(data.as_mut_ptr().cast(), w, h, 8, w * 4, Some(&space), CGImageAlphaInfo::NoneSkipLast.0)?;
        CGContext::draw_image(Some(&context), CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w as f64, h as f64)), Some(image));
    }
    for p in data.chunks_exact_mut(4) { p[3] = 255; } // 系统留着没写的那一格，否则整行比较总是不同
    Some(data)
}

/// 转好写到 to。seconds 为录像的长度；step 报进度（0 到 100）。出错时不留下半个文件。
pub fn convert(from: &str, to: &Path, seconds: f64, mut step: impl FnMut(u32)) -> Result<(), String> {
    let part = std::env::temp_dir().join(format!("shunshou-{}.gif", std::process::id()));
    let done = write(from, &part, seconds, &mut step).and_then(|()| {
        std::fs::copy(&part, to).map(|_| ()).map_err(|e| { let _ = std::fs::remove_file(to); if e.kind() == std::io::ErrorKind::StorageFull { "磁盘空间不足".into() } else { format!("无法保存：{e}") } })
    });
    let _ = std::fs::remove_file(&part);
    done
}

fn write(from: &str, part: &Path, seconds: f64, step: &mut impl FnMut(u32)) -> Result<(), String> {
    let source: Retained<AVAssetImageGenerator> = unsafe {
        let asset = AVURLAsset::URLAssetWithURL_options(&NSURL::fileURLWithPath(&NSString::from_str(from)), None);
        let g = AVAssetImageGenerator::assetImageGeneratorWithAsset(&asset);
        g.setMaximumSize(CGSize::new(LONG, LONG));
        g.setAppliesPreferredTrackTransform(true);
        g.setRequestedTimeToleranceBefore(CMTime::new(0, 1));
        g.setRequestedTimeToleranceAfter(CMTime::new(0, 1));
        g
    };
    #[allow(deprecated)]
    let image = |n: usize| unsafe { source.copyCGImageAtTime_actualTime_error(CMTime::new(n as i64 * STEP as i64, 100), std::ptr::null_mut()) };
    let count = ((seconds * 100.0 / STEP as f64).ceil() as usize).max(1);
    let first = image(0).map_err(|e| format!("录像打不开：{}", e.localizedDescription()))?;
    let (w, h) = (CGImage::width(Some(&first)), CGImage::height(Some(&first)));
    let fail = |e: ::gif::EncodingError| format!("无法生成 GIF：{e}");
    let file = std::io::BufWriter::new(std::fs::File::create(part).map_err(|e| e.to_string())?);
    let mut out = Encoder::new(file, w as u16, h as u16, &[]).map_err(fail)?;
    out.set_repeat(Repeat::Infinite).map_err(fail)?;

    let mut shown = pixels(&first, w, h).ok_or("录像读不出画面")?;
    let mut wait = vec![Patch { x: 0, y: 0, w: w as u16, h: h as u16, rgba: shown.clone(), delay: STEP }];
    for n in 1..count {
        let next = autoreleasepool(|_| image(n).ok().and_then(|i| pixels(&i, w, h))); // 个别帧读不出来就当没变
        match next.and_then(|now| changed(&mut shown, &now, w)) {
            Some(patch) => {
                // 最后一帧还可能延长，所以留着，等下一批
                if wait.len() > BATCH { let last = wait.pop().unwrap(); for f in pack(std::mem::replace(&mut wait, vec![last])) { out.write_lzw_pre_encoded_frame(&f).map_err(fail)?; } }
                wait.push(patch);
            }
            None => { let last = wait.last_mut().unwrap(); last.delay = last.delay.saturating_add(STEP); }
        }
        step((n * 100 / count) as u32);
    }
    for f in pack(wait) { out.write_lzw_pre_encoded_frame(&f).map_err(fail)?; }
    out.into_inner().map_err(|e| e.to_string())?.into_inner().map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(data: &mut [u8], w: usize, x: usize, y: usize, v: u8) { data[(y * w + x) * 4..][..3].fill(v); }

    #[test]
    fn keeps_only_what_changed() {
        let w = 8;
        let mut shown = vec![255; w * 6 * 4];
        assert!(changed(&mut shown.clone(), &shown, w).is_none());
        let mut now = shown.clone();
        at(&mut now, w, 2, 1, 250); // 压缩带来的抖动
        assert!(changed(&mut shown, &now, w).is_none());
        at(&mut now, w, 3, 2, 0);
        at(&mut now, w, 5, 4, 0);
        let p = changed(&mut shown, &now, w).unwrap();
        assert_eq!((p.x, p.y, p.w, p.h), (3, 2, 3, 3));
        assert_eq!(p.rgba.chunks_exact(4).filter(|c| c[3] == 255).count(), 2); // 中间没变的是透明的
        assert!(changed(&mut shown, &now, w).is_none());
    }
    #[test]
    fn slow_drift_is_not_lost() {
        let mut shown = vec![0; 4 * 4];
        let hits = (1..=30u8).filter(|v| changed(&mut shown, &[*v; 16], 4).is_some()).count();
        assert_eq!(hits, 2); // 每次只差 1，攒够了也会更新
    }
}
