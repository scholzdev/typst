# Fork-Roadmap (Draft)

Arbeitstitel für den Fork: **noch offen** (nicht „Typst“, das ist eine Marke der Typst GmbH).
Lizenz bleibt Apache-2.0, `LICENSE` und `NOTICE` bleiben erhalten.

## Leitlinien

1. **Superset, kein Bruch.** Jedes Dokument, das mit Upstream-Typst kompiliert, kompiliert auch hier,
   und zwar gleich. Ausnahme: neue Keywords (siehe `match`). Die führen wir mit Migrationshinweis ein.
2. **Upstream-Sync bleibt billig.** Fork-Code kommt, wo möglich, in eigene Crates oder Module.
   Eingriffe in `typst-syntax` und `typst-eval` bleiben klein und gebündelt. Wir rebasen
   regelmäßig auf `upstream/main`.
3. **Messbar.** Perf-Änderungen kommen nur mit Benchmark (vorher/nachher) rein.

## Drafts zur offiziellen Typst-Roadmap

Jeder offene Punkt von https://typst.app/docs/roadmap/ (ohne Web-App), mit Upstream-Stand,
Code-Stellen, Plan, Aufwand und Fork-Risiko:

| Bereich | Datei | Zuerst | Warten auf upstream |
|---|---|---|---|
| Scripting, Styling | [scripting-styling.md](roadmap/scripting-styling.md) | `log`/`warn`, Type Hints (`x is T`), `revoke`, `unset` | `within`; Custom Types (XL) erst nach upstream-Design |
| Model, Text, Introspection | [model-text-introspection.md](roadmap/model-text-introspection.md) | Numbering `{}`-Syntax, Enum-`resume`, Ruby | Fallback-Warnungen und Synthese nach PR #8172 |
| Math | [math.md](roadmap/math.md) | Big Fractions, Equation-Numbering pro Zeile | Syntax/Präzedenz (Branch `math-syntax`), #7855, #8788 |
| Layout, Visualize | [layout-visualize.md](roadmap/layout-visualize.md) | Pfeile, Endnoten, CMYK-Profil | Balanced Columns schon in upstream `main` (#8207) |
| Export, Tooling, Perf | [export-tooling-perf.md](roadmap/export-tooling-perf.md) | Benchmarks, Formatter (typstyle), Memory | HTML-Export, PDF/UA-2 |

Querschnitt: upstream nimmt keine KI-geschriebenen Beiträge an (`CONTRIBUTING.md`). Was der Fork
baut, bleibt Fork-Code. Deshalb dort warten, wo upstream gerade selbst baut.

---

## 1. `match`-Expression ⭐ (erstes Feature)

Meistgewünschtes Feature upstream (typst/typst#1316, 150+ 👍). Upstream blockt es nicht wegen
des Aufwands, sondern weil es auf den Typsystem-Umbau warten will. Für den Fork ist das kein
Grund. Typst hat schon Patterns, `match` muss sie im Wesentlichen nur verdrahten.

### Syntax

```typ
#let describe(x) = match x {
  0 => "null",
  1 | 2 | 3 => "klein",
  n if n < 0 => "negativ",
  (a, b) => [Paar aus #a und #b],
  (name: n, ..rest) => [Dict mit Name #n],
  "auto" | auto => "automatisch",
  none => "nichts",
  _ => "irgendwas anderes",
}
```

Die Syntax ist Rust-nah. `match` ist eine Expression wie `if`, liefert also einen Wert und joint
Content-Blöcke wie `if`/`for`. Arme werden durch Kommas getrennt, beim letzten Arm ist das Komma
optional.

### Semantik

| Pattern | matcht wenn | bindet |
|---|---|---|
| `_` | immer | nichts |
| `x` (Identifier) | immer | `x` |
| Literal (`1`, `"a"`, `none`, `auto`, `true`, `1.5em`) | `value == literal` | nichts |
| `p1 \| p2` | einer der Alternativen matcht | Alternativen müssen dieselben Namen binden |
| `(p1, p2, ..rest)` | Array mit passender Länge, jedes Element matcht | wie `let` |
| `(key: p, ..rest)` | Dict hat `key` und `p` matcht dessen Wert | wie `let` |
| `p if cond` | Pattern matcht **und** `cond` ist `true` | Bindings sind im Guard sichtbar |

- **Kein Arm matcht:** Ergebnis ist `none`, analog zu `if` ohne `else`. Optional später als Lint:
  Warnung, wenn kein `_`-Arm existiert.
- **Guard liefert kein `bool`:** Fehler wie bei `if`.
- **Scope:** Jeder Arm hat einen eigenen Scope. Bindings leaken nicht.
- **Vergleich mit Variablen:** Ein Identifier bindet *immer*, er vergleicht nie. Vergleiche mit einer
  bestehenden Variable gehen über einen Guard: `v if v == limit => ...`. (Ein Pin-Operator wie `^limit`
  wäre später möglich, ist aber erstmal raus.)

### Implementierung (gegen den echten Code geprüft)

**Lexer** (`crates/typst-syntax/src/lexer.rs`, `fn keyword`): `"match" => SyntaxKind::Match`
ergänzen. Nach `.` werden Identifier nie als Keyword gelext (`ident()` prüft `prev.ends_with('.')`).
`"abc".match(regex)` und `str.match` bleiben also intakt.

**Kinds/AST** (`kind.rs`, `ast.rs`):
- Neue Kinds: `Match` (Keyword), `MatchExpr`, `MatchArm`, `OrPattern`. `=>` gibt es schon als
  `SyntaxKind::Arrow` (Closures). Ein einzelnes `|` ist im Code-Modus heute **kein** Token (nur `||`
  mit Hinweis, `lexer.rs` ~Z. 929). Dafür braucht es einen neuen Token `Pipe`, der nur im Code-Modus
  gelext wird. In Math ist `|` Inhalt und bleibt unverändert.
- `ast::MatchExpr { scrutinee(), arms() }`, `ast::MatchArm { pattern(), guard(), body() }`.
- `ast::Pattern` (`ast.rs`) bekommt die Varianten `Literal(Expr)` und `Or(OrPattern)`.
  `Normal(Expr)` bleibt für Identifier.

**Parser** (`parser.rs`):
- `pattern()` und `pattern_leaf()` kennen heute nur zwei Modi (Binding / Reassignment, Flag
  `reassignment`). Daraus wird ein Enum `PatternMode { Binding, Reassignment, Match }`.
- Im `Match`-Modus lässt `pattern_leaf` atomare Literale zu. `none`, `auto`, `true`, `false` sind
  Keywords und werden heute per `is_keyword()` abgelehnt. Dafür braucht es eine Ausnahme.
- `|` zwischen Patterns erzeugt `OrPattern`. Pro Arm prüfen, ob alle Alternativen dieselben Namen
  binden (hierfür lässt sich das existierende `seen`-Set wiederverwenden).

**Eval** (`crates/typst-eval/src/binding.rs`, `flow.rs`):
- Problem: `destructure_impl` meldet einen Mismatch als **Fehler** (`bail!`) und bindet dabei
  **inkrementell** in den Scope. Ein `match` kann das nicht einfach mit `if let Err(_) = destructure(..)`
  abfangen, wie im Prototyp in #1316. Damit würden echte Fehler verschluckt, und teilweise gebundene
  Variablen blieben im Scope liegen.
- Lösung: Destructuring in zwei Phasen trennen:
  ```rust
  enum MatchOutcome { Matched(Vec<(ast::Expr, Value)>), NoMatch }
  fn match_pattern(vm, pattern, value) -> SourceResult<MatchOutcome>
  ```
  `match_pattern` prüft nur und sammelt Bindings, ohne den Scope anzufassen. `let` ruft es auf und
  macht aus `NoMatch` die bisherigen Fehlermeldungen (`wrong_number_of_elements` usw.), damit sich für
  `let` nichts ändert. `match` springt bei `NoMatch` zum nächsten Arm. Echte Fehler (z. B. bei der
  Auswertung eines Guards) bleiben Fehler.
- `impl Eval for ast::MatchExpr` in `flow.rs`, neben `ast::Conditional`.

**IDE/Highlighting** (`typst-syntax/src/highlight.rs`, `typst-ide`): `match` als Keyword highlighten,
Autocomplete-Snippet `match x { _ => }`.

**Tests**: `tests/suite/scripting/match.typ`, nach dem Vorbild von `if.typ` und
`destructuring.typ` im selben Ordner. Abdecken: Literale, Or, Guards, Array/Dict, Spread, kein Match → `none`,
Scope-Leak, Guard-Typfehler, `str.match` funktioniert weiterhin, `let`-Fehlermeldungen unverändert.

### Breaking Change: `match` als Identifier

`let match = ...` und `#match` als Funktionsname brechen. Upstream hatte im ganzen Test-Suite genau
einen solchen Fall (laut #1316). Maßnahmen:
- Der Parser erkennt `let match =`/`match(`-Aufrufe und gibt einen Hinweis „`match` ist ein Keyword,
  umbenennen“.
- Vor dem Merge das Typst-Universe-Paket-Repo nach `match` als Identifier grepen und die Treffer
  zählen.

### Phase 2 (später)

- **Typ-Patterns:** `x is int => ...`, `s is str | c is content => ...`. In Parametern deklariert
  `x: int` in der Edition `fork` den Typ, Defaults stehen hinter `=`; die Edition `typst` behält
  `(x: int)` als „Named mit Default `int`“. Details und Abgleich mit upstreams geplanter
  Typ-Vereinheitlichung: [roadmap/scripting-styling.md](roadmap/scripting-styling.md).
- **Content-Patterns, das eigentliche Alleinstellungsmerkmal:** Matchen auf Element-Funktionen.
  ```typ
  #match it {
    heading(level: 1, body: b) => ...,
    heading(level: l) if l > 2 => ...,
    list.item(body: b) => ...,
    _ => it,
  }
  ```
  Damit werden viele Show-Rule-Konstrukte und `it.func() == heading`-Ketten deutlich lesbarer.
- **Ranges** als Pattern: `1..=3 => ...`.

---

## 2. Scripting-Ergänzungen (klein, hoher Nutzen)

| Feature | Upstream | Notiz |
|---|---|---|
| `log(..values)` / `warn(msg)` | #1669, #1322 | Ausgabe als Diagnostic mit Span. Nicht memoisiert ausgeben (sonst erscheint die Ausgabe bei Cache-Hits nicht). |
| `path.exists()` | #2025 | Muss als Abhängigkeit in comemo getrackt werden (Datei taucht auf/verschwindet → Neuberechnung). |
| Pflicht-Named-Params | #8595 | Etwa `(x, title!: none)` oder `(x, title:)`. Syntax noch offen. |
| Ziffern-Gruppierung `1_000_000` | #5592 | Nur Lexer. |
| Doc-Comments `///` | #2375 | Für Tooltips in der IDE und für Paket-Doku. |
| Datetime-Parsing aus Strings | #4107 | `datetime("2026-12-04")`. |

## 3. Performance („das schnellste Typst“)

| Thema | Upstream | Erwarteter Effekt |
|---|---|---|
| `watch`: nur geänderte Dateien neu laden | #9013 | Edits mit großen Assets: ~230 ms → ~3 ms |
| JPEG/PNG lazy dekodieren, Header-Validierung | #8984 | RAM bei großen Fotos: ~300 MB → ~40 MB |
| Span-Mapping in O(n+m) | #9076 | Pathologische Absätze linear statt quadratisch |
| Memoization gezielt aus (`#[memo: false]` o. ä.) | #6508 | Weniger RAM bei Einmal-Funktionen |
| Parallele Evaluation / `array.map` | #8627, #7522 | Mehrkern-Nutzung bei großen Dokumenten |
| Draft-Modus (Bilder als Platzhalter) | #9045 | Schnelle Previews |

Für jede Zeile gilt: erst einen Benchmark in `tests/` bzw. ein Bench-Dokument anlegen, dann ändern.

## 4. Export

- **DOCX-Export.** Größte Alltagslücke (Unis, Firmen). Aufbauen auf dem HTML-/Tag-Pfad, eigene
  Crate `*-docx`. Großes Vorhaben, aber der stärkste Grund, den Fork zu benutzen.
- **Markdown-Export** auf Basis von `typst-html`.

## 5. Daten (Option: Integration mit priel)

- `#let t = query("sales.csv | filter amount > 100 | group by region")` mit priel als Engine.
  Ergebnis: Tabelle als Array von Dicts → direkt in `table()`.
- Native Datenquellen: Parquet, SQLite (`sqlite("db.sqlite", "select ...")`).
- Umsetzung als eigene Crate hinter einem Cargo-Feature, damit der Upstream-Sync unberührt bleibt.

## 6. Tooling

- `check`-Subcommand: kompilieren ohne Export, nur Diagnostics (#3792).
- Formatter integriert (typstyle, `fmt`-Subcommand) (#1772).
- Packages aus Git-Repos (#4040), konfigurierbare Registry (#7602).
- Visueller Debug-Modus: Box-Grenzen, Overflow-Markierung (#5226, #5759).
- CLI: Output-Verzeichnis (#7993), mehrere Dateien watchen (#5190), Batch-Compile (#7329).

---

## Reihenfolge (Vorschlag)

1. Fork-Name, Binary umbenennen, CI auf eigenem Repo.
2. **`match` MVP** (Abschnitt 1 ohne Phase 2).
3. `log`/`warn`, `path.exists()`, `1_000_000`.
4. Watch-Fix (#9013) und Lazy-Images (#8984), also die Perf-Basics.
5. `match` Phase 2 (Typ- und Content-Patterns).
6. Danach entscheiden: DOCX oder Daten/priel als große Säule.

## Zeitplan (gemessen, Stand 2026-12-04)

Paket 1 (Scripting) gemessen, Wandzeit vom Start der Implementierung bis zum grünen Test-Lauf:

| Feature | Größe | alte Schätzung | gemessen |
|---|---|---|---|
| `match` MVP | M | ½–1 Tag | ~30 min |
| Type Hints (`x is T`, `is`, `\|`) | L | 1–2 Tage | ~37 min |
| `log`/`warn` + `--logs` | S | ein paar Stunden | ~16 min |

Neue Faustregel, inklusive eigenem Review und Verifikation (+5–10 min pro Feature):

| Größe | Dauer |
|---|---|
| S | 15–25 min |
| M | 30–50 min |
| L | 45–90 min |
| XL | 2–4 h, plus Design-Runden mit dir |

Grenzen der Regel: Bei XL-Features (Custom Types, DOCX-Export) und bei Features mit offenen
Designfragen bestimmt die Entscheidungszeit die Dauer, nicht das Coden. Perf-Arbeit braucht
zusätzlich Benchmark-Läufe.

## Offene Fragen

- Fork-Name?
- Kein Match → `none` oder Fehler? (Draft: `none`, wie `if`.)
- Or-Patterns mit `|` oder `or`? Typst nutzt für Logik `or` als Keyword. `|` ist kürzer, aber in
  Typst sonst kein Operator. (Draft: `|`.)
- Arm-Trenner: `=>` (Rust) oder `:` (wie Dicts)? `:` kollidiert mit Named-Patterns `(key: p)`.
  (Draft: `=>`.)
