//! One-turn chat playground. Replay local OpenUI messages without a model or network.
use openui_rune::{
    HostEvent, RenderSession, StreamId,
    kit::{self, Kit},
    render, theme,
    theme::zinc::*,
};
use regex::Regex;
use rune::{
    AppSpec, Color, Cx, El, Icon, ScrollSpec, Shadow, Span, TextEdit, TextStyle, Tx, col, el, icon,
    rich, row, text, text_input,
};
use std::{sync::LazyLock, time::Duration};

struct Example {
    name: &'static str,
    prompt: &'static str,
    program: &'static str,
    binding: Option<&'static str>,
}

const EXAMPLES: [Example; 4] = [
    Example {
        name: "Orders",
        prompt: "Show me this week's orders by region.",
        program: include_str!("insights.oui"),
        binding: Some("$region"),
    },
    Example {
        name: "Sign up",
        prompt: "Make a sign-up form for the waitlist.",
        program: include_str!("signup.oui"),
        binding: None,
    },
    Example {
        name: "Tickets",
        prompt: "Help me price tickets for demo night.",
        program: include_str!("tickets.oui"),
        binding: Some("$guests"),
    },
    Example {
        name: "Launch",
        prompt: "Give me the launch brief for Friday.",
        program: include_str!("showcase.oui"),
        binding: None,
    },
];

struct Chat {
    session: RenderSession,
    selected: usize,
    question: String,
    draft: TextEdit,
    stream: Option<(StreamId, f64)>,
    event: Option<HostEvent>,
    hint: bool,
}

impl Chat {
    fn new() -> Self {
        let mut chat = Self {
            session: RenderSession::default(),
            selected: 0,
            question: String::new(),
            draft: TextEdit::new(""),
            stream: None,
            event: None,
            hint: false,
        };
        chat.open(0);
        chat
    }

    fn open(&mut self, index: usize) {
        self.selected = index;
        self.question = EXAMPLES[index].prompt.to_owned();
        self.draft.replace_text("");
        self.hint = false;
        self.event = None;
        self.stream = Some((self.session.begin(), 0.));
    }

    fn send(&mut self) {
        let prompt = self.draft.text.trim();
        if prompt.is_empty() {
            return;
        }
        let lower = prompt.to_ascii_lowercase();
        let Some(index) = [
            ["order", "sales", "region"],
            ["sign", "form", "waitlist"],
            ["ticket", "pass", "guest"],
            ["launch", "brief", "release"],
        ]
        .iter()
        .position(|words| words.iter().any(|word| lower.contains(word))) else {
            self.hint = true;
            return;
        };
        let question = prompt.to_owned();
        self.open(index);
        self.question = question;
    }

    fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        if let Some((id, due)) = self.stream {
            if now < due {
                tx.wake_after(Duration::from_secs_f64(due - now));
                return false;
            }
            let program = EXAMPLES[self.selected].program;
            let rest = &program[self.session.source().len()..];
            if let Some(line) = rest.split_inclusive('\n').next() {
                if self.session.push(id, line) {
                    self.stream = Some((id, now + 0.15));
                    tx.wake_after(Duration::from_millis(150));
                } else {
                    self.stream = None;
                }
            } else {
                self.stream = None;
                // Problems with the finished reply surface in the inspector's diagnostics.
                let _ = self.session.finish(id);
            }
            return true;
        }
        if let Some(event) = self.session.drain_events().pop() {
            self.event = Some(event);
            return true;
        }
        false
    }
}

/// The OpenUI dog, cut from the official wordmark.
static OPENUI_MARK: Icon = Icon::svg("openui-mark", include_str!("openui-mark.svg"));

fn c(rgb: u32) -> Color {
    Color::srgb(rgb)
}

fn label(value: &str, size: f32, weight: f32, color: u32) -> El {
    text(value)
        .font(TextStyle::new(size, weight).lh(size + 6.))
        .color(c(color))
}

/// shadcn's shadow-xs: the one quiet drop shadow under controls.
fn shadow_xs(e: El) -> El {
    e.box_shadow(Shadow {
        y: 1.,
        blur: 2.,
        color: Color::BLACK.alpha(0.05),
        ..Shadow::default()
    })
}

/// The dog in a small bordered circle, used as the assistant's avatar.
fn avatar() -> El {
    row()
        .size(32., 32.)
        .radius(16.)
        .center()
        .fill(c(0xffffff))
        .border(1., c(Z200))
        .child(icon(&OPENUI_MARK, 22.))
}

fn header(s: &Chat) -> El {
    let mut tabs = row().center_y().padding(3.).radius(10.).fill(c(Z100));
    for (i, sample) in EXAMPLES.iter().enumerate() {
        let active = i == s.selected;
        let mut tab = row()
            .key(format!("demo-{i}"))
            .role("button")
            .label(sample.name)
            .center()
            .h(30.)
            .px(14.)
            .radius(7.)
            .on_press(move |s: &mut Chat| s.open(i))
            .child(label(
                sample.name,
                14.,
                500.,
                if active { Z950 } else { Z500 },
            ));
        if active {
            tab = shadow_xs(tab.fill(c(0xffffff)));
        } else {
            tab = tab.hover_fill(c(Z200).alpha(0.6));
        }
        tabs = tabs.child(tab);
    }
    row()
        .h(76.)
        .w_full()
        .px(26.)
        .center_y()
        .justify_between()
        .fill(c(0xffffff))
        .border_sides([0., 0., 1., 0.], c(Z200))
        .child(
            row()
                .gap(10.)
                .center_y()
                .child(icon(&OPENUI_MARK, 34.))
                .child(label("OpenUI for Rune", 17., 600., Z950)),
        )
        .child(tabs)
}

fn composer(s: &Chat) -> El {
    let editor = text_input(&s.draft, TextStyle::new(15., 400.))
        .key("composer")
        .label("Ask about orders, sign up, tickets or the launch")
        .placeholder(
            "Ask about orders, sign up, tickets or the launch...",
            c(Z500),
        )
        .color(c(Z950))
        .h(42.)
        .w(0.)
        .grow(1.)
        .padding(11.)
        .on_edit(|s: &mut Chat| &mut s.draft)
        .on_submit(|s: &mut Chat, _| s.send());
    let idle = s.draft.text.trim().is_empty();
    let send = shadow_xs(
        row()
            .key("send")
            .role("button")
            .label("Send")
            .disabled(idle)
            .center()
            .px(16.)
            .h(36.)
            .radius(8.)
            .fill(c(Z900).alpha(if idle { 0.5 } else { 1. }))
            .hover_fill(c(Z800))
            .child(label("Send", 14., 500., Z50))
            .on_press(Chat::send),
    );
    col()
        .w_full()
        .gap(9.)
        .px(30.)
        .pb(20.)
        .child(shadow_xs(
            row()
                .w_full()
                .center_y()
                .padding(8.)
                .radius(12.)
                .fill(c(0xffffff))
                .border(1., c(Z200))
                .child(editor)
                .child(send),
        ))
        .child(
            label(
                if s.hint {
                    "Try one of the four local topics: orders, sign up, tickets or the launch."
                } else {
                    "Local demo · Each prompt replays a sample response."
                },
                12.,
                400.,
                if s.hint { Z950 } else { Z500 },
            )
            .wrap(),
        )
}

// Highlight only the tokens used in the bundled examples. The bytes shown are the parser input.
fn source(s: &str) -> El {
    static TOKENS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#""[^"\n]*"|[@$]\w+|\b[A-Z]\w+|\b\d+\b|\b\w+ ="#).unwrap());
    let spans = TOKENS
        .find_iter(s)
        .map(|token| {
            let span = Span::new(token.start(), token.end());
            match token.as_str().as_bytes()[0] {
                b'"' => span.color(c(Z400)),
                b'$' | b'@' => span.color(c(Z200)).weight(600.),
                b'A'..=b'Z' => span.color(c(Z50)),
                b'0'..=b'9' => span.color(c(Z300)),
                _ => span.color(c(Z50)),
            }
        })
        .collect();
    rich(s, spans)
        .font(TextStyle::new(13., 400.).mono().lh(22.))
        .color(c(Z500))
        .w_full()
        .wrap()
        .selectable(true)
}

fn inspector(s: &Chat) -> El {
    let busy = s.stream.is_some();
    let dot = el().size(8., 8.).radius(4.);
    let dot = if busy {
        dot.fill(c(Z50)).box_shadow(Shadow {
            spread: 3.,
            color: c(Z50).alpha(0.15),
            ..Shadow::default()
        })
    } else {
        dot.fill(c(Z600))
    };
    let heading = row()
        .w_full()
        .h(76.)
        .center_y()
        .justify_between()
        .child(
            row()
                .center_y()
                .gap(14.)
                .child(label("OpenUI Lang", 15., 600., Z50))
                .child(
                    el().key("copy")
                        .role("button")
                        .label("Copy source")
                        .px(10.)
                        .h(28.)
                        .radius(6.)
                        .center()
                        .fill(c(Z950))
                        .border(1., c(Z800))
                        .hover_fill(c(Z800))
                        .child(label("Copy source", 12., 500., Z50))
                        .on_press(|s: &mut Chat, tx: &mut Tx| {
                            tx.copy(s.session.source().to_owned())
                        }),
                ),
        )
        .child(row().gap(8.).center_y().child(dot).child(label(
            if busy { "Streaming" } else { "Complete" },
            13.,
            500.,
            Z400,
        )));
    let mut status = col()
        .w_full()
        .gap(6.)
        .radius(12.)
        .padding(16.)
        .fill(c(Z900))
        .border(1., c(Z800));
    if let Some(event) = &s.event {
        status = status
            .child(label(&format!("Host event · {}", event.kind), 13., 600., Z50).key("event-type"))
            .child(source(&event.form_state.to_string()).key("event-data"));
    }
    if let Some(name) = EXAMPLES[s.selected].binding {
        status = status.child(label("Live binding", 12., 500., Z400).key("binding-label"));
        if let Some(value) = s.session.state(name) {
            status =
                status.child(source(&format!("{name} = {}", value.to_json())).key("binding-value"));
        }
    } else if s.event.is_none() {
        status = status
            .child(label("Host events", 12., 500., Z400))
            .child(label("Waiting for a form action", 14., 400., Z300));
    }
    col()
        .w(0.)
        .grow(0.45)
        .min_w(0.)
        .h_full()
        .px(26.)
        .pb(24.)
        .fill(c(Z950))
        .child(heading)
        .child(el().w_full().h(1.).fill(c(Z800)))
        .child(
            col()
                .w_full()
                .grow(1.)
                .min_h(0.)
                .py(20.)
                .scroll(ScrollSpec { stick_bottom: true })
                .child(source(s.session.source())),
        )
        .child(status)
}

fn view(s: &Chat, _: &mut Cx<Chat>) -> El {
    let kit: Kit = theme(false);
    let mut overlays = Vec::new();
    let response = render(s, &kit, &mut overlays, |s| &s.session, |s| &mut s.session);
    let question = row().w_full().child(el().grow(1.)).child(
        col()
            .shrink()
            .radius(14.)
            .px(18.)
            .py(12.)
            .fill(c(Z100))
            .child(label(&s.question, 15., 400., Z950).wrap().shrink()),
    );
    // shadcn's shadow-sm under cards.
    let card = col()
        .key(format!("reply-{}", s.selected))
        .w_full()
        .padding(20.)
        .radius(14.)
        .fill(c(0xffffff))
        .border(1., c(Z200))
        .box_shadow(Shadow {
            y: 1.,
            blur: 3.,
            color: Color::BLACK.alpha(0.06),
            ..Shadow::default()
        });
    let reply = col()
        .w_full()
        .gap(12.)
        .child(
            row()
                .center_y()
                .gap(10.)
                .child(avatar())
                .child(label("Rune", 14., 600., Z950)),
        )
        .child(card.child(response));
    let mut transcript = col()
        .w_full()
        .grow(1.)
        .min_h(0.)
        .px(30.)
        .py(22.)
        .gap(18.)
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .child(question.key("question"))
        .child(reply.key("reply"));
    if let Some(event) = &s.event {
        transcript = transcript.child(
            label(
                &format!("Received locally: {}", event.human_friendly_message),
                14.,
                500.,
                Z500,
            )
            .key("receipt")
            .wrap(),
        );
    }
    let chat = col()
        .w(0.)
        .grow(0.55)
        .min_w(0.)
        .h_full()
        .fill(c(0xffffff))
        .child(header(s))
        .child(transcript)
        .child(composer(s));
    kit::root(
        row()
            .w_full()
            .h_full()
            .fill(c(0xffffff))
            .child(chat)
            .child(inspector(s)),
        overlays,
    )
}

fn main() {
    rune::run(AppSpec {
        scenes: &[
            ("signup", |s: &mut Chat| s.open(1)),
            ("tickets", |s| s.open(2)),
            ("launch", |s| s.open(3)),
        ],
        poll: Some(Chat::poll),
        ..AppSpec::new("OpenUI for Rune", (1200., 800.), Chat::new, view)
    });
}
