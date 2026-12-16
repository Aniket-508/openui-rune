---
cargo/openui-rune: minor
---

The renderer now draws with a black-and-white theme modelled on shadcn/ui's neutral zinc palette, exported as `openui_rune::theme(dark)` with its colours in `openui_rune::theme::zinc`. Cards are framed with a hairline border instead of Kit's accent rule. Callouts follow shadcn's Alert, buttons and badges its variants, and charts are greyscale. Only errors are red. Tables now fill the width they are given instead of staying at their minimum width. To keep your own look, pass your Kit theme to `openui_rune::render`.
