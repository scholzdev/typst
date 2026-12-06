# Working on the fork

This repository is a fork of [Typst](https://github.com/typst/typst). The
`main` branch mirrors upstream. Fork work lives on `fork/*` branches and is
collected on `fork/roadmap`. The plans behind the fork features are in
`roadmap/`.

## Editions

The fork changes the meaning of some upstream syntax. To keep upstream
documents and packages working, every file is read in an edition
(`crates/typst-syntax/src/edition.rs`):

- `typst`: upstream behaviour. Packages use it by default.
- `fork`: the fork's syntax. All other files use it by default.

A first-line comment `// @edition typst` or `// @edition fork` overrides the
default. The user-facing description is the "Editions" section in
`docs/content/reference/language/scripting.typ`.

The rule for the `typst` edition is that it is a superset of upstream Typst:
every document that upstream accepts must mean the same thing. New syntax
that upstream rejects may be accepted. Anything that changes the meaning of
valid upstream code goes behind `Edition::Fork`. Today that covers:

- named parameters with `x = d` instead of `x: d`, and declared types,
- the keywords `match`, `revoke` and `is` (the lexer only reserves them in
  `fork`),
- math attachments binding tighter than calls and primes (`$f_i(x)$`),
- wrapping single math letters in `math.var`.

When you add such a change, gate it, pin the upstream behaviour with a test
that starts with `// @edition typst`, and teach `typst migrate`
(`crates/typst-syntax/src/migrate.rs`) to rewrite it or warn about it.

Known gaps, all rare: in markup, `#x?.y` is now a field access, `#enum foo(x)`
and `#type foo(x)` are declarations, and `#try {..}` is a try block even if a
variable named `try` exists.

## Syncing with upstream

1. Update `main` from upstream and check that it builds.
2. Merge `main` into a new branch off `fork/roadmap`, not into
   `fork/roadmap` itself.
3. Resolve conflicts. The fork changes the parser, lexer, eval, realization,
   inline shaping and math layout, so expect most conflicts there. Keep fork
   additions in their own helpers so that upstream code stays recognizable.
4. For each new upstream feature, decide:
   - New syntax goes into both editions unless it collides with fork syntax.
   - If upstream built something the fork already has (for example
     `math.var` from upstream PR #7855, attachment precedence, or new
     pattern syntax), pick one design and remove the other.
5. Run the checks below. Upstream tests run in the `fork` edition by default.
   A test that needs upstream behaviour gets `// @edition typst`, it does not
   get changed.
6. Update the vendored crates if upstream moved them (see below).
7. Merge the branch into `fork/roadmap`.

## Vendored crates

- `vendor/krilla`: krilla with the fork's PDF changes. How to update it and
  the list of changes are in `vendor/krilla/FORK.md`.
- `crates/typstyle-core`: the formatter, extended for fork syntax. Fork
  syntax tests are in `crates/typstyle-core/tests/fork_syntax.rs`.

## Checks

Run cargo commands one at a time. Two at once in the same checkout have
corrupted the build cache before.

```bash
cargo fmt --check
cargo clippy --workspace --all-targets
cargo test --workspace
cargo testit
cargo docit compile --format website --deny-warnings
```

`cargo test --workspace` builds `target/debug`, which grows to about 35 GB.
Delete it afterwards if disk space is tight. It is rebuilt when needed.
