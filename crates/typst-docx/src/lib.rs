//! DOCX export for Typst.
//!
//! A DOCX file is a ZIP package of XML parts in the Office Open XML format. This crate builds
//! it from the DOM of HTML export: The HTML elements are converted into a
//! flat model of paragraphs, runs, and tables, which is then written as the
//! main document, footnotes, numbering definitions, and styles. Equations go
//! from MathML to Office Math, so that Word can edit them, and laid-out frames
//! become images.

mod convert;
mod css;
mod format;
mod math;
mod media;
mod model;
mod package;
mod write;
mod xml;

pub use self::format::{DocxFormat, DocxFormatOptions, FORMAT, PageGeometry};

use ecow::EcoVec;
use typst_html::HtmlDocument;
use typst_library::diag::{SourceDiagnostic, SourceResult, Warned};
use typst_library::foundations::Datetime;
use typst_library::model::Document;
use typst_syntax::Span;

use self::package::PageSetup;

/// Settings for DOCX export.
#[derive(Debug, Default, Clone)]
pub struct DocxOptions {
    /// When the document was last modified, for its metadata. The ZIP entries
    /// get this timestamp, too, so that a fixed value gives reproducible
    /// output.
    ///
    /// If `None`, the document's date is used, if it has one.
    pub modified: Option<Datetime>,
}

/// Exports an HTML document into a DOCX file.
///
/// The [`FORMAT`] must be registered in the library that compiled the
/// document, since the page setup comes from its format options.
#[typst_macros::time(name = "export docx")]
pub fn docx(
    document: &HtmlDocument,
    options: &DocxOptions,
) -> Warned<SourceResult<Vec<u8>>> {
    let page = document
        .options()
        .get::<DocxFormat>()
        .page
        .map(PageSetup::from)
        .unwrap_or_default();
    let (body, warnings) = convert::convert(document.root(), page.text_width());
    let output = package::package(&body, document.info(), &page, options.modified)
        .map_err(|message| {
            EcoVec::from([SourceDiagnostic::error(Span::detached(), message)])
        });
    Warned { output, warnings }
}
