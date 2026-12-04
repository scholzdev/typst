//! Assembles the parts of a DOCX package into a ZIP file.

use std::fmt::Write as _;
use std::io::{Cursor, Write as _};

use ecow::{EcoString, eco_format};
use typst_library::diag::StrResult;
use typst_library::foundations::Datetime;
use typst_library::model::DocumentInfo;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::model::{Body, MediaKind};
use crate::write::{Rels, Writer, media_name};
use crate::xml::{DECLARATION, escape};

/// The size and margins of the pages, in points.
#[derive(Debug, Clone, PartialEq)]
pub struct PageSetup {
    pub width: f64,
    pub height: f64,
    pub margin: Margins,
}

/// Page margins in points.
#[derive(Debug, Clone, PartialEq)]
pub struct Margins {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

impl PageSetup {
    /// The width between the left and right margins.
    pub fn text_width(&self) -> f64 {
        (self.width - self.margin.left - self.margin.right).max(72.0)
    }
}

impl Default for PageSetup {
    /// A4 paper with Typst's default margins.
    fn default() -> Self {
        let (width, height) = (595.28, 841.89);
        let margin = 2.5 / 21.0 * width;
        Self {
            width,
            height,
            margin: Margins {
                top: margin,
                right: margin,
                bottom: margin,
                left: margin,
            },
        }
    }
}

const REL_BASE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const CT_BASE: &str = "application/vnd.openxmlformats-officedocument.wordprocessingml";

/// Writes the package.
pub fn package(
    body: &Body,
    info: &DocumentInfo,
    page: &PageSetup,
    modified: Option<Datetime>,
) -> StrResult<Vec<u8>> {
    let mut writer = Writer::new(body, page);

    let mut document_rels = Rels::default();
    document_rels.add(REL_STYLES, "styles.xml".into(), false);
    document_rels.add(REL_SETTINGS, "settings.xml".into(), false);
    let numbering = !body.lists.0.is_empty();
    if numbering {
        document_rels.add(REL_NUMBERING, "numbering.xml".into(), false);
    }
    let footnotes = !body.footnotes.is_empty();
    if footnotes {
        document_rels.add(REL_FOOTNOTES, "footnotes.xml".into(), false);
    }

    let document = writer.document(&mut document_rels);
    let mut footnote_rels = Rels::default();
    let footnotes_xml = footnotes.then(|| writer.footnotes(&mut footnote_rels));

    let mut zip = Zip::new(modified);
    zip.add("[Content_Types].xml", &content_types(body, numbering, footnotes))?;
    zip.add("_rels/.rels", &root_rels())?;
    zip.add("docProps/core.xml", &core(info, modified))?;
    zip.add("docProps/app.xml", &app())?;
    zip.add("word/document.xml", &document)?;
    zip.add("word/_rels/document.xml.rels", &document_rels.xml())?;
    zip.add("word/styles.xml", &styles(info))?;
    zip.add("word/settings.xml", &settings(footnotes))?;
    if numbering {
        zip.add("word/numbering.xml", &writer.numbering())?;
    }
    if let Some(xml) = footnotes_xml {
        zip.add("word/footnotes.xml", &xml)?;
        if !footnote_rels.is_empty() {
            zip.add("word/_rels/footnotes.xml.rels", &footnote_rels.xml())?;
        }
    }
    for (i, media) in body.media.iter().enumerate() {
        zip.add_bytes(
            &format!("word/media/{}", media_name(i, media.kind.extension())),
            &media.data,
        )?;
        if let Some(svg) = &media.svg {
            zip.add_bytes(&format!("word/media/{}", media_name(i, "svg")), svg)?;
        }
    }
    zip.finish()
}

const REL_STYLES: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles";
const REL_SETTINGS: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings";
const REL_NUMBERING: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering";
const REL_FOOTNOTES: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes";

/// The content types of all parts.
fn content_types(body: &Body, numbering: bool, footnotes: bool) -> String {
    let mut out = String::from(DECLARATION);
    out.push_str(
        "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">\
         <Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>\
         <Default Extension=\"xml\" ContentType=\"application/xml\"/>",
    );
    let mut kinds: Vec<MediaKind> = body.media.iter().map(|m| m.kind).collect();
    kinds.sort_by_key(|kind| kind.extension());
    kinds.dedup();
    for kind in kinds {
        write!(
            out,
            "<Default Extension=\"{}\" ContentType=\"{}\"/>",
            kind.extension(),
            kind.mime()
        )
        .unwrap();
    }
    if body.media.iter().any(|m| m.svg.is_some()) {
        out.push_str("<Default Extension=\"svg\" ContentType=\"image/svg+xml\"/>");
    }
    let mut part = |name: &str, kind: &str| {
        write!(out, "<Override PartName=\"{name}\" ContentType=\"{kind}\"/>").unwrap();
    };
    part("/word/document.xml", &format!("{CT_BASE}.document.main+xml"));
    part("/word/styles.xml", &format!("{CT_BASE}.styles+xml"));
    part("/word/settings.xml", &format!("{CT_BASE}.settings+xml"));
    if numbering {
        part("/word/numbering.xml", &format!("{CT_BASE}.numbering+xml"));
    }
    if footnotes {
        part("/word/footnotes.xml", &format!("{CT_BASE}.footnotes+xml"));
    }
    part(
        "/docProps/core.xml",
        "application/vnd.openxmlformats-package.core-properties+xml",
    );
    part(
        "/docProps/app.xml",
        "application/vnd.openxmlformats-officedocument.extended-properties+xml",
    );
    out.push_str("</Types>");
    out
}

/// The package relationships.
fn root_rels() -> String {
    format!(
        "{DECLARATION}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">\
         <Relationship Id=\"rId1\" Type=\"{REL_BASE}/officeDocument\" Target=\"word/document.xml\"/>\
         <Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties\" Target=\"docProps/core.xml\"/>\
         <Relationship Id=\"rId3\" Type=\"{REL_BASE}/extended-properties\" Target=\"docProps/app.xml\"/>\
         </Relationships>"
    )
}

/// The core properties with the document's metadata.
fn core(info: &DocumentInfo, modified: Option<Datetime>) -> String {
    let mut out = String::from(DECLARATION);
    out.push_str(
        "<cp:coreProperties xmlns:cp=\"http://schemas.openxmlformats.org/package/2006/metadata/core-properties\" \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:dcterms=\"http://purl.org/dc/terms/\" \
         xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">",
    );
    if let Some(title) = &info.title {
        write!(out, "<dc:title>{}</dc:title>", escape(title)).unwrap();
    }
    if !info.author.is_empty() {
        write!(out, "<dc:creator>{}</dc:creator>", escape(&info.author.join("; ")))
            .unwrap();
    }
    if let Some(description) = &info.description {
        write!(out, "<dc:description>{}</dc:description>", escape(description)).unwrap();
    }
    if !info.keywords.is_empty() {
        write!(out, "<cp:keywords>{}</cp:keywords>", escape(&info.keywords.join(", ")))
            .unwrap();
    }
    write!(out, "<dc:language>{}</dc:language>", escape(&language(info))).unwrap();
    let created = match info.date {
        typst_library::foundations::Smart::Custom(Some(date)) => Some(date),
        _ => None,
    };
    if let Some(date) = created.or(modified) {
        write!(
            out,
            "<dcterms:created xsi:type=\"dcterms:W3CDTF\">{}</dcterms:created>",
            w3cdtf(date)
        )
        .unwrap();
    }
    if let Some(date) = modified.or(created) {
        write!(
            out,
            "<dcterms:modified xsi:type=\"dcterms:W3CDTF\">{}</dcterms:modified>",
            w3cdtf(date)
        )
        .unwrap();
    }
    out.push_str("</cp:coreProperties>");
    out
}

/// The extended properties.
fn app() -> String {
    format!(
        "{DECLARATION}<Properties xmlns=\"http://schemas.openxmlformats.org/officeDocument/2006/extended-properties\">\
         <Application>Typst</Application></Properties>"
    )
}

/// Formats a date in the W3C date and time format.
fn w3cdtf(date: Datetime) -> EcoString {
    eco_format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        date.year().unwrap_or(1970),
        date.month().unwrap_or(1),
        date.day().unwrap_or(1),
        date.hour().unwrap_or(0),
        date.minute().unwrap_or(0),
        date.second().unwrap_or(0),
    )
}

/// The document's language as a BCP 47 tag.
fn language(info: &DocumentInfo) -> EcoString {
    match info.locale {
        typst_library::foundations::Smart::Custom(locale) => {
            let mut tag = EcoString::from(locale.lang.as_str());
            if let Some(region) = locale.region {
                tag.push('-');
                tag.push_str(region.as_str());
            }
            tag
        }
        typst_library::foundations::Smart::Auto => "en".into(),
    }
}

/// The document settings.
fn settings(footnotes: bool) -> String {
    let mut out = String::from(DECLARATION);
    out.push_str(
        "<w:settings xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
         xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\">\
         <w:zoom w:percent=\"100\"/><w:defaultTabStop w:val=\"720\"/>\
         <w:characterSpacingControl w:val=\"doNotCompress\"/>",
    );
    if footnotes {
        out.push_str("<w:footnotePr><w:footnote w:id=\"-1\"/><w:footnote w:id=\"0\"/></w:footnotePr>");
    }
    out.push_str(
        "<w:compat><w:compatSetting w:name=\"compatibilityMode\" \
         w:uri=\"http://schemas.microsoft.com/office/word\" w:val=\"15\"/></w:compat>\
         <m:mathPr><m:mathFont m:val=\"Cambria Math\"/><m:dispDef/>\
         <m:lMargin m:val=\"0\"/><m:rMargin m:val=\"0\"/><m:defJc m:val=\"centerGroup\"/>\
         <m:wrapIndent m:val=\"1440\"/><m:intLim m:val=\"subSup\"/><m:naryLim m:val=\"undOvr\"/>\
         </m:mathPr></w:settings>",
    );
    out
}

/// The style definitions.
fn styles(info: &DocumentInfo) -> String {
    let mut out = String::from(DECLARATION);
    write!(
        out,
        "<w:styles xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
         <w:docDefaults><w:rPrDefault><w:rPr><w:sz w:val=\"22\"/><w:szCs w:val=\"22\"/>\
         <w:lang w:val=\"{}\"/></w:rPr></w:rPrDefault>\
         <w:pPrDefault><w:pPr><w:spacing w:after=\"160\" w:line=\"264\" w:lineRule=\"auto\"/>\
         </w:pPr></w:pPrDefault></w:docDefaults>",
        escape(&language(info)),
    )
    .unwrap();

    let mut style = |kind: &str, id: &str, name: &str, extra: &str| {
        write!(
            out,
            "<w:style w:type=\"{kind}\" w:styleId=\"{id}\"><w:name w:val=\"{name}\"/>{extra}</w:style>"
        )
        .unwrap();
    };

    style("paragraph", "Normal", "Normal", "<w:qFormat/>");
    style(
        "paragraph",
        "Title",
        "Title",
        "<w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/>\
         <w:pPr><w:keepNext/><w:spacing w:before=\"240\" w:after=\"240\"/></w:pPr>\
         <w:rPr><w:b/><w:sz w:val=\"40\"/><w:szCs w:val=\"40\"/></w:rPr>",
    );
    let sizes = [32, 28, 26, 24, 22, 22, 22, 22, 22];
    for (i, size) in sizes.into_iter().enumerate() {
        style(
            "paragraph",
            &format!("Heading{}", i + 1),
            &format!("heading {}", i + 1),
            &format!(
                "<w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:uiPriority w:val=\"9\"/>\
                 <w:qFormat/><w:pPr><w:keepNext/><w:keepLines/>\
                 <w:spacing w:before=\"240\" w:after=\"120\"/><w:outlineLvl w:val=\"{i}\"/></w:pPr>\
                 <w:rPr><w:b/><w:sz w:val=\"{size}\"/><w:szCs w:val=\"{size}\"/></w:rPr>"
            ),
        );
    }
    style(
        "paragraph",
        "TOCHeading",
        "TOC Heading",
        "<w:basedOn w:val=\"Heading1\"/><w:next w:val=\"Normal\"/><w:uiPriority w:val=\"39\"/>\
         <w:qFormat/><w:pPr><w:outlineLvl w:val=\"9\"/></w:pPr>",
    );
    style(
        "paragraph",
        "Quote",
        "Quote",
        "<w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/>",
    );
    style(
        "paragraph",
        "SourceCode",
        "Source Code",
        "<w:basedOn w:val=\"Normal\"/><w:pPr><w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"F5F5F5\"/>\
         <w:spacing w:after=\"160\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr>\
         <w:rPr><w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\" w:cs=\"Consolas\"/>\
         <w:sz w:val=\"20\"/><w:szCs w:val=\"20\"/></w:rPr>",
    );
    style(
        "paragraph",
        "Caption",
        "caption",
        "<w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/>\
         <w:pPr><w:spacing w:before=\"120\" w:after=\"240\"/></w:pPr>",
    );
    style(
        "paragraph",
        "FootnoteText",
        "footnote text",
        "<w:basedOn w:val=\"Normal\"/><w:pPr><w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr>\
         <w:rPr><w:sz w:val=\"18\"/><w:szCs w:val=\"18\"/></w:rPr>",
    );
    style(
        "character",
        "FootnoteReference",
        "footnote reference",
        "<w:rPr><w:vertAlign w:val=\"superscript\"/></w:rPr>",
    );
    style(
        "character",
        "Hyperlink",
        "Hyperlink",
        "<w:rPr><w:color w:val=\"0563C1\"/><w:u w:val=\"single\"/></w:rPr>",
    );
    style(
        "character",
        "VerbatimChar",
        "Verbatim Char",
        "<w:rPr><w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\" w:cs=\"Consolas\"/></w:rPr>",
    );
    write!(
        out,
        "<w:style w:type=\"table\" w:default=\"1\" w:styleId=\"TableNormal\">\
         <w:name w:val=\"Normal Table\"/><w:uiPriority w:val=\"99\"/><w:semiHidden/>\
         <w:tblPr><w:tblInd w:w=\"0\" w:type=\"dxa\"/><w:tblCellMar>\
         <w:top w:w=\"0\" w:type=\"dxa\"/><w:left w:w=\"108\" w:type=\"dxa\"/>\
         <w:bottom w:w=\"0\" w:type=\"dxa\"/><w:right w:w=\"108\" w:type=\"dxa\"/>\
         </w:tblCellMar></w:tblPr></w:style>\
         <w:style w:type=\"table\" w:styleId=\"TableGrid\"><w:name w:val=\"Table Grid\"/>\
         <w:basedOn w:val=\"TableNormal\"/><w:pPr><w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr>\
         <w:tblPr><w:tblBorders>\
         <w:top w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/>\
         <w:left w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/>\
         <w:bottom w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/>\
         <w:right w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/>\
         <w:insideH w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/>\
         <w:insideV w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/>\
         </w:tblBorders></w:tblPr></w:style>"
    )
    .unwrap();
    out.push_str("</w:styles>");
    out
}

/// Writes the files of the ZIP container.
struct Zip {
    writer: ZipWriter<Cursor<Vec<u8>>>,
    options: SimpleFileOptions,
}

impl Zip {
    fn new(modified: Option<Datetime>) -> Self {
        let mut options =
            SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        // Fixed timestamps keep the output reproducible.
        if let Some(date) = modified
            && let Ok(time) = zip::DateTime::from_date_and_time(
                date.year().and_then(|y| u16::try_from(y).ok()).unwrap_or(1980),
                date.month().unwrap_or(1),
                date.day().unwrap_or(1),
                date.hour().unwrap_or(0),
                date.minute().unwrap_or(0),
                date.second().unwrap_or(0),
            )
        {
            options = options.last_modified_time(time);
        }
        Self {
            writer: ZipWriter::new(Cursor::new(Vec::new())),
            options,
        }
    }

    fn add(&mut self, name: &str, text: &str) -> StrResult<()> {
        self.add_bytes(name, text.as_bytes())
    }

    fn add_bytes(&mut self, name: &str, data: &[u8]) -> StrResult<()> {
        self.writer
            .start_file(name, self.options)
            .map_err(|err| eco_format!("failed to write DOCX file ({err})"))?;
        self.writer
            .write_all(data)
            .map_err(|err| eco_format!("failed to write DOCX file ({err})"))
    }

    fn finish(self) -> StrResult<Vec<u8>> {
        self.writer
            .finish()
            .map(Cursor::into_inner)
            .map_err(|err| eco_format!("failed to write DOCX file ({err})"))
    }
}
