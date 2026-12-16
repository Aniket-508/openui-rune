//! Rune views borrow the evaluated program. Handlers capture keys, never program borrows.
use crate::{
    Phase, RenderSession,
    catalog::Kind,
    mount::{Control, Key, Mount, Node, items, string},
};
use openui::{Element, Value};
use rune::{Color, El, Shape, Span, TextEdit, TextStyle, Tx, canvas, col, rich, row, text};
use rune_kit_core::{
    Accordion, AccordionItem, Badge, BadgeVariant, BarChart, Button, ButtonVariant, Callout,
    CalloutVariant, Card, Cell, Checkbox, ControlSize, Divider, Field, Kit, LineChart, ListRow,
    RadioGroup, RadioItem, SegmentedControl, Select, SelectOption, Switch, Table, TableColumn,
    TableState, TextArea, TextInput,
};
use std::{borrow::Cow, collections::HashMap, rc::Rc};

#[derive(Default)]
pub(crate) struct Widgets {
    edits: HashMap<Key, TextEdit>,
    tables: HashMap<Key, TableState>,
    // Lent to a table drawn before its state exists, e.g. while a frame races a refresh.
    detached: TableState,
    pub open: Option<Key>,
}
impl Widgets {
    pub fn sync(&mut self, mount: &Mount) {
        self.edits.retain(|k, _| mount.fields.contains_key(k));
        for (&key, f) in &mount.fields {
            if !f.control.text() {
                continue;
            }
            let edit = self
                .edits
                .entry(key)
                .or_insert_with(|| TextEdit::new(f.text()));
            if !edit.is_composing() && edit.text != f.text() {
                edit.replace_text(f.text());
            }
        }
        self.tables.retain(|k, _| mount.tables.contains(k));
        for &k in &mount.tables {
            self.tables.entry(k).or_default();
        }
        if self.open.is_some_and(|k| !mount.fields.contains_key(&k)) {
            self.open = None;
        }
    }
    fn table(&self, key: Key) -> &TableState {
        self.tables.get(&key).unwrap_or(&self.detached)
    }
}

/// Render a session embedded in `state`. Use the same stable accessor pair for the
/// lifetime of this response. Mount `layer` above the host body with `kit::root`.
pub fn render<S: 'static>(
    state: &S,
    kit: &Kit,
    layer: &mut Vec<El>,
    read: impl Fn(&S) -> &RenderSession + Copy + 'static,
    write: impl Fn(&mut S) -> &mut RenderSession + Copy + 'static,
) -> El {
    let session = read(state);
    let mut view = View {
        state,
        kit,
        layer,
        read,
        write,
    };
    if let Some(root) = session.root() {
        return view.draw(root, None);
    }
    if matches!(session.phase(), Phase::Finished | Phase::Cancelled) {
        text("Unable to display this response.")
            .wrap()
            .font(kit.ty.body)
            .color(kit.c.danger.fg)
    } else {
        col()
    }
}
struct View<'a, S, R, W> {
    state: &'a S,
    kit: &'a Kit,
    layer: &'a mut Vec<El>,
    read: R,
    write: W,
}
impl<
    S: 'static,
    R: Fn(&S) -> &RenderSession + Copy + 'static,
    W: Fn(&mut S) -> &mut RenderSession + Copy + 'static,
> View<'_, S, R, W>
{
    fn children(&mut self, mut parent: El, node: Node, slot: &'static str) -> El {
        for child in node.children(slot) {
            if !(self.read)(self.state).mount.hidden.contains(&child.key) {
                parent = parent.child(self.draw(child, None));
            }
        }
        parent
    }
    fn draw(&mut self, node: Node, label: Option<&str>) -> El {
        let e = node.e;
        let key = node.key;
        let k = self.kit;
        let write = self.write;
        let s = (self.read)(self.state);
        let rev = s.revision();
        if s.mount.hidden.contains(&key) {
            return col();
        }
        let Some(kind) = Kind::from_name(e.component()) else {
            return s
                .views
                .as_ref()
                .and_then(|lib| lib.draw(e, key, k))
                .unwrap_or_else(col);
        };
        let el = match kind {
            Kind::Stack => self.children(stack(e), node, "children"),
            Kind::Card => {
                let body = self.children(stack(e), node, "children");
                surface(body, string(e, "variant"), k)
            }
            Kind::CardHeader => {
                let mut header = col().gap(2.).w_full().min_w(0.);
                if let Some(title) = e.prop("title").and_then(Value::as_str) {
                    let style = TextStyle::new(k.text_size(16.), 620.).lh(k.text_size(22.));
                    header = header.child(paragraph(title, style, k.c.text_base));
                }
                if let Some(subtitle) = e.prop("subtitle").and_then(Value::as_str) {
                    header = header.child(paragraph(subtitle, k.ty.small, k.c.text_muted));
                }
                header
            }
            Kind::TextContent => {
                let style = match string(e, "size") {
                    "small" => k.ty.small,
                    "small-heavy" => k.ty.small_medium,
                    "large" => TextStyle::new(k.text_size(18.), 440.).lh(k.text_size(25.)),
                    "large-heavy" => TextStyle::new(k.text_size(22.), 650.).lh(k.text_size(29.)),
                    _ => k.ty.body,
                };
                paragraph(string(e, "text"), style, k.c.text_base)
            }
            Kind::MarkDownRenderer => surface(
                markdown(string(e, "textMarkdown"), k),
                string(e, "variant"),
                k,
            ),
            Kind::Callout => {
                let binding = e
                    .props()
                    .iter()
                    .find(|p| p.name() == "visible")
                    .and_then(|p| p.binding())
                    .map(str::to_owned);
                let shown = e.prop("visible").and_then(Value::as_bool);
                if binding.is_some() && shown != Some(true) {
                    return col();
                }
                let variant = match string(e, "variant") {
                    "warning" => CalloutVariant::Warning,
                    "error" => CalloutVariant::Danger,
                    "success" => CalloutVariant::Success,
                    "neutral" => CalloutVariant::Neutral,
                    _ => CalloutVariant::Info,
                };
                let mut callout = Callout::new()
                    .variant(variant)
                    .title(string(e, "title"))
                    .description(string(e, "description"));
                if let Some(name) = binding.filter(|_| s.active()) {
                    callout = callout.on_close(move |state: &mut S| {
                        write(state).set_binding(&name, Value::Bool(false));
                    });
                }
                callout.build(k).w_full()
            }
            Kind::Image => {
                // Rune has no URL image loader; show a framed placeholder named by alt.
                let alt = string(e, "alt");
                let mut frame = col()
                    .w_full()
                    .h(160.)
                    .center()
                    .gap(4.)
                    .px(12.)
                    .radius(k.radius.lg)
                    .fill(k.c.layer_01)
                    .border(1., k.c.border_base)
                    .role("img")
                    .label(alt)
                    .child(paragraph(alt, k.ty.ui_medium, k.c.text_muted).a11y_hidden());
                if let Some(src) = e.prop("src").and_then(Value::as_str) {
                    frame = frame.child(
                        text(src)
                            .font(k.ty.small)
                            .color(k.c.text_faint)
                            .single_line()
                            .min_w(0.)
                            .a11y_hidden(),
                    );
                }
                frame
            }
            Kind::CodeBlock => code_block(string(e, "language"), string(e, "codeString"), k),
            Kind::Separator => {
                if string(e, "orientation") == "vertical" {
                    Divider::vertical().build(k)
                } else {
                    Divider::horizontal().build(k)
                }
            }
            Kind::Form => {
                let form = col()
                    .w_full()
                    .gap(16.)
                    .role("group")
                    .label(string(e, "name"));
                let fields = self.children(form, node, "fields");
                let fields = self.children(fields, node, "children");
                self.children(fields, node, "buttons")
            }
            Kind::FormControl => {
                let Some(input) = node.children("input").next() else {
                    return col();
                };
                let Some(field) = s.mount.fields.get(&input.key) else {
                    return col();
                };
                let label = string(e, "label");
                let mut wrapper = Field::new().label(label).error_opt(field.error.as_deref());
                if let Some(hint) = e.prop("hint").and_then(Value::as_str) {
                    wrapper = wrapper.suffix(hint);
                }
                wrapper.control(self.draw(input, Some(label))).build(k)
            }
            Kind::Input
            | Kind::TextArea
            | Kind::Select
            | Kind::RadioGroup
            | Kind::CheckBoxGroup
            | Kind::SwitchGroup => {
                let Some(field) = s.mount.fields.get(&key) else {
                    return col();
                };
                let label = label.unwrap_or(&field.address.name);
                let control = field.control;
                let el = self.control(node, control, label);
                if control == Control::Select {
                    // Kit keys the trigger and its floating menu itself (`{key}-trigger`).
                    return el;
                }
                el
            }
            Kind::Buttons => {
                let group = if string(e, "direction") == "column" {
                    col()
                } else {
                    row().flex_wrap()
                };
                self.children(group.gap(8.).w_full(), node, "buttons")
            }
            Kind::Button => {
                let enabled = s.phase() == Phase::Finished
                    && s.mount.buttons.get(&key).is_some_and(|b| b.steps.is_some());
                button(e, key, rev, enabled, write).build(k)
            }
            Kind::Tabs => {
                let tabs: Vec<_> = node
                    .children("items")
                    .filter(|i| !s.mount.hidden.contains(&i.key))
                    .collect();
                let Some(selected) = s.mount.choices.get(&key) else {
                    return col();
                };
                let values: Vec<_> = tabs
                    .iter()
                    .map(|i| string(i.e, "value").to_owned())
                    .collect();
                let labels: Vec<_> = tabs.iter().map(|i| string(i.e, "trigger")).collect();
                let Some(index) = values.iter().position(|v| v == selected) else {
                    return col();
                };
                // Model-written labels vary in length: size segments to the widest label
                // and scroll when they overflow, instead of truncating into a fixed width.
                let picker = SegmentedControl::new(&labels, Some(index))
                    .as_tabs()
                    .fit()
                    .scrolls(true)
                    .on_pick(move |state: &mut S, i, _| {
                        let s = write(state);
                        if s.revision() == rev
                            && let Some(v) = values.get(i)
                        {
                            s.choose(key, v.clone());
                        }
                    })
                    .build(k);
                col()
                    .gap(12.)
                    .child(picker)
                    .child(self.draw(tabs[index], None))
            }
            Kind::TabItem | Kind::AccordionItem => {
                self.children(col().gap(12.).w_full(), node, "content")
            }
            Kind::Accordion => {
                let open = s.mount.choices.get(&key).cloned().unwrap_or_default();
                let mut accordion = Accordion::new();
                for item in node.children("items") {
                    if s.mount.hidden.contains(&item.key) {
                        continue;
                    }
                    let value = string(item.e, "value").to_owned();
                    let expanded = !value.is_empty() && value == open;
                    let mut section = AccordionItem::new(string(item.e, "trigger"))
                        .expanded(expanded)
                        .disabled(!s.active())
                        .on_toggle(move |state: &mut S| {
                            let next = if expanded {
                                String::new()
                            } else {
                                value.clone()
                            };
                            write(state).choose(key, next);
                        });
                    if expanded {
                        section = section.child(self.draw(item, None).px(12.).py(12.));
                    }
                    accordion = accordion.item(section);
                }
                accordion.build(k)
            }
            Kind::Steps => {
                let mut steps = col().gap(12.).w_full().role("list");
                for (i, item) in node.children("items").enumerate() {
                    if s.mount.hidden.contains(&item.key) {
                        continue;
                    }
                    steps = steps.child(
                        row()
                            .key(item.key.id())
                            .gap(10.)
                            .w_full()
                            .items_start()
                            .role("listitem")
                            .child(marker(&(i + 1).to_string(), k))
                            .child(step(item.e, k)),
                    );
                }
                steps
            }
            Kind::StepsItem => step(e, k),
            Kind::Table => self.table(node),
            Kind::TagBlock => {
                let mut tags = row().gap(6.).flex_wrap().w_full();
                for tag in e.prop("tags").and_then(Value::as_array).unwrap_or_default() {
                    tags = tags.child(Badge::new(tag.to_js_string()).build(k));
                }
                tags
            }
            Kind::Tag => tag(string(e, "text"), string(e, "variant"), k),
            Kind::ListBlock => {
                let numbered = string(e, "variant") != "image";
                let mut list = col().w_full().role("list");
                for (i, item) in node.children("items").enumerate() {
                    if s.mount.hidden.contains(&item.key) {
                        continue;
                    }
                    let lead = if numbered {
                        marker(&(i + 1).to_string(), k)
                    } else {
                        thumbnail(item.e, k)
                    };
                    list = list.child(self.list_item(item, lead));
                }
                list
            }
            Kind::ListItem => self.list_item(node, col()),
            Kind::FollowUpBlock => self.children(col().w_full().role("list"), node, "items"),
            Kind::FollowUpItem => ListRow::new(string(e, "text"))
                .key(key.id())
                .leading(text("↳").font(k.ty.ui).color(k.c.text_muted))
                .chevron()
                .disabled(s.phase() != Phase::Finished)
                .on_press(move |state: &mut S, _: &mut Tx| {
                    write(state).press_at(key);
                })
                .build(k),
            Kind::BarChart | Kind::HorizontalBarChart => bars(node, kind, k),
            Kind::LineChart => lines(node, k),
            Kind::PieChart => pie(e, k),
            Kind::SelectItem
            | Kind::CheckBoxItem
            | Kind::RadioItem
            | Kind::SwitchItem
            | Kind::Col
            | Kind::Series => return col(),
        };
        el.key(key.id())
    }
    fn control(&mut self, node: Node, control: Control, label: &str) -> El {
        let (e, key, k, write) = (node.e, node.key, self.kit, self.write);
        let s = (self.read)(self.state);
        let Some(field) = s.mount.fields.get(&key) else {
            return col();
        };
        let invalid = field.error.is_some();
        let on_change = move |state: &mut S, _: &mut Tx| {
            let s = write(state);
            if let Some(edit) = s.widgets.edits.get(&key)
                && !edit.is_composing()
            {
                let text = edit.text.clone();
                s.edit_at(key, &text);
            }
        };
        match control {
            Control::Input => {
                let Some(edit) = s.widgets.edits.get(&key) else {
                    return col();
                };
                let mut input = TextInput::new(edit).input_mode(match string(e, "type") {
                    "email" => rune::InputMode::Email,
                    "url" => rune::InputMode::Url,
                    "number" => rune::InputMode::Decimal,
                    _ => rune::InputMode::Text,
                });
                if string(e, "type") == "password" {
                    input = input.secure();
                }
                input
                    .width(None)
                    .label(label)
                    .placeholder(string(e, "placeholder"))
                    .invalid(invalid)
                    .read_only(!s.active())
                    .on_edit_opt(move |state: &mut S| write(state).widgets.edits.get_mut(&key))
                    .on_change(on_change)
                    .on_submit(move |state: &mut S, tx| {
                        if let Some(target) = write(state).submit_from(key) {
                            tx.focus(target, true);
                        }
                    })
                    .build(k)
                    .w_full()
            }
            Control::TextArea => {
                let Some(edit) = s.widgets.edits.get(&key) else {
                    return col();
                };
                let rows = e
                    .prop("rows")
                    .and_then(Value::as_f64)
                    .map_or(3, |r| r.clamp(1., 24.) as usize);
                TextArea::new(edit)
                    .rows(rows)
                    .label(label)
                    .placeholder(string(e, "placeholder"))
                    .invalid(invalid)
                    .read_only(!s.active())
                    .on_edit_opt(move |state: &mut S| write(state).widgets.edits.get_mut(&key))
                    .on_change(on_change)
                    .build(k)
                    .w_full()
            }
            Control::Select => {
                let opts = node
                    .children("items")
                    .filter(|i| !s.mount.hidden.contains(&i.key))
                    .map(|i| SelectOption::new(string(i.e, "value"), string(i.e, "label")));
                // Kit uses the provided key to tie its trigger and floating menu together.
                Select::options(key.id(), opts)
                    .appearance(rune_kit_core::SelectAppearance::Field)
                    .fill()
                    .label(label)
                    .placeholder(string(e, "placeholder"))
                    .current(Some(field.text()))
                    .open(s.widgets.open == Some(key))
                    .disabled(!s.active())
                    .invalid(invalid)
                    .control_size(size(e))
                    .on_toggle(move |state: &mut S| {
                        let s = write(state);
                        if s.active() && s.mount.fields.contains_key(&key) {
                            s.widgets.open = (s.widgets.open != Some(key)).then_some(key);
                        }
                    })
                    .on_close(move |state: &mut S| {
                        let s = write(state);
                        if s.widgets.open == Some(key) {
                            s.widgets.open = None;
                        }
                    })
                    .on_choose(move |state: &mut S, value, _| {
                        let s = write(state);
                        if s.widgets.open == Some(key) {
                            s.widgets.open = None;
                            s.edit_at(key, value);
                        }
                    })
                    .build(k, self.layer)
            }
            Control::Radio => {
                // Kit draws RadioGroup::label as visible text; FormControl already shows it,
                // so name the group for assistive tech only, like the checkbox groups.
                let mut group = RadioGroup::new().invalid(invalid).disabled(!s.active());
                for item in items(e, "items").filter(|i| i.component() == "RadioItem") {
                    let value = string(item, "value").to_owned();
                    let mut radio = RadioItem::new(string(item, "label"), field.text() == value);
                    if let Some(d) = item.prop("description").and_then(Value::as_str) {
                        radio = radio.description(d);
                    }
                    group = group.item(radio.on_select(move |state: &mut S| {
                        write(state).edit_at(key, &value);
                    }));
                }
                group.build(k).w_full().label(label)
            }
            Control::CheckBoxes | Control::Switches => {
                let checks = control == Control::CheckBoxes;
                let item_kind = if checks { "CheckBoxItem" } else { "SwitchItem" };
                let mut group = col().gap(8.).w_full().role("group").label(label);
                for item in items(e, "items").filter(|i| i.component() == item_kind) {
                    let name = string(item, "name").to_owned();
                    let on = field.checked(&name);
                    let title = item
                        .prop("label")
                        .and_then(Value::as_str)
                        .unwrap_or(string(item, "name"));
                    let description = item.prop("description").and_then(Value::as_str);
                    let toggle = move |state: &mut S| {
                        write(state).check_at(key, &name, !on);
                    };
                    let el = if checks {
                        let mut b = Checkbox::new(on).label(title).disabled(!s.active());
                        if let Some(d) = description {
                            b = b.description(d);
                        }
                        b.on_toggle(toggle).build(k)
                    } else {
                        let mut b = Switch::new(on).label(title).disabled(!s.active());
                        if let Some(d) = description {
                            b = b.description(d);
                        }
                        b.on_toggle(toggle).build(k)
                    };
                    group = group.child(el);
                }
                if checks {
                    group
                } else {
                    surface(group, string(e, "variant"), k)
                }
            }
        }
    }
    fn list_item(&mut self, node: Node, lead: El) -> El {
        let (e, key, k, write) = (node.e, node.key, self.kit, self.write);
        let s = (self.read)(self.state);
        let mut item = ListRow::new(string(e, "title")).key(key.id()).leading(lead);
        if let Some(subtitle) = e.prop("subtitle").and_then(Value::as_str) {
            item = item.description(subtitle);
        }
        if s.mount.buttons.contains_key(&key) {
            if let Some(label) = e.prop("actionLabel").and_then(Value::as_str) {
                item = item.trailing(text(label).font(k.ty.small).color(k.c.text_muted));
            }
            item = item
                .chevron()
                .disabled(s.phase() != Phase::Finished)
                .on_press(move |state: &mut S, tx: &mut Tx| {
                    if let Some(target) = write(state).press_at(key) {
                        tx.focus(target, true);
                    }
                });
        }
        item.build(k)
    }
    fn table(&self, node: Node) -> El {
        let key = node.key;
        let read = self.read;
        let write = self.write;
        let s = read(self.state);
        let columns: Vec<_> = node
            .children("columns")
            .filter(|c| c.e.component() == "Col")
            .collect();
        if columns.is_empty() {
            return col();
        }
        let mut count = 0;
        // Plain cells keep their Value (an Arc clone); component cells become
        // owned descriptions so the 'static cell closure can draw them.
        let mut cells: Vec<Vec<Cellish>> = Vec::with_capacity(columns.len());
        for column in &columns {
            let mut parts = column.children("data");
            let data = column.e.prop("data");
            let values = data.and_then(Value::as_array).unwrap_or(match data {
                Some(v @ Value::Element(_)) => std::slice::from_ref(v),
                _ => &[],
            });
            count = count.max(values.len());
            cells.push(
                values
                    .iter()
                    .map(|v| match v {
                        Value::Element(_) => parts
                            .next()
                            .filter(|n| !s.mount.hidden.contains(&n.key))
                            .map_or(Cellish::Text(String::new()), |n| {
                                Cellish::of(n, s.phase() == Phase::Finished, s)
                            }),
                        v => Cellish::Text(v.to_js_string()),
                    })
                    .collect(),
            );
        }
        let kit = Rc::new(self.kit.clone());
        let rev = s.revision();
        let mut table = Table::new(
            move |state: &S| read(state).widgets.table(key),
            move |state: &mut S| write(state).widgets.tables.entry(key).or_default(),
            move |_| count,
            |_, i| Cow::Owned(i.to_string()),
        );
        for (i, column) in columns.iter().enumerate() {
            let mut col = TableColumn::new(i.to_string(), string(column.e, "label"))
                .flex(1.)
                .min(88.);
            if string(column.e, "type") == "number" {
                col = col.align(rune::Align::End);
            }
            table = table.column(col);
        }
        table
            .cell(move |_, row, col| {
                let cell = col
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| cells.get(i))
                    .and_then(|c| c.get(row));
                match cell {
                    Some(Cellish::Text(t)) => Cell::text(t.clone()),
                    Some(Cellish::Tag { text, variant }) => Cell::el(tag(text, variant, &kit)),
                    Some(Cellish::Button {
                        key,
                        label,
                        variant,
                        size,
                        enabled,
                    }) => {
                        let key = *key;
                        Cell::el(
                            Button::new(label.clone())
                                .variant(*variant)
                                .control_size(*size)
                                .disabled(!enabled)
                                .on_press(move |state: &mut S, tx: &mut Tx| {
                                    let s = write(state);
                                    if s.revision() == rev
                                        && let Some(target) = s.press_at(key)
                                    {
                                        tx.focus(target, true);
                                    }
                                })
                                .build(&kit)
                                .key(key.id()),
                        )
                    }
                    None => Cell::text(""),
                }
            })
            .zebra(true)
            .scroll_wide(true)
            .build(self.state, self.kit)
            .w_full()
            .h(42. + (count.min(8) as f32) * 34.)
    }
}

/// An owned table cell, drawn inside the kit's `'static` cell closure.
enum Cellish {
    Text(String),
    Tag {
        text: String,
        variant: String,
    },
    Button {
        key: Key,
        label: String,
        variant: ButtonVariant,
        size: ControlSize,
        enabled: bool,
    },
}
impl Cellish {
    fn of(node: Node, finished: bool, s: &RenderSession) -> Self {
        let e = node.e;
        match e.component() {
            "Tag" => Self::Tag {
                text: string(e, "text").into(),
                variant: string(e, "variant").into(),
            },
            "Button" => Self::Button {
                key: node.key,
                label: string(e, "label").into(),
                variant: button_variant(e),
                size: size(e),
                enabled: finished
                    && s.mount
                        .buttons
                        .get(&node.key)
                        .is_some_and(|b| b.steps.is_some()),
            },
            _ => Self::Text(
                ["text", "label", "title"]
                    .into_iter()
                    .find_map(|p| e.prop(p)?.as_str())
                    .unwrap_or_default()
                    .into(),
            ),
        }
    }
}

fn button_variant(e: &Element) -> ButtonVariant {
    match (string(e, "type"), string(e, "variant")) {
        ("destructive", _) => ButtonVariant::Danger,
        (_, "secondary") => ButtonVariant::Outline,
        (_, "tertiary") => ButtonVariant::Ghost,
        _ => ButtonVariant::Contrast,
    }
}
fn button<S: 'static>(
    e: &Element,
    key: Key,
    rev: u64,
    enabled: bool,
    write: impl Fn(&mut S) -> &mut RenderSession + Copy + 'static,
) -> Button {
    Button::new(string(e, "label"))
        .variant(button_variant(e))
        .control_size(size(e))
        .disabled(!enabled)
        .on_press(move |state: &mut S, tx: &mut Tx| {
            let s = write(state);
            if s.revision() == rev
                && let Some(target) = s.press_at(key)
            {
                tx.focus(target, true);
            }
        })
}
fn size(e: &Element) -> ControlSize {
    match string(e, "size") {
        "extra-small" => ControlSize::Mini,
        "small" => ControlSize::Small,
        "large" => ControlSize::Large,
        _ => ControlSize::Regular,
    }
}
fn stack(e: &Element) -> El {
    let mut b = if string(e, "direction") == "row" {
        row()
    } else {
        col()
    };
    let wrap = e.prop("wrap").and_then(Value::as_bool) == Some(true);
    b = match string(e, "justify") {
        // Upstream keeps wrapped rows left-aligned instead of uneven gutters.
        "between" if wrap => b,
        "between" => b.justify_between(),
        "around" => b.justify_around(),
        "evenly" => b.justify_evenly(),
        "center" => b.center(),
        "end" => b.justify_end(),
        _ => b,
    };
    b = match string(e, "align") {
        "start" => b.items_start(),
        "center" => b.items_center(),
        "end" => b.items_end(),
        "baseline" => b.items_baseline(),
        _ => b.items_stretch(),
    };
    if wrap {
        b = b.flex_wrap();
    }
    b.min_w(0.).gap(match string(e, "gap") {
        "none" => 0.,
        "xs" => 4.,
        "s" => 6.,
        "l" => 20.,
        "xl" => 28.,
        "2xl" => 40.,
        _ => 12.,
    })
}
/// The card, sunk and clear container variants shared by Card, MarkDownRenderer and SwitchGroup.
fn surface(body: El, variant: &str, k: &Kit) -> El {
    match variant {
        "card" => Card::new().child(body).build(k),
        "sunk" => col()
            .w_full()
            .px(16.)
            .py(14.)
            .radius(k.radius.lg)
            .fill(k.c.layer_01)
            .child(body),
        _ => body,
    }
}
fn paragraph(content: &str, style: TextStyle, color: Color) -> El {
    text(content)
        .font(style)
        .color(color)
        .wrap()
        .min_w(0.)
        .shrink()
}
fn marker(label: &str, k: &Kit) -> El {
    col()
        .size(24., 24.)
        .center()
        .radius(12.)
        .fill(k.c.layer_02)
        .a11y_hidden()
        .child(
            text(label.to_owned())
                .font(k.ty.small_medium)
                .color(k.c.text_base),
        )
}
fn step(e: &Element, k: &Kit) -> El {
    col()
        .gap(2.)
        .grow(1.)
        .min_w(0.)
        .child(paragraph(string(e, "title"), k.ty.ui_medium, k.c.text_base))
        .child(paragraph(string(e, "details"), k.ty.small, k.c.text_muted))
}
fn thumbnail(e: &Element, k: &Kit) -> El {
    let alt = e
        .prop("image")
        .and_then(Value::as_object)
        .and_then(|i| i.get("alt"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    col()
        .size(40., 40.)
        .radius(k.radius.md)
        .fill(k.c.layer_02)
        .role("img")
        .label(alt)
}
fn tag(content: &str, variant: &str, k: &Kit) -> El {
    let badge = Badge::new(content);
    match variant {
        "info" => badge.colors(k.c.info.bg, k.c.info.fg, Some(k.c.info.border)),
        "success" => badge.variant(BadgeVariant::Success),
        "warning" => badge.variant(BadgeVariant::Warning),
        "danger" => badge.variant(BadgeVariant::Danger),
        _ => badge,
    }
    .build(k)
}
fn code_block(language: &str, code: &str, k: &Kit) -> El {
    let mut block = col()
        .w_full()
        .gap(6.)
        .px(12.)
        .py(10.)
        .radius(k.radius.md)
        .fill(k.c.layer_01)
        .border(1., k.c.border_base)
        .role("code");
    if !language.is_empty() {
        block = block.child(
            text(language.to_owned())
                .font(k.ty.small)
                .color(k.c.text_muted),
        );
    }
    block.child(
        text(code.to_owned())
            .font(k.ty.mono)
            .color(k.c.text_base)
            .wrap()
            .min_w(0.),
    )
}

/// Block-level CommonMark subset: ATX headings, paragraphs, bullet and ordered
/// lists, block quotes, fenced code and thematic breaks, with inline emphasis,
/// code spans and links. Rune Kit's Markdown widget is not compiled in.
fn markdown(src: &str, k: &Kit) -> El {
    let mut doc = col().gap(8.).w_full().min_w(0.);
    let mut para = String::new();
    let mut fence: Option<(String, String)> = None;
    let flush = |doc: El, para: &mut String| {
        if para.is_empty() {
            return doc;
        }
        let el = inline(para, k.ty.body, k);
        para.clear();
        doc.child(el)
    };
    for line in src.lines() {
        let trimmed = line.trim_start();
        if let Some((language, code)) = &mut fence {
            if trimmed.starts_with("```") {
                doc = doc.child(code_block(language, code.trim_end_matches('\n'), k));
                fence = None;
            } else {
                code.push_str(line);
                code.push('\n');
            }
            continue;
        }
        if let Some(language) = trimmed.strip_prefix("```") {
            doc = flush(doc, &mut para);
            fence = Some((language.trim().to_owned(), String::new()));
            continue;
        }
        let level = trimmed.bytes().take_while(|&b| b == b'#').count();
        let block = if trimmed.is_empty() {
            None
        } else if (1..=6).contains(&level) && trimmed[level..].starts_with(' ') {
            let (size, weight) = match level {
                1 => (22., 650.),
                2 => (18., 620.),
                _ => (16., 600.),
            };
            let style = TextStyle::new(k.text_size(size), weight).lh(k.text_size(size + 7.));
            Some(inline(trimmed[level..].trim(), style, k))
        } else if matches!(trimmed, "---" | "***" | "___") {
            Some(Divider::horizontal().build(k))
        } else if let Some(item) = ["- ", "* ", "+ "]
            .iter()
            .find_map(|p| trimmed.strip_prefix(p))
        {
            Some(bullet("•", item, k))
        } else if let Some((n, item)) = trimmed
            .split_once(". ")
            .filter(|(n, _)| !n.is_empty() && n.len() < 4 && n.bytes().all(|b| b.is_ascii_digit()))
        {
            Some(bullet(&format!("{n}."), item, k))
        } else if let Some(quote) = trimmed.strip_prefix('>') {
            Some(
                row()
                    .w_full()
                    .pl(10.)
                    .border_sides([0., 0., 0., 3.], k.c.border_strong)
                    .child(inline(quote.trim(), k.ty.body, k).color(k.c.text_muted)),
            )
        } else {
            if !para.is_empty() {
                para.push(' ');
            }
            para.push_str(trimmed.trim_end());
            continue;
        };
        doc = flush(doc, &mut para);
        if let Some(block) = block {
            doc = doc.child(block);
        }
    }
    // An unterminated fence is still streaming; show what has arrived.
    if let Some((language, code)) = fence {
        doc = doc.child(code_block(&language, code.trim_end_matches('\n'), k));
    }
    flush(doc, &mut para)
}
fn bullet(mark: &str, item: &str, k: &Kit) -> El {
    row()
        .w_full()
        .gap(8.)
        .items_start()
        .child(text(mark.to_owned()).font(k.ty.body).color(k.c.text_muted))
        .child(inline(item.trim(), k.ty.body, k).grow(1.))
}
fn inline(src: &str, style: TextStyle, k: &Kit) -> El {
    let mut out = String::with_capacity(src.len());
    let mut spans = Vec::new();
    let mut bold = None;
    let mut italic = None;
    let mut rest = src;
    let mut prev = ' ';
    while let Some(c) = rest.chars().next() {
        if rest.starts_with("**") || rest.starts_with("__") {
            match bold.take() {
                Some(start) => spans.push(Span::new(start, out.len()).bold()),
                None => bold = Some(out.len()),
            }
            rest = &rest[2..];
            continue;
        }
        let next = rest[c.len_utf8()..].chars().next().unwrap_or(' ');
        let flanking = !(prev.is_alphanumeric() && next.is_alphanumeric());
        if (c == '*' || c == '_') && flanking {
            match italic.take() {
                Some(start) => spans.push(Span::new(start, out.len()).italic()),
                None => italic = Some(out.len()),
            }
            rest = &rest[1..];
            continue;
        }
        if c == '`'
            && let Some(end) = rest[1..].find('`')
        {
            let start = out.len();
            out.push_str(&rest[1..1 + end]);
            spans.push(Span::new(start, out.len()).mono().bg(k.c.layer_02, 2.));
            rest = &rest[end + 2..];
            continue;
        }
        if c == '['
            && let Some(close) = rest.find(']')
            && rest[close..].starts_with("](")
            && let Some(end) = rest[close..].find(')')
        {
            let start = out.len();
            out.push_str(&rest[1..close]);
            spans.push(
                Span::new(start, out.len())
                    .color(k.c.text_accent)
                    .underline(k.c.text_accent),
            );
            rest = &rest[close + end + 1..];
            continue;
        }
        let c = if c == '\\' {
            rest = &rest[1..];
            match rest.chars().next() {
                Some(escaped) => escaped,
                None => break,
            }
        } else {
            c
        };
        out.push(c);
        prev = c;
        rest = &rest[c.len_utf8()..];
    }
    spans.retain(|s: &Span| s.start < s.end);
    rich(out, spans)
        .font(style)
        .color(k.c.text_base)
        .min_w(0.)
        .shrink()
}

fn series_color(k: &Kit, i: usize) -> Color {
    [
        k.c.bg_accent,
        k.c.success.icon,
        k.c.warning.icon,
        k.c.info.icon,
        k.c.danger.icon,
        k.c.text_muted,
    ][i % 6]
}
fn legend<'a>(names: impl Iterator<Item = &'a str>, k: &Kit) -> El {
    let mut legend = row().gap(12.).flex_wrap().w_full();
    for (i, name) in names.enumerate() {
        legend = legend.child(
            row()
                .gap(6.)
                .items_center()
                .child(col().size(10., 10.).radius(3.).fill(series_color(k, i)))
                .child(text(name.to_owned()).font(k.ty.small).color(k.c.text_muted)),
        );
    }
    legend
}
fn axis(group: El, e: &Element, name: &str, k: &Kit) -> El {
    match e.prop(name).and_then(Value::as_str) {
        Some(label) => group.child(
            text(label.to_owned())
                .font(k.ty.small)
                .color(k.c.text_muted),
        ),
        None => group,
    }
}
fn number(v: &Value) -> f32 {
    v.as_f64().map_or(f32::NAN, |f| f as f32)
}
fn bars(node: Node, kind: Kind, k: &Kit) -> El {
    let e = node.e;
    let horizontal = kind == Kind::HorizontalBarChart;
    let labels = e
        .prop("labels")
        .and_then(Value::as_array)
        .unwrap_or_default();
    let series: Vec<_> = node
        .children("series")
        .filter(|i| i.e.component() == "Series")
        .collect();
    let values = |s: &Node| -> Vec<f32> {
        s.e.prop("values")
            .and_then(Value::as_array)
            .unwrap_or_default()
            .iter()
            .map(number)
            .collect()
    };
    // Series sharing a stack id draw as one bar per label.
    let stack_groups = e.prop("stackGroups").and_then(Value::as_object);
    let mut groups: Vec<(Option<&str>, Vec<usize>)> = Vec::new();
    for (i, s) in series.iter().enumerate() {
        let id = if string(e, "variant") == "stacked" {
            Some("")
        } else {
            stack_groups
                .and_then(|g| g.get(string(s.e, "category")))
                .and_then(Value::as_str)
        };
        match groups.iter_mut().find(|g| id.is_some() && g.0 == id) {
            Some(group) => group.1.push(i),
            None => groups.push((id, vec![i])),
        }
    }
    let mut group = axis(col().gap(6.).w_full(), e, "yLabel", k);
    if groups.len() == series.len() {
        let mut plots = row().gap(12.).flex_wrap();
        for s in &series {
            let category = string(s.e, "category");
            let mut bars = BarChart::new(s.key.id())
                .label(category)
                .bars(labels.iter().map(Value::to_js_string).zip(values(s)));
            if horizontal {
                bars = bars.horizontal();
            }
            if let Some(h) = e.prop("height").and_then(Value::as_f64) {
                bars = bars.height(h.clamp(80., 800.) as f32);
            }
            plots = plots.child(
                col()
                    .min_w(128.)
                    .grow(1.)
                    .gap(4.)
                    .child(
                        text(category.to_owned())
                            .font(k.ty.ui_medium)
                            .color(k.c.text_base),
                    )
                    .child(bars.build(k)),
            );
        }
        group = group.child(plots);
    } else {
        let data: Vec<Vec<f32>> = series.iter().map(values).collect();
        let mut max = f32::EPSILON;
        for l in 0..labels.len() {
            for (_, members) in &groups {
                let total: f32 = members
                    .iter()
                    .filter_map(|&i| data[i].get(l).copied())
                    .filter(|v| v.is_finite() && *v > 0.)
                    .sum();
                max = max.max(total);
            }
        }
        let height = e
            .prop("height")
            .and_then(Value::as_f64)
            .map_or(200., |h| h.clamp(80., 800.) as f32);
        let plot = stacked(labels, &data, &groups, max, horizontal, k);
        group = group.child(if horizontal { plot } else { plot.h(height) });
        group = group.child(legend(series.iter().map(|s| string(s.e, "category")), k));
    }
    axis(group, e, "xLabel", k)
}
/// Stacked and grouped-stacked bars, which the kit's single-series BarChart cannot draw.
fn stacked(
    labels: &[Value],
    data: &[Vec<f32>],
    groups: &[(Option<&str>, Vec<usize>)],
    max: f32,
    horizontal: bool,
    k: &Kit,
) -> El {
    const VIEW: f32 = 100.;
    let segments = |l: usize, members: &[usize], at: f32, width: f32, mut shape: Shape| {
        let mut base = 0.;
        for &i in members {
            let v = data[i].get(l).copied().unwrap_or(f32::NAN);
            if !v.is_finite() || v <= 0. {
                continue;
            }
            let (a, b) = (base / max * VIEW, (base + v) / max * VIEW);
            base += v;
            let quad = if horizontal {
                vec![[a, at], [b, at], [b, at + width], [a, at + width]]
            } else {
                vec![
                    [at, VIEW - a],
                    [at + width, VIEW - a],
                    [at + width, VIEW - b],
                    [at, VIEW - b],
                ]
            };
            shape = shape.fill(quad, series_color(k, i));
        }
        shape
    };
    let names = labels.iter().map(Value::to_js_string);
    if horizontal {
        let mut rows = col().gap(6.).w_full();
        for (l, name) in names.enumerate() {
            let width = VIEW / groups.len() as f32;
            let mut shape = Shape::new();
            for (g, (_, members)) in groups.iter().enumerate() {
                shape = segments(
                    l,
                    members,
                    g as f32 * width + width * 0.1,
                    width * 0.8,
                    shape,
                );
            }
            rows = rows.child(
                row()
                    .gap(8.)
                    .w_full()
                    .items_center()
                    .role("listitem")
                    .label(name.clone())
                    .child(
                        text(name)
                            .font(k.ty.small)
                            .color(k.c.text_muted)
                            .w(96.)
                            .single_line(),
                    )
                    .child(
                        canvas(shape.view_box(VIEW, VIEW))
                            .grow(1.)
                            .h(18. * groups.len() as f32)
                            .a11y_hidden(),
                    ),
            );
        }
        return rows;
    }
    let band = VIEW / labels.len().max(1) as f32;
    let width = band * 0.7 / groups.len() as f32;
    let mut shape = Shape::new();
    for l in 0..labels.len() {
        for (g, (_, members)) in groups.iter().enumerate() {
            shape = segments(
                l,
                members,
                l as f32 * band + band * 0.15 + g as f32 * width,
                width * 0.9,
                shape,
            );
        }
    }
    let mut axis = row().w_full();
    for name in names {
        axis = axis.child(
            text(name)
                .font(k.ty.small)
                .color(k.c.text_muted)
                .single_line()
                .grow(1.)
                .flex_basis(0.)
                .min_w(0.)
                .center(),
        );
    }
    col()
        .w_full()
        .gap(4.)
        .child(
            canvas(shape.view_box(VIEW, VIEW))
                .w_full()
                .grow(1.)
                .min_h(0.)
                .a11y_hidden(),
        )
        .child(axis)
}
fn lines(node: Node, k: &Kit) -> El {
    let e = node.e;
    let labels = e
        .prop("labels")
        .and_then(Value::as_array)
        .unwrap_or_default();
    let mut chart = LineChart::new(node.key.id()).labels(labels.iter().map(Value::to_js_string));
    for s in node
        .children("series")
        .filter(|i| i.e.component() == "Series")
    {
        let values: Vec<f32> =
            s.e.prop("values")
                .and_then(Value::as_array)
                .unwrap_or_default()
                .iter()
                .map(number)
                .collect();
        chart = chart.series(string(s.e, "category"), values);
    }
    if let Some(h) = e.prop("height").and_then(Value::as_f64) {
        chart = chart.height(h.clamp(80., 800.) as f32);
    }
    let group = axis(col().gap(6.).w_full(), e, "yLabel", k).child(chart.build(k));
    axis(group, e, "xLabel", k)
}
fn pie(e: &Element, k: &Kit) -> El {
    const VIEW: f32 = 100.;
    let labels = e
        .prop("labels")
        .and_then(Value::as_array)
        .unwrap_or_default();
    let values: Vec<f32> = e
        .prop("values")
        .and_then(Value::as_array)
        .unwrap_or_default()
        .iter()
        .map(|v| number(v).max(0.))
        .collect();
    let total: f32 = values.iter().filter(|v| v.is_finite()).sum();
    let semi = string(e, "appearance") == "semiCircular";
    let donut = string(e, "variant") == "donut";
    let (sweep, start) = if semi {
        (std::f32::consts::PI, std::f32::consts::PI)
    } else {
        (std::f32::consts::TAU, -std::f32::consts::FRAC_PI_2)
    };
    let center = [VIEW / 2., VIEW / 2.];
    let (outer, inner) = (VIEW / 2., if donut { VIEW * 0.3 } else { 0. });
    let point = |r: f32, a: f32| [center[0] + r * a.cos(), center[1] + r * a.sin()];
    let mut shape = Shape::new();
    let mut angle = start;
    for (i, v) in values.iter().enumerate() {
        if total <= 0. || !v.is_finite() || *v <= 0. {
            continue;
        }
        let span = v / total * sweep;
        let steps = ((span / sweep) * 96.).ceil().max(2.) as usize;
        let arc =
            |r: f32| (0..=steps).map(move |s| point(r, angle + span * s as f32 / steps as f32));
        let mut polygon: Vec<[f32; 2]> = arc(outer).collect();
        if donut {
            polygon.extend(arc(inner).collect::<Vec<_>>().into_iter().rev());
        } else {
            polygon.push(center);
        }
        shape = shape.fill(polygon, series_color(k, i));
        angle += span;
    }
    let (h, view_h) = if semi { (90., VIEW / 2.) } else { (180., VIEW) };
    let summary = labels
        .iter()
        .zip(&values)
        .map(|(l, v)| format!("{}: {v}", l.to_js_string()))
        .collect::<Vec<_>>()
        .join(", ");
    let names: Vec<_> = labels.iter().map(Value::to_js_string).collect();
    col()
        .w_full()
        .gap(10.)
        .items_center()
        .role("img")
        .label(summary)
        .child(
            canvas(shape.view_box(VIEW, view_h))
                .size(180., h)
                .a11y_hidden(),
        )
        .child(legend(names.iter().map(String::as_str), k))
}
