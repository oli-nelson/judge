use crate::policy::{Alpha, Checks};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use std::{
    fs::File,
    io::{Cursor, Read},
    path::Path,
};

pub struct Snapshot {
    pub original_hash: String,
    pub png: Vec<u8>,
}

pub fn snapshot(path: &Path, checks: &Checks) -> Result<Snapshot, &'static str> {
    if !path.is_file() {
        return Err("unavailable");
    }
    let file = File::open(path).map_err(|_| "unavailable")?;
    let mut bytes = Vec::new();
    file.take(checks.max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| "unavailable")?;
    if bytes.len() as u64 > checks.max_bytes {
        return Err("max_bytes");
    }
    normalize(&bytes, checks)
}

pub fn normalize(bytes: &[u8], checks: &Checks) -> Result<Snapshot, &'static str> {
    if bytes.len() as u64 > checks.max_bytes {
        return Err("max_bytes");
    }
    let format = image::guess_format(bytes).map_err(|_| "format")?;
    let name = match format {
        ImageFormat::Png => "png",
        ImageFormat::Jpeg => "jpeg",
        _ => return Err("format"),
    };
    if !checks.formats.iter().any(|f| f == name) {
        return Err("format");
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
    let expected = (checks.width, checks.height);
    if (w, h) != expected && (h, w) != expected {
        return Err("dimensions");
    }
    let orientation = decoder.orientation().map_err(|_| "decode")?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|_| "decode")?;
    image.apply_orientation(orientation);
    if (image.width(), image.height()) != expected {
        return Err("dimensions");
    }
    if checks.alpha == Alpha::Opaque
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
    Ok(Snapshot {
        original_hash: crate::hash(bytes),
        png,
    })
}
