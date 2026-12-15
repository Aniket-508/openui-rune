//! Rune views borrow the evaluated program. Handlers capture keys, never program borrows.
use crate::{
    Phase, RenderSession,
    catalog::Kind,
    mount::{Key, Mount, Node, items, string},
};
use openui::{Element, Value};
use rune::{El, TextEdit, Tx, col, row, text};
use rune_kit_core::{
    BarChart, Button, ButtonVariant, Card, Cell, ControlSize, Field, Kit, SegmentedControl, Select,
    SelectOption, Table, TableColumn, TableState, TextInput,
};
use std::{borrow::Cow, collections::HashMap};

#[derive(Default)]
pub(crate) struct Widgets {
    edits: HashMap<Key, TextEdit>,
    tables: HashMap<Key, TableState>,
    pub open: Option<Key>,
}
impl Widgets {
    pub fn sync(&mut self, mount: &Mount) {
        self.edits.retain(|k, _| mount.fields.contains_key(k));
        for (&key, f) in &mount.fields {
            if f.select {
                continue;
            }
            let edit = self
                .edits
                .entry(key)
                .or_insert_with(|| TextEdit::new(&f.value));
            if !edit.is_composing() && edit.text != f.value {
                edit.replace_text(&f.value);
            }
        }
        self.tables.retain(|k, _| mount.tables.contains(k));
        for &k in &mount.tables {
            self.tables.entry(k).or_insert_with(TableState::new);
        }
        if self.open.is_some_and(|k| !mount.fields.contains_key(&k)) {
            self.open = None;
        }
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
            Kind::Stack | Kind::Card => {
                let mut body = self.children(stack(e), node, "children");
                if kind == Kind::Card && string(e, "variant") != "clear" {
                    body = Card::new().child(body).build(k);
                }
                body
            }
            Kind::TextContent => {
                let style = match string(e, "size") {
                    "small" => k.ty.small,
                    "small-heavy" => k.ty.small_medium,
                    "large" => rune::TextStyle::new(k.text_size(18.), 440.).lh(k.text_size(25.)),
                    "large-heavy" => {
                        rune::TextStyle::new(k.text_size(22.), 650.).lh(k.text_size(29.))
                    }
                    _ => k.ty.body,
                };
                text(string(e, "text"))
                    .font(style)
                    .color(k.c.text_base)
                    .wrap()
                    .min_w(0.)
                    .shrink()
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
            Kind::Input | Kind::Select => {
                let field = &s.mount.fields[&key];
                let label = label.unwrap_or(&field.address.name);
                if field.select {
                    let opts = node
                        .children("items")
                        .filter(|i| !s.mount.hidden.contains(&i.key))
                        .map(|i| SelectOption::new(string(i.e, "value"), string(i.e, "label")));
                    // Kit uses the provided key to tie its trigger and floating menu together.
                    return Select::options(key.id(), opts)
                        .appearance(rune_kit_core::SelectAppearance::Field)
                        .fill()
                        .label(label)
                        .placeholder(string(e, "placeholder"))
                        .current(Some(&field.value))
                        .open(s.widgets.open == Some(key))
                        .disabled(!s.active())
                        .invalid(field.error.is_some())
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
                        .build(k, self.layer);
                }
                TextInput::new(&s.widgets.edits[&key])
                    .input_mode(if string(e, "type") == "email" {
                        rune::InputMode::Email
                    } else {
                        rune::InputMode::Text
                    })
                    .width(None)
                    .label(label)
                    .placeholder(string(e, "placeholder"))
                    .invalid(field.error.is_some())
                    .read_only(!s.active())
                    .on_edit_opt(move |state: &mut S| write(state).widgets.edits.get_mut(&key))
                    .on_change(move |state: &mut S, _| {
                        let s = write(state);
                        if let Some(edit) = s.widgets.edits.get(&key)
                            && !edit.is_composing()
                        {
                            let text = edit.text.clone();
                            s.edit_at(key, &text);
                        }
                    })
                    .on_submit(move |state: &mut S, tx| {
                        if let Some(target) = write(state).submit_from(key) {
                            tx.focus(target, true);
                        }
                    })
                    .build(k)
                    .w_full()
            }
            Kind::Buttons => {
                let group = if string(e, "direction") == "column" {
                    col()
                } else {
                    row().flex_wrap()
                };
                self.children(group.gap(8.).w_full(), node, "buttons")
            }
            Kind::Button => Button::new(string(e, "label"))
                .variant(if string(e, "variant") == "secondary" {
                    ButtonVariant::Outline
                } else {
                    ButtonVariant::Contrast
                })
                .control_size(size(e))
                .disabled(s.phase() != Phase::Finished || s.mount.buttons[&key].action.is_none())
                .on_press(move |state: &mut S, tx: &mut Tx| {
                    let s = write(state);
                    if s.revision() == rev
                        && let Some(target) = s.press_at(key)
                    {
                        tx.focus(target, true);
                    }
                })
                .build(k),
            Kind::Tabs => {
                let tabs: Vec<_> = node
                    .children("items")
                    .filter(|i| !s.mount.hidden.contains(&i.key))
                    .collect();
                let Some(selected) = s.mount.tabs.get(&key) else {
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
                let picker = SegmentedControl::new(&labels, Some(index))
                    .as_tabs()
                    .scrolls(true)
                    .on_pick(move |state: &mut S, i, _| {
                        let s = write(state);
                        if s.revision() == rev
                            && let Some(v) = values.get(i)
                        {
                            s.choose_tab(key, v.clone());
                        }
                    })
                    .build(k);
                col()
                    .gap(12.)
                    .child(picker)
                    .child(self.draw(tabs[index], None))
            }
            Kind::TabItem => self.children(col().gap(12.), node, "content"),
            Kind::Table => self.table(node),
            Kind::BarChart => chart(node, k),
            Kind::SelectItem | Kind::Col | Kind::Series => return col(),
        };
        el.key(key.id())
    }
    fn table(&self, node: Node) -> El {
        let key = node.key;
        let read = self.read;
        let write = self.write;
        let columns: Vec<_> = items(node.e, "columns")
            .filter(|c| c.component() == "Col")
            .collect();
        // Cloning a Value array retains its Arc, not a copy of the cell data.
        let data: Vec<_> = columns
            .iter()
            .map(|e| e.prop("data").cloned().unwrap_or(Value::Null))
            .collect();
        let count = data
            .iter()
            .filter_map(Value::as_array)
            .map(<[Value]>::len)
            .max()
            .unwrap_or_default();
        if columns.is_empty() {
            return col();
        }
        let mut table = Table::new(
            move |state: &S| &read(state).widgets.tables[&key],
            move |state: &mut S| {
                write(state)
                    .widgets
                    .tables
                    .entry(key)
                    .or_insert_with(TableState::new)
            },
            move |_| count,
            |_, i| Cow::Owned(i.to_string()),
        );
        for (i, column) in columns.iter().enumerate() {
            let mut col = TableColumn::new(i.to_string(), string(column, "label"))
                .flex(1.)
                .min(88.);
            if string(column, "type") == "number" {
                col = col.align(rune::Align::End);
            }
            table = table.column(col);
        }
        table
            .cell(move |_, row, col| {
                let cell = col
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| data.get(i))
                    .and_then(Value::as_array)
                    .and_then(|a| a.get(row));
                Cell::text(cell.map(Value::to_js_string).unwrap_or_default())
            })
            .zebra(true)
            .scroll_wide(true)
            .build(self.state, self.kit)
            .w_full()
            .h(42. + (count.min(8) as f32) * 34.)
    }
}
fn size(e: &Element) -> ControlSize {
    match string(e, "size") {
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
    b = match string(e, "justify") {
        "between" => b.justify_between(),
        "center" => b.center(),
        "end" => b.justify_end(),
        _ => b,
    };
    b = match string(e, "align") {
        "start" => b.items_start(),
        "center" => b.items_center(),
        "end" => b.items_end(),
        _ => b.items_stretch(),
    };
    if e.prop("wrap").and_then(Value::as_bool) == Some(true) {
        b = b.flex_wrap();
    }
    b.min_w(0.).gap(match string(e, "gap") {
        "none" => 0.,
        "s" => 6.,
        "l" => 20.,
        _ => 12.,
    })
}
fn chart(node: Node, k: &Kit) -> El {
    let e = node.e;
    let labels = e
        .prop("labels")
        .and_then(Value::as_array)
        .unwrap_or_default();
    let mut group = col().gap(6.).w_full();
    if let Some(y) = e.prop("yLabel").and_then(Value::as_str) {
        group = group.child(text(y).font(k.ty.small).color(k.c.text_muted));
    }
    let mut plots = row().gap(12.).flex_wrap();
    for series in node
        .children("series")
        .filter(|i| i.e.component() == "Series")
    {
        let vals = series
            .e
            .prop("values")
            .and_then(Value::as_array)
            .unwrap_or_default();
        let category = string(series.e, "category");
        let mut bars = BarChart::new(series.key.id()).label(category).bars(
            labels
                .iter()
                .zip(vals)
                .map(|(l, v)| (l.to_js_string(), v.as_f64().unwrap_or_default() as f32)),
        );
        if string(e, "variant") == "horizontal" {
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
                .child(text(category).font(k.ty.ui_medium).color(k.c.text_base))
                .child(bars.build(k)),
        );
    }
    group = group.child(plots);
    if let Some(x) = e.prop("xLabel").and_then(Value::as_str) {
        group = group.child(text(x).font(k.ty.small).color(k.c.text_muted));
    }
    group
}
