//! OpenUI Lang §5.4. Rule order is significant.
use regex::{Regex, RegexBuilder};
use serde_json::Value;
use std::sync::LazyLock;
use url::Url;

static EMAIL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[^\s@]+@[^\s@]+\.[^\s@]+$").unwrap());
static FLOAT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[+-]?(?:Infinity|(?:[0-9]+\.?[0-9]*|\.[0-9]+)(?:[Ee][+-]?[0-9]+)?)").unwrap()
});

fn number(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| FLOAT.find(v.as_str()?.trim_start())?.as_str().parse().ok())
}

pub fn validate(value: &Value, rules: &Value) -> Option<String> {
    let empty = value.is_null()
        || value.as_str() == Some("")
        || value.as_array().is_some_and(Vec::is_empty)
        || value.as_object().is_some_and(|m| m.is_empty());
    let text = value.as_str().unwrap_or_default();
    let len = || {
        value
            .as_array()
            .map_or_else(|| text.encode_utf16().count(), Vec::len) as f64
    };
    for (name, arg) in rules.as_object()? {
        if empty && name != "required" {
            continue;
        }
        let enabled = arg.as_bool() == Some(true);
        let msg = match name.as_str() {
            "required" if enabled && empty => "This field is required.",
            "email" if enabled && !EMAIL.is_match(text) => "Enter a valid email address.",
            "url" if enabled && !Url::parse(text).is_ok_and(|u| u.has_host()) => {
                "Enter an absolute URL with a host."
            }
            "numeric" if enabled && number(value).is_none() => "Enter a number.",
            "minLength" if arg.as_f64().is_some_and(|m| len() < m) => {
                return Some(format!("Enter at least {arg} characters."));
            }
            "maxLength" if arg.as_f64().is_some_and(|m| len() > m) => {
                return Some(format!("Enter at most {arg} characters."));
            }
            "min"
                if arg
                    .as_f64()
                    .is_some_and(|m| number(value).is_none_or(|n| n < m)) =>
            {
                return Some(format!("Enter a value of at least {arg}."));
            }
            "max"
                if arg
                    .as_f64()
                    .is_some_and(|m| number(value).is_none_or(|n| n > m)) =>
            {
                return Some(format!("Enter a value of at most {arg}."));
            }
            "pattern" => {
                let Some(pattern) = arg.as_str().filter(|p| p.len() <= 1024) else {
                    return Some("Invalid validation pattern.".into());
                };
                match RegexBuilder::new(pattern)
                    .size_limit(512 * 1024)
                    .nest_limit(32)
                    .build()
                {
                    Ok(re) if re.is_match(text) => continue,
                    Ok(_) => "Value does not match the expected format.",
                    Err(_) => "Invalid validation pattern.",
                }
            }
            _ => continue,
        };
        return Some(msg.to_owned());
    }
    None
}
