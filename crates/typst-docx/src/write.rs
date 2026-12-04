//! Writes the document model as Word XML.

use std::fmt::Write;

use ecow::{EcoString, eco_format};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::convert::LIST_INDENT;
use crate::model::{
    Align, Block, Body, Cell, Inline, Link, ListStyle, Merge, Par, Picture, Props, Run,
    RunKind, Script, Table,
};
use crate::package::PageSetup;
use crate::xml::{DECLARATION, escape};

/// The namespaces that document content uses.
const NAMESPACES: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\" \
     xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" \
     xmlns:m=\"http://schemas.openxmlformats.org/officeDocument/2006/math\" \
     xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" \
     xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
     xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"";

/// Relationship types.
pub const REL_HYPERLINK: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink";
pub const REL_IMAGE: &str =
    "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";

/// The relationships of one package part.
#[derive(Debug, Default)]
pub struct Rels {
    /// Type, target, and whether the target is outside the package.
    entries: Vec<(&'static str, EcoString, bool)>,
    targets: FxHashMap<(&'static str, EcoString), usize>,
}

impl Rels {
    /// Returns the ID of a relationship, adding it if necessary.
    pub fn add(
        &mut self,
        kind: &'static str,
        target: EcoString,
        external: bool,
    ) -> EcoString {
        let index = *self.targets.entry((kind, target.clone())).or_insert_with(|| {
            self.entries.push((kind, target, external));
            self.entries.len()
        });
        eco_format!("rId{index}")
    }

    /// Whether the part has no relationships.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The relationships part.
    pub fn xml(&self) -> String {
        let mut out = String::from(DECLARATION);
        out.push_str(
            "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
        );
        for (i, (kind, target, external)) in self.entries.iter().enumerate() {
            write!(
                out,
                "<Relationship Id=\"rId{}\" Type=\"{kind}\" Target=\"{}\"{}/>",
                i + 1,
                escape(target),
                if *external { " TargetMode=\"External\"" } else { "" },
            )
            .unwrap();
        }
        out.push_str("</Relationships>");
        out
    }
}

/// Writes the content parts, sharing bookmark and drawing IDs between them.
pub struct Writer<'a> {
    body: &'a Body,
    page: &'a PageSetup,
    /// Bookmark names by HTML `id`.
    bookmarks: FxHashMap<EcoString, EcoString>,
    /// Bookmark names that are placed already.
    placed: FxHashSet<EcoString>,
    next_bookmark: u32,
    next_drawing: u32,
}

impl<'a> Writer<'a> {
    pub fn new(body: &'a Body, page: &'a PageSetup) -> Self {
        Self {
            body,
            page,
            bookmarks: FxHashMap::default(),
            placed: FxHashSet::default(),
            next_bookmark: 0,
            next_drawing: 0,
        }
    }

    /// The main document part.
    pub fn document(&mut self, rels: &mut Rels) -> String {
        let mut out = String::from(DECLARATION);
        write!(out, "<w:document {NAMESPACES}><w:body>").unwrap();
        self.blocks(&mut out, &self.body.blocks, rels);
        self.section(&mut out);
        out.push_str("</w:body></w:document>");
        out
    }

    /// The footnotes part.
    pub fn footnotes(&mut self, rels: &mut Rels) -> String {
        let mut out = String::from(DECLARATION);
        write!(out, "<w:footnotes {NAMESPACES}>").unwrap();
        out.push_str(
            "<w:footnote w:type=\"separator\" w:id=\"-1\"><w:p><w:pPr>\
             <w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr>\
             <w:r><w:separator/></w:r></w:p></w:footnote>\
             <w:footnote w:type=\"continuationSeparator\" w:id=\"0\"><w:p><w:pPr>\
             <w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/></w:pPr>\
             <w:r><w:continuationSeparator/></w:r></w:p></w:footnote>",
        );
        for (i, note) in self.body.footnotes.iter().enumerate() {
            write!(out, "<w:footnote w:id=\"{}\">", i + 1).unwrap();
            self.blocks(&mut out, note, rels);
            out.push_str("</w:footnote>");
        }
        out.push_str("</w:footnotes>");
        out
    }

    /// The numbering definitions part.
    pub fn numbering(&self) -> String {
        let mut out = String::from(DECLARATION);
        out.push_str(
            "<w:numbering xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">",
        );
        for (i, style) in self.body.lists.0.iter().enumerate() {
            write!(out, "<w:abstractNum w:abstractNumId=\"{i}\">").unwrap();
            out.push_str("<w:multiLevelType w:val=\"multilevel\"/>");
            for level in 0..9_u32 {
                let (start, format, text, hanging) = match style {
                    ListStyle::Bullet => {
                        (1, "bullet", ["•", "◦", "▪"][level as usize % 3].into(), 360)
                    }
                    ListStyle::Plain => (1, "none", EcoString::new(), 0),
                    ListStyle::Numbered { format, start } => {
                        (*start, format.name(), eco_format!("%{}.", level + 1), 360)
                    }
                };
                write!(
                    out,
                    "<w:lvl w:ilvl=\"{level}\"><w:start w:val=\"{start}\"/>\
                     <w:numFmt w:val=\"{format}\"/><w:lvlText w:val=\"{}\"/>\
                     <w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{}\" w:hanging=\"{hanging}\"/>\
                     </w:pPr></w:lvl>",
                    escape(&text),
                    LIST_INDENT * (level + 1),
                )
                .unwrap();
            }
            out.push_str("</w:abstractNum>");
        }
        for i in 0..self.body.lists.0.len() {
            write!(
                out,
                "<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"{i}\"/></w:num>",
                i + 1
            )
            .unwrap();
        }
        out.push_str("</w:numbering>");
        out
    }

    /// Writes the section properties with the page setup.
    fn section(&self, out: &mut String) {
        let page = self.page;
        let twips = |pt: f64| (pt * 20.0).round() as i64;
        let orient =
            if page.width > page.height { " w:orient=\"landscape\"" } else { "" };
        write!(
            out,
            "<w:sectPr><w:pgSz w:w=\"{}\" w:h=\"{}\"{orient}/>\
             <w:pgMar w:top=\"{}\" w:right=\"{}\" w:bottom=\"{}\" w:left=\"{}\" \
             w:header=\"720\" w:footer=\"720\" w:gutter=\"0\"/></w:sectPr>",
            twips(page.width),
            twips(page.height),
            twips(page.margin.top),
            twips(page.margin.right),
            twips(page.margin.bottom),
            twips(page.margin.left),
        )
        .unwrap();
    }

    fn blocks(&mut self, out: &mut String, blocks: &[Block], rels: &mut Rels) {
        let mut prev_table = false;
        for block in blocks {
            match block {
                Block::Par(par) => {
                    self.par(out, par, rels);
                    prev_table = false;
                }
                Block::Table(table) => {
                    // Word merges adjacent tables.
                    if prev_table {
                        out.push_str("<w:p/>");
                    }
                    self.table(out, table, rels);
                    prev_table = true;
                }
            }
        }
    }

    fn par(&mut self, out: &mut String, par: &Par, rels: &mut Rels) {
        out.push_str("<w:p>");
        let mut props = String::new();
        if let Some(style) = par.style {
            write!(props, "<w:pStyle w:val=\"{style}\"/>").unwrap();
        }
        if let Some(marker) = par.marker {
            write!(
                props,
                "<w:numPr><w:ilvl w:val=\"{}\"/><w:numId w:val=\"{}\"/></w:numPr>",
                marker.level.min(8),
                marker.list,
            )
            .unwrap();
        }
        if par.rule {
            props.push_str(
                "<w:pBdr><w:bottom w:val=\"single\" w:sz=\"6\" w:space=\"1\" w:color=\"auto\"/></w:pBdr>",
            );
        }
        if par.indent > 0 {
            write!(props, "<w:ind w:left=\"{}\"/>", par.indent).unwrap();
        }
        if let Some(align) = par.align {
            let value = match align {
                Align::Start => "left",
                Align::Center => "center",
                Align::End => "right",
                Align::Justify => "both",
            };
            write!(props, "<w:jc w:val=\"{value}\"/>").unwrap();
        }
        if !props.is_empty() {
            write!(out, "<w:pPr>{props}</w:pPr>").unwrap();
        }
        self.inlines(out, &par.content, rels);
        out.push_str("</w:p>");
    }

    /// Writes inline content, wrapping runs of one link into a hyperlink.
    fn inlines(&mut self, out: &mut String, inlines: &[Inline], rels: &mut Rels) {
        let mut open: Option<&Link> = None;
        for inline in inlines {
            let link = match inline {
                Inline::Run(run) => run.props.link.as_ref(),
                _ => None,
            };
            if open != link {
                if open.is_some() {
                    out.push_str("</w:hyperlink>");
                }
                if let Some(link) = link {
                    match link {
                        Link::External(url) => {
                            let id = rels.add(REL_HYPERLINK, url.clone(), true);
                            write!(out, "<w:hyperlink r:id=\"{id}\" w:history=\"1\">")
                                .unwrap();
                        }
                        Link::Anchor(anchor) => {
                            let name = self.bookmark_name(anchor);
                            write!(
                                out,
                                "<w:hyperlink w:anchor=\"{name}\" w:history=\"1\">"
                            )
                            .unwrap();
                        }
                    }
                }
                open = link;
            }
            match inline {
                Inline::Run(run) => self.run(out, run, rels),
                Inline::Bookmark(id) => {
                    let name = self.bookmark_name(id);
                    if self.placed.insert(name.clone()) {
                        let n = self.next_bookmark;
                        self.next_bookmark += 1;
                        write!(
                            out,
                            "<w:bookmarkStart w:id=\"{n}\" w:name=\"{name}\"/><w:bookmarkEnd w:id=\"{n}\"/>"
                        )
                        .unwrap();
                    }
                }
                Inline::Math { omml, display } => {
                    if *display {
                        write!(out, "<m:oMathPara>{omml}</m:oMathPara>").unwrap();
                    } else {
                        out.push_str(omml);
                    }
                }
            }
        }
        if open.is_some() {
            out.push_str("</w:hyperlink>");
        }
    }

    fn run(&mut self, out: &mut String, run: &Run, rels: &mut Rels) {
        out.push_str("<w:r>");
        let note = matches!(run.kind, RunKind::FootnoteRef(_) | RunKind::FootnoteMark);
        write_props(out, &run.props, note);
        match &run.kind {
            RunKind::Text(text) => {
                write!(out, "<w:t xml:space=\"preserve\">{}</w:t>", escape(text))
                    .unwrap();
            }
            RunKind::Break => out.push_str("<w:br/>"),
            RunKind::Tab => out.push_str("<w:tab/>"),
            RunKind::FootnoteRef(id) => {
                write!(out, "<w:footnoteReference w:id=\"{id}\"/>").unwrap();
            }
            RunKind::FootnoteMark => out.push_str("<w:footnoteRef/>"),
            RunKind::Image(picture) => self.drawing(out, picture, rels),
        }
        out.push_str("</w:r>");
    }

    /// Writes an inline picture.
    fn drawing(&mut self, out: &mut String, picture: &Picture, rels: &mut Rels) {
        self.next_drawing += 1;
        let id = self.next_drawing;
        let media = &self.body.media[picture.media];
        let name = media_name(picture.media, media.kind.extension());
        let embed = rels.add(REL_IMAGE, eco_format!("media/{name}"), false);
        let cx = emu(picture.width);
        let cy = emu(picture.height);
        let descr = picture.alt.as_deref().unwrap_or("");

        let mut blip = format!("<a:blip r:embed=\"{embed}\"");
        if media.svg.is_some() {
            let svg = rels.add(
                REL_IMAGE,
                eco_format!("media/{}", media_name(picture.media, "svg")),
                false,
            );
            write!(
                blip,
                "><a:extLst><a:ext uri=\"{{96DAC541-7B7A-43D3-8B79-37D633B846F1}}\">\
                 <asvg:svgBlip xmlns:asvg=\"http://schemas.microsoft.com/office/drawing/2016/SVG/main\" \
                 r:embed=\"{svg}\"/></a:ext></a:extLst></a:blip>"
            )
            .unwrap();
        } else {
            blip.push_str("/>");
        }

        write!(
            out,
            "<w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\">\
             <wp:extent cx=\"{cx}\" cy=\"{cy}\"/><wp:docPr id=\"{id}\" name=\"Picture {id}\" descr=\"{}\"/>\
             <wp:cNvGraphicFramePr><a:graphicFrameLocks noChangeAspect=\"1\"/></wp:cNvGraphicFramePr>\
             <a:graphic><a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\
             <pic:pic><pic:nvPicPr><pic:cNvPr id=\"{id}\" name=\"{name}\"/><pic:cNvPicPr/></pic:nvPicPr>\
             <pic:blipFill>{blip}<a:stretch><a:fillRect/></a:stretch></pic:blipFill>\
             <pic:spPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"{cx}\" cy=\"{cy}\"/></a:xfrm>\
             <a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic>\
             </a:graphicData></a:graphic></wp:inline></w:drawing>",
            escape(descr),
        )
        .unwrap();
    }

    /// Writes a table whose columns fit their content, like in HTML. The grid
    /// only gives the initial widths, which Word adjusts.
    fn table(&mut self, out: &mut String, table: &Table, rels: &mut Rels) {
        let text_width = self.page.text_width() * 20.0;
        let column = (text_width / table.columns as f64).floor() as i64;
        out.push_str(
            "<w:tbl><w:tblPr><w:tblStyle w:val=\"TableGrid\"/><w:tblW w:w=\"0\" w:type=\"auto\"/>\
             <w:tblBorders><w:top w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/>\
             <w:left w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/>\
             <w:bottom w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/>\
             <w:right w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/>\
             <w:insideH w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/>\
             <w:insideV w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"auto\"/>\
             </w:tblBorders><w:tblLook w:val=\"04A0\" w:firstRow=\"1\" w:lastRow=\"0\" w:firstColumn=\"1\" \
             w:lastColumn=\"0\" w:noHBand=\"0\" w:noVBand=\"1\"/></w:tblPr><w:tblGrid>",
        );
        for _ in 0..table.columns {
            write!(out, "<w:gridCol w:w=\"{column}\"/>").unwrap();
        }
        out.push_str("</w:tblGrid>");
        for row in &table.rows {
            out.push_str("<w:tr>");
            if row.header {
                out.push_str("<w:trPr><w:tblHeader/></w:trPr>");
            }
            for cell in &row.cells {
                self.cell(out, cell, rels);
            }
            out.push_str("</w:tr>");
        }
        out.push_str("</w:tbl>");
    }

    fn cell(&mut self, out: &mut String, cell: &Cell, rels: &mut Rels) {
        out.push_str("<w:tc><w:tcPr><w:tcW w:w=\"0\" w:type=\"auto\"/>");
        if cell.colspan > 1 {
            write!(out, "<w:gridSpan w:val=\"{}\"/>", cell.colspan).unwrap();
        }
        match cell.merge {
            Merge::None => {}
            Merge::Start => out.push_str("<w:vMerge w:val=\"restart\"/>"),
            Merge::Continue => out.push_str("<w:vMerge/>"),
        }
        out.push_str("</w:tcPr>");
        self.blocks(out, &cell.blocks, rels);
        // A cell must end with a paragraph.
        if !matches!(cell.blocks.last(), Some(Block::Par(_))) {
            out.push_str("<w:p/>");
        }
        out.push_str("</w:tc>");
    }

    /// The Word bookmark name for an HTML `id`.
    ///
    /// Bookmark names consist of letters, digits, and underscores, start with
    /// a letter, and have at most 40 characters.
    fn bookmark_name(&mut self, id: &EcoString) -> EcoString {
        if let Some(name) = self.bookmarks.get(id) {
            return name.clone();
        }
        let mut base: String = id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        if !base.starts_with(|c: char| c.is_ascii_alphabetic()) {
            base.insert_str(0, "b_");
        }
        base.truncate(32);
        let taken: FxHashSet<&EcoString> = self.bookmarks.values().collect();
        let name = (0..)
            .map(|i| {
                if i == 0 {
                    EcoString::from(base.as_str())
                } else {
                    eco_format!("{base}_{i}")
                }
            })
            .find(|name| !taken.contains(name))
            .unwrap();
        self.bookmarks.insert(id.clone(), name.clone());
        name
    }
}

/// Writes run properties.
fn write_props(out: &mut String, props: &Props, note: bool) {
    let mut p = String::new();
    let style = if note {
        Some("FootnoteReference")
    } else if props.link.is_some() {
        Some("Hyperlink")
    } else if props.code {
        Some("VerbatimChar")
    } else {
        None
    };
    if let Some(style) = style {
        write!(p, "<w:rStyle w:val=\"{style}\"/>").unwrap();
    }
    if props.code {
        p.push_str(
            "<w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\" w:cs=\"Consolas\"/>",
        );
    }
    if props.bold {
        p.push_str("<w:b/>");
    }
    if props.italic {
        p.push_str("<w:i/>");
    }
    if props.small_caps {
        p.push_str("<w:smallCaps/>");
    }
    if props.strike {
        p.push_str("<w:strike/>");
    }
    if let Some([r, g, b]) = props.color {
        write!(p, "<w:color w:val=\"{r:02X}{g:02X}{b:02X}\"/>").unwrap();
    }
    if props.highlight {
        p.push_str("<w:highlight w:val=\"yellow\"/>");
    }
    if props.underline {
        p.push_str("<w:u w:val=\"single\"/>");
    }
    match props.script {
        Some(Script::Super) => p.push_str("<w:vertAlign w:val=\"superscript\"/>"),
        Some(Script::Sub) => p.push_str("<w:vertAlign w:val=\"subscript\"/>"),
        None => {}
    }
    if !p.is_empty() {
        write!(out, "<w:rPr>{p}</w:rPr>").unwrap();
    }
}

/// The file name of a media file in the package.
pub fn media_name(index: usize, extension: &str) -> String {
    format!("image{}.{extension}", index + 1)
}

/// Converts points into English Metric Units.
fn emu(pt: f64) -> i64 {
    (pt * 12700.0).round() as i64
}
