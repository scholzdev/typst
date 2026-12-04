//! DOCX export: compiles an HTML document and converts it into a Word file.

use ecow::{EcoVec, eco_format};
use typst::Feature;
use typst::World;
use typst::diag::{At, SourceDiagnostic, SourceResult, Warned};
use typst::syntax::Span;
use typst_docx::DocxOptions;
use typst_html::HtmlDocument;

use crate::args::Output;
use crate::compile::{CompileConfig, convert_datetime};
use crate::world::SystemWorld;

/// Compiles the input as an HTML document and writes it as a DOCX file.
pub fn compile_and_export(
    world: &mut SystemWorld,
    config: &CompileConfig,
) -> Warned<SourceResult<Vec<Output>>> {
    if !world.library().features.is_enabled(Feature::Html) {
        let error = SourceDiagnostic::error(
            Span::detached(),
            "DOCX export is only available when `--features html` is passed",
        )
        .with_hint("DOCX export builds on HTML export, which is still experimental");
        return Warned {
            output: Err(EcoVec::from([error])),
            warnings: EcoVec::new(),
        };
    }

    let mut compiled = typst::compile::<HtmlDocument>(world);
    // DOCX export takes the page size and margins from the page set rules,
    // so the HTML warning about ignoring them does not apply.
    compiled.warnings.retain(|warning| {
        warning.message != "page set rule was ignored during HTML export"
    });
    compiled.and_then(|document| {
        let options = DocxOptions {
            // Like PDF export, record the modification time unless a fixed
            // timestamp is given for reproducible builds.
            modified: convert_datetime(
                config.creation_timestamp.unwrap_or_else(chrono::Utc::now),
            ),
        };
        typst_docx::docx(&document, &options).and_then(|data| {
            config
                .output
                .write(&data)
                .map_err(|err| eco_format!("failed to write DOCX file ({err})"))
                .at(Span::detached())?;
            Ok(vec![config.output.clone()])
        })
    })
}
