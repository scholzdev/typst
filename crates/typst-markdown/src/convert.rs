//! Converts the HTML DOM into Markdown text.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use ecow::{EcoString, eco_format};
use rustc_hash::FxHashMap;
use typst_html::{HtmlAttr, HtmlElement, HtmlFrame, HtmlNode, attr};
use typst_layout::Page;
use typst_library::foundations::{Bytes, Content, Smart};
use typst_library::layout::Sides;
use typst_library::visualize::Paint;
use typst_svg::{SvgFormatOptions, SvgOptions};

use crate::latex::latex;
use crate::{Asset, Markdown};

/// Converts a document's root element into Markdown.
pub fn convert(root: &HtmlElement, assets: Option<EcoString>) -> Markdown {
    let mut writer = Writer {
        notes: FxHashMap::default(),
        numbers: FxHashMap::default(),
        definitions: Vec::new(),
        anchors: Vec::new(),
        assets: Assets { dir: assets, files: Vec::new() },
    };
    writer.prepare(root);

    let mut blocks = writer.blocks(&root.children);
    if !writer.definitions.is_empty() {
        blocks.push(writer.definitions.join("\n"));
    }
    let mut text = blocks.join("\n\n");
    if !text.is_empty() {
        text.push('\n');
    }
    Markdown { text, assets: writer.assets.files }
}

/// Writes Markdown for HTML nodes.
struct Writer<'a> {
    /// The note entries of footnote and endnote sections, by `id`.
    notes: FxHashMap<&'a str, &'a HtmlElement>,
    /// The Markdown footnote numbers of the notes referenced so far.
    numbers: FxHashMap<&'a str, usize>,
    /// The footnote definitions, in order of first reference.
    definitions: Vec<String>,
    /// The `id`s that links point to, which need an explicit anchor.
    anchors: Vec<&'a str>,
    assets: Assets,
}

impl<'a> Writer<'a> {
    /// Collects link targets and notes before conversion.
    fn prepare(&mut self, elem: &'a HtmlElement) {
        // Links from a note back to its reference are dropped.
        if is_backlink(elem) {
            return;
        }
        if let Some(id) =
            elem.attrs.get(attr::href).and_then(|href| href.strip_prefix('#'))
        {
            self.anchors.push(id);
        }
        if is_note_section(elem) {
            for li in descendants(elem, "li") {
                if let Some(id) = li.attrs.get(attr::id) {
                    self.notes.insert(id, li);
                }
            }
        }
        for child in element_children(elem) {
            self.prepare(child);
        }
    }

    /// Converts nodes into a sequence of blocks.
    fn blocks(&mut self, nodes: impl IntoIterator<Item = &'a HtmlNode>) -> Vec<String> {
        let mut blocks = Vec::new();
        let mut inline = Inline::default();
        for node in nodes {
            match node {
                HtmlNode::Element(elem) if is_block(elem) => {
                    inline.finish_into(&mut blocks);
                    self.block(elem, &mut blocks);
                }
                _ => self.inline(node, &mut inline),
            }
        }
        inline.finish_into(&mut blocks);
        blocks
    }

    /// Converts a block-level element.
    fn block(&mut self, elem: &'a HtmlElement, blocks: &mut Vec<String>) {
        let name = elem.tag.resolve();
        let name = name.as_str();
        if is_hidden(elem) || is_skipped(name) || is_note_section(elem) {
            return;
        }

        if let Some(level) = heading_level(elem, name) {
            let mut inline = Inline::default();
            if let Some(anchor) = self.anchor(elem) {
                inline.raw(&anchor);
            }
            self.inline_children(elem, &mut inline);
            let text = inline.finish().replace("\\\n", " ");
            blocks.push(format!("{} {text}", "#".repeat(level)));
            return;
        }
        if let Some(anchor) = self.anchor(elem) {
            blocks.push(anchor);
        }

        match name {
            "ul" | "ol" | "menu" => blocks.push(self.list(elem, name == "ol")),
            "dl" => blocks.push(self.description_list(elem)),
            "blockquote" => {
                let inner = self.blocks(&elem.children).join("\n\n");
                blocks.push(prefix_lines(&inner, "> ", ">"));
            }
            "pre" => blocks.push(code_block(elem)),
            "hr" => blocks.push("---".into()),
            "table" => blocks.push(self.table(elem)),
            "math" => blocks.push(format!("$$\n{}\n$$", latex(elem))),
            "img" | "dt" | "figcaption" | "caption" | "summary" => {
                let mut inline = Inline::default();
                self.inline_element(elem, &mut inline);
                inline.finish_into(blocks);
            }
            _ => blocks.extend(self.blocks(&elem.children)),
        }
    }

    /// Converts an inline node.
    fn inline(&mut self, node: &'a HtmlNode, out: &mut Inline) {
        match node {
            HtmlNode::Tag(_) => {}
            HtmlNode::Text(text, _) => out.text(text),
            HtmlNode::Frame(frame) => {
                let url = self.assets.svg(frame_svg(frame));
                out.raw(&format!("![]({})", destination(&url)));
            }
            HtmlNode::Element(elem) => self.inline_element(elem, out),
        }
    }

    /// Converts the children of an element as inline content.
    fn inline_children(&mut self, elem: &'a HtmlElement, out: &mut Inline) {
        for child in &elem.children {
            self.inline(child, out);
        }
    }

    /// Converts an inline element.
    fn inline_element(&mut self, elem: &'a HtmlElement, out: &mut Inline) {
        let name = elem.tag.resolve();
        let name = name.as_str();
        if is_hidden(elem) || is_skipped(name) {
            return;
        }
        if let Some(anchor) = self.anchor(elem) {
            out.raw(&anchor);
        }

        match name {
            "strong" | "b" => self.wrap(elem, out, "**", "**"),
            "em" | "i" | "cite" | "dfn" | "var" => self.wrap(elem, out, "*", "*"),
            "s" | "del" | "strike" => self.wrap(elem, out, "~~", "~~"),
            "code" => out.raw(&code_span(&collapse(&text_content(elem)))),
            "a" => self.link(elem, out),
            "br" => out.raw("\\\n"),
            "img" => {
                let src =
                    elem.attrs.get(attr::src).map(|s| s.as_str()).unwrap_or_default();
                let alt =
                    elem.attrs.get(attr::alt).map(|s| s.as_str()).unwrap_or_default();
                let url = self.assets.url(src);
                out.raw(&format!("![{}]({})", escape(alt, ' ', ' '), destination(&url)));
            }
            "math" => {
                let latex = latex(elem);
                if !latex.is_empty() {
                    out.raw(&format!("${latex}$"));
                }
            }
            "sup"
                if elem.attrs.get(attr::role).map(|r| r.as_str())
                    == Some("doc-noteref") =>
            {
                self.note(elem, out);
            }
            "sup" | "sub" | "u" | "ins" | "mark" | "small" | "kbd" | "abbr" | "q" => {
                self.wrap(elem, out, &format!("<{name}>"), &format!("</{name}>"));
            }
            _ => self.inline_children(elem, out),
        }
    }

    /// Surrounds an element's content with markup, keeping surrounding
    /// whitespace outside of it as Markdown requires.
    fn wrap(&mut self, elem: &'a HtmlElement, out: &mut Inline, open: &str, close: &str) {
        let mut inner = Inline::default();
        self.inline_children(elem, &mut inner);
        let content = inner.0.trim();
        if inner.0.starts_with(' ') {
            out.text(" ");
        }
        if !content.is_empty() {
            out.raw(open);
            out.raw(content);
            out.raw(close);
        }
        if inner.0.ends_with(' ') && !content.is_empty() {
            out.text(" ");
        }
    }

    /// Converts a link.
    fn link(&mut self, elem: &'a HtmlElement, out: &mut Inline) {
        let Some(href) = elem.attrs.get(attr::href) else {
            self.inline_children(elem, out);
            return;
        };
        let mut inner = Inline::default();
        self.inline_children(elem, &mut inner);
        let label = inner.0.trim();
        let label = if label.is_empty() { escape(href, ' ', ' ') } else { label.into() };
        out.raw(&format!("[{label}]({})", destination(href)));
    }

    /// Converts a reference to a footnote or endnote into a Markdown footnote.
    fn note(&mut self, elem: &'a HtmlElement, out: &mut Inline) {
        let target = descendants(elem, "a")
            .into_iter()
            .find_map(|a| a.attrs.get(attr::href))
            .and_then(|href| href.strip_prefix('#'));
        let Some((target, entry)) =
            target.and_then(|target| Some((target, *self.notes.get(target)?)))
        else {
            self.wrap(elem, out, "<sup>", "</sup>");
            return;
        };

        let number = match self.numbers.get(target) {
            Some(&number) => number,
            None => {
                let number = self.numbers.len() + 1;
                self.numbers.insert(target, number);
                // Reserve the slot before converting, since the note may
                // reference further notes.
                self.definitions.push(String::new());
                let content = entry.children.iter().filter(
                    |child| !matches!(child, HtmlNode::Element(e) if is_backlink(e)),
                );
                let content = self.blocks(content).join("\n\n");
                self.definitions[number - 1] = definition(number, &content);
                number
            }
        };
        out.raw(&format!("[^{number}]"));
    }

    /// Converts a list.
    fn list(&mut self, elem: &'a HtmlElement, ordered: bool) -> String {
        let plain = style(elem).contains("list-style-type: none");
        let items: Vec<&HtmlElement> = children(elem, "li").collect();
        // Typst wraps the items of wide lists in paragraphs. In tight lists,
        // only items with nested blocks have them.
        let tight = !items.iter().all(|li| children(li, "p").next().is_some());
        let separator = if tight { "\n" } else { "\n\n" };
        let reversed = elem.attrs.get(attr::reversed).is_some();
        let mut number = elem
            .attrs
            .get(attr::start)
            .and_then(|start| start.parse::<i64>().ok())
            .unwrap_or(if reversed { items.len() as i64 } else { 1 });

        let mut out = Vec::new();
        for li in items {
            if let Some(value) = li.attrs.get(attr::value).and_then(|v| v.parse().ok()) {
                number = value;
            }
            let marker = if ordered && !plain {
                format!("{}.", number.max(0))
            } else {
                "-".into()
            };
            let content = self.blocks(&li.children).join(separator);
            out.push(hang(&marker, &content, marker.len() + 1));
            number += if reversed { -1 } else { 1 };
        }
        out.join(separator)
    }

    /// Converts a description list into terms in bold followed by their
    /// descriptions after a colon.
    fn description_list(&mut self, elem: &'a HtmlElement) -> String {
        let mut out = Vec::new();
        for child in element_children(elem) {
            match child.tag.resolve().as_str() {
                "dt" => {
                    let mut term = Inline::default();
                    self.wrap(child, &mut term, "**", "**");
                    out.push(term.finish());
                }
                "dd" => {
                    let content = self.blocks(&child.children).join("\n\n");
                    out.push(hang(":", &content, 2));
                }
                _ => self.block(child, &mut out),
            }
        }
        out.join("\n")
    }

    /// Converts a table into a GitHub table if it is simple enough and into
    /// HTML otherwise.
    fn table(&mut self, elem: &'a HtmlElement) -> String {
        let rows = table_rows(elem);
        let cells: Vec<Vec<&HtmlElement>> = rows
            .iter()
            .map(|row| {
                element_children(row)
                    .filter(|cell| matches!(cell.tag.resolve().as_str(), "td" | "th"))
                    .collect()
            })
            .collect();

        let columns = cells.first().map_or(0, Vec::len);
        let simple = columns > 0
            && cells.iter().all(|row| row.len() == columns)
            && cells.iter().flatten().all(|cell| {
                cell.attrs.get(attr::colspan).is_none_or(|v| v == "1")
                    && cell.attrs.get(attr::rowspan).is_none_or(|v| v == "1")
                    && !has_block(cell)
            });
        if !simple {
            let mut out = String::new();
            self.html_element(elem, &mut out);
            return out;
        }

        // Markdown tables need a header, so the first row is one even if the
        // document does not mark it as such.
        let mut lines = Vec::new();
        for (i, row) in cells.iter().enumerate() {
            let texts: Vec<String> = row
                .iter()
                .map(|cell| {
                    let mut inline = Inline::default();
                    self.inline_children(cell, &mut inline);
                    inline.finish().replace("\\\n", "<br>")
                })
                .collect();
            lines.push(format!("| {} |", texts.join(" | ")));
            if i == 0 {
                lines.push(format!("|{}", " --- |".repeat(columns)));
            }
        }
        lines.join("\n")
    }

    /// Writes a node as HTML, for content that Markdown cannot express.
    fn html(&mut self, node: &'a HtmlNode, out: &mut String) {
        match node {
            HtmlNode::Tag(_) => {}
            HtmlNode::Text(text, _) => out.push_str(&escape_html(text)),
            HtmlNode::Frame(frame) => {
                let url = self.assets.svg(frame_svg(frame));
                out.push_str(&format!("<img src=\"{}\">", escape_html(&url)));
            }
            HtmlNode::Element(elem) => self.html_element(elem, out),
        }
    }

    /// Writes an element as HTML.
    fn html_element(&mut self, elem: &'a HtmlElement, out: &mut String) {
        let name = elem.tag.resolve();
        out.push('<');
        out.push_str(name.as_str());
        for (attr, value) in &elem.attrs.0 {
            if *attr == attr::style {
                continue;
            }
            let value =
                if *attr == attr::src { self.assets.url(value) } else { value.clone() };
            out.push_str(&format!(" {}=\"{}\"", attr.resolve(), escape_html(&value)));
        }
        out.push('>');
        if typst_html::tag::is_void(elem.tag) {
            return;
        }
        for child in &elem.children {
            self.html(child, out);
        }
        out.push_str(&format!("</{}>", name.as_str()));
    }

    /// An HTML anchor for an element that a link points to.
    fn anchor(&self, elem: &HtmlElement) -> Option<String> {
        let id = elem.attrs.get(attr::id)?;
        self.anchors
            .contains(&id.as_str())
            .then(|| format!("<a id=\"{}\"></a>", escape_html(id)))
    }
}

/// Inline Markdown that is being built.
#[derive(Default)]
struct Inline(String);

impl Inline {
    /// Adds text, collapsing whitespace like HTML and escaping characters
    /// that Markdown would interpret.
    fn text(&mut self, text: &str) {
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            if c.is_whitespace() && c != '\u{a0}' {
                if !self.0.ends_with([' ', '\n']) {
                    self.0.push(' ');
                }
                continue;
            }
            let prev = self.0.chars().last().unwrap_or(' ');
            let next = chars.peek().copied().unwrap_or(' ');
            self.0.push_str(&escape(c.encode_utf8(&mut [0; 4]), prev, next));
        }
    }

    /// Adds Markdown as is.
    fn raw(&mut self, markdown: &str) {
        self.0.push_str(markdown);
    }

    /// Finishes the content for use within a line, like in a heading.
    fn finish(self) -> String {
        self.0.trim().to_string()
    }

    /// Finishes the content as a paragraph.
    fn paragraph(self) -> String {
        self.0
            .trim()
            .lines()
            .map(|line| escape_line_start(line.trim_start()))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Finishes the content as a paragraph, if there is any, and resets it.
    fn finish_into(&mut self, blocks: &mut Vec<String>) {
        let paragraph = std::mem::take(self).paragraph();
        if !paragraph.is_empty() {
            blocks.push(paragraph);
        }
    }
}

/// Files that the Markdown links to.
struct Assets {
    /// The directory to place them in, or `None` to embed them.
    dir: Option<EcoString>,
    files: Vec<Asset>,
}

impl Assets {
    /// The URL under which an image source is available.
    fn url(&mut self, src: &str) -> EcoString {
        if self.dir.is_none() {
            return src.into();
        }
        let Some((mime, data)) = src
            .strip_prefix("data:")
            .and_then(|rest| rest.split_once(";base64,"))
            .and_then(|(mime, data)| Some((mime, BASE64.decode(data).ok()?)))
        else {
            return src.into();
        };
        let extension = match mime {
            "image/png" => "png",
            "image/jpeg" => "jpg",
            "image/gif" => "gif",
            "image/webp" => "webp",
            "image/svg+xml" => "svg",
            _ => "bin",
        };
        self.add(data, extension)
    }

    /// The URL under which an SVG image is available.
    fn svg(&mut self, svg: String) -> EcoString {
        if self.dir.is_none() {
            return eco_format!("data:image/svg+xml;base64,{}", BASE64.encode(svg));
        }
        self.add(svg.into_bytes(), "svg")
    }

    /// Adds a file, reusing an identical one.
    fn add(&mut self, data: Vec<u8>, extension: &str) -> EcoString {
        if let Some(asset) = self.files.iter().find(|asset| *asset.data == *data) {
            return asset.path.clone();
        }
        let dir = self.dir.as_deref().unwrap_or_default();
        let path = eco_format!("{dir}/image{}.{extension}", self.files.len() + 1);
        self.files.push(Asset { path: path.clone(), data: Bytes::new(data) });
        path
    }
}

/// Renders a laid-out frame as an SVG image.
fn frame_svg(frame: &HtmlFrame) -> String {
    let page = Page {
        frame: frame.inner.clone(),
        bleed: Sides::default(),
        fill: Smart::Custom(None::<Paint>),
        numbering: None,
        supplement: Content::empty(),
        number: 1,
    };
    typst_svg::svg(&page, &SvgOptions::default().resolve(&SvgFormatOptions::default()))
}

/// Writes a fenced code block.
fn code_block(pre: &HtmlElement) -> String {
    let lang = descendants(pre, "code")
        .into_iter()
        .find_map(|code| code.attrs.get(HtmlAttr::constant("data-lang")))
        .map(|lang| lang.as_str())
        .unwrap_or_default();
    let text = text_content(pre);
    let text = text.strip_suffix('\n').unwrap_or(&text);
    let fence = "`".repeat(longest_run(text, '`').max(2) + 1);
    format!("{fence}{lang}\n{text}\n{fence}")
}

/// Writes a code span.
fn code_span(text: &str) -> String {
    if text.is_empty() {
        // Markdown has no empty code span.
        return String::new();
    }
    let fence = "`".repeat(longest_run(text, '`') + 1);
    let pad = if text.starts_with('`') || text.ends_with('`') { " " } else { "" };
    format!("{fence}{pad}{text}{pad}{fence}")
}

/// The length of the longest run of a character.
fn longest_run(text: &str, c: char) -> usize {
    let mut longest = 0;
    let mut current = 0;
    for ch in text.chars() {
        current = if ch == c { current + 1 } else { 0 };
        longest = longest.max(current);
    }
    longest
}

/// Writes a footnote definition.
fn definition(number: usize, content: &str) -> String {
    hang(&format!("[^{number}]:"), content, 4)
}

/// Places content after a marker, indenting continuation lines.
fn hang(marker: &str, content: &str, indent: usize) -> String {
    let mut out = String::from(marker);
    for (i, line) in content.lines().enumerate() {
        if i > 0 {
            out.push('\n');
            if !line.is_empty() {
                out.push_str(&" ".repeat(indent));
            }
        } else if !line.is_empty() {
            out.push(' ');
        }
        out.push_str(line);
    }
    out
}

/// Prefixes every line, using a different prefix for empty lines.
fn prefix_lines(text: &str, prefix: &str, empty: &str) -> String {
    text.lines()
        .map(
            |line| {
                if line.is_empty() {
                    empty.to_string()
                } else {
                    format!("{prefix}{line}")
                }
            },
        )
        .collect::<Vec<_>>()
        .join("\n")
}

/// Escapes a character sequence that Markdown would interpret. The
/// neighboring characters decide whether an underscore is inside a word.
fn escape(text: &str, prev: char, next: char) -> String {
    let mut out = String::new();
    let chars: Vec<char> = text.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        let special = match c {
            '\\' | '`' | '*' | '[' | ']' | '<' | '>' | '|' | '$' | '~' => true,
            '_' => {
                let before = if i == 0 { prev } else { chars[i - 1] };
                let after = chars.get(i + 1).copied().unwrap_or(next);
                !(before.is_alphanumeric() && after.is_alphanumeric())
            }
            _ => false,
        };
        if special {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Escapes characters at the start of a line that would begin a block.
fn escape_line_start(line: &str) -> String {
    if line.starts_with(['#', '-', '+', '=']) {
        return format!("\\{line}");
    }
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 && line[digits..].starts_with(['.', ')']) {
        return format!("{}\\{}", &line[..digits], &line[digits..]);
    }
    line.to_string()
}

/// Escapes text for HTML.
fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Formats a link destination.
fn destination(url: &str) -> String {
    if url.contains([' ', '(', ')', '<', '>']) {
        format!("<{}>", url.replace('<', "%3C").replace('>', "%3E"))
    } else {
        url.to_string()
    }
}

/// Collapses whitespace like HTML does.
fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether an element starts a block.
fn is_block(elem: &HtmlElement) -> bool {
    match elem.tag.resolve().as_str() {
        "address" | "article" | "aside" | "blockquote" | "body" | "caption" | "dd"
        | "details" | "dialog" | "div" | "dl" | "dt" | "fieldset" | "figcaption"
        | "figure" | "footer" | "form" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
        | "header" | "hgroup" | "hr" | "html" | "li" | "main" | "menu" | "nav" | "ol"
        | "p" | "pre" | "section" | "summary" | "table" | "ul" => true,
        "math" => {
            elem.attrs.get(attr::mathml::display).map(|d| d.as_str()) == Some("block")
        }
        "img" => style(elem).contains("display: block"),
        _ => false,
    }
}

/// Whether an element contains block-level content.
fn has_block(elem: &HtmlElement) -> bool {
    element_children(elem).any(|child| is_block(child) || has_block(child))
}

/// Whether an element and its content are not exported.
fn is_skipped(name: &str) -> bool {
    matches!(
        name,
        "head"
            | "script"
            | "style"
            | "template"
            | "title"
            | "meta"
            | "link"
            | "input"
            | "button"
            | "select"
            | "textarea"
            | "noscript"
    )
}

/// Whether an element links from a note back to its reference.
fn is_backlink(elem: &HtmlElement) -> bool {
    elem.attrs.get(attr::role).map(|r| r.as_str()) == Some("doc-backlink")
}

fn is_hidden(elem: &HtmlElement) -> bool {
    style(elem).contains("display: none")
}

/// The level of a heading element, with `<h1>` as level one.
fn heading_level(elem: &HtmlElement, name: &str) -> Option<usize> {
    match name {
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => name[1..].parse().ok(),
        "div" if elem.attrs.get(attr::role).map(|r| r.as_str()) == Some("heading") => {
            Some(
                elem.attrs
                    .get(attr::aria_level)
                    .and_then(|level| level.parse::<usize>().ok())
                    .unwrap_or(6)
                    .min(6),
            )
        }
        _ => None,
    }
}

/// Whether an element is the section for footnotes or endnotes.
fn is_note_section(elem: &HtmlElement) -> bool {
    elem.tag == typst_html::tag::section
        && elem.attrs.get(attr::role).map(|r| r.as_str()) == Some("doc-endnotes")
}

/// The rows of a table, including those in its sections.
fn table_rows(table: &HtmlElement) -> Vec<&HtmlElement> {
    let mut rows = Vec::new();
    for child in element_children(table) {
        match child.tag.resolve().as_str() {
            "tr" => rows.push(child),
            "thead" | "tbody" | "tfoot" => rows.extend(children(child, "tr")),
            _ => {}
        }
    }
    rows
}

fn style(elem: &HtmlElement) -> &str {
    elem.attrs.get(attr::style).map(|s| s.as_str()).unwrap_or_default()
}

/// The element children of an element.
fn element_children(elem: &HtmlElement) -> impl Iterator<Item = &HtmlElement> {
    elem.children.iter().filter_map(|child| match child {
        HtmlNode::Element(child) => Some(child),
        _ => None,
    })
}

/// The element children with the given tag name.
fn children<'a>(
    elem: &'a HtmlElement,
    name: &'a str,
) -> impl Iterator<Item = &'a HtmlElement> {
    element_children(elem).filter(move |child| child.tag.resolve().as_str() == name)
}

/// The descendants with the given tag name.
fn descendants<'a>(elem: &'a HtmlElement, name: &'a str) -> Vec<&'a HtmlElement> {
    let mut out = Vec::new();
    for child in element_children(elem) {
        if child.tag.resolve().as_str() == name {
            out.push(child);
        }
        out.extend(descendants(child, name));
    }
    out
}

/// The text content of an element.
fn text_content(elem: &HtmlElement) -> String {
    let mut text = String::new();
    for child in &elem.children {
        match child {
            HtmlNode::Text(t, _) => text.push_str(t),
            HtmlNode::Element(child) => text.push_str(&text_content(child)),
            _ => {}
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_escape() {
        assert_eq!(escape("a_b *c* [d]", ' ', ' '), "a_b \\*c\\* \\[d\\]");
        assert_eq!(escape("_x_", ' ', ' '), "\\_x\\_");
        assert_eq!(escape_line_start("# not a heading"), "\\# not a heading");
        assert_eq!(escape_line_start("2024. A year"), "2024\\. A year");
        assert_eq!(escape_line_start("word"), "word");
    }

    #[test]
    fn test_hang() {
        assert_eq!(hang("1.", "a\n\nb", 3), "1. a\n\n   b");
        assert_eq!(hang("-", "", 2), "-");
    }

    #[test]
    fn test_code_span() {
        assert_eq!(code_span("a`b"), "``a`b``");
        assert_eq!(code_span("`a"), "`` `a ``");
        assert_eq!(code_span(""), "");
    }
}
