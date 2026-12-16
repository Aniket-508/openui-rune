//! One-turn chat playground. Replay local OpenUI messages without a model or network.
use openui_rune::{
    HostEvent, RenderSession, StreamId,
    kit::{self, Kit},
    render,
};
use regex::Regex;
use rune::{
    AppSpec, Color, Cx, El, ScrollSpec, Span, TextEdit, TextStyle, Tx, col, el, rich, row, text,
    text_input,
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

const INK: u32 = 0x171a32;
const MUTED: u32 = 0x656a82;
const VIOLET: u32 = 0x5e4ce5;
const NIGHT: u32 = 0x17192c;
const MINT: u32 = 0x68e7cd;

fn label(value: &str, size: f32, weight: f32, color: u32) -> El {
    text(value)
        .font(TextStyle::new(size, weight).lh(size + 6.))
        .color(Color::srgb(color))
}

fn mark() -> El {
    let mut logo = row()
        .size(32., 32.)
        .radius(10.)
        .center()
        .gap(2.)
        .fill(Color::srgb(VIOLET));
    for height in [9., 19., 13.] {
        logo = logo.child(el().size(4., height).radius(2.).fill(Color::srgb(0xffffff)));
    }
    logo
}

fn header(s: &Chat) -> El {
    let mut tabs = row()
        .center_y()
        .gap(4.)
        .padding(4.)
        .radius(12.)
        .fill(Color::srgb(0xedeff6));
    for (i, sample) in EXAMPLES.iter().enumerate() {
        let active = i == s.selected;
        tabs = tabs.child(
            row()
                .key(format!("demo-{i}"))
                .role("button")
                .label(sample.name)
                .center()
                .h(32.)
                .px(15.)
                .radius(9.)
                .fill(Color::srgb(if active { 0xffffff } else { 0xedeff6 }))
                .hover_fill(Color::srgb(0xf7f8ff))
                .on_press(move |s: &mut Chat| s.open(i))
                .child(label(
                    sample.name,
                    14.,
                    600.,
                    if active { VIOLET } else { MUTED },
                )),
        );
    }
    row()
        .h(76.)
        .w_full()
        .px(26.)
        .center_y()
        .justify_between()
        .fill(Color::srgb(0xffffff))
        .child(
            row()
                .gap(10.)
                .center_y()
                .child(mark())
                .child(label("OpenUI", 21., 700., INK))
                .child(label("/", 20., 400., 0xacaec0))
                .child(label("Rune", 21., 600., VIOLET)),
        )
        .child(tabs)
}

fn composer(s: &Chat) -> El {
    let editor = text_input(&s.draft, TextStyle::new(15., 450.))
        .key("composer")
        .label("Ask about orders, sign up, tickets or the launch")
        .placeholder(
            "Ask about orders, sign up, tickets or the launch...",
            Color::srgb(MUTED),
        )
        .color(Color::srgb(INK))
        .h(42.)
        .w(0.)
        .grow(1.)
        .padding(11.)
        .on_edit(|s: &mut Chat| &mut s.draft)
        .on_submit(|s: &mut Chat, _| s.send());
    let send = row()
        .key("send")
        .role("button")
        .label("Send")
        .disabled(s.draft.text.trim().is_empty())
        .center()
        .px(18.)
        .h(38.)
        .radius(10.)
        .fill(Color::srgb(VIOLET))
        .hover_fill(Color::srgb(0x4934c5))
        .child(label("Send", 14., 650., 0xffffff))
        .on_press(Chat::send);
    col()
        .w_full()
        .gap(9.)
        .px(30.)
        .pb(20.)
        .child(
            row()
                .w_full()
                .center_y()
                .padding(8.)
                .radius(16.)
                .fill(Color::srgb(0xffffff))
                .border(1., Color::srgb(0xd6d8e9))
                .child(editor)
                .child(send),
        )
        .child(
            label(
                if s.hint {
                    "Try one of the four local topics: orders, sign up, tickets or the launch."
                } else {
                    "Local demo   /   Each prompt replays a sample response."
                },
                12.,
                500.,
                if s.hint { VIOLET } else { MUTED },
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
            let color = match token.as_str().as_bytes()[0] {
                b'"' => MINT,
                b'$' | b'@' => 0xffb994,
                b'A'..=b'Z' => 0xbda7ff,
                b'0'..=b'9' => 0xffd088,
                _ => 0x8cbfff,
            };
            Span::new(token.start(), token.end()).color(Color::srgb(color))
        })
        .collect();
    rich(s, spans)
        .font(TextStyle::new(14., 450.).mono().lh(22.))
        .color(Color::srgb(0xe9ebfe))
        .w_full()
        .wrap()
        .selectable(true)
}

fn inspector(s: &Chat) -> El {
    let busy = s.stream.is_some();
    let heading = row()
        .w_full()
        .h(76.)
        .center_y()
        .justify_between()
        .child(
            row()
                .center_y()
                .gap(14.)
                .child(label("OpenUI Lang", 17., 650., 0xffffff))
                .child(
                    el().key("copy")
                        .role("button")
                        .label("Copy source")
                        .px(10.)
                        .h(28.)
                        .radius(7.)
                        .center()
                        .fill(Color::srgb(0x30344e))
                        .hover_fill(Color::srgb(0x404565))
                        .child(label("Copy source", 12., 550., 0xe9ebfe))
                        .on_press(|s: &mut Chat, tx: &mut Tx| {
                            tx.copy(s.session.source().to_owned())
                        }),
                ),
        )
        .child(
            row()
                .gap(8.)
                .center_y()
                .child(el().size(8., 8.).radius(4.).fill(Color::srgb(if busy {
                    0xffc48d
                } else {
                    MINT
                })))
                .child(label(
                    if busy { "Streaming" } else { "Complete" },
                    13.,
                    550.,
                    0xd3d7e8,
                )),
        );
    let mut status = col()
        .w_full()
        .gap(6.)
        .radius(12.)
        .padding(16.)
        .fill(Color::srgb(0x262a42));
    if let Some(event) = &s.event {
        status = status
            .child(
                label(&format!("Host event   /   {}", event.kind), 13., 600., MINT)
                    .key("event-type"),
            )
            .child(source(&event.form_state.to_string()).key("event-data"));
    }
    if let Some(name) = EXAMPLES[s.selected].binding {
        status = status.child(label("Live binding", 13., 600., 0xabb2cf).key("binding-label"));
        if let Some(value) = s.session.state(name) {
            status = status.child(
                source(&format!("{name} = {}", openui_rune::json_value(value)))
                    .key("binding-value"),
            );
        }
    } else if s.event.is_none() {
        status = status
            .child(label("Host events", 13., 600., 0xabb2cf))
            .child(label("Waiting for a form action", 15., 500., 0xe9ebfe));
    }
    col()
        .w(0.)
        .grow(0.45)
        .min_w(0.)
        .h_full()
        .px(26.)
        .pb(24.)
        .fill(Color::srgb(NIGHT))
        .child(heading)
        .child(el().w_full().h(1.).fill(Color::srgb(0x373a52)))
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
    let kit = Kit::neutral(false);
    let mut overlays = Vec::new();
    let response = render(s, &kit, &mut overlays, |s| &s.session, |s| &mut s.session);
    let question = row().w_full().child(el().grow(1.)).child(
        col()
            .shrink()
            .radius(16.)
            .px(18.)
            .py(12.)
            .fill(Color::srgb(0xe7e5ff))
            .child(label(&s.question, 15., 550., 0x362b81).wrap().shrink()),
    );
    let reply = col()
        .w_full()
        .gap(12.)
        .child(
            row()
                .center_y()
                .gap(9.)
                .child(mark())
                .child(label("Rune", 16., 650., INK)),
        )
        .child(
            col()
                .key(format!("reply-{}", s.selected))
                .w_full()
                .padding(20.)
                .radius(16.)
                .fill(Color::srgb(0xffffff))
                .border(1., Color::srgb(0xe1e3ef))
                .child(response),
        );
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
                600.,
                0x087466,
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
        .fill(Color::srgb(0xf5f6fb))
        .child(header(s))
        .child(transcript)
        .child(composer(s));
    kit::root(
        row().w_full().h_full().child(chat).child(inspector(s)),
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
        ..AppSpec::new("OpenUI / Rune", (1200., 800.), Chat::new, view)
    });
}
