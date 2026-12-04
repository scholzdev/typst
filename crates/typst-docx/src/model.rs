//! The document model that sits between the HTML DOM and the DOCX XML.
//!
//! Word documents are flat where HTML nests: A body is a sequence of
//! paragraphs and tables, and a paragraph is a sequence of runs whose
//! formatting is spelled out on each run. Converting into this model first
//! resolves the nesting once, so that writing the XML is a plain walk.

use ecow::EcoString;

/// A block-level item of a document body, footnote, or table cell.
#[derive(Debug, Clone)]
pub enum Block {
    Par(Par),
    Table(Table),
}

/// A paragraph.
#[derive(Debug, Clone, Default)]
pub struct Par {
    /// The paragraph style's ID in `styles.xml`.
    pub style: Option<&'static str>,
    /// The list item this paragraph starts, if any.
    pub marker: Option<Marker>,
    /// Additional left indentation in twentieths of a point.
    pub indent: u32,
    /// The horizontal alignment.
    pub align: Option<Align>,
    /// Whether to draw a horizontal rule below the paragraph.
    pub rule: bool,
    /// The paragraph's inline content.
    pub content: Vec<Inline>,
}

/// Places a paragraph into a list.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub struct Marker {
    /// The index of the list in [`Lists`], from 1.
    pub list: u32,
    /// The nesting depth, from 0.
    pub level: u8,
}

/// A horizontal paragraph alignment.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum Align {
    Start,
    Center,
    End,
    Justify,
}

/// An inline item of a paragraph.
#[derive(Debug, Clone)]
pub enum Inline {
    /// A run of formatted content.
    Run(Run),
    /// A zero-width target for internal links.
    Bookmark(EcoString),
    /// An equation in Office Math Markup, as an `<m:oMath>` element.
    Math { omml: String, display: bool },
}

/// A run: content with uniform formatting.
#[derive(Debug, Clone)]
pub struct Run {
    pub kind: RunKind,
    pub props: Props,
}

/// What a run holds.
#[derive(Debug, Clone)]
pub enum RunKind {
    Text(EcoString),
    Break,
    Tab,
    /// A reference to the footnote with the given ID.
    FootnoteRef(u32),
    /// The footnote's own number, at the start of the footnote text.
    FootnoteMark,
    /// An image, by its index in the media list.
    Image(Picture),
}

/// An image placed in a run.
#[derive(Debug, Clone)]
pub struct Picture {
    /// The index of the image in the media list.
    pub media: usize,
    /// The displayed size in points.
    pub width: f64,
    pub height: f64,
    /// The alternative text.
    pub alt: Option<EcoString>,
}

/// Character formatting.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Props {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub small_caps: bool,
    pub highlight: bool,
    pub code: bool,
    pub script: Option<Script>,
    pub color: Option<[u8; 3]>,
    /// The link that the run belongs to.
    pub link: Option<Link>,
}

/// A vertical script position.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum Script {
    Super,
    Sub,
}

/// A link target.
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum Link {
    /// A URL outside the document.
    External(EcoString),
    /// An element in the document, by its HTML `id`.
    Anchor(EcoString),
}

/// A table on a regular grid.
#[derive(Debug, Clone, Default)]
pub struct Table {
    /// The number of grid columns.
    pub columns: usize,
    pub rows: Vec<Row>,
}

/// A table row.
#[derive(Debug, Clone, Default)]
pub struct Row {
    /// Whether the row repeats at the top of each page.
    pub header: bool,
    pub cells: Vec<Cell>,
}

/// A table cell.
#[derive(Debug, Clone)]
pub struct Cell {
    /// How many grid columns the cell spans.
    pub colspan: usize,
    /// How the cell takes part in a vertical merge.
    pub merge: Merge,
    pub blocks: Vec<Block>,
}

/// The role of a cell in a vertical merge.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum Merge {
    /// The cell is not merged.
    None,
    /// The cell starts a merge that continues in the rows below.
    Start,
    /// The cell continues the merge from the row above.
    Continue,
}

/// The lists of a document, which become numbering definitions.
#[derive(Debug, Clone, Default)]
pub struct Lists(pub Vec<ListStyle>);

impl Lists {
    /// Adds a list and returns its 1-based index.
    pub fn add(&mut self, style: ListStyle) -> u32 {
        self.0.push(style);
        self.0.len() as u32
    }
}

/// How a list's items are marked.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum ListStyle {
    Bullet,
    /// No visible marker, only the indentation.
    Plain,
    Numbered {
        format: NumberFormat,
        start: u32,
    },
}

/// A numbering format for ordered lists.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum NumberFormat {
    Decimal,
    LowerLetter,
    UpperLetter,
    LowerRoman,
    UpperRoman,
}

impl NumberFormat {
    /// The value of `w:numFmt`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Decimal => "decimal",
            Self::LowerLetter => "lowerLetter",
            Self::UpperLetter => "upperLetter",
            Self::LowerRoman => "lowerRoman",
            Self::UpperRoman => "upperRoman",
        }
    }
}

/// An image file in the package.
#[derive(Debug, Clone)]
pub struct Media {
    pub data: Vec<u8>,
    pub kind: MediaKind,
    /// A vector original that Word shows instead of the raster image.
    pub svg: Option<Vec<u8>>,
}

/// The format of an image file.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub enum MediaKind {
    Png,
    Jpeg,
    Gif,
}

impl MediaKind {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpeg",
            Self::Gif => "gif",
        }
    }

    pub fn mime(self) -> &'static str {
        match self {
            Self::Png => "image/png",
            Self::Jpeg => "image/jpeg",
            Self::Gif => "image/gif",
        }
    }
}

/// A converted document, ready to be written.
#[derive(Debug, Clone, Default)]
pub struct Body {
    pub blocks: Vec<Block>,
    /// The footnotes, in order of their IDs from 1.
    pub footnotes: Vec<Vec<Block>>,
    pub lists: Lists,
    pub media: Vec<Media>,
}
