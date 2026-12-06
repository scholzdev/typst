use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::{error, fmt};

use ecow::{EcoString, eco_format};
use same_file::is_same_file;
use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Dict, Duration, IntoValue, Repr};
use typst::syntax::{
    FileId, PathError, RootedPath, Source, VirtualPath, VirtualRoot, VirtualizeError,
};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_kit::datetime::Time;
use typst_kit::diagnostics::DiagnosticWorld;
use typst_kit::files::{FileLoader, FileStore, FsRoot};
use typst_kit::fonts::FontStore;
use typst_kit::packages::SystemPackages;
use typst_kit::watcher::Changes;

use crate::args::{Feature, Input, ProcessArgs, WarnKind, WorldArgs};

/// A world that provides access to the operating system.
pub struct SystemWorld {
    /// The working directory.
    workdir: Option<PathBuf>,
    /// Typst's standard library.
    library: LazyHash<Library>,
    /// Metadata about discovered fonts and lazily loaded fonts.
    fonts: LazyLock<FontStore, Box<dyn Fn() -> FontStore + Send + Sync>>,
    /// Maps file ids to source files and buffers.
    files: FileStore<SystemFiles>,
    /// The current datetime if requested. This is stored here to ensure it is
    /// always the same within one compilation.
    ///
    /// This is reset between compilations if not given by
    /// [`WorldArgs::creation_timestamp`].
    now: Time,
}

impl SystemWorld {
    /// Creates a new system world.
    pub fn new(
        input: Option<&Input>,
        world_args: &'static WorldArgs,
        process_args: &ProcessArgs,
    ) -> Result<Self, WorldCreationError> {
        // Set up the thread pool.
        if let Some(jobs) = process_args.jobs {
            rayon::ThreadPoolBuilder::new()
                .num_threads(jobs)
                .use_current_thread()
                .build_global()
                .ok();
        }

        let library = {
            // Convert the input pairs to a dictionary.
            let inputs: Dict = world_args
                .inputs
                .iter()
                .map(|(k, v)| (k.as_str().into(), v.as_str().into_value()))
                .collect();

            let features = (process_args.features.iter().copied().map(Into::into))
                .chain(process_args.warn.iter().copied().map(Into::into))
                .chain(process_args.draft.then_some(typst::Feature::Draft))
                .collect();

            Library::builder([
                typst_html::FORMAT,
                typst_pdf::FORMAT,
                typst_svg::FORMAT,
                typst_render::FORMAT,
                typst_bundle::FORMAT,
                typst_docx::FORMAT,
            ])
            .with_inputs(inputs)
            .with_features(features)
            .build()
        };

        let now = match world_args.creation_timestamp {
            Some(time) => Time::fixed_timestamp(time)
                .map_err(|_| WorldCreationError::InvalidTimestamp)?,
            None => Time::system(),
        };

        let files = FileStore::new(SystemFiles::new(input, world_args)?);
        let root = files.loader().project.path().to_path_buf();

        Ok(Self {
            workdir: std::env::current_dir().ok(),
            library: LazyHash::new(library),
            fonts: LazyLock::new(Box::new(move || {
                crate::fonts::discover_fonts(&world_args.font, Some(&root))
            })),
            files,
            now,
        })
    }

    /// The project root relative to which absolute paths are resolved.
    pub fn root(&self) -> &Path {
        self.files.loader().project.path()
    }

    /// The current working directory.
    pub fn workdir(&self) -> &Path {
        self.workdir.as_deref().unwrap_or(Path::new("."))
    }

    /// Return all paths the last compilation depended on.
    pub fn dependencies(&mut self) -> impl Iterator<Item = PathBuf> + '_ {
        let (loader, deps) = self.files.dependencies();
        deps.filter_map(|id| loader.resolve(id).ok())
    }

    /// The main source and the project's other Typst sources that the last
    /// compilation read, ordered by path.
    pub fn project_sources(&mut self) -> Vec<Source> {
        let main = self.main();
        let (_, ids) = self.files.dependencies();
        let mut ids: Vec<FileId> = ids
            .filter(|&id| {
                id != main
                    && *id.get().root() == VirtualRoot::Project
                    && id.get().vpath().extension() == Some("typ")
            })
            .collect();
        ids.sort_by(|a, b| {
            a.get().vpath().get_with_slash().cmp(b.get().vpath().get_with_slash())
        });
        std::iter::once(main)
            .chain(ids)
            .filter_map(|id| self.source(id).ok())
            .collect()
    }

    /// Reset the compilation state in preparation of a new compilation.
    pub fn reset(&mut self) {
        self.files.reset();
        self.now.reset();
    }

    /// Like [`reset()`](Self::reset), but only reloads the files affected by
    /// the given changes. Falls back to a full reset if they are unknown.
    pub fn reset_changed(&mut self, changes: &Changes) {
        match changes {
            Changes::Unknown => self.files.reset(),
            Changes::Paths(paths) => self.files.reset_unchanged(|loader, id| {
                // Files that can't be resolved can't be told apart from the
                // changed ones.
                loader.resolve(id).map_or(true, |path| {
                    paths.iter().any(|changed| {
                        path.starts_with(changed)
                            || is_same_file(&path, changed).unwrap_or(false)
                    })
                })
            }),
        }
        self.now.reset();
    }

    /// Forcibly scan fonts instead of doing it lazily upon the first access.
    ///
    /// Does nothing if the fonts were already scanned.
    pub fn scan_fonts(&mut self) {
        LazyLock::force(&self.fonts);
    }
}

impl World for SystemWorld {
    fn library(&self) -> &LazyHash<Library> {
        &self.library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        self.fonts.book()
    }

    fn main(&self) -> FileId {
        self.files.loader().main
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        self.files.source(id)
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        self.files.file(id)
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.fonts.font(index)
    }

    fn today(&self, offset: Option<Duration>) -> Option<Datetime> {
        self.now.today(offset)
    }
}

impl DiagnosticWorld for SystemWorld {
    fn name(&self, id: FileId) -> String {
        let vpath = id.vpath();
        match id.root() {
            VirtualRoot::Project => {
                // Try to express the path relative to the working directory.
                vpath
                    .realize(self.root())
                    .ok()
                    .and_then(|rooted| pathdiff::diff_paths(rooted, self.workdir()))
                    .map(|path| path.to_string_lossy().into_owned())
                    .unwrap_or_else(|| vpath.get_without_slash().into())
            }
            VirtualRoot::Package(package) => {
                format!("{package}{}", vpath.get_with_slash())
            }
        }
    }
}

/// Static `FileId` allocated for stdin. This is to ensure that stdin can live
/// in the project root without colliding with any real on-disk file.
static STDIN_ID: LazyLock<FileId> = LazyLock::new(|| {
    FileId::unique(RootedPath::new(
        VirtualRoot::Project,
        VirtualPath::new("<stdin>").unwrap(),
    ))
});

/// Static `FileId` allocated for empty/no input at all. This is to ensure that
/// we can create a [`SystemWorld`] based on no main file or stdin at all.
static EMPTY_ID: LazyLock<FileId> = LazyLock::new(|| {
    FileId::unique(RootedPath::new(
        VirtualRoot::Project,
        VirtualPath::new("<empty>").unwrap(),
    ))
});

/// Provides project files from a configured directory and package files from
/// standard locations.
struct SystemFiles {
    main: FileId,
    project: FsRoot,
    packages: SystemPackages,
}

impl SystemFiles {
    /// Creates a new loader given the configuration.
    pub fn new(
        input: Option<&Input>,
        world_args: &'static WorldArgs,
    ) -> Result<Self, WorldCreationError> {
        // Resolve the system-global input path.
        let input_path = match input {
            Some(Input::Path(path)) => {
                Some(path.canonicalize().map_err(|err| match err.kind() {
                    io::ErrorKind::NotFound => {
                        WorldCreationError::InputNotFound(path.clone())
                    }
                    _ => WorldCreationError::Io(err),
                })?)
            }
            _ => None,
        };

        // Resolve the system-global root directory.
        let root = {
            let path = world_args
                .root
                .as_deref()
                .or_else(|| input_path.as_deref()?.parent())
                .unwrap_or(Path::new("."));
            path.canonicalize().map_err(|err| match err.kind() {
                io::ErrorKind::NotFound => {
                    WorldCreationError::RootNotFound(path.to_path_buf())
                }
                _ => WorldCreationError::Io(err),
            })?
        };

        let main = if let Some(path) = &input_path {
            // Resolve the virtual path of the main file within the project root.
            RootedPath::new(VirtualRoot::Project, VirtualPath::virtualize(&root, path)?)
                .intern()
        } else if matches!(input, Some(Input::Stdin)) {
            // Return the special id of STDIN.
            *STDIN_ID
        } else {
            // Return the special id of EMPTY/no input at all otherwise.
            *EMPTY_ID
        };

        Ok(Self {
            main,
            project: FsRoot::new(root),
            packages: crate::packages::system(&world_args.package),
        })
    }

    /// Resolves the file system path for the given `id`.
    pub fn resolve(&self, id: FileId) -> FileResult<PathBuf> {
        self.root(id)?.resolve(id.vpath())
    }

    /// Resolves the root in which the given file ID resides.
    fn root(&self, id: FileId) -> FileResult<FsRoot> {
        Ok(match id.root() {
            VirtualRoot::Project => self.project.clone(),
            VirtualRoot::Package(spec) => self.packages.obtain(spec)?,
        })
    }
}

impl FileLoader for SystemFiles {
    fn load(&self, id: FileId) -> FileResult<Bytes> {
        if id == *EMPTY_ID {
            Ok(Bytes::new([]))
        } else if id == *STDIN_ID {
            read_from_stdin().map(Bytes::new)
        } else {
            self.root(id)?.load(id.vpath())
        }
    }
}

/// Read from stdin.
fn read_from_stdin() -> FileResult<Vec<u8>> {
    let mut buf = Vec::new();
    let result = io::stdin().read_to_end(&mut buf);
    match result {
        Ok(_) => (),
        Err(err) if err.kind() == io::ErrorKind::BrokenPipe => (),
        Err(err) => return Err(FileError::from_io(err, Path::new("<stdin>"))),
    }
    Ok(buf)
}

/// An error that occurs during world construction.
#[derive(Debug)]
pub enum WorldCreationError {
    /// The input file does not appear to exist.
    InputNotFound(PathBuf),
    /// The input file path was malformed.
    InputMalformed(VirtualizeError),
    /// The root directory does not appear to exist.
    RootNotFound(PathBuf),
    /// The requested creation timestamp was invalid.
    InvalidTimestamp,
    /// Another type of I/O error.
    Io(io::Error),
}

impl fmt::Display for WorldCreationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WorldCreationError::InputMalformed(err) => match err {
                VirtualizeError::Path(PathError::Escapes) => {
                    write!(f, "source file must be contained in project root")
                }
                VirtualizeError::Path(PathError::Backslash) => {
                    write!(f, "source path must not contain a backslash")
                }
                VirtualizeError::Invalid(s) => {
                    write!(f, "source path contains invalid sequence `{}`", s.repr())
                }
                VirtualizeError::Utf8 => write!(f, "source path must be valid UTF-8"),
            },
            WorldCreationError::InputNotFound(path) => {
                write!(f, "input file not found (searched at {})", path.display())
            }
            WorldCreationError::RootNotFound(path) => {
                write!(f, "root directory not found (searched at {})", path.display())
            }
            WorldCreationError::InvalidTimestamp => {
                write!(f, "creation timestamp out of range")
            }
            WorldCreationError::Io(err) => write!(f, "{err}"),
        }
    }
}

impl error::Error for WorldCreationError {
    fn source(&self) -> Option<&(dyn error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<VirtualizeError> for WorldCreationError {
    fn from(err: VirtualizeError) -> Self {
        Self::InputMalformed(err)
    }
}

impl From<WorldCreationError> for EcoString {
    fn from(err: WorldCreationError) -> Self {
        eco_format!("{err}")
    }
}

impl From<WarnKind> for typst::Feature {
    fn from(kind: WarnKind) -> Self {
        match kind {
            WarnKind::FontFallback => typst::Feature::FontFallbackWarnings,
        }
    }
}

impl From<Feature> for typst::Feature {
    fn from(feature: Feature) -> Self {
        match feature {
            Feature::Html => typst::Feature::Html,
            Feature::Bundle => typst::Feature::Bundle,
            Feature::A11yExtras => typst::Feature::A11yExtras,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use clap::Parser;
    use tempfile::TempDir;

    use super::*;
    use crate::args::WatchCommand;

    /// A world on a temporary project with the files `main.typ`, `a.typ`,
    /// `b.typ` and `data.txt`, all of which were requested once.
    fn setup() -> (TempDir, SystemWorld) {
        let dir = tempfile::tempdir().unwrap();
        for name in ["main.typ", "a.typ", "b.typ", "data.txt"] {
            fs::write(dir.path().join(name), "old").unwrap();
        }
        let main = dir.path().join("main.typ");
        let command: &'static WatchCommand = Box::leak(Box::new(
            WatchCommand::try_parse_from(["watch", main.to_str().unwrap()]).unwrap(),
        ));
        let world = SystemWorld::new(
            Some(&command.args.input),
            &command.args.world,
            &command.args.process,
        )
        .unwrap();
        for name in ["main.typ", "a.typ", "b.typ"] {
            assert_eq!(world.source(id(name)).unwrap().text(), "old");
        }
        assert_eq!(world.file(id("data.txt")).unwrap().as_slice(), b"old");
        (dir, world)
    }

    fn id(name: &str) -> FileId {
        RootedPath::new(VirtualRoot::Project, VirtualPath::new(name).unwrap()).intern()
    }

    /// Overwrites all files and resets according to `changes`.
    fn edit_all_and_reset(world: &mut SystemWorld, changes: Changes) {
        for name in ["main.typ", "a.typ", "b.typ", "data.txt"] {
            fs::write(world.root().join(name), "new").unwrap();
        }
        world.reset_changed(&changes);
    }

    #[test]
    fn test_reset_changed_reloads_only_changed_files() {
        let (_dir, mut world) = setup();
        let b = world.root().join("b.typ");
        edit_all_and_reset(&mut world, Changes::Paths(vec![b]));

        // Unchanged files are served from the cache, i.e. were not re-read.
        assert_eq!(world.source(id("a.typ")).unwrap().text(), "old");
        assert_eq!(world.source(world.main()).unwrap().text(), "old");
        assert_eq!(world.file(id("data.txt")).unwrap().as_slice(), b"old");
        // The changed file is re-read.
        assert_eq!(world.source(id("b.typ")).unwrap().text(), "new");
    }

    #[test]
    fn test_reset_changed_reloads_data_files_and_aliased_paths() {
        let (dir, mut world) = setup();
        // The unresolved path of the temporary directory can differ from the
        // canonical project root (e.g. `/var` vs. `/private/var` on macOS).
        let data = dir.path().join("data.txt");
        edit_all_and_reset(&mut world, Changes::Paths(vec![data]));
        assert_eq!(world.file(id("data.txt")).unwrap().as_slice(), b"new");
        assert_eq!(world.source(id("a.typ")).unwrap().text(), "old");
    }

    #[test]
    fn test_reset_changed_reloads_below_changed_directory() {
        let (_dir, mut world) = setup();
        let root = world.root().to_path_buf();
        edit_all_and_reset(&mut world, Changes::Paths(vec![root]));
        assert_eq!(world.source(id("a.typ")).unwrap().text(), "new");
    }

    #[test]
    fn test_reset_changed_unknown_resets_everything() {
        let (_dir, mut world) = setup();
        edit_all_and_reset(&mut world, Changes::Unknown);
        for name in ["main.typ", "a.typ", "b.typ"] {
            assert_eq!(world.source(id(name)).unwrap().text(), "new");
        }
        assert_eq!(world.file(id("data.txt")).unwrap().as_slice(), b"new");
    }
}
