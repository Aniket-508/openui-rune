use openui_rune::{
    RenderSession,
    kit::{self, Kit},
    render,
};
use rune::{AppSpec, Cx, El, ScrollSpec, col, text};

#[derive(Default)]
struct Demo {
    session: RenderSession,
    dark: Option<bool>,
    message: String,
}
fn init() -> Demo {
    let mut demo = Demo::default();
    let program = std::env::var_os("OPENUI_FILE")
        .map(|file| std::fs::read_to_string(file).expect("Cannot read OPENUI_FILE"));
    let source = program.as_deref().unwrap_or(include_str!("signup.oui"));
    if !demo.session.replace(source) {
        eprintln!("Response rejected: {:?}", demo.session.diagnostics());
    }
    demo
}
fn view(s: &Demo, cx: &mut Cx<Demo>) -> El {
    let kit = Kit::neutral(s.dark.unwrap_or_else(|| cx.system_dark()));
    let mut overlays = Vec::new();
    let response = render(s, &kit, &mut overlays, |s| &s.session, |s| &mut s.session);
    let mut body = col()
        .w_full()
        .h_full()
        .fill(kit.c.page)
        .padding(24.)
        .gap(18.)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(response);
    if !s.message.is_empty() {
        body = body.child(
            text(&s.message)
                .font(kit.ty.ui)
                .color(kit.c.text_muted)
                .wrap(),
        );
    }
    for issue in s.session.diagnostics() {
        body = body.child(
            text(&issue.message)
                .font(kit.ty.small)
                .color(kit.c.danger.fg)
                .wrap(),
        );
    }
    kit::root(body, overlays)
}
fn main() {
    rune::run(AppSpec::<Demo> {
        scenes: &[
            ("light", |s| s.dark = Some(false)),
            ("dark", |s| s.dark = Some(true)),
            ("insights", |s| {
                assert!(s.session.replace(include_str!("insights.oui")));
            }),
        ],
        poll: Some(|s, _, _| {
            let Some(event) = s.session.drain_events().pop() else {
                return false;
            };
            s.message = format!(
                "Local event: {} {}",
                event.kind, event.human_friendly_message
            );
            true
        }),
        ..AppSpec::new("OpenUI · Rune", (520., 540.), init, view)
    });
}
