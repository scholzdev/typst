//! Markdown export for Typst.
//!
//! This crate writes GitHub Flavored Markdown from the DOM of HTML export.
//! Structure that Markdown can express, like headings, emphasis, links,
//! lists, simple tables, code blocks, and footnotes, becomes Markdown syntax.
//! Equations become LaTeX between dollar signs. What Markdown cannot express,
//! like tables with merged cells or underlines, stays inline HTML, which
//! Markdown allows. Images and laid-out frames become separate files.

mod convert;
mod latex;

use ecow::EcoString;
use typst_html::HtmlDocument;
use typst_library::foundations::Bytes;

/// Settings for Markdown export.
#[derive(Debug, Default, Clone)]
pub struct MarkdownOptions {
    /// The directory, relative to the Markdown file, in which to place images.
    ///
    /// If `None`, images are embedded as data URLs, which keeps the Markdown
    /// in a single file at the cost of readability.
    pub assets: Option<EcoString>,
}

/// An exported Markdown document.
#[derive(Debug, Clone)]
pub struct Markdown {
    /// The Markdown text.
    pub text: String,
    /// The files that the text links to.
    pub assets: Vec<Asset>,
}

/// A file that belongs to a Markdown document.
#[derive(Debug, Clone)]
pub struct Asset {
    /// The path relative to the Markdown file, with `/` as separator.
    pub path: EcoString,
    /// The file's contents.
    pub data: Bytes,
}

/// Exports an HTML document as Markdown.
#[typst_macros::time(name = "export markdown")]
pub fn markdown(document: &HtmlDocument, options: &MarkdownOptions) -> Markdown {
    convert::convert(document.root(), options.assets.clone())
}
