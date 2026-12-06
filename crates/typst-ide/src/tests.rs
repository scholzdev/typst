use std::borrow::Borrow;
use std::sync::Arc;

use ecow::EcoString;
use rustc_hash::FxHashMap;
use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration, Smart};
use typst::layout::{Abs, Margin, PageElem};
use typst::syntax::package::{PackageSpec, PackageVersion};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook, TextElem, TextSize};
use typst::utils::{LazyHash, singleton};
use typst::{Features, Library, LibraryExt, World};

use crate::IdeWorld;

/// A world for IDE testing.
#[derive(Clone)]
pub struct TestWorld {
    pub main: Source,
    files: Arc<TestFiles>,
    base: &'static TestBase,
}

impl TestWorld {
    /// Create a new world for a single test.
    ///
    /// This is cheap because the shared base for all test runs is lazily
    /// initialized just once.
    pub fn new(text: &str) -> Self {
        let main = Source::new(Self::main_id(), text);
        Self {
            main,
            files: Arc::new(TestFiles::default()),
            base: singleton!(TestBase, TestBase::default()),
        }
    }

    /// Add an additional source file to the test world.
    #[track_caller]
    pub fn with_source(mut self, path: &str, text: &str) -> Self {
        let id = RootedPath::new(VirtualRoot::Project, VirtualPath::new(path).unwrap())
            .intern();
        let source = Source::new(id, text);
        Arc::make_mut(&mut self.files).sources.insert(id, source);
        self
    }

    /// Add an additional asset file to the test world.
    #[track_caller]
    pub fn with_asset(self, filename: &str) -> Self {
        self.with_asset_at(filename, filename)
    }

    /// Add an additional asset file to the test world.
    #[track_caller]
    pub fn with_asset_at(mut self, path: &str, filename: &str) -> Self {
        let id = RootedPath::new(VirtualRoot::Project, VirtualPath::new(path).unwrap())
            .intern();
        let data = typst_dev_assets::get_by_name(filename).unwrap();
        let bytes = Bytes::new(data);
        Arc::make_mut(&mut self.files).assets.insert(id, bytes);
        self
    }

    /// Add an additional text file to the test world.
    #[track_caller]
    pub fn with_file(mut self, path: &str, text: &str) -> Self {
        let id = RootedPath::new(VirtualRoot::Project, VirtualPath::new(path).unwrap())
            .intern();
        Arc::make_mut(&mut self.files)
            .assets
            .insert(id, Bytes::from_string(text.to_owned()));
        self
    }

    /// The ID of the main file in a `TestWorld`.
    pub fn main_id() -> FileId {
        *singleton!(
            FileId,
            RootedPath::new(VirtualRoot::Project, VirtualPath::new("main.typ").unwrap())
                .intern()
        )
    }
}

impl World for TestWorld {
    fn library(&self) -> &LazyHash<Library> {
        &self.base.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &self.base.book
    }

    fn main(&self) -> FileId {
        self.main.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main.id() {
            Ok(self.main.clone())
        } else if let Some(source) = self.files.sources.get(&id) {
            Ok(source.clone())
        } else {
            Err(FileError::NotFound(id.vpath().get_without_slash().into()))
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        match self.files.assets.get(&id) {
            Some(bytes) => Ok(bytes.clone()),
            None => Err(FileError::NotFound(id.vpath().get_without_slash().into())),
        }
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.base.fonts.get(index).cloned()
    }

    fn today(&self, _: Option<Duration>) -> Option<Datetime> {
        None
    }
}

impl IdeWorld for TestWorld {
    fn upcast(&self) -> &dyn World {
        self
    }

    fn files(&self, base: FileId, prefix: Option<&str>) -> Vec<VirtualPath> {
        let dir = base.vpath().parent();

        std::iter::once(self.main.id())
            .chain(self.files.sources.keys().copied())
            .chain(self.files.assets.keys().copied())
            .map(|id| id.vpath().clone())
            .filter(|path| {
                prefix.is_none_or(|prefix| {
                    dir.as_ref()
                        .map(|dir| path.relative_from(dir))
                        .is_none_or(|relative| relative.starts_with(prefix))
                })
            })
            .collect()
    }

    fn packages(&self) -> &[(PackageSpec, Option<EcoString>)] {
        const LIST: &[(PackageSpec, Option<EcoString>)] = &[(
            PackageSpec {
                // NOTE: This literal, `"preview"`, should match the const, `DEFAULT_NAMESPACE`,
                // defined in `crates/typst-kit/src/package.rs`. However, we should always use the
                // literal here, not `DEFAULT_NAMESPACE`, so that this test fails if its value
                // changes in an unexpected way.
                namespace: EcoString::inline("preview"),
                name: EcoString::inline("example"),
                version: PackageVersion { major: 0, minor: 1, patch: 0 },
            },
            None,
        )];
        LIST
    }
}

/// Test-specific files.
#[derive(Default, Clone)]
struct TestFiles {
    assets: FxHashMap<FileId, Bytes>,
    sources: FxHashMap<FileId, Source>,
}

/// Shared foundation of all test worlds.
struct TestBase {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
}

impl Default for TestBase {
    fn default() -> Self {
        let fonts: Vec<_> = typst_assets::fonts()
            .chain(typst_dev_assets::fonts())
            .flat_map(|data| Font::iter(Bytes::new(data)))
            .collect();

        Self {
            library: LazyHash::new(library()),
            book: LazyHash::new(FontBook::from_fonts(&fonts)),
            fonts,
        }
    }
}

/// The extended standard library for testing.
fn library() -> Library {
    // Set page width to 120pt with 10pt margins, so that the inner page is
    // exactly 100pt wide. Page height is unbounded and font size is 10pt so
    // that it multiplies to nice round numbers.
    let mut lib = typst::Library::builder([
        typst_html::FORMAT,
        typst_pdf::FORMAT,
        typst_svg::FORMAT,
        typst_render::FORMAT,
        typst_bundle::FORMAT,
    ])
    .with_features(Features::all())
    .build();
    lib.styles.set(PageElem::width, Smart::Custom(Abs::pt(120.0).into()));
    lib.styles.set(PageElem::height, Smart::Auto);
    lib.styles.set(
        PageElem::margin,
        Smart::Custom(Margin::splat(Some(Smart::Custom(Abs::pt(10.0).into())))),
    );
    lib.styles.set(TextElem::size, TextSize(Abs::pt(10.0).into()));
    lib
}

/// The input to a test: Either just a string or a full `TestWorld`.
pub trait WorldLike {
    type World: Borrow<TestWorld>;

    fn acquire(self) -> Self::World;
}

impl<'a> WorldLike for &'a TestWorld {
    type World = &'a TestWorld;

    fn acquire(self) -> Self::World {
        self
    }
}

impl WorldLike for &str {
    type World = TestWorld;

    fn acquire(self) -> Self::World {
        TestWorld::new(self)
    }
}

/// Specifies a position in a file for a test. Negative numbers index from the
/// back. `-1` is at the very back.
pub trait FilePos {
    fn resolve(self, world: &TestWorld) -> (Source, usize);
}

impl FilePos for isize {
    #[track_caller]
    fn resolve(self, world: &TestWorld) -> (Source, usize) {
        (world.main.clone(), cursor(&world.main, self))
    }
}

impl FilePos for (&str, isize) {
    #[track_caller]
    fn resolve(self, world: &TestWorld) -> (Source, usize) {
        let id = RootedPath::new(VirtualRoot::Project, VirtualPath::new(self.0).unwrap())
            .intern();
        let source = world.source(id).unwrap();
        let cursor = cursor(&source, self.1);
        (source, cursor)
    }
}

/// Resolve a signed index (negative from the back) to a unsigned index.
#[track_caller]
fn cursor(source: &Source, cursor: isize) -> usize {
    if cursor < 0 {
        source.text().len().checked_add_signed(cursor + 1).unwrap()
    } else {
        cursor as usize
    }
}

/// A test function that is used in autocomplete & tooltip tests.
pub const EXAMPLE_CLOSURE: &str = "
// A *useful* function.
//
// With extra text.
#let foo(
    wood,
    /// Tree with three slashes.
    tree = 1,
    // More *trees*.
    //
    // More information, $1+2$.
    forest = rgb(\"#123\"),
) = (wood * tree, forest)
";

/// Compiles `main` once per version of the files, in one process, so that the
/// second compilation can reuse what the first one cached. Panics with the
/// errors of a version that fails.
#[cfg(test)]
fn compile_versions(main: &str, versions: &[&[(&str, &str)]]) {
    use typst_layout::PagedDocument;
    for (i, files) in versions.iter().enumerate() {
        let world = files.iter().fold(TestWorld::new(main), |world, (path, text)| {
            world.with_source(path, text)
        });
        if let Err(errors) = typst::compile::<PagedDocument>(&world).output {
            let messages: Vec<_> = errors.iter().map(|e| e.message.clone()).collect();
            panic!("version {i} failed: {messages:?}");
        }
    }
}

// A type or enum is created before the code of its block runs, so that code
// above it can refer to it. Its identity must still cover what it captures from
// the code above, here an import: a changed import yields a new type, not the
// one from the last compilation with its old body.
#[test]
fn test_enum_body_sees_a_changed_import() {
    let deg = "// @edition fork\n#import \"lang.typ\": stale-lang\n#enum stale-deg(a, b) {\n  let t(_ d: stale-deg, _ l: stale-lang) -> str = d.name + l.name\n}\n#let go(l: stale-lang = stale-lang.en) = stale-deg.a.t(l)\n";
    let lang = |n| {
        format!(
            "// @edition fork\n{}#let x = {n}\n#enum stale-lang(en, de) {{\n  let f(_ l: stale-lang) -> int = x\n}}\n",
            "// edited\n".repeat(n)
        )
    };
    let (v1, v2) = (lang(1), lang(2));
    compile_versions(
        "// @edition fork\n#import \"deg.typ\": go\n#assert.eq(go(), \"aen\")\n",
        &[&[("deg.typ", deg), ("lang.typ", &v1)], &[("deg.typ", deg), ("lang.typ", &v2)]],
    );
}

#[test]
fn test_enum_body_sees_a_changed_wildcard_import() {
    let deg = "// @edition fork\n#import \"lang.typ\": *\n#enum stale-deg2(a, b) {\n  let t(_ d: stale-deg2, _ l: stale-lang2) -> str = d.name + l.name\n}\n#let go(l: stale-lang2 = stale-lang2.en) = stale-deg2.a.t(l)\n";
    let lang = |n| {
        format!(
            "// @edition fork\n{}#enum stale-lang2(en, de)\n",
            "// edited\n".repeat(n)
        )
    };
    let (v1, v2) = (lang(1), lang(2));
    compile_versions(
        "// @edition fork\n#import \"deg.typ\": go\n#assert.eq(go(), \"aen\")\n",
        &[&[("deg.typ", deg), ("lang.typ", &v1)], &[("deg.typ", deg), ("lang.typ", &v2)]],
    );
}

#[test]
fn test_enum_body_sees_a_changed_let() {
    let lib = |n| {
        format!(
            "// @edition fork\n#let x = {n}\n#enum stale-count(one) {{\n  let get(_ c: stale-count) -> int = x\n}}\n"
        )
    };
    let (v1, v2) = (lib(1), lib(2));
    compile_versions(
        "// @edition fork\n#import \"lib.typ\": stale-count\n#import \"n.typ\": n\n#assert.eq(stale-count.one.get(), n)\n",
        &[
            &[("lib.typ", &v1), ("n.typ", "#let n = 1")],
            &[("lib.typ", &v2), ("n.typ", "#let n = 2")],
        ],
    );
}

#[test]
fn test_type_field_hint_sees_a_changed_import() {
    let wrap = "// @edition fork\n#import \"kind.typ\": stale-kind\n#type stale-wrap(_ k: stale-kind)\n#let make(k: stale-kind = stale-kind.a) = stale-wrap(k)\n";
    let kind = |extra| format!("// @edition fork\n{extra}\n#enum stale-kind(a, b)\n");
    let (v1, v2) = (kind(""), kind("// edited"));
    compile_versions(
        "// @edition fork\n#import \"wrap.typ\": make\n#make()\n",
        &[
            &[("wrap.typ", wrap), ("kind.typ", &v1)],
            &[("wrap.typ", wrap), ("kind.typ", &v2)],
        ],
    );
}

#[test]
fn test_type_body_sees_a_changed_let() {
    let lib = |n| {
        format!(
            "// @edition fork\n#let x = {n}\n#type stale-box(_ v: int) {{\n  let base() -> int = x\n}}\n"
        )
    };
    let (v1, v2) = (lib(1), lib(2));
    compile_versions(
        "// @edition fork\n#import \"lib.typ\": stale-box\n#import \"n.typ\": n\n#assert.eq(stale-box.base(), n)\n",
        &[
            &[("lib.typ", &v1), ("n.typ", "#let n = 1")],
            &[("lib.typ", &v2), ("n.typ", "#let n = 2")],
        ],
    );
}

#[test]
fn test_record_body_sees_a_changed_let() {
    let lib = |n| {
        format!(
            "// @edition fork\n#let x = {n}\n#record stale-rec(_ v: int) {{\n  let base() -> int = x\n}}\n"
        )
    };
    let (v1, v2) = (lib(1), lib(2));
    compile_versions(
        "// @edition fork\n#import \"lib.typ\": stale-rec\n#import \"n.typ\": n\n#assert.eq(stale-rec.base(), n)\n",
        &[
            &[("lib.typ", &v1), ("n.typ", "#let n = 1")],
            &[("lib.typ", &v2), ("n.typ", "#let n = 2")],
        ],
    );
}

#[test]
fn test_enum_naming_an_earlier_enum_sees_a_changed_let() {
    let lib = |n| {
        format!(
            "// @edition fork\n#enum stale-a(one)\n#let x = {n}\n#enum stale-b(one) {{\n  let get(_ v: stale-b, _ o: stale-a) -> int = x\n}}\n"
        )
    };
    let (v1, v2) = (lib(1), lib(2));
    compile_versions(
        "// @edition fork\n#import \"lib.typ\": stale-a, stale-b\n#import \"n.typ\": n\n#assert.eq(stale-b.one.get(stale-a.one), n)\n",
        &[
            &[("lib.typ", &v1), ("n.typ", "#let n = 1")],
            &[("lib.typ", &v2), ("n.typ", "#let n = 2")],
        ],
    );
}

#[test]
fn test_enum_using_a_function_group_sees_a_changed_let() {
    let lib = |n| {
        format!(
            "// @edition fork\n#let x = {n}\n#let a() = b()\n#let b() = x\n#enum stale-c(one) {{\n  let get(_ c: stale-c) -> int = a()\n}}\n"
        )
    };
    let (v1, v2) = (lib(1), lib(2));
    compile_versions(
        "// @edition fork\n#import \"lib.typ\": stale-c\n#import \"n.typ\": n\n#assert.eq(stale-c.one.get(), n)\n",
        &[
            &[("lib.typ", &v1), ("n.typ", "#let n = 1")],
            &[("lib.typ", &v2), ("n.typ", "#let n = 2")],
        ],
    );
}

/// The messages of the warnings that compiling `main` yields.
#[cfg(test)]
fn warnings(main: &str, files: &[(&str, &str)]) -> Vec<String> {
    use typst_layout::PagedDocument;
    let world = files
        .iter()
        .fold(TestWorld::new(main), |world, (path, text)| world.with_source(path, text));
    let warned = typst::compile::<PagedDocument>(&world);
    warned.output.unwrap();
    warned.warnings.iter().map(|w| w.message.to_string()).collect()
}

#[test]
fn test_match_warns_for_uncovered_imported_enum() {
    let lib = "// @edition fork\n#enum shade(dark, light, mid)\n";
    let main = |arms: &str| {
        format!(
            "// @edition fork\n#import \"e.typ\": shade\n#for s in (shade.dark, shade.light) {{ [#match s {{ {arms} }}] }}\n"
        )
    };
    let run = |arms: &str| warnings(&main(arms), &[("e.typ", lib)]);
    assert_eq!(
        run("shade.dark => 1, shade.light => 2, shade.mid => 3"),
        Vec::<String>::new()
    );
    assert_eq!(run("shade.dark => 1, _ => 2"), Vec::<String>::new());
    assert_eq!(run("shade.dark => 1, s => 2"), Vec::<String>::new());
    // One warning, though the match runs twice.
    assert_eq!(
        run("shade.dark => 1, shade.light => 2, s if true => 3"),
        ["`match` has no arm for `shade.mid`"]
    );
}

#[test]
fn test_match_does_not_warn_for_enum_of_same_file() {
    let main = "// @edition fork\n#enum shade(dark, light)\n#match shade.dark { shade.dark => 1, shade.light => 2 }\n#match shade.dark { shade.dark => 1, _ => 2 }\n";
    assert_eq!(warnings(main, &[]), Vec::<String>::new());
}

// A show rule on an enum only receives the variants with fields, so a match
// there needs no arm for the variants without them.
#[test]
fn test_match_in_show_rule_of_imported_enum_needs_no_unit_arms() {
    let lib = "// @edition fork\n#enum figure-shape(circle(r: length), square(a: length), none-shape)\n";
    let main = "// @edition fork\n#import \"lib.typ\": figure-shape\n#show figure-shape: it => match it {\n  figure-shape.circle(r: r) => [c],\n  figure-shape.square(a: a) => [s],\n}\n#figure-shape.circle(r: 1pt)\n";
    assert_eq!(warnings(main, &[("lib.typ", lib)]), Vec::<String>::new());
}
