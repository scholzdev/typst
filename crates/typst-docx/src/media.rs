//! Turns HTML images and laid-out frames into image files that Word reads.

use base64::Engine;
use ecow::{EcoString, eco_format};
use typst_layout::Page;
use typst_library::foundations::{Content, Smart};
use typst_library::layout::{Frame, Sides};
use typst_library::visualize::Paint;
use typst_render::{PngFormatOptions, RenderOptions};

use crate::css::{self, Declarations};
use crate::model::{Media, MediaKind};

/// Pixels per point at which frames and vector images are rasterized.
const SCALE: f32 = 3.0;

/// Decodes a `data:` URL into a media file and returns its index and, if
/// known, its size in pixels.
pub fn from_data_url(
    src: &str,
    media: &mut Vec<Media>,
) -> Result<(usize, Option<(f64, f64)>), EcoString> {
    let Some(rest) = src.strip_prefix("data:") else {
        return Err(eco_format!("image `{src}` is not embedded and was left out"));
    };
    let Some((mime, data)) = rest.split_once(";base64,") else {
        return Err("image data is not base64-encoded and was left out".into());
    };
    let data = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|err| eco_format!("failed to decode image ({err})"))?;

    let (file, size) = match mime {
        "image/png" => (Media { data, kind: MediaKind::Png, svg: None }, None),
        "image/jpeg" => (Media { data, kind: MediaKind::Jpeg, svg: None }, None),
        "image/gif" => (Media { data, kind: MediaKind::Gif, svg: None }, None),
        "image/svg+xml" => rasterize_svg(data)?,
        _ => reencode(&data)?,
    };
    Ok((add(media, file), size))
}

/// Converts an image that Word does not read, such as WebP, into a PNG.
fn reencode(data: &[u8]) -> Result<(Media, Option<(f64, f64)>), EcoString> {
    let image = image::load_from_memory(data)
        .map_err(|err| eco_format!("failed to decode image ({err})"))?;
    let mut png = Vec::new();
    image
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|err| eco_format!("failed to encode image ({err})"))?;
    let size = (f64::from(image.width()), f64::from(image.height()));
    Ok((Media { data: png, kind: MediaKind::Png, svg: None }, Some(size)))
}

/// Rasterizes an SVG for Word versions without SVG support and keeps the
/// original for those with it.
fn rasterize_svg(data: Vec<u8>) -> Result<(Media, Option<(f64, f64)>), EcoString> {
    let tree = resvg::usvg::Tree::from_data(&data, &resvg::usvg::Options::default())
        .map_err(|err| eco_format!("failed to read SVG image ({err})"))?;
    let size = tree.size();
    let width = (size.width() * SCALE).ceil().max(1.0) as u32;
    let height = (size.height() * SCALE).ceil().max(1.0) as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(width, height)
        .ok_or_else(|| EcoString::from("SVG image is too large"))?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(SCALE, SCALE),
        &mut pixmap.as_mut(),
    );
    let png = pixmap
        .encode_png()
        .map_err(|err| eco_format!("failed to encode image ({err})"))?;
    let natural = (f64::from(size.width()), f64::from(size.height()));
    Ok((Media { data: png, kind: MediaKind::Png, svg: Some(data) }, Some(natural)))
}

/// Rasterizes a laid-out frame into a PNG. A frame that fails to render becomes
/// an empty file, and the error message is returned along with it.
pub fn render_frame(frame: &Frame, media: &mut Vec<Media>) -> (usize, Option<EcoString>) {
    let page = Page {
        frame: frame.clone(),
        bleed: Sides::default(),
        fill: Smart::Custom(None::<Paint>),
        numbering: None,
        supplement: Content::empty(),
        number: 1,
    };
    let mut options = RenderOptions::default().resolve(&PngFormatOptions::default());
    options.format.ppi.v = typst_utils::Scalar::new(f64::from(SCALE) * 72.0);
    let rendered = typst_render::render(&page, &options)
        .map_err(|errors| errors.first().map(|e| e.message.clone()).unwrap_or_default())
        .and_then(|pixmap| {
            pixmap
                .encode_png()
                .map_err(|err| eco_format!("failed to encode ({err})"))
        });
    let (data, error) = match rendered {
        Ok(data) => (data, None),
        Err(message) => (Vec::new(), Some(message)),
    };
    (add(media, Media { data, kind: MediaKind::Png, svg: None }), error)
}

/// Adds a file, reusing an identical one.
fn add(media: &mut Vec<Media>, file: Media) -> usize {
    if let Some(i) = media.iter().position(|m| m.data == file.data && m.kind == file.kind)
    {
        return i;
    }
    media.push(file);
    media.len() - 1
}

/// The displayed size in points of an image with the given natural size in
/// pixels, following its CSS `width` and `height`.
pub fn size(style: &Declarations, natural: (f64, f64), available: f64) -> (f64, f64) {
    let (nw, nh) = (natural.0.max(1.0), natural.1.max(1.0));
    let width = style.get("width").and_then(|v| css::length(v, available));
    let height = style.get("height").and_then(|v| css::length(v, available));
    let (mut w, mut h) = match (width, height) {
        (Some(w), Some(h)) => (w, h),
        (Some(w), None) => (w, w * nh / nw),
        (None, Some(h)) => (h * nw / nh, h),
        // Like browsers, show a pixel as a CSS pixel.
        (None, None) => (nw * 0.75, nh * 0.75),
    };
    if w > available && available > 0.0 {
        h *= available / w;
        w = available;
    }
    (w, h)
}
