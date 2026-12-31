//! 录屏引擎（macOS）：ScreenCaptureKit 取画面，AVAssetWriter 写文件。
//! 不用系统的 screencapture：它会把整个屏幕压暗又没有停止入口，而且是另一个进程，本应用意外退出后会一直录下去。
//! 在自己进程里录，还能避开自己的窗口、暂停、限定帧率。
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, sel, AnyThread, DefinedClass};
use objc2_av_foundation::*;
use objc2_core_foundation::{CFRetained, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{kCGColorSpaceSRGB, CGBitmapContextCreate, CGColorSpace, CGContext, CGImage, CGImageAlphaInfo, CGImageByteOrderInfo};
use objc2_core_media::{CMClock, CMSampleBuffer, CMTime};
use objc2_core_video::{kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange, CVPixelBuffer};
use objc2_foundation::{ns_string, NSActivityOptions, NSArray, NSDictionary, NSError, NSNumber, NSProcessInfo, NSString, NSURL};
use objc2_screen_capture_kit::*;
use std::sync::mpsc::channel;
use std::sync::Mutex;
use std::time::Duration;

pub struct Options {
    /// 全局坐标，左上角原点，单位是点
    pub rect: [i32; 4],
    /// 一个点对应几个像素
    pub scale: f64,
    pub fps: u32,
    pub cursor: bool,
    pub path: String,
}

/// 系统对象可以跨线程使用，但绑定没有标注，这里补上。
struct Carry<T>(T);
unsafe impl<T> Send for Carry<T> {}
unsafe impl<T> Sync for Carry<T> {}

const SCALE: i32 = 60_000; // 成片的时间刻度，一秒分成多少份
fn ticks(ns: i64) -> i64 { ns * 3 / 50_000 }
fn text(e: &NSError) -> String { e.localizedDescription().to_string() }

/// 当前时间，和画面自带的时间是同一个时钟。单位都是纳秒。
pub fn now() -> i64 { unsafe { ns(CMClock::host_time_clock().time()) } }
fn ns(t: CMTime) -> i64 { if t.timescale <= 0 { 0 } else { (t.value as i128 * 1_000_000_000 / t.timescale as i128) as i64 } }

/// 成片的时间轴：从第一帧算起，扣掉暂停。
#[derive(Default)]
struct Timeline { first: Option<i64>, paused: Option<i64>, lost: i64 }
impl Timeline {
    fn at(&self, time: i64) -> i64 { self.first.map_or(0, |f| (self.paused.unwrap_or(time).min(time) - f - self.lost).max(0)) }
    fn pause(&mut self, time: i64) { self.paused.get_or_insert(time); }
    fn resume(&mut self, time: i64) { if let Some(p) = self.paused.take() { if self.first.is_some() { self.lost += time - p; } } }
}

/// 把画面写成文件。不涉及屏幕，可以单独测试。
struct Writer {
    writer: Retained<AVAssetWriter>,
    input: Retained<AVAssetWriterInput>,
    adaptor: Retained<AVAssetWriterInputPixelBufferAdaptor>,
    time: Timeline,
    /// 屏幕没有变化时系统不给新画面，所以留着最后一帧，收尾和继续时补上
    last: Option<CFRetained<CVPixelBuffer>>,
    written: i64,
    fps: u32,
    done: bool,
    /// 写不进去了，多半是磁盘满了
    broken: bool,
}
impl Writer {
    fn new(path: &str, width: usize, height: usize, fps: u32) -> Result<Self, String> {
        unsafe {
            let url = NSURL::fileURLWithPath(&NSString::from_str(path));
            let writer = AVAssetWriter::assetWriterWithURL_fileType_error(&url, AVFileTypeQuickTimeMovie.unwrap()).map_err(|e| text(&e))?;
            // H.264 在哪都能播，但画面太大时编不了，改用 HEVC
            let codec = if width > 4096 || height > 2304 { AVVideoCodecTypeHEVC } else { AVVideoCodecTypeH264 }.unwrap();
            let rate = ((width * height) as f64 * f64::from(fps) * 0.08).clamp(1.5e6, 40e6);
            let number = |v: f64| Retained::into_super(Retained::into_super(Retained::into_super(NSNumber::new_f64(v))));
            let detail = NSDictionary::<NSString, AnyObject>::from_retained_objects(
                &[AVVideoAverageBitRateKey.unwrap(), AVVideoExpectedSourceFrameRateKey.unwrap(), AVVideoMaxKeyFrameIntervalDurationKey.unwrap()],
                &[number(rate), number(fps.into()), number(4.0)]);
            let settings = NSDictionary::<NSString, AnyObject>::from_slices(
                &[AVVideoCodecKey.unwrap(), AVVideoWidthKey.unwrap(), AVVideoHeightKey.unwrap(), AVVideoCompressionPropertiesKey.unwrap()],
                &[codec.as_ref(), &*number(width as f64), &*number(height as f64), detail.as_ref()]);
            let input = AVAssetWriterInput::assetWriterInputWithMediaType_outputSettings(AVMediaTypeVideo.unwrap(), Some(&settings));
            input.setExpectsMediaDataInRealTime(true);
            input.setMediaTimeScale(SCALE);
            let adaptor = AVAssetWriterInputPixelBufferAdaptor::assetWriterInputPixelBufferAdaptorWithAssetWriterInput_sourcePixelBufferAttributes(&input, None);
            // 每隔几秒落盘一次索引：即使程序被强制结束，已录的部分也能播放
            writer.setMovieFragmentInterval(CMTime::new(4, 1));
            writer.addInput(&input);
            if !writer.startWriting() { return Err(writer.error().map_or("无法写入文件".into(), |e| text(&e))); }
            writer.startSessionAtSourceTime(CMTime::new(0, SCALE));
            Ok(Self { writer, input, adaptor, time: Timeline::default(), last: None, written: -1, fps, done: false, broken: false })
        }
    }

    fn put(&mut self, at: i64) {
        let Some(frame) = &self.last else { return };
        let tick = ticks(at).max(self.written + 1);
        unsafe {
            if self.input.isReadyForMoreMediaData() && self.adaptor.appendPixelBuffer_withPresentationTime(frame, CMTime::new(tick, SCALE)) { self.written = tick; }
            else if self.writer.status() == AVAssetWriterStatus::Failed { self.broken = true; }
        }
    }
    fn frame(&mut self, frame: CFRetained<CVPixelBuffer>, time: i64) {
        if self.done { return; }
        self.last = Some(frame);
        if self.time.paused.is_some() { return; }
        self.time.first.get_or_insert(time);
        self.put(self.time.at(time));
    }
    fn resume(&mut self, time: i64) {
        self.time.resume(time);
        // 暂停期间画面可能变过，先补上现在的样子
        if self.time.first.is_some() { self.put(self.time.at(time)); }
    }

    /// 返回成片长度（秒）。
    fn finish(&mut self, time: i64) -> Result<f64, String> {
        self.done = true;
        if unsafe { self.writer.status() } != AVAssetWriterStatus::Writing { self.last = None; return Err(unsafe { self.writer.error() }.map_or("保存失败".into(), |e| text(&e))); }
        let end = ticks(self.time.at(time)).max(self.written + 1);
        if self.written < 0 { self.cancel(); return Err("没有录到画面".into()); }
        let step = i64::from(SCALE) / i64::from(self.fps);
        if end - self.written > step {
            for _ in 0..50 { if unsafe { self.input.isReadyForMoreMediaData() } { break; } std::thread::sleep(Duration::from_millis(10)); }
            self.put((end - step) * 50_000 / 3);
        }
        self.last = None;
        let (tx, rx) = channel();
        unsafe {
            self.input.markAsFinished();
            self.writer.endSessionAtSourceTime(CMTime::new(end, SCALE));
            self.writer.finishWritingWithCompletionHandler(&RcBlock::new(move || { let _ = tx.send(()); }));
        }
        rx.recv_timeout(Duration::from_secs(20)).map_err(|_| "保存超时")?;
        if unsafe { self.writer.status() } != AVAssetWriterStatus::Completed {
            return Err(unsafe { self.writer.error() }.map_or("保存失败".into(), |e| text(&e)));
        }
        Ok(end as f64 / f64::from(SCALE))
    }
    /// 不要了，连同文件一起删掉。
    fn cancel(&mut self) {
        self.done = true;
        self.last = None;
        unsafe { if self.writer.status() == AVAssetWriterStatus::Writing { self.writer.cancelWriting(); } }
    }
}

struct Ivars { writer: Mutex<Writer>, ended: Box<dyn Fn() + Send + Sync> }

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "ProToolRecordSink"]
    #[ivars = Ivars]
    struct Sink;

    unsafe impl NSObjectProtocol for Sink {}
    unsafe impl SCStreamOutput for Sink {
        #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
        fn output(&self, _stream: &SCStream, sample: &CMSampleBuffer, kind: SCStreamOutputType) {
            if kind != SCStreamOutputType::Screen || !complete(sample) { return; }
            let (image, time) = unsafe { (sample.image_buffer(), ns(sample.presentation_time_stamp())) };
            let Some(image) = image else { return };
            let broken = { let mut w = self.ivars().writer.lock().unwrap(); w.frame(image, time); w.broken && !w.done };
            if broken { (self.ivars().ended)(); } // 写不下去就马上停，已录的部分还能保住
        }
    }
    unsafe impl SCStreamDelegate for Sink {
        /// 用户从系统菜单停止共享、拔掉显示器等。已录的部分照常保存。
        #[unsafe(method(stream:didStopWithError:))]
        fn stopped(&self, _stream: &SCStream, error: &NSError) {
            eprintln!("录屏被系统结束：{}", text(error));
            (self.ivars().ended)();
        }
    }
);

/// 只要内容完整的帧；没有变化时系统也会发空帧。
fn complete(sample: &CMSampleBuffer) -> bool {
    unsafe {
        let Some(list) = sample.sample_attachments_array(false) else { return false };
        let list: &NSArray<NSDictionary<NSString, AnyObject>> = &*CFRetained::as_ptr(&list).as_ptr().cast();
        let Some(status) = list.firstObject().and_then(|d| d.objectForKey(SCStreamFrameInfoStatus)) else { return false };
        status.downcast_ref::<NSNumber>().is_some_and(|n| n.as_isize() == SCFrameStatus::Complete.0)
    }
}

pub struct Recording {
    stream: Carry<Retained<SCStream>>,
    sink: Carry<Retained<Sink>>,
    /// 录制时不让屏幕休眠
    awake: Carry<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
    path: String,
}

/// 等系统回调；不能在主线程调用。
fn wait<T: 'static>(what: &str, seconds: u64, call: impl FnOnce(std::sync::mpsc::Sender<Result<Carry<T>, String>>)) -> Result<T, String> {
    let (tx, rx) = channel();
    call(tx);
    rx.recv_timeout(Duration::from_secs(seconds)).map_err(|_| format!("{what}没有响应，请再试一次"))?.map(|c| c.0)
}
fn done(tx: std::sync::mpsc::Sender<Result<Carry<()>, String>>) -> RcBlock<dyn Fn(*mut NSError)> {
    RcBlock::new(move |e: *mut NSError| { let _ = tx.send(unsafe { e.as_ref() }.map_or(Ok(Carry(())), |e| Err(text(e)))); })
}

/// 屏幕上的内容，不含本应用的窗口：选区、控制条都不进画面。贴图是用户要展示的，照常留着。
fn screen_at(x: f64, y: f64) -> Result<(Retained<SCDisplay>, Retained<SCContentFilter>), String> {
    let content = wait::<Retained<SCShareableContent>>("系统录屏服务", 10, |tx| unsafe {
        SCShareableContent::getShareableContentExcludingDesktopWindows_onScreenWindowsOnly_completionHandler(false, false, &RcBlock::new(move |content: *mut SCShareableContent, e: *mut NSError| {
            let _ = tx.send(Retained::retain(content).map(Carry).ok_or_else(|| e.as_ref().map_or("读取屏幕失败".into(), text)));
        }));
    })?;
    unsafe {
        let display = content.displays().iter().find(|d| {
            let f = d.frame();
            x >= f.origin.x && x < f.origin.x + f.size.width && y >= f.origin.y && y < f.origin.y + f.size.height
        }).ok_or("找不到这块屏幕")?;
        let me = std::process::id() as i32;
        let mine: Vec<_> = content.applications().iter().filter(|a| a.processID() == me).collect();
        let pins: Vec<_> = content.windows().iter().filter(|w| w.owningApplication().is_some_and(|a| a.processID() == me) && w.title().is_some_and(|t| t.to_string() == "贴图")).collect();
        let filter = SCContentFilter::initWithDisplay_excludingApplications_exceptingWindows(SCContentFilter::alloc(), &display,
            &NSArray::from_retained_slice(&mine), &NSArray::from_retained_slice(&pins));
        Ok((display, filter))
    }
}

/// 把一块屏幕定格成图片：前 8 个字节是宽和高，后面是 RGBA 像素。不能在主线程调用。
pub fn freeze([x, y, w, h]: [f64; 4], scale: f64) -> Result<Vec<u8>, String> {
    let (_, filter) = screen_at(x + w / 2.0, y + h / 2.0)?;
    let image = wait::<CFRetained<CGImage>>("系统截图服务", 5, |tx| unsafe {
        let config = SCStreamConfiguration::new();
        config.setWidth((w * scale).round() as usize);
        config.setHeight((h * scale).round() as usize);
        config.setShowsCursor(false);
        SCScreenshotManager::captureImageWithFilter_configuration_completionHandler(&filter, &config, Some(&RcBlock::new(move |image: *mut CGImage, e: *mut NSError| {
            let _ = tx.send(std::ptr::NonNull::new(image).map(|i| Carry(CFRetained::retain(i))).ok_or_else(|| e.as_ref().map_or("没有取到画面".into(), text)));
        })));
    })?;
    pixels(&image).ok_or_else(|| "画面无法读取".into())
}
fn pixels(image: &CGImage) -> Option<Vec<u8>> {
    let (w, h) = (CGImage::width(Some(image)), CGImage::height(Some(image)));
    if w == 0 || h == 0 { return None; }
    let mut out = vec![0u8; 8 + w * h * 4];
    out[..4].copy_from_slice(&(w as u32).to_le_bytes());
    out[4..8].copy_from_slice(&(h as u32).to_le_bytes());
    unsafe {
        let space = CGColorSpace::with_name(Some(kCGColorSpaceSRGB))?; // 网页画布用的就是 sRGB
        let context = CGBitmapContextCreate(out[8..].as_mut_ptr().cast(), w, h, 8, w * 4, Some(&space), CGImageAlphaInfo::NoneSkipLast.0 | CGImageByteOrderInfo::Order32Big.0)?;
        CGContext::draw_image(Some(&context), CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(w as f64, h as f64)), Some(image));
    }
    for a in out[8..].iter_mut().skip(3).step_by(4) { *a = 255; } // 这种格式不写透明度，补成不透明
    Some(out)
}

/// 录像有多长（秒）。打不开时为 0。
pub fn length(path: &str) -> f64 {
    let asset = unsafe { AVURLAsset::URLAssetWithURL_options(&NSURL::fileURLWithPath(&NSString::from_str(path)), None) };
    #[allow(deprecated)]
    let time = ns(unsafe { asset.duration() }) as f64 / 1e9;
    if time.is_finite() && time > 0.0 { time } else { 0.0 }
}

impl Recording {
    /// ended：录制被系统结束时调用。
    pub fn start(o: Options, ended: impl Fn() + Send + Sync + 'static) -> Result<Self, String> {
        let [x, y, w, h] = o.rect.map(f64::from);
        let (display, filter) = screen_at(x + w / 2.0, y + h / 2.0)?;
        unsafe {
            let even = |v: f64| ((v * o.scale).round() as usize & !1).max(2); // 编码要求宽高是偶数
            let (width, height) = (even(w), even(h));
            let config = SCStreamConfiguration::new();
            config.setWidth(width);
            config.setHeight(height);
            let origin = display.frame().origin;
            config.setSourceRect(CGRect::new(CGPoint::new(x - origin.x, y - origin.y), CGSize::new(w, h)));
            config.setMinimumFrameInterval(CMTime::new(1, o.fps as i32));
            config.setPixelFormat(kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange);
            config.setQueueDepth(6);
            config.setShowsCursor(o.cursor);
            if config.respondsToSelector(sel!(setShowMouseClicks:)) { config.setShowMouseClicks(o.cursor); } // macOS 15 起

            let writer = Mutex::new(Writer::new(&o.path, width, height, o.fps)?);
            let sink = Sink::alloc().set_ivars(Ivars { writer, ended: Box::new(ended) });
            let sink: Retained<Sink> = msg_send![super(sink), init];
            let stream = SCStream::initWithFilter_configuration_delegate(SCStream::alloc(), &filter, &config, Some(ProtocolObject::from_ref(&*sink)));
            let queue = dispatch2::DispatchQueue::new("com.protool.record", None);
            let begin = || -> Result<(), String> {
                stream.addStreamOutput_type_sampleHandlerQueue_error(ProtocolObject::from_ref(&*sink), SCStreamOutputType::Screen, Some(&queue)).map_err(|e| text(&e))?;
                wait("系统录屏服务", 10, |tx| stream.startCaptureWithCompletionHandler(Some(&done(tx))))
            };
            if let Err(e) = begin() {
                stream.stopCaptureWithCompletionHandler(None);
                sink.ivars().writer.lock().unwrap().cancel();
                let _ = std::fs::remove_file(&o.path);
                return Err(e);
            }
            let awake = NSProcessInfo::processInfo().beginActivityWithOptions_reason(NSActivityOptions::IdleDisplaySleepDisabled | NSActivityOptions::UserInitiated, ns_string!("正在录屏"));
            Ok(Self { stream: Carry(stream), sink: Carry(sink), awake: Carry(awake), path: o.path })
        }
    }

    fn writer(&self) -> std::sync::MutexGuard<'_, Writer> { self.sink.0.ivars().writer.lock().unwrap() }
    pub fn pause(&self) { self.writer().time.pause(now()); }
    pub fn resume(&self) { self.writer().resume(now()); }
    /// （已录毫秒数，是否暂停）
    pub fn progress(&self) -> (i64, bool) { let w = self.writer(); (w.time.at(now()) / 1_000_000, w.time.paused.is_some()) }

    /// 停止并保存，返回长度（秒）。keep 为 false 时丢弃。不能在主线程调用。
    pub fn finish(&self, keep: bool) -> Result<f64, String> {
        let time = now();
        // 可能已经被系统停掉，这时报错也无妨
        let _ = wait::<()>("停止录屏", 5, |tx| unsafe { self.stream.0.stopCaptureWithCompletionHandler(Some(&done(tx))) });
        let result = if keep { self.writer().finish(time) } else { self.writer().cancel(); Ok(0.0) };
        if !keep || result.is_err() && std::fs::metadata(&self.path).is_ok_and(|m| m.len() == 0) { let _ = std::fs::remove_file(&self.path); }
        result
    }
}
impl Drop for Recording {
    fn drop(&mut self) { unsafe { NSProcessInfo::processInfo().endActivity(&self.awake.0) }; }
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_core_video::{kCVPixelFormatType_32BGRA, CVPixelBufferCreate};
    const S: i64 = 1_000_000_000;

    fn frame(w: usize, h: usize) -> CFRetained<CVPixelBuffer> {
        let mut out = std::ptr::null_mut();
        unsafe {
            assert_eq!(CVPixelBufferCreate(None, w, h, kCVPixelFormatType_32BGRA, None, std::ptr::NonNull::from(&mut out)), 0);
            CFRetained::from_raw(std::ptr::NonNull::new(out).unwrap())
        }
    }
    /// 读回文件：（长度，宽，高）
    fn read(path: &str) -> (f64, f64, f64) {
        unsafe {
            let asset = AVURLAsset::URLAssetWithURL_options(&NSURL::fileURLWithPath(&NSString::from_str(path)), None);
            #[allow(deprecated)]
            let (time, track) = (asset.duration(), asset.tracksWithMediaType(AVMediaTypeVideo.unwrap()).firstObject().expect("没有画面"));
            (ns(time) as f64 / 1e9, track.naturalSize().width, track.naturalSize().height)
        }
    }

    #[test]
    fn a_frozen_screen_keeps_its_pixels() {
        // 2×1：左红右蓝
        let mut raw = [255u8, 0, 0, 255, 0, 0, 255, 255];
        let image = unsafe {
            let space = CGColorSpace::with_name(Some(kCGColorSpaceSRGB)).unwrap();
            let context = CGBitmapContextCreate(raw.as_mut_ptr().cast(), 2, 1, 8, 8, Some(&space), CGImageAlphaInfo::PremultipliedLast.0 | CGImageByteOrderInfo::Order32Big.0).unwrap();
            objc2_core_graphics::CGBitmapContextCreateImage(Some(&context)).unwrap()
        };
        assert_eq!(pixels(&image).unwrap(), [2, 0, 0, 0, 1, 0, 0, 0, 255, 0, 0, 255, 0, 0, 255, 255]);
    }

    #[test]
    fn timeline_skips_pauses() {
        let mut t = Timeline::default();
        assert_eq!(t.at(5 * S), 0);
        t.first = Some(10 * S);
        assert_eq!(t.at(13 * S), 3 * S);
        t.pause(13 * S);
        t.pause(14 * S); // 连按两次不影响
        assert_eq!(t.at(20 * S), 3 * S);
        t.resume(20 * S);
        t.resume(21 * S);
        assert_eq!(t.at(22 * S), 5 * S);
    }

    #[test]
    fn writes_a_playable_file_with_the_right_length() {
        let dir = tempfile::tempdir().unwrap();
        for (name, w, h, fps) in [("a", 640, 400, 30), ("small", 48, 48, 30), ("big", 5120, 2880, 60)] {
            let path = dir.path().join(format!("{name}.mov")).to_string_lossy().into_owned();
            let mut v = Writer::new(&path, w, h, fps).unwrap();
            for i in 0..10 { v.frame(frame(w, h), 100 * S + i * S / 10); std::thread::sleep(Duration::from_millis(15)); }
            // 暂停 60 秒，之后画面一直没变
            v.time.pause(101 * S);
            v.frame(frame(w, h), 130 * S);
            v.resume(161 * S);
            let seconds = v.finish(163 * S).unwrap();
            assert!((seconds - 3.0).abs() < 0.01, "{name} {seconds}");
            let (length, width, height) = read(&path);
            assert!((length - 3.0).abs() < 0.05, "{name} 实际长度 {length}");
            assert_eq!((width, height), (w as f64, h as f64));
        }
    }

    #[test]
    fn an_interrupted_recording_is_still_playable() {
        let dir = tempfile::tempdir().unwrap();
        let path = |n: &str| dir.path().join(n).to_string_lossy().into_owned();
        let mut v = Writer::new(&path("live.mov"), 640, 400, 30).unwrap();
        for i in 0..130 { v.frame(frame(640, 400), S + i * S / 10); std::thread::sleep(Duration::from_millis(4)); }
        std::thread::sleep(Duration::from_millis(400));
        std::fs::copy(path("live.mov"), path("copy.mov")).unwrap(); // 相当于此刻程序被强制结束
        assert!(length(&path("copy.mov")) >= 3.9);
        assert_eq!(length(&path("没有.mov")), 0.0);
        assert!(read(&path("copy.mov")).0 >= 3.9, "{:?}", read(&path("copy.mov")));
        v.cancel();
    }

    #[test]
    fn nothing_recorded_or_discarded_leaves_no_video() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.mov").to_string_lossy().into_owned();
        assert_eq!(Writer::new(&path, 640, 400, 30).unwrap().finish(S), Err("没有录到画面".into()));
        assert!(!std::path::Path::new(&path).exists());
        let mut v = Writer::new(&path, 640, 400, 30).unwrap();
        v.frame(frame(640, 400), S);
        v.cancel();
        v.frame(frame(640, 400), 2 * S); // 之后来的画面不再写
        assert!(!std::path::Path::new(&path).exists());
    }
}
