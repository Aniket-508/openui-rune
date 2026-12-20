//! Rune views borrow the evaluated program. Handlers capture keys, never program borrows.
use crate::{
    Phase, RenderSession,
    catalog::Kind,
    mount::{Control, Key, Mount, Node, Read, binding, items, string},
};
use openui_lang::{Element, Value, js};
use rune::{
    Color, El, Shadow, Shape, Span, TextEdit, TextStyle, Tx, canvas, col, el, icon, rich, row, text,
};
use rune_kit_core::{
    BarChart, Button, ButtonSkin, ButtonVariant, Cell, Checkbox, Collapsible, ControlSize, Divider,
    Field, IconButton, IconButtonVariant, Kit, LineChart, ListRow, RadioGroup, RadioItem,
    SegmentedControl, Select, SelectOption, Switch, Table, TableColumn, TableState, TableStyle,
    TextArea, TextInput, glyphs,
};
use std::{borrow::Cow, cell::RefCell, collections::HashMap, rc::Rc, sync::Arc};

type Cells = Arc<Vec<Vec<Cellish>>>;

#[derive(Default)]
pub(crate) struct Widgets {
    edits: HashMap<Key, TextEdit>,
    tables: HashMap<Key, TableState>,
    cells: RefCell<HashMap<Key, Cells>>,
    // Lent to a table drawn before its state exists, e.g. while a frame races a refresh.
    detached: TableState,
    pub open: Option<Key>,
}
impl Widgets {
    pub fn sync(&mut self, mount: &Mount) {
        self.cells.get_mut().clear();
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
            // The state's key must be the table element's: it finds its viewport's width
            // under it to share that width among the flex columns.
            self.tables
                .entry(k)
                .or_insert_with(|| TableState::new().key(k.id()));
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
        let Some(kind) = Kind::from_name(&e.name) else {
            return s.views.draw(e, key, k, s).unwrap_or_else(col);
        };
        let el = match kind {
            Kind::Stack => self.children(stack(e), node, "children"),
            Kind::Card => {
                let body = self.children(stack(e), node, "children");
                surface(body, string(e, "variant"), k)
            }
            Kind::CardHeader => {
                let mut header = col().gap(4.).w_full().min_w(0.);
                if let Some(title) = e.props.get("title").and_then(Value::as_str) {
                    header = header.child(paragraph(title, heading(k, 16.), k.c.text_base));
                }
                if let Some(subtitle) = e.props.get("subtitle").and_then(Value::as_str) {
                    header = header.child(paragraph(subtitle, k.ty.text_small, k.c.text_muted));
                }
                header
            }
            Kind::TextContent => {
                let style = match string(e, "size") {
                    "small" => k.ty.small,
                    "small-heavy" => k.ty.small_medium,
                    "large" => TextStyle::new(k.text_size(18.), 400.).lh(k.text_size(26.)),
                    "large-heavy" => heading(k, 22.),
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
                let binding = binding(e, "visible").map(str::to_owned);
                let shown = match &binding {
                    Some(name) => s.state(name),
                    None => e.props.get("visible"),
                }
                .and_then(Read::bool);
                if !shown.unwrap_or(binding.is_none()) {
                    return col();
                }
                let mut alert = alert(e, k);
                if let Some(name) = binding.filter(|_| s.active()) {
                    alert = alert.child(
                        IconButton::new(k.glyph.close)
                            .variant(IconButtonVariant::Ghost)
                            .control_size(ControlSize::Small)
                            .label(rune::labels::label(rune::Label::Close))
                            .on_press(move |state: &mut S, _: &mut Tx| {
                                write(state).set_binding(&name, Value::Bool(false));
                            })
                            .build(k)
                            .key("close")
                            .mt(-6.)
                            .mr(-8.),
                    );
                }
                alert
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
                if let Some(src) = e.props.get("src").and_then(Value::as_str) {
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
                if let Some(hint) = e.props.get("hint").and_then(Value::as_str) {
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
            Kind::Button => button(e, key, rev, s.enabled(key), write, k).build(k),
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
                // shadcn's TabsList hugs its triggers rather than spanning the row.
                col()
                    .gap(12.)
                    .child(row().w_full().min_w(0.).child(picker))
                    .child(self.draw(tabs[index], None))
            }
            Kind::TabItem | Kind::AccordionItem => {
                self.children(col().gap(12.).w_full(), node, "content")
            }
            Kind::Accordion => {
                // shadcn's Accordion: open rows divided by hairlines, a chevron at the end.
                let open = s.mount.choices.get(&key).cloned().unwrap_or_default();
                let mut accordion = col().w_full().role("group");
                let items = node
                    .children("items")
                    .filter(|i| !s.mount.hidden.contains(&i.key));
                for (i, item) in items.enumerate() {
                    let value = string(item.e, "value").to_owned();
                    let expanded = !value.is_empty() && value == open;
                    let title = string(item.e, "trigger").to_owned();
                    let mut section = Collapsible::new(title.clone(), expanded)
                        .control_size(ControlSize::ExtraLarge)
                        .arrow_always()
                        .arrow_end()
                        .title_with(move |font, color| {
                            text(title)
                                .key("title")
                                .font(TextStyle {
                                    weight: 500.,
                                    ..font
                                })
                                .color(color)
                        })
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
                        section = section.child(self.draw(item, None).pb(16.));
                    }
                    accordion = accordion.child(
                        col()
                            .key(format!("item{i}"))
                            .w_full()
                            .border_sides([0., 0., 1., 0.], k.c.border_base)
                            .child(section.build(k)),
                    );
                }
                accordion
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
                for t in e.props.get("tags").and_then(Read::list).unwrap_or_default() {
                    tags = tags.child(tag(&js::to_string(t), "secondary", k));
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
                .disabled(!s.enabled(key))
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
            if let Some(edit) = s.widgets().edits.get(&key)
                && !edit.is_composing()
            {
                let text = edit.text.clone();
                s.edit_at(key, &text);
            }
        };
        match control {
            Control::Custom => unreachable!("custom fields draw through their registered view"),
            Control::Input => {
                let Some(edit) = s.widgets().edits.get(&key) else {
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
                    .on_edit_opt(move |state: &mut S| {
                        write(state).widgets_mut().edits.get_mut(&key)
                    })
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
                let Some(edit) = s.widgets().edits.get(&key) else {
                    return col();
                };
                let rows = e
                    .props
                    .get("rows")
                    .and_then(Read::num)
                    .map_or(3, |r| r.clamp(1., 24.) as usize);
                TextArea::new(edit)
                    .rows(rows)
                    .label(label)
                    .placeholder(string(e, "placeholder"))
                    .invalid(invalid)
                    .read_only(!s.active())
                    .on_edit_opt(move |state: &mut S| {
                        write(state).widgets_mut().edits.get_mut(&key)
                    })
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
                    .open(s.widgets().open == Some(key))
                    .disabled(!s.active())
                    .invalid(invalid)
                    .control_size(size(e))
                    .on_toggle(move |state: &mut S| {
                        let s = write(state);
                        if s.active() && s.mount.fields.contains_key(&key) {
                            let widgets = s.widgets_mut();
                            widgets.open = (widgets.open != Some(key)).then_some(key);
                        }
                    })
                    .on_close(move |state: &mut S| {
                        let s = write(state);
                        if s.widgets().open == Some(key) {
                            s.widgets_mut().open = None;
                        }
                    })
                    .on_choose(move |state: &mut S, value, _| {
                        let s = write(state);
                        if s.widgets().open == Some(key) {
                            s.widgets_mut().open = None;
                            s.edit_at(key, value);
                        }
                    })
                    .build(k, self.layer)
            }
            Control::Radio => {
                // Kit draws RadioGroup::label as visible text; FormControl already shows it,
                // so name the group for assistive tech only, like the checkbox groups.
                let mut group = RadioGroup::new().invalid(invalid).disabled(!s.active());
                for item in items(e, "items").filter(|i| i.name == "RadioItem") {
                    let value = string(item, "value").to_owned();
                    let mut radio = RadioItem::new(string(item, "label"), field.text() == value);
                    if let Some(d) = item.props.get("description").and_then(Value::as_str) {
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
                for item in items(e, "items").filter(|i| i.name == item_kind) {
                    let name = string(item, "name").to_owned();
                    let on = field.checked(&name);
                    let title = item
                        .props
                        .get("label")
                        .and_then(Value::as_str)
                        .unwrap_or(string(item, "name"));
                    let description = item.props.get("description").and_then(Value::as_str);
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
                        // shadcn's switch leads its label; Kit's trails it, so the switch keeps
                        // the accessible name and the copy beside it is drawn here.
                        let control = Switch::new(on)
                            .label(title)
                            .hide_label()
                            .disabled(!s.active())
                            .on_toggle(toggle)
                            .build(k);
                        let mut copy =
                            col().gap(2.).grow(1.).shrink().min_w(0.).child(
                                paragraph(title, k.ty.body_medium, k.c.text_base).a11y_hidden(),
                            );
                        if let Some(d) = description {
                            copy = copy.child(paragraph(d, k.ty.text_small, k.c.text_muted));
                        }
                        row()
                            .gap(12.)
                            .w_full()
                            .items_start()
                            .child(control.mt(2.))
                            .child(copy)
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
        if let Some(subtitle) = e.props.get("subtitle").and_then(Value::as_str) {
            item = item.description(subtitle);
        }
        if s.mount.buttons.contains_key(&key) {
            if let Some(label) = e.props.get("actionLabel").and_then(Value::as_str) {
                item = item.trailing_accessory(text(label).font(k.ty.small).color(k.c.text_muted));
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
            .filter(|c| c.e.name == "Col")
            .collect();
        if columns.is_empty() {
            return col();
        }
        let cells = s
            .widgets()
            .cells
            .borrow_mut()
            .entry(key)
            .or_insert_with(|| table_cells(&columns, &s.mount))
            .clone();
        let count = cells.iter().map(Vec::len).max().unwrap_or_default();
        let kit = Rc::new(self.kit.clone());
        let rev = s.revision();
        // shadcn's Table: muted medium headers, hairlines between rows, no stripes or column rules.
        let style = TableStyle {
            row_height: self.kit.text_size(40.),
            header_height: self.kit.text_size(40.),
            cell_pad: 8.,
            header_font: self.kit.ty.text_small_medium,
            rule: Color::TRANSPARENT,
            ..TableStyle::from_kit(self.kit)
        };
        let (row_height, header_height) = (style.row_height, style.header_height);
        let rule = self.kit.c.border_base;
        let mut table = Table::new(
            move |state: &S| read(state).widgets().table(key),
            move |state: &mut S| {
                (write(state).widgets_mut().tables)
                    .entry(key)
                    .or_insert_with(|| TableState::new().key(key.id()))
            },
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
            table = table.column(col.resizable(false));
        }
        table
            .cell(move |state, row, col| {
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
                    }) => {
                        let key = *key;
                        Cell::el(
                            styled(Button::new(label.clone()), *variant, &kit)
                                .control_size(*size)
                                .disabled(!read(state).enabled(key))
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
            .row(move |_, _, r| r.border_sides([1., 0., 0., 0.], rule))
            .style(style)
            .scroll_wide(true)
            .build(self.state, self.kit)
            .w_full()
            .h(header_height + 2. + (count.min(8) as f32) * row_height)
    }
}

fn table_cells(columns: &[Node<'_>], mount: &Mount) -> Cells {
    Arc::new(
        columns
            .iter()
            .map(|column| {
                let mut parts = column.children("data");
                let data = column.e.props.get("data");
                let values = data.and_then(Read::list).unwrap_or(match data {
                    Some(v @ Value::Element(_)) => std::slice::from_ref(v),
                    _ => &[],
                });
                values
                    .iter()
                    .map(|v| match v {
                        Value::Element(_) => parts
                            .next()
                            .filter(|n| !mount.hidden.contains(&n.key))
                            .map_or_else(|| Cellish::Text(String::new()), Cellish::of),
                        v => Cellish::Text(js::to_string(v)),
                    })
                    .collect()
            })
            .collect(),
    )
}

/// An immutable cell description shared by all draws of one mount.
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
    },
}
impl Cellish {
    fn of(node: Node) -> Self {
        let e = node.e;
        match e.name.as_str() {
            "Tag" => Self::Tag {
                text: string(e, "text").into(),
                variant: string(e, "variant").into(),
            },
            "Button" => Self::Button {
                key: node.key,
                label: string(e, "label").into(),
                variant: button_variant(e),
                size: size(e),
            },
            _ => Self::Text(
                ["text", "label", "title"]
                    .into_iter()
                    .find_map(|p| e.props.get(p)?.as_str())
                    .unwrap_or_default()
                    .into(),
            ),
        }
    }
}

fn button_variant(e: &Element) -> ButtonVariant {
    match (string(e, "type"), string(e, "variant")) {
        ("destructive", _) => ButtonVariant::Danger,
        (_, "secondary") => ButtonVariant::Neutral,
        (_, "tertiary") => ButtonVariant::Ghost,
        _ => ButtonVariant::Contrast,
    }
}
/// shadcn's buttons: primary solid without a sheen, outline secondary, ghost tertiary and a
/// solid destructive button in the danger colour.
fn styled(b: Button, variant: ButtonVariant, k: &Kit) -> Button {
    match variant {
        ButtonVariant::Danger => b.variant(ButtonVariant::Danger).skin(
            ButtonSkin::for_variant(k, ButtonVariant::Contrast)
                .fill(k.c.danger.fg)
                .ink(k.c.bg_base)
                .icon(k.c.bg_base)
                .sheen(None),
        ),
        ButtonVariant::Contrast => b.variant(variant).skin_with(|s| s.sheen(None)),
        _ => b.variant(variant),
    }
}
fn button<S: 'static>(
    e: &Element,
    key: Key,
    rev: u64,
    enabled: bool,
    write: impl Fn(&mut S) -> &mut RenderSession + Copy + 'static,
    k: &Kit,
) -> Button {
    styled(Button::new(string(e, "label")), button_variant(e), k)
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
    let wrap = e.props.get("wrap").and_then(Read::bool) == Some(true);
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
        "card" => {
            // shadcn's Card: a hairline frame and the raised elevation's soft drop. Its rings
            // are left out; the border draws the edge.
            let drop: Vec<Shadow> = k
                .elevation
                .raised
                .iter()
                .filter(|s| s.blur > 0.)
                .copied()
                .collect();
            k.elevate(
                col()
                    .w_full()
                    .min_w(0.)
                    .padding(20.)
                    .radius(k.radius.xl)
                    .fill(k.c.bg_base)
                    .border(1., k.c.border_base)
                    .role("group")
                    .child(body),
                &drop,
            )
        }
        "sunk" => col()
            .w_full()
            .min_w(0.)
            .padding(16.)
            .radius(k.radius.xl)
            .fill(k.c.layer_01)
            .child(body),
        _ => body,
    }
}
/// Semibold, tightly tracked heading type at `size`.
fn heading(k: &Kit, size: f32) -> TextStyle {
    TextStyle::new(k.text_size(size), 600.)
        .lh(k.text_size(size + 8.))
        .tracking(-size * 0.025)
}
/// shadcn's Alert: a bordered card row with a status icon, a medium title and a muted
/// description. Only errors take colour, the kit's danger colour.
fn alert(e: &Element, k: &Kit) -> El {
    let c = &k.c;
    let (state, glyph) = match string(e, "variant") {
        "error" => (Some(&c.danger), Some(k.glyph.circle_x)),
        "warning" => (Some(&c.warning), Some(&glyphs::WARNING)),
        "success" => (Some(&c.success), Some(&glyphs::CIRCLE_CHECK)),
        "neutral" => (None, None),
        _ => (Some(&c.info), Some(&glyphs::INFO)),
    };
    let error = string(e, "variant") == "error";
    let (title_ink, icon_ink) = state.map_or((c.text_base, c.icon_base), |s| (s.fg, s.icon));
    let (body_ink, border) = if error {
        (c.danger.fg.alpha(c.danger.fg.a * 0.9), c.danger.border)
    } else {
        (c.text_muted, c.border_base)
    };
    let title = string(e, "title");
    let mut root = row()
        .role("note")
        .w_full()
        .items_start()
        .gap(12.)
        .px(16.)
        .py(12.)
        .radius(k.radius.lg)
        .fill(c.bg_base)
        .border(1., border);
    if !title.is_empty() {
        root = root.label(title);
    }
    if let Some(glyph) = glyph {
        root = root.child(
            el().key("icon")
                .size(k.text_size(16.), k.text_size(20.))
                .center()
                .a11y_hidden()
                .child(icon(glyph, k.text_size(16.)).color(icon_ink)),
        );
    }
    let mut body = col().key("body").grow(1.).shrink().min_w(0.).gap(2.);
    if !title.is_empty() {
        body = body.child(paragraph(title, k.ty.body_medium, title_ink).key("title"));
    }
    let description = string(e, "description");
    if !description.is_empty() {
        body = body.child(paragraph(description, k.ty.text_small, body_ink).key("description"));
    }
    root.child(body)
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
        .props
        .get("image")
        .and_then(Read::map)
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
/// shadcn's Badge: outline for neutral tags, secondary (muted) for the other statuses with
/// their status ink, and the solid destructive badge for danger.
fn tag(content: &str, variant: &str, k: &Kit) -> El {
    let c = &k.c;
    let (fill, ink, border) = match variant {
        "danger" => (c.danger.fg, c.bg_base, c.danger.fg),
        "neutral" => (Color::TRANSPARENT, c.text_base, c.border_base),
        "info" => (c.layer_02, c.info.fg, c.layer_02),
        "success" => (c.layer_02, c.success.fg, c.layer_02),
        "warning" => (c.layer_02, c.warning.fg, c.layer_02),
        _ => (c.layer_02, c.text_base, c.layer_02),
    };
    row()
        .role("status")
        .label(content)
        .center()
        .h(k.text_size(20.))
        .px(8.)
        .radius(k.radius.md)
        .fill(fill)
        .border(1., border)
        .child(
            text(content.to_owned())
                .key("label")
                .font(TextStyle::new(k.text_size(12.), 500.).lh(k.text_size(16.)))
                .color(ink)
                .single_line()
                .a11y_hidden(),
        )
}
fn code_block(language: &str, code: &str, k: &Kit) -> El {
    let mut block = col()
        .w_full()
        .gap(6.)
        .px(12.)
        .py(10.)
        .radius(k.radius.lg)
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
            let size = match level {
                1 => 22.,
                2 => 18.,
                _ => 16.,
            };
            Some(inline(trimmed[level..].trim(), heading(k, size), k))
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
                    .pl(12.)
                    .border_sides([0., 0., 0., 2.], k.c.border_base)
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
    let mut open = [None; 4];
    let mut rest = src;
    let mut prev = ' ';
    while let Some(c) = rest.chars().next() {
        if matches!(c, '*' | '_') {
            let bold = rest[1..].starts_with(c);
            let len = if bold { 2 } else { 1 };
            let next = rest[len..].chars().next().unwrap_or(' ');
            let slot = &mut open[usize::from(c == '_') * 2 + usize::from(bold)];
            let in_word = prev.is_alphanumeric() && next.is_alphanumeric();
            if !in_word
                && !prev.is_whitespace()
                && let Some((start, _, _)) = slot.take()
            {
                let span = Span::new(start, out.len());
                spans.push(if bold { span.bold() } else { span.italic() });
                rest = &rest[len..];
                continue;
            }
            if !in_word && !next.is_whitespace() && slot.is_none() {
                *slot = Some((out.len(), rest.len(), &rest[..len]));
                rest = &rest[len..];
                continue;
            }
            out.push_str(&rest[..len]);
            prev = c;
            rest = &rest[len..];
            continue;
        }
        if c == '`'
            && let Some(end) = rest[1..].find('`')
        {
            let start = out.len();
            out.push_str(&rest[1..1 + end]);
            spans.push(Span::new(start, out.len()).mono().bg(k.c.layer_02, 2.));
            prev = '`';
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
            prev = ')';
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
    // Restore unmatched delimiters in reverse source order, including streamed prefixes.
    open.sort_by_key(|entry| entry.map(|(_, remaining, _)| remaining));
    for (at, _, delimiter) in open.into_iter().flatten() {
        out.insert_str(at, delimiter);
        let (at, len) = (at as u32, delimiter.len() as u32);
        for span in &mut spans {
            if span.start >= at {
                span.start += len;
            }
            if span.end > at {
                span.end += len;
            }
        }
    }
    spans.retain(|s: &Span| s.start < s.end);
    rich(out, spans)
        .font(style)
        .color(k.c.text_base)
        .min_w(0.)
        .shrink()
}

/// Greys that stay apart on the page: the kit's text colour mixed toward its surface in OKLab,
/// strongest first, so any theme's charts stay monochrome.
fn series_color(k: &Kit, i: usize) -> Color {
    const STEPS: [f32; 5] = [0., 0.6, 0.3, 0.8, 0.15];
    let [a, b] = [k.c.text_base, k.c.bg_base].map(Color::to_oklab);
    let t = STEPS[i % STEPS.len()];
    Color::from_oklab(std::array::from_fn(|j| a[j] + (b[j] - a[j]) * t)).alpha(1.)
}
fn legend<'a>(names: impl Iterator<Item = &'a str>, k: &Kit) -> El {
    let mut legend = row().gap(16.).flex_wrap().w_full();
    for (i, name) in names.enumerate() {
        legend = legend.child(
            row()
                .gap(6.)
                .items_center()
                .child(col().size(8., 8.).radius(2.).fill(series_color(k, i)))
                .child(text(name.to_owned()).font(k.ty.small).color(k.c.text_muted)),
        );
    }
    legend
}
fn axis(group: El, e: &Element, name: &str, k: &Kit) -> El {
    match e.props.get(name).and_then(Value::as_str) {
        Some(label) => group.child(
            text(label.to_owned())
                .font(k.ty.small)
                .color(k.c.text_muted),
        ),
        None => group,
    }
}
fn number(v: &Value) -> f32 {
    v.num().map_or(f32::NAN, |f| f as f32)
}
fn bars(node: Node, kind: Kind, k: &Kit) -> El {
    let e = node.e;
    let horizontal = kind == Kind::HorizontalBarChart;
    let labels = e
        .props
        .get("labels")
        .and_then(Read::list)
        .unwrap_or_default();
    let series: Vec<_> = node
        .children("series")
        .filter(|i| i.e.name == "Series")
        .collect();
    let values = |s: &Node| -> Vec<f32> {
        s.e.props
            .get("values")
            .and_then(Read::list)
            .unwrap_or_default()
            .iter()
            .map(number)
            .collect()
    };
    // Series sharing a stack id draw as one bar per label.
    let stack_groups = e.props.get("stackGroups").and_then(Read::map);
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
                .color(series_color(k, 0))
                .bars(labels.iter().map(js::to_string).zip(values(s)));
            if horizontal {
                bars = bars.horizontal();
            }
            if let Some(h) = e.props.get("height").and_then(Read::num) {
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
        let height = e
            .props
            .get("height")
            .and_then(Read::num)
            .map_or(200., |h| h.clamp(80., 800.) as f32);
        let plot = stacked(labels, &data, &groups, horizontal, k);
        group = group.child(if horizontal { plot } else { plot.h(height) });
        group = group.child(legend(series.iter().map(|s| string(s.e, "category")), k));
    }
    axis(group, e, "xLabel", k)
}
#[derive(Default)]
struct StackRange {
    low: f32,
    high: f32,
}

impl StackRange {
    fn add(&mut self, value: f32) -> Option<(f32, f32)> {
        if !value.is_finite() || value == 0. {
            return None;
        }
        let edge = if value < 0. {
            &mut self.low
        } else {
            &mut self.high
        };
        let start = *edge;
        *edge += value;
        Some((start, *edge))
    }
}

/// Stacked and grouped-stacked bars, which the kit's single-series BarChart cannot draw.
fn stacked(
    labels: &[Value],
    data: &[Vec<f32>],
    groups: &[(Option<&str>, Vec<usize>)],
    horizontal: bool,
    k: &Kit,
) -> El {
    const VIEW: f32 = 100.;
    let mut domain = StackRange::default();
    for l in 0..labels.len() {
        for (_, members) in groups {
            let mut range = StackRange::default();
            for &i in members {
                if let Some(&value) = data[i].get(l) {
                    range.add(value);
                }
            }
            domain.low = domain.low.min(range.low);
            domain.high = domain.high.max(range.high);
        }
    }
    let scale =
        |v: f32| (v - domain.low) / (domain.high - domain.low).max(f32::MIN_POSITIVE) * VIEW;
    let segments = |l: usize, members: &[usize], at: f32, width: f32, mut shape: Shape| {
        let mut range = StackRange::default();
        for &i in members {
            let v = data[i].get(l).copied().unwrap_or(f32::NAN);
            let Some((start, end)) = range.add(v) else {
                continue;
            };
            let (a, b) = (scale(start.min(end)), scale(start.max(end)));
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
    let names = labels.iter().map(js::to_string);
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
        .props
        .get("labels")
        .and_then(Read::list)
        .unwrap_or_default();
    let mut chart = LineChart::new(node.key.id()).labels(labels.iter().map(js::to_string));
    let series = node.children("series").filter(|i| i.e.name == "Series");
    for (i, s) in series.enumerate() {
        let values: Vec<f32> =
            s.e.props
                .get("values")
                .and_then(Read::list)
                .unwrap_or_default()
                .iter()
                .map(number)
                .collect();
        chart = chart.series_colored(string(s.e, "category"), values, series_color(k, i));
    }
    if let Some(h) = e.props.get("height").and_then(Read::num) {
        chart = chart.height(h.clamp(80., 800.) as f32);
    }
    let group = axis(col().gap(6.).w_full(), e, "yLabel", k).child(chart.build(k));
    axis(group, e, "xLabel", k)
}
fn pie(e: &Element, k: &Kit) -> El {
    const VIEW: f32 = 100.;
    let labels = e
        .props
        .get("labels")
        .and_then(Read::list)
        .unwrap_or_default();
    let values: Vec<f32> = e
        .props
        .get("values")
        .and_then(Read::list)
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
        .map(|(l, v)| format!("{}: {v}", js::to_string(l)))
        .collect::<Vec<_>>()
        .join(", ");
    let names: Vec<_> = labels.iter().map(js::to_string).collect();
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

#[test]
fn stacks_accumulate_on_both_sides_of_zero() {
    let mut range = StackRange::default();
    assert_eq!(range.add(10.), Some((0., 10.)));
    assert_eq!(range.add(-7.), Some((0., -7.)));
    assert_eq!(range.add(f32::NAN), None);
    assert_eq!(range.add(-3.), Some((-7., -10.)));
    assert_eq!(range.add(4.), Some((10., 14.)));
}
