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

/// The 16 native definitions plus application-specific Rune views. Clones share
/// an immutable snapshot until registration, so existing renderers never change.
#[derive(Clone)]
pub struct Library(Arc<Registry>);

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

#[derive(Debug, thiserror::Error)]
pub enum RegistrationError {
    #[error(transparent)]
    Definition(#[from] openui::LibraryError),
    #[error("invalid custom parameter `{0}`: {1}")]
    Parameter(String, &'static str),
}

/// Borrowed values for one occurrence, including optional property defaults.
#[derive(Clone, Copy)]
pub struct Props<'a> {
    element: &'a Element,
    definition: &'a ComponentDef,
    key: Key,
}

impl<'a> Props<'a> {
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
        // A stable schema fingerprint distinguishes saved replies across apps.
        // Hash the ordered wire definitions, not closures or randomized map hashes.
        let schema = catalog::export(&parser, catalog::ID, catalog::VERSION);
        let hash = schema["schema"]["$defs"]
            .to_string()
            .bytes()
            .fold(0xcbf29ce484222325u64, |h, b| {
                (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
            });
        let inner = Arc::make_mut(&mut self.0);
        inner.parser = parser;
        inner.version = format!("{}+{hash:016x}", catalog::VERSION);
        inner.views.insert(name, Arc::new(view));
        Ok(())
    }

    pub fn id(&self) -> &str {
        catalog::ID
    }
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
        Some(
            draw(
                Props {
                    element,
                    definition,
                    key,
                },
                kit,
            )
            .key(key.id()),
        )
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
