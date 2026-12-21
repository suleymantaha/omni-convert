use crate::core::types::{ConversionOptions, FileFormat};
use anyhow::{anyhow, Context, Result};
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, GenericImageView, ImageFormat};
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

pub fn load_and_transform(input: &Path, opts: &ConversionOptions) -> Result<DynamicImage> {
    let mut img = image::open(input)
        .with_context(|| format!("Görsel açılamadı: {}", input.display()))?;

    img = apply_transforms(img, opts);
    Ok(img)
}

pub fn apply_transforms(mut img: DynamicImage, opts: &ConversionOptions) -> DynamicImage {
    match opts.rotate_deg % 360 {
        90 => img = img.rotate90(),
        180 => img = img.rotate180(),
        270 => img = img.rotate270(),
        _ => {}
    }

    if let (Some(mw), Some(mh)) = (opts.resize_max_width, opts.resize_max_height) {
        if mw > 0 && mh > 0 {
            let (w, h) = img.dimensions();
            if w > mw || h > mh {
                img = img.resize(mw, mh, FilterType::Lanczos3);
            }
        }
    } else if let Some(mw) = opts.resize_max_width {
        if mw > 0 && img.width() > mw {
            img = img.resize(mw, u32::MAX, FilterType::Lanczos3);
        }
    } else if let Some(mh) = opts.resize_max_height {
        if mh > 0 && img.height() > mh {
            img = img.resize(u32::MAX, mh, FilterType::Lanczos3);
        }
    }

    if opts.grayscale {
        img = DynamicImage::ImageLuma8(img.to_luma8());
    }

    img
}

pub fn convert_image(
    input: &Path,
    output: &Path,
    target: FileFormat,
    opts: &ConversionOptions,
) -> Result<()> {
    let img = load_and_transform(input, opts)?;
    save_image(&img, output, target, opts.jpeg_quality)
}

pub fn save_image(
    img: &DynamicImage,
    output: &Path,
    target: FileFormat,
    jpeg_quality: u8,
) -> Result<()> {
    if let Some(parent) = output.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    match target {
        FileFormat::Jpg => {
            let rgb = img.to_rgb8();
            let file = File::create(output)
                .with_context(|| format!("Çıktı oluşturulamadı: {}", output.display()))?;
            let writer = BufWriter::new(file);
            let mut enc = JpegEncoder::new_with_quality(writer, jpeg_quality.clamp(10, 100));
            enc.encode_image(&DynamicImage::ImageRgb8(rgb))
                .context("JPEG kodlanamadı")?;
            Ok(())
        }
        FileFormat::Png => {
            img.save_with_format(output, ImageFormat::Png)
                .context("PNG kaydedilemedi")?;
            Ok(())
        }
        FileFormat::Webp => {
            img.save_with_format(output, ImageFormat::WebP)
                .context("WebP kaydedilemedi")?;
            Ok(())
        }
        FileFormat::Bmp => {
            img.to_rgb8()
                .save_with_format(output, ImageFormat::Bmp)
                .context("BMP kaydedilemedi")?;
            Ok(())
        }
        FileFormat::Tiff => {
            img.save_with_format(output, ImageFormat::Tiff)
                .context("TIFF kaydedilemedi")?;
            Ok(())
        }
        FileFormat::Gif => {
            img.save_with_format(output, ImageFormat::Gif)
                .context("GIF kaydedilemedi")?;
            Ok(())
        }
        FileFormat::Ico => {
            let (w, h) = img.dimensions();
            let ico_img = if w > 256 || h > 256 {
                img.resize_exact(256, 256, FilterType::Lanczos3)
            } else {
                img.clone()
            };
            ico_img
                .save_with_format(output, ImageFormat::Ico)
                .context("ICO kaydedilemedi")?;
            Ok(())
        }
        _ => Err(anyhow!("Desteklenmeyen görsel hedefi: {:?}", target)),
    }
}

pub fn image_to_jpeg_bytes(img: &DynamicImage, quality: u8) -> Result<Vec<u8>> {
    let rgb = img.to_rgb8();
    let mut buf = Vec::new();
    let mut enc = JpegEncoder::new_with_quality(&mut buf, quality.clamp(10, 100));
    enc.encode_image(&DynamicImage::ImageRgb8(rgb))
        .context("JPEG byte dönüşümü başarısız")?;
    Ok(buf)
}

pub fn image_dimensions(path: &Path) -> Result<(u32, u32)> {
    image::image_dimensions(path).context("Görsel boyutu okunamadı")
}
