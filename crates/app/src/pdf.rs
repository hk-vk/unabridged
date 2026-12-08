//! Book PDFs: the companion file some titles come with (maps, charts,
//! notes). Each page is drawn once to a PNG so the app can show it inline:
//! with CoreGraphics on macOS, Windows' own PDF renderer on Windows, and
//! poppler's `pdftoppm` on Linux when it's installed.

use std::path::{Path, PathBuf};

/// Pages are drawn this many pixels wide: sharp at the viewer's width on a
/// 2x display, without huge files for poster-sized pages.
pub const PAGE_WIDTH: u32 = 1600;
/// Drawn again this wide once the view is zoomed in, so text stays crisp.
pub const SHARP_WIDTH: u32 = 3200;

/// How many decoded pages the view keeps: enough for every page on screen
/// at the smallest zoom, without holding a long PDF's every page in memory.
const KEEP_DECODED: usize = 24;

/// Marks a folder whose pages were all drawn, so a half-finished run is
/// redone rather than shown with pages missing.
const COMPLETE: &str = ".complete";

/// Shown when Linux has no `pdftoppm`; the PDF can still open in a viewer.
#[cfg(target_os = "linux")]
pub const NO_RENDERER: &str = "Showing PDF pages here needs pdftoppm (the poppler-utils package). You can open the PDF in your viewer instead.";

/// One drawn page.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
}

/// The pages of `pdf`, drawing them `width` pixels wide into `dir` the
/// first time.
pub fn pages(pdf: &Path, dir: &Path, width: u32) -> anyhow::Result<Vec<Page>> {
    if !dir.join(COMPLETE).exists() {
        let _ = std::fs::remove_dir_all(dir);
        std::fs::create_dir_all(dir)?;
        render(pdf, dir, width)?;
        std::fs::write(dir.join(COMPLETE), b"")?;
    }
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|extension| extension == "png"))
        .collect();
    paths.sort();
    anyhow::ensure!(!paths.is_empty(), "This PDF has no pages to show");
    paths
        .into_iter()
        .map(|path| {
            let (width, height) = image::image_dimensions(&path)?;
            Ok(Page {
                path,
                width,
                height,
            })
        })
        .collect()
}

/// Linux's pdftoppm names its pages itself.
#[cfg(any(target_os = "macos", target_os = "windows"))]
fn page_name(number: usize) -> String {
    format!("page-{number:04}.png")
}

#[cfg(target_os = "macos")]
fn render(pdf: &Path, dir: &Path, page_width: u32) -> anyhow::Result<()> {
    use objc2_core_foundation::{CFURL, CGPoint, CGRect, CGSize};
    use objc2_core_graphics::{
        CGBitmapContextCreate, CGColorSpace, CGContext, CGImageAlphaInfo, CGPDFBox, CGPDFDocument,
        CGPDFPage,
    };

    let unreadable = || anyhow::anyhow!("Could not read this PDF");
    let url = CFURL::from_file_path(pdf).ok_or_else(unreadable)?;
    let document = CGPDFDocument::with_url(Some(&url)).ok_or_else(unreadable)?;
    let space = CGColorSpace::new_device_rgb();
    for number in 1..=CGPDFDocument::number_of_pages(Some(&document)) {
        // A page that can't be drawn still takes its place, blank, so page
        // numbers and the text stay in step.
        let blank = || {
            let height = (f64::from(page_width) * 11. / 8.5) as u32;
            image::RgbaImage::from_pixel(page_width, height, image::Rgba([255, 255, 255, 255]))
                .save(dir.join(page_name(number)))
        };
        let Some(page) = CGPDFDocument::page(Some(&document), number) else {
            blank()?;
            continue;
        };
        let bounds = CGPDFPage::box_rect(Some(&page), CGPDFBox::CropBox);
        // A page turned a quarter is drawn upright, so it's as wide as it is tall.
        let turned = CGPDFPage::rotation_angle(Some(&page)).rem_euclid(180) == 90;
        let (width, height) = if turned {
            (bounds.size.height, bounds.size.width)
        } else {
            (bounds.size.width, bounds.size.height)
        };
        if !(width > 0. && height > 0.) {
            blank()?;
            continue;
        }
        let scale = f64::from(page_width) / width;
        let pixels_wide = page_width as usize;
        let pixels_high = (height * scale).round().max(1.) as usize;
        let mut pixels = vec![0u8; pixels_wide * pixels_high * 4];
        // SAFETY: `pixels` holds exactly width × height RGBA pixels and
        // outlives the context, which is dropped before the buffer is read.
        let context = unsafe {
            CGBitmapContextCreate(
                pixels.as_mut_ptr().cast(),
                pixels_wide,
                pixels_high,
                8,
                pixels_wide * 4,
                space.as_deref(),
                CGImageAlphaInfo::PremultipliedLast.0,
            )
        }
        .ok_or_else(|| anyhow::anyhow!("Could not draw this PDF"))?;
        let canvas = Some(&*context);
        // Paper is white, whatever the PDF leaves transparent.
        CGContext::set_rgb_fill_color(canvas, 1., 1., 1., 1.);
        CGContext::fill_rect(
            canvas,
            CGRect::new(
                CGPoint::new(0., 0.),
                CGSize::new(pixels_wide as f64, pixels_high as f64),
            ),
        );
        // The drawing transform only rotates and places the page (it never
        // enlarges), so scale first, then fit the page to its own size.
        CGContext::scale_ctm(canvas, scale, scale);
        let transform = CGPDFPage::drawing_transform(
            Some(&page),
            CGPDFBox::CropBox,
            CGRect::new(CGPoint::new(0., 0.), CGSize::new(width, height)),
            0,
            true,
        );
        CGContext::concat_ctm(canvas, transform);
        CGContext::draw_pdf_page(canvas, Some(&page));
        drop(context);
        image::RgbaImage::from_raw(pixels_wide as u32, pixels_high as u32, pixels)
            .ok_or_else(|| anyhow::anyhow!("Could not draw this PDF"))?
            .save(dir.join(page_name(number)))?;
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn render(pdf: &Path, dir: &Path, page_width: u32) -> anyhow::Result<()> {
    let pdf = dunce::canonicalize(pdf)?;
    let dir = dir.to_path_buf();
    // WinRT's asynchronous calls are waited on, so they run on a worker
    // thread with its own apartment rather than on the window's thread.
    std::thread::spawn(move || -> anyhow::Result<()> {
        use ::windows::{
            Data::Pdf::{PdfDocument, PdfPageRenderOptions},
            Storage::{
                StorageFile,
                Streams::{DataReader, InMemoryRandomAccessStream},
            },
            Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
            core::HSTRING,
        };
        // SAFETY: paired with RoUninitialize below when it succeeded.
        let initialized = unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_ok();
        let result = (|| -> anyhow::Result<()> {
            let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(pdf.as_os_str()))?.get()?;
            let document = PdfDocument::LoadFromFileAsync(&file)?.get()?;
            for index in 0..document.PageCount()? {
                let page = document.GetPage(index)?;
                let options = PdfPageRenderOptions::new()?;
                options.SetDestinationWidth(page_width)?;
                // The default encoding is PNG.
                let stream = InMemoryRandomAccessStream::new()?;
                page.RenderWithOptionsToStreamAsync(&stream, &options)?
                    .get()?;
                let length = u32::try_from(stream.Size()?)?;
                let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
                reader.LoadAsync(length)?.get()?;
                let mut bytes = vec![0u8; length as usize];
                reader.ReadBytes(&mut bytes)?;
                std::fs::write(dir.join(page_name(index as usize + 1)), bytes)?;
            }
            Ok(())
        })();
        if initialized {
            // SAFETY: this thread initialized it above.
            unsafe { RoUninitialize() };
        }
        result
    })
    .join()
    .map_err(|_| anyhow::anyhow!("Drawing the PDF stopped unexpectedly"))?
}

#[cfg(target_os = "linux")]
fn render(pdf: &Path, dir: &Path, page_width: u32) -> anyhow::Result<()> {
    let status = std::process::Command::new("pdftoppm")
        .args(["-png", "-scale-to-x"])
        .arg(page_width.to_string())
        .args(["-scale-to-y", "-1"])
        .arg(pdf)
        .arg(dir.join("page"))
        .status()
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => anyhow::anyhow!(NO_RENDERER),
            _ => error.into(),
        })?;
    anyhow::ensure!(status.success(), "Could not draw this PDF");
    Ok(())
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn render(_pdf: &Path, _dir: &Path, _page_width: u32) -> anyhow::Result<()> {
    anyhow::bail!("Showing PDF pages isn't supported here; open the PDF in your viewer instead")
}

/// Decoded page images for the PDF view, keeping only the most recently
/// drawn few: GPUI's own caches keep every image they load until the view
/// closes, which for a long PDF is gigabytes.
pub struct PageImages(Vec<(u64, gpui_kit::ImageCacheItem)>);

/// The PDF view's page images, kept with the view: leaving the PDF lets them
/// all go.
pub struct PageImagesProvider;

impl gpui_kit::ImageCacheProvider for PageImagesProvider {
    fn provide(
        &mut self,
        window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::App,
    ) -> gpui_kit::AnyImageCache {
        let id: gpui_kit::ElementId = "book-pdf-page-images".into();
        window
            .with_global_id(id, |global_id, window| {
                window.with_element_state::<gpui_kit::Entity<PageImages>, _>(
                    global_id,
                    |cache, _| {
                        let cache = cache.unwrap_or_else(|| PageImages::new(cx));
                        (cache.clone(), cache)
                    },
                )
            })
            .into()
    }
}

impl PageImages {
    pub fn new(cx: &mut gpui_kit::App) -> gpui_kit::Entity<Self> {
        let cache = gpui_kit::AppContext::new(cx, |_| Self(Vec::new()));
        cx.observe_release(&cache, |cache, cx| {
            for (_, item) in cache.0.drain(..) {
                if let Some(Ok(image)) = item.get() {
                    cx.drop_image(image, None);
                }
            }
        })
        .detach();
        cache
    }
}

impl gpui_kit::ImageCache for PageImages {
    fn load(
        &mut self,
        resource: &gpui_kit::Resource,
        window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::App,
    ) -> Option<Result<std::sync::Arc<gpui_kit::RenderImage>, gpui_kit::ImageCacheError>> {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        resource.hash(&mut hasher);
        let key = hasher.finish();
        // Most recently drawn last.
        let item = match self.0.iter().position(|(held, _)| *held == key) {
            Some(index) => self.0.remove(index).1,
            None => gpui_kit::ImageCacheItem::new(resource, cx),
        };
        let image = item.use_image(window);
        self.0.push((key, item));
        while self.0.len() > KEEP_DECODED {
            let (_, oldest) = self.0.remove(0);
            if let Some(Ok(image)) = oldest.get() {
                cx.drop_image(image, Some(window));
            }
        }
        image
    }
}

/// One character on a page and the box it's drawn in, as fractions of the
/// upright page: x and y from the top left, then width and height. Spaces
/// and line breaks have no box.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Glyph(pub char, pub [f32; 4]);

impl Glyph {
    fn has_box(&self) -> bool {
        self.1[2] > 0. && self.1[3] > 0.
    }
}

/// The text of one page, in reading order.
pub type PageText = Vec<Glyph>;

/// A character on a page: the page from 0 and the character's index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TextPoint {
    pub page: usize,
    pub index: usize,
}

/// The text of every page of `pdf`, with where each character sits. Read
/// once and kept in `cache`. Only macOS can read it (with PDFKit); elsewhere
/// pages have no text to select.
pub fn text(pdf: &Path, cache: &Path) -> anyhow::Result<Vec<PageText>> {
    if let Ok(bytes) = std::fs::read(cache)
        && let Ok(text) = serde_json::from_slice(&bytes)
    {
        return Ok(text);
    }
    let text = read_text(pdf)?;
    std::fs::write(cache, serde_json::to_vec(&text)?)?;
    Ok(text)
}

#[cfg(target_os = "macos")]
fn read_text(pdf: &Path) -> anyhow::Result<Vec<PageText>> {
    use objc2::AllocAnyThread;
    use objc2_foundation::{NSString, NSURL};
    use objc2_pdf_kit::PDFDocument;

    let path = pdf
        .to_str()
        .ok_or_else(|| anyhow::anyhow!("Could not read this PDF"))?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(path));
    // SAFETY: plain PDFKit reads on a document this function owns.
    unsafe {
        let document = PDFDocument::initWithURL(PDFDocument::alloc(), &url)
            .ok_or_else(|| anyhow::anyhow!("Could not read this PDF"))?;
        let mut pages = Vec::new();
        for number in 0..document.pageCount() {
            // Let each page's temporary objects go as it's done.
            objc2::rc::autoreleasepool(|_| read_page(&document, number, &mut pages));
        }
        Ok(pages)
    }
}

/// Reads one page's characters and their boxes into `pages`.
#[cfg(target_os = "macos")]
unsafe fn read_page(
    document: &objc2_pdf_kit::PDFDocument,
    number: usize,
    pages: &mut Vec<PageText>,
) {
    use objc2_pdf_kit::PDFDisplayBox;
    // SAFETY: plain PDFKit reads on a page of a document the caller owns.
    unsafe {
        let Some(page) = document.pageAtIndex(number) else {
            pages.push(Vec::new());
            return;
        };
        let text = page
            .string()
            .map(|text| text.to_string())
            .unwrap_or_default();
        let frame = page.boundsForBox(PDFDisplayBox::CropBox);
        let frame = [
            frame.origin.x as f32,
            frame.origin.y as f32,
            frame.size.width as f32,
            frame.size.height as f32,
        ];
        let rotation = page.rotation();
        // PDFKit counts characters in UTF-16 units.
        let mut unit = 0;
        let mut glyphs = Vec::with_capacity(text.len());
        for character in text.chars() {
            let bounds = page.characterBoundsAtIndex(unit as isize);
            unit += character.len_utf16();
            let bounds = [
                bounds.origin.x as f32,
                bounds.origin.y as f32,
                bounds.size.width as f32,
                bounds.size.height as f32,
            ];
            glyphs.push(Glyph(character, upright(bounds, frame, rotation)));
        }
        pages.push(glyphs);
    }
}

#[cfg(not(target_os = "macos"))]
fn read_text(_pdf: &Path) -> anyhow::Result<Vec<PageText>> {
    Ok(Vec::new())
}

/// A box in PDF page space (from the bottom left, before the page's
/// rotation) as fractions of the upright page, from the top left.
#[cfg(any(target_os = "macos", test))]
fn upright(bounds: [f32; 4], frame: [f32; 4], rotation: isize) -> [f32; 4] {
    let [x, y, width, height] = bounds;
    if width <= 0. || height <= 0. || frame[2] <= 0. || frame[3] <= 0. {
        return [0.; 4];
    }
    let corner = |px: f32, py: f32| {
        let u = (px - frame[0]) / frame[2];
        let v = (py - frame[1]) / frame[3];
        match rotation.rem_euclid(360) {
            90 => (v, u),
            180 => (1. - u, v),
            270 => (1. - v, 1. - u),
            _ => (u, 1. - v),
        }
    };
    let (ax, ay) = corner(x, y);
    let (bx, by) = corner(x + width, y + height);
    [ax.min(bx), ay.min(by), (ax - bx).abs(), (ay - by).abs()]
}

/// The character nearest a point on the page (fractions from the top left):
/// the one under it, else the closest on the same line, else the closest.
pub fn nearest_char(page: &PageText, x: f32, y: f32) -> Option<usize> {
    let distance = |glyph: &Glyph| {
        let [left, top, width, height] = glyph.1;
        let dx = (left - x).max(x - (left + width)).max(0.);
        let dy = (top - y).max(y - (top + height)).max(0.);
        // Being on the line matters more than being near it sideways.
        dx + dy * 4.
    };
    page.iter()
        .enumerate()
        .filter(|(_, glyph)| glyph.has_box())
        .min_by(|(_, a), (_, b)| distance(a).total_cmp(&distance(b)))
        .map(|(index, _)| index)
}

/// The word around a character, as a range of indexes (end included).
pub fn word_at(page: &PageText, index: usize) -> (usize, usize) {
    let word =
        |glyph: &Glyph| glyph.0.is_alphanumeric() || matches!(glyph.0, '\'' | '’' | '-' | '_');
    if !page.get(index).is_some_and(word) {
        return (index, index);
    }
    let mut start = index;
    while start > 0 && word(&page[start - 1]) {
        start -= 1;
    }
    let mut end = index;
    while end + 1 < page.len() && word(&page[end + 1]) {
        end += 1;
    }
    (start, end)
}

/// The line around a character, as a range of indexes (end included).
pub fn line_at(page: &PageText, index: usize) -> (usize, usize) {
    let breaks = |glyph: &Glyph| matches!(glyph.0, '\n' | '\r');
    let mut start = index.min(page.len().saturating_sub(1));
    while start > 0 && !breaks(&page[start - 1]) {
        start -= 1;
    }
    let mut end = index;
    while end + 1 < page.len() && !breaks(&page[end + 1]) {
        end += 1;
    }
    (start, end)
}

/// The text between two points, both included, with a blank line between
/// pages.
pub fn selected_text(pages: &[PageText], start: TextPoint, end: TextPoint) -> String {
    let mut out = String::new();
    let last = end.page.min(pages.len().saturating_sub(1));
    for (page, glyphs) in pages.iter().enumerate().take(last + 1).skip(start.page) {
        if glyphs.is_empty() {
            continue;
        }
        let from = if page == start.page { start.index } else { 0 };
        let to = if page == end.page {
            end.index.min(glyphs.len() - 1)
        } else {
            glyphs.len() - 1
        };
        if !out.is_empty() {
            out.push_str("\n\n");
        }
        out.extend(
            glyphs
                .get(from..=to)
                .unwrap_or_default()
                .iter()
                .map(|glyph| glyph.0),
        );
    }
    out.trim().to_string()
}

/// The highlight for characters `from..=to` of a page: one box per run of
/// characters on the same line.
pub fn highlight(page: &PageText, from: usize, to: usize) -> Vec<[f32; 4]> {
    let mut boxes: Vec<[f32; 4]> = Vec::new();
    for glyph in page
        .get(from..=to.min(page.len().saturating_sub(1)))
        .unwrap_or_default()
    {
        if !glyph.has_box() {
            continue;
        }
        let [x, y, width, height] = glyph.1;
        if let Some(last) = boxes.last_mut() {
            let overlap = (last[1] + last[3]).min(y + height) - last[1].max(y);
            if overlap > height.min(last[3]) * 0.5 && x >= last[0] - width {
                let right = (last[0] + last[2]).max(x + width);
                let bottom = (last[1] + last[3]).max(y + height);
                last[1] = last[1].min(y);
                last[0] = last[0].min(x);
                last[2] = right - last[0];
                last[3] = bottom - last[1];
                continue;
            }
        }
        boxes.push(glyph.1);
    }
    // Character boxes hug the ink; pad each line so it reads as a line.
    for [_, y, _, height] in &mut boxes {
        *y -= *height * 0.2;
        *height *= 1.4;
    }
    boxes
}

/// Whether `bytes` start like a PDF; Audible answers some failures with an
/// HTML page instead.
pub fn looks_like_pdf(bytes: &[u8]) -> bool {
    bytes.starts_with(b"%PDF-")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small valid PDF: a letter-size page and a landscape page.
    fn sample_pdf() -> Vec<u8> {
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 792 612] >>",
        ];
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::new();
        for (index, object) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend(format!("{} 0 obj\n{object}\nendobj\n", index + 1).bytes());
        }
        let xref = out.len();
        out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
        for offset in offsets {
            out.extend(format!("{offset:010} 00000 n \n").bytes());
        }
        out.extend(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                objects.len() + 1
            )
            .bytes(),
        );
        out
    }

    fn line(text: &str, top: f32) -> PageText {
        text.chars()
            .enumerate()
            .map(|(index, character)| {
                let size = if character == ' ' { 0. } else { 0.01 };
                Glyph(character, [index as f32 * 0.01, top, size, size * 2.])
            })
            .collect()
    }

    #[test]
    fn words_lines_and_copied_text() {
        let mut page = line("Find a way", 0.1);
        page.push(Glyph('\n', [0.; 4]));
        page.extend(line("home", 0.2));
        assert_eq!(word_at(&page, 8), (7, 9));
        assert_eq!(line_at(&page, 2), (0, 9));
        assert_eq!(line_at(&page, 12), (11, 14));
        // A point right of "Find" lands on its last letter.
        assert_eq!(nearest_char(&page, 0.0395, 0.105), Some(3));
        let pages = vec![page.clone(), line("Next", 0.1)];
        let text = selected_text(
            &pages,
            TextPoint { page: 0, index: 5 },
            TextPoint { page: 1, index: 1 },
        );
        assert_eq!(text, "a way\nhome\n\nNe");
        // One box per line.
        assert_eq!(highlight(&page, 0, 14).len(), 2);
    }

    #[test]
    fn boxes_turn_with_the_page() {
        let frame = [0., 0., 100., 200.];
        // Bottom left corner, 10 × 20.
        let glyph = [0., 0., 10., 20.];
        let close = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5);
        assert!(close(upright(glyph, frame, 0), [0., 0.9, 0.1, 0.1]));
        assert!(close(upright(glyph, frame, 180), [0.9, 0., 0.1, 0.1]));
    }

    #[test]
    fn only_pdf_bytes_count_as_a_pdf() {
        assert!(looks_like_pdf(&sample_pdf()));
        assert!(!looks_like_pdf(b"<!DOCTYPE html><html>"));
        assert!(!looks_like_pdf(b""));
    }

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    #[test]
    fn pages_are_drawn_once_at_the_page_width() {
        let root =
            std::env::temp_dir().join(format!("better-audible-pdf-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let pdf = root.join("book.pdf");
        std::fs::write(&pdf, sample_pdf()).unwrap();
        let dir = root.join("pages");

        let pages = pages(&pdf, &dir, PAGE_WIDTH).unwrap();
        assert_eq!(pages.len(), 2);
        assert!(pages.iter().all(|page| page.width == PAGE_WIDTH));
        // Letter is taller than wide, the second page wider than tall.
        assert!((pages[0].height as f64 / 1600. - 792. / 612.).abs() < 0.01);
        assert!(pages[1].height < pages[1].width);
        // A blank page comes out white, not transparent.
        let pixel = image::open(&pages[0].path)
            .unwrap()
            .to_rgba8()
            .get_pixel(10, 10)
            .0;
        assert_eq!(pixel, [255, 255, 255, 255]);

        // Drawn pages are reused, even once the PDF itself is gone.
        std::fs::remove_file(&pdf).unwrap();
        assert_eq!(super::pages(&pdf, &dir, PAGE_WIDTH).unwrap(), pages);
        std::fs::remove_dir_all(root).unwrap();
    }
}
