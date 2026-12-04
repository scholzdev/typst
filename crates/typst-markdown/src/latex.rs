//! Converts MathML equations into LaTeX, which Markdown renderers like
//! GitHub's display between dollar signs.

use typst_html::{HtmlElement, HtmlNode, attr};

/// Converts the children of a `<math>` element into LaTeX.
pub fn latex(math: &HtmlElement) -> String {
    let mut out = Latex::default();
    out.row(&arguments(math));
    out.0.trim().to_string()
}

/// A LaTeX string that is built token by token.
#[derive(Default)]
struct Latex(String);

impl Latex {
    /// Appends a token, separating it from a preceding command name.
    fn push(&mut self, token: &str) {
        let continues_command = {
            let letters = self.0.trim_end_matches(|c: char| c.is_ascii_alphabetic());
            letters.len() < self.0.len() && letters.ends_with('\\')
        };
        if continues_command && token.starts_with(|c: char| c.is_ascii_alphabetic()) {
            self.0.push(' ');
        }
        self.0.push_str(token);
    }

    /// Converts a sequence of elements.
    fn row(&mut self, children: &[&HtmlElement]) {
        // A fence around a matrix of cases.
        if let [open, table] = children
            && is_mo(open, "{")
            && has_class(table, "cases")
        {
            self.table(table, "cases");
            return;
        }

        // Fences around tall content stretch.
        if let [open, inner @ .., close] = children
            && let Some(open) = fence(open, true)
            && let Some(close) = fence(close, false)
            && inner.iter().any(|elem| is_tall(elem))
        {
            self.push("\\left");
            self.push(open);
            for elem in inner {
                self.elem(elem);
            }
            self.push("\\right");
            self.push(close);
            return;
        }

        for elem in children {
            self.elem(elem);
        }
    }

    /// Converts one element.
    fn elem(&mut self, elem: &HtmlElement) {
        let name = elem.tag.resolve();
        let args = arguments(elem);
        match name.as_str() {
            "mi" => self.identifier(elem),
            "mn" => self.symbols(&text(elem)),
            "mo" => self.operator(&text(elem)),
            "mtext" | "ms" => {
                let text = text(elem);
                if !text.is_empty() {
                    self.push(&format!("\\text{{{}}}", escape_text(&text)));
                }
            }
            "mspace" => self.space(elem),
            "mphantom" => self.wrap("\\phantom", &args),
            "msqrt" => self.wrap("\\sqrt", &args),
            "mroot" if args.len() == 2 => {
                let index = group(&convert(&args[1..]));
                self.push(&format!("\\sqrt[{index}]{}", braced(&convert(&args[..1]))));
            }
            "mfrac" if args.len() == 2 => {
                let num = braced(&convert(&args[..1]));
                let den = braced(&convert(&args[1..]));
                let bar = elem.attrs.get(attr::mathml::linethickness).map(|v| v.as_str());
                if matches!(bar, Some("0" | "0pt" | "0em")) {
                    self.push(&format!("\\genfrac{{}}{{}}{{0pt}}{{}}{num}{den}"));
                } else {
                    self.push(&format!("\\frac{num}{den}"));
                }
            }
            "msup" if args.len() == 2 => self.scripts(args[0], None, Some(args[1])),
            "msub" if args.len() == 2 => self.scripts(args[0], Some(args[1]), None),
            "msubsup" if args.len() == 3 => {
                self.scripts(args[0], Some(args[1]), Some(args[2]));
            }
            "mover" if args.len() == 2 => self.over(args[0], args[1], elem),
            "munder" if args.len() == 2 => self.under(args[0], args[1]),
            "munderover" if args.len() == 3 => {
                if is_operator(args[0]) {
                    self.scripts(args[0], Some(args[1]), Some(args[2]));
                } else {
                    let base = convert(&args[..1]);
                    let under = convert(&args[1..2]);
                    let over = convert(&args[2..]);
                    self.push(&format!(
                        "\\overset{}{{\\underset{}{}}}",
                        braced(&over),
                        braced(&under),
                        braced(&base),
                    ));
                }
            }
            "mtable" => {
                let env = if has_class(elem, "multiline-equation") {
                    if has_class(elem, "aligned") { "aligned" } else { "gathered" }
                } else {
                    "matrix"
                };
                self.table(elem, env);
            }
            "annotation" | "annotation-xml" | "none" | "mprescripts" => {}
            _ => self.row(&args),
        }
    }

    /// Converts an identifier.
    fn identifier(&mut self, elem: &HtmlElement) {
        let text = text(elem);
        let normal = elem.attrs.get(attr::mathml::mathvariant).map(|v| v.as_str())
            == Some("normal");
        if normal || text.chars().count() > 1 {
            // Words and upright letters.
            self.push(&format!("\\mathrm{{{}}}", escape_text(&text)));
        } else {
            self.symbols(&text);
        }
    }

    /// Converts an operator, which may be a word like `lim`.
    fn operator(&mut self, text: &str) {
        if text.chars().count() > 1 && text.chars().all(|c| c.is_alphabetic()) {
            const NAMED: &[&str] = &[
                "arccos", "arcsin", "arctan", "arg", "cos", "cosh", "cot", "coth", "csc",
                "deg", "det", "dim", "exp", "gcd", "hom", "inf", "ker", "lg", "lim",
                "liminf", "limsup", "ln", "log", "max", "min", "Pr", "sec", "sin",
                "sinh", "sup", "tan", "tanh",
            ];
            if NAMED.contains(&text) {
                self.push(&format!("\\{text}"));
            } else {
                self.push(&format!("\\operatorname{{{text}}}"));
            }
        } else {
            self.symbols(text);
        }
    }

    /// Converts characters one by one.
    fn symbols(&mut self, text: &str) {
        for c in text.chars() {
            self.push(&symbol(c));
        }
    }

    /// Converts the width of a space into the closest LaTeX space.
    fn space(&mut self, elem: &HtmlElement) {
        let em = elem
            .attrs
            .get(attr::mathml::width)
            .and_then(|w| w.strip_suffix("em"))
            .and_then(|w| w.parse::<f64>().ok())
            .unwrap_or(0.0);
        let space = match em {
            w if w >= 1.5 => "\\qquad",
            w if w >= 0.75 => "\\quad",
            w if w >= 0.25 => "\\;",
            w if w >= 0.2 => "\\:",
            w if w > 0.0 => "\\,",
            _ => return,
        };
        self.push(space);
    }

    /// Converts a base with sub- and superscripts.
    fn scripts(
        &mut self,
        base: &HtmlElement,
        sub: Option<&HtmlElement>,
        sup: Option<&HtmlElement>,
    ) {
        let base = convert(&[base]);
        if is_atom(&base) {
            self.push(&base);
        } else {
            self.push(&format!("{{{base}}}"));
        }
        if let Some(sub) = sub {
            self.0.push_str(&format!("_{}", braced(&convert(&[sub]))));
        }
        if let Some(sup) = sup {
            self.0.push_str(&format!("^{}", braced(&convert(&[sup]))));
        }
    }

    /// Converts an accent or something placed above a base.
    fn over(&mut self, base: &HtmlElement, over: &HtmlElement, elem: &HtmlElement) {
        let accent =
            elem.attrs.get(attr::mathml::accent).map(|v| v.as_str()) == Some("true");
        let mark = text(over);
        let command = match mark.as_str() {
            "\u{302}" | "^" | "ˆ" => Some("\\hat"),
            "\u{303}" | "~" | "˜" => Some("\\tilde"),
            "\u{304}" | "\u{305}" | "¯" | "‾" => Some("\\overline"),
            "\u{20d7}" | "→" => Some("\\vec"),
            "\u{307}" | "˙" => Some("\\dot"),
            "\u{308}" | "¨" => Some("\\ddot"),
            "\u{30c}" | "ˇ" => Some("\\check"),
            "\u{306}" | "˘" => Some("\\breve"),
            "\u{301}" | "´" => Some("\\acute"),
            "\u{300}" | "`" => Some("\\grave"),
            "⏞" => Some("\\overbrace"),
            _ => None,
        };
        let base_latex = convert(&[base]);
        match command {
            Some(command) if accent || mark == "⏞" => {
                self.push(&format!("{command}{}", braced(&base_latex)));
            }
            _ if is_operator(base) => self.scripts(base, None, Some(over)),
            _ => self.push(&format!(
                "\\overset{}{}",
                braced(&convert(&[over])),
                braced(&base_latex)
            )),
        }
    }

    /// Converts something placed below a base.
    fn under(&mut self, base: &HtmlElement, under: &HtmlElement) {
        let base_latex = convert(&[base]);
        match text(under).as_str() {
            "⏟" => self.push(&format!("\\underbrace{}", braced(&base_latex))),
            "_" | "\u{332}" | "‾" => {
                self.push(&format!("\\underline{}", braced(&base_latex)));
            }
            _ if is_operator(base) => self.scripts(base, Some(under), None),
            _ => self.push(&format!(
                "\\underset{}{}",
                braced(&convert(&[under])),
                braced(&base_latex)
            )),
        }
    }

    /// Converts a table into a LaTeX environment.
    fn table(&mut self, table: &HtmlElement, env: &str) {
        let rows: Vec<String> = arguments(table)
            .into_iter()
            .map(|row| {
                arguments(row)
                    .into_iter()
                    .map(|cell| convert(&arguments(cell)))
                    .collect::<Vec<_>>()
                    .join(" & ")
            })
            .collect();
        self.push(&format!("\\begin{{{env}}} {} \\end{{{env}}}", rows.join(" \\\\ ")));
    }

    /// Applies a command to converted content.
    fn wrap(&mut self, command: &str, args: &[&HtmlElement]) {
        self.push(&format!("{command}{}", braced(&convert(args))));
    }
}

/// Converts elements into a standalone LaTeX string.
fn convert(elems: &[&HtmlElement]) -> String {
    let mut out = Latex::default();
    out.row(elems);
    out.0.trim().to_string()
}

/// Wraps content in braces.
fn braced(latex: &str) -> String {
    format!("{{{latex}}}")
}

/// Wraps content in braces unless it is a single token.
fn group(latex: &str) -> String {
    if is_atom(latex) { latex.to_string() } else { braced(latex) }
}

/// Whether the LaTeX is a single character or command.
fn is_atom(latex: &str) -> bool {
    let mut chars = latex.chars();
    match chars.next() {
        Some('\\') => {
            let rest = chars.as_str();
            !rest.is_empty() && rest.chars().all(|c| c.is_ascii_alphabetic())
        }
        Some(_) => chars.next().is_none(),
        None => false,
    }
}

/// The element children of an element.
fn arguments(elem: &HtmlElement) -> Vec<&HtmlElement> {
    elem.children
        .iter()
        .filter_map(|node| match node {
            HtmlNode::Element(elem) => Some(elem),
            _ => None,
        })
        .collect()
}

/// The text content of an element.
fn text(elem: &HtmlElement) -> String {
    let mut out = String::new();
    for node in &elem.children {
        match node {
            HtmlNode::Text(text, _) => out.push_str(text),
            HtmlNode::Element(elem) => out.push_str(&text(elem)),
            _ => {}
        }
    }
    out
}

fn has_class(elem: &HtmlElement, class: &str) -> bool {
    elem.attrs
        .get(attr::class)
        .is_some_and(|classes| classes.split_whitespace().any(|c| c == class))
}

fn is_mo(elem: &HtmlElement, content: &str) -> bool {
    elem.tag.resolve().as_str() == "mo" && text(elem) == content
}

/// Whether an element is a large operator or a word operator like `lim`.
fn is_operator(elem: &HtmlElement) -> bool {
    elem.tag.resolve().as_str() == "mo"
        && (text(elem).chars().all(|c| c.is_alphabetic())
            || matches!(
                text(elem).as_str(),
                "∑" | "∏"
                    | "∐"
                    | "∫"
                    | "∬"
                    | "∭"
                    | "∮"
                    | "⋃"
                    | "⋂"
                    | "⋁"
                    | "⋀"
                    | "⨁"
                    | "⨂"
            ))
}

/// Whether an element is taller than a line, so that fences around it should
/// stretch.
fn is_tall(elem: &HtmlElement) -> bool {
    matches!(
        elem.tag.resolve().as_str(),
        "mfrac" | "mtable" | "msqrt" | "mroot" | "munderover"
    ) || arguments(elem).into_iter().any(is_tall)
}

/// The LaTeX for a fence character, if the element is one.
fn fence(elem: &HtmlElement, open: bool) -> Option<&'static str> {
    if elem.tag.resolve().as_str() != "mo" {
        return None;
    }
    let text = text(elem);
    Some(match (text.as_str(), open) {
        ("(", true) => "(",
        (")", false) => ")",
        ("[", true) => "[",
        ("]", false) => "]",
        ("{", true) => "\\{",
        ("}", false) => "\\}",
        ("⟨", true) => "\\langle",
        ("⟩", false) => "\\rangle",
        ("⌈", true) => "\\lceil",
        ("⌉", false) => "\\rceil",
        ("⌊", true) => "\\lfloor",
        ("⌋", false) => "\\rfloor",
        ("|", _) => "|",
        ("‖", _) => "\\|",
        _ => return None,
    })
}

/// Escapes text for `\text` and `\mathrm`.
fn escape_text(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\textbackslash{}"),
            '{' | '}' | '#' | '%' | '&' | '$' | '_' => {
                out.push('\\');
                out.push(c);
            }
            '^' => out.push_str("\\^{}"),
            '~' => out.push_str("\\~{}"),
            _ => out.push(c),
        }
    }
    out
}

/// The LaTeX for a single character.
fn symbol(c: char) -> String {
    if let Some((style, base)) = alphanumeric(c) {
        let base = match greek(base) {
            Some(command) => command.to_string(),
            None => base.to_string(),
        };
        return match style {
            Some(style) => format!("\\{style}{{{base}}}"),
            None => base,
        };
    }
    if let Some(command) = greek(c) {
        return command.to_string();
    }
    let s = match c {
        '{' => "\\{",
        '}' => "\\}",
        '#' => "\\#",
        '%' => "\\%",
        '&' => "\\&",
        '$' => "\\$",
        '_' => "\\_",
        '\\' => "\\backslash",
        '~' => "\\sim",
        '\u{2212}' => "-",
        '∗' => "*",
        '′' => "'",
        '″' => "''",
        '∑' => "\\sum",
        '∏' => "\\prod",
        '∐' => "\\coprod",
        '∫' => "\\int",
        '∬' => "\\iint",
        '∭' => "\\iiint",
        '∮' => "\\oint",
        '⋃' => "\\bigcup",
        '⋂' => "\\bigcap",
        '⋅' => "\\cdot",
        '·' => "\\cdot",
        '×' => "\\times",
        '÷' => "\\div",
        '±' => "\\pm",
        '∓' => "\\mp",
        '≤' => "\\le",
        '≥' => "\\ge",
        '≠' => "\\ne",
        '≈' => "\\approx",
        '≡' => "\\equiv",
        '∼' => "\\sim",
        '≃' => "\\simeq",
        '≅' => "\\cong",
        '∝' => "\\propto",
        '≪' => "\\ll",
        '≫' => "\\gg",
        '∞' => "\\infty",
        '→' => "\\to",
        '←' => "\\leftarrow",
        '↔' => "\\leftrightarrow",
        '⇒' => "\\Rightarrow",
        '⇐' => "\\Leftarrow",
        '⇔' => "\\Leftrightarrow",
        '↦' => "\\mapsto",
        '∈' => "\\in",
        '∉' => "\\notin",
        '∋' => "\\ni",
        '⊂' => "\\subset",
        '⊃' => "\\supset",
        '⊆' => "\\subseteq",
        '⊇' => "\\supseteq",
        '∪' => "\\cup",
        '∩' => "\\cap",
        '∖' => "\\setminus",
        '∅' => "\\emptyset",
        '∀' => "\\forall",
        '∃' => "\\exists",
        '¬' => "\\neg",
        '∧' => "\\land",
        '∨' => "\\lor",
        '∂' => "\\partial",
        '∇' => "\\nabla",
        '…' => "\\ldots",
        '⋯' => "\\cdots",
        '⋮' => "\\vdots",
        '⋱' => "\\ddots",
        '∘' => "\\circ",
        '∙' => "\\bullet",
        '⊕' => "\\oplus",
        '⊗' => "\\otimes",
        '⊥' => "\\perp",
        '∥' => "\\parallel",
        '∠' => "\\angle",
        '°' => "^\\circ",
        'ℏ' => "\\hbar",
        'ℓ' => "\\ell",
        '⟨' => "\\langle",
        '⟩' => "\\rangle",
        _ => return c.to_string(),
    };
    s.to_string()
}

/// The LaTeX command for a Greek letter.
fn greek(c: char) -> Option<&'static str> {
    Some(match c {
        'α' => "\\alpha",
        'β' => "\\beta",
        'γ' => "\\gamma",
        'δ' => "\\delta",
        'ε' => "\\varepsilon",
        'ϵ' => "\\epsilon",
        'ζ' => "\\zeta",
        'η' => "\\eta",
        'θ' => "\\theta",
        'ϑ' => "\\vartheta",
        'ι' => "\\iota",
        'κ' => "\\kappa",
        'λ' => "\\lambda",
        'μ' => "\\mu",
        'ν' => "\\nu",
        'ξ' => "\\xi",
        'π' => "\\pi",
        'ϖ' => "\\varpi",
        'ρ' => "\\rho",
        'ϱ' => "\\varrho",
        'σ' => "\\sigma",
        'ς' => "\\varsigma",
        'τ' => "\\tau",
        'υ' => "\\upsilon",
        'φ' => "\\varphi",
        'ϕ' => "\\phi",
        'χ' => "\\chi",
        'ψ' => "\\psi",
        'ω' => "\\omega",
        'Γ' => "\\Gamma",
        'Δ' => "\\Delta",
        'Θ' => "\\Theta",
        'Λ' => "\\Lambda",
        'Ξ' => "\\Xi",
        'Π' => "\\Pi",
        'Σ' => "\\Sigma",
        'Υ' => "\\Upsilon",
        'Φ' => "\\Phi",
        'Ψ' => "\\Psi",
        'Ω' => "\\Omega",
        _ => return None,
    })
}

/// Decodes a styled mathematical letter or digit into the LaTeX font command
/// for its style (`None` for the default italic) and the plain character.
fn alphanumeric(c: char) -> Option<(Option<&'static str>, char)> {
    // Letters that the Mathematical Alphanumeric Symbols block leaves out
    // because the Letterlike Symbols block already has them.
    let letterlike = match c {
        'ℎ' => Some((None, 'h')),
        'ℬ' => Some((Some("mathcal"), 'B')),
        'ℰ' => Some((Some("mathcal"), 'E')),
        'ℱ' => Some((Some("mathcal"), 'F')),
        'ℋ' => Some((Some("mathcal"), 'H')),
        'ℐ' => Some((Some("mathcal"), 'I')),
        'ℒ' => Some((Some("mathcal"), 'L')),
        'ℳ' => Some((Some("mathcal"), 'M')),
        'ℛ' => Some((Some("mathcal"), 'R')),
        'ℭ' => Some((Some("mathfrak"), 'C')),
        'ℌ' => Some((Some("mathfrak"), 'H')),
        'ℑ' => Some((Some("mathfrak"), 'I')),
        'ℜ' => Some((Some("mathfrak"), 'R')),
        'ℨ' => Some((Some("mathfrak"), 'Z')),
        'ℂ' => Some((Some("mathbb"), 'C')),
        'ℍ' => Some((Some("mathbb"), 'H')),
        'ℕ' => Some((Some("mathbb"), 'N')),
        'ℙ' => Some((Some("mathbb"), 'P')),
        'ℚ' => Some((Some("mathbb"), 'Q')),
        'ℝ' => Some((Some("mathbb"), 'R')),
        'ℤ' => Some((Some("mathbb"), 'Z')),
        _ => None,
    };
    if letterlike.is_some() {
        return letterlike;
    }

    let code = c as u32;
    // Latin letters come in blocks of 52, uppercase first.
    const LATIN: [Option<&str>; 13] = [
        Some("mathbf"),
        None,
        Some("boldsymbol"),
        Some("mathcal"),
        Some("mathcal"),
        Some("mathfrak"),
        Some("mathbb"),
        Some("mathfrak"),
        Some("mathsf"),
        Some("mathsf"),
        Some("mathsf"),
        Some("mathsf"),
        Some("mathtt"),
    ];
    if (0x1D400..0x1D400 + 52 * 13).contains(&code) {
        let offset = code - 0x1D400;
        let index = offset % 52;
        let base = if index < 26 { 'A' as u32 + index } else { 'a' as u32 + index - 26 };
        return Some((LATIN[(offset / 52) as usize], char::from_u32(base)?));
    }

    // Italic Greek, the only styled Greek that Typst emits by default.
    if (0x1D6E2..0x1D6FB).contains(&code) {
        return Some((None, char::from_u32(0x391 + code - 0x1D6E2)?));
    }
    if (0x1D6FC..0x1D715).contains(&code) {
        return Some((None, char::from_u32(0x3B1 + code - 0x1D6FC)?));
    }

    // Digits come in blocks of 10.
    const DIGITS: [Option<&str>; 5] =
        [Some("mathbf"), Some("mathbb"), Some("mathsf"), Some("mathsf"), Some("mathtt")];
    if (0x1D7CE..0x1D800).contains(&code) {
        let offset = code - 0x1D7CE;
        return Some((
            DIGITS[(offset / 10) as usize],
            char::from_u32('0' as u32 + offset % 10)?,
        ));
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_alphanumeric() {
        assert_eq!(alphanumeric('𝑥'), Some((None, 'x')));
        assert_eq!(alphanumeric('𝐀'), Some((Some("mathbf"), 'A')));
        assert_eq!(alphanumeric('𝔸'), Some((Some("mathbb"), 'A')));
        assert_eq!(alphanumeric('𝛼'), Some((None, 'α')));
        assert_eq!(alphanumeric('𝟙'), Some((Some("mathbb"), '1')));
        assert_eq!(alphanumeric('ℎ'), Some((None, 'h')));
        assert_eq!(alphanumeric('x'), None);
    }

    #[test]
    fn test_push_separates_commands() {
        let mut latex = Latex::default();
        latex.push("\\alpha");
        latex.push("x");
        latex.push("+");
        latex.push("y");
        assert_eq!(latex.0, "\\alpha x+y");
    }
}
