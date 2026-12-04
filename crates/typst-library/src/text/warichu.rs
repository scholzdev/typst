use ecow::EcoString;

use crate::foundations::{Content, elem};
use crate::layout::Em;
use crate::text::TextSize;

/// An inline note set in two lines of small type, like Japanese warichu
/// (割注).
///
/// The note is set at half the size of the surrounding text, split into two
/// lines of (almost) equal length that together take up the height of one line
/// of text, and enclosed in brackets. A note that can't be split, such as a
/// single word, stays on one line, centered vertically. When the note does not
/// fit into the rest of the line, it continues on the next line: each line then
/// holds its own pair of note lines, and the brackets only open the first and
/// close the last part.
///
/// = Example <example>
/// ```example
/// #set text(font: "Noto Serif CJK JP", lang: "ja")
/// 本文の途中に#warichu[二行に分けて小さく組む注記]を入れる。
/// ```
///
/// = Breaking across lines <breaking>
/// The note may break wherever the text of the note allows a line break. To
/// keep a note on one line, put it into a @box.
///
/// ```example
/// #set page(width: 120pt)
/// #set text(font: "Noto Serif CJK JP", lang: "ja")
/// 本文の途中に#warichu[行をまたいで続く長めの割注で、次の行でも二行に分けて組まれる]本文が続く。
/// ```
///
/// = HTML export <html>
/// In HTML export, the note becomes an inline block of half-size text between
/// the brackets that the browser breaks into two balanced lines. The block is
/// about half as wide as the note's text: exactly so for Chinese and Japanese
/// text, estimated for other text. It does not continue on the next line.
#[elem(since = "unreleased", keywords = ["割注", "inline note", "annotation"])]
pub struct WarichuElem {
    /// The size of the note's text.
    ///
    /// Relative sizes are resolved against the surrounding text size. At the
    /// default of half the text size, the two lines of the note exactly fill
    /// one line of text.
    ///
    /// ```example
    /// #set text(font: "Noto Serif CJK JP", lang: "ja")
    /// 本文#warichu(size: 0.4em)[小さめの割注]本文
    /// ```
    #[default(TextSize(Em::new(0.5).into()))]
    pub size: TextSize,

    /// The bracket that opens the note, set at the size of the surrounding
    /// text.
    ///
    /// ```example
    /// #set text(font: "Noto Serif CJK JP", lang: "ja")
    /// #set warichu(open: "〔", close: "〕")
    /// 本文#warichu[亀甲括弧の割注]本文
    /// #warichu(open: none, close: none)[括弧なし]
    /// ```
    #[default(Some("（".into()))]
    pub open: Option<EcoString>,

    /// The bracket that closes the note, set at the size of the surrounding
    /// text.
    #[default(Some("）".into()))]
    pub close: Option<EcoString>,

    /// The text of the note.
    #[required]
    pub body: Content,
}
