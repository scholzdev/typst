//! Markdown export: compiles an HTML document and converts it into Markdown.

use ecow::{EcoVec, eco_format};
use typst::diag::{At, SourceDiagnostic, SourceResult, Warned};
use typst::syntax::Span;
use typst::{Feature, World};
use typst_html::HtmlDocument;
use typst_markdown::MarkdownOptions;

use crate::args::Output;
use crate::compile::CompileConfig;
use crate::world::SystemWorld;

/// Compiles the input as an HTML document and writes it as Markdown.
///
/// Images go into a directory next to the output file that is named after it,
/// like `report-assets` for `report.md`. When writing to stdout, they are
/// embedded as data URLs instead.
pub fn compile_and_export(
    world: &mut SystemWorld,
    config: &CompileConfig,
) -> Warned<SourceResult<Vec<Output>>> {
    if !world.library().features.is_enabled(Feature::Html) {
        let error = SourceDiagnostic::error(
            Span::detached(),
            "Markdown export is only available when `--features html` is passed",
        )
        .with_hint("Markdown export builds on HTML export, which is still experimental");
        return Warned {
            output: Err(EcoVec::from([error])),
            warnings: EcoVec::new(),
        };
    }

    typst::compile::<HtmlDocument>(world).and_then(|document| {
        let path = match &config.output {
            Output::Path(path) => Some(path),
            Output::Stdout => None,
        };
        let assets = path.and_then(|path| {
            let stem = path.file_stem()?.to_string_lossy();
            Some(eco_format!("{stem}-assets"))
        });
        let markdown = typst_markdown::markdown(&document, &MarkdownOptions { assets });

        let mut outputs = vec![config.output.clone()];
        let dir = path.and_then(|path| path.parent());
        for asset in &markdown.assets {
            let Some(dir) = dir else { break };
            let asset_path = dir.join(asset.path.as_str());
            let write = || {
                if let Some(parent) = asset_path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&asset_path, &asset.data)
            };
            write()
                .map_err(|err| eco_format!("failed to write Markdown asset ({err})"))
                .at(Span::detached())?;
            outputs.push(Output::Path(asset_path));
        }

        config
            .output
            .write(markdown.text.as_bytes())
            .map_err(|err| eco_format!("failed to write Markdown file ({err})"))
            .at(Span::detached())?;
        Ok(outputs)
    })
}
