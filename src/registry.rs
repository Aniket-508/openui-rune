use crate::{ComponentDef, Param, Type, Value, catalog, kit::Kit, mount::Key};
use openui::Element;
use rune::El;
use std::sync::{Arc, LazyLock};

type Draw = dyn Fn(Props<'_>, &Kit) -> El + Send + Sync;

#[derive(Clone)]
struct Registry {
    parser: openui::Library,
    views: indexmap::IndexMap<String, Arc<Draw>>,
    version: String,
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
            Library(Arc::new(Registry {
                parser: catalog::library(),
                views: Default::default(),
                version: catalog::VERSION.into(),
            }))
        });
        DEFAULT.clone()
    }
}

/// Wrap a parser library built elsewhere, such as the official conformance
/// library. Its components parse and validate as declared; only names that match
/// a built-in component get a native view.
impl From<openui::Library> for Library {
    fn from(parser: openui::Library) -> Self {
        let version = format!("{}+{:016x}", catalog::VERSION, schema_hash(&parser));
        Library(Arc::new(Registry {
            parser,
            views: Default::default(),
            version,
        }))
    }
}

/// A stable schema fingerprint (FNV-1a) distinguishes saved replies across apps.
/// It hashes the ordered component signatures, not closures or randomized map hashes.
fn schema_hash(parser: &openui::Library) -> u64 {
    parser
        .components()
        .iter()
        .flat_map(|c| [c.signature(), c.description().to_owned()])
        .flat_map(|text| text.into_bytes().into_iter().chain([0]))
        .fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        })
}

/// Why [`Library::register`] rejected a component.
#[derive(Debug, thiserror::Error)]
pub enum RegistrationError {
    /// The definition conflicts with the library (duplicate or reserved name, bad schema).
    #[error(transparent)]
    Definition(#[from] openui::LibraryError),
    /// A parameter is not a plain data property a custom view can read.
    #[error("invalid custom parameter `{0}`: {1}")]
    Parameter(String, &'static str),
}

/// Borrowed values for one occurrence, including optional property defaults.
#[derive(Clone, Copy, Debug)]
pub struct Props<'a> {
    element: &'a Element,
    definition: &'a ComponentDef,
    key: Key,
}

impl<'a> Props<'a> {
    /// The evaluated property, else its declared default. `None` while a
    /// streamed argument has not arrived yet.
    pub fn get(&self, name: &str) -> Option<&'a Value> {
        self.element
            .prop(name)
            .filter(|value| !value.is_null())
            .or_else(|| {
                self.definition
                    .params()
                    .iter()
                    .find(|p| p.name() == name)?
                    .default_value()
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
        if def.name() == "ActionExpression" {
            return Err(openui::LibraryError::Reserved(def.name().into()).into());
        }
        validate(def.params())?;
        let name = def.name().to_owned();
        let mut custom = self.parser().components()[catalog::Kind::ALL.len()..].to_vec();
        custom.push(def);
        let parser = catalog::build(&custom)?;
        let hash = schema_hash(&parser);
        let inner = Arc::make_mut(&mut self.0);
        inner.parser = parser;
        inner.version = format!("{}+{hash:016x}", catalog::VERSION);
        inner.views.insert(name, Arc::new(view));
        Ok(())
    }

    /// The LibrarySpec id, shared by every library.
    pub fn id(&self) -> &str {
        catalog::ID
    }

    /// The catalog version, suffixed with a schema hash once views are registered.
    /// Stored messages only load into a library with the same version.
    pub fn version(&self) -> &str {
        &self.0.version
    }
    pub(crate) fn identity(&self) -> String {
        format!("{}@{}", self.id(), self.version())
    }

    /// Ordered LibrarySpec for the model prompt, including registered views.
    pub fn spec(&self) -> serde_json::Value {
        catalog::export(self.parser(), self.id(), self.version())
    }

    pub(crate) fn parser(&self) -> &openui::Library {
        &self.0.parser
    }

    pub(crate) fn accepts(&self, parent: &str, slot: &str, child: &str) -> bool {
        catalog::accepts(self.parser(), parent, slot, child)
    }

    pub(crate) fn draw(&self, element: &Element, key: Key, kit: &Kit) -> Option<El> {
        let draw = self.0.views.get(element.component())?;
        let definition = self.parser().component(element.component())?;
        let props = Props {
            element,
            definition,
            key,
        };
        // Generated content must not crash the host, including a view that panics.
        let el = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| draw(props, kit)))
            .unwrap_or_else(|_| {
                rune::text(format!("{} failed to render", element.component()))
                    .font(kit.ty.small)
                    .color(kit.c.danger.fg)
            });
        Some(el.key(key.id()))
    }
}

fn validate(params: &[Param]) -> Result<(), RegistrationError> {
    let mut optional = false;
    for (i, p) in params.iter().enumerate() {
        let invalid = |why| RegistrationError::Parameter(p.name().to_owned(), why);
        if p.name().is_empty()
            || !p
                .name()
                .bytes()
                .enumerate()
                .all(|(i, c)| c.is_ascii_alphabetic() || c == b'_' || (i > 0 && c.is_ascii_digit()))
            || params[..i].iter().any(|other| other.name() == p.name())
        {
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
        Type::Enum(values) => !values.is_empty() && values.iter().all(|v| v.as_str().is_some()),
        Type::List(item) => supported(item),
        Type::Object(fields) => validate(fields).is_ok(),
        Type::Union(types) => !types.is_empty() && types.iter().all(supported),
        _ => false,
    }
}

fn matches_value(ty: &Type, value: &Value) -> bool {
    match ty {
        Type::String => value.as_str().is_some(),
        Type::Boolean => value.as_bool().is_some(),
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
