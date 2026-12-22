use crate::converters::ooxml_reader::SheetData;
use crate::core::types::SlideAspect;
use anyhow::{Context, Result};
use rust_xlsxwriter::{Color, Format, Workbook};
use std::fs::File;
use std::io::Write;
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

/// Slayt içindeki düzenlenebilir metin kutusu (koordinatlar punto/pt cinsinden)
#[derive(Debug, Clone)]
pub struct SlideTextBox {
    pub x_pt: f64,
    pub y_pt: f64,
    pub w_pt: f64,
    pub h_pt: f64,
    pub lines: Vec<SlideTextLine>,
}

#[derive(Debug, Clone)]
pub struct SlideTextRun {
    pub text: String,
    pub font_size_pt: f64,
    pub bold: bool,
    pub italic: bool,
    pub color_hex: String, // "RRGGBB"
    pub font_name: String,
}

#[derive(Debug, Clone)]
pub struct SlideTextLine {
    pub text: String,
    pub font_size_pt: f64,
    pub bold: bool,
    pub italic: bool,
    pub color_hex: String, // "RRGGBB"
    pub font_name: String,
    /// Satır içi farklı stiller (kalın/italik/renk); boşsa yukarıdaki alanlar tek run olarak kullanılır
    pub runs: Vec<SlideTextRun>,
}

#[derive(Debug, Clone)]
pub struct SlideSpec {
    /// Opsiyonel arka plan / tam slayt görseli (PNG veya JPG byte'ları)
    pub image_bytes: Option<Vec<u8>>,
    pub image_ext: &'static str, // "png" veya "jpg"
    pub image_width_px: u32,
    pub image_height_px: u32,
    /// Düzenlenebilir metin kutuları
    pub text_boxes: Vec<SlideTextBox>,
    /// Konuşmacı notları (aranabilir tam metin)
    pub notes_text: String,
    /// Kaynak sayfa boyutu (punto, 1 inch = 72 pt)
    pub source_w_pt: f64,
    pub source_h_pt: f64,
}

const EMU_PER_PT: f64 = 12_700.0;

pub fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) < 0x20 => {} // XML 1.0 geçersiz kontrol karakterleri
            _ => out.push(c),
        }
    }
    out
}

/// Saf Rust OOXML PPTX üretici (PowerPoint 2016/2019/365 & LibreOffice uyumlu)
pub fn write_pptx(output: &Path, slides: &[SlideSpec], aspect: SlideAspect) -> Result<()> {
    if let Some(parent) = output.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let (base_w_pt, base_h_pt) = match aspect {
        SlideAspect::Widescreen16x9 => (960.0, 540.0), // 13.333" x 7.5"
        SlideAspect::Standard4x3 => (720.0, 540.0),    // 10" x 7.5"
        SlideAspect::Auto => {
            if let Some(first) = slides.first() {
                let w = if first.source_w_pt > 10.0 {
                    first.source_w_pt
                } else {
                    720.0
                };
                let h = if first.source_h_pt > 10.0 {
                    first.source_h_pt
                } else {
                    540.0
                };
                // PowerPoint maksimum slayt boyutu 56" = 4032 pt
                let scale = (4000.0 / w.max(h)).min(1.0);
                (w * scale, h * scale)
            } else {
                (960.0, 540.0)
            }
        }
    };

    let slide_cx = (base_w_pt * EMU_PER_PT).round() as i64;
    let slide_cy = (base_h_pt * EMU_PER_PT).round() as i64;

    let file = File::create(output)
        .with_context(|| format!("PPTX dosyası oluşturulamadı: {}", output.display()))?;
    let mut zip = ZipWriter::new(file);
    let opts_deflate = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let opts_store = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);

    let has_any_notes = slides.iter().any(|s| !s.notes_text.trim().is_empty());

    // 1. [Content_Types].xml
    let mut content_types = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Default Extension="png" ContentType="image/png"/>
  <Default Extension="jpg" ContentType="image/jpeg"/>
  <Default Extension="jpeg" ContentType="image/jpeg"/>
  <Override PartName="/ppt/presentation.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presentation.main+xml"/>
  <Override PartName="/ppt/slideMasters/slideMaster1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideMaster+xml"/>
  <Override PartName="/ppt/slideLayouts/slideLayout1.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.slideLayout+xml"/>
  <Override PartName="/ppt/theme/theme1.xml" ContentType="application/vnd.openxmlformats-officedocument.theme+xml"/>
  <Override PartName="/ppt/presProps.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.presProps+xml"/>
  <Override PartName="/ppt/viewProps.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.viewProps+xml"/>
  <Override PartName="/ppt/tableStyles.xml" ContentType="application/vnd.openxmlformats-officedocument.presentationml.tableStyles+xml"/>
  <Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>
  <Override PartName="/docProps/app.xml" ContentType="application/vnd.openxmlformats-officedocument.extended-properties+xml"/>
"#,
    );
    if has_any_notes {
        content_types.push_str(
            "  <Override PartName=\"/ppt/theme/theme2.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.theme+xml\"/>\n  <Override PartName=\"/ppt/notesMasters/notesMaster1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.notesMaster+xml\"/>\n",
        );
    }
    for (i, s) in slides.iter().enumerate() {
        let idx = i + 1;
        content_types.push_str(&format!(
            "  <Override PartName=\"/ppt/slides/slide{idx}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/>\n"
        ));
        if !s.notes_text.trim().is_empty() {
            content_types.push_str(&format!(
                "  <Override PartName=\"/ppt/notesSlides/notesSlide{idx}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml\"/>\n"
            ));
        }
    }
    content_types.push_str("</Types>");
    zip_write_str(&mut zip, "[Content_Types].xml", &content_types, opts_deflate)?;

    // 2. _rels/.rels
    zip_write_str(
        &mut zip,
        "_rels/.rels",
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="ppt/presentation.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/>
  <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/extended-properties" Target="docProps/app.xml"/>
</Relationships>"#,
        opts_deflate,
    )?;

    // 3. docProps
    let now_iso = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    let core_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:dcterms="http://purl.org/dc/terms/" xmlns:dcmitype="http://purl.org/dc/dcmitype/" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">
  <dc:title>OmniConvert Sunum</dc:title>
  <dc:creator>OmniConvert</dc:creator>
  <cp:revision>1</cp:revision>
  <dcterms:created xsi:type="dcterms:W3CDTF">{now_iso}</dcterms:created>
  <dcterms:modified xsi:type="dcterms:W3CDTF">{now_iso}</dcterms:modified>
</cp:coreProperties>"#
    );
    zip_write_str(&mut zip, "docProps/core.xml", &core_xml, opts_deflate)?;
    zip_write_str(
        &mut zip,
        "docProps/app.xml",
        &format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties">
  <Application>OmniConvert</Application>
  <Slides>{}</Slides>
</Properties>"#,
            slides.len()
        ),
        opts_deflate,
    )?;

    // 4. ppt/presentation.xml & ppt/_rels/presentation.xml.rels
    let mut sld_id_list = String::new();
    let mut pres_rels = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="slideMasters/slideMaster1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="theme/theme1.xml"/>
  <Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/presProps" Target="presProps.xml"/>
  <Relationship Id="rId5" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/viewProps" Target="viewProps.xml"/>
  <Relationship Id="rId6" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/tableStyles" Target="tableStyles.xml"/>
"#,
    );
    if has_any_notes {
        pres_rels.push_str(
            "  <Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesMaster\" Target=\"notesMasters/notesMaster1.xml\"/>\n",
        );
    }
    for i in 0..slides.len() {
        let idx = i + 1;
        let rid = i + 10;
        let sld_id = 256 + i;
        sld_id_list.push_str(&format!(
            "    <p:sldId id=\"{sld_id}\" r:id=\"rId{rid}\"/>\n"
        ));
        pres_rels.push_str(&format!(
            "  <Relationship Id=\"rId{rid}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide\" Target=\"slides/slide{idx}.xml\"/>\n"
        ));
    }
    pres_rels.push_str("</Relationships>");

    let sld_type_attr = match aspect {
        SlideAspect::Standard4x3 => " type=\"screen4x3\"",
        SlideAspect::Widescreen16x9 => " type=\"screen16x9\"",
        SlideAspect::Auto => "",
    };
    let notes_master_block = if has_any_notes {
        "  <p:notesMasterIdLst>\n    <p:notesMasterId r:id=\"rId3\"/>\n  </p:notesMasterIdLst>\n"
    } else {
        ""
    };
    let presentation_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:presentation xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" saveSubsetFonts="1">
  <p:sldMasterIdLst>
    <p:sldMasterId id="2147483648" r:id="rId1"/>
  </p:sldMasterIdLst>
{notes_master_block}  <p:sldIdLst>
{sld_id_list}  </p:sldIdLst>
  <p:sldSz cx="{slide_cx}" cy="{slide_cy}"{sld_type_attr}/>
  <p:notesSz cx="6858000" cy="9144000"/>
  <p:defaultTextStyle>
    <a:defPPr><a:defRPr lang="tr-TR"/></a:defPPr>
  </p:defaultTextStyle>
</p:presentation>"#
    );
    zip_write_str(&mut zip, "ppt/presentation.xml", &presentation_xml, opts_deflate)?;
    zip_write_str(&mut zip, "ppt/_rels/presentation.xml.rels", &pres_rels, opts_deflate)?;

    // 5. theme / presProps / viewProps / tableStyles / slideMaster / slideLayout / notesMaster
    zip_write_str(&mut zip, "ppt/theme/theme1.xml", PPTX_THEME_XML, opts_deflate)?;
    zip_write_str(&mut zip, "ppt/presProps.xml", PPTX_PRES_PROPS_XML, opts_deflate)?;
    zip_write_str(&mut zip, "ppt/viewProps.xml", PPTX_VIEW_PROPS_XML, opts_deflate)?;
    zip_write_str(&mut zip, "ppt/tableStyles.xml", PPTX_TABLE_STYLES_XML, opts_deflate)?;
    zip_write_str(
        &mut zip,
        "ppt/slideMasters/slideMaster1.xml",
        PPTX_SLIDE_MASTER_XML,
        opts_deflate,
    )?;
    zip_write_str(
        &mut zip,
        "ppt/slideMasters/_rels/slideMaster1.xml.rels",
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme1.xml"/>
</Relationships>"#,
        opts_deflate,
    )?;
    zip_write_str(
        &mut zip,
        "ppt/slideLayouts/slideLayout1.xml",
        PPTX_SLIDE_LAYOUT_XML,
        opts_deflate,
    )?;
    zip_write_str(
        &mut zip,
        "ppt/slideLayouts/_rels/slideLayout1.xml.rels",
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideMaster" Target="../slideMasters/slideMaster1.xml"/>
</Relationships>"#,
        opts_deflate,
    )?;
    if has_any_notes {
        zip_write_str(&mut zip, "ppt/theme/theme2.xml", PPTX_THEME_XML, opts_deflate)?;
        zip_write_str(
            &mut zip,
            "ppt/notesMasters/notesMaster1.xml",
            PPTX_NOTES_MASTER_XML,
            opts_deflate,
        )?;
        zip_write_str(
            &mut zip,
            "ppt/notesMasters/_rels/notesMaster1.xml.rels",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/theme" Target="../theme/theme2.xml"/>
</Relationships>"#,
            opts_deflate,
        )?;
    }

    // 6. Slaytlar, medyalar, konuşmacı notları
    for (i, slide) in slides.iter().enumerate() {
        let idx = i + 1;
        let has_img = slide.image_bytes.is_some();
        let has_notes = !slide.notes_text.trim().is_empty();

        let src_w = if slide.source_w_pt > 10.0 {
            slide.source_w_pt
        } else {
            base_w_pt
        };
        let src_h = if slide.source_h_pt > 10.0 {
            slide.source_h_pt
        } else {
            base_h_pt
        };
        let fit_scale = (base_w_pt / src_w).min(base_h_pt / src_h);
        let fit_w_pt = src_w * fit_scale;
        let fit_h_pt = src_h * fit_scale;
        let off_x_pt = (base_w_pt - fit_w_pt) / 2.0;
        let off_y_pt = (base_h_pt - fit_h_pt) / 2.0;

        let mut sp_tree = String::new();
        let mut shape_id = 2u32;

        // Arka plan veya tam slayt görseli
        if let Some(ref bytes) = slide.image_bytes {
            let media_name = format!("slide{idx}.{}", slide.image_ext);
            zip.start_file(format!("ppt/media/{media_name}"), opts_store)?;
            zip.write_all(bytes)?;

            let img_ratio = if slide.image_height_px > 0 && slide.image_width_px > 0 {
                slide.image_width_px as f64 / slide.image_height_px as f64
            } else {
                src_w / src_h
            };
            let box_ratio = base_w_pt / base_h_pt;
            let (pw_pt, ph_pt, px_pt, py_pt) = if img_ratio > box_ratio {
                let w = base_w_pt;
                let h = w / img_ratio;
                (w, h, 0.0, (base_h_pt - h) / 2.0)
            } else {
                let h = base_h_pt;
                let w = h * img_ratio;
                (w, h, (base_w_pt - w) / 2.0, 0.0)
            };

            let x = (px_pt * EMU_PER_PT).round() as i64;
            let y = (py_pt * EMU_PER_PT).round() as i64;
            let cx = (pw_pt * EMU_PER_PT).round() as i64;
            let cy = (ph_pt * EMU_PER_PT).round() as i64;

            sp_tree.push_str(&format!(
                r#"      <p:pic>
        <p:nvPicPr>
          <p:cNvPr id="{shape_id}" name="Image {idx}"/>
          <p:cNvPicPr><a:picLocks noChangeAspect="1"/></p:cNvPicPr>
          <p:nvPr/>
        </p:nvPicPr>
        <p:blipFill>
          <a:blip r:embed="rId2"/>
          <a:stretch><a:fillRect/></a:stretch>
        </p:blipFill>
        <p:spPr>
          <a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm>
          <a:prstGeom prst="rect"><a:avLst/></a:prstGeom>
        </p:spPr>
      </p:pic>
"#
            ));
            shape_id += 1;
        }

        // Düzenlenebilir metin kutuları
        for tb in &slide.text_boxes {
            if tb.lines.is_empty() {
                continue;
            }
            let raw_x_pt = (off_x_pt + tb.x_pt * fit_scale).max(0.0);
            let raw_y_pt = (off_y_pt + tb.y_pt * fit_scale).max(0.0);
            let raw_w_pt = (tb.w_pt * fit_scale).max(20.0);
            let raw_h_pt = (tb.h_pt * fit_scale).max(14.0);

            // Font metrik farkı yüzünden erken satır kırılmasını önlemek için güvenli sağ marj
            let pad_w_pt = (raw_w_pt * 0.14).max(16.0);
            let final_w_pt = (raw_w_pt + pad_w_pt).min((base_w_pt - raw_x_pt).max(raw_w_pt));
            let final_h_pt = (raw_h_pt * 1.12).max(raw_h_pt + 4.0);

            let x = (raw_x_pt * EMU_PER_PT).round() as i64;
            let y = (raw_y_pt * EMU_PER_PT).round() as i64;
            let cx = (final_w_pt * EMU_PER_PT).round() as i64;
            let cy = (final_h_pt * EMU_PER_PT).round() as i64;

            let mut paras_xml = String::new();
            for line in &tb.lines {
                let mut runs_xml = String::new();
                if !line.runs.is_empty() {
                    for run in &line.runs {
                        if run.text.is_empty() {
                            continue;
                        }
                        let sz = ((run.font_size_pt * fit_scale).clamp(6.0, 96.0) * 100.0).round() as i64;
                        let b_attr = if run.bold { " b=\"1\"" } else { "" };
                        let i_attr = if run.italic { " i=\"1\"" } else { "" };
                        let color = sanitize_hex_color(&run.color_hex);
                        let font = xml_escape(&clean_font_name(&run.font_name));
                        let txt = xml_escape(&run.text);
                        runs_xml.push_str(&format!(
                            r#"              <a:r>
                <a:rPr lang="tr-TR" sz="{sz}"{b_attr}{i_attr} dirty="0">
                  <a:solidFill><a:srgbClr val="{color}"/></a:solidFill>
                  <a:latin typeface="{font}"/>
                </a:rPr>
                <a:t>{txt}</a:t>
              </a:r>
"#
                        ));
                    }
                } else {
                    let sz = ((line.font_size_pt * fit_scale).clamp(6.0, 96.0) * 100.0).round() as i64;
                    let b_attr = if line.bold { " b=\"1\"" } else { "" };
                    let i_attr = if line.italic { " i=\"1\"" } else { "" };
                    let color = sanitize_hex_color(&line.color_hex);
                    let font = xml_escape(&clean_font_name(&line.font_name));
                    let txt = xml_escape(&line.text);
                    runs_xml.push_str(&format!(
                        r#"              <a:r>
                <a:rPr lang="tr-TR" sz="{sz}"{b_attr}{i_attr} dirty="0">
                  <a:solidFill><a:srgbClr val="{color}"/></a:solidFill>
                  <a:latin typeface="{font}"/>
                </a:rPr>
                <a:t>{txt}</a:t>
              </a:r>
"#
                    ));
                }

                paras_xml.push_str(&format!(
                    r#"            <a:p>
              <a:pPr algn="l"><a:lnSpc><a:spcPct val="108000"/></a:lnSpc><a:spcBef><a:spcPts val="0"/></a:spcBef><a:spcAft><a:spcPts val="0"/></a:spcAft></a:pPr>
{runs_xml}            </a:p>
"#
                ));
            }

            let is_single_short = tb.lines.len() == 1 && tb.lines[0].text.chars().count() <= 45;
            let wrap_attr = if is_single_short { "none" } else { "square" };

            sp_tree.push_str(&format!(
                r#"      <p:sp>
        <p:nvSpPr>
          <p:cNvPr id="{shape_id}" name="TextBox {shape_id}"/>
          <p:cNvSpPr txBox="1"/>
          <p:nvPr/>
        </p:nvSpPr>
        <p:spPr>
          <a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm>
          <a:prstGeom prst="rect"><a:avLst/></a:prstGeom>
          <a:noFill/>
        </p:spPr>
        <p:txBody>
          <a:bodyPr wrap="{wrap_attr}" lIns="0" rIns="0" tIns="0" bIns="0" anchor="t">
            <a:noAutofit/>
          </a:bodyPr>
          <a:lstStyle/>
{paras_xml}        </p:txBody>
      </p:sp>
"#
            ));
            shape_id += 1;
        }

        let slide_xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:cSld>
    <p:bg>
      <p:bgPr>
        <a:solidFill><a:srgbClr val="FFFFFF"/></a:solidFill>
        <a:effectLst/>
      </p:bgPr>
    </p:bg>
    <p:spTree>
      <p:nvGrpSpPr>
        <p:cNvPr id="1" name=""/>
        <p:cNvGrpSpPr/>
        <p:nvPr/>
      </p:nvGrpSpPr>
      <p:grpSpPr>
        <a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm>
      </p:grpSpPr>
{sp_tree}    </p:spTree>
  </p:cSld>
  <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>
</p:sld>"#
        );
        zip_write_str(&mut zip, &format!("ppt/slides/slide{idx}.xml"), &slide_xml, opts_deflate)?;

        let mut slide_rels = String::from(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout" Target="../slideLayouts/slideLayout1.xml"/>
"#,
        );
        if has_img {
            slide_rels.push_str(&format!(
                "  <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/image\" Target=\"../media/slide{idx}.{}\"/>\n",
                slide.image_ext
            ));
        }
        if has_notes {
            slide_rels.push_str(&format!(
                "  <Relationship Id=\"rId3\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide\" Target=\"../notesSlides/notesSlide{idx}.xml\"/>\n"
            ));
        }
        slide_rels.push_str("</Relationships>");
        zip_write_str(
            &mut zip,
            &format!("ppt/slides/_rels/slide{idx}.xml.rels"),
            &slide_rels,
            opts_deflate,
        )?;

        if has_notes {
            let mut note_paras = String::new();
            for line in slide.notes_text.lines() {
                let t = xml_escape(line.trim());
                note_paras.push_str(&format!(
                    "<a:p><a:r><a:rPr lang=\"tr-TR\" dirty=\"0\"/><a:t>{t}</a:t></a:r></a:p>\n"
                ));
            }
            let notes_xml = format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:notes xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:cSld>
    <p:spTree>
      <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
      <p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>
      <p:sp>
        <p:nvSpPr><p:cNvPr id="2" name="Slide Image Placeholder"/><p:cNvSpPr><a:spLocks noGrp="1" noRot="1" noChangeAspect="1"/></p:cNvSpPr><p:nvPr><p:ph type="sldImg"/></p:nvPr></p:nvSpPr>
        <p:spPr/>
      </p:sp>
      <p:sp>
        <p:nvSpPr><p:cNvPr id="3" name="Notes Placeholder"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="body" idx="1"/></p:nvPr></p:nvSpPr>
        <p:spPr/>
        <p:txBody><a:bodyPr/><a:lstStyle/>{note_paras}</p:txBody>
      </p:sp>
    </p:spTree>
  </p:cSld>
  <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>
</p:notes>"#
            );
            zip_write_str(
                &mut zip,
                &format!("ppt/notesSlides/notesSlide{idx}.xml"),
                &notes_xml,
                opts_deflate,
            )?;
            let notes_rels = format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide" Target="../slides/slide{idx}.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesMaster" Target="../notesMasters/notesMaster1.xml"/>
</Relationships>"#
            );
            zip_write_str(
                &mut zip,
                &format!("ppt/notesSlides/_rels/notesSlide{idx}.xml.rels"),
                &notes_rels,
                opts_deflate,
            )?;
        }
    }

    zip.finish().context("PPTX arşivi kapatılamadı")?;
    Ok(())
}

/// Düz metin / Markdown bölümlerinden sunum (.pptx) üretir
pub fn text_to_slides(text: &str, max_chars_per_slide: usize) -> Vec<SlideSpec> {
    let mut slides = Vec::new();
    let mut chunks: Vec<(String, Vec<String>)> = Vec::new();
    let mut cur_title = String::new();
    let mut cur_body: Vec<String> = Vec::new();
    let mut cur_len = 0usize;

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.starts_with("# ") || line.starts_with("## ") || line == "---" {
            if !cur_title.is_empty() || !cur_body.is_empty() {
                chunks.push((std::mem::take(&mut cur_title), std::mem::take(&mut cur_body)));
                cur_len = 0;
            }
            if line != "---" {
                cur_title = line.trim_start_matches('#').trim().to_string();
            }
            continue;
        }
        if line.is_empty() {
            continue;
        }
        if cur_len + line.len() > max_chars_per_slide && !cur_body.is_empty() {
            chunks.push((cur_title.clone(), std::mem::take(&mut cur_body)));
            cur_len = 0;
        }
        cur_len += line.len();
        cur_body.push(line.to_string());
    }
    if !cur_title.is_empty() || !cur_body.is_empty() {
        chunks.push((cur_title, cur_body));
    }
    if chunks.is_empty() {
        chunks.push(("Boş Belge".into(), vec![String::new()]));
    }

    for (title, body) in chunks {
        let mut boxes = Vec::new();
        let mut y = 44.0;
        if !title.is_empty() {
            boxes.push(SlideTextBox {
                x_pt: 54.0,
                y_pt: y,
                w_pt: 852.0,
                h_pt: 64.0,
                lines: vec![SlideTextLine {
                    text: title,
                    font_size_pt: 28.0,
                    bold: true,
                    italic: false,
                    color_hex: "1B365D".into(),
                    font_name: "Segoe UI".into(),
                    runs: Vec::new(),
                }],
            });
            y += 74.0;
        }
        let body_lines: Vec<SlideTextLine> = body
            .into_iter()
            .map(|l| SlideTextLine {
                text: l,
                font_size_pt: 16.0,
                bold: false,
                italic: false,
                color_hex: "222222".into(),
                font_name: "Segoe UI".into(),
                runs: Vec::new(),
            })
            .collect();
        if !body_lines.is_empty() {
            boxes.push(SlideTextBox {
                x_pt: 54.0,
                y_pt: y,
                w_pt: 852.0,
                h_pt: 500.0 - y,
                lines: body_lines,
            });
        }
        slides.push(SlideSpec {
            image_bytes: None,
            image_ext: "png",
            image_width_px: 0,
            image_height_px: 0,
            text_boxes: boxes,
            notes_text: String::new(),
            source_w_pt: 960.0,
            source_h_pt: 540.0,
        });
    }
    slides
}

/// Saf Rust OOXML DOCX üretici (paragraflar, başlıklar, tablolar)
pub fn write_docx_from_text(output: &Path, title: &str, text: &str) -> Result<()> {
    if let Some(parent) = output.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let mut body_xml = String::new();
    if !title.trim().is_empty() {
        body_xml.push_str(&docx_paragraph(title.trim(), 32, true, "1B365D", 200));
    }

    for line in text.lines() {
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            body_xml.push_str("<w:p/>");
        } else if let Some(h) = trimmed.strip_prefix("# ") {
            body_xml.push_str(&docx_paragraph(h.trim(), 30, true, "1B365D", 160));
        } else if let Some(h) = trimmed.strip_prefix("## ") {
            body_xml.push_str(&docx_paragraph(h.trim(), 26, true, "2C5282", 120));
        } else if let Some(h) = trimmed.strip_prefix("### ") {
            body_xml.push_str(&docx_paragraph(h.trim(), 22, true, "2D3748", 100));
        } else if trimmed == "---" {
            body_xml.push_str("<w:p><w:pPr><w:pBdr><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"1\" w:color=\"CBD5E0\"/></w:pBdr></w:pPr></w:p>");
        } else {
            body_xml.push_str(&docx_paragraph(trimmed, 21, false, "1A202C", 80));
        }
    }

    let doc_xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:body>
{body_xml}
    <w:sectPr>
      <w:pgSz w:w="11906" w:h="16838"/>
      <w:pgMar w:top="1440" w:right="1440" w:bottom="1440" w:left="1440"/>
    </w:sectPr>
  </w:body>
</w:document>"#
    );

    let file = File::create(output)
        .with_context(|| format!("DOCX oluşturulamadı: {}", output.display()))?;
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    zip_write_str(
        &mut zip,
        "[Content_Types].xml",
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
  <Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
</Types>"#,
        opts,
    )?;
    zip_write_str(
        &mut zip,
        "_rels/.rels",
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>"#,
        opts,
    )?;
    zip_write_str(
        &mut zip,
        "word/_rels/document.xml.rels",
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
</Relationships>"#,
        opts,
    )?;
    zip_write_str(
        &mut zip,
        "word/styles.xml",
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Calibri" w:hAnsi="Calibri" w:cs="Calibri"/><w:sz w:val="22"/></w:rPr></w:rPrDefault></w:docDefaults>
</w:styles>"#,
        opts,
    )?;
    zip_write_str(&mut zip, "word/document.xml", &doc_xml, opts)?;
    zip.finish().context("DOCX arşivi kapatılamadı")?;
    Ok(())
}

fn docx_paragraph(text: &str, half_pt_size: u32, bold: bool, color: &str, space_after: u32) -> String {
    let b = if bold { "<w:b/>" } else { "" };
    format!(
        r#"    <w:p>
      <w:pPr><w:spacing w:after="{space_after}"/></w:pPr>
      <w:r>
        <w:rPr>{b}<w:color w:val="{color}"/><w:sz w:val="{half_pt_size}"/></w:rPr>
        <w:t xml:space="preserve">{}</w:t>
      </w:r>
    </w:p>
"#,
        xml_escape(text)
    )
}

/// Saf Rust modern XLSX üretici (formül enjeksiyon korumalı, stillendirilmiş başlık, auto-filter)
pub fn write_xlsx(output: &Path, sheets: &[SheetData]) -> Result<()> {
    if let Some(parent) = output.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut wb = Workbook::new();

    let header_fmt = Format::new()
        .set_bold()
        .set_background_color(Color::RGB(0x1B365D))
        .set_font_color(Color::White)
        .set_border(rust_xlsxwriter::FormatBorder::Thin);
    let cell_fmt = Format::new().set_border(rust_xlsxwriter::FormatBorder::Thin);

    for (idx, sheet_data) in sheets.iter().enumerate() {
        let safe_name = sanitize_sheet_name(&sheet_data.name, idx + 1);
        let ws = wb.add_worksheet();
        let _ = ws.set_name(&safe_name);

        let mut max_cols = 0usize;
        for (r_idx, row) in sheet_data.rows.iter().enumerate() {
            max_cols = max_cols.max(row.len());
            for (c_idx, val) in row.iter().enumerate() {
                if r_idx == 0 {
                    ws.write_string_with_format(r_idx as u32, c_idx as u16, val, &header_fmt)?;
                } else if is_formula_like(val) {
                    // Formül enjeksiyon koruması: doğrudan güvenli metin olarak yaz
                    ws.write_string_with_format(r_idx as u32, c_idx as u16, val, &cell_fmt)?;
                } else if let Ok(num) = val.parse::<f64>() {
                    if num.is_finite() && !has_leading_zero_id(val) {
                        ws.write_number_with_format(r_idx as u32, c_idx as u16, num, &cell_fmt)?;
                    } else {
                        ws.write_string_with_format(r_idx as u32, c_idx as u16, val, &cell_fmt)?;
                    }
                } else {
                    ws.write_string_with_format(r_idx as u32, c_idx as u16, val, &cell_fmt)?;
                }
            }
        }

        if !sheet_data.rows.is_empty() && max_cols > 0 {
            let _ = ws.set_freeze_panes(1, 0);
            let _ = ws.autofilter(
                0,
                0,
                (sheet_data.rows.len() - 1) as u32,
                (max_cols - 1) as u16,
            );
            for c in 0..max_cols {
                let width = sheet_data
                    .rows
                    .iter()
                    .take(200)
                    .filter_map(|r| r.get(c))
                    .map(|s| s.chars().count())
                    .max()
                    .unwrap_or(10)
                    .clamp(10, 52);
                let _ = ws.set_column_width(c as u16, width as f64 + 2.5);
            }
        }
    }

    if sheets.is_empty() {
        let ws = wb.add_worksheet();
        let _ = ws.set_name("Sayfa1");
    }

    wb.save(output)
        .with_context(|| format!("XLSX kaydedilemedi: {}", output.display()))?;
    Ok(())
}

fn is_formula_like(s: &str) -> bool {
    matches!(s.chars().next(), Some('=' | '+' | '-' | '@'))
        && s.parse::<f64>().is_err()
}

fn has_leading_zero_id(s: &str) -> bool {
    let t = s.trim();
    t.len() > 1 && t.starts_with('0') && !t.starts_with("0.") && t.chars().all(|c| c.is_ascii_digit())
}

fn sanitize_sheet_name(name: &str, fallback_idx: usize) -> String {
    let cleaned: String = name
        .chars()
        .filter(|c| !matches!(c, ':' | '\\' | '/' | '?' | '*' | '[' | ']'))
        .take(31)
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        format!("Sayfa{fallback_idx}")
    } else {
        trimmed.to_string()
    }
}

fn sanitize_hex_color(hex: &str) -> String {
    let clean: String = hex
        .trim()
        .trim_start_matches('#')
        .chars()
        .filter(|c| c.is_ascii_hexdigit())
        .collect();
    if clean.len() == 6 {
        clean.to_ascii_uppercase()
    } else {
        "222222".to_string()
    }
}

fn clean_font_name(name: &str) -> String {
    let trimmed = name.trim();
    let after_plus = trimmed.split('+').last().unwrap_or(trimmed);
    let base = after_plus
        .replace(",BoldItalic", "")
        .replace(",Bold", "")
        .replace(",Italic", "")
        .replace("-BoldItalic", "")
        .replace("-BoldOblique", "")
        .replace("-Bold", "")
        .replace("-Italic", "")
        .replace("-Oblique", "")
        .replace("-Regular", "")
        .replace("BoldMT", "")
        .replace("ItalicMT", "")
        .replace("PSMT", "")
        .replace("MT", "");
    let cleaned = base.trim_matches(['-', ',', ' ']);
    match cleaned.to_ascii_lowercase().as_str() {
        "" => "Arial".to_string(),
        "arial" | "helvetica" | "helveticaneue" => "Arial".to_string(),
        "timesnewroman" | "times" => "Times New Roman".to_string(),
        "couriernew" | "courier" => "Courier New".to_string(),
        "calibri" => "Calibri".to_string(),
        "cambria" => "Cambria".to_string(),
        "segoeui" => "Segoe UI".to_string(),
        _ => cleaned.to_string(),
    }
}

fn zip_write_str(
    zip: &mut ZipWriter<File>,
    name: &str,
    content: &str,
    opts: SimpleFileOptions,
) -> Result<()> {
    zip.start_file(name, opts)?;
    zip.write_all(content.as_bytes())?;
    Ok(())
}

const PPTX_THEME_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="OmniConvert Theme">
  <a:themeElements>
    <a:clrScheme name="OmniConvert">
      <a:dk1><a:srgbClr val="111827"/></a:dk1>
      <a:lt1><a:srgbClr val="FFFFFF"/></a:lt1>
      <a:dk2><a:srgbClr val="1B365D"/></a:dk2>
      <a:lt2><a:srgbClr val="F3F4F6"/></a:lt2>
      <a:accent1><a:srgbClr val="2563EB"/></a:accent1>
      <a:accent2><a:srgbClr val="059669"/></a:accent2>
      <a:accent3><a:srgbClr val="D97706"/></a:accent3>
      <a:accent4><a:srgbClr val="DC2626"/></a:accent4>
      <a:accent5><a:srgbClr val="7C3AED"/></a:accent5>
      <a:accent6><a:srgbClr val="0891B2"/></a:accent6>
      <a:hlink><a:srgbClr val="2563EB"/></a:hlink>
      <a:folHlink><a:srgbClr val="7C3AED"/></a:folHlink>
    </a:clrScheme>
    <a:fontScheme name="OmniConvert">
      <a:majorFont><a:latin typeface="Segoe UI"/><a:ea typeface=""/><a:cs typeface=""/></a:majorFont>
      <a:minorFont><a:latin typeface="Segoe UI"/><a:ea typeface=""/><a:cs typeface=""/></a:minorFont>
    </a:fontScheme>
    <a:fmtScheme name="OmniConvert">
      <a:fillStyleLst>
        <a:solidFill><a:schemeClr val="phClr"/></a:solidFill>
        <a:solidFill><a:schemeClr val="phClr"/></a:solidFill>
        <a:solidFill><a:schemeClr val="phClr"/></a:solidFill>
      </a:fillStyleLst>
      <a:lnStyleLst>
        <a:ln w="9525"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln>
        <a:ln w="25400"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln>
        <a:ln w="38100"><a:solidFill><a:schemeClr val="phClr"/></a:solidFill></a:ln>
      </a:lnStyleLst>
      <a:effectStyleLst>
        <a:effectStyle><a:effectLst/></a:effectStyle>
        <a:effectStyle><a:effectLst/></a:effectStyle>
        <a:effectStyle><a:effectLst/></a:effectStyle>
      </a:effectStyleLst>
      <a:bgFillStyleLst>
        <a:solidFill><a:schemeClr val="phClr"/></a:solidFill>
        <a:solidFill><a:schemeClr val="phClr"/></a:solidFill>
        <a:solidFill><a:schemeClr val="phClr"/></a:solidFill>
      </a:bgFillStyleLst>
    </a:fmtScheme>
  </a:themeElements>
</a:theme>"#;

const PPTX_PRES_PROPS_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:presentationPr xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"/>"#;

const PPTX_VIEW_PROPS_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:viewPr xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:normalViewPr><p:restoredLeft sz="15620"/><p:restoredTop sz="94660"/></p:normalViewPr>
  <p:slideViewPr><p:cSldViewPr><p:cViewPr varScale="1"><p:scale><a:sx n="100" d="100"/><a:sy n="100" d="100"/></p:scale><p:origin x="0" y="0"/></p:cViewPr><p:guideLst/></p:cSldViewPr></p:slideViewPr>
  <p:notesTextViewPr><p:cViewPr><p:scale><a:sx n="100" d="100"/><a:sy n="100" d="100"/></p:scale><p:origin x="0" y="0"/></p:cViewPr></p:notesTextViewPr>
  <p:gridSpacing cx="72008" cy="72008"/>
</p:viewPr>"#;

const PPTX_TABLE_STYLES_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<a:tblStyleLst xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" def="{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}"/>"#;

const PPTX_SLIDE_MASTER_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:cSld>
    <p:bg><p:bgRef idx="1001"><a:schemeClr val="bg1"/></p:bgRef></p:bg>
    <p:spTree>
      <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
      <p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>
    </p:spTree>
  </p:cSld>
  <p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>
  <p:sldLayoutIdLst><p:sldLayoutId id="2147483649" r:id="rId1"/></p:sldLayoutIdLst>
  <p:txStyles>
    <p:titleStyle><a:lvl1pPr algn="ctr"><a:defRPr sz="4400" kern="1200"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mj-lt"/></a:defRPr></a:lvl1pPr></p:titleStyle>
    <p:bodyStyle><a:lvl1pPr marL="342900" indent="-342900"><a:defRPr sz="2400"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/></a:defRPr></a:lvl1pPr></p:bodyStyle>
    <p:otherStyle><a:defPPr><a:defRPr lang="tr-TR"/></a:defPPr></p:otherStyle>
  </p:txStyles>
</p:sldMaster>"#;

const PPTX_SLIDE_LAYOUT_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:sldLayout xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main" type="blank" preserve="1">
  <p:cSld name="Blank"><p:spTree>
    <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
    <p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>
  </p:spTree></p:cSld>
  <p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>
</p:sldLayout>"#;

const PPTX_NOTES_MASTER_XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<p:notesMaster xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main">
  <p:cSld>
    <p:bg><p:bgRef idx="1001"><a:schemeClr val="bg1"/></p:bgRef></p:bg>
    <p:spTree>
      <p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr>
      <p:grpSpPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/><a:chOff x="0" y="0"/><a:chExt cx="0" cy="0"/></a:xfrm></p:grpSpPr>
      <p:sp>
        <p:nvSpPr><p:cNvPr id="2" name="Slide Image Placeholder"/><p:cNvSpPr><a:spLocks noGrp="1" noRot="1" noChangeAspect="1"/></p:cNvSpPr><p:nvPr><p:ph type="sldImg" idx="2"/></p:nvPr></p:nvSpPr>
        <p:spPr><a:xfrm><a:off x="685800" y="1143000"/><a:ext cx="5486400" cy="3086100"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln w="12700"><a:solidFill><a:prstClr val="black"/></a:solidFill></a:ln></p:spPr>
        <p:txBody><a:bodyPr vert="horz" lIns="91440" tIns="45720" rIns="91440" bIns="45720" rtlCol="0" anchor="ctr"/><a:lstStyle/><a:p><a:endParaRPr lang="tr-TR"/></a:p></p:txBody>
      </p:sp>
      <p:sp>
        <p:nvSpPr><p:cNvPr id="3" name="Notes Placeholder"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr><p:ph type="body" sz="quarter" idx="3"/></p:nvPr></p:nvSpPr>
        <p:spPr><a:xfrm><a:off x="685800" y="4400550"/><a:ext cx="5486400" cy="3600450"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></p:spPr>
        <p:txBody><a:bodyPr vert="horz" lIns="91440" tIns="45720" rIns="91440" bIns="45720" rtlCol="0"/><a:lstStyle/><a:p><a:pPr lvl="0"/><a:endParaRPr lang="tr-TR"/></a:p></p:txBody>
      </p:sp>
    </p:spTree>
  </p:cSld>
  <p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>
  <p:notesStyle><a:lvl1pPr marL="0" algn="l"><a:defRPr sz="1200" kern="1200"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill><a:latin typeface="+mn-lt"/></a:defRPr></a:lvl1pPr></p:notesStyle>
</p:notesMaster>"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_pdf_subset_font_names() {
        assert_eq!(clean_font_name("ABCDEE+Arial-BoldMT"), "Arial");
        assert_eq!(clean_font_name("XYZ+Helvetica-Oblique"), "Arial");
        assert_eq!(clean_font_name("BCDEEE+TimesNewRomanPSMT"), "Times New Roman");
        assert_eq!(clean_font_name("Calibri,Bold"), "Calibri");
    }
}
