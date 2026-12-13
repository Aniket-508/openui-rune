//! OpenUI stored messages (prompt spec §7) and completed edits (language §7).
//! Only the decoded program belongs in the parser or an assistant history
//! turn. Context is host data, never implicitly executed or sent to a model.

use std::borrow::Cow;
use std::fmt::Write;

use serde_json::Value;
use url::form_urlencoded;

pub use openui::merge_statements as merge;

const PREFIX: &str = "]]>openui:";
const CONTENT: &str = "]]>openui:content";
const CONTEXT_LINE: &str = "\n]]>openui:context\n";
const END_LINE: &str = "\n]]>openui:end";

/// The last attempt in a stored response. Unmarked responses are accepted
/// unchanged. A missing `end` never implies a successful completion.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredMessage<'a> {
    pub program: Cow<'a, str>,
    /// The decoded `id@version`, not a parser or a component library.
    pub library: Option<String>,
    /// Older hosts may send only a `libraryVersion` attribute.
    pub library_version: Option<String>,
    /// Parsed JSON, or the original string for non-JSON bodies.
    pub context: Option<Value>,
    pub complete: bool,
    pub marked: bool,
}

/// Wrap a program for storage. `library`, when present, is `id@version`.
/// Like `buildMessage`, this writes string contexts verbatim, serializes
/// other values as JSON, and omits a null context.
pub fn encode(
    program: &str,
    library: Option<&str>,
    context: Option<&Value>,
    complete: bool,
) -> String {
    let context = context.filter(|v| !v.is_null());
    let capacity = CONTENT.len()
        + 1
        + program.len()
        + library.map_or(0, |s| "?library=".len() + s.len())
        + context.map_or(0, |v| CONTEXT_LINE.len() + v.as_str().map_or(0, str::len))
        + if complete { END_LINE.len() } else { 0 };
    let mut text = String::with_capacity(capacity);
    text.push_str(CONTENT);
    if let Some(library) = library {
        text.push_str("?library=");
        text.extend(form_urlencoded::byte_serialize(library.as_bytes()));
    }
    text.push('\n');
    text.push_str(program);
    if let Some(context) = context {
        text.push_str(CONTEXT_LINE);
        if let Value::String(raw) = context {
            text.push_str(raw);
        } else {
            let start = text.len();
            write!(text, "{context}").expect("writing JSON to a String");
            // A field value is untrusted. Escape an inline retry marker
            // inside JSON strings so it cannot replace the program.
            if text[start..].contains("]]>openui:content?") {
                let escaped =
                    text[start..].replace("]]>openui:content?", r"]]\u003eopenui:content?");
                text.truncate(start);
                text.push_str(&escaped);
            }
        }
    }
    if complete {
        text.push_str(END_LINE);
    }
    text
}

/// Decode a complete stored text, including an interrupted response. At EOF
/// a marker counts without a final newline.
pub fn decode(text: &str) -> StoredMessage<'_> {
    if !text.contains(PREFIX) {
        return StoredMessage {
            program: Cow::Borrowed(text),
            library: None,
            library_version: None,
            context: None,
            complete: false,
            marked: false,
        };
    }
    let mut program = Body::default();
    let mut context = None;
    let mut active = Some(&mut program);
    let mut attributes = "";
    let mut marked = false;
    let mut complete = false;
    let mut start = 0;
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let line_start = offset;
        offset += line.len();
        let Some((kind, query)) = marker(strip_newline(line)) else {
            continue;
        };
        marked = true;
        if let Some(body) = active.as_deref_mut() {
            if start < line_start {
                body.append(strip_newline(&text[start..line_start]));
            }
        }
        start = offset;
        match kind {
            "content" => {
                // Regeneration replaces everything, including old context
                // and completion. Only decode the winning attributes.
                program = Body::default();
                context = None;
                active = Some(&mut program);
                attributes = query;
                complete = false;
            }
            "context" => active = Some(context.insert(Body::default())),
            // This marker interrupts, but does not change, the section.
            "end" => complete = true,
            _ => active = None,
        }
    }
    if let Some(body) = active {
        if start < text.len() {
            body.append(&text[start..]);
        }
    }
    let mut library = None;
    let mut library_version = None;
    for (key, value) in form_urlencoded::parse(attributes.as_bytes()) {
        match key.as_ref() {
            "library" => library = Some(value.into_owned()),
            "libraryVersion" => library_version = Some(value.into_owned()),
            _ => {}
        }
    }
    StoredMessage {
        program: program.finish(),
        context: context.map(|body| {
            let body = body.finish();
            serde_json::from_str(&body).unwrap_or_else(|_| Value::String(body.into_owned()))
        }),
        library,
        library_version,
        complete,
        marked,
    }
}

/// Decode an accumulated stored-message prefix while it is still growing.
/// Hold back an unterminated marker line or an inline retry header until
/// its newline arrives. Use [`decode`] at the end of the stream.
pub fn decode_partial(text: &str) -> StoredMessage<'_> {
    let last = text.rsplit_once('\n').map_or(text, |(_, last)| last);
    let start = text.len() - last.len();
    if !last.is_empty() && (PREFIX.starts_with(last) || last.starts_with(PREFIX)) {
        return decode(strip_newline(&text[..start]));
    }
    if let Some(i) = retry(last.strip_suffix('\r').unwrap_or(last)) {
        return decode(&text[..start + i]);
    }
    if let Some(i) = last.rfind("]]>") {
        if CONTENT.starts_with(&last[i..]) {
            return decode(&text[..start + i]);
        }
    }
    if let Some(prefix) = text.strip_suffix("]]").or_else(|| text.strip_suffix(']')) {
        return decode(prefix);
    }
    decode(text)
}

fn strip_newline(text: &str) -> &str {
    text.strip_suffix("\r\n")
        .or_else(|| text.strip_suffix('\n'))
        .unwrap_or(text)
}

// A regenerated response can start immediately after a broken line. No
// other marker has this exception, and `contentious` is not `content`.
fn retry(line: &str) -> Option<usize> {
    line.rmatch_indices(CONTENT).find_map(|(i, _)| {
        let rest = &line[i + CONTENT.len()..];
        (rest.is_empty() || rest.starts_with('?')).then_some(i)
    })
}

fn marker(line: &str) -> Option<(&str, &str)> {
    let line = &line[retry(line).unwrap_or(0)..];
    let marker = line.strip_prefix(PREFIX)?;
    let (kind, query) = marker.split_once('?').unwrap_or((marker, ""));
    (!kind.is_empty() && kind.bytes().all(|c| c.is_ascii_lowercase())).then_some((kind, query))
}

// A body is contiguous unless the host wrote more text after an end line.
#[derive(Default)]
struct Body<'a>(Option<Cow<'a, str>>);

impl<'a> Body<'a> {
    fn append(&mut self, text: &'a str) {
        if let Some(previous) = &mut self.0 {
            let owned = previous.to_mut();
            owned.push('\n');
            owned.push_str(text);
        } else {
            self.0 = Some(Cow::Borrowed(text));
        }
    }

    fn finish(self) -> Cow<'a, str> {
        self.0.unwrap_or(Cow::Borrowed(""))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn library_and_context_round_trip_without_normalizing_program_bytes() {
        let program = "root = Text(\"Hi ]]>openui:end\")\r\n\n";
        let context = json!([{"formState": {"note": "café"}}, false]);
        let stored = encode(program, Some("@acme/rune ui@1+2"), Some(&context), true);
        assert!(stored.starts_with("]]>openui:content?library=%40acme%2Frune+ui%401%2B2\n"));
        let message = decode(&stored);
        assert!(message.marked && message.complete);
        assert_eq!(message.program, program);
        assert_eq!(message.library.as_deref(), Some("@acme/rune ui@1+2"));
        assert_eq!(message.context.as_ref(), Some(&context));
        assert_eq!(decode(&format!("{stored}\r\n")).program, program);
        assert_eq!(decode(program).program, program);
        assert!(!decode(program).marked);
    }

    #[test]
    fn retries_discard_old_metadata_and_never_expose_private_sections() {
        let stored = "]]>openui:content?library=wrong@1\r\nold\r\n]]>openui:context\r\nsecret\n]]>openui:end\ncut off]]>openui:content?libraryVersion=2.1&x=1\r\nnew\r\n]]>openui:future\r\nhidden";
        let message = decode(stored);
        assert_eq!(message.program, "new");
        assert_eq!(message.library, None);
        assert_eq!(message.library_version.as_deref(), Some("2.1"));
        assert_eq!(message.context, None);
        assert!(!message.complete);
        let raw =
            "before ]]>openui:contentious\r\n]]>openui:context\r\nnot JSON\n]]>openui:end\nafter";
        let message = decode(raw);
        assert!(message.complete);
        assert_eq!(message.program, "before ]]>openui:contentious");
        assert_eq!(message.context, Some(json!("not JSON\nafter")));
        assert_eq!(decode("abc\n]]>openui:end\ndef").program, "abc\ndef");
    }

    #[test]
    fn partial_markers_never_enter_the_program() {
        let header = "]]>openui:content?library=demo@2";
        for end in 1..=header.len() {
            let suffix = &header[..end];
            let raw = format!("first\r\n{suffix}");
            assert_eq!(decode_partial(&raw).program, "first");
            let raw = format!("first{suffix}");
            assert_eq!(decode_partial(&raw).program, "first");
        }
        let partial = "first]]>openui:content?library=rune@1\nsecond\n]]>openui:end";
        let message = decode_partial(partial);
        assert_eq!(message.program, "second");
        assert_eq!(message.library.as_deref(), Some("rune@1"));
        assert!(!message.complete);
        assert!(decode(partial).complete);
        assert_eq!(decode("partial\n]]>open").program, "partial\n]]>open");
    }

    #[test]
    fn user_data_cannot_start_a_retry_inside_json() {
        let values = json!({"note": "before ]]>openui:content?library=other"});
        let stored = encode("root = Stack([])", None, Some(&values), true);
        let message = decode(&stored);
        assert_eq!(message.program, "root = Stack([])");
        assert_eq!(message.context, Some(values));
    }

    #[test]
    fn raw_and_falsy_context_are_not_lost() {
        let raw = encode("hi", None, Some(&json!("unfinished {")), false);
        assert_eq!(
            raw,
            "]]>openui:content\nhi\n]]>openui:context\nunfinished {"
        );
        assert_eq!(decode(&raw).context, Some(json!("unfinished {")));
        assert_eq!(
            decode("hi\n]]>openui:context\nfalse").context,
            Some(json!(false))
        );
        assert_eq!(
            encode("hi", None, Some(&Value::Null), false),
            "]]>openui:content\nhi"
        );
    }

    #[test]
    fn editing_fixtures_preserve_statement_text_and_order() {
        // The conformance runner also evaluates these against library.json.
        macro_rules! check {
            ($case:literal, $expected:literal) => {
                assert_eq!(
                    merge(
                        include_str!(concat!(
                            "../tests/fixtures/1.0/editing/",
                            $case,
                            "/input.oui"
                        )),
                        include_str!(concat!(
                            "../tests/fixtures/1.0/editing/",
                            $case,
                            "/patch.oui"
                        )),
                    ),
                    $expected,
                    $case,
                );
            };
        }
        check!(
            "001-replace-and-add",
            "root = Stack([a, b, c])\na = Text(\"A2\")\nb = Text(\"B\")\nc = Text(\"C\")"
        );
        check!(
            "002-delete-and-gc",
            "root = Stack([a])\n$x = 1\na = Text(\"A\")"
        );
        check!("003-state-delete", "root = Stack([a])\na = Text(\"A\")");
        check!(
            "005-fenced-patch",
            "root = Stack([a, b])\na = Text(\"A2\")\nb = Text(\"B\")"
        );
        check!(
            "006-no-root-statement-no-gc",
            "page = Stack([a])\na = Text(\"A\")\nx = Text(\"X2\")"
        );
    }

    #[test]
    fn editing_uses_parser_boundaries_and_lexical_references() {
        let current = "ignore = 0\n```openui\nroot = old\nold = Text('old')\na = Text('a')\nb = Text('b')\nrow = 2\nrows = []\n```";
        let patch = "root = flag\n  ? a\n  : b\nflag = @Each(rows, 'row', row.id)\na = Text(\"// ok\nold = 2\") # ignore\nb =";
        assert_eq!(
            merge(current, patch),
            "root = flag\n  ? a\n  : b\na = Text(\"// ok\nold = 2\")\nb = Text('b')\nrows = []\nflag = @Each(rows, 'row', row.id)"
        );
    }

    #[test]
    fn editing_keeps_tool_and_state_dependencies_and_terminates_cycles() {
        let current = "root = Stack([])\nq = Query('read', {n: a}, {})\nm = Mutation('save', {x: c})\n$x = d\na = b\nb = a\nc = null\nd = 1\norphan = 4";
        assert_eq!(
            merge(current, "d = 2\nd = 3"),
            "root = Stack([])\nq = Query('read', {n: a}, {})\nm = Mutation('save', {x: c})\n$x = d\na = b\nb = a\nc = null\nd = 3"
        );
        assert_eq!(
            merge(
                "root = Stack([])\na = 1\nb = 2",
                "root = null\na = null\na = 3"
            ),
            "b = 2\na = 3"
        );
    }
}
