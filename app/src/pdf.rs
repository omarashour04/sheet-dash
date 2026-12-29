//! A small PDF writer for pictures of the dashboard. JPEG data goes in as it is.

use std::io::Write;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Paper {
    A4,
    A3,
    /// One page as long as the dashboard.
    Long,
}

const MARGIN: f64 = 24.0;
const GAP: f64 = 10.0;
/// The longest side a PDF page may have.
const LIMIT: f64 = 14_400.0;

/// Where one picture goes on a page, in points from the bottom left.
struct Placed {
    image: usize,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

struct Page {
    width: f64,
    height: f64,
    placed: Vec<Placed>,
}

/// The pixel size written in a JPEG's frame header.
fn jpeg_size(data: &[u8]) -> Option<(u32, u32)> {
    let mut at = 2;
    while at + 9 < data.len() {
        if data[at] != 0xFF {
            return None;
        }
        let marker = data[at + 1];
        let length = u16::from_be_bytes([data[at + 2], data[at + 3]]) as usize;
        if (0xC0..=0xC3).contains(&marker) {
            let height = u16::from_be_bytes([data[at + 5], data[at + 6]]) as u32;
            let width = u16::from_be_bytes([data[at + 7], data[at + 8]]) as u32;
            return Some((width, height));
        }
        at += 2 + length;
    }
    None
}

/// Puts the pictures on pages, in order, without cutting any in two.
fn lay_out(sizes: &[(u32, u32)], paper: Paper) -> Vec<Page> {
    let (width, height) = match paper {
        Paper::A4 => (842.0, 595.0),
        Paper::A3 => (1191.0, 842.0),
        Paper::Long => (842.0, 0.0),
    };
    let column = width - 2.0 * MARGIN;
    let tall = |&(w, h): &(u32, u32)| column * f64::from(h) / f64::from(w.max(1));
    if paper == Paper::Long {
        let total: f64 = sizes.iter().map(tall).sum::<f64>() + GAP * sizes.len().saturating_sub(1) as f64 + 2.0 * MARGIN;
        let shrink = (LIMIT / total).min(1.0);
        let mut page = Page { width: width * shrink, height: total * shrink, placed: Vec::new() };
        let mut top = MARGIN;
        for (image, size) in sizes.iter().enumerate() {
            let h = tall(size);
            page.placed.push(Placed { image, x: MARGIN * shrink, y: (total - top - h) * shrink, width: column * shrink, height: h * shrink });
            top += h + GAP;
        }
        return vec![page];
    }
    let room = height - 2.0 * MARGIN;
    let mut pages: Vec<Page> = Vec::new();
    let mut top = 0.0;
    for (image, size) in sizes.iter().enumerate() {
        let shrink = (room / tall(size)).min(1.0);
        let (w, h) = (column * shrink, tall(size) * shrink);
        if pages.is_empty() || top + h > room {
            pages.push(Page { width, height, placed: Vec::new() });
            top = 0.0;
        }
        if let Some(page) = pages.last_mut() {
            page.placed.push(Placed { image, x: (width - w) / 2.0, y: height - MARGIN - top - h, width: w, height: h });
        }
        top += h + GAP;
    }
    pages
}

/// The whole document. `background` fills each page, so it matches the dashboard's own colour.
pub fn build(pictures: &[Vec<u8>], paper: Paper, background: [u8; 3]) -> Option<Vec<u8>> {
    let sizes: Vec<(u32, u32)> = pictures.iter().map(|p| jpeg_size(p)).collect::<Option<_>>()?;
    let pages = lay_out(&sizes, paper);
    // Objects: 1 the catalogue, 2 the page list, then the pictures, then a page and its drawing each.
    let first_page = 3 + pictures.len();
    let mut out: Vec<u8> = b"%PDF-1.5\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::new();
    let mut object = |out: &mut Vec<u8>, body: &[u8]| {
        offsets.push(out.len());
        let number = offsets.len();
        let _ = write!(out, "{number} 0 obj\n");
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    };
    let stream = |head: String, data: &[u8]| {
        let mut body = format!("<< {head} /Length {} >>\nstream\n", data.len()).into_bytes();
        body.extend_from_slice(data);
        body.extend_from_slice(b"\nendstream");
        body
    };
    object(&mut out, b"<< /Type /Catalog /Pages 2 0 R >>");
    let kids: String = (0..pages.len()).map(|i| format!("{} 0 R ", first_page + 2 * i)).collect();
    object(&mut out, format!("<< /Type /Pages /Kids [ {kids}] /Count {} >>", pages.len()).as_bytes());
    for (jpeg, (w, h)) in pictures.iter().zip(&sizes) {
        let head = format!("/Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode");
        object(&mut out, &stream(head, jpeg));
    }
    let shade = background.map(|c| f64::from(c) / 255.0);
    for (i, page) in pages.iter().enumerate() {
        let names: String = page.placed.iter().map(|p| format!("/I{} {} 0 R ", p.image, 3 + p.image)).collect();
        let head = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.2} {:.2}] /Resources << /XObject << {names}>> >> /Contents {} 0 R >>",
            page.width,
            page.height,
            first_page + 2 * i + 1
        );
        object(&mut out, head.as_bytes());
        let mut drawing = format!("{:.3} {:.3} {:.3} rg 0 0 {:.2} {:.2} re f\n", shade[0], shade[1], shade[2], page.width, page.height);
        for p in &page.placed {
            drawing += &format!("q {:.2} 0 0 {:.2} {:.2} {:.2} cm /I{} Do Q\n", p.width, p.height, p.x, p.y, p.image);
        }
        object(&mut out, &stream(String::new(), drawing.as_bytes()));
    }
    let table = out.len();
    let count = offsets.len() + 1;
    let _ = write!(out, "xref\n0 {count}\n0000000000 65535 f \n");
    for offset in offsets {
        let _ = write!(out, "{offset:010} 00000 n \n");
    }
    let _ = write!(out, "trailer\n<< /Size {count} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n");
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only the frame header is real; no reader is asked to draw it.
    fn jpeg(width: u16, height: u16) -> Vec<u8> {
        let mut data = vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x0B, 8];
        data.extend_from_slice(&height.to_be_bytes());
        data.extend_from_slice(&width.to_be_bytes());
        data.extend_from_slice(&[1, 1, 0x11, 0, 0xFF, 0xD9]);
        data
    }

    #[test]
    fn pages_hold_whole_pictures() {
        let pictures = [jpeg(1000, 200), jpeg(1000, 400), jpeg(1000, 400)];
        let sizes: Vec<_> = pictures.iter().map(|p| jpeg_size(p).unwrap()).collect();
        assert_eq!(sizes[1], (1000, 400));
        let pages = lay_out(&sizes, Paper::A4);
        assert_eq!(pages.len(), 2, "the third picture starts a new page");
        assert!(pages.iter().flat_map(|p| &p.placed).all(|p| p.y >= MARGIN - 0.01));
        assert_eq!(lay_out(&sizes, Paper::Long).len(), 1);

        let pdf = build(&pictures, Paper::A4, [255, 255, 255]).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.starts_with("%PDF-1.5") && text.ends_with("%%EOF\n"));
        // Every entry of the cross-reference table points at its object.
        let start: usize = text.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
        assert!(pdf[start..].starts_with(b"xref"));
        let entries = pdf[start..].split(|&b| b == b'\n').skip(3).take_while(|l| l.ends_with(b"n "));
        for (i, line) in entries.enumerate() {
            let at: usize = std::str::from_utf8(&line[..10]).unwrap().parse().unwrap();
            assert!(pdf[at..].starts_with(format!("{} 0 obj", i + 1).as_bytes()));
        }
    }
}
