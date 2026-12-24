use anyhow::{Context, Result, bail};
use flate2::{Compression, write::ZlibEncoder};
use image::{ImageFormat, ImageReader};
use std::fs::File;
use std::io::{BufReader, Read, Seek, Write};
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

use super::ResolvedPage;

fn format(file: &mut File) -> Result<(&'static str, ImageFormat)> {
    let mut header = [0u8; 16];
    let n = file.read(&mut header)?;
    file.rewind()?;
    let fmt = image::guess_format(&header[..n]).context("unrecognized page image")?;
    let ext = match fmt {
        ImageFormat::Png => "png",
        ImageFormat::Jpeg => "jpg",
        ImageFormat::WebP => "webp",
        _ => bail!("unsupported page image format {fmt:?}"),
    };
    Ok((ext, fmt))
}

fn validate(pages: &[ResolvedPage]) -> Result<()> {
    if pages.is_empty() || pages.len() > 10_000 {
        bail!("book must contain between 1 and 10000 pages");
    }
    Ok(())
}

pub(super) fn write_cbz(file: &mut File, pages: &[ResolvedPage]) -> Result<()> {
    validate(pages)?;
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for (index, page) in pages.iter().enumerate() {
        let mut source = File::open(&page.source).context("open book page")?;
        let (ext, _) = format(&mut source)?;
        zip.start_file(format!("{:05}.{ext}", index + 1), opts)?;
        std::io::copy(&mut source, &mut zip)?;
    }
    zip.finish()?;
    Ok(())
}

pub(super) fn write_pdf(file: &mut File, pages: &[ResolvedPage]) -> Result<()> {
    validate(pages)?;
    let mut offsets = vec![0u64; 3 + pages.len() * 4];
    file.write_all(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n")?;
    fn object(file: &mut File, offsets: &mut [u64], id: usize) -> Result<()> {
        offsets[id] = file.stream_position()?;
        writeln!(file, "{id} 0 obj")?;
        Ok(())
    }
    object(file, &mut offsets, 1)?;
    file.write_all(b"<< /Type /Catalog /Pages 2 0 R >>\nendobj\n")?;
    object(file, &mut offsets, 2)?;
    write!(file, "<< /Type /Pages /Count {} /Kids [", pages.len())?;
    for i in 0..pages.len() {
        write!(file, "{} 0 R ", 3 + i * 4)?;
    }
    file.write_all(b"] >>\nendobj\n")?;
    for (i, page) in pages.iter().enumerate() {
        let mut source = File::open(&page.source).context("open book page")?;
        let (_, fmt) = format(&mut source)?;
        let mut reader = ImageReader::with_format(BufReader::new(source), fmt);
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(32768);
        limits.max_image_height = Some(32768);
        limits.max_alloc = Some(512 * 1024 * 1024);
        reader.limits(limits);
        let image = reader.decode().context("decode book page")?;
        let (w, h) = (image.width(), image.height());
        if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 100_000_000 {
            bail!("book page exceeds pixel limit");
        }
        let scale = (14400.0 / f64::from(w.max(h))).min(0.75);
        let (pw, ph) = (f64::from(w) * scale, f64::from(h) * scale);
        let id = 3 + i * 4;
        object(file, &mut offsets, id)?;
        writeln!(
            file,
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {pw:.4} {ph:.4}] /Resources << /XObject << /Im0 {} 0 R >> >> /Contents {} 0 R >>\nendobj",
            id + 1,
            id + 2
        )?;
        object(file, &mut offsets, id + 1)?;
        writeln!(
            file,
            "<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length {} 0 R >>\nstream",
            id + 3
        )?;
        let start = file.stream_position()?;
        {
            let rgba = image.into_rgba8();
            let mut encoder = ZlibEncoder::new(&mut *file, Compression::fast());
            let mut row = Vec::with_capacity(w as usize * 3);
            for pixels in rgba.rows() {
                row.clear();
                for p in pixels {
                    let alpha = u32::from(p[3]);
                    for &c in &p.0[..3] {
                        row.push(((u32::from(c) * alpha + 255 * (255 - alpha) + 127) / 255) as u8);
                    }
                }
                encoder.write_all(&row)?;
            }
            encoder.finish()?;
        }
        let end = file.stream_position()?;
        if end > super::MAX_ARCHIVE_BYTES {
            bail!("PDF exceeds the configured export limit");
        }
        let length = end - start;
        file.write_all(b"\nendstream\nendobj\n")?;
        object(file, &mut offsets, id + 2)?;
        let content = format!("q\n{pw:.4} 0 0 {ph:.4} 0 0 cm\n/Im0 Do\nQ\n");
        writeln!(file, "<< /Length {} >>\nstream", content.len())?;
        file.write_all(content.as_bytes())?;
        file.write_all(b"endstream\nendobj\n")?;
        object(file, &mut offsets, id + 3)?;
        writeln!(file, "{length}\nendobj")?;
    }
    let xref = file.stream_position()?;
    writeln!(file, "xref\n0 {}\n0000000000 65535 f ", offsets.len())?;
    for offset in offsets.iter().skip(1) {
        if *offset > 9_999_999_999 {
            bail!("PDF exceeds xref offset limit");
        }
        writeln!(file, "{offset:010} 00000 n ")?;
    }
    write!(
        file,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        offsets.len()
    )?;
    file.flush()?;
    Ok(())
}
