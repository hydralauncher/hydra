//! The upload image and thumbnail of a screenshot: each one resized into its
//! box (Lanczos3) and encoded as a JPEG under its byte cap.

use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, ExtendedColorType, RgbImage};

/// The largest size, byte count and starting JPEG quality of an image.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenshotBox {
    pub max_width: f64,
    pub max_height: f64,
    pub max_bytes: usize,
    pub quality: u8,
}

/// The upload box of the standard tier.
pub const STANDARD_BOX: ScreenshotBox = ScreenshotBox {
    max_width: 1280.0,
    max_height: 720.0,
    max_bytes: 2 * 1024 * 1024,
    quality: 90,
};
/// The upload box of the cloud tier.
pub const CLOUD_BOX: ScreenshotBox = ScreenshotBox {
    max_width: 1920.0,
    max_height: 1080.0,
    max_bytes: 5 * 1024 * 1024,
    quality: 95,
};
/// The thumbnail box: 480 px wide, any height.
pub const THUMBNAIL_BOX: ScreenshotBox = ScreenshotBox {
    max_width: 480.0,
    max_height: f64::INFINITY,
    max_bytes: 512 * 1024,
    quality: 80,
};
pub const MINIMUM_QUALITY: u8 = 50;
pub const QUALITY_STEP: u8 = 5;

/// The error codes the upload worker keeps.
pub const UNREADABLE: &str = "screenshot_unreadable";
pub const TOO_LARGE: &str = "screenshot_too_large";
pub const COMPRESSION_FAILED: &str = "screenshot_compression_failed";

/// The box of an upload tier, "STANDARD" or "CLOUD".
pub fn tier_box(quality: &str) -> ScreenshotBox {
    if quality == "CLOUD" {
        CLOUD_BOX
    } else {
        STANDARD_BOX
    }
}

/// Scales a size down to fit inside the box, keeping the aspect ratio. A
/// size that already fits stays as it is.
pub fn fit_size_inside_box(width: u32, height: u32, bounds: &ScreenshotBox) -> (u32, u32) {
    let (w, h) = (f64::from(width), f64::from(height));
    let scale = 1f64.min(bounds.max_width / w).min(bounds.max_height / h);
    if scale == 1.0 {
        return (width, height);
    }
    let fit = |value: f64, max: f64| value.mul_add(scale, 0.0).round().max(1.0).min(max) as u32;
    (fit(w, bounds.max_width), fit(h, bounds.max_height))
}

/// The JPEG qualities to try: `initial`, then 5 lower each step, down to 50.
pub fn quality_steps(initial: u8) -> Vec<u8> {
    let mut steps = Vec::new();
    let mut quality = i32::from(initial);
    while quality >= i32::from(MINIMUM_QUALITY) {
        steps.push(quality as u8);
        quality -= i32::from(QUALITY_STEP);
    }
    steps
}

/// Encodes at the first quality that fits the byte cap, else
/// screenshot_too_large.
pub fn encode_within_byte_cap(
    encode: impl Fn(u8) -> Result<Vec<u8>, String>,
    bounds: &ScreenshotBox,
) -> Result<(Vec<u8>, u8), String> {
    for quality in quality_steps(bounds.quality) {
        let buffer = encode(quality)?;
        if buffer.len() <= bounds.max_bytes {
            return Ok((buffer, quality));
        }
    }
    Err(TOO_LARGE.to_string())
}

pub fn encode_jpeg(image: &RgbImage, quality: u8) -> Result<Vec<u8>, String> {
    let mut output = Vec::new();
    JpegEncoder::new_with_quality(&mut output, quality)
        .encode(
            image.as_raw(),
            image.width(),
            image.height(),
            ExtendedColorType::Rgb8,
        )
        .map_err(|error| error.to_string())?;
    Ok(output)
}

/// A screenshot ready to upload: the image and its thumbnail, both JPEG.
pub struct CompressedScreenshot {
    pub quality: String,
    pub image: Vec<u8>,
    pub thumbnail: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

fn decode(bytes: &[u8]) -> Result<DynamicImage, String> {
    image::load_from_memory(bytes).map_err(|error| {
        let message = error.to_string();
        // memory errors are not "unreadable"
        if message.to_lowercase().contains("memory") || message.to_lowercase().contains("alloc") {
            COMPRESSION_FAILED.to_string()
        } else {
            UNREADABLE.to_string()
        }
    })
}

fn encode_in_box(source: &RgbImage, bounds: &ScreenshotBox) -> Result<(Vec<u8>, u32, u32), String> {
    let (width, height) = fit_size_inside_box(source.width(), source.height(), bounds);
    let resized;
    let image = if (width, height) == (source.width(), source.height()) {
        source
    } else {
        resized = hydra_anim::resize::resize_rgb(source, width, height, FilterType::Lanczos3);
        &resized
    };
    let (buffer, _) = encode_within_byte_cap(|quality| encode_jpeg(image, quality), bounds)?;
    Ok((buffer, width, height))
}

/// Compresses a screenshot for upload in the tier `quality`. Errors are the
/// codes above: unreadable and too large are kept, anything else is
/// screenshot_compression_failed.
pub fn compress_for_upload(original: &[u8], quality: &str) -> Result<CompressedScreenshot, String> {
    let result = (|| {
        let source = decode(original)?.into_rgb8();
        if source.width() == 0 || source.height() == 0 {
            return Err(UNREADABLE.to_string());
        }
        let (image, width, height) = encode_in_box(&source, &tier_box(quality))?;
        drop(source);
        // the thumbnail comes from the encoded upload image, not the original
        let encoded = decode(&image)?.into_rgb8();
        let (thumbnail, _, _) = encode_in_box(&encoded, &THUMBNAIL_BOX)?;
        Ok(CompressedScreenshot {
            quality: quality.to_string(),
            image,
            thumbnail,
            width,
            height,
        })
    })();
    result.map_err(|error| match error.as_str() {
        UNREADABLE | TOO_LARGE | COMPRESSION_FAILED => error,
        other => {
            log::error!("Could not compress a screenshot for upload: {other}");
            COMPRESSION_FAILED.to_string()
        }
    })
}
