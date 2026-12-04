use typst_library::Feature;
use typst_library::diag::{SourceResult, bail};
use typst_library::engine::Engine;
use typst_library::format::{Format, FormatElement, Populate};
use typst_library::foundations::{
    Args, Construct, Content, Resolve, Smart, StyleChain, elem,
};
use typst_library::layout::{Abs, Length, PageElem, Paper, Rel, Sides, Size};
use typst_syntax::Spanned;

use crate::package::{Margins, PageSetup};

/// The format element for registering the DOCX format.
pub const FORMAT: Format = Format::new::<DocxFormat>().with_feature(Feature::Html);

/// Typst's DOCX export format (experimental).
///
/// #info[
///   DOCX export builds on HTML export and is therefore only available behind
///   the same feature flag. In the CLI, pass `--features html` or set the
///   `TYPST_FEATURES` environment variable to `html`.
/// ]
///
/// DOCX is the file format of Microsoft Word, which many organizations expect
/// when they exchange documents. Typst creates a DOCX file from the same
/// semantic structure that @html[HTML export] produces, so the result
/// is an editable document rather than a visual copy of the PDF. Headings,
/// paragraphs, emphasis, links, lists, tables, figures, footnotes, and
/// equations become their native Word counterparts and use Word's built-in
/// styles like "Heading 1" and "Caption". This lets you adjust the look in
/// Word afterwards. Equations become Office Math, which Word can edit.
/// Content that has no structural equivalent, like a laid-out @html.frame or
/// a shape, becomes an image.
///
/// = Exporting as DOCX <exporting-as-docx>
/// Pass `--format docx` to the `compile` subcommand or provide an output file
/// name that ends with `.docx`. You must also pass `--features html`.
///
/// ```sh
/// $ typst compile --features html report.typ report.docx
/// ```
///
/// = Page setup <page-setup>
/// HTML export ignores pages, but DOCX export takes the size and margins from
/// your top-level @page[page set rules], so that a document set up for PDF
/// gets the same paper in Word. When there are several such rules, the
/// settings in effect at the last one apply to the whole document. Headers,
/// footers, page numbering, columns, and page backgrounds are not exported.
///
/// ```typ
/// #set page(paper: "us-letter", margin: 1in)
///
/// = Introduction
/// This becomes a letter-sized Word document with one-inch margins.
/// ```
///
/// = Limitations <limitations>
/// DOCX export inherits the limitations of HTML export. Most visual styling
/// from set and show rules, like fonts, text sizes, and colors, does not
/// carry over. The document uses Word's default styles instead. Use the
/// @target function if you need different content for DOCX export.
#[elem(name = "docx", title = "DOCX", since = "unreleased", Construct)]
pub struct DocxFormat {}

impl Construct for DocxFormat {
    fn construct(_: &mut Engine, args: &mut Args) -> SourceResult<Content> {
        bail!(args.span, "cannot be constructed manually")
    }
}

impl FormatElement for DocxFormat {
    type Options = DocxFormatOptions;
}

/// The DOCX options a document configures through its set rules.
#[derive(Debug, Default, Clone, PartialEq, Hash)]
pub struct DocxFormatOptions {
    /// The page size and margins from the document's page set rules, if it
    /// has any.
    pub page: Option<PageGeometry>,
}

/// The resolved size and margins of a page.
#[derive(Debug, Copy, Clone, PartialEq, Hash)]
pub struct PageGeometry {
    pub size: Size,
    pub margin: Sides<Abs>,
}

impl Populate for DocxFormatOptions {
    fn populate(&mut self, _: Spanned<StyleChain>) {}

    fn populate_page(&mut self, styles: StyleChain) {
        // This mirrors how paged layout determines the page size and margins,
        // except that a page which fits its content gets the size of A4.
        let width = styles.resolve(PageElem::width).unwrap_or(Paper::A4.width());
        let height = styles.resolve(PageElem::height).unwrap_or(Paper::A4.height());
        let mut size = Size::new(width, height);
        if styles.get(PageElem::flipped) {
            std::mem::swap(&mut size.x, &mut size.y);
        }
        let default = Rel::<Length>::from((2.5 / 21.0) * width.min(height));
        let margin = styles
            .get(PageElem::margin)
            .unwrap_or_default()
            .sides
            .map(|side| side.and_then(Smart::custom).unwrap_or(default))
            .resolve(styles)
            .relative_to(size);
        self.page = Some(PageGeometry { size, margin });
    }
}

impl From<PageGeometry> for PageSetup {
    fn from(geometry: PageGeometry) -> Self {
        let Sides { left, top, right, bottom } = geometry.margin.map(Abs::to_pt);
        Self {
            width: geometry.size.x.to_pt(),
            height: geometry.size.y.to_pt(),
            margin: Margins { top, right, bottom, left },
        }
    }
}
