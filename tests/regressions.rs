use openui_rune::{ComponentDef, Library, Param, PressOutcome, RenderSession, Type};
#[cfg(feature = "native")]
use openui_rune::{
    Renderer,
    rune::{self, App, AppSpec, Env, Key, KeyEvent},
};

#[test]
fn press_outcomes_and_event_time_bindings() {
    let mut s = loaded(
        r#"root = Stack([form, off])
form = Form("prefs", Buttons([save]), [FormControl("Note", note)])
note = Input("note", null, null, {required: true}, $note)
save = Button("Save", Action([@ToAssistant("Saved"), @Reset($note)]))
off = Button("No action")"#,
    );
    assert_eq!(s.try_press("unknown"), PressOutcome::NotFound);
    assert_eq!(s.try_press("off"), PressOutcome::Disabled);
    assert_eq!(
        s.try_press("save"),
        PressOutcome::Invalid {
            field: "note".into()
        }
    );
    assert!(s.edit("note", "hello"));
    assert_eq!(s.try_press("save"), PressOutcome::Executed);
    assert_eq!(
        s.drain_events()[0].form_state,
        serde_json::json!({"$note":"hello"})
    );
    assert_ne!(s.state("$note").and_then(|v| v.as_str()), Some("hello"));
}

#[test]
fn failed_mutation_does_not_cancel_another_chain() {
    let mut s = RenderSession::default();
    s.configure_tools(["save", "archive"]);
    assert!(s.replace(
        r#"root = Stack([a, b])
a = Button("Save", Action([@Run(first), @ToAssistant("Saved")]))
b = Button("Archive", Action([@Run(second), @ToAssistant("Archived")]))
first = Mutation("save", {})
second = Mutation("archive", {})"#
    ));
    assert!(s.press("a"));
    assert_eq!(s.try_press("a"), PressOutcome::Disabled);
    assert!(s.press("b"));
    let calls = s.drain_tools();
    assert!(s.complete_tool(calls[1].id, Err("offline".into())));
    assert!(s.complete_tool(calls[0].id, Ok(true.into())));
    let events = s.drain_events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].human_friendly_message, "Saved");
}

fn loaded(source: &str) -> RenderSession {
    let mut s = RenderSession::default();
    assert!(s.replace(source));
    assert!(s.diagnostics().is_empty(), "{:?}", s.diagnostics());
    s
}

#[test]
fn untouched_form_does_not_include_page_fields() {
    let mut s = loaded(
        r#"root = Stack([loose, form])
loose = Input("search")
form = Form("prefs", Buttons([cancel]), [FormControl("City", Input("city"))])
cancel = Button("Cancel", @ToAssistant("Cancel"), "secondary")"#,
    );
    assert!(s.edit("loose", "Oslo"));
    assert!(s.press("cancel"));
    let e = s.drain_events().pop().unwrap();
    assert_eq!(e.form_name.as_deref(), Some("prefs"));
    assert_eq!(e.form_state, serde_json::json!({}));
}

#[test]
fn event_uses_fields_selected_by_the_previous_action_step() {
    let mut s = loaded(
        r#"root = Stack([form])
$swap = false
$before = "old"
$after = "new"
form = Form("prefs", Buttons([save]), $swap ? [second] : [first])
first = FormControl("Before", Input("before", null, null, null, $before))
second = FormControl("After", Input("after", null, null, null, $after))
save = Button("Save", Action([@Set($swap, true), @ToAssistant("Saved")]))"#,
    );
    assert_eq!(s.try_press("save"), PressOutcome::Executed);
    assert_eq!(
        s.drain_events()[0].form_state,
        serde_json::json!({"$after":"new"})
    );
}

#[test]
fn form_does_not_submit_removed_fields_or_other_forms() {
    let source = r#"root = Stack([form, other])
form = Form("prefs", Buttons([save]), [FormControl("City", city)])
city = Input("city")
other = Form("other", Buttons([]), [FormControl("Name", name)])
name = Input("name", null, null, null, $name)
save = Button("Save", @ToAssistant("Saved"))"#;
    let mut s = loaded(source);
    assert!(s.edit("city", "Rome"));
    assert!(s.edit("name", "Ada"));
    assert!(s.update(&source.replace("FormControl(\"City\", city)", "")));
    assert_eq!(s.try_press("save"), PressOutcome::Executed);
    assert_eq!(s.drain_events()[0].form_state, serde_json::json!({}));
}

#[test]
fn a_chain_can_suspend_twice_and_reads_state_between_steps() {
    let mut s = RenderSession::default();
    s.configure_tools(["save", "archive"]);
    assert!(s.replace(
        r#"root = Stack([go])
$state = "initial"
go = Button("Go", Action([@Run(first), @Set($state, "saved"), @Run(second), @ToAssistant("Done")]))
first = Mutation("save", {})
second = Mutation("archive", {status: $state})"#
    ));
    assert_eq!(s.try_press("go"), PressOutcome::Executed);
    let first = s.drain_tools().pop().unwrap();
    assert_eq!(first.tool, "save");
    assert!(s.complete_tool(first.id, Ok(true.into())));
    let second = s.drain_tools().pop().unwrap();
    assert_eq!(second.args["status"], "saved");
    assert!(s.drain_events().is_empty());
    assert!(s.complete_tool(second.id, Ok(true.into())));
    assert_eq!(s.drain_events()[0].human_friendly_message, "Done");
}

#[test]
fn batches_preserve_user_changes_across_marker_splits() {
    let mut s = RenderSession::default();
    let id = s.begin();
    assert!(s.push_many(
        id,
        [
            "root = Stack([f])\nf = Input(\"name\", null, null, null, $name)\n",
            "$old = 1\n]]>openui:con"
        ]
    ));
    assert!(s.edit("f", "Ada"));
    assert!(s.push_many(id, ["tent\n", "root = Stack([])\n$name = \"new\"\n"]));
    assert!(s.finish(id));
    assert!(s.state("$old").is_none());
    assert_eq!(s.state("$name").unwrap().as_str(), Some("Ada"));
    let next = s.begin();
    assert!(!s.push_many(id, ["stale"]));
    assert!(!s.push_many(next, ["a", &"x".repeat(1024 * 1024)]));
    assert_eq!(s.phase(), openui_rune::Phase::Cancelled);
}

#[test]
fn retry_discards_superseded_defaults() {
    let mut s = RenderSession::default();
    let id = s.begin();
    assert!(s.push(id, "]]>openui:content\nroot = Stack([])\n$old = 42\n"));
    assert!(s.push(
        id,
        "]]>openui:content\nroot = Stack([b])\nb = Button(\"Go\", @ToAssistant(\"Go\"))"
    ));
    assert!(s.finish(id));
    assert!(s.press("b"));
    let mut batch = loaded(s.source());
    assert!(batch.press("b"));
    assert_eq!(s.drain_events(), batch.drain_events());
}

#[test]
fn standalone_custom_action_validates_only_its_own_field() {
    let mut builder = Library::builder();
    builder.define_field("DayPicker", "Pick a day").unwrap();
    let mut s = RenderSession::new(builder.build());
    assert!(s.replace(
        r#"root = Stack([note, day])
note = Input("note", null, null, {required: true})
day = DayPicker("day", $day, {required: true}, @ToAssistant("Picked"))"#
    ));
    assert_eq!(
        s.try_press("day"),
        PressOutcome::Invalid {
            field: "day".into()
        }
    );
    assert!(s.drain_events().is_empty());
    assert!(s.edit("day", "Monday"));
    assert_eq!(s.try_press("day"), PressOutcome::Executed);
}

#[test]
fn custom_fields_validate_bind_and_dispatch() {
    let mut builder = Library::builder();
    builder.define_field("DayPicker", "Pick a day").unwrap();
    assert!(builder.define_field("DayPicker", "Duplicate").is_err());
    builder
        .define(ComponentDef::new("Badge", "A label"))
        .unwrap();
    let mut s = RenderSession::new(builder.build());
    assert!(s.replace(
        r#"root = Stack([form])
form = Form("prefs", Buttons([save]), [FormControl("Day", day)])
day = DayPicker("day", $day, {required: true}, @ToAssistant("Picked"))
save = Button("Save", @ToAssistant("Saved"))"#
    ));
    assert!(s.diagnostics().is_empty(), "{:?}", s.diagnostics());
    assert_eq!(
        s.try_press("save"),
        PressOutcome::Invalid {
            field: "day".into()
        }
    );
    assert!(s.edit("day", "Monday"));
    assert_eq!(s.try_press("day"), PressOutcome::Executed);
    let e = s.drain_events().pop().unwrap();
    assert_eq!(e.form_state, serde_json::json!({"$day":"Monday"}));
    assert_eq!(e.human_friendly_message, "Picked");
}

#[test]
fn help_text_does_not_invalidate_saved_replies() {
    let version = |desc| {
        let mut b = Library::builder();
        b.define(ComponentDef::new("Badge", desc)).unwrap();
        b.build().version().to_owned()
    };
    assert_eq!(version("Old"), version("New"));
}

#[test]
fn changed_custom_default_changes_history_compatibility() {
    let make = |color: &str| {
        let mut lib = Library::builder();
        lib.define(
            ComponentDef::new("Badge", "Status")
                .param(Param::optional("color", Type::String).with_default(color)),
        )
        .unwrap();
        RenderSession::new(lib.build())
    };
    let mut a = make("green");
    let mut b = make("red");
    assert!(a.replace("root = Stack([Badge()])"));
    assert!(!b.load_message(&a.stored_message()));
}

#[cfg(feature = "native")]
fn frame(source: &str) -> rune::Runtime<Renderer> {
    let size = (480., 600.);
    let mut rt = App::new(AppSpec::new(
        "Review",
        size,
        Renderer::default,
        Renderer::view,
    ))
    .headless_runtime(size, Env::default());
    rt.update(|ui, _| assert!(ui.set_source(source)));
    assert!(
        rt.state.diagnostics().is_empty(),
        "{:?}",
        rt.state.diagnostics()
    );
    rt.frame(0.);
    rt
}

#[test]
#[cfg(feature = "native")]
fn false_callout_not_shown() {
    let rt = frame(
        r#"root = Stack([Callout("info", "Hidden title", "Details", false), TextContent("Still here")])"#,
    );
    let tree = rt.a11y_json();
    assert!(tree.contains("Still here"));
    assert!(!tree.contains("Hidden title"), "{tree}");
}

#[cfg(feature = "native")]
fn enter_events(buttons: &str) -> usize {
    let mut rt = frame(&format!(
        r#"root = Stack([form])
form = Form("prefs", Buttons([{buttons}]), [FormControl("City", city)])
city = Input("city")
off = Button("Unavailable")
save = Button("Save", @ToAssistant("Saved"))"#
    ));
    let key = rt.state.session().widget_key("city").unwrap();
    let (x, y) = rt.find(&key).unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.02);
    rt.key(KeyEvent::from(Key::Text("Rome".into())));
    rt.frame(0.02);
    assert!(rt.state.session().state("prefs").is_some());
    rt.key(KeyEvent::from(Key::Enter));
    rt.frame(0.02);
    rt.state.drain_events().len()
}

#[test]
#[cfg(feature = "native")]
fn enter_skips_disabled_primary_button() {
    assert_eq!(enter_events("save"), 1, "control: no disabled button");
    assert_eq!(enter_events("off, save"), 1, "disabled button first");
}

#[test]
fn mixed_form_includes_its_bound_field() {
    let mut s = loaded(
        r#"root = Stack([form])
form = Form("prefs", Buttons([save]), [FormControl("City", city), FormControl("Note", note)])
city = Input("city")
note = Input("note", null, null, null, $note)
save = Button("Save", @ToAssistant("Save"))"#,
    );
    assert!(s.edit("note", "Weekend"));
    assert!(s.edit("city", "Oslo"));
    assert!(s.press("save"));
    let e = s.drain_events().pop().unwrap();
    assert_eq!(e.form_state["prefs"]["city"]["value"], "Oslo");
    assert_eq!(e.form_state["$note"], "Weekend", "{}", e.form_state);
}

#[test]
fn concurrent_mutations_resume_both_plans() {
    let mut results = Vec::new();
    for reverse in [false, true] {
        let mut s = RenderSession::default();
        s.configure_tools(["save", "archive"]);
        assert!(s.replace(
            r#"root = Stack([a, b])
a = Button("Save", Action([@Run(first), @ToAssistant("Saved")]))
b = Button("Archive", Action([@Run(second), @ToAssistant("Archived")]))
first = Mutation("save", {})
second = Mutation("archive", {})"#
        ));
        assert!(s.diagnostics().is_empty(), "{:?}", s.diagnostics());
        assert!(s.press("a"));
        assert!(s.press("b"));
        let mut calls = s.drain_tools();
        assert_eq!(calls.len(), 2);
        if reverse {
            calls.reverse();
        }
        for call in calls {
            assert!(s.complete_tool(call.id, Ok(true.into())));
        }
        let mut events: Vec<_> = s
            .drain_events()
            .into_iter()
            .map(|e| e.human_friendly_message)
            .collect();
        events.sort();
        results.push(events);
    }
    assert_eq!(results, [["Archived", "Saved"], ["Archived", "Saved"]]);
}

#[test]
fn custom_field_local_action_does_not_validate_sibling_form_fields() {
    let mut builder = Library::builder();
    builder.define_field("DayPicker", "Pick a day").unwrap();
    let mut s = RenderSession::new(builder.build());
    assert!(s.replace(
        r#"root = Stack([form])
form = Form("booking", Buttons([save]), [FormControl("Day", day), FormControl("Email", email)])
day = DayPicker("day", $day, {required: true}, @Set($hint, "chosen"))
email = Input("email", null, null, {required: true})
save = Button("Save", @ToAssistant("Saved"))"#
    ));
    assert_eq!(
        s.try_press("day"),
        PressOutcome::Invalid {
            field: "day".into()
        }
    );
    assert_eq!(s.state("$hint"), Some(&openui_rune::Value::Null));
    assert!(s.edit("day", "Monday"));
    assert_eq!(s.try_press("day"), PressOutcome::Executed);
    assert_eq!(
        s.state("$hint"),
        Some(&openui_rune::Value::Str("chosen".into()))
    );
    assert_eq!(
        s.try_press("save"),
        PressOutcome::Invalid {
            field: "email".into()
        }
    );
}

#[test]
#[cfg(feature = "native")]
fn list_item_disables_while_mutation_is_in_flight() {
    let mut rt = frame(
        r#"root = Stack([ListBlock([item])])
item = ListItem("Archive", null, null, "Run", @Run(archive))
archive = Mutation("archive", {})"#,
    );
    rt.update(|ui, _| ui.session_mut().configure_tools(["archive"]));
    rt.frame(0.02);
    let key = rt.state.session().widget_key("item").unwrap();
    let click = |rt: &mut rune::Runtime<Renderer>| {
        let (x, y) = rt.find(&key).unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.02);
    };
    click(&mut rt);
    let calls = rt.state.session_mut().drain_tools();
    assert_eq!(calls.len(), 1);
    assert_eq!(
        rt.state.session_mut().try_press("item"),
        PressOutcome::Disabled
    );
    click(&mut rt);
    assert!(rt.state.session_mut().drain_tools().is_empty());
    rt.update(|ui, _| {
        assert!(ui.session_mut().complete_tool(calls[0].id, Ok(true.into())));
    });
    rt.frame(0.02);
    click(&mut rt);
    assert_eq!(rt.state.session_mut().drain_tools().len(), 1);
}

#[test]
#[cfg(feature = "native")]
fn markdown_preserves_multiplication() {
    let rt =
        frame(r#"root = Stack([MarkDownRenderer("Total: 3 * 4 = 12. **Bold** and *unfinished")])"#);
    let tree = rt.a11y_json();
    assert!(tree.contains("3 * 4 = 12"), "{tree}");
    assert!(tree.contains("*unfinished"), "{tree}");
    assert!(!tree.contains("**Bold**"), "{tree}");
}
