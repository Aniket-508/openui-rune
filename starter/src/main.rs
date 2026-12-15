use openui_rune::{
    ComponentDef, Library, Param, Renderer, Type,
    rune::{self, AppSpec},
};

fn init() -> Renderer {
    let mut library = Library::default();
    library
        .register(
            ComponentDef::new("Badge", "Show the current build status")
                .param(Param::required("label", Type::String)),
            |props, kit| rune::text(format!("Build: {}", props.string("label"))).font(kit.ty.ui),
        )
        .expect("valid Badge schema");
    let mut ui = Renderer::new(library);
    ui.set_source(
        r#"root = Stack([status, start, notify])
$status = "Ready"
status = Badge($status)
start = Button("Start build", @Set($status, "Running"))
notify = Button("Report status", @ToAssistant($status))"#,
    );
    ui
}

fn main() {
    rune::run(AppSpec::<Renderer> {
        poll: Some(|ui, _, _| {
            for event in ui.drain_events() {
                println!("{}: {}", event.kind, event.human_friendly_message);
            }
            false
        }),
        ..AppSpec::new("Build status", (400., 240.), init, Renderer::view)
    });
}

#[test]
fn status_reaches_the_host() {
    use rune::{App, Env};
    let size = (400., 240.);
    let mut app = App::new(AppSpec::new("Test", size, init, Renderer::view))
        .headless_runtime(size, Env::default());
    app.frame(0.);
    assert!(
        app.state.diagnostics().is_empty(),
        "{:?}",
        app.state.diagnostics()
    );
    for button in ["start", "notify"] {
        let key = app.state.session().widget_key(button).unwrap();
        let (x, y) = app.find(&key).unwrap();
        app.pointer_down(x, y);
        app.pointer_up(x, y);
        app.frame(0.02);
    }
    assert!(
        app.elements()
            .iter()
            .any(|el| el.text.as_deref() == Some("Build: Running"))
    );
    assert_eq!(
        app.state.drain_events()[0].human_friendly_message,
        "Running"
    );
}
