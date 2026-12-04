// Sets `cfg(priel)` when the `priel` feature is on and the dependency is the
// real priel rather than the stand-in in `priel/`, which Cargo resolves on
// machines without priel.
fn main() {
    println!("cargo::rustc-check-cfg=cfg(priel)");
    if std::env::var_os("CARGO_FEATURE_PRIEL").is_none() {
        return;
    }
    if std::env::var_os("DEP_PRIEL_STUB_STUB").is_some() {
        println!(
            "cargo::warning=typst-data's `priel` feature is on, but priel is the \
             stand-in, so the engine is left out; see crates/typst-data/README.md"
        );
    } else {
        println!("cargo::rustc-cfg=priel");
    }
}
