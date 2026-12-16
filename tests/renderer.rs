use openui_rune::{Phase, RenderSession, Value, kit, render};
use rune::{App, AppSpec, Cx, El, Env, Key, KeyEvent, Runtime};
use serde_json::json;

fn init() -> RenderSession {
    RenderSession::default()
}
fn view(s: &RenderSession, _: &mut Cx<RenderSession>) -> El {
    let mut overlays = Vec::new();
    let k = kit::Kit::neutral(false);
    let body = render(s, &k, &mut overlays, |s| s, |s| s);
    kit::root(body.w_full(), overlays)
}
fn app() -> Runtime<RenderSession> {
    app_sized((440., 600.))
}
fn app_sized(size: (f32, f32)) -> Runtime<RenderSession> {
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
fn editors(rt: &Runtime<RenderSession>) -> Vec<String> {
    rt.elements()
        .into_iter()
        .filter(|el| el.path.ends_with("/value/input"))
        .map(|el| el.path)
        .collect()
}

#[test]
fn repeated_references_have_independent_widget_keys_and_shared_binding() {
    let mut rt = app();
    rt.update(|s, _| {
        assert!(s.replace("root = Stack([x,x])\nx = Input(\"name\",null,null,null,$name)"));
    });
    rt.frame(0.);
    let editors = editors(&rt);
    assert_eq!(editors.len(), 2);
    assert_ne!(editors[0], editors[1]);
    tap(&mut rt, &editors[1]);
    type_text(&mut rt, "Ada");
    assert_eq!(rt.state.state("$name").unwrap().as_str(), Some("Ada"));
    let updated = rt.elements();
    for editor in &editors {
        let field = updated.iter().find(|e| &e.path == editor).unwrap();
        assert_eq!(field.text.as_deref(), Some("Ada"), "{}", field.path);
        assert_eq!(field.focused, field.path == editors[1]);
    }
}

#[test]
fn property_order_survives_the_spec_wire_format() {
    let wire = serde_json::to_string(&openui_rune::Library::default().spec()).unwrap();
    let spec: serde_json::Value = serde_json::from_str(&wire).unwrap();
    let defs = &spec["schema"]["$defs"];
    for (component, signature) in [
        ("Card", "children variant direction gap align justify wrap"),
        ("Form", "name buttons fields"),
        ("Button", "label action variant type size"),
        ("Input", "name placeholder type rules value"),
        ("TextArea", "name placeholder rows rules value"),
        ("Select", "name items placeholder rules value size"),
        ("CheckBoxGroup", "name items rules value"),
        ("RadioGroup", "name items defaultValue rules value"),
        ("SwitchGroup", "name items variant value"),
        ("Callout", "variant title description visible"),
        ("Image", "alt src"),
        ("ListItem", "title subtitle image actionLabel action"),
        ("Tag", "text icon size variant"),
        (
            "BarChart",
            "labels series variant xLabel yLabel height stackGroups",
        ),
        ("HorizontalBarChart", "labels series variant xLabel yLabel"),
        ("PieChart", "labels values variant appearance"),
    ] {
        let names = defs[component]["properties"]
            .as_object()
            .unwrap_or_else(|| panic!("{component}"))
            .keys()
            .map(String::as_str);
        assert!(names.eq(signature.split_whitespace()), "{component}");
    }
    assert_eq!(
        defs["Button"]["properties"]["type"]["enum"],
        json!(["normal", "destructive"])
    );
}

#[test]
fn native_signup_validates_then_emits_once() {
    let mut rt = app();
    rt.update(|s, _| {
        assert!(s.replace(include_str!("../examples/signup.oui")));
    });
    rt.frame(0.);
    let submit = rt.state.widget_key("submitBtn").unwrap();
    assert!(rt.a11y_json().contains("Email"));
    tap(&mut rt, &submit);
    assert!(rt.state.drain_events().is_empty());
    assert!(rt.a11y_json().contains("This field is required"));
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
        assert!(s.push(
            token,
            "root = Stack([intro, field])\nfield = Input(\"name\", null, null, null, $q)\n",
        ));
    });
    rt.frame(0.);
    let field = rt.state.widget_key("field").unwrap();
    tap(&mut rt, &field);
    type_text(&mut rt, "Ax");
    rt.key(KeyEvent::from(Key::Left));
    rt.frame(0.02);
    rt.update(|s, _| {
        assert!(s.push(token, "intro = TextContent(\"Intro\")\n"));
        assert!(s.finish(token));
    });
    rt.frame(0.02);
    type_text(&mut rt, "da");
    assert_eq!(rt.state.state("$q").unwrap().as_str(), Some("Adax"));
}
#[test]
fn tab_choice_and_focus_survive_pushes_among_anonymous_siblings() {
    let mut rt = app();
    let token = rt.state.begin();
    rt.update(|s, _| {
        assert!(s.push(
            token,
            "root = Stack([Card([Tabs([TabItem(\"a\", \"A\", [TextContent(\"first tab\")]), TabItem(\"b\", \"B\", [TextContent(\"second tab\")])])]), Card([Input(\"note\", \"Note\", null, null, $note)]), more])\n",
        ));
    });
    rt.frame(0.);
    tap(&mut rt, "segment1");
    assert!(rt.a11y_json().contains("second tab"));
    let editor = editors(&rt).pop().unwrap();
    tap(&mut rt, &editor);
    type_text(&mut rt, "Hi");
    rt.update(|s, _| {
        assert!(s.push(token, "more = TextContent(\"lat"));
    });
    rt.frame(0.02);
    rt.update(|s, _| {
        assert!(s.push(token, "er\")\n"));
        assert!(s.finish(token));
    });
    rt.frame(0.02);
    type_text(&mut rt, "!");
    let tree = rt.a11y_json();
    assert!(
        tree.contains("second tab") && tree.contains("later"),
        "{tree}"
    );
    assert_eq!(rt.state.state("$note").unwrap().as_str(), Some("Hi!"));
    assert_eq!(editors(&rt), [editor]);
}
#[test]
fn native_select_and_tab_update_the_visible_data() {
    let mut rt = app();
    rt.update(|s, _| {
        assert!(s.replace(include_str!("../examples/insights.oui")));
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
    assert!(s.push(
        token,
        "root = Stack([title, form])\ntitle = TextContent(\"Hé",
    ));
    assert!(s.widget_key("title").is_some());
    assert!(s.diagnostics().is_empty());
    assert!(s.cancel(token));
    assert!(!s.finish(token));
    let next = s.begin();
    assert!(!s.push(token, "bad"));
    for c in include_str!("../examples/signup.oui").chars() {
        assert!(s.push(next, c.encode_utf8(&mut [0; 4])));
    }
    assert!(s.finish(next));
    let mut t = init();
    assert!(t.replace(s.source()));
    assert_eq!(s.runtime().tree().0, t.runtime().tree().0);
    assert_ne!(s.widget_key("submitBtn"), t.widget_key("submitBtn"));
    assert!(s.replace("root = 1\nfallback = Stack([])"));
    assert!(s.runtime().tree().0.is_none());
    assert!(!s.take_diagnostics().unwrap().is_empty());
    assert!(s.replace("root = Stack([])"));
    assert!(s.take_diagnostics().unwrap().is_empty());
    assert!(s.take_diagnostics().is_none());
    let id = s.begin();
    assert!(!s.push(id, &"x".repeat(1_048_577)));
    assert_eq!(s.phase(), Phase::Cancelled);
}
#[test]
fn marker_lines_are_decoded_in_streams_and_replacements() {
    let reply = "]]>openui:content\nroot = Stack([t])\nt = TextContent(\"hi\")\n]]>openui:context\n{\"formState\":{}}\n]]>openui:end";
    let mut s = init();
    let id = s.begin();
    for chunk in reply.as_bytes().chunks(7) {
        assert!(s.push(id, std::str::from_utf8(chunk).unwrap()));
    }
    assert!(s.finish(id));
    assert!(s.diagnostics().is_empty(), "{:?}", s.diagnostics());
    assert_eq!(s.source(), "root = Stack([t])\nt = TextContent(\"hi\")");
    // A regenerated attempt replaces the first one mid-stream.
    let id = s.begin();
    assert!(s.push(
        id,
        "]]>openui:content\nroot = Stack([a])\n]]>openui:content\nroot = Stack([b])\nb = TextContent(\"b\")\n"
    ));
    assert!(s.finish(id));
    assert!(s.widget_key("b").is_some() && s.widget_key("a").is_none());
    let mut t = init();
    assert!(t.replace(reply));
    assert_eq!(t.source(), "root = Stack([t])\nt = TextContent(\"hi\")");
}
#[test]
fn components_past_the_limit_are_hidden_not_fatal() {
    let mut s = init();
    let cells = vec!["TextContent(\"x\")"; 4200].join(",");
    assert!(s.replace(&format!("root = Stack([{cells}])")));
    assert_eq!(s.phase(), Phase::Finished);
    assert!(
        s.diagnostics().iter().any(|i| i.code == "limit-exceeded"),
        "{:?}",
        s.diagnostics()
    );
}
#[test]
fn edits_history_and_denied_urls() {
    let mut s = init();
    assert!(s.replace("root = Stack([field, b])\nfield = Input(\"q\",null,null,null,$q)\nb = Button(\"go\",@OpenUrl(\"file:///secret\"))"));
    assert!(s.edit("field", "kept"));
    assert!(s.press("b"));
    assert!(s.drain_events().is_empty());
    assert_eq!(s.diagnostics()[0].code, "unsafe-url");
    assert!(s.apply_patch("b = Button(\"send\", @ToAssistant(\"Send\", false))"));
    let stored = s.stored_message();
    let mut t = init();
    assert!(t.load_message(&stored));
    assert!(t.press("b"));
    let event = t.drain_events().pop().unwrap();
    // A bound field writes its `$variable`, not a form field.
    assert_eq!(event.form_state["$q"], "kept");
    assert_eq!(event.params["context"], false);
    assert!(!t.load_message("]]>openui:content?library=wrong\nroot = Stack([])\n]]>openui:end"));
    assert!(!t.press("b"));
}
#[test]
fn late_mutation_cannot_continue_a_replaced_plan() {
    let mut s = init();
    s.configure_tools(["save"]);
    assert!(s.replace("root = Stack([b])\nb = Button(\"save\",Action([@Run(save),@ToAssistant(\"saved\")]))\nsave = Mutation(\"save\", {})"));
    assert!(s.press("b"));
    let request = s.drain_tools().pop().unwrap();
    assert!(s.drain_events().is_empty());
    assert!(s.replace("root = Stack([])"));
    assert!(!s.complete_tool(request.id, Ok(json!({}))));
    assert!(s.drain_events().is_empty());
}

const PREFS: &str = r#"root = Stack([form, alerts])
form = Form("prefs", actions, [bio, topics, plan])
actions = Buttons([save, skip])
save = Button("Save", @ToAssistant("Save prefs"))
skip = Button("Skip", @ToAssistant("Skip prefs"), "tertiary", "destructive", "extra-small")
bio = FormControl("Bio", bioInput)
bioInput = TextArea("bio", "About you", 4)
topics = FormControl("Topics", topicsInput)
topicsInput = CheckBoxGroup("topics", [CheckBoxItem("Rust", "Systems", "rust"), CheckBoxItem("UI", "Interfaces", "ui", true)], {required: true})
plan = FormControl("Plan", planInput)
planInput = RadioGroup("plan", [RadioItem("Free", "No cost", "free"), RadioItem("Pro", "Paid", "pro")], "free")
alerts = SwitchGroup("alerts", [SwitchItem("Email", null, "email")], "card", $alerts)
"#;

#[test]
fn new_inputs_keep_values_across_a_streamed_reparse() {
    // The form is complete in the head; the switch group streams in afterwards.
    let (head, tail) = PREFS.split_at(PREFS.find("alerts =").unwrap());
    let mut rt = app();
    let token = rt.state.begin();
    rt.update(|s, _| {
        assert!(s.push(token, head));
        assert!(s.edit("bioInput", "Builds native UI"));
        assert!(s.set_checked("topicsInput", "rust", true));
        assert!(s.set_checked("topicsInput", "ui", false));
        assert!(s.edit("planInput", "pro"));
        assert!(!s.edit("planInput", "enterprise"));
    });
    rt.frame(0.);
    // Stream the rest one character at a time, drawing every partial program.
    for c in tail.chars() {
        rt.update(|s, _| {
            assert!(s.push(token, c.encode_utf8(&mut [0; 4])));
        });
        rt.frame(0.01);
    }
    rt.update(|s, _| {
        assert!(s.set_checked("alerts", "email", true));
        assert!(s.finish(token));
    });
    rt.frame(0.02);
    let s = &mut rt.state;
    assert!(s.diagnostics().is_empty(), "{:?}", s.diagnostics());
    let Some(Value::Map(alerts)) = s.state("$alerts") else {
        panic!("{:?}", s.state("$alerts"));
    };
    assert_eq!(alerts.get("email"), Some(&Value::Bool(true)));
    assert!(s.press("save"));
    let event = s.drain_events().pop().expect("valid form submits");
    let form = &event.form_state["prefs"];
    assert_eq!(form["bio"]["value"], "Builds native UI");
    assert_eq!(form["topics"]["value"], json!({"rust": true, "ui": false}));
    assert_eq!(form["topics"]["componentType"], "checkbox");
    assert_eq!(form["plan"]["value"], "pro");
    // An empty required group blocks primary submission but not a tertiary button.
    assert!(s.set_checked("topicsInput", "rust", false));
    assert!(s.press("save"));
    assert!(s.drain_events().is_empty());
    assert!(s.press("skip"));
    assert_eq!(s.drain_events()[0].human_friendly_message, "Skip prefs");
    // Stored replies restore group values.
    let stored = s.stored_message();
    let mut t = init();
    assert!(t.load_message(&stored));
    assert!(t.press("skip"));
    let restored = &t.drain_events()[0].form_state["prefs"];
    assert_eq!(
        restored["topics"]["value"],
        json!({"rust": false, "ui": false})
    );
    assert_eq!(restored["plan"]["value"], "pro");
}

#[test]
fn follow_up_item_sends_its_text_as_a_user_message() {
    let mut rt = app();
    rt.update(|s, _| {
        assert!(s.replace("root = Stack([FollowUpBlock([more, FollowUpItem(\"Other\")])])\nmore = FollowUpItem(\"Tell me more\")"));
    });
    rt.frame(0.);
    let key = rt.state.widget_key("more").unwrap();
    tap(&mut rt, &key);
    let events = rt.state.drain_events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, "continue_conversation");
    assert_eq!(events[0].human_friendly_message, "Tell me more");
    assert_eq!(events[0].form_name, None);
}

#[test]
fn upstream_signatures_validate_and_render() {
    let mut rt = app();
    rt.update(|s, _| {
        assert!(s.replace(
            r#"root = Stack([Buttons([del, ghost]), table])
del = Button("Delete", @ToAssistant("delete"), "primary", "destructive", "small")
ghost = Button("Later", @ToAssistant("later"), "tertiary", "normal", "extra-small")
rows = [{name: "A", status: "open"}, {name: "B", status: "closed"}]
table = Table([Col("Name", rows.name), Col("Status", @Each(rows, "r", Tag(r.status, null, "sm", r.status == "open" ? "success" : "danger"))), Col("Edit", @Each(rows, "r", Button("Edit", @ToAssistant("Edit " + r.name))), "action")])"#
        ));
    });
    rt.frame(0.);
    assert!(
        rt.state.diagnostics().is_empty(),
        "{:?}",
        rt.state.diagnostics()
    );
    let tree = rt.a11y_json();
    assert!(tree.contains("open") && tree.contains("closed"), "{tree}");
    assert!(rt.state.press("ghost"));
    assert_eq!(rt.state.drain_events()[0].human_friendly_message, "later");
}

#[test]
fn showcase_streams_and_renders_every_component() {
    let source = include_str!("../examples/showcase.oui");
    // Tall enough that the tabs below the charts are on screen to tap.
    let mut rt = app_sized((440., 1400.));
    let token = rt.state.begin();
    for chunk in source.as_bytes().chunks(23) {
        rt.update(|s, _| {
            assert!(s.push(token, std::str::from_utf8(chunk).unwrap()));
        });
        rt.frame(0.01);
    }
    rt.update(|s, _| {
        assert!(s.finish(token));
    });
    rt.frame(0.02);
    assert!(
        rt.state.diagnostics().is_empty(),
        "{:?}",
        rt.state.diagnostics()
    );
    for tab in ["segment1", "segment2", "segment3"] {
        tap(&mut rt, tab);
    }
    let tree = rt.a11y_json();
    assert!(tree.contains("Email me"), "{tree}");
}
