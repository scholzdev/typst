//! Converts the HTML DOM into the document model.

use ecow::{EcoString, EcoVec};
use rustc_hash::{FxHashMap, FxHashSet};
use typst_html::{HtmlElement, HtmlFrame, HtmlNode, attr};
use typst_library::diag::{SourceDiagnostic, warning};
use typst_library::foundations::NativeElement;
use typst_library::introspection::Tag;
use typst_library::model::FootnoteEntry;
use typst_syntax::Span;

use crate::css::{self, Declarations};
use crate::media;
use crate::model::{
    Align, Block, Body, Cell, Inline, Link, ListStyle, Marker, Merge, NumberFormat, Par,
    Picture, Props, Run, RunKind, Script, Table,
};

/// One list level indents by half an inch, in twentieths of a point.
pub const LIST_INDENT: u32 = 720;

/// Converts a document's root element into the model.
pub fn convert(root: &HtmlElement, text_width: f64) -> (Body, EcoVec<SourceDiagnostic>) {
    let mut converter = Converter {
        body: Body::default(),
        footnotes: FxHashMap::default(),
        footnote_ids: FxHashMap::default(),
        anchors: FxHashSet::default(),
        warnings: EcoVec::new(),
    };
    converter.prepare(root);

    let mut flow = Flow::default();
    let ctx = Ctx { width: text_width, ..Ctx::default() };
    converter.children(&mut flow, &root.children, &ctx, &Props::default());
    converter.body.blocks = flow.finish();
    (converter.body, converter.warnings)
}

/// Converts HTML nodes into blocks.
struct Converter<'a> {
    body: Body,
    /// The content of each footnote, by the `id` of its entry.
    footnotes: FxHashMap<EcoString, &'a HtmlElement>,
    /// The Word IDs of the footnotes referenced so far, by entry `id`.
    footnote_ids: FxHashMap<EcoString, u32>,
    /// The `id`s that links point to, which become bookmarks.
    anchors: FxHashSet<EcoString>,
    warnings: EcoVec<SourceDiagnostic>,
}

/// The block-level context in which nodes are converted.
#[derive(Debug, Clone, Default)]
struct Ctx {
    /// The style of new paragraphs.
    style: Option<&'static str>,
    /// The left indentation of new paragraphs.
    indent: u32,
    /// The alignment of new paragraphs.
    align: Option<Align>,
    /// Whether whitespace is preserved.
    pre: bool,
    /// The list nesting depth.
    depth: u8,
    /// Whether the nodes are part of an outline.
    nav: bool,
    /// The available width in points, for relative image sizes.
    width: f64,
}

impl<'a> Converter<'a> {
    /// Collects link targets and footnotes before conversion.
    fn prepare(&mut self, elem: &'a HtmlElement) {
        if let Some(href) = elem.attrs.get(attr::href)
            && let Some(id) = href.strip_prefix('#')
        {
            self.anchors.insert(id.into());
        }

        if is_footnote_section(elem) {
            for li in descendants(elem, "li") {
                if let Some(id) = li.attrs.get(attr::id) {
                    self.footnotes.insert(id.clone(), li);
                }
            }
        }

        for child in &elem.children {
            if let HtmlNode::Element(child) = child {
                self.prepare(child);
            }
        }
    }

    /// Converts a sequence of nodes.
    fn children(
        &mut self,
        flow: &mut Flow,
        nodes: &'a [HtmlNode],
        ctx: &Ctx,
        props: &Props,
    ) {
        for node in nodes {
            self.node(flow, node, ctx, props);
        }
    }

    /// Converts a single node.
    fn node(&mut self, flow: &mut Flow, node: &'a HtmlNode, ctx: &Ctx, props: &Props) {
        match node {
            HtmlNode::Tag(_) => {}
            HtmlNode::Text(text, _) => flow.text(ctx, text, props),
            HtmlNode::Element(elem) => self.element(flow, elem, ctx, props),
            HtmlNode::Frame(frame) => {
                let picture = self.frame(frame);
                flow.push_run(ctx, RunKind::Image(picture), props);
            }
        }
    }

    /// Converts an element.
    fn element(
        &mut self,
        flow: &mut Flow,
        elem: &'a HtmlElement,
        ctx: &Ctx,
        props: &Props,
    ) {
        let name = elem.tag.resolve();
        let name = name.as_str();
        let style = Declarations::of(elem);

        if style.get("display") == Some("none") {
            return;
        }

        let block = is_block(elem, name, &style);
        if block {
            flow.end();
        }

        if let Some(id) = elem.attrs.get(attr::id)
            && self.anchors.contains(id)
        {
            flow.bookmark(id.clone(), block);
        }

        let mut ctx = ctx.clone();
        if let Some(align) = css::align(&style) {
            ctx.align = Some(align);
        }
        if elem.pre_span {
            ctx.pre = true;
        }
        let props = &css::props(props, &style);

        match name {
            "head" | "script" | "style" | "template" | "title" | "meta" | "link"
            | "input" | "button" | "select" | "textarea" | "noscript" | "svg" => {}
            "section" if is_footnote_section(elem) => {}
            "nav" => {
                ctx.nav = true;
                self.children(flow, &elem.children, &ctx, props);
            }
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                let level = name[1..].parse().unwrap_or(1);
                self.heading(flow, elem, level, &ctx, props);
            }
            "div"
                if elem.attrs.get(attr::role).map(|r| r.as_str()) == Some("heading") =>
            {
                let level = elem
                    .attrs
                    .get(attr::aria_level)
                    .and_then(|level| level.parse().ok())
                    .unwrap_or(7);
                self.heading(flow, elem, level, &ctx, props);
            }
            "ul" | "ol" | "menu" => self.list(flow, elem, name == "ol", &ctx, props),
            "dt" => {
                let props = Props { bold: true, ..props.clone() };
                self.children(flow, &elem.children, &ctx, &props);
            }
            "dd" => {
                ctx.indent += LIST_INDENT;
                self.children(flow, &elem.children, &ctx, props);
            }
            "blockquote" => {
                ctx.style = Some("Quote");
                ctx.indent += LIST_INDENT;
                self.children(flow, &elem.children, &ctx, props);
            }
            "pre" => {
                ctx.style = Some("SourceCode");
                ctx.pre = true;
                self.children(flow, &elem.children, &ctx, props);
            }
            "figure" => {
                ctx.align.get_or_insert(Align::Center);
                self.children(flow, &elem.children, &ctx, props);
            }
            "figcaption" | "caption" => {
                ctx.style = Some("Caption");
                self.children(flow, &elem.children, &ctx, props);
            }
            "hr" => {
                flow.open(&ctx).rule = true;
            }
            "table" => self.table(flow, elem, &ctx, props),
            "br" => flow.push_run(&ctx, RunKind::Break, props),
            "img" => self.image(flow, elem, &ctx, props),
            "math" => self.math(flow, elem, &ctx),
            "sup"
                if elem.attrs.get(attr::role).map(|r| r.as_str())
                    == Some("doc-noteref") =>
            {
                self.noteref(flow, elem, &ctx, props);
            }
            _ => {
                let props = inline_props(elem, name, props, &ctx);
                self.children(flow, &elem.children, &ctx, &props);
            }
        }

        if block {
            flow.end();
        }
    }

    /// Converts a heading of the given HTML rank.
    fn heading(
        &mut self,
        flow: &mut Flow,
        elem: &'a HtmlElement,
        level: usize,
        ctx: &Ctx,
        props: &Props,
    ) {
        const STYLES: [&str; 10] = [
            "Title", "Heading1", "Heading2", "Heading3", "Heading4", "Heading5",
            "Heading6", "Heading7", "Heading8", "Heading9",
        ];
        let style =
            if ctx.nav { "TOCHeading" } else { STYLES[level.clamp(1, STYLES.len()) - 1] };
        let ctx = Ctx { style: Some(style), indent: 0, ..ctx.clone() };
        self.children(flow, &elem.children, &ctx, props);
    }

    /// Converts a list with a numbering definition per list.
    fn list(
        &mut self,
        flow: &mut Flow,
        elem: &'a HtmlElement,
        ordered: bool,
        ctx: &Ctx,
        props: &Props,
    ) {
        let list = self.body.lists.add(list_style(elem, ordered));
        let level = ctx.depth;
        let inner = Ctx {
            indent: LIST_INDENT * (u32::from(level) + 1),
            depth: level.saturating_add(1),
            ..ctx.clone()
        };

        for item in children(elem, "li") {
            flow.end();
            flow.marker = Some(Marker { list, level });
            self.element_body(flow, item, &inner, props);
            if flow.marker.is_some() {
                // The item has no paragraph of its own, so give it an empty
                // one to keep the numbering in step.
                flow.open(&inner);
            }
            flow.end();
        }
    }

    /// Converts an element's children like a block container, handling its
    /// bookmark and styles.
    fn element_body(
        &mut self,
        flow: &mut Flow,
        elem: &'a HtmlElement,
        ctx: &Ctx,
        props: &Props,
    ) {
        let style = Declarations::of(elem);
        let mut ctx = ctx.clone();
        if let Some(align) = css::align(&style) {
            ctx.align = Some(align);
        }
        if let Some(id) = elem.attrs.get(attr::id)
            && self.anchors.contains(id)
        {
            flow.bookmark(id.clone(), true);
        }
        let props = css::props(props, &style);
        self.children(flow, &elem.children, &ctx, &props);
    }

    /// Converts a table, laying its cells out on a grid.
    fn table(
        &mut self,
        flow: &mut Flow,
        elem: &'a HtmlElement,
        ctx: &Ctx,
        props: &Props,
    ) {
        let mut rows = Vec::new();
        for child in element_children(elem) {
            match child.tag.resolve().as_str() {
                "caption" => {
                    let ctx = Ctx { style: Some("Caption"), ..ctx.clone() };
                    self.children(flow, &child.children, &ctx, props);
                    flow.end();
                }
                "tr" => rows.push((child, false)),
                section @ ("thead" | "tbody" | "tfoot") => {
                    rows.extend(children(child, "tr").map(|tr| (tr, section == "thead")));
                }
                _ => {}
            }
        }

        let mut table = Table::default();
        // For each grid column, the rows still to be covered by a cell that
        // spans rows, and that cell's column span.
        let mut carry: Vec<Option<(usize, usize)>> = Vec::new();
        for (tr, header) in rows {
            let mut row = crate::model::Row { header, cells: Vec::new() };
            let mut cells = element_children(tr)
                .filter(|cell| matches!(cell.tag.resolve().as_str(), "td" | "th"));
            let mut col = 0;
            loop {
                if let Some(Some((left, span))) = carry.get(col).copied() {
                    row.cells.push(Cell {
                        colspan: span,
                        merge: Merge::Continue,
                        blocks: Vec::new(),
                    });
                    carry[col] = (left > 1).then_some((left - 1, span));
                    col += span;
                } else if let Some(cell) = cells.next() {
                    let colspan = span_attr(cell, attr::colspan);
                    let rowspan = span_attr(cell, attr::rowspan);
                    let cell_ctx = Ctx {
                        style: None,
                        indent: 0,
                        depth: 0,
                        width: ctx.width / 2.0,
                        ..ctx.clone()
                    };
                    let mut inner = Flow::default();
                    self.element_body(&mut inner, cell, &cell_ctx, props);
                    row.cells.push(Cell {
                        colspan,
                        merge: if rowspan > 1 { Merge::Start } else { Merge::None },
                        blocks: inner.finish(),
                    });
                    if rowspan > 1 {
                        if carry.len() <= col {
                            carry.resize(col + 1, None);
                        }
                        carry[col] = Some((rowspan - 1, colspan));
                    }
                    col += colspan;
                } else if carry.iter().skip(col).any(Option::is_some) {
                    row.cells.push(empty_cell());
                    col += 1;
                } else {
                    break;
                }
            }
            table.columns = table.columns.max(col);
            table.rows.push(row);
        }

        // Pad short rows so that every row fills the grid.
        for row in &mut table.rows {
            let width: usize = row.cells.iter().map(|cell| cell.colspan).sum();
            row.cells.extend((width..table.columns).map(|_| empty_cell()));
        }

        if table.columns > 0 {
            flow.end();
            flow.flush_bookmarks(ctx);
            flow.blocks.push(Block::Table(table));
        }
    }

    /// Converts an image element.
    fn image(
        &mut self,
        flow: &mut Flow,
        elem: &'a HtmlElement,
        ctx: &Ctx,
        props: &Props,
    ) {
        let Some(src) = elem.attrs.get(attr::src) else { return };
        let alt = elem.attrs.get(attr::alt).cloned();
        let intrinsic = |attr| elem.attrs.get(attr)?.parse::<f64>().ok();
        let pixels = intrinsic(attr::width).zip(intrinsic(attr::height));

        match media::from_data_url(src, &mut self.body.media) {
            Ok((media, natural)) => {
                let style = Declarations::of(elem);
                let natural = pixels.or(natural).unwrap_or((96.0, 96.0));
                let (width, height) = media::size(&style, natural, ctx.width);
                let picture = Picture { media, width, height, alt };
                flow.push_run(ctx, RunKind::Image(picture), props);
            }
            Err(message) => {
                self.warnings.push(warning!(elem.span, "{message}"));
                if let Some(alt) = alt {
                    flow.text(ctx, &alt, props);
                }
            }
        }
    }

    /// Renders a laid-out frame into a picture.
    fn frame(&mut self, frame: &HtmlFrame) -> Picture {
        let (media, error) = media::render_frame(&frame.inner, &mut self.body.media);
        if let Some(message) = error {
            // Frames carry no span, so the warning cannot point at the source.
            self.warnings.push(warning!(
                Span::detached(),
                "failed to render a frame as an image: {message}";
                hint: "the frame is replaced by an empty image";
            ));
        }
        let size = frame.inner.size();
        Picture {
            media,
            width: size.x.to_pt(),
            height: size.y.to_pt(),
            alt: None,
        }
    }

    /// Converts a MathML equation into Office Math.
    fn math(&mut self, flow: &mut Flow, elem: &'a HtmlElement, ctx: &Ctx) {
        let display =
            elem.attrs.get(attr::mathml::display).map(|d| d.as_str()) == Some("block");
        let omml = crate::math::omml(elem);
        if display {
            let ctx = Ctx { align: None, ..ctx.clone() };
            flow.end();
            flow.push(&ctx, Inline::Math { omml, display });
            flow.end();
        } else {
            flow.push(ctx, Inline::Math { omml, display });
        }
    }

    /// Converts a note reference: A footnote's first reference becomes a
    /// Word footnote, everything else stays a superscript link.
    fn noteref(
        &mut self,
        flow: &mut Flow,
        elem: &'a HtmlElement,
        ctx: &Ctx,
        props: &Props,
    ) {
        let target = descendants(elem, "a")
            .find_map(|a| a.attrs.get(attr::href))
            .and_then(|href| href.strip_prefix('#'));

        if let Some(target) = target
            && let Some(&entry) = self.footnotes.get(target)
            && !self.footnote_ids.contains_key(target)
        {
            let id = self.body.footnotes.len() as u32 + 1;
            self.footnote_ids.insert(target.into(), id);
            // Reserve the slot before converting, since the note's content
            // may reference further notes.
            self.body.footnotes.push(Vec::new());
            flow.push_run(ctx, RunKind::FootnoteRef(id), &Props::default());

            let mut note = Flow::default();
            let note_ctx = Ctx { style: Some("FootnoteText"), ..Ctx::default() };
            note.push_run(&note_ctx, RunKind::FootnoteMark, &Props::default());
            note.push_run(&note_ctx, RunKind::Text(" ".into()), &Props::default());
            for child in &entry.children {
                let backlink = matches!(
                    child,
                    HtmlNode::Element(e)
                        if e.attrs.get(attr::role).map(|r| r.as_str()) == Some("doc-backlink")
                );
                if !backlink {
                    self.node(
                        &mut note,
                        child,
                        &Ctx { width: ctx.width, ..note_ctx.clone() },
                        &Props::default(),
                    );
                }
            }
            self.body.footnotes[id as usize - 1] = note.finish();
            return;
        }

        let mut props = Props { script: Some(Script::Super), ..props.clone() };
        if target.is_some_and(|target| self.footnotes.contains_key(target)) {
            // A repeated reference to a footnote that is already placed.
            props.link = None;
            let text = text_content(elem);
            flow.text(ctx, &text, &props);
        } else {
            self.children(flow, &elem.children, ctx, &props);
        }
    }
}

/// Collects inline paragraphs and the blocks between them.
#[derive(Default)]
struct Flow {
    blocks: Vec<Block>,
    /// The paragraph that inline content currently goes into.
    par: Option<Par>,
    /// Bookmarks for the start of the next paragraph.
    bookmarks: Vec<EcoString>,
    /// The list marker for the next paragraph.
    marker: Option<Marker>,
    /// Whether the content so far ends in collapsible whitespace.
    space: bool,
}

impl Flow {
    /// Returns the current paragraph, starting one if necessary.
    fn open(&mut self, ctx: &Ctx) -> &mut Par {
        if self.par.is_none() {
            let marker = self.marker.take();
            let mut par = Par {
                style: ctx.style,
                marker,
                indent: if marker.is_some() { 0 } else { ctx.indent },
                align: ctx.align,
                ..Par::default()
            };
            par.content.extend(self.bookmarks.drain(..).map(Inline::Bookmark));
            self.space = true;
            self.par = Some(par);
        }
        self.par.as_mut().unwrap()
    }

    /// Adds an inline item to the current paragraph.
    fn push(&mut self, ctx: &Ctx, inline: Inline) {
        self.open(ctx).content.push(inline);
        self.space = false;
    }

    /// Adds a run to the current paragraph, merging adjacent text.
    fn push_run(&mut self, ctx: &Ctx, kind: RunKind, props: &Props) {
        let par = self.open(ctx);
        if let RunKind::Text(text) = &kind
            && let Some(Inline::Run(Run { kind: RunKind::Text(prev), props: prev_props })) =
                par.content.last_mut()
            && prev_props == props
        {
            prev.push_str(text);
        } else {
            par.content
                .push(Inline::Run(Run { kind: kind.clone(), props: props.clone() }));
        }
        self.space = match &kind {
            RunKind::Text(text) => text.ends_with(' '),
            RunKind::Break => true,
            _ => false,
        };
    }

    /// Adds text, collapsing whitespace like HTML unless it is preserved.
    fn text(&mut self, ctx: &Ctx, text: &str, props: &Props) {
        if ctx.pre {
            for (i, line) in text.split('\n').enumerate() {
                if i > 0 {
                    self.push_run(ctx, RunKind::Break, props);
                }
                for (j, part) in line.split('\t').enumerate() {
                    if j > 0 {
                        self.push_run(ctx, RunKind::Tab, props);
                    }
                    if !part.is_empty() {
                        self.push_run(ctx, RunKind::Text(part.into()), props);
                    }
                }
            }
            return;
        }

        let mut space = self.par.is_none() || self.space;
        let mut out = EcoString::new();
        for c in text.chars() {
            if matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0C') {
                if !space {
                    out.push(' ');
                    space = true;
                }
            } else {
                out.push(c);
                space = false;
            }
        }
        if !out.is_empty() {
            self.push_run(ctx, RunKind::Text(out), props);
        }
    }

    /// Places a bookmark at the current position or at the next paragraph.
    fn bookmark(&mut self, id: EcoString, block: bool) {
        match &mut self.par {
            Some(par) if !block => par.content.push(Inline::Bookmark(id)),
            _ => self.bookmarks.push(id),
        }
    }

    /// Places pending bookmarks into a paragraph of their own.
    fn flush_bookmarks(&mut self, ctx: &Ctx) {
        if !self.bookmarks.is_empty() {
            self.open(ctx);
            self.end();
        }
    }

    /// Ends the current paragraph.
    fn end(&mut self) {
        let Some(mut par) = self.par.take() else { return };
        if let Some(Inline::Run(Run { kind: RunKind::Text(text), .. })) =
            par.content.last_mut()
        {
            let trimmed = text.trim_end_matches(' ');
            if trimmed.len() != text.len() {
                *text = trimmed.into();
                if text.is_empty() {
                    par.content.pop();
                }
            }
        }
        let keep = !par.content.is_empty() || par.marker.is_some() || par.rule;
        if keep {
            self.blocks.push(Block::Par(par));
        }
    }

    /// Ends the last paragraph and returns the blocks.
    fn finish(mut self) -> Vec<Block> {
        self.end();
        self.flush_bookmarks(&Ctx::default());
        self.blocks
    }
}

/// Whether an element starts a block of its own.
fn is_block(elem: &HtmlElement, name: &str, style: &Declarations) -> bool {
    match name {
        "address" | "article" | "aside" | "blockquote" | "body" | "caption" | "dd"
        | "details" | "dialog" | "div" | "dl" | "dt" | "fieldset" | "figcaption"
        | "figure" | "footer" | "form" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
        | "header" | "hgroup" | "hr" | "html" | "li" | "main" | "menu" | "nav" | "ol"
        | "p" | "pre" | "section" | "summary" | "table" | "ul" => true,
        "math" => {
            elem.attrs.get(attr::mathml::display).map(|d| d.as_str()) == Some("block")
        }
        "img" => style.get("display") == Some("block"),
        _ => false,
    }
}

/// The character formatting that an inline element adds.
fn inline_props(elem: &HtmlElement, name: &str, props: &Props, ctx: &Ctx) -> Props {
    let mut props = props.clone();
    match name {
        "strong" | "b" => props.bold = true,
        "em" | "i" | "cite" | "dfn" | "var" => props.italic = true,
        "u" | "ins" => props.underline = true,
        "s" | "del" | "strike" => props.strike = true,
        "sup" => props.script = Some(Script::Super),
        "sub" => props.script = Some(Script::Sub),
        "mark" => props.highlight = true,
        "code" | "kbd" | "samp" | "tt" if !ctx.pre => props.code = true,
        "a" => {
            if let Some(href) = elem.attrs.get(attr::href) {
                props.link = Some(match href.strip_prefix('#') {
                    Some(id) => Link::Anchor(id.into()),
                    None => Link::External(href.clone()),
                });
            }
        }
        _ => {}
    }
    props
}

/// How a list marks its items.
fn list_style(elem: &HtmlElement, ordered: bool) -> ListStyle {
    let style = Declarations::of(elem);
    let kind = style.get("list-style-type");
    if kind == Some("none") {
        return ListStyle::Plain;
    }
    if !ordered {
        return ListStyle::Bullet;
    }
    let format = match (elem.attrs.get(attr::r#type).map(|t| t.as_str()), kind) {
        (Some("a"), _) | (_, Some("lower-alpha" | "lower-latin")) => {
            NumberFormat::LowerLetter
        }
        (Some("A"), _) | (_, Some("upper-alpha" | "upper-latin")) => {
            NumberFormat::UpperLetter
        }
        (Some("i"), _) | (_, Some("lower-roman")) => NumberFormat::LowerRoman,
        (Some("I"), _) | (_, Some("upper-roman")) => NumberFormat::UpperRoman,
        _ => NumberFormat::Decimal,
    };
    let start = elem
        .attrs
        .get(attr::start)
        .and_then(|start| start.parse().ok())
        .unwrap_or(1);
    ListStyle::Numbered { format, start }
}

/// A cell that only fills its place in the grid.
fn empty_cell() -> Cell {
    Cell { colspan: 1, merge: Merge::None, blocks: Vec::new() }
}

/// Reads a `colspan` or `rowspan` attribute.
fn span_attr(elem: &HtmlElement, attr: typst_html::HtmlAttr) -> usize {
    elem.attrs
        .get(attr)
        .and_then(|span| span.parse().ok())
        .filter(|&span: &usize| span > 0)
        .unwrap_or(1)
}

/// Whether an element is the container of a document's footnotes, which
/// become Word footnotes. Endnotes use the same markup but stay in place.
fn is_footnote_section(elem: &HtmlElement) -> bool {
    elem.tag == typst_html::tag::section
        && elem.attrs.get(attr::role).map(|r| r.as_str()) == Some("doc-endnotes")
        && descendants(elem, "li").any(|li| {
            li.children.iter().any(|child| {
                matches!(child, HtmlNode::Tag(Tag::Start(content, _))
                    if content.elem() == FootnoteEntry::ELEM)
            })
        })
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

/// The descendants with the given tag name, in document order.
fn descendants<'a>(
    elem: &'a HtmlElement,
    name: &str,
) -> impl Iterator<Item = &'a HtmlElement> {
    let mut found = Vec::new();
    fn walk<'a>(elem: &'a HtmlElement, name: &str, found: &mut Vec<&'a HtmlElement>) {
        for child in element_children(elem) {
            if child.tag.resolve().as_str() == name {
                found.push(child);
            }
            walk(child, name, found);
        }
    }
    walk(elem, name, &mut found);
    found.into_iter()
}

/// The text of an element and its descendants.
fn text_content(elem: &HtmlElement) -> EcoString {
    let mut text = EcoString::new();
    for child in &elem.children {
        match child {
            HtmlNode::Text(piece, _) => text.push_str(piece),
            HtmlNode::Element(child) => text.push_str(&text_content(child)),
            _ => {}
        }
    }
    text
}
