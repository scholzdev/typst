# Roadmap-Bereich: Scripting und Styling (Draft)

Entwürfe für die offenen Scripting- und Styling-Punkte der offiziellen Roadmap
(https://typst.app/docs/roadmap/). Stand der Recherche: 2026-12-04. Der Fork steht auf `upstream/main`
(`695ff9bbe`), 0 Commits dahinter. Alle Datei:Zeile-Angaben beziehen sich auf diesen Stand.

Offene Punkte laut Roadmap:

- Scripting: Custom types (that work with set and show rules), Type hints, Function for debug logging,
  Function hoisting (if feasible)
- Styling: Support for revoking style rules, Ancestry selectors (e.g., `within`)

Die Reihenfolge der Abschnitte folgt den Abhängigkeiten: Type Hints zuerst, weil Custom Types ihre
Felder damit typisieren.

---

## 0. Vorab: Upstream plant den Typsystem-Umbau

Das bestimmt die beiden großen Punkte (Custom Types, Type Hints) und indirekt `match`.

- Laurenz' Design-Post „Types and Context“ (https://laurmaedje.github.io/posts/types-and-context/,
  2023, laut Laurenz „a bit dated“) skizziert: Elemente werden **Typen**. Eine Typdefinition hat Felder
  (mit Default = settable), gescopte Bindings (Methoden) und eine Default-Show-Regel. Set- und
  Show-Regeln funktionieren dann für jeden Typ. Integer bleiben bis zur Show-Regel Werte, damit z. B.
  ein Dezimaltrenner per Set-Regel möglich wird.
- typst/typst#317 (Laurenz, 2024-07): Mit Custom Elements als Typen sollen Selektoren zu
  **Typ-Patterns** werden, erweiterbar auf Dict-„Shapes“.
- typst/typst#7827 (Laurenz, 2026-02): Wenn Werte und Content vereinigt sind, sollen Selektoren und
  Typ-Patterns vereinigt werden. Alternation „more likely to be `a | b`“, als Ausdruck, also auch
  `show heading | title: ..` und `query(strong | emph)`.
- typst/typst#7391 (Laurenz, 2025-11): `selector.matches` könnte nach der Vereinigung ein
  **`is`-Operator** werden, eventuell ohne `before`/`after`.
- typst/typst#7390 (Laurenz, 2025-11): Diverse Inkonsistenzen „will be fixed with the unification of
  types and elements“.
- typst/typst#147 (@isuffix, 2026-10-01): Entwicklung soll „after the next release“ starten, Abschluss
  vielleicht in zwei bis drei Versionen. Zu verzahnt für externe Beiträge, erfordert das Umschreiben
  großer Teile von Compiler und Sprache. Laurenz (2025-10): „I would not take a PR for this“.
- typst/typst#1316 (`match`) wartet upstream genau auf diesen Umbau (siehe `ROADMAP.md` §1).

**Konsequenz für den Fork.** Wir bauen vor upstream, aber mit upstreams Vokabular: `is` als Typtest,
`|` als Alternation, Selektoren als Patterns, Typen als Elemente. Die Interna (Trägerelement,
`Pattern`-Typ) kommen in eigene Module. Wenn upstream liefert, tauschen wir die Interna gegen upstreams
Umsetzung und halten die Oberfläche, wo sie übereinstimmt. Wo upstreams Syntax abweicht, gibt es eine
Übergangsphase mit beiden Schreibweisen. Wichtig: upstreams Design ist laut Laurenz „not fully
finalized“. Jede Syntaxwahl hier ist eine Wette.

---

## 1. Type Hints ⭐

**Was:** Laufzeitgeprüfte Typangaben für Parameter, `let`-Bindings und Typfelder, plus ein
`is`-Operator für Typtests. Dazu `|` für Alternativen.

```typ
#let badge(body is content, color is color | none: none, size is length: 8pt) = {
  box(fill: color, text(size: size, body))
}

#badge[Neu]                  // ok
#badge("Neu", size: 2)       // Fehler: expected length, found integer
#let n is int = 5
#let align-of(x is "left" | "right") = ...   // Literal-Alternativen wie bei nativen Funktionen

#if value is str [String] else if value is heading.where(level: 1) [H1]
```

**Upstream-Stand:**
- typst/typst#317 „Type annotations“ (offen seit 2023-03). Laurenz: „They would be runtime type
  assertions.“ Es gibt keine Typinferenz und keine Trennung zwischen Compile- und Laufzeit. Später der
  Verweis auf Typ-Patterns (siehe §0).
- Keine PRs zu Type Hints (Suche nach „type annotation“, „type hint“ in PR-Titeln: nichts).
- Zwischenlösung der Community: Tinymist wertet Doc-Comment-Typen aus („mostly for docs“, #317).
- Laut Community-Call-Notiz (zitiert in #317, 2025-05) sind Custom Types hohe Priorität. Type Hints
  hängen daran.
- Gerade in Arbeit: nein. Kommt upstream erst mit dem Typsystem-Umbau.

**Ist-Zustand im Code:**
- Parameter-Parsing: `params()` `crates/typst-syntax/src/parser.rs:1249`, `param()` `:1276`. Ein
  benannter Parameter ist `pattern` + `:` + Default-Ausdruck (`:1295`ff.). **`(x: int)` bedeutet heute
  schon etwas**, nämlich „benannter Parameter `x` mit Default `int`“. Python/TS-Syntax `x: T` ist damit
  belegt.
- `let`: `let_binding()` `parser.rs:770`, AST `LetBindingKind` `crates/typst-syntax/src/ast.rs:2394`,
  Eval `crates/typst-eval/src/binding.rs:9`.
- Closures: Defaults werden bei der Definition ausgewertet, `impl Eval for ast::Closure`
  `crates/typst-eval/src/call.rs:603`. Parameter werden in `eval_closure` `call.rs:642` gebunden, die
  Schleife steht bei `:694`. Dort gäbe es heute keine Prüfung, `args.expect::<Value>` nimmt alles.
- Struct `Closure` `crates/typst-library/src/foundations/func.rs:795`, Parameter-Infos für IDE/Doku
  `ClosureParamInfo` `func.rs:862` (Pos/Sink/Named, ohne Typ).
- Native Signaturen beschreiben ihre Eingaben mit `CastInfo` (`foundations/cast.rs:297`: `Any`,
  `Value(v, doc)`, `Type(t)`, `Union`). `CastInfo::error` (`cast.rs:311`) erzeugt die bekannten Meldungen
  „expected X, found Y“.
- Die impliziten Umwandlungen nativer Parameter stehen in den `primitive!`-Casts
  `foundations/value.rs:617–661`: `float` ← `int`, `relative` ← `length`/`ratio`, `str` ← `symbol`,
  `content` ← `none`/`symbol`/`str`, `function` ← `type`/`symbol`.
- Binäroperatoren: `ast::BinOp` `ast.rs:1965`, Präzedenz `ast.rs:2033` (Vergleiche und `in` = 4,
  `+`/`-` = 5). `not in` wird in `parser.rs:630` zusammengesetzt. Ein einzelnes `|` ist im Code-Modus
  kein Token (`lexer.rs:930` behandelt nur `||` mit Hinweis).
- Keywords: `keyword()` `crates/typst-syntax/src/lexer.rs:1093`. `is` ist frei.

### Syntax: zwei Alternativen

**A) Doppelpunkt mit Gleichheitszeichen** (Python/TypeScript): `(x: int, size: length = 8pt)`.
Bekannt aus anderen Sprachen, aber kollidiert frontal mit `(x: default)`. Ginge nur, wenn
`name: Ausdruck` ohne `=` seine heutige Bedeutung verliert. Das bricht jede Closure mit benannten
Parametern, also praktisch jedes Paket. Verstößt gegen Leitlinie 1.

**B) `is` als Hint-Keyword** (gewählt): `(x is int, size is length: 8pt, ..rest is content)`,
`let n is int = 5`.

> **Abgelöst durch Editionen.** Inzwischen gilt A in der Edition `fork`: `(x: int, size: length = 8pt,
> ..rest: content)`, `let n: int = 5`. Die Edition `typst` behält upstreams `x: d` (benannt mit Default);
> Paketdateien nutzen sie automatisch, sonst entscheidet `// @edition typst|fork` in der ersten Zeile.
> `x is T` als Parameter gibt es in keiner Edition mehr; `is` bleibt Typtest und Pattern.

Begründung für B:
1. Kein Konflikt mit bestehender Syntax. `x is T` ist heute ein Syntaxfehler, wird also nicht umgedeutet.
2. Dasselbe Wort ist der Typtest-Ausdruck (`v is T`) und das Typ-Pattern in `match` (`n is int => ..`).
   Ein Konzept, eine Schreibweise. `ROADMAP.md` §1 Phase 2 sah `x: int` als Typ-Pattern vor. Das
   kollidiert in Klammern mit Dict-Patterns `(key: p)` und wird hiermit durch `x is int` ersetzt.
3. Upstream deutet selbst `is` als Operator für Pattern-Tests an (#7391).

Kosten: `is` wird Keyword. `let is = ..` und Parameter namens `is` brechen. Behandlung wie bei `match`
(`ROADMAP.md` §1 „Breaking Change“): Parser-Hinweis und vorab das Universe-Repo nach `is` als
Identifier grepen.

### Was hinter `is` stehen darf (Pattern-Ausdruck)

Rechts von `is` steht ein normaler Code-Ausdruck. Er wird **einmal bei der Definition** ausgewertet
(wie Defaults heute) und in einen `Pattern`-Wert umgewandelt:

| Wert | Bedeutung | Beispiel |
|---|---|---|
| Typ (nativ oder custom) | Wert hat diesen Typ | `int`, `str`, `point` |
| Element-Funktion | Content dieses Elements | `heading` |
| Selektor (nur matchbare Arten) | `Selector::matches` | `heading.where(level: 1)`, `<label>` |
| sonstiger Wert | Gleichheit mit diesem Literal | `none`, `auto`, `"left"`, `0` |
| `a \| b` | eine Alternative passt | `int \| none` |

- Strings sind **immer Literale**, keine Text-Selektoren. Text-Selektoren nur explizit per
  `selector("..")`.
- Nicht matchbar sind `before`, `after`, Regex und `within`, weil sie Dokumentkontext brauchen. Sie
  ergeben einen Fehler bei der Definition. Das entspricht Laurenz' Vorbehalt in #7391.
- `|` ist ein neuer Binäroperator, Präzedenz 5 (bindet stärker als `is` mit 4). Sind alle Operanden in
  Selektoren wandelbar (Element-Funktionen, Selektoren, Labels), ist das Ergebnis ein
  `Selector::Or`. Sonst ist es ein `Pattern::Union`. Damit funktioniert nebenbei
  `show heading | title: ..` aus typst/typst#7827.

### Semantik

| Stelle | Syntax | geprüft wird | bei Fehler |
|---|---|---|---|
| positionaler Parameter | `x is T` | Argument beim Aufruf | Fehler am Argument-Span |
| benannter Parameter | `x is T: d` | `d` bei der Definition, Argument beim Aufruf | Fehler an `d` bzw. Argument |
| Sink | `..xs is T` | jedes positionale **und** benannte Element | Fehler am Element |
| `let` | `let x is T = v` | `v` | Fehler an `v` |
| Typfeld (§2) | wie Parameter | Konstruktor **und** `set`-Regel | Fehler am Argument |
| Ausdruck | `v is T` | liefert `bool` | nie (Pattern-Fehler nur bei ungültigem `T`) |
| `match`-Arm | `n is T => ..` | wie Ausdruck | Arm passt nicht |

Zwei bewusst unterschiedliche Regeln:

- **Hints verhalten sich wie native Signaturen.** Akzeptiert wird, was ein nativer Parameter dieses
  Typs akzeptieren würde, und zwar mit genau den Umwandlungen aus `primitive!` (`value.rs:617–661`).
  `size is float: 1` liefert also `1.0`, `body is content` nimmt `"abc"` und bekommt Content. Grund:
  Eine Closure soll sich von außen nicht anders anfühlen als eine eingebaute Funktion. Die
  Fehlermeldung kommt aus `CastInfo::error` und ist damit identisch mit nativen Meldungen.
  Nicht-primitive native Typen (`stroke`, `alignment`, ...) prüfen streng auf den Typ. Die Dict-zu-Stroke-
  Umwandlung nativer Parameter ist nicht generisch abrufbar.
- **`is` als Ausdruck und Match-Pattern prüft exakt** (`5 is float` ist `false`). Ein Operator, der
  umwandelt, wäre überraschend.

Weitere Regeln:
- Kein Hint = `any`. Alles bleibt optional (graduelles Typing).
- Keine statische Prüfung. Eine Funktion, die nie aufgerufen wird, wird nie geprüft. So hat es Laurenz
  in #317 beschrieben.
- Performance: Die Prüfung läuft in `eval_closure`, also innerhalb der Memoization. Cache-Treffer prüfen
  nicht erneut. Patterns sind Teil von `Closure` und damit im Hash.
- Rückgabetypen sind nicht im MVP (siehe Offene Fragen).

### Implementierung

**typst-syntax**
- `lexer.rs:1093`: `"is" => SyntaxKind::Is`. Nach `.` bleibt `is` ein Identifier (`ident()`
  `lexer.rs:949`). Neuer Token `Pipe` für `|` nur im Code-Modus. Derselbe Token, den `match` für
  Or-Patterns braucht (`ROADMAP.md` §1), wird also nur einmal gebaut.
- `kind.rs`: `Is`, `Pipe`, Knoten `TypeHint` (`is` + Ausdruck).
- `ast.rs`: `BinOp::Is` (Präzedenz 4, wie `in`) und `BinOp::Union` (5, links-assoziativ) bei `:1965`
  und `:2033`. `ast::Param` (`:2244`) und `LetBinding` bekommen `hint() -> Option<Expr>`.
- `parser.rs`: In `param()` (`:1276`) nach dem Pattern optional `is` + `code_expr_prec` bis vor `:`,
  `,`, `)`. Im MVP nur hinter einfachen Identifiern, nicht hinter Destructuring-Patterns. In
  `let_binding()` (`:770`) dasselbe nach dem Identifier, vor `=`. In `code_expr_prec` (`:587`) `is` und
  `|` als Binäroperatoren.
- `highlight.rs`: `is` als Keyword.

**typst-library** (neues Modul `foundations/pattern.rs`, Fork-eigen)
- `#[ty] pub enum Pattern { Type(Type), Selector(Selector), Value(Value), Union(EcoVec<Pattern>) }` mit
  - `fn from_value(Value) -> StrResult<Pattern>` (Tabelle oben, inklusive Ablehnung nicht matchbarer
    Selektoren),
  - `fn test(&self, &Value, Option<StyleChain>) -> bool` (exakt, für `is`),
  - `fn cast(&self, Value) -> HintedStrResult<Value>` (Signatur-Semantik, für Hints),
  - `fn to_cast_info(&self) -> CastInfo` (Fehlermeldungen und IDE).
- `cast()` für primitive Typen: eine handgeschriebene Tabelle `Type -> fn(Value) -> HintedStrResult<Value>`
  über die Typen aus `value.rs:617–661`, jeweils `T::from_value(v).map(IntoValue::into_value)`. Ein Test
  stellt sicher, dass jede `primitive!`-Zeile in der Tabelle steht (sonst driftet sie bei Upstream-Merges).
- `foundations/ops.rs`: `union(lhs, rhs)` für `|`.
- `ClosureParamInfo` (`func.rs:862`) bekommt `hint: Option<Pattern>`, damit `typst-ide` und Doku die
  Typen anzeigen können.

**typst-eval**
- `ops.rs`: `BinOp::Is` → `Pattern::from_value(rhs)?.test(&lhs, vm.context.styles().ok())`.
  `BinOp::Union` → `ops::union`.
- `call.rs:603` (`impl Eval for ast::Closure`): Hints neben den Defaults auswerten, in
  `Closure { hints: Vec<Option<Pattern>> }` ablegen, Defaults sofort gegen ihren Hint prüfen.
- `call.rs:694`ff. (`eval_closure`): Nach `args.expect`/`args.named` den Wert durch `hint.cast(..)`
  schicken und mit dem Span des Arguments melden. Beim Sink jedes Element prüfen.
- `binding.rs:9`: `let x is T = v` prüfen und umwandeln.
- Die `match`-Implementierung aus `ROADMAP.md` §1 bekommt eine Pattern-Variante `Typed(pattern, hint)`.
  `match_pattern` liefert `NoMatch`, wenn `Pattern::test` fehlschlägt.

**Tests:** `tests/suite/scripting/type-hints.typ` (neu), Vorbild `params.typ` und `closure.typ` im selben
Ordner. Abdecken: jede Zeile der Semantik-Tabelle, Default-Prüfung bei Definition, Sink, `primitive!`-
Umwandlungen (`float` ← `int`, `content` ← `str`), Literal-Unions (`"left" | "right"`), Element- und
Selektor-Hints, Fehler bei `before`/`regex` hinter `is`, `is` exakt vs. Hint umwandelnd, `is` als
Identifier mit Hinweis, `show heading | title`, unveränderte Fehlermeldungen ohne Hints. Dazu
`tests/suite/foundations/pattern.typ` für `repr`/Gleichheit von Patterns.

**Aufwand:** L. Syntax plus neuer Wertetyp plus Eingriff in den heißesten Eval-Pfad (Closure-Aufruf),
dazu die Cast-Tabelle und IDE-Anbindung. Reine Parameter-Hints ohne `|`/Selektoren wären M.

**Fork-Risiko:** Mittel. Die Änderungen in `parser.rs`, `ast.rs`, `call.rs` sind klein, liegen aber in
Dateien, die upstream regelmäßig anfasst. Der Großteil steckt in `pattern.rs`. Upstream baut Type Hints
erst mit dem Typsystem-Umbau (§0), also nicht in den nächsten Monaten. Wenn upstream dann eine andere
Hint-Syntax wählt, müssen wir migrieren. Das Risiko ist kleiner als bei Custom Types, weil unsere Syntax
heute nichts Bestehendes belegt.

**Offene Fragen**
- Rückgabetypen: `let f(x) -> str = ..` braucht einen Token `->` im Code-Modus (heute nur Math-Shorthand).
  Alternative `let f(x) is str = ..` liest sich schlecht. Draft: Phase 2 mit `->`.
- Strukturierte Patterns: `array(of: int)`, Dict-Shapes `(x: int, y: int)` (Laurenz' „dictionary shapes“).
  Draft: Phase 2, Syntax offen.
- Soll `is` auch als `is not` kommen (`x is not none`)? Draft: ja, analog zu `not in` (`parser.rs:630`).
- Hints auf Destructuring-Patterns `let (a is int, b) = ..`? Draft: später.
- Sollen Hints auch `CastInfo`-Umwandlungen nicht-primitiver Typen können (Dict → `stroke`)? Dafür
  bräuchte jeder native Typ einen dynamischen Cast-Eintrag. Draft: nein.

---

## 2. Custom Types (mit Set- und Show-Regeln) ⭐⭐

**Was:** Eigene Typen mit Feldern, Methoden und einer Default-Darstellung. Instanzen sind Elemente:
Set-Regeln setzen Felder, Show-Regeln stylen sie, `query`/`counter`/Labels funktionieren.

```typ
#let type callout(
  body is content,
  kind is "info" | "warning": "info",
  fill is color: luma(240),
) = {
  let icon(it) = if it.kind == "warning" [⚠] else [ℹ]
  show: it => block(fill: it.fill, inset: 8pt)[#icon(it) #it.body]
}

#set callout(fill: yellow.lighten(60%))
#show callout.where(kind: "warning"): set text(red)

#callout[Hinweis]
#callout(kind: "warning")[Achtung]

#context query(callout).len()          // 2
#type(callout[x]) == callout           // true
```

Ein klassischer Datentyp ohne Show-Regel:

```typ
#let type point(x is int | float, y is int | float) = {
  let zero = point(0, 0)
  let add(a, b) = point(a.x + b.x, a.y + b.y)
}

#let a = point(1, 2)
#a.add(point.zero)                     // point(x: 1, y: 2)
#repr(a)                               // point(x: 1, y: 2)
```

**Upstream-Stand:**
- typst/typst#147 „Support for user-defined elements/types“ (offen seit 2023-03, meistdiskutiert in
  diesem Bereich). Laurenz 2023: „We plan to add support for user-defined element functions“. Verlauf:
  zuerst Styling-Umbau (2023-12), „Active work on this hasn't started yet“ (2024-10), „increasing
  priority“, aber kein PR erwünscht (2025-10). @isuffix 2026-10-01: Start nach dem nächsten Release.
- typst/typst#7871 „Lack of user-defined types with mutable state like `array`“ (2026-02, ohne
  Maintainer-Antwort) und typst/typst#8585 (`quantity`-Typ, eigene Postfix-Konstruktoren) zeigen
  weitere Nachfrage.
- Design-Grundlage: „Types and Context“ (siehe §0). Dort Syntax `#type point { field x  field y ... }`.
- Prior Art in Userland: Paket `@preview/elembic` (PgBiel, aktuell 1.1.1, „Framework for custom elements
  and types in Typst“). Es simuliert Elemente mit State und Show-Regeln. Gute Quelle für Edge Cases
  (Felder-Validierung, Set-Regeln) und eine Migrationszielgruppe.
- Keine PRs (Suche „custom element“, „user-defined element“: nur #6676, das betrifft HTML-Tags).
- Gerade in Arbeit: offiziell bald, Start „after the next release“.

**Ist-Zustand im Code:**
- Alle Elemente sind statisch. `Element` ist `Static<ContentVtable>` (`foundations/content/element.rs:21`),
  Gleichheit und Hash per Zeiger (`crates/typst-utils/src/static.rs:26`). Die Vtable
  (`foundations/content/vtable.rs:81`) enthält nur `fn`-Zeiger ohne Kontext (`construct`, `set`,
  `field_id`, ...). Eine Vtable pro Laufzeit-Definition ginge nur mit `Box::leak`.
- Typen ebenso: `Type(Static<NativeTypeData>)` (`foundations/ty.rs:66`), `Copy`, Daten in
  `NativeTypeData` (`ty.rs:215`).
- Set-Regel-Eval verlangt eine Element-Funktion: `rules.rs:20–30` („only element functions can be used
  in set rules“, das ist die Fehlermeldung aus #147).
- Properties sind `(Element, u8 Feld-ID, Block)` (`styles.rs:326`ff.), Lookup über
  `StyleChain::properties` (`styles.rs:701`). `StyleChain::get_all_ref` iteriert alle Werte eines Felds.
  Präzedenz dafür: Interactive Forms nutzen das in `model/form.rs:314`.
- Selektoren: `Selector::Elem(Element, Option<SmallVec<[(u8, Value); 1]>>)` (`selector.rs:81`),
  Matching per Feld-ID (`selector.rs:132`ff.). Cast aus `Func` nur für Element-Funktionen
  (`selector.rs`, `cast! { type Selector, .. }`).
- Native Show-Regeln: `NativeRuleMap` (`styles.rs:1027`). `ContextElem` (`foundations/context.rs:65`)
  ist ein natives Element, das eine Nutzer-Closure trägt und per `CONTEXT_RULE` (`context.rs:78`,
  registriert in `styles.rs:1055`) aufruft. **Das ist die Vorlage für ein Trägerelement.**
- Feldzugriff auf Content: `Content::get` / `get_by_name` / `field` / `fields`
  (`content/mod.rs:174/199/218/581`). `Content::func` (`:530`) liefert das `Element`.
- Methodenaufruf auf Content sucht im Element-Scope: `call.rs:255`.
- Get-Regel (`context text.fill`): `code.rs:376–385`, nur für Element-Funktionen.
- `type(x)`: `Value::ty` (`value.rs:116`), Content ist immer `content` (`value.rs:139`).
- Synthese vor dem Matching (damit `.where` gesetzte Felder sieht): `verdict` in
  `crates/typst-realize/src/lib.rs:437`ff., Pre-Synthesis bei `:446`.

### Syntax: zwei Alternativen

**A) Typ-Block nach Laurenz' Skizze:**
```typ
#type point {
  field x
  field y = 0
  let add(a, b) = ..
  show: it => ..
}
```
Pro: nah an upstreams (veralteter) Skizze. Contra: `type` ist heute eine Funktion. `#type point {` müsste
im Markup per Lookahead über einen Moduswechsel erkannt werden (nach `#type` endet der eingebettete
Ausdruck heute, ` point {` ist Markup-Text). Dazu ein zweites kontextuelles Keyword `field` und eine
zweite Feld-Grammatik neben den Parametern.

**B) `let type` mit Parameterliste** (gewählt):
```typ
#let type point(x is int, y is int: 0) = { /* Methoden, Konstanten, Default-Show */ }
#let type marker(label is str)          // ohne Rumpf
```

Begründung für B:
1. **Rückwärtskompatibel ohne Lookahead-Tricks.** Nach `let` steht der Parser schon im Statement-Modus.
   `let type ident` ist heute ein Syntaxfehler (`let_binding`, `parser.rs:770`: nach dem Identifier
   kommt `(` oder `=`). `let type = ..` und `let type(x) = ..` behalten ihre Bedeutung. `type` wird
   kein Keyword, `type(x)` bleibt gültig.
2. **Die Feldliste ist eine Parameterliste.** Positionale Parameter = Pflichtfelder, benannte =
   optionale und settable Felder mit Default. Das ist genau Laurenz' Regel („Fields without default
   value would be required ... and couldn't be used with set rules“). Type Hints (§1), Defaults,
   Fehlermeldungen und IDE-Signaturhilfe gibt es geschenkt.
3. Konstruktor-Signatur und Definition sind dasselbe. Das spiegelt `let f(x) = ..`.

Contra: weicht von upstreams Skizze ab. Mitigation siehe Fork-Risiko.

### Semantik

| Aspekt | Verhalten |
|---|---|
| Definition | `let type name(felder) = rumpf` bindet `name` an einen Wert vom Typ `type` |
| Felder | positional = Pflicht, nicht settable. Benannt = optional, settable, Default. Sink und Destructuring-Patterns sind verboten |
| Rumpf | Code-Block, eigener Scope, ausgewertet nach Erzeugung des Typs (`name` ist darin sichtbar). `let`-Bindings werden Scope des Typs. Höchstens ein `show: f` = Default-Show-Regel. Andere Ausdrücke mit Ergebnis ≠ `none` sind ein Fehler |
| Konstruktor | `name(..)` wie Funktionsaufruf. Prüft Hints, liefert eine Instanz |
| Instanz | ist Content (ein Element). Darstellbar, query-bar, labelbar, locatable |
| `type(p)` | `name`. `type(name)` ist `type` |
| `repr(p)` | `name(feld: wert, ..)`, nur gesetzte Felder, wie bei nativen Elementen |
| `p == q` | gleicher Typ und gleiche Felder (Content-Gleichheit) |
| `p.feld` | explizit gesetzter Wert. Nicht gesetzte settable Felder: wie bei nativen Elementen nur in Show-Regeln (materialisiert) bzw. per `context`, sonst Fehler |
| `p.fields()` | Dict der Felder |
| `p.func()` | der Konstruktor, also `p.func() == name` |
| Methoden | `p.add(q)` ruft `add` aus dem Typ-Scope mit `p` als erstem Argument. `name.add(p, q)` geht auch |
| Scope | `name.zero` liest Bindings aus dem Rumpf |
| `set name(..)` | nur benannte Felder, Hints werden geprüft. Pflichtfeld → Fehler wie bei nativen Elementen |
| `show name: ..` | wie bei Elementen, inkl. Show-Set und `name.where(feld: wert)` |
| Default-Show | `show: f` im Rumpf. Ohne: Darstellung als `repr`-Text (Laurenz' Vorschlag) |
| Get-Regel | `context name.feld` liefert den per Set-Regel aktiven Wert |
| `+` auf Instanzen | Content-Verkettung wie heute. Kein Operator-Overloading (bewusst raus) |
| Identität | nominal pro Definition: Hash aus Definitionsknoten, eingefangenen Werten und ausgewerteten Defaults/Hints. Zweimal dieselbe Definition auswerten ergibt denselben Typ. Eine Definition in einer Funktion mit anderen Captures ergibt verschiedene Typen |
| Import | Typen sind Werte, `#import "lib.typ": callout` funktioniert. Set/Show über Paketgrenzen hinweg ist der eigentliche Nutzen (#147) |

### Zusammenspiel mit Type Hints und `match`

- Felder sind Parameter, also typisiert über `is` (§1). Set-Regeln prüfen dieselben Hints.
- `p is point` ist `true` für Instanzen. Ein Custom Type ist überall dort ein gültiges Pattern, wo ein
  Typ stehen darf (§1-Tabelle), also auch als Feld-Hint eines anderen Typs:
  `let type line(from is point, to is point)`.
- `match` (`ROADMAP.md` §1 Phase 2) bekommt Konstruktor-Patterns, die für native Elemente und Custom
  Types gleich funktionieren:
  ```typ
  #match shape {
    point(x: 0, y: 0) => "Ursprung",
    point(x: x) if x < 0 => "links",
    l is line => [Linie],
    _ => none,
  }
  ```
  Positionale Feld-Patterns `point(0, y)` matchen in Feldreihenfolge.

### Implementierung: Trägerelement statt Laufzeit-Vtables

Kernentscheidung. Es gibt drei Wege, Laufzeit-Typen in das statische System zu bringen:

1. **Vtables leaken** (`Box::leak` pro Definition, Präzedenz: `PicoStr` interniert per Leak,
   `typst-utils/src/pico.rs:64`). Scheitert an den kontextlosen `fn`-Zeigern der Vtable und leakt bei
   jedem Tastendruck im Typrumpf (Watch/LSP).
2. **`Element`/`Type` auf Enums umbauen** (`Native(Static)` | `Custom(Arc)`). Das wäre sauber, fasst
   aber jeden Selektor, jede Property und jeden Style-Lookup an. Das ist der Umbau, den upstream plant.
3. **Ein natives Trägerelement `CustomElem` für alle Custom Types** (gewählt). Es trägt den Typ und
   die Feldwerte. Selektoren, Properties und Realisierung bleiben unverändert. Das Muster gibt es schon:
   `ContextElem` trägt eine Closure, `html.elem` unterscheidet Instanzen über ein Feld (`tag`).

Nur `Type` muss Laufzeit-Typen kennen, sonst geht `type(p) == point` nicht. Dort wird
`Type(Static<NativeTypeData>)` zu `Type(TypeInner)` mit
`enum TypeInner { Native(Static<NativeTypeData>), Custom(Arc<LazyHash<CustomTypeDef>>) }`.
Damit verliert `Type` sein `Copy`. Grobe Größe des Umbaus: 294 Zeilen in `crates/` nennen `Type`, 77
davon `Type::of::<..>`. Die meisten kompilieren mit `.clone()` weiter. Gleichheit und Hash von
`Custom` laufen über den Inhalt (Hash), nicht über den Zeiger, damit memoisierte Ergebnisse stabil
bleiben.

**typst-syntax**
- `parser.rs:770` `let_binding`: nach `let` ein Identifier mit Text `type`, gefolgt von einem
  Identifier → `params()` (`:1249`), optional `=` und Code-Block. Knoten `SyntaxKind::TypeDef`.
- `ast.rs:2394` `LetBindingKind::Type(TypeDef)`. `TypeDef { name(), params(), body() }`.
- `highlight.rs`: `type` in dieser Position als Keyword färben.

**typst-library** (neues Modul `foundations/custom.rs`, Fork-eigen)
- `CustomTypeDef { name, fields: Vec<FieldDef>, scope: Scope, show: Option<Func>, span }`,
  `FieldDef { name, hint: Option<Pattern>, default: Option<Value>, positional: bool }`.
- Trägerelement:
  ```rust
  #[elem(Locatable, Synthesize, Repr)]
  pub struct CustomElem {
      #[required] #[internal] ty: Type,                 // immer TypeInner::Custom
      #[required] #[internal] values: CustomFields,     // EcoVec<Option<Value>>, Index = Feld
      #[internal] #[ghost] styles: CustomProperty,      // settable, ohne Fold
  }
  pub struct CustomProperty { ty: Type, field: u8, value: Value }
  ```
  (Attribut-Namen nach `#[elem]`-Konvention, beim Umsetzen gegen `typst-macros/src/elem.rs` prüfen.)
- **Set-Regeln ohne Änderung an `styles.rs`:** `set point(color: red)` erzeugt pro Feld ein
  `Property` auf `CustomElem::styles` mit `CustomProperty { ty: point, field, value }`. Lookup:
  `styles.get_all_ref(CustomElem::styles).find(|p| p.ty == ty && p.field == idx)`. Das ist der innerste
  Treffer, genau wie bei nativen Properties. Präzedenz: `form.rs:314`.
- **`Synthesize` für `Packed<CustomElem>`:** füllt nicht gesetzte benannte Felder aus den Styles bzw. dem
  Default. Läuft bei der Preparation und bei der Pre-Synthesis in `verdict` (`realize/src/lib.rs:446`).
  Dadurch sehen `it.fill` in Show-Regeln und `callout.where(fill: ..)` die per Set-Regel gesetzten Werte.
- **Default-Show:** `CUSTOM_RULE: ShowFn<CustomElem>` neben `CONTEXT_RULE` registrieren (`styles.rs:1055`).
  Ruft `def.show` mit der Instanz auf, sonst `TextElem` mit dem `repr`. In `typst-realize` ändert sich
  dafür nichts, die Regel kommt über `engine.library.rules.get` (`realize/src/lib.rs:509`).
- **Selektoren:** In `cast! { type Selector, .. }` (`selector.rs`) einen Arm für `Type` mit
  `TypeInner::Custom`: `Selector::Elem(CustomElem::ELEM, Some([(TY_ID, Value::Type(ty))]))`.
  `ShowableSelector` und `LocatableSelector` erben das. `point.where(..)`: Custom-Felder bekommen
  virtuelle Feld-IDs `BASE + index` (`BASE` = Zahl der statischen `CustomElem`-Felder). Dafür einen
  Sonderfall in `Content::get` / `get_by_name` / `field` / `fields` (`content/mod.rs:174/199/218/581`),
  der bei `CustomElem` in `values` bzw. die Styles schaut. Grenze: rund 250 Felder pro Typ (u8).
- **Konstruktor:** `FuncInner::Custom(Type)` (`func.rs:152`). `params()` liefert die Feldliste als
  `ParamInfo::Closure` (mit Hints, §1), damit IDE und Fehlermeldungen stimmen. `Type::constructor()`
  (`ty.rs:110`) gibt diese Func zurück. `Value::Type` ist schon heute als Callee in Func wandelbar
  (`value.rs:653`ff.: `Type(ty) => ty.constructor()`).
- `Value::ty` (`value.rs:139`): für Content mit `CustomElem` den getragenen Typ liefern.
- `Content::func` (`content/mod.rs:530`) bzw. die Typst-Methode `func`: Konstruktor des Custom Types.
- `Repr` für `CustomElem`: `name(feld: wert, ..)`.

**typst-eval**
- `binding.rs:9`: `LetBindingKind::Type` → Typ bauen (Felder, Hints und Defaults auswerten wie in
  `call.rs:603`), an `name` binden, dann den Rumpf in eigenem Scope mit `name` sichtbar auswerten.
  Bindings sammeln, `show: f` einsammeln statt anwenden.
- `rules.rs:20–30` (`SetRule`): Ziel darf auch ein Custom-`Type` sein. Dann Hints prüfen, Pflichtfelder
  ablehnen, `CustomProperty`-Styles erzeugen.
- `call.rs:255`: Methoden auf `CustomElem`-Content im Scope des Custom Types suchen.
- `code.rs:376–385`: Get-Regel `context point.feld` für `Value::Type` mit `TypeInner::Custom`.
- `match` (sobald vorhanden): Konstruktor-Patterns.

**typst-realize:** keine Änderung nötig. Das ist der Hauptgrund für das Trägerelement.

**typst-ide:** Autocomplete für Felder in `set name(..)` über `FuncInner::Custom::params()`.

**Tests:** `tests/suite/scripting/custom-types.typ` (Definition, Konstruktor, Hints, Pflichtfelder,
`repr`, `==`, `type()`, Methoden, Scope, Rumpf-Fehler, Identität bei zweimaliger Auswertung, Import aus
Modul nach Vorbild `import.typ`/`modules/`), `tests/suite/styling/custom-types.typ` (Set, Show,
Show-Set, `.where` mit gesetztem und default Feld, Default-Show, Get-Regel, verschachtelte Typen,
Set-Regel aus anderem Modul), `tests/suite/introspection/` (query, counter, Label auf Instanz). Zusätzlich
ein Perf-Vergleich: Dokument mit 10 000 Instanzen gegen gleich große Funktion-basierte Variante
(Leitlinie 3), weil jede Instanz locatable ist.

**Aufwand:** XL. `Type` verliert `Copy` (breiter, mechanischer Umbau in upstream-Code), dazu neue
Syntax, Trägerelement, Sonderfälle in Content-Feldzugriff, Selektor-Cast, Set-Eval und Methodenaufruf,
sowie viele Tests. Voraussetzung: Type Hints (§1). Grob 3–5 Wochen konzentrierte Arbeit (Schätzung).

**Fork-Risiko:** **Hoch.** Upstream will genau diese Stelle neu bauen und beginnt laut #147 nach dem
nächsten Release. Ihr Umbau wird `ty.rs`, `content/`, `func.rs` und `selector.rs` umschreiben. Jede
Zeile, die wir dort ändern, wird beim Rebase zum Konflikt. Mitigation:
1. Alle Logik in `custom.rs`/`pattern.rs`. In Upstream-Dateien nur dünne Einstiegspunkte (oben einzeln
   aufgelistet, etwa 10 Stellen).
2. Den `Type`-Umbau als eigenen Commit halten, damit er bei upstreams Version einfach verworfen werden
   kann.
3. Sobald upstream ein Design veröffentlicht: Oberfläche vergleichen. Bei Abweichung upstreams Syntax
   zusätzlich unterstützen und `let type` als Fork-Sugar mit Migrationshinweis behalten.
4. Go/No-go nach upstreams nächstem Release: Wenn bis dahin ein öffentliches Design existiert, dagegen
   bauen statt dagegen raten.

**Offene Fragen**
- Rumpf-Grammatik: `show: f` im Rumpf liest sich wie die normale Show-Everything-Regel, bedeutet aber
  etwas anderes. Alternative: `let show(it) = ..` als reservierter Name im Rumpf. Draft: `show: f`, weil
  es sich wie das anfühlt, was es tut.
- Sollen alle Instanzen locatable sein? Kosten nur für platzierte Instanzen, aber dann für jede.
  Alternative: Flag `let type(locatable) ..`. Draft: immer, nach Benchmark entscheiden.
- Operator-Overloading (`a + b` über `add` im Scope)? Draft: nein, später eigener Punkt.
- Mutierende Methoden (#7871, `p.push(..)` wie bei `array`)? Draft: nein. Instanzen sind wie Content
  unveränderlich, Änderungen über `p.with(x: 2)` (Kopie mit geändertem Feld) als eingebaute Methode.
- Vererbung oder Interfaces? Draft: nein.
- Integer als Werte bis zur Show-Regel, also Laurenz' „Dezimaltrenner per Set-Regel“: gehört zur echten
  Vereinigung von Werten und Content, nicht zu diesem MVP.
- Wie verhalten sich Custom Types in HTML-Export (`target()`)? Default-Show gilt für alle Targets.
  Zielabhängige Darstellung per `if target() == "html"` in der Show-Regel.

---

## 3. Funktion für Debug-Logging

**Was:** Werte während der Kompilierung ausgeben, ohne sie ins Dokument zu schreiben. Dazu eigene
Warnungen.

```typ
#let fib(n) = {
  log("fib", n)                // info: fib, 3
  if n < 2 { n } else { fib(n - 1) + fib(n - 2) }
}
#warn("Bild fehlt, nutze Platzhalter")   // warning: Bild fehlt, nutze Platzhalter
```

**Upstream-Stand:**
- typst/typst#1669 „Logging function for debug output“ (offen seit 2023-07). Laurenz: weder Logdatei
  noch zugemülltes Terminal. Logs müssen memoization-verträglich sein und gesammelt statt direkt
  ausgegeben werden. Verweis auf Hover-Tooltips als Ersatz.
- typst/typst#1322 „Support for emitting custom warnings“ (offen). Laurenz 2026-10-13: „There hasn't
  been any progress.“
- PR typst/typst#1872 (`warn`-Funktion, 2023 geschlossen). Diskussion: Paket-Spam. @reknih schlägt vor,
  den Filterschlüssel automatisch aus dem Paket abzuleiten, Laurenz stimmt zu („I like automatic
  filtering based on package“). Geschlossen, weil das Design (lokales Unterdrücken, CLI vs. Inline)
  nicht stand.
- Community-Workaround: Warnung per absichtlich ungültigem Label (#1669, „terrible hack“).
- Gerade in Arbeit: nein.

**Ist-Zustand im Code:**
- `Severity` kennt nur `Error` und `Warning` (`crates/typst-library/src/diag.rs:450`).
- Warnungen laufen über `Sink::warn` (`crates/typst-library/src/engine.rs:227`). `Sink` ist
  `#[comemo::track]`. Aufrufe aus memoisierten Funktionen werden bei Cache-Treffern **wiederholt**. Das
  Memoization-Problem aus #1669 ist damit gelöst. Deduplizierung über Hash aus Span und Meldung.
- Introspektions-Schleife: jede Iteration hat eine eigene `subsink`, übernommen wird nur die der
  konvergierten bzw. letzten Iteration (`crates/typst/src/lib.rs:147–160`). Logs aus Show-Regeln und
  `context` erscheinen also nicht pro Iteration doppelt.
- `panic` als Vorlage für die Formatierung der Argumente: `foundations/mod.rs:136`.
- Ausgabe: `typst-kit/src/diagnostics.rs:55` mappt `Severity` auf codespan. Die CLI schreibt Diagnostics
  nach stderr (`typst-cli/src/terminal.rs:90`). Das kollidiert nicht mit PDF-Ausgabe auf stdout.
- Paketzugehörigkeit eines Spans: `FileId` → `RootedPath::root()` → `VirtualRoot::Package`
  (`typst-syntax/src/path.rs:38`).
- Tests kennen die Notiz-Arten Error/Warning/Hint/Trace (`tests/src/notes.rs:193`, Parser `:480`,
  Mapping `tests/src/run.rs:392/419/489`).

**Plan:**
1. `Severity::Info` in `diag.rs:450`. In `typst-kit/src/diagnostics.rs:55` auf `Diagnostic::note()`
   mappen (`info:` im Terminal).
2. `log(..values)` und `warn(..values)` in `foundations/mod.rs` neben `panic`. Gleiche Formatierung
   (Strings roh, sonst `repr`). Beide geben `none` zurück und brauchen `engine` + `span`:
   `engine.sink.warn(...)` mit passender Severity. Eventuell `Sink::warn` in `Sink::diagnose`
   umbenennen.
3. Filter in der CLI: `--logs <project|all|none>`, Default `project`. `log` aus Paketen erscheint nur mit
   `all`. `warn` aus Paketen erscheint immer, weil es für Nutzer gedacht ist. Das setzt Laurenz'/Reknihs
   „automatisch nach Paket filtern“ um, ohne neue Sprachsyntax.
4. Dedup bleibt, gleicher Span plus gleiche Meldung erscheint einmal. Eine Schleife mit
   `log("i", i)` liefert also jede Zeile, zehnmal dasselbe nur einmal. Das gehört in die Doku.
5. Tests: `NoteKind::Info` und Annotation `// Info:` in `tests/src/notes.rs`, Mapping in `run.rs`.
   Neue Datei `tests/suite/foundations/log.typ`: Formatierung, Log in memoisierter Funktion zweimal
   aufgerufen (Cache-Treffer muss das Log wiederholen), Log in `context` über mehrere Iterationen
   (genau einmal), `warn` aus einem Test-Paket (`tests/packages`).

**Aufwand:** S für `log`/`warn` mit `Info`-Severity. M mit Paketfilter in der CLI und LSP-tauglicher
Kennzeichnung.

**Fork-Risiko:** Gering. Wenige Zeilen in `diag.rs`, `typst-kit` und `foundations/mod.rs`. Upstream baut
das derzeit nicht. Falls upstream später `log` mit anderer Signatur bringt, ist die Anpassung trivial.
Achtung: `Severity` ist öffentliche API, Tools wie Tinymist matchen darauf. Für den Fork egal.

**Offene Fragen**
- Name: `log` (kurz, aber `calc.log` existiert im `calc`-Modul, global gibt es kein `log`) oder
  `print`/`trace`? Draft: `log`.
- Brauchen wir lokales Unterdrücken (`#nowarn`-artig, Laurenz' Wunsch in #1872)? Draft: nicht im MVP.
- Strukturierte Ausgabe (JSON-Zeilen für Tools, Wunsch in #1669)? Draft: über
  `--diagnostic-format`, wenn das ein JSON-Format bekommt.

---

## 4. Function Hoisting (wenn machbar)

**Was:** Funktionen dürfen sich gegenseitig aufrufen, auch wenn eine davon weiter unten definiert ist.

```typ
#let is-even(n) = if n == 0 { true } else { is-odd(n - 1) }
#let is-odd(n) = if n == 0 { false } else { is-even(n - 1) }
#is-even(10)   // heute: "unknown variable: is-odd"
```

**Upstream-Stand:**
- typst/typst#744 „Late binding for function definition (hoisting, mutually recursive functions)“ (offen
  seit 2023-04). Keine Maintainer-Aussage im Issue. #2250 und #3665 („Function Hoisting“ im JS-Stil)
  hat Laurenz als Duplikat geschlossen.
- Workarounds aus #744: innere Definition oder `f.with(g)`.
- Die Roadmap sagt selbst „if feasible“. Keine PRs.

**Ist-Zustand im Code:**
- Closures fangen ihre Umgebung bei der Definition ein: `CapturesVisitor` (`call.rs:752`), aufgerufen in
  `impl Eval for ast::Closure` (`call.rs:615`ff.). `is-odd` existiert dann noch nicht, wird also nicht
  eingefangen.
- Selbstrekursion ist Sonderfall: `eval_closure` definiert den eigenen Namen vor dem Rumpf
  (`call.rs:684–687`).
- Statements eines Blocks werden der Reihe nach ausgewertet: `eval_code` (`code.rs:26`),
  `eval_markup` (`markup.rs:27`). `let f(..) = ..` erkennt man an `LetBindingKind::Closure`
  (`ast.rs:2394`).
- `Closure` wird memoisiert und gehasht (`LazyHash`, `call.rs:642`). Zyklische Referenzen
  (f fängt g, g fängt f) würden beim Hashen nicht terminieren.

**Plan: Rekursionsgruppen statt JS-Hoisting**

Volles JS-Hoisting (Aufruf vor der Definition) geht mit Typsts Capture-Semantik nicht sauber: Eine
gehoistete Funktion müsste Variablen einfangen, die zum Aufrufzeitpunkt noch nicht existieren. Was
#744 und #2250 wirklich brauchen, ist gegenseitige Rekursion. Die geht rein und ohne Zyklen:

1. **Gruppe = zusammenhängende Folge von Funktionsdefinitionen** (`let name(..) = ..`) im selben Block.
   Dazwischen darf nur Leerraum stehen (`Space`/`Parbreak` im Markup, Kommentare sind Trivia). Eine Gruppe
   aus einem Element verhält sich wie heute.
2. In `eval_code` und `eval_markup` die Gruppe vorab einsammeln und gemeinsam auswerten. Jedes Mitglied
   fängt seine Umgebung wie heute ein, die Gruppenmitglieder selbst nicht.
3. `Closure` (`func.rs:795`) bekommt `group: Option<(Arc<RecGroup>, usize)>`. `RecGroup` enthält die
   Mitglieder **ohne** ihr eigenes `group`-Feld (Name, Knoten, Defaults, Captures). Kein Zyklus, Hash
   endlich und deterministisch.
4. In `eval_closure` an der Stelle der Selbstrekursion (`call.rs:684`) alle Gruppenmitglieder als
   `Func` definieren. Mitglied `i` wird aus `(Arc<RecGroup>, i)` rekonstruiert.

Semantik:
- Innerhalb der Gruppe beziehen sich Gruppennamen immer auf die Gruppenmitglieder. Das gilt auch, wenn
  ein gleichnamiger Wert vorher existierte (Mitglieder werden nach den Captures definiert, wie heute der
  eigene Name).
- Defaults werden weiterhin bei der Definition ausgewertet. `let f(x: g(1))` mit `g` später in der Gruppe
  ist ein Fehler.
- Aufruf vor der Definition bleibt ein Fehler. Neuer Hinweis bei `unknown variable`, wenn der Name
  weiter unten im selben Block als Funktion definiert wird: „`is-odd` wird erst in Zeile N definiert.
  Funktionsdefinitionen direkt hintereinander können sich gegenseitig aufrufen.“

**Tests:** `tests/suite/scripting/recursion.typ` erweitern: gegenseitige Rekursion in Code und Markup,
Gruppe durch anderes Statement unterbrochen (Fehler mit Hinweis), Shadowing, Default verweist auf
späteres Mitglied (Fehler), Memoization (gleicher Hash bei Neuauswertung), Captures bleiben pro
Mitglied korrekt.

**Aufwand:** M. Gruppenerkennung in zwei Eval-Schleifen, ein neues Closure-Feld, Hash-Disziplin und
Fehlerhinweis.

**Fork-Risiko:** Gering bis mittel. Eingriffe in `code.rs`, `markup.rs`, `call.rs`, `func.rs`, alles
überschaubar. Upstream hat dazu keinen Plan veröffentlicht. Ein späteres anderes upstream-Modell (etwa
echtes Late Binding auf Modulebene) würde unsere Gruppen-Regel ersetzen, nicht brechen: Jedes Programm,
das mit Gruppen läuft, läuft auch mit allgemeinerem Hoisting.

**Offene Fragen**
- Gruppen über Leerraum hinaus erlauben, also alle Funktionsdefinitionen eines Blocks, solange keine
  davon vor der letzten aufgerufen wird? Komplizierter zu erklären. Draft: zusammenhängend.
- Gilt das auch für `let type` (§2), damit sich Typen gegenseitig in Hints referenzieren können? Hints
  werden bei der Definition ausgewertet, also nein. Typ-Rekursion bräuchte verzögerte Hints.

---

## 5. Style-Regeln widerrufen (`revoke`)

**Was:** Show- und Set-Regeln aus äußeren Scopes für einen Teilbaum aufheben und zur Default-Darstellung
zurückkehren.

```typ
#show raw: set text(red)
#show raw: it => box(stroke: 1pt, it)
#set heading(numbering: "1.")

#[
  #revoke raw          // beide raw-Regeln von oben sind hier aus
  #unset heading       // Nummerierung zurück auf Default
  `Default` und = Ohne Nummer
]

#show link: it => { revoke underline; it }   // Beispiel aus #420
```

**Upstream-Stand:**
- typst/typst#420 „Resetting `show` and `set` to its default / Revoke rules“ (offen seit 2023-03,
  41 Kommentare). Laurenz 2024-01-16: „The current plan is to add `revoke` rules, which take a selector
  and disable one or multiple rules“. Auch Regeln aus äußeren Scopes, ein `revoke` entfernt alle
  passenden Regeln, `revoke raw` gilt auch nach `show raw.where(..)`. Später eventuell Regeln als Werte
  (`let r = show raw: ..` / `apply r` / `revoke r`).
- 2024-05: „not yet finalized because there wasn't consensus“. 2026-05: Revoke hilft nur zurück zum
  Default, nicht beim Anpassen. Etwas Allgemeineres sei nötig, vorgestellt in einem Meetup-Talk
  (https://www.youtube.com/watch?v=PElGKQj0Ryc, nicht angesehen).
- typst/typst#6302 „Revoke default rules for an element“ (offen): auch eingebaute Regeln (z. B. Monospace
  bei `raw`) aufheben.
- Verwandt: typst/typst#7165 „Replacing show rules“. Laurenz bevorzugt dort `show sel.replacing(..)`
  und sagt: „the bar for new syntax is very high“. Dazu typst/typst#7266 „Show-set rules should not apply
  recursively“.
- Gerade in Arbeit: nein. Keine PRs.

**Ist-Zustand im Code:**
- Es gibt schon einen Widerrufsmechanismus, aber nur für Regex-Regeln: `Style::Revocation(RecipeIndex)`
  (`styles.rs:224–235`, Kommentar: „only works for regex recipes“). Ausgewertet in
  `find_regex_match_in_str` (`realize/src/lib.rs:1329–1370`, `SmallBitSet` mit widerrufenen Indizes),
  gesetzt in `:1475`.
- Show-Regel-Auswahl: `verdict` (`realize/src/lib.rs:437`) iteriert `styles.recipes()` (`styles.rs:726`)
  von innen nach außen und überspringt bereits angewendete Regeln per Guard (`:490`).
- Property-Lookup: Alle Getter laufen über `StyleChain::properties` (`styles.rs:701`), dazu `has`
  (`:666`) separat.
- Set-/Show-Regeln werden im Code und Markup auf den Rest des Blocks angewendet: `code.rs:36–58`,
  `markup.rs:36`ff.
- Eingebaute Regeln: `NativeRuleMap` (`styles.rs:1027`) und `ShowSet` (in `prepare`,
  `realize/src/lib.rs:533`ff.).
- Blast Radius neuer `Style`-Varianten ist klein: `Style::Revocation` wird an 8 Stellen gematcht
  (6 in `styles.rs`, 2 in `realize/src/lib.rs`).

### Syntax: zwei Alternativen

**A) Keyword `revoke`** (gewählt): `revoke <selektor>` für Show-Regeln, `revoke set <element>` für
Set-Regeln, optional mit `if bedingung` wie bei `set` (`rules.rs:15`). Das ist upstreams eigener
Vorschlag (#420) und liest sich wie `set`/`show`.

**B) Ohne neues Keyword:** `show: revoke(raw)`, wobei `revoke` eine Funktion ist, die `Styles` liefert.
Dafür bräuchte `Transformation` einen Cast aus `Styles` (heute nur `Content` und `Func`,
`styles.rs:565`). Kein Bruch, aber ein Idiom, das man kennen muss. Passt zu Laurenz' Zurückhaltung bei
neuer Syntax.

Nachtrag: `revoke set <element>` ist durch `unset <element>` ersetzt, mit `unset text(fill, size)` für
einzelne Felder. `unset` ist kein reserviertes Keyword: Es beginnt nur dann eine Regel, wenn auf derselben
Zeile ein Identifier folgt, sodass `let unset = ..` und `unset(..)` weiter funktionieren.

Begründung für A: lesbarer, deckungsgleich mit dem einzigen konkreten upstream-Vorschlag, und der Fork
führt mit `match` und `is` ohnehin Keywords mit Migrationshinweis ein. Die Kernmechanik (`Style::Revoke`)
ist syntaxunabhängig, B ließe sich später zusätzlich anbieten.

### Semantik

| Regel | wirkt auf | Effekt |
|---|---|---|
| `revoke sel` | Elemente im restlichen Scope, die `sel` matchen | Alle **äußeren** Show-Regeln (Transformation und Show-Set) werden für sie ignoriert. Regeln **nach** dem `revoke` gelten |
| `unset elem`, `unset elem(f, ..)` | Properties von `elem` (alle oder nur die genannten Felder) im restlichen Scope | Äußere Set-Regeln und Show-Set-Styles dafür werden ignoriert, Werte fallen auf den Default zurück |
| eingebaute Regeln | nicht betroffen | „Default“ heißt eingebaute Darstellung (siehe Offene Fragen, #6302) |
| `show: f` ohne Selektor | nicht widerrufbar | wird schon bei der Auswertung angewendet (`content/mod.rs:344`), steht nie in der Kette |

- „Äußere Regel“ heißt: Die Regel steht in der Style-Kette weiter außen als das `revoke`. Das deckt
  Laurenz' „auch ancestral rules“.
- Selektor-Matching pro Element: `revoke heading.where(level: 1)` hebt Show-Regeln nur für Level-1-
  Überschriften auf, auch Regeln, die mit `show heading:` (ohne `where`) definiert wurden.
- `unset` nimmt eine Element-Funktion oder einen eigenen Typ (`let type`). Property-Lookups haben
  keine Elementinstanz, also kein `.where`. Fehler mit Hinweis sonst.
- Eigene Typen teilen sich eine Property (`CustomElem::property`), unterschieden nur am Wert. Darum
  ist `unset T(..)` ein eigenes Ziel (`RevokeTarget::UnsetCustom`), das `CustomType::resolve` und die
  Show-Set-Filterung in typst-realize anhand von Typ und Feldindex des Werts prüfen.

### Implementierung

**typst-syntax:** Keyword `revoke` (`lexer.rs:1093`), Kinds `Revoke` und `RevokeRule`, Parser
`revoke_rule` analog zu `set_rule` (`parser.rs:801`), Eintrag in `code_primary` (`parser.rs:666`),
`ast::RevokeRule { selector(), is_set(), condition() }`, Highlighting.

**typst-library** (`styles.rs`):
- Neue Variante `Style::Revoke(Revoke)` mit `Revoke { selector: Selector, set: bool }`. Die 6 Match-
  Stellen in `styles.rs` ergänzen (nicht liftable, nicht `outside`).
- `StyleChain::properties` (`:701`) und `has` (`:666`): beim Iterieren stoppen, sobald ein
  `Revoke { set: true }` für dieses Element kommt (`take_while`). Das deckt `get`, `get_ref`,
  `get_all_ref` und gefaltete Werte auf einmal ab. Heißer Pfad: Benchmark vorher/nachher (Leitlinie 3).
  Erwartung: messbar nur, wenn die Kette tatsächlich Revokes enthält.
- Optional `Style::Revocation` und `Style::Revoke` zusammenlegen. Draft: getrennt lassen, die
  Regex-Variante ist index-basiert und intern.

**typst-eval:** `impl Eval for ast::RevokeRule` → `Styles`. In `code.rs:36` und `markup.rs:36` wie
`SetRule` anwenden (`styled_with_map`).

**typst-realize** (`lib.rs:437`, `verdict`): statt `styles.recipes()` über `styles.entries()` laufen.
Gesehene `Revoke`-Einträge (die inneren) sammeln, jede weiter außen liegende Regel überspringen, wenn
eines der gesammelten `revoke`-Selektoren das Element matcht. Der Rezept-Index zählt wie im Regex-Code
(`:1339`ff.) nur Rezepte, damit Guards gültig bleiben. Fast Path: keine Revokes in der Kette → Verhalten
und Kosten wie heute. Regex-Regeln: `find_regex_match_in_str` (`:1329`) gleich behandeln, mit dem
Textelement als Match-Ziel.

**Tests:** `tests/suite/styling/revoke.typ` (neu): Show-Regel, Show-Set, `.where`-Revoke gegen
Regel ohne `where`, Regel nach `revoke` gilt, verschachtelte Scopes, `revoke` in Show-Regel (Beispiel
`link`/`underline` aus #420), `revoke set` mit gefaltetem Feld (`text.font`-Liste, Stroke), `revoke set`
mit `.where` → Fehler, Regex-Show-Regel, `revoke` als Identifier → Hinweis. Perf-Benchmark auf einem
großen Dokument ohne Revokes (darf sich nicht ändern).

**Aufwand:** M. Mechanik ist überschaubar und hat ein Vorbild im Code (Regex-Revocation). Regeln als
Werte (`apply`/`revoke r`) wären L und hängen am Typsystem-Umbau.

**Fork-Risiko:** Mittel. `verdict` und `StyleChain` sind upstreams Kernpfade und werden häufig
angefasst (Show-Set-Fixes, #7266). Upstream baut es gerade nicht. Wenn upstream `revoke` später mit
anderer Semantik bringt (z. B. nur Regeln als Werte), entsteht ein Bruch zwischen Fork und Upstream für
dieselbe Syntax. Gegenmittel: Semantik nah an #420 halten, wie oben.

**Offene Fragen**
- Eingebaute Regeln widerrufen (#6302)? Vorschlag Phase 2: `revoke raw with builtin` bzw. ein Flag.
  Problem: Ohne eingebaute Show-Regel hat ein Element oft gar keine Darstellung. Draft: nur eingebaute
  Show-Set-Regeln (z. B. Monospace bei `raw`), nicht die eingebaute Show-Regel.
- Einzelne Felder: umgesetzt als `unset text(fill, size)`.
- `revoke` ohne Argument für „alles“? Draft: nein, zu grob.

---

## 6. Ancestry-Selektoren (`within` in Show-Regeln)

**Was:** Show-Regeln, die nur innerhalb bestimmter Vorfahren greifen.

```typ
#show selector(emph).within(heading): set text(blue)
#show raw.within(figure): set text(size: 8pt)
```

**Upstream-Stand:**
- typst/typst#8250 „Within selector for introspection“ (Laurenz, gemergt 2026-05-18, seit 0.15).
  `selector.within(ancestor)` geht in `query` & Co. Show-Regeln kommen „in the future“.
- typst/typst#8251 „Support `within` selector in show rules“ (offen, ohne Kommentare). Beispiel dort:
  `#show selector(emph).within(par): set text(red)`.
- typst/typst#8683 (PR, Draft, @slipperking): Label-Pfade `<a/b>` als Selektor über `within` für
  Referenzen. Laurenz ist „sympathetic“, aber noch nicht entschieden (Design in #7998).
- Gerade in Arbeit: der Introspektionsteil ist fertig, der Show-Teil nicht.

**Ist-Zustand im Code:**
- `Selector::Within { selector, ancestor }` (`selector.rs:103`, Doku-Kommentar dort ist veraltet,
  „not yet exposed“), Methode `within` (`selector.rs:285`, `ancestor: LocatableSelector`, „An element is
  not considered its own ancestor“).
- `Selector::matches` liefert für `Within` immer `false` (`selector.rs:150–153`). Show-Regeln lehnen es
  in `ShowableSelector` ab (`selector.rs:527–531`, Hinweis „support for this is planned“). Ein Test
  erwartet genau diesen Fehler (`tests/suite/styling/show.typ:264–267`).
- Realisierung: `verdict` ruft `selector.matches(elem, Some(styles))` (`realize/src/lib.rs:471`). Nach
  der Preparation (`prepare`, `:533`, vergibt Locations für locatable Elemente) wird die Ausgabe mit
  `visit_styled(s, realized, map, styles)` (`:422`) besucht. Das `map` gilt also genau für den Teilbaum
  des Elements.
- Wichtig: Implizite Absätze entstehen erst **nach** ihren Kindern. `finish_par`
  (`realize/src/lib.rs:1206`) baut `ParElem::new(body)` aus bereits realisierten Kindern. Dasselbe gilt
  für Listen aus Items und Zitatgruppen.

**Plan: Vorfahren als Marker in der Style-Kette**

Die Style-Kette ist der einzige Kanal, der auch in verschachtelte spätere Realisierungen (z. B. den
Rumpf eines Blocks beim Layout) mitreist. Ein Stack in `State` würde das nicht.

1. Neue Variante `Style::Ancestor { key: u128, loc: Location }` in `styles.rs:224`.
   `key = hash128(ancestor_selector)`.
2. In `visit_show_rules` nach `prepare` (`realize/src/lib.rs:371`): für jede aktive Regel, deren Selektor
   ein `Within { ancestor, .. }` enthält, prüfen, ob `ancestor` das Element matcht. Wenn ja, einen Marker
   mit der Location des Elements ins `map` legen. Weil `map` nur auf die realisierte Ausgabe wirkt, sehen
   nur Nachfahren den Marker.
3. `Selector::matches` (`selector.rs:132`) für `Within`:
   `selector.matches(t, styles) && styles` enthält einen `Ancestor` mit passendem `key` und
   `loc != t.location()`. Der Location-Vergleich verhindert, dass ein Element, das seine Show-Regel mit
   `it` erneut ausgibt, sich selbst als Vorfahr sieht.
4. `verdict` darf nicht `None` liefern, wenn nur ein Marker anfällt (die Bedingung bei `:516` prüft
   schon `map.is_empty()`). Kosten: Der Marker-Check läuft nur, wenn mindestens eine `Within`-Regel
   aktiv ist.
5. `ShowableSelector` (`selector.rs:527`) lässt `Within` zu, wenn `selector` showable und `ancestor`
   locatable ist. Den bestehenden Test in `show.typ:264` umschreiben.

**Grenze (eigene Analyse):** Vorfahren, die die Realisierung erst nachträglich gruppiert (implizite
`par`, `list`/`enum` aus Items, `cite`-Gruppen), funktionieren so nicht, weil ihre Kinder vor ihnen
besucht werden. Ausgerechnet das Beispiel aus #8251 (`emph.within(par)`) fällt darunter. Für den MVP:
Fehler mit Hinweis, wenn `ancestor` ein gruppiertes Element ist. Laurenz schreibt, es erweitere sich
„naturally“ auf Show-Regeln. Möglicherweise hat er einen Mechanismus über Tags/Locations im Kopf, der
diese Fälle abdeckt. Vor der Umsetzung im Discord-Forge-Thread nachfragen oder upstream abwarten.

**Tests:** `tests/suite/styling/show-within.typ` (neu): `emph.within(heading)`, verschachtelte Vorfahren,
Element nicht sein eigener Vorfahr (Show-Regel gibt `it` zurück), `within` mit Label-Vorfahr, Show-Set
und Transformation, Vorfahr im Block-Rumpf über Layoutgrenze (`block[..]`, `figure`), Fehler bei
`within(par)`, `within` kombiniert mit `revoke`.

**Aufwand:** M. Kleine, lokale Mechanik, aber die Gruppierungs-Grenze braucht Klärung, und die Semantik
muss mit dem Introspektions-`within` übereinstimmen (gleiche Testfälle in `tests/suite/introspection/`).

**Fork-Risiko:** Mittel bis hoch. Das ist der einzige Punkt dieses Bereichs, den upstream ausdrücklich
als nächsten Schritt angekündigt hat (#8251) und der klein genug für einen schnellen upstream-PR ist.
Empfehlung: zuerst warten bzw. upstream fragen. Bauen wir es vorher, soll es als PR für upstream taugen
(Verhalten exakt wie `within` in `query`).

**Offene Fragen**
- `within(par)` und andere gruppierte Vorfahren: Wie sollen sie gehen? Siehe Grenze oben.
- Soll es zusätzlich `child-of` (direkter Elternknoten) geben? Draft: nein.

---

## Empfohlene Reihenfolge für diesen Bereich

1. **Debug-Logging (`log`/`warn`)**, S. Unabhängig, kaum Konfliktfläche, sofort nützlich bei der Arbeit
   an allem anderen. Passt zu `ROADMAP.md` Schritt 3.
2. **Type Hints mit `is` und `|`**, L. Baut auf dem `Pipe`-Token von `match` auf, liefert die
   Typ-Patterns für `match` Phase 2 und ist Voraussetzung für Custom Types. Direkt nach dem `match`-MVP.
3. **`revoke`**, M. Lange gewünscht (#420), Mechanik hat ein Vorbild im Code.
4. **Rekursionsgruppen (Hoisting)**, M. Klein und isoliert, kann jederzeit dazwischen.
5. **`within` in Show-Regeln**, M. Zuerst upstream fragen bzw. auf #8251 warten. Nur bauen, wenn es als
   upstream-PR taugt.
6. **Custom Types**, XL. Der wichtigste Punkt, aber auch der mit dem höchsten Konfliktrisiko. Vorher
   Type Hints fertig haben. Go/No-go nach upstreams nächstem Release, je nachdem ob dann ein öffentliches
   Design existiert. Bis dahin lässt sich das Trägerelement als Prototyp in `custom.rs` bauen, ohne den
   `Type`-Umbau zu mergen.

## Nicht verifiziert

- Laurenz' Meetup-Talk zu allgemeinerem Styling (#420, YouTube) nicht angesehen.
- Discord-Forge-Threads (Styling, Warnings) nicht zugänglich, dort steht laut Laurenz der aktuellere
  Diskussionsstand.
- Genaue Attribut-Syntax für die `CustomElem`-Felder (`#[ghost]`, `#[internal]` auf settable Feldern)
  gegen `typst-macros/src/elem.rs` prüfen.
- Ob upstreams „next release“ (#147) 0.16 ist und wann es erscheint.
