//! The dashboard as a PowerPoint deck: a title, then one slide for each card, as a picture.
//! A .pptx is a zip of XML parts; this writes the fewest PowerPoint accepts.

use std::fs::File;
use std::io::{Cursor, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

/// A 16:9 slide in English Metric Units.
const WIDE: i64 = 12_192_000;
const HIGH: i64 = 6_858_000;
const MARGIN: i64 = 457_200;

/// A captured card: PNG bytes and its size in pixels.
pub struct Picture {
    pub png: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

const NS: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#;
const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const TREE: &str = r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>"#;

fn escape(s: &str) -> String {
    s.chars().filter(|&c| !c.is_control()).map(|c| match c {
        '&' => "&amp;".to_string(),
        '<' => "&lt;".to_string(),
        '>' => "&gt;".to_string(),
        '"' => "&quot;".to_string(),
        c => c.to_string(),
    }).collect()
}

fn relationships(list: &[(usize, &str, String)]) -> String {
    let items: String = list.iter().map(|(id, kind, target)| format!(r#"<Relationship Id="rId{id}" Type="{REL}/{kind}" Target="{target}"/>"#)).collect();
    format!(r#"{HEAD}<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{items}</Relationships>"#)
}

fn slide(shapes: &str) -> String {
    format!(r#"{HEAD}<p:sld {NS}><p:cSld><p:spTree>{TREE}{shapes}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"#)
}

fn title_shape(title: &str, rtl: bool) -> String {
    let rtl = if rtl { r#" rtl="1""# } else { "" };
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="2" name="Title"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="{MARGIN}" y="2514600"/><a:ext cx="{}" cy="1828800"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr><p:txBody><a:bodyPr wrap="square" anchor="ctr"><a:normAutofit/></a:bodyPr><a:lstStyle/><a:p><a:pPr algn="ctr"{rtl}/><a:r><a:rPr lang="en-US" sz="4000" b="1"/><a:t>{}</a:t></a:r></a:p></p:txBody></p:sp>"#,
        WIDE - 2 * MARGIN,
        escape(title)
    )
}

/// The picture, as large as fits inside the margins without stretching.
fn picture_shape(picture: &Picture) -> String {
    let (room_x, room_y) = ((WIDE - 2 * MARGIN) as f64, (HIGH - 2 * MARGIN) as f64);
    let (w, h) = (f64::from(picture.width.max(1)), f64::from(picture.height.max(1)));
    let scale = (room_x / w).min(room_y / h);
    let (cx, cy) = ((w * scale) as i64, (h * scale) as i64);
    let (x, y) = ((WIDE - cx) / 2, (HIGH - cy) / 2);
    format!(
        r#"<p:pic><p:nvPicPr><p:cNvPr id="3" name="Card"/><p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed="rId2"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr></p:pic>"#
    )
}

/// `background` is the dashboard's page colour, so the slides match the pictures on them.
fn theme([r, g, b]: [u8; 3]) -> String {
    let page = format!("{r:02X}{g:02X}{b:02X}");
    let light = u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114 > 140_000;
    let ink = if light { "1C2B33" } else { "F4EFE2" };
    let colours: String = [("dk1", ink), ("lt1", "FFFFFF"), ("dk2", "1F3A44"), ("lt2", page.as_str()), ("accent1", "3D66B0"), ("accent2", "C25A2C"), ("accent3", "008768"), ("accent4", "B5830A"), ("accent5", "A44A72"), ("accent6", "596970"), ("hlink", "3D66B0"), ("folHlink", "A44A72")]
        .iter()
        .map(|(name, rgb)| format!(r#"<a:{name}><a:srgbClr val="{rgb}"/></a:{name}>"#))
        .collect();
    let font = r#"<a:latin typeface="Segoe UI"/><a:ea typeface=""/><a:cs typeface="Segoe UI"/>"#;
    let fill = r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#.repeat(3);
    let line = r#"<a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln>"#.repeat(3);
    let effect = r#"<a:effectStyle><a:effectLst/></a:effectStyle>"#.repeat(3);
    format!(
        r#"{HEAD}<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="sheet-dash"><a:themeElements><a:clrScheme name="sheet-dash">{colours}</a:clrScheme><a:fontScheme name="sheet-dash"><a:majorFont>{font}</a:majorFont><a:minorFont>{font}</a:minorFont></a:fontScheme><a:fmtScheme name="sheet-dash"><a:fillStyleLst>{fill}</a:fillStyleLst><a:lnStyleLst>{line}</a:lnStyleLst><a:effectStyleLst>{effect}</a:effectStyleLst><a:bgFillStyleLst>{fill}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>"#
    )
}

/// Every part of the package, by its path inside the zip.
fn parts(title: &str, rtl: bool, background: [u8; 3], pictures: &[Picture]) -> Vec<(String, Vec<u8>)> {
    let slides = pictures.len() + 1;
    let kind = "application/vnd.openxmlformats-officedocument";
    let overrides: String = (1..=slides).map(|n| format!(r#"<Override PartName="/ppt/slides/slide{n}.xml" ContentType="{kind}.presentationml.slide+xml"/>"#)).collect();
    let types = format!(
        r#"{HEAD}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Default Extension="png" ContentType="image/png"/><Override PartName="/ppt/presentation.xml" ContentType="{kind}.presentationml.presentation.main+xml"/><Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="{kind}.presentationml.slideMaster+xml"/><Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="{kind}.presentationml.slideLayout+xml"/><Override PartName="/ppt/theme/theme1.xml" ContentType="{kind}.theme+xml"/>{overrides}</Types>"#
    );
    let ids: String = (1..=slides).map(|n| format!(r#"<p:sldId id="{}" r:id="rId{}"/>"#, 255 + n, n + 2)).collect();
    let presentation = format!(
        r#"{HEAD}<p:presentation {NS}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx="{WIDE}" cy="{HIGH}"/><p:notesSz cx="{HIGH}" cy="9144000"/></p:presentation>"#
    );
    let mut presentation_rels = vec![(1, "slideMaster", "slideMasters/slideMaster1.xml".to_string()), (2, "theme", "theme/theme1.xml".to_string())];
    presentation_rels.extend((1..=slides).map(|n| (n + 2, "slide", format!("slides/slide{n}.xml"))));
    let master = format!(
        r#"{HEAD}<p:sldMaster {NS}><p:cSld><p:bg><p:bgPr><a:solidFill><a:schemeClr val="bg2"/></a:solidFill><a:effectLst/></p:bgPr></p:bg><p:spTree>{TREE}</p:spTree></p:cSld><p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/><p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst></p:sldMaster>"#
    );
    let layout = format!(r#"{HEAD}<p:sldLayout {NS} type="blank"><p:cSld name="Blank"><p:spTree>{TREE}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#);
    let to_layout = (1, "slideLayout", "../slideLayouts/slideLayout1.xml".to_string());

    let mut out: Vec<(String, Vec<u8>)> = [
        ("[Content_Types].xml", types),
        ("_rels/.rels", relationships(&[(1, "officeDocument", "ppt/presentation.xml".into())])),
        ("ppt/presentation.xml", presentation),
        ("ppt/_rels/presentation.xml.rels", relationships(&presentation_rels)),
        ("ppt/slideMasters/slideMaster1.xml", master),
        ("ppt/slideMasters/_rels/slideMaster1.xml.rels", relationships(&[to_layout.clone(), (2, "theme", "../theme/theme1.xml".into())])),
        ("ppt/slideLayouts/slideLayout1.xml", layout),
        ("ppt/slideLayouts/_rels/slideLayout1.xml.rels", relationships(&[(1, "slideMaster", "../slideMasters/slideMaster1.xml".into())])),
        ("ppt/theme/theme1.xml", theme(background)),
        ("ppt/slides/slide1.xml", slide(&title_shape(title, rtl))),
        ("ppt/slides/_rels/slide1.xml.rels", relationships(std::slice::from_ref(&to_layout))),
    ]
    .into_iter()
    .map(|(path, xml)| (path.to_string(), xml.into_bytes()))
    .collect();
    for (i, picture) in pictures.iter().enumerate() {
        let n = i + 2;
        out.push((format!("ppt/slides/slide{n}.xml"), slide(&picture_shape(picture)).into_bytes()));
        let rels = relationships(&[to_layout.clone(), (2, "image", format!("../media/image{n}.png"))]);
        out.push((format!("ppt/slides/_rels/slide{n}.xml.rels"), rels.into_bytes()));
        out.push((format!("ppt/media/image{n}.png"), picture.png.clone()));
    }
    out
}

pub fn write(target: &Path, title: &str, rtl: bool, background: [u8; 3], pictures: &[Picture]) -> std::io::Result<()> {
    // Built in memory first, so a failure leaves no half a file behind.
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (path, bytes) in parts(title, rtl, background, pictures) {
        zip.start_file(path, options)?;
        zip.write_all(&bytes)?;
    }
    let bytes = zip.finish()?.into_inner();
    File::create(target)?.write_all(&bytes)
}
