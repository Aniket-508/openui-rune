---
cargo/openui-rune: minor
---

Use `RenderSession` without Rune by disabling default features, or register interactive string fields with `Library::builder()`. Batch tokens with `push_many`, inspect `try_press` outcomes and schedule refreshes with `next_wake`. Tool requests are limited to 128 active and 128 deferred.

Overlapping mutations now retain their own follow-ups. Named forms emit only their own values and retry sections discard superseded defaults. Fix keyboard submission, Callout visibility, Markdown operators and negative stacked bars, and cache table cells across redraws.

Rust 1.98 is now required. Custom library fingerprints include defaults instead of help text; previously saved custom replies need the original library or migration. Built-in library versions are unchanged.
