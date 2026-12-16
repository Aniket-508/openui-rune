use crate::{ComponentDef, Param, Type, catalog, kit::Kit, mount::Key};
use openui_lang::{
    Element, Value,
    library::{Component, is_builtin, is_reserved},
};
use rune::El;
use serde_json::Value as Json;
use std::sync::{Arc, LazyLock};

type Draw = dyn Fn(Props<'_>, &Kit) -> El + Send + Sync;

#[derive(Clone)]
struct Registry {
    custom: Vec<ComponentDef>,
    spec: Json,
    parser: Arc<openui_lang::Library>,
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
            .field("custom", &self.0.views.keys().collect::<Vec<_>>())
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
        let hash = schema_hash(
            parser
                .components
                .values()
                .map(|c| (c.signature.as_str(), c.description.as_str())),
        );
        parser.id = catalog::ID.into();
        parser.version = format!("{}+{hash:016x}", catalog::VERSION);
        let mut spec = parser.spec.to_json();
        spec["id"] = Json::from(parser.id.as_str());
        spec["version"] = Json::from(parser.version.as_str());
        Library(Arc::new(Registry {
            custom: Vec::new(),
            spec,
            parser: Arc::new(parser),
            views: Default::default(),
        }))
    }
}

/// A stable schema fingerprint (FNV-1a) distinguishes saved replies across apps.
/// It hashes the ordered component signatures, not closures or randomized map hashes.
fn schema_hash<'a>(components: impl Iterator<Item = (&'a str, &'a str)>) -> u64 {
    components
        .flat_map(|(signature, description)| [signature, description])
        .flat_map(|text| text.bytes().chain([0]))
        .fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        })
}

/// Why [`Library::register`] rejected a component.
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
#[derive(Clone, Copy, Debug)]
pub struct Props<'a> {
    element: &'a Element,
    definition: &'a Component,
    key: Key,
}

impl<'a> Props<'a> {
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

impl Library {
    /// Register a model-callable leaf in Stack, Card and TabItem content.
    /// Parameter order is positional. A failed registration leaves the library intact.
    pub fn register(
        &mut self,
        def: ComponentDef,
        view: impl Fn(Props<'_>, &Kit) -> El + Send + Sync + 'static,
    ) -> Result<(), RegistrationError> {
        let name = def.name().to_owned();
        let invalid = |why| Err(RegistrationError::Name(name.clone(), why));
        if !is_identifier(&name) || !name.starts_with(|c: char| c.is_ascii_uppercase()) {
            return invalid("expected an identifier starting with an uppercase letter");
        }
        if is_builtin(&name) || is_reserved(&name) || name == "ActionExpression" {
            return invalid("reserved by OpenUI Lang");
        }
        if self.0.parser.component(&name).is_some() {
            return invalid("already defined");
        }
        validate(def.params())?;
        let mut custom = self.0.custom.clone();
        custom.push(def);
        let defs = catalog::build(&custom);
        let signatures: Vec<_> = defs.iter().map(ComponentDef::signature).collect();
        let hash = schema_hash(
            signatures
                .iter()
                .zip(&defs)
                .map(|(signature, def)| (signature.as_str(), def.description())),
        );
        let version = format!("{}+{hash:016x}", catalog::VERSION);
        let spec = catalog::export(&defs, catalog::ID, &version);
        let parser = Arc::new(catalog::parser(&spec));
        let inner = Arc::make_mut(&mut self.0);
        inner.custom = custom;
        inner.spec = spec;
        inner.parser = parser;
        inner.views.insert(name, Arc::new(view));
        Ok(())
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

    pub(crate) fn draw(&self, element: &Element, key: Key, kit: &Kit) -> Option<El> {
        let draw = self.0.views.get(&element.name)?;
        let definition = self.0.parser.component(&element.name)?;
        let props = Props {
            element,
            definition,
            key,
        };
        // Generated content must not crash the host, including a view that panics.
        let el = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| draw(props, kit)))
            .unwrap_or_else(|_| {
                rune::text(format!("{} failed to render", element.name))
                    .font(kit.ty.small)
                    .color(kit.c.danger.fg)
            });
        Some(el.key(key.id()))
    }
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
