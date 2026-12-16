//! Source preparation (spec section 1.2): fence extraction, comment
//! stripping, then trimming.

use std::borrow::Cow;

use crate::js;

/// The program text a response holds, ready for lexing.
pub(crate) fn prepare(raw: &str) -> String {
    let program = extract_fences(raw);
    let stripped = strip_comments(&program);
    js::trim(&stripped).to_owned()
}

/// Takes the program out of markdown code fences (spec 1.1, section
/// 1.2), matching `stripFences` in `@openuidev/lang-core`.
///
/// A fence line starts with three backticks and an optional tag; the
/// next fence line closes the block. Code may follow the tag on the
/// opener, a backtick pair on one line is inline code, and `openui-js`
/// blocks are skipped. When no block starts a statement but the text
/// outside the blocks does, that text is the program.
fn extract_fences(text: &str) -> Cow<'_, str> {
    if !text.contains("```") {
        return Cow::Borrowed(text);
    }
    let mut blocks: Vec<Vec<&str>> = Vec::new();
    let mut outside: Vec<&str> = Vec::new();
    let mut body: Option<Vec<&str>> = None;
    let mut script = false;
    let mut scan = CodeScan::default();
    for line in text.split('\n') {
        let fence = if scan.open { None } else { fence_line(line) };
        let Some(Fence { tag, rest, opener }) = fence else {
            if script {
                continue;
            }
            let in_block = body.is_some();
            body.as_mut().unwrap_or(&mut outside).push(line);
            // Prose is scanned only on statement lines, so a quote in
            // prose like `5"` cannot hide a fence.
            if scan.open
                || scan.depth > 0
                || in_block
                || starts_statement(line)
            {
                scan.line(line);
            }
            continue;
        };
        // A fence line ends any statement.
        scan.depth = 0;
        if let Some(lines) = body.take() {
            if !script {
                blocks.push(lines);
            }
            script = false;
            continue;
        }
        if rest.contains("```") {
            continue;
        }
        script = tag.eq_ignore_ascii_case("openui-js");
        // Code may follow the tag on the opener line. In
        // ```` ```root = … ```` the "tag" is the statement name.
        let code = if starts_statement(rest) {
            Some(rest)
        } else if !tag.is_empty()
            && rest.starts_with('=')
            && !rest.starts_with("==")
        {
            Some(opener)
        } else {
            None
        };
        body = Some(code.into_iter().collect());
    }
    // An unterminated block runs to the end (streaming).
    if let Some(lines) = body
        && !script
    {
        blocks.push(lines);
    }
    let blocks: Vec<String> =
        blocks.into_iter().map(|b| b.join("\n")).collect();
    let use_outside = !blocks.iter().any(|b| starts_program(b))
        && (outside.iter().any(|l| starts_statement(l))
            || blocks.iter().all(|b| b.trim().is_empty()));
    Cow::Owned(if use_outside {
        outside.join("\n")
    } else {
        blocks.join("\n")
    })
}

/// String and bracket state carried across code lines.
#[derive(Default)]
struct CodeScan {
    open: bool,
    depth: usize,
}

impl CodeScan {
    fn line(&mut self, line: &str) {
        let mut bytes = line.bytes();
        while let Some(b) = bytes.next() {
            if self.open {
                match b {
                    b'\\' => {
                        bytes.next();
                    }
                    b'"' => self.open = false,
                    _ => {}
                }
            } else {
                match b {
                    b'"' => self.open = true,
                    b'(' | b'[' | b'{' => self.depth += 1,
                    b')' | b']' | b'}' => {
                        self.depth = self.depth.saturating_sub(1)
                    }
                    _ => {}
                }
            }
        }
    }
}

/// A fence line: optional spaces, three backticks, an optional
/// `[\w.+-]` tag, then the rest of the line.
struct Fence<'a> {
    tag: &'a str,
    rest: &'a str,
    /// The tag through the end of `rest`.
    opener: &'a str,
}

fn fence_line(line: &str) -> Option<Fence<'_>> {
    let after =
        line.trim_start_matches([' ', '\t']).strip_prefix("```")?;
    let after = after.trim_start_matches([' ', '\t']);
    let after = after.strip_suffix('\r').unwrap_or(after);
    let after = after.trim_end_matches([' ', '\t']);
    let tag_len = after
        .find(|c: char| {
            !(c.is_ascii_alphanumeric()
                || matches!(c, '_' | '.' | '+' | '-'))
        })
        .unwrap_or(after.len());
    let (tag, rest) = after.split_at(tag_len);
    Some(Fence {
        tag,
        rest: rest.trim_start_matches([' ', '\t']),
        opener: after,
    })
}

/// Text that starts a statement: `name =` or `$name =`, not `==`.
fn starts_statement(text: &str) -> bool {
    let text = text.trim_start();
    let text = text.strip_prefix('$').unwrap_or(text);
    let mut chars = text.char_indices();
    match chars.next() {
        Some((_, c)) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    let end = chars
        .find(|&(_, c)| !(c.is_ascii_alphanumeric() || c == '_'))
        .map_or(text.len(), |(i, _)| i);
    let rest = text[end..].trim_start();
    rest.starts_with('=') && !rest.starts_with("==")
}

/// Whether a block's first code line, after blank and comment lines,
/// starts a statement.
fn starts_program(block: &str) -> bool {
    block
        .split('\n')
        .find(|line| {
            let line = line.trim_start();
            !(line.is_empty()
                || line.starts_with("//")
                || line.starts_with('#'))
        })
        .is_some_and(starts_statement)
}

/// Removes `//` and `#` comments that start outside strings. Strings
/// of either quote may span lines and shield comment markers.
fn strip_comments(text: &str) -> Cow<'_, str> {
    #[derive(Clone, Copy)]
    enum State {
        Code,
        String(u8),
        Escape(u8),
        Comment,
    }

    let bytes = text.as_bytes();
    let mut out = String::new();
    let mut copied = 0;
    let mut stripped = false;
    let mut state = State::Code;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        state = match state {
            State::Code => match b {
                b'"' | b'\'' => State::String(b),
                b'#' => {
                    out.push_str(&text[copied..i]);
                    stripped = true;
                    State::Comment
                }
                b'/' if bytes.get(i + 1) == Some(&b'/') => {
                    out.push_str(&text[copied..i]);
                    stripped = true;
                    State::Comment
                }
                _ => State::Code,
            },
            State::String(quote) => match b {
                b'\\' => State::Escape(quote),
                _ if b == quote => State::Code,
                _ => State::String(quote),
            },
            State::Escape(quote) => State::String(quote),
            State::Comment => {
                if b == b'\n' {
                    copied = i;
                    State::Code
                } else {
                    State::Comment
                }
            }
        };
        i += 1;
    }
    if !stripped {
        return Cow::Borrowed(text);
    }
    if !matches!(state, State::Comment) {
        out.push_str(&text[copied..]);
    }
    Cow::Owned(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unfenced_text_is_the_program() {
        assert_eq!(prepare("  a = 1\n"), "a = 1");
    }

    #[test]
    fn fences_join_and_prose_quotes_do_not_shield() {
        let raw = "Don't \"worry:\n```openui\na = \"x ``` \
                   y\"\n```\nmore\n```\nb = 2";
        assert_eq!(prepare(raw), "a = \"x ``` y\"\nb = 2");
    }

    #[test]
    fn a_fence_line_inside_a_string_is_part_of_the_string() {
        let raw = "```openui\na = \"one\n```\ntwo\"\n```\nprose";
        assert_eq!(prepare(raw), "a = \"one\n```\ntwo\"");
    }

    #[test]
    fn inline_pairs_opener_code_and_scripts() {
        assert_eq!(
            prepare(
                "Use ```openui``` like:\n```openui root = Stack([a])\na = 1\n```"
            ),
            "root = Stack([a])\na = 1"
        );
        assert_eq!(
            prepare("```root = Stack([])\n```"),
            "root = Stack([])"
        );
        assert_eq!(
            prepare(
                "```openui\nroot = Stack([])\n```\n```openui-js\nlet x = 1\n```"
            ),
            "root = Stack([])"
        );
    }

    #[test]
    fn an_unfenced_program_beats_helper_blocks_and_stray_closers() {
        assert_eq!(
            prepare("root = Stack([])\n```"),
            "root = Stack([])"
        );
        assert_eq!(
            prepare("root = Stack([])\n```js\nconst x = 1\n```"),
            "root = Stack([])"
        );
        // A block whose first code line, after comments, starts a statement wins.
        assert_eq!(
            prepare(
                "x = 1 is prose here\n```\n// note\nroot = Stack([])\n```"
            ),
            "root = Stack([])"
        );
    }

    #[test]
    fn a_fence_opens_only_at_line_start() {
        assert_eq!(
            prepare("say ```x``` and\na = 1"),
            "say ```x``` and\na = 1"
        );
    }

    #[test]
    fn single_quotes_do_not_shield_a_fence_line() {
        assert_eq!(prepare("```\na = 'x\n```\ny'\n"), "a = 'x");
    }

    #[test]
    fn comments_are_stripped_outside_strings() {
        let raw = "a = 1 // one\n# note\nb = \"// kept\n# kept\" # \
                   gone\nc = 'it''s' // x";
        assert_eq!(
            prepare(raw),
            "a = 1 \n\nb = \"// kept\n# kept\" \nc = 'it''s'"
        );
    }

    #[test]
    fn an_open_fence_without_content_yields_only_prose() {
        assert_eq!(prepare("Here:\n```open"), "Here:");
    }
}
