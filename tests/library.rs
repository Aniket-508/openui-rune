use openui_rune::{
    ComponentDef, Library, Param, Phase, Renderer, Type,
    rune::{self, App, AppSpec, Cx, El, Env},
};

fn badge() -> ComponentDef {
    ComponentDef::new("Badge", "Status label")
        .param(Param::required("label", Type::String))
        .param(Param::optional("tone", Type::String).with_default("green"))
}

#[test]
fn fallible_views_show_a_fallback_without_panicking() {
    let mut builder = Library::builder();
    builder
        .register_fallible(badge(), |_, _| Err("unavailable"))
        .unwrap();
    let library = builder.build();
    let size = (440., 390.);
    let mut rt = App::new(AppSpec::new(
        "Test",
        size,
        Renderer::default,
        Renderer::view,
    ))
    .headless_runtime(size, Env::default());
    rt.update(|ui, _| {
        *ui = Renderer::new(library);
        assert!(ui.set_source(r#"root = Stack([Badge("Ready")])"#));
    });
    rt.frame(0.);
    assert!(rt.a11y_json().contains("Badge failed to render"));
}

#[test]
fn a_registered_field_edits_and_dispatches_from_a_native_callback() {
    fn init() -> Renderer {
        let mut builder = Library::builder();
        builder
            .register_field("DayPicker", "Choose a day", |props, kit| {
                let (field, value) = props.field().unwrap();
                openui_rune::kit::Button::new(if value.is_empty() { "Pick" } else { value })
                    .on_press(move |ui: &mut Renderer, _: &mut rune::Tx| {
                        assert!(field.edit(ui.session_mut(), "Monday"));
                        assert_eq!(
                            field.press(ui.session_mut()),
                            openui_rune::PressOutcome::Executed
                        );
                    })
                    .build(kit)
            })
            .unwrap();
        let mut ui = Renderer::new(builder.build());
        assert!(ui.set_source(
            r#"root = Stack([day])
day = DayPicker("day", $day, null, @ToAssistant("Picked"))"#
        ));
        ui
    }
    let size = (440., 390.);
    let mut rt = App::new(AppSpec::new("Test", size, init, Renderer::view))
        .headless_runtime(size, Env::default());
    rt.frame(0.);
    let (x, y) = rt
        .find(&rt.state.session().widget_key("day").unwrap())
        .unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.02);
    assert_eq!(rt.state.drain_events()[0].form_state["$day"], "Monday");
    assert!(rt.a11y_json().contains("Monday"));
}

fn library() -> Library {
    let mut lib = Library::default();
    lib.register(badge(), |props, kit| {
        rune::text(format!(
            "{}: {}",
            props.string("tone"),
            props.string("label")
        ))
        .font(kit.ty.ui)
    })
    .unwrap();
    lib
}

#[test]
fn schema_and_native_view_share_a_definition() {
    let lib = library();
    let spec = lib.spec();
    let defs = &spec["schema"]["$defs"];
    assert_eq!(defs["Badge"]["properties"]["tone"]["default"], "green");
    assert_eq!(defs["Badge"]["required"], serde_json::json!(["label"]));
    for (name, slot) in [
        ("Stack", "children"),
        ("Card", "children"),
        ("TabItem", "content"),
    ] {
        assert!(
            defs[name]["properties"][slot]["items"]["anyOf"]
                .as_array()
                .unwrap()
                .iter()
                .any(|item| item["$ref"] == "#/$defs/Badge")
        );
    }
    struct Host {
        reply: Renderer,
    }
    fn init() -> Host {
        let mut reply = Renderer::new(library());
        reply.begin();
        assert!(reply.push("root = Stack([Card([status]), change])\n$status = \"Ready\"\n"));
        assert!(
            reply.push(
                "status = Badge($status)\nchange = Button(\"Go\", @Set($status, \"Running\"))"
            )
        );
        assert!(reply.finish());
        assert!(reply.diagnostics().is_empty(), "{:?}", reply.diagnostics());
        Host { reply }
    }
    fn view(s: &Host, cx: &mut Cx<Host>) -> El {
        Renderer::embed(s, cx, |s| &s.reply, |s| &mut s.reply)
    }
    let size = (440., 390.);
    let mut rt =
        App::new(AppSpec::new("Test", size, init, view)).headless_runtime(size, Env::default());
    rt.frame(0.);
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.text.as_deref() == Some("green: Ready"))
    );
    let (x, y) = rt
        .find(&rt.state.reply.session().widget_key("change").unwrap())
        .unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.02);
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.text.as_deref() == Some("green: Running"))
    );
}

#[test]
fn invalid_definitions_are_atomic_and_clones_are_isolated() {
    let mut lib = library();
    let previous = lib.clone();
    for bad in [
        badge(),
        ComponentDef::new("Stack", "override"),
        ComponentDef::new("ActionExpression", "reserved"),
        ComponentDef::new("Banner", "bad order")
            .param(Param::optional("hint", Type::String))
            .param(Param::required("label", Type::String)),
        ComponentDef::new("Banner", "unsupported")
            .param(Param::required("onClick", Type::action())),
        ComponentDef::new("Banner", "bad default")
            .param(Param::optional("n", Type::Number).with_default("string")),
    ] {
        assert!(lib.register(bad, |_, _| rune::col()).is_err());
        assert_eq!(lib.spec(), previous.spec());
    }
    lib.register(ComponentDef::new("Logo", "Logo"), |_, _| rune::text("Logo"))
        .unwrap();
    let mut ui = Renderer::new(lib);
    ui.set_source("root = Stack([Logo()])");
    assert!(ui.diagnostics().is_empty());
    let stored = ui.session().stored_message();
    let mut old = Renderer::new(previous);
    assert!(!old.session_mut().load_message(&stored));
    assert_eq!(old.diagnostics()[0].code, "library-mismatch");
    old.set_source("root = Stack([Logo()])");
    assert!(!old.diagnostics().is_empty());
    old.set_source("root = Stack([Buttons([Badge(\"bad slot\")])])");
    assert!(old.diagnostics().iter().any(|i| i.code == "type-mismatch"));
}

#[test]
fn cancellation_replacement_and_actions_are_isolated() {
    let mut ui = Renderer::default();
    assert!(!ui.push("late"));
    let old = ui.begin();
    assert!(ui.push("root = Stack([title])\n"));
    assert!(ui.cancel());
    assert!(!ui.finish());
    ui.begin();
    assert!(!ui.session_mut().push(old, "old"));
    assert!(ui.set_source("root = Stack([ok])\nok = Button(\"OK\", @ToAssistant(\"accepted\"))"));
    assert!(!ui.push("late"));
    assert_eq!(ui.session().phase(), Phase::Finished);
    assert!(ui.session_mut().press("ok"));
    assert_eq!(ui.drain_events()[0].human_friendly_message, "accepted");
    assert!(ui.drain_events().is_empty());
}
