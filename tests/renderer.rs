use openui_rune::{Phase, RenderSession, kit, render};
use rune::{App, AppSpec, Cx, El, Env, Key, KeyEvent, Runtime};

fn init() -> RenderSession {
    RenderSession::new()
}
fn view(s: &RenderSession, _: &mut Cx<RenderSession>) -> El {
    let mut overlays = Vec::new();
    let k = kit::Kit::neutral(false);
    let body = render(s, &k, &mut overlays, |s| s, |s| s);
    kit::root(body.w_full(), overlays)
}
fn app() -> Runtime<RenderSession> {
    let size = (440., 600.);
    App::new(AppSpec::new("Renderer", size, init, view)).headless_runtime(size, Env::default())
}
fn tap(rt: &mut Runtime<RenderSession>, key: &str) {
    let (x, y) = rt
        .find(key)
        .unwrap_or_else(|| panic!("Missing control {key}: {}", rt.a11y_json()));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.02);
}
fn type_text(rt: &mut Runtime<RenderSession>, text: &str) {
    rt.key(KeyEvent::from(Key::Text(text.into())));
    rt.frame(0.02);
}

#[test]
fn repeated_references_have_independent_widget_keys_and_shared_binding() {
    let mut rt = app();
    rt.update(|s, _| {
        s.replace("root = Stack([x,x])\nx = Input(\"name\",null,null,null,$name)");
    });
    rt.frame(0.);
    let editors: Vec<_> = rt
        .elements()
        .into_iter()
        .filter(|el| el.path.ends_with("/value/input"))
        .collect();
    assert_eq!(editors.len(), 2);
    assert_ne!(editors[0].path, editors[1].path);
    tap(&mut rt, &editors[1].path);
    type_text(&mut rt, "Ada");
    assert_eq!(rt.state.state("$name").unwrap().as_str(), Some("Ada"));
    let updated = rt.elements();
    for editor in &editors {
        let field = updated.iter().find(|e| e.path == editor.path).unwrap();
        assert_eq!(field.text.as_deref(), Some("Ada"), "{}", field.path);
        assert_eq!(field.focused, field.path == editors[1].path);
    }
}

#[test]
fn property_order_survives_the_spec_wire_format() {
    let wire = serde_json::to_string(&openui_rune::catalog::spec()).unwrap();
    let spec: serde_json::Value = serde_json::from_str(&wire).unwrap();
    let defs = &spec["schema"]["$defs"];
    for (component, signature) in [
        ("Card", "children variant direction gap align justify wrap"),
        ("Form", "name buttons fields"),
        ("Button", "label action variant type size"),
        ("Input", "name placeholder type rules value"),
        ("Select", "name items placeholder rules value size"),
        ("BarChart", "labels series variant xLabel yLabel height"),
    ] {
        let names = defs[component]["properties"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str);
        assert!(names.eq(signature.split_whitespace()), "{component}");
    }
}

#[test]
fn native_signup_validates_then_emits_once() {
    let mut rt = app();
    rt.update(|s, _| {
        s.replace(include_str!("../examples/signup.oui"));
    });
    rt.frame(0.);
    let submit = rt.state.widget_key("submitBtn").unwrap();
    assert!(rt.a11y_json().contains("Email"));
    tap(&mut rt, &submit);
    assert!(rt.state.drain_events().is_empty());
    assert!(rt.a11y_json().contains("This field is required."));
    type_text(&mut rt, "Ada");
    rt.key(KeyEvent::from(Key::Tab));
    rt.frame(0.02);
    type_text(&mut rt, "ada@example.com");
    tap(&mut rt, &submit);
    let events = rt.state.drain_events();
    assert_eq!(events.len(), 1, "{}", rt.a11y_json());
    assert_eq!(events[0].form_state["signup"]["name"]["value"], "Ada");
    assert_eq!(
        events[0].form_state["signup"]["email"]["value"],
        "ada@example.com"
    );
}
#[test]
fn a_late_sibling_does_not_steal_edit_focus() {
    let mut rt = app();
    let token = rt.state.begin();
    rt.update(|s, _| {
        s.push(
            token,
            "root = Stack([intro, field])\nfield = Input(\"name\", null, null, null, $q)\n",
        );
    });
    rt.frame(0.);
    let field = rt.state.widget_key("field").unwrap();
    tap(&mut rt, &field);
    type_text(&mut rt, "Ax");
    rt.key(KeyEvent::from(Key::Left));
    rt.frame(0.02);
    rt.update(|s, _| {
        s.push(token, "intro = TextContent(\"Intro\")\n");
        s.finish(token);
    });
    rt.frame(0.02);
    type_text(&mut rt, "da");
    assert_eq!(rt.state.state("$q").unwrap().as_str(), Some("Adax"));
}
#[test]
fn native_select_and_tab_update_the_visible_data() {
    let mut rt = app();
    rt.update(|s, _| {
        s.replace(include_str!("../examples/insights.oui"));
    });
    rt.frame(0.);
    assert!(
        rt.state.diagnostics().is_empty(),
        "{:?}",
        rt.state.diagnostics()
    );
    let picker = rt.state.widget_key("picker").unwrap();
    tap(&mut rt, &picker);
    tap(
        &mut rt,
        &format!("{}-option-east", picker.strip_suffix("-trigger").unwrap()),
    );
    assert_eq!(rt.state.state("$region").unwrap().as_str(), Some("east"));
    assert!(rt.a11y_json().contains("Orders: 245"));
    tap(&mut rt, "segment1");
    assert!(rt.state.widget_key("table").is_some(), "{}", rt.a11y_json());
    assert!(rt.a11y_json().contains("Mon"));
}
#[test]
fn stream_boundaries_isolation_and_recovery() {
    let mut s = init();
    let token = s.begin();
    s.push(
        token,
        "root = Stack([title, form])\ntitle = TextContent(\"Hé",
    );
    assert!(s.widget_key("title").is_some());
    assert!(s.diagnostics().is_empty());
    assert!(s.cancel(token));
    assert!(!s.finish(token));
    let next = s.begin();
    assert!(!s.push(token, "bad"));
    for c in include_str!("../examples/signup.oui").chars() {
        assert!(s.push(next, c.encode_utf8(&mut [0; 4])));
    }
    s.finish(next);
    let mut t = init();
    t.replace(s.source());
    assert_eq!(s.evaluation().root(), t.evaluation().root());
    assert_ne!(s.widget_key("submitBtn"), t.widget_key("submitBtn"));
    s.replace("root = 1\nfallback = Stack([])");
    assert!(s.evaluation().root().is_none());
    assert!(!s.take_diagnostics().unwrap().is_empty());
    s.replace("root = Stack([])");
    assert!(s.take_diagnostics().unwrap().is_empty());
    assert!(s.take_diagnostics().is_none());
    let id = s.begin();
    assert!(!s.push(id, &"x".repeat(1_048_577)));
    assert_eq!(s.phase(), Phase::Cancelled);
}
#[test]
fn edits_history_and_denied_urls() {
    let mut s = init();
    s.replace("root = Stack([field, b])\nfield = Input(\"q\",null,null,null,$q)\nb = Button(\"go\",@OpenUrl(\"file:///secret\"))");
    assert!(s.edit("field", "kept"));
    s.press("b");
    assert!(s.drain_events().is_empty());
    assert_eq!(s.diagnostics()[0].code, "unsafe-url");
    assert!(s.apply_patch("b = Button(\"send\", @ToAssistant(\"Send\", false))"));
    let stored = s.stored_message();
    let mut t = init();
    assert!(t.load_message(&stored));
    t.press("b");
    let event = t.drain_events().pop().unwrap();
    assert_eq!(event.form_state["q"]["value"], "kept");
    assert_eq!(event.params["context"], false);
    assert!(!t.load_message("]]>openui:content?library=wrong\nroot = Stack([])\n]]>openui:end"));
    assert!(!t.press("b"));
}
#[test]
fn late_mutation_cannot_continue_a_replaced_plan() {
    let mut s = init();
    s.configure_tools(["save"]);
    s.replace("root = Stack([b])\nb = Button(\"save\",Action([@Run(save),@ToAssistant(\"saved\")]))\nsave = Mutation(\"save\", {})");
    s.press("b");
    let request = s.drain_tools().pop().unwrap();
    assert!(s.drain_events().is_empty());
    s.replace("root = Stack([])");
    assert!(!s.complete_tool(request.id, Ok(serde_json::json!({}))));
    assert!(s.drain_events().is_empty());
}
