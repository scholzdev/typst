//! Exports Typst documents as DOCX and checks the package's structure and the
//! Word XML it contains.

use std::collections::{BTreeSet, HashSet};
use std::io::{Cursor, Read};

use roxmltree::{Document, Node};
use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Features, Library, LibraryExt, World};
use typst_docx::{DocxOptions, docx};
use typst_html::HtmlDocument;
use zip::ZipArchive;

const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const M: &str = "http://schemas.openxmlformats.org/officeDocument/2006/math";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

const SAMPLE: &str = r#"
#set document(title: [Report], author: ("Ann", "Bob"))
#set heading(numbering: "1.")
#title()

= Intro <intro>
Some *bold*, _italic_, and #link("https://typst.app")[linked] text.
See @intro.#footnote[A *bold* note.]

- one
- two
  + nested

#enum(start: 3)[three][four]

#table(
  columns: 3,
  table.header[A][B][C],
  table.cell(colspan: 2)[wide], table.cell(rowspan: 2)[tall],
  [x], [y],
)

$ x^2 = a / b $ and $alpha$.

#image(
  bytes("<svg xmlns='http://www.w3.org/2000/svg' width='20' height='10'><rect width='20' height='10'/></svg>"),
  format: "svg",
  alt: "A box",
)
"#;

#[test]
fn test_docx_package_is_consistent() {
    let files = build(SAMPLE);
    let types = parse(text(&files, "[Content_Types].xml"));
    let defaults: HashSet<&str> = types
        .descendants()
        .filter(|node| node.has_tag_name("Default"))
        .map(|node| node.attribute("Extension").unwrap())
        .collect();
    let overrides: BTreeSet<&str> = types
        .descendants()
        .filter(|node| node.has_tag_name("Override"))
        .map(|node| node.attribute("PartName").unwrap())
        .collect();

    for (name, data) in &files {
        // Every part has a content type.
        let extension = name.rsplit_once('.').unwrap().1;
        let part = format!("/{name}");
        assert!(
            defaults.contains(extension) || overrides.contains(part.as_str()),
            "{name} has no content type",
        );

        // Every XML part is well-formed.
        if extension == "xml" || extension == "rels" {
            parse(std::str::from_utf8(data).unwrap());
        }
    }
    for part in &overrides {
        assert!(file(&files, &part[1..]).is_some(), "{part} is missing");
    }

    // Every relationship points at an existing part and every reference to a
    // relationship resolves.
    for (name, _) in &files {
        let Some((dir, base)) = rels_of(name) else { continue };
        let Some(rels) = file(&files, &format!("{dir}_rels/{base}.rels")) else {
            continue;
        };
        let rels = parse(std::str::from_utf8(rels).unwrap());
        let mut ids = HashSet::new();
        for rel in rels.descendants().filter(|node| node.has_tag_name("Relationship")) {
            ids.insert(rel.attribute("Id").unwrap());
            if rel.attribute("TargetMode") != Some("External") {
                let target = format!("{dir}{}", rel.attribute("Target").unwrap());
                let target = target.trim_start_matches('/');
                assert!(file(&files, target).is_some(), "{target} is missing");
            }
        }
        if name.ends_with(".xml") {
            let part = parse(text(&files, name));
            for node in part.descendants() {
                for attr in node.attributes() {
                    if attr.namespace() == Some(R) {
                        assert!(ids.contains(attr.value()), "{name}: {}", attr.value());
                    }
                }
            }
        }
    }
}

#[test]
fn test_docx_text() {
    let files = build(SAMPLE);
    let doc = parse(text(&files, "word/document.xml"));
    let styles: Vec<&str> = w_all(&doc, "pStyle")
        .map(|node| node.attribute((W, "val")).unwrap())
        .collect();
    assert_eq!(styles[..2], ["Title", "Heading1"]);

    let run = |content: &str| {
        w_all(&doc, "t")
            .find(|node| node.text() == Some(content))
            .and_then(|node| node.parent())
            .unwrap()
    };
    let props = |run: Node| -> Vec<String> {
        run.children()
            .filter(|node| node.has_tag_name((W, "rPr")))
            .flat_map(|node| node.children())
            .filter(|node| node.is_element())
            .map(|node| node.tag_name().name().to_string())
            .collect()
    };
    assert_eq!(props(run("bold")), ["b"]);
    assert_eq!(props(run("italic")), ["i"]);

    // External links go through a relationship, internal ones to a bookmark.
    let links: Vec<Node> = w_all(&doc, "hyperlink").collect();
    let rels = parse(text(&files, "word/_rels/document.xml.rels"));
    let id = links[0].attribute((R, "id")).unwrap();
    let rel = rels
        .descendants()
        .find(|node| node.attribute("Id") == Some(id))
        .unwrap();
    assert_eq!(rel.attribute("Target"), Some("https://typst.app"));
    assert_eq!(rel.attribute("TargetMode"), Some("External"));
    let anchor = links[1].attribute((W, "anchor")).unwrap();
    assert!(
        w_all(&doc, "bookmarkStart")
            .any(|node| node.attribute((W, "name")) == Some(anchor))
    );
}

#[test]
fn test_docx_lists() {
    let files = build(SAMPLE);
    let doc = parse(text(&files, "word/document.xml"));
    let items: Vec<(String, &str, &str)> = w_all(&doc, "numPr")
        .map(|num| {
            let par = num.parent().unwrap().parent().unwrap();
            let text = w_all_in(par, "t").filter_map(|t| t.text()).collect();
            let level = w_all_in(num, "ilvl").next().unwrap().attribute((W, "val"));
            let id = w_all_in(num, "numId").next().unwrap().attribute((W, "val"));
            (text, level.unwrap(), id.unwrap())
        })
        .collect();
    let texts: Vec<&str> = items.iter().map(|(text, ..)| text.as_str()).collect();
    assert_eq!(texts, ["one", "two", "nested", "three", "four"]);
    assert_eq!(items[2].1, "1");

    // Each list has its own numbering with the right format and start.
    let numbering = parse(text(&files, "word/numbering.xml"));
    let level0 = |id: &str| {
        let abstract_id = numbering
            .descendants()
            .find(|node| {
                node.has_tag_name((W, "num")) && node.attribute((W, "numId")) == Some(id)
            })
            .and_then(|num| w_all_in(num, "abstractNumId").next())
            .and_then(|node| node.attribute((W, "val")))
            .unwrap();
        let def = numbering
            .descendants()
            .find(|node| {
                node.has_tag_name((W, "abstractNum"))
                    && node.attribute((W, "abstractNumId")) == Some(abstract_id)
            })
            .unwrap();
        let lvl = w_all_in(def, "lvl").next().unwrap();
        let get = |name| w_all_in(lvl, name).next()?.attribute((W, "val"));
        (get("numFmt").unwrap(), get("start"))
    };
    assert_eq!(level0(items[0].2).0, "bullet");
    assert_ne!(items[0].2, items[2].2);
    assert_eq!(level0(items[3].2), ("decimal", Some("3")));
}

#[test]
fn test_docx_table() {
    let files = build(SAMPLE);
    let doc = parse(text(&files, "word/document.xml"));
    let table = w_all(&doc, "tbl").next().unwrap();
    assert_eq!(w_all_in(table, "gridCol").count(), 3);
    let rows: Vec<Node> =
        table.children().filter(|node| node.has_tag_name((W, "tr"))).collect();
    assert_eq!(rows.len(), 3);
    assert_eq!(w_all_in(rows[0], "tblHeader").count(), 1);

    let cells = |row: Node| -> Vec<(String, Option<String>, Option<String>)> {
        row.children()
            .filter(|node| node.has_tag_name((W, "tc")))
            .map(|cell| {
                let attr = |name| {
                    w_all_in(cell, name).next().map(|node| {
                        node.attribute((W, "val")).unwrap_or("continue").into()
                    })
                };
                let text = w_all_in(cell, "t").filter_map(|t| t.text()).collect();
                (text, attr("gridSpan"), attr("vMerge"))
            })
            .collect()
    };
    assert_eq!(
        cells(rows[1]),
        [
            ("wide".into(), Some("2".into()), None),
            ("tall".into(), None, Some("restart".into())),
        ],
    );
    assert_eq!(
        cells(rows[2]),
        [
            ("x".into(), None, None),
            ("y".into(), None, None),
            ("".into(), None, Some("continue".into())),
        ],
    );
}

#[test]
fn test_docx_footnotes() {
    let files = build(SAMPLE);
    let doc = parse(text(&files, "word/document.xml"));
    let reference = w_all(&doc, "footnoteReference").next().unwrap();
    let id = reference.attribute((W, "id")).unwrap();

    let notes = parse(text(&files, "word/footnotes.xml"));
    let note = notes
        .descendants()
        .find(|node| {
            node.has_tag_name((W, "footnote"))
                && node.attribute((W, "id")) == Some(id)
                && node.attribute((W, "type")).is_none()
        })
        .unwrap();
    let content: String = w_all_in(note, "t").filter_map(|t| t.text()).collect();
    assert_eq!(content, " A bold note.");
    assert_eq!(w_all_in(note, "footnoteRef").count(), 1);
    assert_eq!(w_all_in(note, "b").count(), 1);

    let settings = parse(text(&files, "word/settings.xml"));
    assert_eq!(w_all(&settings, "footnotePr").count(), 1);
}

#[test]
fn test_docx_math() {
    let files = build(SAMPLE);
    let doc = parse(text(&files, "word/document.xml"));
    let math = |name| doc.descendants().filter(move |node| node.has_tag_name((M, name)));
    assert_eq!(math("oMathPara").count(), 1);
    assert_eq!(math("oMath").count(), 2);
    assert_eq!(math("sSup").count(), 1);
    assert_eq!(math("f").count(), 1);
    let symbols: String = math("t").filter_map(|t| t.text()).collect();
    assert_eq!(symbols, "𝑥2=𝑎𝑏𝛼");
}

#[test]
fn test_docx_image() {
    let files = build(SAMPLE);
    let doc = parse(text(&files, "word/document.xml"));
    let picture = doc
        .descendants()
        .find(|node| node.tag_name().name() == "docPr")
        .unwrap();
    assert_eq!(picture.attribute("descr"), Some("A box"));
    let extent = doc
        .descendants()
        .find(|node| node.tag_name().name() == "extent")
        .unwrap();
    // 20 by 10 CSS pixels are 15 by 7.5 points.
    assert_eq!(extent.attribute("cx"), Some("190500"));
    assert_eq!(extent.attribute("cy"), Some("95250"));

    // An SVG image has a PNG fallback for older readers.
    let media: Vec<&str> = files
        .iter()
        .map(|(name, _)| name.as_str())
        .filter(|name| name.starts_with("word/media/"))
        .collect();
    assert_eq!(media, ["word/media/image1.png", "word/media/image1.svg"]);
}

#[test]
fn test_docx_unrenderable_frame_warns() {
    // A PNG with a valid header and truncated pixel data decodes only when
    // rendered.
    let source = format!("#html.frame(image(bytes(({PNG})), format: \"png\"))");
    let world = TestWorld::new(&source);
    let document = typst::compile::<HtmlDocument>(&world).output.unwrap();
    let options = DocxOptions { modified: None };
    let warned = docx(&document, &options);
    assert!(warned.output.is_ok());
    let messages: Vec<_> = warned.warnings.iter().map(|w| w.message.as_str()).collect();
    assert!(
        messages.iter().any(|m| m.starts_with("failed to render a frame")),
        "{messages:?}"
    );
}

const PNG: &str = "137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 10, 73, 68, 65, 84, 120, 156, 99, 0, 1, 0, 0, 5, 0, 1";

#[test]
fn test_docx_page_setup() {
    let section = |source: &str| {
        let files = build(source);
        let doc = parse(text(&files, "word/document.xml"));
        let size = w_all(&doc, "pgSz").next().unwrap();
        let margin = w_all(&doc, "pgMar").next().unwrap();
        let get = |node: Node, name| node.attribute((W, name)).unwrap().to_string();
        [get(size, "w"), get(size, "h"), get(margin, "top"), get(margin, "left")]
    };

    // Without a page set rule, the page is A4 with Typst's default margins.
    assert_eq!(section("Hi"), ["11906", "16838", "1417", "1417"]);
    assert_eq!(
        section("#set page(paper: \"us-letter\", margin: (x: 1in, y: 2cm))\nHi"),
        ["12240", "15840", "1134", "1440"],
    );
    assert_eq!(
        section("#set page(paper: \"a5\")\n#set page(flipped: true)\nHi")[..2],
        ["11906", "8391"],
    );
}

#[test]
fn test_docx_metadata_and_reproducibility() {
    let first = build(SAMPLE);
    assert_eq!(first, build(SAMPLE));

    let core = parse(text(&first, "docProps/core.xml"));
    let get =
        |name| core.descendants().find(|node| node.tag_name().name() == name)?.text();
    assert_eq!(get("title"), Some("Report"));
    assert_eq!(get("creator"), Some("Ann; Bob"));
    assert_eq!(get("modified"), Some("2025-01-02T03:04:05Z"));
}

/// Compiles the source and exports it as DOCX, returning the package's parts.
fn build(source: &str) -> Vec<(String, Vec<u8>)> {
    let world = TestWorld::new(source);
    let document = typst::compile::<HtmlDocument>(&world).output.unwrap();
    let options = DocxOptions {
        modified: Datetime::from_ymd_hms(2025, 1, 2, 3, 4, 5),
    };
    let data = docx(&document, &options).output.unwrap();
    let mut archive = ZipArchive::new(Cursor::new(data)).unwrap();
    (0..archive.len())
        .map(|i| {
            let mut file = archive.by_index(i).unwrap();
            let mut data = Vec::new();
            file.read_to_end(&mut data).unwrap();
            (file.name().to_string(), data)
        })
        .collect()
}

/// The directory and file name of a part, for finding its relationships.
fn rels_of(name: &str) -> Option<(&str, &str)> {
    if name.ends_with(".rels") {
        return None;
    }
    Some(match name.rsplit_once('/') {
        Some((dir, base)) => (&name[..=dir.len()], base),
        None => ("", name),
    })
}

fn file<'a>(files: &'a [(String, Vec<u8>)], name: &str) -> Option<&'a [u8]> {
    files
        .iter()
        .find(|(file, _)| file == name)
        .map(|(_, data)| data.as_slice())
}

fn text<'a>(files: &'a [(String, Vec<u8>)], name: &str) -> &'a str {
    std::str::from_utf8(file(files, name).unwrap_or_else(|| panic!("{name} is missing")))
        .unwrap()
}

fn parse(text: &str) -> Document<'_> {
    Document::parse(text).unwrap()
}

fn w_all<'a, 'input>(
    doc: &'a Document<'input>,
    name: &'static str,
) -> impl Iterator<Item = Node<'a, 'input>> {
    doc.descendants().filter(move |node| node.has_tag_name((W, name)))
}

fn w_all_in<'a, 'input>(
    node: Node<'a, 'input>,
    name: &'static str,
) -> impl Iterator<Item = Node<'a, 'input>> {
    node.descendants().filter(move |node| node.has_tag_name((W, name)))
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
                Library::builder([typst_html::FORMAT, typst_docx::FORMAT])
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
