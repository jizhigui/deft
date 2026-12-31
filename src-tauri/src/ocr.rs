//! 文字识别，用系统自带的本机能力，不联网。
use crate::clipboard;
use launcher_core::history::ClipKind;
use tauri::AppHandle;

/// 识别并复制，同时进入剪贴板历史。没有文字时返回空串，不动剪贴板。
pub fn copy_text(app: &AppHandle, png: &[u8]) -> Result<String, String> {
    let text = recognize(png)?;
    if !text.is_empty() {
        clipboard::write_text(&text)?;
        clipboard::remember(app, ClipKind::Text, text.as_bytes(), None, Some(clipboard::own("文字识别")));
    }
    Ok(text)
}

#[cfg(target_os = "macos")]
pub fn recognize(png: &[u8]) -> Result<String, String> {
    use objc2::rc::autoreleasepool;
    use objc2::AnyThread;
    use objc2_foundation::{ns_string, NSArray, NSData, NSDictionary};
    use objc2_vision::{VNImageRequestHandler, VNRecognizeTextRequest, VNRequest, VNRequestTextRecognitionLevel};
    autoreleasepool(|_| {
        let request = VNRecognizeTextRequest::new();
        request.setRecognitionLevel(VNRequestTextRecognitionLevel::Accurate);
        request.setUsesLanguageCorrection(true);
        request.setRecognitionLanguages(&NSArray::from_slice(&[
            ns_string!("zh-Hans"), ns_string!("en-US"), ns_string!("ja-JP"), ns_string!("zh-Hant"),
        ]));
        let handler = VNImageRequestHandler::initWithData_options(
            VNImageRequestHandler::alloc(), &NSData::with_bytes(png), &NSDictionary::new());
        let requests: &VNRequest = &request;
        handler.performRequests_error(&NSArray::from_slice(&[requests]))
            .map_err(|e| format!("识别失败：{}", e.localizedDescription()))?;
        let lines: Vec<String> = request.results().iter().flat_map(|r| r.to_vec())
            .filter_map(|line| Some(line.topCandidates(1).firstObject()?.string().to_string()))
            .collect();
        Ok(lines.join("\n"))
    })
}

/// 支持哪些语言取决于 Windows 里安装的语言包。
#[cfg(windows)]
pub fn recognize(png: &[u8]) -> Result<String, String> {
    use windows::Graphics::Imaging::BitmapDecoder;
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
    let run = || -> windows::core::Result<String> {
        let stream = InMemoryRandomAccessStream::new()?;
        let writer = DataWriter::CreateDataWriter(&stream)?;
        writer.WriteBytes(png)?;
        writer.StoreAsync()?.get()?;
        writer.DetachStream()?;
        stream.Seek(0)?;
        let bitmap = BitmapDecoder::CreateAsync(&stream)?.get()?.GetSoftwareBitmapAsync()?.get()?;
        let result = OcrEngine::TryCreateFromUserProfileLanguages()?.RecognizeAsync(&bitmap)?.get()?;
        let mut lines = Vec::new();
        for line in result.Lines()? { lines.push(line.Text()?.to_string()); }
        Ok(lines.join("\n"))
    };
    run().map_err(|e| format!("识别失败：{e}"))
}
