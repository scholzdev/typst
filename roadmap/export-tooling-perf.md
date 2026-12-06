# Export, CLI, Tooling, Performance, Entwicklung (Draft)

Entwürfe für alle offenen Punkte der offiziellen Roadmap (https://typst.app/docs/roadmap/) in den
Bereichen Export, CLI, Tooling, Performance und Development. Die Web-App ist ausgenommen.

Stand der Recherche: 2026-12-04. Code-Referenzen beziehen sich auf den Fork-Stand `162ec560e`
(Merge von `typst:main`, Version 0.15.1) und krilla-Rev `09cd8eb` (`Cargo.toml:78`).

Querverweise auf `ROADMAP.md`, statt sie zu wiederholen:
- DOCX- und Markdown-Export (Abschnitt 4) bauen auf dem HTML-Pfad auf. Sie hängen also direkt am
  Reifegrad von HTML-Export (unten).
- Formatter (`fmt`, #1772) und `typst check` (#3792) stehen in Abschnitt 6. Hier folgt der Entwurf
  dafür.
- Doc-Comments `///` (#2375) stehen in Abschnitt 2. Der Entwurf dazu steht unten beim
  Doku-Generator.
- Perf-Zeilen #9013, #8984, #9076, #6508 stehen in Abschnitt 3. Unten kommen nur Speicher-Hotspots
  dazu, die dort fehlen.

Eine Randbedingung für alle Punkte: `CONTRIBUTING.md:34` sagt „Contributions that were implemented
by an AI model will not be accepted.“ Fork-Arbeit, die mit KI entsteht, lässt sich also nicht
upstreamen. Was der Fork selbst baut, bleibt dauerhaft Fork-Code und muss beim Rebase mitgetragen
werden. Das spricht dafür, bei allem, was upstream gerade aktiv baut, zu warten.

---

## HTML-Export

**Was:** `typst compile --features html --format html doc.typ` erzeugt semantisches HTML (ohne
CSS-Layout). Mit `--features bundle,html --format bundle` entstehen mehrere Dateien (Website).

```typ
#show heading: it => if target() == "html" { html.h2(it.body) } else { it }
= Einleitung
Text mit *Betonung* und $x^2$ (wird MathML).
```

**Upstream-Stand:**
- Tracking-Issue typst/typst#5512 (laurmaedje, NLnet-gefördert), Feature-Request #721.
- Fertig laut #5512: Feature-Flag, Realization/Show-Rules/Context, Introspection, Minify/Pretty
  (#8371), typisierte `html.*`-Konstruktoren, Raw-Bodies, `html.frame`, Single-File- und
  Verzeichnis-Output inkl. `watch`, Linking über Dateien hinweg, alle Model- und Text-Elemente auf
  Stufe ✅. MathML ist seit #7436 (2026-05) drin, Formulare seit #8912 (2026-12-03).
- Offen laut Checkliste in #5512:
  - „Ensure spec-compliant HTML element nesting“
  - „Share printing code between SVG and HTML export“, „Prettier output“
  - `target`-API finalisieren („str vs method or something else“)
  - Auto-generierte Asset-Pfade (z. B. für `image`) im Bundle
  - Fragment-Output (CLI und Test-Runner)
  - Safety-Levels (z. B. „no `<script>`“) und Semantik-Levels
  - Accessibility-Audit
  - Layout-Elemente: `box`/`block` nur ⚠️, Shapes (`rect`, `circle`, `line`, …) ❌, Mathe- und
    Layout-Tabellen noch „…“
- Offene PRs: #8833 (SVG-Defs zwischen Frames teilen, behebt #8830), #8729 (Baseline von
  `html.frame`), #8911 (`data-*`-Attribute), #8874 (`<q>` für Zitate).
- Größte Nutzer-Schmerzpunkte: #8228 („function show rules remove HTML elements“, 11 Kommentare),
  #8100 (Whitespace), #8136/#8151 (Bildgrößen px vs. pt).
- Zeitplan: #5512 sagt „There is not yet a timeline for when we'll move things out of the feature
  flag“. Es wird laufend gemergt (laurmaedje, saecki, mkorje, Community).

**Ist-Zustand im Code:**
- Flag: `crates/typst-html/src/format.rs:14` (`with_feature(Feature::Html)`), Enum
  `crates/typst-library/src/lib.rs:288`.
- Element-Mapping: `crates/typst-html/src/rules.rs:42` registriert 47 Show-Rules. Für `grid`,
  `stack`, `align`, `place`, `pad`, `columns` und alle Shapes gibt es keine Regel.
- Fallback: `crates/typst-html/src/convert.rs:155-160` warnt „… was ignored during HTML export“ und
  verwirft das Element. `box`/`block` werden gesondert behandelt (`convert.rs:136-139`), dort steht
  zweimal `// TODO: This is rather incomplete.` (`convert.rs:361`, `:431`).
- Ein CSS-Encoder existiert schon (`crates/typst-html/src/css/`, seit #8178), das ist die Basis für
  „semantisch + Stil“ (Stufe 🎨).
- Serialisierung: `crates/typst-html/src/encode.rs:31` (`html()`), Void-Check `:151`.

**Plan:** Der Fork baut HTML-Export nicht selbst weiter. Er konsumiert upstream und baut nur darauf
auf.
1. Bei jedem Rebase `tests/suite/html` mitlaufen lassen und die Checkliste in #5512 beobachten.
2. Fork-eigene Ausgabeformate (Markdown, DOCX, EPUB) als eigene Crates gegen `HtmlDocument` bzw.
   `typst_bundle::Bundle` schreiben, nie in `typst-html` hinein.
3. Optional, nur wenn der Fork es für DOCX/EPUB dringend braucht: Show-Rules für `grid`/`stack`/
   `align` in einer Fork-Crate registrieren (eigene `NativeRuleMap`-Einträge), statt `rules.rs` zu
   patchen.

**Aufwand:** Für den Fork S (Rebase und Beobachten). Selbst fertigbauen wäre XL (Layout-Elemente in
CSS, Safety, Fragmente, A11y-Audit) und Doppelarbeit.

**Fork-Risiko:** Hoch, falls der Fork in `typst-html` eingreift. Das ist der aktivste Bereich
upstream (allein seit 2026-08 über ein Dutzend gemergte PRs). Empfehlung: **warten**, nichts in
`typst-html`/`typst-bundle` ändern.

**Offene Fragen**
- Wann fällt das Feature-Flag? Für den Fork relevant, weil DOCX/Markdown erst sinnvoll sind, wenn
  `box`/`block`/Layout-Elemente nicht mehr verworfen werden.
- Soll der Fork das Flag früher entfernen (eigener Default)? Draft: nein, sonst entstehen
  Dokumente, die upstream nicht kompilieren (Leitlinie 1).

---

## PDF/UA-2

**Was:** Barrierefreies PDF nach ISO 14289-2 auf Basis von PDF 2.0.

```sh
typst compile --pdf-standard ua-2 thesis.typ
```
```typ
#set document(title: [Thesis])
#set pdf(standard: ("2.0", "ua-2", "a-4f"))
```

**Upstream-Stand:**
- Tracking typst/typst#7006 (saecki, 2025-10-02), Inhalt bisher nur „More details will be added
  later...“.
- Community-Prototyp (KI-geschrieben, laut Autor): Branch `Thenewmanator15/typst:ua2-prototype` plus
  krilla-Branch `ua2-structure-destinations`, Bericht in LaurenzV/krilla#449. Laut Autor besteht er
  veraPDF UA-2 auf großen Dokumenten. Es fehlen dort u. a. `NoteType` auf `FENote`, PDF-2.0-Listen-
  Nummerierung für Term-Listen (8.2.5.25) und Teile der Typst-Seite.
- Maintainer in krilla#449: LaurenzV: „it's important that someone who has good familiarity with
  the PDF spec is in the loop, so it's unlikely an external contribution would get easily merged.“
  saecki (2026-10-13): „PDF/UA-2 has moved up in priority and I'll start actively working on it“,
  Implementierung „from scratch“.
- Ein Teil ist schon gemergt (krilla#450: Root-`Document` im PDF-2.0-Namespace).
- Bekannte Typst-seitige Lücke (krilla#449, 2026-11-11): Codeblock-Zeilen werden als `P` in `Code`
  getaggt, ISO 32005 erlaubt dort nur `Sub`.

**Ist-Zustand im Code:**
- krilla kennt nur `Accessibility::UA1` (`configure/validate.rs:1168`, Variante `:1239`).
- Typst: `PdfStandard`-Enum `crates/typst-pdf/src/format.rs:727`, Mapping auf den Validator
  `format.rs:631` (`UA_1 => set_accessibility_validator(Accessibility::UA1)`).
- Tagged-Pflicht für barrierefreie Standards: `crates/typst-pdf/src/lib.rs:121-125` (`ACCESSIBLE`).
- CLI: `crates/typst-cli/src/args.rs:790` (`UA_1`), `compile.rs:187` und `:804`.
- Codeblock-Tagging: `crates/typst-pdf/src/tags/tree/build.rs:513`
  (`GroupKind::CodeBlockLine`).
- MathML-Erzeugung existiert bereits im HTML-Pfad (`crates/typst-html/src/mathml.rs`, 1346 Zeilen).
  UA-2 verlangt MathML als Associated File an Formeln.

**Plan:** Warten, bis saecki es in krilla und Typst liefert. Danach rebasen. Falls es nach
mehreren Monaten stillsteht:
1. krilla: `Accessibility::UA2` mit PDF-2.0-Pflicht, `pdfuaid:part 2`, `DisplayDocTitle`,
   Strukturziele (`SD`), `Ref` an `TOCI`/`FENote`, `FENote` statt `Note`, `Sub` in `Code`.
2. `typst-pdf`: `PdfStandard::UA_2` (`format.rs:727`), in `ACCESSIBLE` aufnehmen (`lib.rs:121`),
   Links/Outline-Einträge auf Struktur-Ziele umstellen, `CodeBlockLine` als `Sub`.
3. MathML-AF: MathML aus `typst-html/src/mathml.rs` an Formel-Tags hängen. Das schafft eine neue
   Abhängigkeit `typst-pdf → typst-html` (heute nicht vorhanden), alternativ den MathML-Builder in
   eine gemeinsame Crate ziehen.
4. CLI-Enum `args.rs:790` und Mapping `compile.rs:804` ergänzen. Tests in `tests/suite/pdftags`.

**Aufwand:** L. Spec-lastig (ISO 14289-2, ISO 32005), Änderungen in zwei Repos, Validierung mit
veraPDF plus Screenreader-Tests.

**Fork-Risiko:** Hoch bei Eigenbau, denn upstream baut es gerade (saecki) und die Tag-Logik in
`typst-pdf/src/tags/` wird dabei umgebaut. Zusätzlich müsste der Fork einen eigenen krilla-Fork
pflegen. Empfehlung: **warten**.

**Offene Fragen**
- Kommt UA-2 in krilla als eigener Validator oder kombiniert mit A-4 (krilla erlaubt mehrere
  Validatoren, `configure/mod.rs:134ff`)?
- Will der Fork MathML-AF auch für PDF/UA-1 (optional) anbieten?

---

## PDF/X

**Was:** Druckvorstufen-PDF nach ISO 15930 für Druckereien (KDP, IngramSpark verlangen laut
#6012 PDF/X-1a bzw. X-3).

```typ
#set page(bleed: 3mm)
#set pdf(standard: "x-4", output-intent: read("FOGRA39.icc", encoding: none))
```
(`output-intent` ist ein Vorschlag, existiert noch nicht.)

**Upstream-Stand:**
- typst/typst#6012 (offen seit 2025-03). LaurenzV: „Implementing this would be quite a bit of work
  … The CMYK stuff might be a bit hard to get correct.“ Niemand arbeitet daran.
- LaurenzV/krilla#407 (offen): reknih hat ein Anforderungsdokument für PDF/X-1a im Stil von
  `src/configure` angelegt (Gist im Issue) und bittet um Mitarbeit an den anderen Teilen von
  ISO 15930.
- krilla `configure/PDF_A4.md:62`: „krilla does not write multiple output intents (since PDF/X and
  PDF/E are not supported).“
- Schon vorhanden und für PDF/X nötig: Spot-Farben (Typst 0.15), `Trapped`-Metadatum (krilla#478),
  Bleed/Trim-Boxen.

**Ist-Zustand im Code:**
- krilla: kein PDF/X-Validator. `Validator` hat nur `A(Archival)` und `Ua(Accessibility)`
  (`configure/validate.rs:446-450`). Es gibt bereits `ValidationError::Transparency`, `MissingCMYKProfile`
  (`validate.rs:87`, `:137`) und `SerializeSettings::cmyk_profile` (`serialize.rs:133`).
- Typst setzt `cmyk_profile: None` und `no_device_cs: true` fest (`crates/typst-pdf/src/convert.rs:59-64`).
  `no_device_cs` ist für X-4 günstig, weil Farben dann ICC-basiert geschrieben werden.
- Trim-Box wird schon aus `page.bleed` gesetzt (`convert.rs:128-134`). krilla-`PageSettings` hat
  `bleed_box` und `trim_box` (`page.rs:38`, `:40`), Typst setzt nur die Trim-Box.
- CMYK und Spot: `crates/typst-pdf/src/paint.rs:139` (`convert_cmyk`), `:155` (`convert_spot`).

**Plan:**
1. krilla (Fork-PR oder eigener krilla-Fork): `Validator::X(Print)` mit zunächst `X4`, danach
   `X1a`, `X3`. Output-Intent mit Subtyp `GTS_PDFX` und CMYK-Charakterisierung aus
   `cmyk_profile`. Pflicht-Metadaten (`GTS_PDFXVersion`, `Trapped`), TrimBox auf jeder Seite.
   Regelwerk nach dem Gist aus krilla#407.
2. Reihenfolge X-4 zuerst: X-4 erlaubt Transparenz und ICC-basierte Farben, passt also zu Typsts
   Standard (RGB, `no_device_cs`). X-1a/X-3 verbieten Transparenz, X-1a zusätzlich RGB. Dort keine
   Farbkonvertierung bauen, sondern pro RGB-Farbe/RGB-Bild einen Fehler mit Hinweis auf `cmyk(…)`
   werfen (wie heute die PDF/A-Fehler über `convert_validation_error`, `convert.rs:577`).
3. `typst-pdf`: `PdfStandard::X_4` usw. (`format.rs:727`), Mapping wie `format.rs:620-631`,
   `cmyk_profile` aus einer neuen `pdf`-Option befüllen (`convert.rs:64`), `bleed_box` zusätzlich
   zur Trim-Box setzen.
4. CLI: `--pdf-standard x-4` (`args.rs:739`), Profil-Pfad als Option.
5. Tests: veraPDF kennt kein PDF/X. Prüfung über einen externen Preflight (z. B. Ghostscript
   `-dPDFX` oder kommerzielle Preflights) klären, siehe Offene Fragen.

**Entschieden:** X-1a und X-3 entfallen. X-4 deckt den modernen Druck ab, und ohne Validator wäre ein
Regelwerk für X-1a/X-3 nicht vertrauenswürdig. Der Plan gilt nur noch für X-4.

**Aufwand:** L (X-4) bis XL (X-1a/X-3 mit sauberer Fehlerführung für Bilder und Transparenz).
Größter Brocken ist das Regelwerk in krilla, nicht der Typst-Teil.

**Fork-Risiko:** Mittel. Upstream baut es nicht, aber krilla ist ein separates Repo. Ohne
Upstream-Merge in krilla müsste der Fork `krilla` und `krilla-svg` als eigenen Git-Rev pinnen
(`Cargo.toml:78-79`) und bei jedem Typst-Rebase den krilla-Rev nachziehen. Der Typst-Teil ist klein
und additiv (Enum-Varianten, eine Option).

**Offene Fragen**
- Wie wird ohne veraPDF verlässlich validiert? Ohne Validator ist der Standard nicht
  vertrauenswürdig.
- Wer liefert das CMYK-Profil? Draft: Pflicht-Option des Nutzers, kein eingebettetes FOGRA-Profil
  (Lizenzfrage offen).
- ~~Lohnt X-1a überhaupt?~~ Nein: X-4 plus Doku für Druckereien, die X-1a verlangen.

---

## EPUB-Export

**Was:** E-Book aus derselben Quelle wie das PDF.

```sh
typst compile --features html,bundle --format epub buch.typ
```

**Upstream-Stand:**
- typst/typst#188 (offen seit 2023). laurmaedje 2023: „HTML and EPUB output is planned, but will
  take some time.“
- #5512: „Things that we'll likely work on in the future, but which are not contained in the
  initial phase of work, include CSS and EPUB support.“
- Blocker XHTML: #6446 (offen). PR #6362 (XHTML) wurde geschlossen, laurmaedje: „As proper XHTML
  support turns out to be much more complex than this … better to tackle this a bit further down
  the road“. reknih listet die Problemfelder: Zeichenkodierung, Elemente mit Sonder-Parsing,
  Tag-Auslassung in Tabellen, XML-Deklaration/Namespaces, Self-Closing-Syntax.
- Verwandt: #3304 (API für externe Exporter), #7595 / PR #8747 (Dokument-Version).

**Ist-Zustand im Code:**
- Mehrdatei-Output existiert: `typst_bundle::Bundle` (`crates/typst-bundle/src/lib.rs:48`) mit
  `BundleFile::{Document, Asset}` (`:79`). `export()` liefert ein `VirtualFs`
  (`crates/typst-bundle/src/export.rs:23`, `:27`).
- HTML-Serialisierung nur als HTML5: `crates/typst-html/src/encode.rs:31`. Void-Elemente werden als
  HTML geschrieben (`encode.rs:151`), kein XHTML-Modus.
- ZIP-Writer ist schon Workspace-Dependency (`Cargo.toml:152`, `zip` 8, `deflate`), bisher nur in
  `typst-cli` für `update` genutzt.

**Plan:** Eigene Crate `typst-epub` (Fork-Name später), die ein `Bundle` nimmt.
1. XHTML-Modus in der Serialisierung. Minimal-invasiv als Option in `HtmlOptions`, die `encode.rs`
   umschaltet (Self-Closing, XML-Deklaration, `xmlns`, Escaping). Das ist der einzige Eingriff in
   upstream-Code. Alternative ohne Eingriff: eigener Serializer über `HtmlDocument` in der Fork-Crate.
2. EPUB-Container: `mimetype` als erster, unkomprimierter Eintrag, `META-INF/container.xml`,
   `content.opf` (Manifest aus allen `VirtualFs`-Pfaden, Spine aus der Reihenfolge der
   `document`-Elemente), `nav.xhtml` aus der Heading-Introspection bzw. `outline`.
3. Metadaten aus `DocumentInfo` (Titel, Autoren, Sprache, Datum). Ein `dc:identifier` braucht eine
   neue Option (`#set document(identifier: …)` oder CLI).
4. CLI: neues `OutputFormat::Epub` (`crates/typst-cli/src/args.rs:671`), Export über
   `typst_bundle::export` plus Zip.
5. Ohne Bundle-Mehrdatei-Struktur (einfaches Dokument): ein XHTML-Kapitel pro Top-Level-Heading
   automatisch splitten. Später, als Option.
6. Validierung mit EPUBCheck in CI.

**Aufwand:** L. Container und OPF sind M. XHTML korrekt (siehe reknihs Liste) und gute
Kapitelaufteilung machen es L.

**Fork-Risiko:** Niedrig, solange alles in der eigenen Crate liegt. Abhängig von
`typst-bundle`/`typst-html`-APIs, die upstream noch umbauen (Feature-Flags `html`, `bundle`). Upstream
baut EPUB nicht. Empfehlung: **nach** HTML-Stabilisierung, als Prototyp früher möglich.

**Offene Fragen**
- EPUB 3 only? Draft: ja.
- Mathe: MathML ist in EPUB 3 erlaubt, Reader-Unterstützung schwankt. Fallback als SVG über
  `html.frame`?
- Gehört EPUB unter `--format epub` oder als `document(format: "epub")` innerhalb des Bundles?

---

## CLI: Fonts automatisch nachladen

**Was:** Fehlt eine Schrift lokal, lädt der Compiler sie aus einer Registry und cached sie,
ähnlich wie Pakete.

```typ
#set text(font: "Inter")   // nicht installiert → einmalig laden, danach aus dem Cache
```

**Upstream-Stand:**
- typst/typst#6590 (Tracking für den Roadmap-Punkt, offen, keine Maintainer-Antwort).
- Google Fonts abgelehnt: #2599 (closed, not planned), laurmaedje: „Compiler-wise this is not
  desirable I think. Web-app wise we have our own fonts infrastructure, which also requires other
  metadata than Google fonts, privacy issues aside.“
- PR #8247 (Google Fonts, `--auto-download-fonts`, kompiliert zweimal) von Enivex geschlossen mit
  Verweis auf #2599.
- Verwandt: #2469 (Fonts aus Dateien/Bytes laden). laurmaedje: eine Funktion mit Seiteneffekt sei
  „rather problematic“, eher ein Font-Typ, der an `text.font` übergeben wird. #3488 (`font`-Funktion).
- Community-Idee in #6590: Font-Pakete `#import "@fonts/inter:4.1.0"`.

**Ist-Zustand im Code:**
- Die Infrastruktur für Lazy Loading ist schon da: `FontStore` (`crates/typst-kit/src/fonts.rs:24`)
  hält pro Font einen `FontSlot` mit `OnceLock`, geladen beim ersten Zugriff (`:90-97`). Quellen
  implementieren `FontSource::load` (`:100-103`).
- Das Problem: `World::book()` muss vor dem Kompilieren alle Familien kennen. `discover_fonts`
  (`crates/typst-cli/src/fonts.rs:37`) füllt das Book einmal, `world.rs:89` lazy beim ersten Zugriff.
- Warnung bei unbekannter Familie: `check_font_list` (`crates/typst-library/src/text/mod.rs:1600`).
- `FontInfo` ist per serde serialisierbar (`crates/typst-library/src/text/font/info.rs:14`).
- Download-Infrastruktur: Trait `Downloader` (`crates/typst-kit/src/downloader.rs:34`),
  Paket-Cache `FsPackages`/`UniversePackages` (`crates/typst-kit/src/packages.rs:152`, `:317`).
- Fallback-Auswahl scannt alle Book-Einträge nach Coverage (`book.rs:94`, `select_fallback`).

**Plan:** Katalog plus Lazy-`FontSource`, kein zweiter Kompilierlauf.
1. Font-Katalog: eine JSON-Liste von `(FontInfo, url, sha256)` pro Font-Datei, versioniert und
   gecached wie der Paket-Index. Quelle: eine vom Fork betriebene Registry mit frei lizenzierten
   Schriften (OFL), kein Google-API.
2. `RemoteFont` als neue `FontSource` in `typst-kit/src/fonts.rs`: `load()` lädt über den
   `Downloader` in `{cache}/fonts/<sha256>`, prüft den Hash, liest dann wie `FontPath`.
3. `discover_fonts` (`typst-cli/src/fonts.rs:37`) hängt Katalog-Einträge **nach** System- und
   eingebetteten Fonts an. Lokale Schriften gewinnen so bei gleicher Familie.
4. Fallback-Schutz: Katalog-Fonts dürfen nicht über `select_fallback` gezogen werden, sonst löst
   jedes exotische Zeichen einen Download aus. Dafür braucht `FontBook` eine Markierung
   „nur bei expliziter Familie“ (kleiner Eingriff in `typst-library/src/text/font/book.rs`).
5. Opt-in per Flag `--download-fonts` bzw. `TYPST_DOWNLOAD_FONTS`, Offline-Verhalten wie bei
   Paketen. `typst fonts --remote` listet den Katalog.
6. Reproduzierbarkeit: Lockfile `fonts.lock` (Familie → sha256) neben `typst.toml`, optional.

**Aufwand:** M. Katalog-Format und Cache sind klein, Registry-Betrieb ist der eigentliche Aufwand.

**Fork-Risiko:** Niedrig. Fast alles liegt in `typst-kit` und `typst-cli`. Einziger Kern-Eingriff
ist die Fallback-Markierung im `FontBook`. Upstream baut nichts in dieser Richtung, hat den
Google-Weg aber explizit abgelehnt. Der Fork sollte den Datenschutzpunkt ernst nehmen (Opt-in,
eigene Registry, keine Telemetrie).

**Offene Fragen**
- Wer betreibt die Registry, und welche Schriften dürfen rein (OFL/Apache nur)?
- Font-Pakete (`@fonts/…`, Idee aus #6590) statt Katalog? Das wäre eine Spracherweiterung und
  kollidiert mit laurmaedjes Linie in #2469 (keine Seiteneffekte). Draft: Katalog, keine Syntax.
- Variable Fonts und Kollektionen im Katalog: ein Eintrag pro Instanz oder pro Datei?

---

## Autoformatter

**Was:** `typst fmt` formatiert `.typ`-Dateien einheitlich, `--check` für CI.

```sh
typst fmt main.typ chapters/       # in place
typst fmt --check .                # Exit-Code 1 bei Abweichung
```

**Upstream-Stand:**
- typst/typst#1772 (offen seit 2023). laurmaedje verlinkt nur externe Formatter: typstfmt (2023)
  und typstyle („Linking https://github.com/Enter-tainer/typstyle“, 2024-07). Kein eigener Formatter
  in Arbeit, keine Aussage zu einer Integration.
- typstyle (`typstyle-rs/typstyle`): Apache-2.0, Version 0.15.3 (2026-11-15), aktiv. Wird auch von
  tinymist genutzt.

**Ist-Zustand im Code:**
- Kein Formatter in `crates/`. CLI-Subcommands: `crates/typst-cli/src/args.rs:81` (`enum Command`),
  Dispatch `crates/typst-cli/src/main.rs:71-79`.
- typstyle-core hängt nur an `typst-syntax = "0.15.1"` (crates.io). Öffentliche API:
  `Typstyle::new(Config)`, `format_source(Source)`, `Formatter::render()`; `Config` mit
  `max_width`, `tab_spaces`, `wrap_mode`, `reorder_import_items` u. a.
- Wichtig für den Fork: typstyle-core matcht `ast::Expr` **erschöpfend ohne Wildcard**
  (`crates/typstyle-core/src/pretty/mod.rs:230-293` im typstyle-Repo). Sobald der Fork
  `ast::Expr::Match` (ROADMAP Abschnitt 1) oder neue `ast::Pattern`-Varianten einführt, kompiliert
  typstyle-core gegen das Fork-`typst-syntax` nicht mehr.

**Plan:** typstyle integrieren, keinen eigenen Formatter schreiben.
1. Dependency `typstyle-core` plus `[patch.crates-io] typst-syntax = { path = "crates/typst-syntax" }`,
   damit typstyle denselben Syntaxbaum wie der Fork benutzt.
2. `Command::Fmt(FmtCommand)` in `args.rs:81`, neues Modul `crates/typst-cli/src/fmt.rs`: Dateien
   sammeln, `Typstyle::format_source`, schreiben oder bei `--check` diffen. Konfiguration aus
   `[tool.typstyle]` in `typst.toml` (das Manifest hat schon `ToolInfo.sections`,
   `crates/typst-syntax/src/package.rs:70`) oder `typstyle.toml`.
3. Fork-Syntax: Für `match` einen typstyle-Fork pflegen. Erste Stufe: `Expr::Match` verbatim
   ausgeben (typstyle hat `p.verbatim(...)`, so wird `MathFieldAccess` behandelt), später echte
   Formatierung. Parallel upstream bei typstyle anfragen, ob sie Fork-Syntax hinter einem
   Feature annehmen.
4. Formatter-Idempotenz-Test über `tests/suite/**/*.typ` (formatieren, parsen, AST-Gleichheit ohne
   Trivia, zweimal formatieren = identisch).

**Aufwand:** S für die CLI-Integration, M inklusive typstyle-Fork für `match`.

**Fork-Risiko:** Niedrig im Typst-Code (neues Subcommand, neue Datei). Das eigentliche Risiko ist
die zweite Fork-Abhängigkeit (typstyle), die bei jeder Syntax-Erweiterung mitgezogen werden muss.

**Offene Fragen**
- `match` vor oder nach dem Formatter? Wenn `match` zuerst kommt, muss der typstyle-Fork sofort
  existieren.
- Eigener Formatter als Alternative? Draft: nein. typstyle ist ausgereift und gepflegt, ein eigener
  Pretty-Printer wäre XL ohne Mehrwert.

---

## Dokumentations-Generator und Doc-Comments

**Was:** Paket-Autoren dokumentieren Funktionen direkt im Code. `typst doc` erzeugt daraus eine
HTML-Doku wie typst.app/docs. Die IDE zeigt dieselben Texte als Tooltip.

```typ
/// Berechnet den Kardinalsinus $sinc(x) = sin(x)/x$.
///
/// ```example
/// #sinc(0)
/// ```
/// -> float
#let sinc(
  /// Das Argument. -> int | float
  x,
) = if x == 0 { 1 } else { calc.sin(x) / x }
```

**Upstream-Stand:**
- typst/typst#2375 (offen). tingerrr (Contributor, kein Maintainer): Doku-Tool und Syntax werden
  „likely … similar to rustdoc and tidy using typst itself instead of markdown“. HTML-Export sei der
  Hauptgrund für die niedrige Priorität.
- typst-ide sammelt Doc-Comments heute pragmatisch, mit explizitem Vorbehalt im Code: „The presence
  of this function in typst/typst has *zero* implications on standardization of any kind of doc
  comment format at the language level!“
- De-facto-Standard im Ökosystem: tidy 0.4.3 (`Mc-Zen/tidy`): `///` vor Definition und Parameter,
  Typst-Markup, `-> typ` für Rückgabe/Parametertyp, `example`-Blöcke. tinymist nutzt dieselbe
  Konvention.

**Ist-Zustand im Code:**
- `crates/typst-ide/src/docs.rs:58-101` (`Docs::collect_doc_comment`): sammelt `//`-/`///`- und
  Block-Kommentare vor einem Knoten, entfernt einen `/`. Kein Parsen von `-> type`.
  `find_value_docs` (`:10`) und `find_param_docs` (`:33`) nutzen es für Hover.
- Die offizielle Doku wird inzwischen mit Typst selbst gebaut, als Website und PDF:
  `docs/main.typ`, Komponenten in `docs/components/` (u. a. `reflect.typ`), Rust-Seite
  `docs/src/reflect.rs` (`describe` `:70`, `describe_func` `:80`), registriert in
  `docs/src/world.rs:236-242`. Die Reflection gilt nur für native Funktionen (`NativeParamInfo`).

**Plan:**
1. Syntax festlegen: tidy-0.4-kompatibel (siehe Beispiel). Kein neuer Lexer-Token, `///` bleibt ein
   `LineComment`. Damit bricht nichts und upstream-Dokumente bleiben gültig.
2. Parser für Doc-Comments als eigenes Modul in einer neuen Crate (`*-doc`), Eingabe `LinkedNode`,
   Ausgabe `DocComment { body: EcoString, returns: Option<EcoString>, examples: Vec<…> }`.
   `typst-ide/src/docs.rs` ruft es auf (kleiner Patch, der `-> type` zusätzlich anzeigt).
3. Modell-Extraktion: Modul evaluieren, `Scope` durchlaufen, pro `Func` den Closure-Span auflösen
   (wie `find_value_docs`), Parameter über `ParamInfo::Closure` (wie `find_param_docs`). Ergebnis
   als `Dict` im selben Schema wie `docs/src/reflect.rs::describe_func`, damit die vorhandenen
   Typst-Komponenten in `docs/components/` wiederverwendbar sind.
4. `typst doc <entry> [--format bundle|pdf]`: rendert über eine eingebaute Vorlage (abgeleitet aus
   `docs/components`) mit HTML-/Bundle-Export. Beispiele (`example`-Blöcke) werden wie in
   `docs/src/example.rs` kompiliert.
5. Doc-Tests: `typst doc --test` kompiliert alle `example`-Blöcke und meldet Fehler.

**Aufwand:** L. Syntax und IDE-Hover sind S. Generator mit Vorlage, Cross-Links und Beispielen ist
L, und er hängt am HTML-Export (Feature-Flag).

**Fork-Risiko:** Niedrig bis mittel. Neue Crate und neues Subcommand sind konfliktfrei. Der Patch in
`typst-ide/src/docs.rs` ist klein. Risiko ist eher semantisch: Upstream könnte später eine andere
Doc-Syntax standardisieren. tidy-Kompatibilität hält diesen Bruch klein.

**Offene Fragen**
- Doc-Comments als Typst-Markup (tidy) oder Markdown? Draft: Typst, wie tidy und wie tingerrrs
  Aussage.
- Soll `typst doc` auch für Pakete aus der Registry laufen (Doku-Seite à la docs.rs)?

---

## Linter

**Was:** Hinweise auf fehleranfällige Muster, getrennt von Compiler-Fehlern.

```sh
typst check --lint main.typ
warning[if-set]: `set` inside `if` has no effect outside the block
  ┌─ main.typ:3:16
3 │ #if draft { set text(red) }
  = hint: use `set text(red) if draft`
```

**Upstream-Stand:**
- typst/typst#151 (offen seit 2023). reknih: Das Issue tracke „the feature request of a linter
  providing hints on patterns and anti-patterns in Typst code“. Keine Arbeit upstream.
- Diagnostik-IDs: #4217 (offen). Warn-Unterdrückung: PR #4459 (PgBiel) geschlossen, laurmaedje
  zitiert: „we've decided to prioritize other, more important improvements for diagnostics“.
- `typst check` (#3792, offen) ist im Fork schon eingeplant (`ROADMAP.md` Abschnitt 6).
- Externe Referenz: `tinymist-lint` (Myriad-Dreamin/tinymist) mit Regeln wie „set/show in `if`“,
  „`break`/`continue`/`return` an falscher Stelle“, unbekannte Mathe-Identifier, variable Fonts.
  Hängt an `tinymist-analysis` und `tinymist-project`, ist also nicht als Bibliothek in Typst
  einbindbar, nur als Ideenquelle.
- Kandidaten-Regeln aus upstream-Issues: #6402 (`cdot` statt `dot` in Mathe), #5314 (Fußnote vor
  Referenz), #8320/#7801 (neuere Paketversion verfügbar).

**Ist-Zustand im Code:**
- `SourceDiagnostic` hat kein Code-/ID-Feld (`crates/typst-library/src/diag.rs:428-445`: severity,
  span, message, trace, hints).
- Syntax-AST: `crates/typst-syntax/src/ast.rs`. Analyse-Helfer für Ausdrücke liegen in
  `crates/typst-ide/src/`.

**Plan:**
1. Neue Crate `*-lint`. Regel-Trait `fn check(&self, node: &LinkedNode, cx: &mut LintCx)`, Registry
   als statische Tabelle `&[&dyn Rule]` mit `id`, Default-Level, Doku-Text.
2. Zwei Stufen: rein syntaktische Regeln (kein Eval, schnell, auch im Editor) und semantische
   Regeln, die das Kompilat brauchen (Warnungen des Compilers wie „unknown font family“ mit
   einbeziehen, so wie tinymist `KnownIssues` aus Compiler-Diagnostik ableitet).
3. Diagnostik-ID ohne Kern-Eingriff: der Linter erzeugt `SourceDiagnostic` mit Präfix in der
   Nachricht (`warning[if-set]`) und führt ID → Regel selbst. Kein neues Feld in `diag.rs`, damit
   kein Konflikt mit upstream.
4. Unterdrückung per Kommentar, keine neue Syntax: `// @allow if-set` (die Annotation aus upstream
   PR #4459, zuerst `// lint-allow: if-set`) für die nächste Zeile,
   `[tool.lint]` in `typst.toml` für Projekt-Defaults.
5. Startregeln (5-8): `set`/`show` in `if`-Block, `show heading: it => …` wo `show heading: set …`
   genügt, unbenutzte `let`-Bindings und Imports, `cdot` in Mathe (#6402), Label ohne Referenz
   (opt-in), `match` ohne `_`-Arm (aus `ROADMAP.md` Abschnitt 1).
6. Integration: `typst check --lint`, und über `typst-ide` für LSP-Clients.

**Aufwand:** M. Framework plus erste Regeln M, jede weitere Regel S. Semantische Regeln mit
Unused-Analyse über Modulgrenzen eher L.

**Fork-Risiko:** Niedrig. Eigene Crate, nur lesender Zugriff auf AST und Diagnosen. Upstream baut
nichts.

**Offene Fragen**
- Soll der Linter Teil von `typst check` sein oder ein eigenes `typst lint`? Draft: Flag an `check`.
- Mit tinymist abstimmen, damit Regel-IDs gleich heißen?

---

## Speicherverbrauch reduzieren

**Was:** Große Dokumente (300+ Seiten, große Tabellen, viele Querverweise) kompilieren ohne
OOM-Kill, `watch` bleibt bei langen Sessions stabil.

**Upstream-Stand:**
- typst/typst#8611 (offen): Regression 0.14.2 → 0.15.0, 32 GB → 41 GB und 1:17 min → 14 min.
  laurmaedje: „There are 11.618.776 individual introspections and, with 0.15, Typst records and
  analyzes all of these for convergence to give hints.“ Zeit liegt im Schritt
  „analyze introspections“, der neu ist und „not supposed to be particularly expensive“. Ein
  zweiter Nutzer meldet OOM bei 0.15 (2026-09). Kein Fix-PR.
- #8628 (offen, laurmaedje): bei Speicherdruck Caches verwerfen statt abzustürzen. #8495
  (`--max-memo`) dafür geschlossen: „a CLI flag is a bit too blunt a tool“.
- #6508 (offen): laurmaedje will Memoization-Skipping automatisch, nicht für Nutzer sichtbar: „I
  don't want to expose this to users“. Das widerspricht der Zeile `#[memo: false]` in
  `ROADMAP.md` Abschnitt 3. Draft: dort auf eine automatische Heuristik umstellen.
- PR #8943 (offen, IgKh): `Frame::inline` klont `TextItem`s tief, wenn der Frame aus dem
  comemo-Cache kommt. laurmaedje sorgt sich um Nichtdeterminismus, will es „likely after
  Christmas“ prüfen.
- PR #8077 (geschlossen wegen KI-Regel): Messwerte für 100k-Zeilen-Tabellen (16 GB → 4,8 GB) mit
  Tag-Baum-Flattening, Zellen-Freigabe, Disk-Spilling. Als Ideenliste nutzbar, nicht als Code.
- krilla#353 (geschlossen): Peak-Heap bei großen getaggten PDFs von ~11x auf ~3-4x PDF-Größe
  gesenkt.
- Bilder: #8984 (lazy decode) steht schon in `ROADMAP.md`, dazu PR #8898 (PNG ohne Transcoding).

**Ist-Zustand im Code (konkrete Hotspots):**
1. **Introspection-Aufzeichnung.** Jede Introspection wird im `Sink` gespeichert
   (`crates/typst-library/src/engine.rs:109-117`, `Sink::introspection` `:212`). `Sink` ist
   `#[comemo::track]` (`engine.rs:209`). comemo speichert mutierende Aufrufe auf getrackten Werten
   als Teil des Cache-Eintrags, um sie bei Treffern abzuspielen (comemo 0.5.1
   `src/constraint.rs:70-71`). Vermutung, ungemessen: Jede der 11,6 Mio. Introspections aus #8611
   liegt damit zusätzlich in den Cache-Einträgen aller umgebenden memoisierten Funktionen.
   Ausgewertet wird nur die letzte Iteration (`crates/typst/src/lib.rs:172-176`,
   `subsink.introspections()`).
2. **Iterations-Historie.** `compile_impl` hält bis zu vier komplette Dokumente
   (`crates/typst/src/lib.rs:134`, `ArrayVec<T, { MAX_ITERS - 1 }>`). Gebraucht werden davon das
   letzte Dokument für die nächste Iteration und, nur bei Nicht-Konvergenz, die Introspektoren
   aller Iterationen (`lib.rs:166-170`). `PagedDocument` hält den Introspektor als eigenes `Arc`
   (`crates/typst-layout/src/document.rs:22`). Wie viel das spart, hängt davon ab, wie viele Frames
   noch über den comemo-Cache geteilt sind. Muss gemessen werden.
3. **Frame-Inlining.** `Frame::should_inline` (`crates/typst-library/src/layout/frame.rs:227`)
   entscheidet unabhängig davon, ob der Quell-Frame geteilt ist. Siehe PR #8943.
4. **Keine Cache-Begrenzung im Einmal-Compile.** `comemo::evict` wird nur in `watch` aufgerufen
   (`crates/typst-cli/src/watch.rs:83`, `evict(10)`). `compile` evictet nie, auch nicht zwischen
   den bis zu fünf Iterationen.
5. **Konvergenz-Analyse.** `analyze` (`crates/typst-library/src/introspection/convergence.rs:24-31`)
   ruft `diagnose` für jede Introspection einzeln auf, ohne Deduplizierung.

**Plan:** Messen vor Ändern (Leitlinie 3), deshalb erst nach dem Benchmark-Punkt.
1. Repro für #8611 ohne privates Dokument: synthetisches Glossar mit gegenseitigen Referenzen
   und Millionen Introspections (Generator-Skript im Bench-Korpus). Peak-RSS und Zeit für 0.14.2,
   0.15.0, Fork.
2. Hypothese 1 prüfen: Anzahl und Größe aufgezeichneter Introspections pro Iteration zählen
   (Timing-Scope existiert, `typst-timing`). Fix-Kandidaten: Introspections im `Sink` per Hash
   deduplizieren (analog `warnings_set` in `Sink::warn`, `engine.rs:227-232`), oder Aufzeichnung erst ab
   Iteration `MAX_ITERS - 1` aktivieren und für die Diagnose nur dann neu rechnen. Der zweite Weg
   muss mit comemo-Replay zusammenpassen, daher zuerst die Deduplizierung.
3. Hypothese 2: Historie auf Introspektoren reduzieren. Das `Output`-Trait bräuchte einen
   assoziierten Introspektor-Typ, der unabhängig vom Dokument lebt.
4. Zwischen Iterationen `comemo::evict(n)` mit kleinem `n` testen. Laut comemo-Doku entfernt es
   Einträge, die seit `n` Evictions keinen Treffer hatten. Rein Performance-wirksam, keine
   Semantik-Änderung. Messen, ob Iteration 2-5 dadurch langsamer wird.
5. #8628 umsetzen: bei Allokationsfehler bzw. RSS über Schwelle `comemo::evict(0)` und weiter. Dafür
   braucht es einen Allocator-Hook in `typst-cli`, wahrscheinlich L allein.
6. #8943 nicht selbst bauen. Warten auf laurmaedjes Review, danach rebasen.

**Aufwand:** L. Jede Einzelmaßnahme ist S-M, aber Messen, Bestätigen und Absichern gegen
Nichtdeterminismus und Konvergenz-Verhalten summiert sich.

**Fork-Risiko:** Mittel bis hoch. `crates/typst/src/lib.rs` und `engine.rs` sind Kern-Code, den
upstream umbaut (Introspection wurde in 0.15 neu geschrieben). Fixes klein halten und möglichst
upstream melden (als Issue mit Messwerten, nicht als KI-Code). #8943 baut upstream gerade, warten.

**Offene Fragen**
- Hält Hypothese 1 der Messung stand? Ohne Messung ist das eine Vermutung aus dem Code.
- Wie viel Determinismus-Risiko ist für den Fork akzeptabel (laurmaedjes Einwand zu #8943)?

---

## Benchmarking-Infrastruktur

**Was:** Ein reproduzierbares Benchmark-Set mit Zeit und Peak-Speicher, lokal per Befehl und in CI
pro PR, mit Vergleich gegen `main`.

```sh
cargo bench-docs --compare main     # Name offen
```

**Upstream-Stand:**
- typst/typst#680 (offen seit 2023). laurmaedje: iai statt criterion, weil „with the latter the
  benchmarks just fluctuated too much to be useful at all“, und iai laufe auf seinem ARM-Mac nicht.
- PR #3569 (2024): „Remove unmaintained benchmarks“. PR #4754 (iai-callgrind über die Test-Suite)
  geschlossen. laurmaedje: „we should indeed separate tests and benchmarks“, offen für Teile von
  `typst-tests` als Bibliothek oder über `typst-kit`. Fragen aus dem Review: Wie werden
  Regressionen erkannt? Welches Subset lokal? Auch `watch` benchmarken?
- Upstream misst ad hoc mit `time` und `--timings` (Beispiel #6981).

**Ist-Zustand im Code:**
- Keine Benchmarks im Workspace (kein `[[bench]]`, keine criterion/iai-Dependency).
  `.github/workflows/ci.yml` hat nur Tests, Clippy, Docs, Fuzz-Build, Miri.
- `--timings` erzeugt Chrome-Trace-JSON (`crates/typst-cli/src/args.rs:470`,
  `crates/typst-timing/src/lib.rs:101` `export_json`). Für große Dokumente unbrauchbar groß (#8611:
  13,8 GB JSON).
- Test-World und Runner: `tests/src/world.rs`, `tests/src/run.rs`. 225 Dateien in `tests/suite`,
  aber kleine Dokumente.
- Größtes reales Dokument im Repo: die Typst-Doku selbst (`docs/main.typ`, `cargo docit compile
  --format pdf`).

**Plan:**
1. Neue Workspace-Crate `tests/bench` (bin), nutzt `typst-kit` für Fonts/Dateien wie die CLI.
2. Korpus in `tests/bench/corpus/`:
   - real: Doku als PDF und als Bundle, die zwei größten Test-Dateien,
   - synthetisch per Generator (deterministisch, Größe als Parameter): Tabelle mit 100k Zeilen
     (wie #8077), Glossar mit 1 Mio. Introspections (#8611), pathologischer Absatz (#9076), 50
     große Fotos (#8984), 300 Seiten Fließtext.
3. Szenarien: Kaltstart-Compile, inkrementeller Edit (Quelle in der Bench-World ändern, neu
   kompilieren, wie `watch` mit `comemo::evict(10)`), Export getrennt von Layout.
4. Metriken: Wall-Time (Median aus N Läufen, Spannweite mit ausgeben), Peak-Heap über einen
   eigenen `GlobalAlloc`-Wrapper in der Bench-Binary, Anzahl Iterationen. Optional
   Instruktionszahlen mit iai-callgrind/valgrind nur in Linux-CI, weil stabiler als Wall-Time.
5. CI: Job auf PRs, der `main` und PR-Head auf demselben Runner misst und eine Tabelle
   kommentiert. Schwelle für „Regression“ erst nach einigen Wochen Rauschmessung festlegen.
6. Ergebnisse als JSON ablegen (Commit, Szenario, Metriken), damit Trends über Zeit sichtbar
   werden.

**Aufwand:** M. Harness und Korpus M, verlässliche CI-Messung (Rauschen auf Shared Runnern) ist
der schwierige Teil.

**Fork-Risiko:** Sehr niedrig. Nur neue Dateien unter `tests/bench`, ein Eintrag in
`Cargo.toml` `members` und ein CI-Job. Upstream baut nichts.

**Offene Fragen**
- Shared GitHub-Runner sind laut. Eigener Runner (Self-hosted) oder nur Instruktionszahlen in CI?
- Soll der Generator-Korpus auch als Regressionstest für Konvergenz-Warnungen dienen?

**Parallel `array.map`:** Gemessen (Benchmark-Fall 2d95e2e1e) und langsamer als seriell, weil die
Closures zu klein sind. Zurückgestellt.

---

## Empfohlene Reihenfolge für diesen Bereich

1. **Benchmarking** (M). Voraussetzung für Leitlinie 3 und für alle Perf-Zeilen in
   `ROADMAP.md`. Liefert gleich den #8611-Repro.
2. **Formatter via typstyle** (S). Billig, sofort nützlich. Vor oder zusammen mit `match`
   entscheiden, weil `match` typstyle-core bricht.
3. **Speicher-Hotspots** (L). Messen mit 1., dann Introspection-Deduplizierung und
   Evict-zwischen-Iterationen. #8943 abwarten.
4. **Linter + `typst check`** (M). Eigene Crate, kein Konfliktrisiko.
5. **Fonts nachladen** (M). Sobald klar ist, wer die Registry betreibt.
6. **Doc-Comments, dann Generator** (S, dann L). Hover-Teil früh, Generator nach HTML-Reife.
7. **PDF/X-4** (L). Erst klären, wie validiert wird, und ob krilla den Validator upstream annimmt.
8. **EPUB** (L). Nach HTML-Stabilisierung, Prototyp über `typst_bundle::export` früher möglich.
9. **Warten:** HTML-Export (upstream aktiv, NLnet) und PDF/UA-2 (saecki baut es seit 2026-10).
