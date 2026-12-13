# OpenUI Lang renderer for Rune

**Native Rust renderer · [OpenUI Lang 1.0](https://www.openui.com/docs/openui-lang/specification)**

## Run and embed

- `cargo run --locked --example renderer` opens the offline sign-up form. Submitting shows a local event, not an account registration. The example never sends form data or follows a link.
- `OPENUI_FILE=examples/insights.oui cargo run --locked --example renderer` opens a region selector and linked chart/table tabs. Set `OPENUI_FILE` to any UTF-8 OpenUI Lang program using this catalog.
- `cargo run --locked --example renderer -- --scene dark --size 390x540 --tree tree.json --snap signup.png` records a headless Rune layout and image.
- `cargo test --locked --lib --test renderer --test conformance` runs the scheduler, message, fixture and native interaction tests. Add `-- --nocapture` to see individual conformance cases. The fixtures use their own library, not the product catalog.

To embed, keep a `RenderSession` in your app state. In the Rune view call `openui_rune::render(state, kit, &mut overlays, |s| &s.session, |s| &mut s.session)` and mount the shared overlay list with `kit::root`. The state accessors must keep pointing to that response, even if a list reorders. See [the example host](examples/renderer.rs). Rune and Kit are re-exported as `openui_rune::rune` and `openui_rune::kit`. Copy the `[patch.crates-io]` block from [Cargo.toml](Cargo.toml) to the consuming workspace root.

Use `replace` for a new response, `update` for the same program, or retain the token from `begin()` for each `push(token, delta)`, `finish(token)` or `cancel(token)`. Batch complete UTF-8 deltas once per update. A false return means the operation was rejected, not a request to retry. Use `take_diagnostics()` to observe changes. An accepted program can have recoverable errors. `stored_message()` includes field values; treat it as sensitive. `load_message` restores compatible history. Only call `apply_patch` after a patch has fully arrived.

Drain `drain_events()` after user interaction. Decide explicitly which context, fields and destinations to trust. Tools are disabled by default. Set `configure_tools` with the authorized names **before** loading a program, validate every `drain_tools()` request including arguments and read/write permissions in the host, and return each result to `complete_tool(id, result)` on the UI thread. Call `tick(Instant::now())` from the host timer for periodic refreshes. Drop the session and cancel outstanding host work when unmounting. The renderer never issues network requests.

### Generate the server prompt

The native library needs no Node runtime. For a JavaScript backend, run `npm --prefix prompt ci --ignore-scripts` once, then `cargo run --locked --quiet --example spec | node prompt/generate.mjs` to print the model prompt. Use the Rust command alone to export JSON. `npm --prefix prompt test` checks the generated signatures and parses both examples with the upstream JavaScript parser. Import `runePrompt(library, { tools, editMode })` from `prompt/generate.mjs` to enable authorized tools or editing per request; pass the exported JSON as `library`.

## Design and compatibility targets

Build an embeddable Rust library that turns a complete or streaming OpenUI Lang response into a native Rune `El` subtree. The first acceptance case is the [sign-up form in the syntax guide](https://www.openui.com/docs/openui-lang/syntax): show the title before the form finishes streaming, keep typed values as new statements arrive, validate the form, and deliver one structured event to the host on submit.

**Recommendation:** reuse the unofficial [`openui` 0.1.0 Rust runtime](https://docs.rs/openui/0.1.0/openui/) for parsing and evaluation. Implement a Rune adapter and the missing interaction semantics, not a second grammar, a webview, or a new GPU renderer. Keep the host responsible for inference, storage, navigation, and authorized tool execution. A local program must render without a server or JavaScript runtime.

## 1. Compatibility and dependencies

| Reference | What to rely on | What not to assume |
| --- | --- | --- |
| [OpenUI Lang 1.0 specification](https://github.com/thesysdev/openui/blob/d347e541969ff2757e9f699977e5177bbfa3eb97/spec/language.md) | Entry selection, expressions, streaming, state, actions, diagnostics | `Stack`, `Form`, and `Button` are library components, not language keywords. |
| [`openui` compatibility report](https://github.com/voxell-tech/openui-rs/blob/main/crates/openui/docs/compatibility.md) | Streaming parser, schema checks, evaluated elements, bindings, deferred action plans, bounded evaluation | No public LibrarySpec importer/exporter, form validation, action executor, query scheduler, stored-message decoder, or patch merger. Its fixture baseline is older than the linked spec. |
| [Rune core](https://github.com/anomalyco/rune/blob/700d8b338ddfba20996ddef1f444b7e78ae9342c/crates/rune/README.md) and [Rune Kit](https://github.com/anomalyco/rune/blob/700d8b338ddfba20996ddef1f444b7e78ae9342c/crates/rune-kit/README.md) | Rust views, keyed elements, queued handlers, native editors, themes, headless tests | Rune is pre-release. Use the Git revision, not an unrelated crate named `rune`. |

Rune research used [Context7 `/anomalyco/rune`](https://context7.com/anomalyco/rune), cross-checked against the crate READMEs and gallery. Prefer the actual examples over API sketches under `research/`. Start with Rune revision `700d8b338ddfba20996ddef1f444b7e78ae9342c` for both `rune` and `rune-kit-core`. Use the same Git URL and revision for every patch in [Rune's workspace manifest](https://github.com/anomalyco/rune/blob/700d8b338ddfba20996ddef1f444b7e78ae9342c/Cargo.toml). Cargo does not inherit dependency patches; the **consuming workspace root** must carry them. Recheck patches on every bump. Use the smaller Kit core unless a feature needs the full `rune-kit` facade.

Target a **versioned Rune component library**, not a claim of parity with `@openuidev/react-ui`. Language compatibility, component coverage, and host capabilities are separate release criteria. Report each separately.

## 2. Public boundary and ownership

The API below belongs to this project, not upstream. The [vendored runtime](vendor/openui/Cargo.toml) adds AST dependency metadata and patch merging to `openui` 0.1.0. Its language tests can run without opening a window.

| Owner | Responsibility |
| --- | --- |
| `catalog` | Ordered component definitions, accepted slots, defaults, binding flags, native renderers, and export of a matching LibrarySpec. Reject duplicate names and missing renderers at construction. |
| `session` | One `RenderSession` per mounted response: program identity, stream generation, parser, latest immutable `Document`, `Inputs`, evaluation, diagnostics and form values. No global store. |
| `view` | Walk `Evaluation::root()` and dispatch by `Element::component()`. Read named props, render only declared child slots, return an `El`. Maintain per-instance editor and overlay state in the owning app state, not temporary elements. |
| `interactions` | Translate Rune edits and presses into state writes, validation, ordered action steps, and typed host events. No network calls from `view`. |
| Host | Own the Rune window, theme, scroll viewport, stream transport, event policy and persistence. Supply access from the real application state to the correct session for queued handlers. |

Expose separate operations for **replace** (complete source), **begin / push / finish** (ordered text deltas), **cancel**, **render**, and **drain events**. Return diagnostics separately from actions. A replacement identifies whether it is the same program or a new response; never infer that from text prefixes. Two mounted messages containing identical statements must not share focus, values, or pending work.

## 3. One catalog for parser, prompt, and views

Author each entry once as an ordered list of `openui::Param`s plus description and render function. Build the runtime `Library` with `Stack` as its configured root. Export the same definitions as a versioned [LibrarySpec](https://github.com/thesysdev/openui/blob/d347e541969ff2757e9f699977e5177bbfa3eb97/spec/prompt.md#2-the-libraryspec) for the host's prompt generator, following the [native SwiftUI precedent](https://www.openui.com/docs/surfaces/swiftui). No production JSON Schema importer is required for this direction.

- Preserve `$defs.<component>.properties` insertion order through JSON serialization. Alphabetizing keys silently changes what saved programs mean. Append optional props; never reorder existing positions. Validate the exported order, not just JSON object equality.
- Include `id`, `version`, `root`, schema, descriptions, derived signatures, and function/action maps. Encode child slots with component references and action slots with `ActionExpression`. A bindable `value` needs both `Param::bindable()` locally and `$binding<string>` in the signature; the JSON Schema type alone cannot express it.
- Generate the server prompt from this artifact with `@openuidev/lang-core`'s `generateSystemPrompt`. Enable only supported features. Do not send the full React library prompt to a client with eight components. Reject an incompatible stored library version rather than silently remapping its arguments.

### First component set

Use the [syntax guide's positional order](https://www.openui.com/docs/openui-lang/syntax#common-default-library-signatures). The table defines the target slots, not a promise to accept every React variant. Publish only tested enum values and defaults; map them explicitly to Kit tokens.

| OpenUI signature | Native behavior |
| --- | --- |
| `Stack(children, direction?, gap?, align?, justify?, wrap?)` | Default to `col()`; use `row()` for horizontal layout. Apply spacing, alignment and wrapping to the container. |
| `Card(children, variant?, direction?, gap?, align?, justify?, wrap?)` | Kit `Card` around the shared stack layout. `variant` occupies the second slot. |
| `TextContent(text, size?)` | Wrapped Rune `text()` with semantic typography, including `large-heavy`. Treat content as text, not executable markup. |
| `Form(name, buttons, fields?)` | Establish form scope for **both** slots. Display fields first, then buttons, despite the argument order. |
| `FormControl(label, input, hint?)` | Kit `Field` with visible label, help text and first error. Also set the accessible label on the inner control. |
| `Input(name, placeholder?, type?, rules?, value?)` | Kit `TextInput` backed by retained `TextEdit`. Start with text and email. The fifth slot is bindable. |
| `Buttons(buttons, direction?)` | Ordered `Button` children in a row or column. Preserve keyboard order. |
| `Button(label, action?, variant?, type?, size?)` | Kit `Button` with a queued press handler. Map primary/secondary styles, size and submit semantics explicitly. |

The catalog also includes `Select`/`SelectItem` with one host overlay layer, `Tabs`/`TabItem` with keyed selection, `Table`/`Col` using Kit `TableState`, and `BarChart`/`Series` with validated series and the Kit chart feature. Items and columns are data for their parents, not standalone visual children. See [the insights program](examples/insights.oui).

## 4. Streaming and retained identity

1. **Begin.** Allocate a fresh generation, clear prior diagnostics, create a bounded [`StreamParser`](https://docs.rs/openui/0.1.0/openui/struct.StreamParser.html) and initialize any restored state. Accept decoded UTF-8 deltas, not SSE framing, accumulated snapshots or stored-message markers. Decode split multibyte sequences at the transport boundary.
2. **Push.** Drain ordered deltas in the Rune update/poll path; concatenate adjacent pending chunks at most once per frame. Never drop bytes with a latest-wins queue. Each push rechecks the accumulated source, so avoid one full evaluation per token. Keep parsing out of the view function. Profile before moving parsing to a worker; only transfer types proven safe to send.
3. **Evaluate.** Call [`Document::evaluate`](https://docs.rs/openui/0.1.0/openui/struct.Document.html) with the session's current inputs. Cache the resulting evaluation until the document or inputs change. Reconcile controls before building elements. Do not create a second copy of the entire evaluated tree.
4. **Finish.** Flush queued bytes, call `finish()` once, evaluate again, then publish final diagnostics. Stream completion is a host signal, not balanced brackets. A truncated string may render after implicit closing. Compare the final result with batch parsing the same text and evaluating with the same inputs.
5. **Cancel or replace.** Invalidate the generation, detach pending effects and reject stale chunks, callbacks and results. A cancelled partial page may remain visible but inert. Never treat cancellation as successful completion.

Let the runtime resolve forward references, duplicate definitions, comments, fences, nested expressions and partial tails. An unresolved list item occupies **no visible slot**. A named `root` can be a reference or conditional yielding a component. Only when `root` is absent may the first value statement calling `Stack` serve as fallback, with a `no-root` warning. An explicit noncomponent root is not eligible for fallback. Do not render orphans.

**Keys identify occurrences, not just statements.** Scope Rune `.key()` by mounted response, parent occurrence, slot, component kind and [`Element::statement()`](https://docs.rs/openui/0.1.0/openui/struct.Element.html) when available. Disambiguate repeated references under one parent by occurrence among matching siblings. For inline inputs prefer form scope plus unique field name. Do not key by visible index, text, chunk number or byte offset. For anonymous repeated controls with no stable discriminator, reset ambiguous widget-local state instead of transferring a user's draft to another row. Keep form values separate from widget lifetimes.

Example: `Stack([intro, form])` can initially show only `form`. When `intro` resolves, the form moves down but its editor must retain focus, selection and draft. This is the key streaming regression test.

## 5. State, validation, and effects

Use Rune's [state-owned input pattern](https://github.com/anomalyco/rune/blob/700d8b338ddfba20996ddef1f444b7e78ae9342c/examples/kit-gallery/src/stories/inputs.rs). Keep one `TextEdit` per mounted editor. Route `on_edit` to that buffer and propagate committed changes through `on_change`. Do not reconstruct the editor on every evaluation or overwrite active IME composition. Capture owned IDs in handlers, not borrowed elements. Look up the current action by occurrence at dispatch; ignore removed or stale controls.

- **Defaults and bindings:** let untouched variables read document defaults, including completed replacements for truncated defaults. Restored or user-written values override defaults. Read [`Prop::binding()`](https://docs.rs/openui/0.1.0/openui/struct.Prop.html), not the displayed string, to identify a writable `$name`. Write via `Inputs::set_state`, reevaluate without reparsing, then synchronize other bound controls. Unbound edits stay in the form store. A reparse must not delete user state.
- **Forms:** group by nearest form name and input name, with a separate unnamed page scope. A submit validates every active field, shows the first failure per field, focuses the first invalid editor and emits nothing on failure. Define an explicit non-submit button type for cancel; never infer behavior from the label or color. For the Rune library, default the first form action to submit and later buttons to non-submit unless explicitly typed. This is library policy, not grammar.
- **Rules:** implement `required`, `email`, `url`, `numeric`, `minLength`, `maxLength`, `min`, `max`, and `pattern` against [§5.4 and its fixtures](https://github.com/thesysdev/openui/tree/d347e541969ff2757e9f699977e5177bbfa3eb97/spec/fixtures/1.0/state). Only `required` checks empty values. Numeric validation follows `parseFloat` semantics (`"12abc"` passes). Bound pattern complexity and reject unsupported syntax safely.
- **Actions:** accept only runtime `ActionPlan`s, never action-shaped objects or bare lists. Run steps in order on user activation. Resolve deferred `@Set` values against current inputs via `Document::resolve`; `@Reset` restores declared defaults or null. Update bound fields before taking each event snapshot. Do not infer an action from invalid data. Disable effectful presses until the stream finishes; this is a conservative host policy, not a parser requirement.
- **Host events:** `@ToAssistant` emits `continue_conversation` with `humanFriendlyMessage` and optional `params.context` unchanged, including `0` or `false`. `@OpenUrl` emits `open_url` with `params.url` and an empty message. Attach `formName` and `formState` for the triggering scope. Inside `signup`, the email is at `formState.signup.email.value`, alongside `componentType: "input"`. Outside forms omit `formName` and include page fields plus plain `$` values. The host decides what may leave the device. Never launch a URL directly; validate scheme and destination first.

### Tool support is a separate compatibility gate

Do not advertise tools until the host supplies an authorized provider and the runtime exposes enough dependency information. Until then, issue a capability diagnostic for a requested tool, never execute it, and stop a plan on a failed mutation. A missing tool must not turn a failed save into a success message.

The [current language spec §6.1](https://github.com/thesysdev/openui/blob/d347e541969ff2757e9f699977e5177bbfa3eb97/spec/language.md#61-query-lifecycle) requires indirect state dependencies, query-to-query ordering and `query-cycle` detection. [`StatementInfo` 0.1.0](https://docs.rs/openui/0.1.0/openui/struct.StatementInfo.html) exposes only name and kind. Evaluated arguments cannot distinguish a dependency from a coincidentally equal literal. Obtain dependency metadata from an upgraded or extended runtime before enabling automatic queries; do not scan source with regexes.

When enabled, schedule queries only after finish, wait for dependencies, retain previous results during refetch, discard stale replies, and cancel refresh timers on unmount. Use `Document::request` at mutation execution time. Reject concurrent runs of the same loading mutation, await its outcome and stop subsequent steps on failure. Query refreshes do not block the remaining plan. Send results back through `Inputs`, never automatically into chat history.

## 6. Recovery and verification plan

Bound source bytes, parser depth, expanded nodes, evaluation work, mounted controls and pending events. Use runtime `Limits` plus host limits before allocating native widgets. Drop the smallest invalid unit, preserve valid siblings, and retain the last good view on a renderer failure without leaving stale actions active. With no usable final entry, show a host-owned error state. Combine parser, evaluation and adapter diagnostics; preserve source, code, statement ID, component, path, message and hint. Clear on new streams, emit only changed lists after finish, and emit an empty list on recovery. Never log raw field contents by default.

Implement in this order. Each row is a release gate, **not a result already verified**.

| Gate | Evidence required |
| --- | --- |
| 1. Runtime and catalog | Pin dependencies. Compare exported schema order, root and bindings with generated prompt signatures. Run the [official fixture harness contract](https://github.com/thesysdev/openui/tree/d347e541969ff2757e9f699977e5177bbfa3eb97/spec/fixtures/1.0) using its own `library.json`, not the Rune product catalog. Record unsupported cases explicitly. |
| 2. Static and streaming views | Replay the syntax guide's sign-up example offline, whole and split inside strings, references and UTF-8 characters. Check partial title, late sibling insertion, repeated references, root fallback, invalid root, cycles, unknown children, cancellation and final batch equivalence. |
| 3. Native interaction | Use [Rune headless tooling](https://github.com/anomalyco/rune/blob/700d8b338ddfba20996ddef1f444b7e78ae9342c/crates/rune/README.md#agent-tooling) and `App::headless_runtime`. Focus before typing. Assert tab order, labels, error announcements, draft retention, isolation between messages, invalid submit suppression and exactly one valid event. Inspect `--tree` and `--snap` at narrow/wide sizes in both themes. |
| 4. Action semantics | Replay `interactions.json` and `validation.json`. Check ordered writes, reset, page versus form scope, falsy context, denied URL, stale click and failed mutation. Compare host events and state, not screenshots alone. |
| 5. Extensions | Gate tools on dependency/cycle fixtures and stale-response tests. Add [stored-message decoding](https://www.openui.com/docs/openui-lang/message-protocol) before replaying marked history. Merge [incremental edits](https://www.openui.com/docs/openui-lang/incremental-editing) only after the whole patch arrives. Test each capability before advertising it. |

Passing the pinned fixtures does not establish parity with all OpenUI clients. In particular, the Rune catalog is a subset of the React library, and the underlying Rust evaluator has [known differences](https://github.com/voxell-tech/openui-rs/blob/main/crates/openui/docs/compatibility.md#divergences-from-the-reference-implementation) in collation and validation.
