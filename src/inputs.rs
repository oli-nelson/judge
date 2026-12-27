use crate::policy::{Alpha, Checks, DocumentFormat, ImageFormat as Allowed};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use std::{
    fs::File,
    io::{Cursor, Read},
    path::Path,
};

pub struct Snapshot {
    pub original_hash: String,
    pub bytes: Vec<u8>,
}

pub fn snapshot(path: &Path, checks: &Checks) -> Result<Snapshot, &'static str> {
    normalize(&read_bounded(path, checks.max_bytes())?, checks)
}

pub fn read_bounded(path: &Path, max_bytes: u64) -> Result<Vec<u8>, &'static str> {
    if !path.is_file() {
        return Err("unavailable");
    }
    let file = File::open(path).map_err(|_| "unavailable")?;
    let mut bytes = Vec::new();
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| "unavailable")?;
    if bytes.len() as u64 > max_bytes {
        return Err("max_bytes");
    }
    Ok(bytes)
}

pub fn normalize(bytes: &[u8], checks: &Checks) -> Result<Snapshot, &'static str> {
    if bytes.len() as u64 > checks.max_bytes() {
        return Err("max_bytes");
    }
    let normalized = match checks {
        Checks::Image {
            formats,
            width,
            height,
            alpha,
            ..
        } => normalize_image(bytes, formats, (*width, *height), alpha)?,
        Checks::Document {
            formats: [format], ..
        } => {
            let text = std::str::from_utf8(bytes).map_err(|_| "utf8")?;
            if text.contains('\0') {
                return Err("utf8");
            }
            if *format == DocumentFormat::Json {
                serde_json::from_str::<serde_json::Value>(text).map_err(|_| "json")?;
            }
            // Preserve whitespace, key order and line endings, including for JSON.
            bytes.to_vec()
        }
    };
    Ok(Snapshot {
        original_hash: crate::hash(bytes),
        bytes: normalized,
    })
}

fn normalize_image(
    bytes: &[u8],
    formats: &[Allowed],
    expected: (u32, u32),
    alpha: &Alpha,
) -> Result<Vec<u8>, &'static str> {
    let format = image::guess_format(bytes).map_err(|_| "format")?;
    match format {
        ImageFormat::Png if formats.contains(&Allowed::Png) => {}
        ImageFormat::Jpeg if formats.contains(&Allowed::Jpeg) => {}
        _ => return Err("format"),
    }
    if format == ImageFormat::Png {
        let decoder =
            image::codecs::png::PngDecoder::new(Cursor::new(bytes)).map_err(|_| "decode")?;
        if decoder.is_apng().map_err(|_| "decode")? {
            return Err("animation");
        }
    }

    let reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut decoder = reader.into_decoder().map_err(|_| "decode")?;
    let (w, h) = decoder.dimensions();
    if (w, h) != expected && (h, w) != expected {
        return Err("dimensions");
    }
    let orientation = decoder.orientation().map_err(|_| "decode")?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|_| "decode")?;
    image.apply_orientation(orientation);
    if (image.width(), image.height()) != expected {
        return Err("dimensions");
    }
    if *alpha == Alpha::Opaque
        && image.color().has_alpha()
        && image.to_rgba16().pixels().any(|p| p[3] != u16::MAX)
    {
        return Err("alpha");
    }
    let mut png = Vec::new();
    image
        .to_rgba8()
        .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .map_err(|_| "decode")?;
    Ok(png)
}
