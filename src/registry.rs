use crate::{ComponentDef, Param, Type, catalog};
#[cfg(feature = "native")]
use crate::{PressOutcome, RenderSession, StreamId, kit::Kit, mount::Key};
use openui_lang::library::{is_builtin, is_reserved};
#[cfg(feature = "native")]
use openui_lang::{Element, Value, library::Component};
#[cfg(feature = "native")]
use rune::El;
use serde_json::Value as Json;
use std::sync::{Arc, LazyLock};

#[cfg(feature = "native")]
type Draw = dyn Fn(Props<'_>, &Kit) -> El + Send + Sync;

#[derive(Clone)]
struct Registry {
    custom: Vec<ComponentDef>,
    spec: Json,
    parser: Arc<openui_lang::Library>,
    #[cfg(feature = "native")]
    views: indexmap::IndexMap<String, Arc<Draw>>,
}

/// The built-in native components plus application-specific Rune views. Clones
/// share an immutable snapshot until registration, so existing renderers never change.
#[derive(Clone)]
pub struct Library(Arc<Registry>);

impl std::fmt::Debug for Library {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Library")
            .field("id", &self.id())
            .field("version", &self.version())
            .field(
                "custom",
                &self
                    .0
                    .custom
                    .iter()
                    .map(ComponentDef::name)
                    .collect::<Vec<_>>(),
            )
            .finish()
    }
}

impl Default for Library {
    fn default() -> Self {
        static DEFAULT: LazyLock<Library> = LazyLock::new(|| {
            let (spec, parser) = &*catalog::CATALOG;
            Library(Arc::new(Registry {
                custom: Vec::new(),
                spec: spec.clone(),
                parser: parser.clone(),
                #[cfg(feature = "native")]
                views: Default::default(),
            }))
        });
        DEFAULT.clone()
    }
}

/// Wrap a library read from a LibrarySpec elsewhere, such as the official
/// conformance library. Its components parse and validate as declared; only
/// names that match a built-in component get a native view. Its functions are
/// not run: a call evaluates to null with a `runtime-error`.
impl From<openui_lang::Library> for Library {
    fn from(mut parser: openui_lang::Library) -> Self {
        let mut spec = parser.spec.to_json();
        let hash = schema_hash(&spec);
        parser.id = catalog::ID.into();
        parser.version = format!("{}+{hash:016x}", catalog::VERSION);
        spec["id"] = Json::from(parser.id.as_str());
        spec["version"] = Json::from(parser.version.as_str());
        Library(Arc::new(Registry {
            custom: Vec::new(),
            spec,
            parser: Arc::new(parser),
            #[cfg(feature = "native")]
            views: Default::default(),
        }))
    }
}

/// A stable schema fingerprint (FNV-1a) distinguishes saved replies across apps.
/// Preserve positional order, binding signatures and defaults, but not help text.
fn schema_hash(spec: &Json) -> u64 {
    let mut schema = spec["schema"].clone();
    if let Some(defs) = schema.get_mut("$defs").and_then(Json::as_object_mut) {
        for def in defs.values_mut().filter_map(Json::as_object_mut) {
            def.shift_remove("description");
        }
    }
    let signatures = spec["components"]
        .as_object()
        .into_iter()
        .flat_map(|c| c.values())
        .filter_map(|c| c["signature"].as_str());
    schema
        .to_string()
        .bytes()
        .chain(signatures.flat_map(|s| s.bytes().chain([0])))
        .fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        })
}

/// Why the library rejected a component.
#[derive(Debug, thiserror::Error)]
pub enum RegistrationError {
    /// The name is not an uppercase identifier, is reserved, or is already defined.
    #[error("invalid component name `{0}`: {1}")]
    Name(String, &'static str),
    /// A parameter is not a plain data property a custom view can read.
    #[error("invalid custom parameter `{0}`: {1}")]
    Parameter(String, &'static str),
}

/// Borrowed values for one occurrence, including optional property defaults.
#[cfg(feature = "native")]
#[derive(Clone, Copy, Debug)]
pub struct Props<'a> {
    element: &'a Element,
    definition: &'a Component,
    key: Key,
    field: Option<(FieldHandle, &'a str)>,
}

/// A custom control's occurrence in one reply. Safe to capture in a Rune callback.
#[cfg(feature = "native")]
#[derive(Clone, Copy, Debug)]
pub struct FieldHandle {
    key: Key,
    stream: StreamId,
}

#[cfg(feature = "native")]
impl FieldHandle {
    /// Update this field's value, including its binding if present.
    pub fn edit(self, session: &mut RenderSession, value: &str) -> bool {
        session.stream_id() == self.stream && session.edit_at(self.key, value)
    }

    /// Validate and execute the field's optional action through the session.
    pub fn press(self, session: &mut RenderSession) -> PressOutcome {
        if session.stream_id() != self.stream {
            return PressOutcome::NotFound;
        }
        session.dispatch(self.key).0
    }
}

#[cfg(feature = "native")]
impl<'a> Props<'a> {
    /// The callback handle and resolved current value of a registered field.
    pub fn field(&self) -> Option<(FieldHandle, &'a str)> {
        self.field
    }
    /// The evaluated property, else its declared default. `None` while a
    /// streamed argument has not arrived yet.
    pub fn get(&self, name: &str) -> Option<&'a Value> {
        self.element
            .props
            .get(name)
            .filter(|value| !value.is_null())
            .or_else(|| {
                self.definition
                    .params
                    .iter()
                    .find(|p| p.name == name)?
                    .default
                    .as_ref()
            })
    }

    /// Empty for missing or non-string values, including incomplete streams.
    pub fn string(&self, name: &str) -> &'a str {
        self.get(name).and_then(Value::as_str).unwrap_or_default()
    }

    /// Stable occurrence key for descendants of this view.
    pub fn key(&self) -> String {
        self.key.id()
    }
}

/// Collect validated definitions, then compile the parser and schema once.
#[derive(Default)]
pub struct LibraryBuilder {
    base: Library,
    custom: Vec<ComponentDef>,
    #[cfg(feature = "native")]
    views: indexmap::IndexMap<String, Arc<Draw>>,
}

impl LibraryBuilder {
    fn add(&mut self, def: ComponentDef) -> Result<(), RegistrationError> {
        let name = def.name().to_owned();
        let invalid = |why| Err(RegistrationError::Name(name.clone(), why));
        if !is_identifier(&name) || !name.starts_with(|c: char| c.is_ascii_uppercase()) {
            return invalid("expected an identifier starting with an uppercase letter");
        }
        if is_builtin(&name) || is_reserved(&name) || name == "ActionExpression" {
            return invalid("reserved by OpenUI Lang");
        }
        if self.base.0.parser.component(&name).is_some()
            || self.custom.iter().any(|d| d.name() == name)
        {
            return invalid("already defined");
        }
        self.custom.push(def);
        Ok(())
    }

    /// Register the schema alone, for headless validation and replay.
    pub fn define(&mut self, def: ComponentDef) -> Result<(), RegistrationError> {
        validate(def.params())?;
        self.add(def)
    }

    /// Define a string field with positional `name, value?, rules?, action?`.
    pub fn define_field(&mut self, name: &str, description: &str) -> Result<(), RegistrationError> {
        self.add(
            ComponentDef::new(name, description)
                .param(Param::required("name", Type::String))
                .param(Param::optional("value", Type::String).bindable())
                .param(catalog::rules())
                .param(Param::optional("action", Type::action())),
        )
    }

    /// Add a native leaf without rebuilding the parser.
    #[cfg(feature = "native")]
    pub fn register(
        &mut self,
        def: ComponentDef,
        view: impl Fn(Props<'_>, &Kit) -> El + Send + Sync + 'static,
    ) -> Result<(), RegistrationError> {
        let name = def.name().to_owned();
        self.define(def)?;
        self.views.insert(name, Arc::new(view));
        Ok(())
    }

    /// Register a bound string control, also allowed inside `FormControl`.
    #[cfg(feature = "native")]
    pub fn register_field(
        &mut self,
        name: &str,
        description: &str,
        view: impl Fn(Props<'_>, &Kit) -> El + Send + Sync + 'static,
    ) -> Result<(), RegistrationError> {
        self.define_field(name, description)?;
        self.views.insert(name.into(), Arc::new(view));
        Ok(())
    }

    /// Return an error to show the fallback even on targets that abort on panic.
    #[cfg(feature = "native")]
    pub fn register_fallible<E>(
        &mut self,
        def: ComponentDef,
        view: impl Fn(Props<'_>, &Kit) -> Result<El, E> + Send + Sync + 'static,
    ) -> Result<(), RegistrationError> {
        self.register(def, move |props, kit| {
            view(props, kit).unwrap_or_else(|_| fallback(&props.element.name, kit))
        })
    }

    /// Compile the complete ordered library.
    pub fn build(self) -> Library {
        if self.custom.is_empty() {
            return self.base;
        }
        let mut custom = self.base.0.custom.clone();
        custom.extend(self.custom);
        let mut spec = catalog::export(&catalog::build(&custom), catalog::ID, catalog::VERSION);
        spec["version"] = Json::String(format!("{}+{:016x}", catalog::VERSION, schema_hash(&spec)));
        #[cfg(feature = "native")]
        let mut views = self.base.0.views.clone();
        #[cfg(feature = "native")]
        views.extend(self.views);
        Library(Arc::new(Registry {
            custom,
            parser: Arc::new(catalog::parser(&spec)),
            spec,
            #[cfg(feature = "native")]
            views,
        }))
    }
}

impl Library {
    /// Start a batch with all built-in components.
    pub fn builder() -> LibraryBuilder {
        LibraryBuilder::default()
    }

    /// Register a native leaf atomically. Prefer `builder` for multiple views.
    #[cfg(feature = "native")]
    pub fn register(
        &mut self,
        def: ComponentDef,
        view: impl Fn(Props<'_>, &Kit) -> El + Send + Sync + 'static,
    ) -> Result<(), RegistrationError> {
        let mut builder = LibraryBuilder {
            base: self.clone(),
            ..Default::default()
        };
        builder.register(def, view)?;
        *self = builder.build();
        Ok(())
    }

    pub(crate) fn is_field(&self, name: &str) -> bool {
        self.0
            .custom
            .iter()
            .any(|d| d.name() == name && d.params().iter().any(Param::is_bindable))
    }

    /// The LibrarySpec id, shared by every library.
    pub fn id(&self) -> &str {
        &self.0.parser.id
    }

    /// The catalog version, suffixed with a schema hash once views are registered.
    /// Stored messages only load into a library with the same version.
    pub fn version(&self) -> &str {
        &self.0.parser.version
    }
    pub(crate) fn identity(&self) -> String {
        format!("{}@{}", self.id(), self.version())
    }

    /// Ordered LibrarySpec for the model prompt, including registered views.
    /// The parser reads this very spec.
    pub fn spec(&self) -> Json {
        self.0.spec.clone()
    }

    pub(crate) fn parser(&self) -> &Arc<openui_lang::Library> {
        &self.0.parser
    }

    pub(crate) fn accepts(&self, parent: &str, slot: &str, child: &str) -> bool {
        catalog::accepts(&self.0.parser, parent, slot, child)
    }

    #[cfg(feature = "native")]
    pub(crate) fn draw(
        &self,
        element: &Element,
        key: Key,
        kit: &Kit,
        session: &RenderSession,
    ) -> Option<El> {
        let draw = self.0.views.get(&element.name)?;
        let definition = self.0.parser.component(&element.name)?;
        let props = Props {
            element,
            definition,
            key,
            field: session.mount.fields.get(&key).map(|f| {
                (
                    FieldHandle {
                        key,
                        stream: session.stream_id(),
                    },
                    f.text(),
                )
            }),
        };
        let el = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| draw(props, kit)))
            .unwrap_or_else(|_| fallback(&element.name, kit));
        Some(el.key(key.id()))
    }
}

#[cfg(feature = "native")]
fn fallback(name: &str, kit: &Kit) -> El {
    rune::text(format!("{name} failed to render"))
        .font(kit.ty.small)
        .color(kit.c.danger.fg)
}

fn is_identifier(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .enumerate()
            .all(|(i, c)| c.is_ascii_alphabetic() || c == b'_' || (i > 0 && c.is_ascii_digit()))
}

fn validate(params: &[Param]) -> Result<(), RegistrationError> {
    let mut optional = false;
    for (i, p) in params.iter().enumerate() {
        let invalid = |why| RegistrationError::Parameter(p.name().to_owned(), why);
        if !is_identifier(p.name()) || params[..i].iter().any(|other| other.name() == p.name()) {
            return Err(invalid("expected a unique identifier"));
        }
        if optional && p.is_required() {
            return Err(invalid("required parameters must precede optional ones"));
        }
        optional |= !p.is_required();
        if p.is_bindable() || !supported(p.ty()) {
            return Err(invalid("expected a non-binding data property"));
        }
        if p.default_value().is_some_and(|v| !matches_value(p.ty(), v)) {
            return Err(invalid("default does not match the declared type"));
        }
    }
    Ok(())
}

fn supported(ty: &Type) -> bool {
    match ty {
        Type::String | Type::Boolean | Type::Number => true,
        Type::Enum(values) => !values.is_empty() && values.iter().all(Json::is_string),
        Type::List(item) => supported(item),
        Type::Object(fields) => validate(fields).is_ok(),
        Type::Union(types) => !types.is_empty() && types.iter().all(supported),
        _ => false,
    }
}

fn matches_value(ty: &Type, value: &Json) -> bool {
    match ty {
        Type::String => value.is_string(),
        Type::Boolean => value.is_boolean(),
        Type::Number => value.as_f64().is_some_and(f64::is_finite),
        Type::Enum(values) => values.contains(value),
        Type::List(item) => value
            .as_array()
            .is_some_and(|a| a.iter().all(|v| matches_value(item, v))),
        Type::Object(fields) => value.as_object().is_some_and(|obj| {
            fields.iter().all(|p| {
                obj.get(p.name())
                    .map_or(!p.is_required(), |v| matches_value(p.ty(), v))
            })
        }),
        Type::Union(types) => types.iter().any(|ty| matches_value(ty, value)),
        _ => false,
    }
}
