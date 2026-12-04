//! Exports Typst documents as Markdown and parses the result with a
//! Markdown parser to check that it means what the document says.

use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Features, Library, LibraryExt, World};
use typst_html::HtmlDocument;
use typst_markdown::{Markdown, MarkdownOptions, markdown};

#[test]
fn test_markdown_text() {
    let md = export(
        "#title[Notes]\n= Intro\nSome *bold*, _italic_, #raw(\"co`de\"), #strike[old], and a \
         #link(\"https://typst.app\")[link].",
    );
    assert_eq!(
        md.text,
        "# Notes\n\n## Intro\n\nSome **bold**, *italic*, ``co`de``, ~~old~~, and a \
         [link](https://typst.app).\n",
    );
    let events = parse(&md.text);
    assert!(events.contains(&Event::Start(Tag::Heading {
        level: HeadingLevel::H2,
        id: None,
        classes: vec![],
        attrs: vec![],
    })));
    assert!(events.contains(&Event::Code("co`de".into())));
}

#[test]
fn test_markdown_escapes_text() {
    let source = r"\*not bold\* snake_case \_x\_ [link] `` \` `` \$ 5 \< 6 | x
\# not a heading

1986\. A year";
    let md = export(source);
    let text: String = parse(&md.text)
        .into_iter()
        .filter_map(|event| match event {
            Event::Text(text) => Some(text.into_string()),
            Event::Code(code) => Some(code.into_string()),
            Event::SoftBreak => Some(" ".into()),
            Event::End(TagEnd::Paragraph) => Some("|".into()),
            _ => None,
        })
        .collect();
    assert_eq!(
        text,
        "*not bold* snake_case _x_ [link] ` $ 5 < 6 | x # not a heading|1986. A year|"
    );
    assert!(md.text.contains("snake_case"));
}

#[test]
fn test_markdown_lists() {
    let md = export("- a\n- b\n  + c\n  + d\n\n#enum(start: 4)[e][f]\n\n/ Term: Desc");
    assert_eq!(md.text, "- a\n- b\n  1. c\n  2. d\n\n4. e\n5. f\n\n**Term**\n: Desc\n",);
    let starts: Vec<Option<u64>> = parse(&md.text)
        .into_iter()
        .filter_map(|event| match event {
            Event::Start(Tag::List(start)) => Some(start),
            _ => None,
        })
        .collect();
    assert_eq!(starts, [None, Some(1), Some(4)]);
}

#[test]
fn test_markdown_tables() {
    let md = export(
        "#table(columns: 2, table.header[A][B], [x | y], [z])\n\n\
         #table(columns: 2, table.cell(colspan: 2)[wide], [a], [b])",
    );
    let events = parse(&md.text);
    let mut cells = vec![];
    for event in &events {
        match event {
            Event::Start(Tag::TableCell) => cells.push(String::new()),
            Event::Text(text) => {
                if let Some(cell) = cells.last_mut() {
                    cell.push_str(text);
                }
            }
            _ => {}
        }
    }
    assert_eq!(cells, ["A", "B", "x | y", "z"]);
    // Merged cells need HTML.
    assert!(md.text.contains("<td colspan=\"2\">wide</td>"));
}

#[test]
fn test_markdown_notes_and_links() {
    let md = export(
        "= Start <start>\nText.#footnote[First *note*.] More.#footnote[Second.] \
         Back to #link(<start>)[the start].",
    );
    let events = parse(&md.text);
    let references: Vec<String> = events
        .iter()
        .filter_map(|event| match event {
            Event::FootnoteReference(label) => Some(label.to_string()),
            _ => None,
        })
        .collect();
    assert_eq!(references, ["1", "2"]);
    let definitions = events
        .iter()
        .filter(|event| matches!(event, Event::Start(Tag::FootnoteDefinition(_))))
        .count();
    assert_eq!(definitions, 2);
    assert!(md.text.ends_with("[^1]: First **note**.\n[^2]: Second.\n"));

    // The heading gets an anchor that the reference links to.
    assert!(md.text.starts_with("## <a id=\"start\"></a>Start"));
    assert!(events.iter().any(|event| matches!(
        event,
        Event::Start(Tag::Link { dest_url, .. }) if dest_url.as_ref() == "#start"
    )));
}

#[test]
fn test_markdown_math() {
    let md = export("$ sum_(i=1)^n x_i = (a + b) / sqrt(c) $ and $alpha^2$.");
    let events = parse(&md.text);
    assert!(events.contains(&Event::DisplayMath(
        "\n\\sum_{i=1}^{n}x_{i}=\\frac{a+b}{\\sqrt{c}}\n".into()
    )));
    assert!(events.contains(&Event::InlineMath("\\alpha^{2}".into())));
}

#[test]
fn test_markdown_code_block() {
    let md = export("```rust\nfn main() {}\n```");
    let events = parse(&md.text);
    assert!(
        events.contains(&Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(
            "rust".into()
        ))))
    );
    assert!(events.contains(&Event::Text("fn main() {}\n".into())));
}

#[test]
fn test_markdown_assets() {
    let source = "#image(bytes(\"<svg xmlns='http://www.w3.org/2000/svg' width='4' \
                  height='4'/>\"), format: \"svg\", alt: \"A box\")\n\
                  #html.frame(rect(width: 4pt, height: 4pt))";

    let md = export_with(source, Some("doc-assets"));
    let paths: Vec<&str> = md.assets.iter().map(|asset| asset.path.as_str()).collect();
    assert_eq!(paths, ["doc-assets/image1.svg", "doc-assets/image2.svg"]);
    let images: Vec<String> = parse(&md.text)
        .into_iter()
        .filter_map(|event| match event {
            Event::Start(Tag::Image { dest_url, .. }) => Some(dest_url.to_string()),
            _ => None,
        })
        .collect();
    assert_eq!(images, paths);
    assert!(md.text.starts_with("![A box](doc-assets/image1.svg)"));

    // Without an asset directory, images are embedded.
    let md = export_with(source, None);
    assert!(md.assets.is_empty());
    assert!(md.text.starts_with("![A box](data:image/svg+xml;base64,"));
}

/// Compiles the source and exports it as Markdown with embedded images.
fn export(source: &str) -> Markdown {
    export_with(source, None)
}

fn export_with(source: &str, assets: Option<&str>) -> Markdown {
    let world = TestWorld::new(source);
    let document = typst::compile::<HtmlDocument>(&world).output.unwrap();
    markdown(&document, &MarkdownOptions { assets: assets.map(Into::into) })
}

/// Parses Markdown with the extensions that GitHub supports.
fn parse(text: &str) -> Vec<Event<'_>> {
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_MATH;
    Parser::new_ext(text, options).collect()
}

struct TestWorld {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    font: Font,
    source: Source,
}

impl TestWorld {
    fn new(text: &str) -> Self {
        let data = typst_assets::fonts().next().unwrap();
        let font = Font::new(Bytes::new(data), 0).unwrap();
        let book = FontBook::from_fonts([&font]);
        let id =
            RootedPath::new(VirtualRoot::Project, VirtualPath::new("main.typ").unwrap())
                .intern();
        Self {
            library: LazyHash::new(
                Library::builder([typst_html::FORMAT])
                    .with_features(Features::all())
                    .build(),
            ),
            book: LazyHash::new(book),
            font,
            source: Source::new(id, text),
        }
    }
}

impl World for TestWorld {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &self.book
    }

    fn main(&self) -> FileId {
        self.source.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.source.id() {
            Ok(self.source.clone())
        } else {
            Err(FileError::NotFound(id.vpath().get_without_slash().into()))
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        Err(FileError::NotFound(id.vpath().get_without_slash().into()))
    }

    fn font(&self, _: usize) -> Option<Font> {
        Some(self.font.clone())
    }

    fn today(&self, _: Option<Duration>) -> Option<Datetime> {
        None
    }
}
