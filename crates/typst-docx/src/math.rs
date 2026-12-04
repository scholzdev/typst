//! Converts MathML into Office Math Markup Language (OMML).
//!
//! MathML and OMML describe the same structures, so most elements map one to
//! one. The differences: OMML has dedicated n-ary operators whose operand is
//! part of the structure, and delimiters that stretch around their content,
//! where MathML has scripted operators and fenced rows.

use std::fmt::Write;

use typst_html::{HtmlElement, HtmlNode, attr};

use crate::xml::escape;

/// Converts a `<math>` element into an `<m:oMath>` element.
pub fn omml(math: &HtmlElement) -> String {
    let mut writer = Writer(String::from("<m:oMath>"));
    writer.nodes(&math.children);
    writer.0.push_str("</m:oMath>");
    writer.0
}

/// Writes OMML.
struct Writer(String);

impl Writer {
    /// Writes a sequence of nodes, turning scripted large operators and the
    /// item after them into n-ary structures.
    fn nodes(&mut self, nodes: &[HtmlNode]) {
        let items: Vec<&HtmlNode> = nodes
            .iter()
            .filter(|node| !matches!(node, HtmlNode::Tag(_)))
            .collect();
        let mut i = 0;
        while i < items.len() {
            if let HtmlNode::Element(elem) = items[i]
                && let Some(op) = nary(elem)
                && let Some(operand) = items.get(i + 1).filter(|next| !is_mo(next))
            {
                self.nary(elem, op, operand);
                i += 2;
            } else {
                self.node(items[i]);
                i += 1;
            }
        }
    }

    fn node(&mut self, node: &HtmlNode) {
        match node {
            HtmlNode::Text(text, _) => self.run(text, false),
            HtmlNode::Element(elem) => self.elem(elem),
            HtmlNode::Tag(_) | HtmlNode::Frame(_) => {}
        }
    }

    fn elem(&mut self, elem: &HtmlElement) {
        let name = elem.tag.resolve();
        let args = arguments(elem);
        let arg = |i: usize| args.get(i).copied();
        match name.as_str() {
            "mi" => {
                let text = text(elem);
                let normal =
                    elem.attrs.get(attr::mathml::mathvariant).map(|v| v.as_str())
                        == Some("normal")
                        || text.chars().count() > 1;
                self.run(&text, normal);
            }
            "mn" | "mo" => self.run(&text(elem), false),
            "mtext" | "ms" => self.run(&text(elem), true),
            "mspace" => {
                let width = elem.attrs.get(attr::mathml::width).map(|w| w.as_str());
                self.run(space(width.unwrap_or("")), false);
            }
            "msup" => self.wrap("m:sSup", &[("m:e", arg(0)), ("m:sup", arg(1))]),
            "msub" => self.wrap("m:sSub", &[("m:e", arg(0)), ("m:sub", arg(1))]),
            "msubsup" => self.wrap(
                "m:sSubSup",
                &[("m:e", arg(0)), ("m:sub", arg(1)), ("m:sup", arg(2))],
            ),
            "mfrac" => {
                self.0.push_str("<m:f>");
                if elem.attrs.get(attr::mathml::linethickness).map(|v| v.as_str())
                    == Some("0")
                {
                    self.0.push_str("<m:fPr><m:type m:val=\"noBar\"/></m:fPr>");
                }
                self.arg("m:num", arg(0));
                self.arg("m:den", arg(1));
                self.0.push_str("</m:f>");
            }
            "msqrt" => {
                self.0.push_str(
                    "<m:rad><m:radPr><m:degHide m:val=\"1\"/></m:radPr><m:deg/><m:e>",
                );
                self.nodes(&elem.children);
                self.0.push_str("</m:e></m:rad>");
            }
            "mroot" => self.wrap("m:rad", &[("m:deg", arg(1)), ("m:e", arg(0))]),
            "mover" => self.over(elem, arg(0), arg(1)),
            "munder" => self.under(arg(0), arg(1)),
            "munderover" => {
                self.0.push_str("<m:limUpp><m:e>");
                self.under(arg(0), arg(1));
                self.0.push_str("</m:e>");
                self.arg("m:lim", arg(2));
                self.0.push_str("</m:limUpp>");
            }
            "mtable" => self.table(elem),
            "mphantom" => {
                self.0.push_str("<m:phant><m:e>");
                self.nodes(&elem.children);
                self.0.push_str("</m:e></m:phant>");
            }
            "semantics" => {
                if let Some(first) = arg(0) {
                    self.elem(first);
                }
            }
            "annotation" | "annotation-xml" => {}
            "mrow" if self.fenced(elem) => {}
            _ => self.nodes(&elem.children),
        }
    }

    /// Writes an OMML structure whose children are the given arguments.
    fn wrap(&mut self, name: &str, args: &[(&str, Option<&HtmlElement>)]) {
        write!(self.0, "<{name}>").unwrap();
        for (arg_name, arg) in args {
            self.arg(arg_name, *arg);
        }
        write!(self.0, "</{name}>").unwrap();
    }

    /// Writes one argument of a structure.
    fn arg(&mut self, name: &str, arg: Option<&HtmlElement>) {
        write!(self.0, "<{name}>").unwrap();
        if let Some(arg) = arg {
            self.elem(arg);
        }
        write!(self.0, "</{name}>").unwrap();
    }

    /// Writes a run of math text.
    fn run(&mut self, text: &str, normal: bool) {
        if text.is_empty() {
            return;
        }
        self.0.push_str("<m:r>");
        if normal {
            self.0.push_str("<m:rPr><m:sty m:val=\"p\"/></m:rPr>");
        }
        write!(self.0, "<m:t xml:space=\"preserve\">{}</m:t></m:r>", escape(text))
            .unwrap();
    }

    /// Writes something over a base: an accent or a limit.
    fn over(
        &mut self,
        elem: &HtmlElement,
        base: Option<&HtmlElement>,
        over: Option<&HtmlElement>,
    ) {
        let mark = over.and_then(single_mo);
        let accent =
            elem.attrs.get(attr::mathml::accent).map(|v| v.as_str()) == Some("true");
        match mark {
            Some(c) if is_bracket(c) => self.group(base, c, "top"),
            Some(c) if accent => {
                write!(
                    self.0,
                    "<m:acc><m:accPr><m:chr m:val=\"{}\"/></m:accPr>",
                    escape(&accent_char(c).to_string())
                )
                .unwrap();
                self.arg("m:e", base);
                self.0.push_str("</m:acc>");
            }
            _ => self.wrap("m:limUpp", &[("m:e", base), ("m:lim", over)]),
        }
    }

    /// Writes something under a base: a bracket or a limit.
    fn under(&mut self, base: Option<&HtmlElement>, under: Option<&HtmlElement>) {
        match under.and_then(single_mo) {
            Some(c) if is_bracket(c) => self.group(base, c, "bot"),
            _ => self.wrap("m:limLow", &[("m:e", base), ("m:lim", under)]),
        }
    }

    /// Writes a horizontal bracket over or under a base.
    fn group(&mut self, base: Option<&HtmlElement>, c: char, pos: &str) {
        let jc = if pos == "top" { "bot" } else { "top" };
        write!(
            self.0,
            "<m:groupChr><m:groupChrPr><m:chr m:val=\"{c}\"/><m:pos m:val=\"{pos}\"/>\
             <m:vertJc m:val=\"{jc}\"/></m:groupChrPr>"
        )
        .unwrap();
        self.arg("m:e", base);
        self.0.push_str("</m:groupChr>");
    }

    /// Writes a large operator with its limits and operand.
    fn nary(&mut self, elem: &HtmlElement, op: char, operand: &HtmlNode) {
        let args = arguments(elem);
        let name = elem.tag.resolve();
        let (sub, sup, loc) = match name.as_str() {
            "msub" => (args.get(1), None, "subSup"),
            "msup" => (None, args.get(1), "subSup"),
            "msubsup" => (args.get(1), args.get(2), "subSup"),
            "munder" => (args.get(1), None, "undOvr"),
            "mover" => (None, args.get(1), "undOvr"),
            _ => (args.get(1), args.get(2), "undOvr"),
        };
        write!(
            self.0,
            "<m:nary><m:naryPr><m:chr m:val=\"{}\"/><m:limLoc m:val=\"{loc}\"/>",
            escape(&op.to_string())
        )
        .unwrap();
        if sub.is_none() {
            self.0.push_str("<m:subHide m:val=\"1\"/>");
        }
        if sup.is_none() {
            self.0.push_str("<m:supHide m:val=\"1\"/>");
        }
        self.0.push_str("</m:naryPr>");
        self.arg("m:sub", sub.copied());
        self.arg("m:sup", sup.copied());
        self.0.push_str("<m:e>");
        self.node(operand);
        self.0.push_str("</m:e></m:nary>");
    }

    /// Writes a row between two fences as stretching delimiters. Returns
    /// whether the row was fenced.
    fn fenced(&mut self, row: &HtmlElement) -> bool {
        let positions: Vec<usize> = row
            .children
            .iter()
            .enumerate()
            .filter(|(_, child)| matches!(child, HtmlNode::Element(_)))
            .map(|(i, _)| i)
            .collect();
        let (Some(&first), Some(&last)) = (positions.first(), positions.last()) else {
            return false;
        };
        let fence = |i: usize| match &row.children[i] {
            HtmlNode::Element(elem) => single_mo(elem),
            _ => None,
        };
        let (Some(open), Some(close)) = (fence(first), fence(last)) else {
            return false;
        };
        if first == last || !"([{|‖⟨⌈⌊⟦⦃".contains(open) || !")]}|‖⟩⌉⌋⟧⦄".contains(close)
        {
            return false;
        }
        write!(
            self.0,
            "<m:d><m:dPr><m:begChr m:val=\"{}\"/><m:endChr m:val=\"{}\"/></m:dPr><m:e>",
            escape(&open.to_string()),
            escape(&close.to_string()),
        )
        .unwrap();
        self.nodes(&row.children[first + 1..last]);
        self.0.push_str("</m:e></m:d>");
        true
    }

    /// Writes a table as an equation array or a matrix.
    fn table(&mut self, table: &HtmlElement) {
        let class = table.attrs.get(attr::class).map(|c| c.as_str()).unwrap_or("");
        let rows: Vec<Vec<&HtmlElement>> =
            arguments(table).into_iter().map(arguments).collect();

        if class.split_whitespace().any(|c| c == "multiline-equation") {
            self.0.push_str("<m:eqArr>");
            for row in rows {
                self.0.push_str("<m:e>");
                for (i, cell) in row.into_iter().enumerate() {
                    // Mark the alignment point between cells.
                    if i > 0 {
                        self.0.push_str("<m:r><m:rPr><m:aln/></m:rPr><m:t></m:t></m:r>");
                    }
                    self.nodes(&cell.children);
                }
                self.0.push_str("</m:e>");
            }
            self.0.push_str("</m:eqArr>");
            return;
        }

        let columns = rows.iter().map(Vec::len).max().unwrap_or(0).max(1);
        let jc = if class.split_whitespace().any(|c| c == "cases") {
            "left"
        } else {
            "center"
        };
        write!(
            self.0,
            "<m:m><m:mPr><m:mcs><m:mc><m:mcPr><m:count m:val=\"{columns}\"/>\
             <m:mcJc m:val=\"{jc}\"/></m:mcPr></m:mc></m:mcs></m:mPr>"
        )
        .unwrap();
        for row in rows {
            self.0.push_str("<m:mr>");
            for i in 0..columns {
                self.0.push_str("<m:e>");
                if let Some(cell) = row.get(i) {
                    self.nodes(&cell.children);
                }
                self.0.push_str("</m:e>");
            }
            self.0.push_str("</m:mr>");
        }
        self.0.push_str("</m:m>");
    }
}

/// The element children of an element, which are the arguments of a MathML
/// structure.
fn arguments(elem: &HtmlElement) -> Vec<&HtmlElement> {
    elem.children
        .iter()
        .filter_map(|child| match child {
            HtmlNode::Element(child) => Some(child),
            _ => None,
        })
        .collect()
}

/// The text of an element and its descendants.
fn text(elem: &HtmlElement) -> String {
    let mut out = String::new();
    for child in &elem.children {
        match child {
            HtmlNode::Text(text, _) => out.push_str(text),
            HtmlNode::Element(child) => out.push_str(&text(child)),
            _ => {}
        }
    }
    out
}

/// Whether a node is an operator.
fn is_mo(node: &HtmlNode) -> bool {
    matches!(node, HtmlNode::Element(elem) if elem.tag == typst_html::tag::mathml::mo)
}

/// The character of an operator that consists of a single character.
fn single_mo(elem: &HtmlElement) -> Option<char> {
    if elem.tag != typst_html::tag::mathml::mo {
        return None;
    }
    let text = text(elem);
    let mut chars = text.chars();
    let c = chars.next()?;
    chars.next().is_none().then_some(c)
}

/// The operator of a scripted large operator such as a sum.
fn nary(elem: &HtmlElement) -> Option<char> {
    let name = elem.tag.resolve();
    if !matches!(
        name.as_str(),
        "msub" | "msup" | "msubsup" | "munder" | "mover" | "munderover"
    ) {
        return None;
    }
    let op = single_mo(arguments(elem).first()?)?;
    "∑∏∐∫∬∭∮∯∰⋀⋁⋂⋃⨀⨁⨂⨄⨆".contains(op).then_some(op)
}

/// Whether a character is a horizontal bracket.
fn is_bracket(c: char) -> bool {
    matches!(c, '⏞' | '⏟' | '⏜' | '⏝' | '⎴' | '⎵' | '⏠' | '⏡')
}

/// The combining character that Word expects for an accent.
fn accent_char(c: char) -> char {
    match c {
        '→' => '\u{20D7}',
        '←' => '\u{20D6}',
        '↔' => '\u{20E1}',
        '¯' | '‾' | '-' | '−' => '\u{0305}',
        '~' | '˜' => '\u{0303}',
        '^' | 'ˆ' => '\u{0302}',
        '˙' => '\u{0307}',
        '¨' => '\u{0308}',
        'ˇ' => '\u{030C}',
        '´' => '\u{0301}',
        '`' => '\u{0300}',
        '˘' => '\u{0306}',
        '°' | '˚' => '\u{030A}',
        c => c,
    }
}

/// A space character close to a MathML space width.
fn space(width: &str) -> &'static str {
    let em: f64 = width.trim_end_matches("em").parse().unwrap_or(0.0);
    match em {
        em if em >= 1.5 => "\u{2003}\u{2003}",
        em if em >= 0.75 => "\u{2003}",
        em if em >= 0.25 => "\u{2005}",
        em if em > 0.0 => "\u{2009}",
        _ => "",
    }
}
