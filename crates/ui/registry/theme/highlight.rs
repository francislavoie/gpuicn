//! A small syntax highlighter for fenced code blocks, for builds without
//! GPUI Kit's `syntect` or `tree-sitter` highlighter, such as the web, where
//! syntect's grammars would add megabytes to the download.
//!
//! It knows the common languages of chat: a word list and the comment and
//! string rules of each, plus numbers, calls, type names and JSON or YAML
//! keys. Diffs tint whole added and removed lines. Anything else is left
//! plain. [`install`] puts it behind every Markdown code block unless the
//! application already installed a highlighter.

use std::ops::Range;

use gpui_kit::component::highlighter::HighlightTheme;
use gpui_kit::{App, HighlightStyle, Rgba};

/// The colors a diff's added and removed lines are drawn with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiffColors {
    /// Text of the `+` marker and the fill behind an added line.
    pub added: Rgba,
    /// Text of the `-` marker and the fill behind a removed line.
    pub removed: Rgba,
    /// Text of a `@@` hunk header.
    pub hunk: Rgba,
}

/// Installs [`highlight`] as the code-block highlighter of every text view,
/// unless one is installed already (GPUI Kit's `syntect` or `tree-sitter`).
/// The theme calls this whenever it changes, so the colors follow it.
pub fn install(theme: std::sync::Arc<HighlightTheme>, diff: DiffColors, cx: &mut App) {
    use gpui_kit::base::TextViewDefaults;

    let defaults = TextViewDefaults::global(cx);
    if defaults.has_code_block_highlighter() && !cx.has_global::<Installed>() {
        return;
    }
    cx.set_global(Installed);
    defaults
        .with_code_block_highlighter(move |block| {
            block
                .lang()
                .map(|lang| highlight(&lang, &block.code(), &theme, diff))
                .unwrap_or_default()
        })
        .install(cx);
}

/// Marks that the installed highlighter is this one, so a theme change
/// replaces it rather than leaving the old colors.
struct Installed;

impl gpui_kit::Global for Installed {}

/// Styles for `code` in `lang`: byte ranges in order, never overlapping.
/// A language it does not know gets none.
pub fn highlight(
    lang: &str,
    code: &str,
    theme: &HighlightTheme,
    diff: DiffColors,
) -> Vec<(Range<usize>, HighlightStyle)> {
    let lang = lang.trim().to_ascii_lowercase();
    if matches!(lang.as_str(), "diff" | "patch" | "udiff") {
        return highlight_diff(code, diff);
    }
    let Some(syntax) = Syntax::of(&lang) else {
        return Vec::new();
    };
    tokens(code, &syntax)
        .into_iter()
        .filter_map(|(range, kind)| Some((range, theme.style(kind)?)))
        .collect()
}

fn highlight_diff(code: &str, colors: DiffColors) -> Vec<(Range<usize>, HighlightStyle)> {
    let fill = |color: Rgba| HighlightStyle {
        background_color: Some(color.opacity(0.14).into()),
        ..Default::default()
    };
    let text = |color: Rgba| HighlightStyle {
        color: Some(color.into()),
        ..Default::default()
    };
    let marked = |color: Rgba| HighlightStyle {
        color: Some(color.into()),
        background_color: Some(color.opacity(0.14).into()),
        ..Default::default()
    };
    let mut styles = Vec::new();
    let mut start = 0;
    for line in code.split_inclusive('\n') {
        let end = start + line.trim_end_matches(['\n', '\r']).len();
        let file_header = line.starts_with("+++") || line.starts_with("---");
        if line.starts_with("@@") {
            styles.push((start..end, text(colors.hunk)));
        } else if !file_header && (line.starts_with('+') || line.starts_with('-')) {
            let color = if line.starts_with('+') {
                colors.added
            } else {
                colors.removed
            };
            styles.push((start..start + 1, marked(color)));
            if end > start + 1 {
                styles.push((start + 1..end, fill(color)));
            }
        }
        start += line.len();
    }
    styles
}

/// How a language writes comments, strings and words.
struct Syntax {
    keywords: &'static [&'static str],
    /// Words drawn as constants: `true`, `null`, `None`.
    constants: &'static [&'static str],
    line_comments: &'static [&'static str],
    block_comment: Option<(&'static str, &'static str)>,
    quotes: &'static [u8],
    /// Keywords match in any case (SQL).
    any_case: bool,
    /// A capitalized word is a type name.
    capitalized_types: bool,
    /// A word or string before `:` is a key (JSON, YAML, TOML's `=`).
    keys: Option<u8>,
    /// `<tag attr="…">` markup (HTML, XML).
    markup: bool,
}

const C_LIKE: &[&str] = &[
    "auto",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "extern",
    "final",
    "finally",
    "for",
    "goto",
    "if",
    "import",
    "inline",
    "interface",
    "namespace",
    "new",
    "operator",
    "override",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "sizeof",
    "static",
    "struct",
    "switch",
    "template",
    "this",
    "throw",
    "throws",
    "try",
    "typedef",
    "typename",
    "union",
    "using",
    "virtual",
    "void",
    "volatile",
    "while",
    "abstract",
    "extends",
    "implements",
    "instanceof",
    "super",
    "synchronized",
    "var",
    "val",
    "fun",
    "object",
    "when",
    "is",
    "in",
    "as",
    "out",
    "internal",
    "data",
    "sealed",
    "companion",
    "func",
    "let",
    "guard",
    "defer",
    "protocol",
    "extension",
    "init",
    "self",
    "async",
    "await",
    "yield",
    "lock",
    "readonly",
    "ref",
    "sealed",
    "base",
    "event",
    "foreach",
    "get",
    "set",
    "int",
    "long",
    "short",
    "char",
    "float",
    "double",
    "bool",
    "boolean",
    "byte",
    "unsigned",
    "signed",
    "string",
];
const C_CONSTANTS: &[&str] = &[
    "true",
    "false",
    "null",
    "nil",
    "nullptr",
    "NULL",
    "undefined",
];

const RUST: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref",
    "return", "self", "Self", "static", "struct", "super", "trait", "type", "unsafe", "use",
    "where", "while", "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64",
    "i128", "isize", "f32", "f64", "bool", "char", "str",
];
const RUST_CONSTANTS: &[&str] = &["true", "false", "None", "Some", "Ok", "Err"];

const SCRIPT: &[&str] = &[
    "async",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "export",
    "extends",
    "finally",
    "for",
    "from",
    "function",
    "if",
    "import",
    "in",
    "instanceof",
    "let",
    "new",
    "of",
    "return",
    "static",
    "super",
    "switch",
    "this",
    "throw",
    "try",
    "typeof",
    "var",
    "void",
    "while",
    "with",
    "yield",
    "as",
    "type",
    "interface",
    "enum",
    "implements",
    "declare",
    "readonly",
    "private",
    "public",
    "protected",
    "abstract",
    "namespace",
    "keyof",
    "satisfies",
    "string",
    "number",
    "boolean",
    "any",
    "unknown",
    "never",
];
const SCRIPT_CONSTANTS: &[&str] = &["true", "false", "null", "undefined", "NaN", "Infinity"];

const GO: &[&str] = &[
    "break",
    "case",
    "chan",
    "const",
    "continue",
    "default",
    "defer",
    "else",
    "fallthrough",
    "for",
    "func",
    "go",
    "goto",
    "if",
    "import",
    "interface",
    "map",
    "package",
    "range",
    "return",
    "select",
    "struct",
    "switch",
    "type",
    "var",
    "string",
    "int",
    "int64",
    "int32",
    "uint",
    "uint64",
    "byte",
    "rune",
    "bool",
    "error",
    "float64",
    "any",
];
const GO_CONSTANTS: &[&str] = &["true", "false", "nil", "iota"];

const PYTHON: &[&str] = &[
    "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif",
    "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda",
    "match", "case", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while", "with",
    "yield", "self",
];
const PYTHON_CONSTANTS: &[&str] = &["True", "False", "None"];

const RUBY: &[&str] = &[
    "alias",
    "and",
    "begin",
    "break",
    "case",
    "class",
    "def",
    "defined?",
    "do",
    "else",
    "elsif",
    "end",
    "ensure",
    "for",
    "if",
    "in",
    "module",
    "next",
    "not",
    "or",
    "redo",
    "rescue",
    "retry",
    "return",
    "self",
    "super",
    "then",
    "unless",
    "until",
    "when",
    "while",
    "yield",
    "require",
    "attr_accessor",
    "attr_reader",
    "puts",
];
const RUBY_CONSTANTS: &[&str] = &["true", "false", "nil"];

const SHELL: &[&str] = &[
    "if", "then", "else", "elif", "fi", "case", "esac", "for", "while", "until", "do", "done",
    "in", "function", "return", "local", "export", "readonly", "set", "unset", "source", "echo",
    "exit", "cd", "sudo", "shift", "trap", "eval", "exec",
];

const SQL: &[&str] = &[
    "select",
    "from",
    "where",
    "and",
    "or",
    "not",
    "insert",
    "into",
    "values",
    "update",
    "set",
    "delete",
    "create",
    "table",
    "drop",
    "alter",
    "add",
    "index",
    "on",
    "join",
    "left",
    "right",
    "inner",
    "outer",
    "full",
    "cross",
    "group",
    "by",
    "order",
    "having",
    "limit",
    "offset",
    "as",
    "distinct",
    "union",
    "all",
    "case",
    "when",
    "then",
    "else",
    "end",
    "in",
    "is",
    "like",
    "between",
    "exists",
    "primary",
    "key",
    "foreign",
    "references",
    "default",
    "unique",
    "constraint",
    "view",
    "with",
    "returning",
    "asc",
    "desc",
    "begin",
    "commit",
    "rollback",
    "grant",
    "count",
    "sum",
    "avg",
    "min",
    "max",
    "int",
    "integer",
    "text",
    "varchar",
    "boolean",
    "timestamp",
    "bigint",
    "serial",
];
const SQL_CONSTANTS: &[&str] = &["null", "true", "false"];

const LITERALS: &[&str] = &["true", "false", "null", "yes", "no", "on", "off", "~"];

impl Syntax {
    const PLAIN: Self = Self {
        keywords: &[],
        constants: &[],
        line_comments: &[],
        block_comment: None,
        quotes: b"\"'",
        any_case: false,
        capitalized_types: false,
        keys: None,
        markup: false,
    };

    fn c_like(keywords: &'static [&'static str], constants: &'static [&'static str]) -> Self {
        Self {
            keywords,
            constants,
            line_comments: &["//"],
            block_comment: Some(("/*", "*/")),
            capitalized_types: true,
            ..Self::PLAIN
        }
    }

    fn hashed(keywords: &'static [&'static str], constants: &'static [&'static str]) -> Self {
        Self {
            keywords,
            constants,
            line_comments: &["#"],
            ..Self::PLAIN
        }
    }

    /// The rules for a fence's language name, or `None` for one it does not know.
    fn of(lang: &str) -> Option<Self> {
        Some(match lang {
            "rust" | "rs" => Self::c_like(RUST, RUST_CONSTANTS),
            "js" | "javascript" | "jsx" | "mjs" | "cjs" | "ts" | "typescript" | "tsx" => Self {
                quotes: b"\"'`",
                ..Self::c_like(SCRIPT, SCRIPT_CONSTANTS)
            },
            "go" | "golang" => Self {
                quotes: b"\"'`",
                ..Self::c_like(GO, GO_CONSTANTS)
            },
            "c" | "h" | "cpp" | "c++" | "cc" | "hpp" | "cs" | "csharp" | "c#" | "java"
            | "kotlin" | "kt" | "swift" | "scala" | "dart" | "php" | "objc" | "objective-c"
            | "groovy" => Self::c_like(C_LIKE, C_CONSTANTS),
            "python" | "py" | "python3" => Self {
                capitalized_types: true,
                ..Self::hashed(PYTHON, PYTHON_CONSTANTS)
            },
            "ruby" | "rb" => Self {
                capitalized_types: true,
                ..Self::hashed(RUBY, RUBY_CONSTANTS)
            },
            "sh" | "bash" | "shell" | "zsh" | "console" | "shellsession" | "fish"
            | "dockerfile" | "docker" | "makefile" | "make" => Self::hashed(SHELL, &[]),
            "powershell" | "ps1" | "r" | "perl" | "pl" | "elixir" | "ex" => {
                Self::hashed(&[], LITERALS)
            }
            "yaml" | "yml" => Self {
                keys: Some(b':'),
                ..Self::hashed(&[], LITERALS)
            },
            "toml" | "ini" | "cfg" | "conf" | "properties" | "env" => Self {
                keys: Some(b'='),
                line_comments: &["#", ";"],
                ..Self::hashed(&[], LITERALS)
            },
            "json" | "jsonc" | "json5" => Self {
                keys: Some(b':'),
                ..Self::c_like(&[], C_CONSTANTS)
            },
            "sql" | "mysql" | "postgresql" | "postgres" | "sqlite" | "plsql" => Self {
                line_comments: &["--"],
                block_comment: Some(("/*", "*/")),
                any_case: true,
                keywords: SQL,
                constants: SQL_CONSTANTS,
                ..Self::PLAIN
            },
            "css" | "scss" | "less" => Self {
                block_comment: Some(("/*", "*/")),
                keys: Some(b':'),
                ..Self::PLAIN
            },
            "html" | "xml" | "svg" | "vue" | "svelte" | "xhtml" | "plist" => Self {
                block_comment: Some(("<!--", "-->")),
                markup: true,
                ..Self::PLAIN
            },
            _ => return None,
        })
    }

    fn is_keyword(&self, word: &str) -> bool {
        if self.any_case {
            self.keywords.iter().any(|k| k.eq_ignore_ascii_case(word))
        } else {
            self.keywords.contains(&word)
        }
    }

    fn is_constant(&self, word: &str) -> bool {
        if self.any_case {
            self.constants.iter().any(|k| k.eq_ignore_ascii_case(word))
        } else {
            self.constants.contains(&word)
        }
    }
}

fn is_word_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// The next byte after `at` that is not a space or tab.
fn next_significant(bytes: &[u8], at: usize) -> Option<u8> {
    bytes[at..]
        .iter()
        .copied()
        .find(|byte| *byte != b' ' && *byte != b'\t')
}

/// Whether only spaces sit between the line's start and `at`.
fn starts_line(bytes: &[u8], at: usize) -> bool {
    bytes[..at]
        .iter()
        .rev()
        .take_while(|byte| **byte != b'\n')
        .all(|byte| *byte == b' ' || *byte == b'\t' || *byte == b'-')
}

/// The highlight names of `code`'s tokens, in order.
fn tokens(code: &str, syntax: &Syntax) -> Vec<(Range<usize>, &'static str)> {
    let bytes = code.as_bytes();
    let mut out: Vec<(Range<usize>, &'static str)> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let rest = &code[i..];
        // Comments.
        if let Some((open, close)) = syntax.block_comment
            && rest.starts_with(open)
        {
            let end = rest[open.len()..]
                .find(close)
                .map_or(bytes.len(), |at| i + open.len() + at + close.len());
            out.push((i..end, "comment"));
            i = end;
            continue;
        }
        if syntax.line_comments.iter().any(|open| {
            rest.starts_with(open)
                // `#` starts a comment only at a word break in shells (`a#b`, `$#`).
                && (*open != "#" || i == 0 || !is_word(bytes[i - 1]) && bytes[i - 1] != b'$')
        }) {
            let end = rest.find('\n').map_or(bytes.len(), |at| i + at);
            out.push((i..end, "comment"));
            i = end;
            continue;
        }
        let byte = bytes[i];
        // Markup tags: the name as a tag, attribute names, quoted values.
        if syntax.markup && byte == b'<' {
            let mut j = i + 1;
            if j < bytes.len() && (bytes[j] == b'/' || bytes[j] == b'?' || bytes[j] == b'!') {
                j += 1;
            }
            let name_start = j;
            while j < bytes.len() && (is_word(bytes[j]) || bytes[j] == b'-' || bytes[j] == b':') {
                j += 1;
            }
            if j > name_start {
                out.push((name_start..j, "tag"));
                while j < bytes.len() && bytes[j] != b'>' {
                    if bytes[j] == b'"' || bytes[j] == b'\'' {
                        let end = string_end(bytes, j, bytes[j]);
                        out.push((j..end, "string"));
                        j = end;
                    } else if is_word_start(bytes[j]) {
                        let start = j;
                        while j < bytes.len()
                            && (is_word(bytes[j]) || bytes[j] == b'-' || bytes[j] == b':')
                        {
                            j += 1;
                        }
                        out.push((start..j, "attribute"));
                    } else {
                        j += 1;
                    }
                }
                i = j;
                continue;
            }
        }
        if syntax.markup {
            i += rest.chars().next().map_or(1, char::len_utf8);
            continue;
        }
        // Strings, or keys when a `:` or `=` follows.
        if syntax.quotes.contains(&byte) && !(byte == b'\'' && i > 0 && is_word(bytes[i - 1])) {
            let end = string_end(bytes, i, byte);
            // In Rust `'a` is a lifetime; only `'x'` and `'\n'` are characters.
            let lifetime = byte == b'\''
                && syntax.keywords == RUST
                && end - i > 4
                && bytes.get(i + 1) != Some(&b'\\');
            if lifetime {
                i += 1;
                continue;
            }
            let is_key = syntax
                .keys
                .is_some_and(|sep| next_significant(bytes, end) == Some(sep));
            out.push((i..end, if is_key { "property" } else { "string" }));
            i = end;
            continue;
        }
        // Numbers.
        if byte.is_ascii_digit() && (i == 0 || !is_word(bytes[i - 1])) {
            let mut j = i + 1;
            while j < bytes.len()
                && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_' || bytes[j] == b'.')
            {
                // `1..10` is a range, not one number.
                if bytes[j] == b'.' && bytes.get(j + 1) == Some(&b'.') {
                    break;
                }
                j += 1;
            }
            out.push((i..j, "number"));
            i = j;
            continue;
        }
        // Words.
        if is_word_start(byte) {
            let mut j = i + 1;
            while j < bytes.len() && is_word(bytes[j]) {
                j += 1;
            }
            let word = &code[i..j];
            let next = next_significant(bytes, j);
            let kind = if let Some(sep) = syntax.keys
                && next == Some(sep)
                && (sep != b':' || starts_line(bytes, i) || syntax.block_comment.is_some())
            {
                Some("property")
            } else if syntax.is_constant(word) {
                Some("boolean")
            } else if syntax.is_keyword(word) {
                Some("keyword")
            } else if next == Some(b'(') || (next == Some(b'!') && syntax.keywords == RUST) {
                Some("function")
            } else if syntax.capitalized_types
                && word.as_bytes()[0].is_ascii_uppercase()
                && word.bytes().any(|b| b.is_ascii_lowercase())
            {
                Some("type")
            } else {
                None
            };
            if let Some(kind) = kind {
                out.push((i..j, kind));
            }
            i = j;
            continue;
        }
        i += rest.chars().next().map_or(1, char::len_utf8);
    }
    out
}

/// The end of the string that opens with `quote` at `start`, after its
/// closing quote; a string left open ends with its line, or for a backtick
/// with the code.
fn string_end(bytes: &[u8], start: usize, quote: u8) -> usize {
    let mut j = start + 1;
    while j < bytes.len() {
        match bytes[j] {
            b'\\' => j += 2,
            b'\n' if quote != b'`' => return j,
            byte if byte == quote => return j + 1,
            _ => j += 1,
        }
    }
    bytes.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(lang: &str, code: &str) -> Vec<(&'static str, String)> {
        let syntax = Syntax::of(lang).expect("a known language");
        tokens(code, &syntax)
            .into_iter()
            .map(|(range, kind)| (kind, code[range].to_owned()))
            .collect()
    }

    fn has(tokens: &[(&'static str, String)], kind: &str, text: &str) -> bool {
        tokens.iter().any(|(k, t)| *k == kind && t == text)
    }

    #[test]
    fn rust_words_strings_and_comments() {
        let t = kinds(
            "rust",
            "// hi\nfn main() { let x: Vec<u8> = vec![1, 2]; \"s\" }",
        );
        assert!(has(&t, "comment", "// hi"));
        assert!(has(&t, "keyword", "fn"));
        assert!(has(&t, "function", "main"));
        assert!(has(&t, "keyword", "let"));
        assert!(has(&t, "type", "Vec"));
        assert!(has(&t, "function", "vec"));
        assert!(has(&t, "number", "1"));
        assert!(has(&t, "string", "\"s\""));
        // A lifetime is not a string.
        let t = kinds("rust", "fn f<'a>(x: &'a str) {}");
        assert!(!t.iter().any(|(k, _)| *k == "string"));
    }

    #[test]
    fn javascript_template_strings_and_constants() {
        let t = kinds(
            "ts",
            "const a = `x ${y}`; if (a === null) return undefined;",
        );
        assert!(has(&t, "keyword", "const"));
        assert!(has(&t, "string", "`x ${y}`"));
        assert!(has(&t, "boolean", "null"));
        assert!(has(&t, "boolean", "undefined"));
    }

    #[test]
    fn python_and_shell_comments() {
        let t = kinds("python", "def f(x):  # note\n    return None");
        assert!(has(&t, "keyword", "def"));
        assert!(has(&t, "function", "f"));
        assert!(has(&t, "comment", "# note"));
        assert!(has(&t, "boolean", "None"));
        let t = kinds("bash", "echo $# a#b # real");
        assert!(has(&t, "comment", "# real"));
        assert_eq!(t.iter().filter(|(k, _)| *k == "comment").count(), 1);
    }

    #[test]
    fn json_and_yaml_keys() {
        let t = kinds("json", r#"{"name": "matty", "ok": true, "n": 2}"#);
        assert!(has(&t, "property", "\"name\""));
        assert!(has(&t, "string", "\"matty\""));
        assert!(has(&t, "boolean", "true"));
        let t = kinds("yaml", "name: matty\n- port: 8065\n# c");
        assert!(has(&t, "property", "name"));
        assert!(has(&t, "property", "port"));
        assert!(has(&t, "number", "8065"));
        assert!(has(&t, "comment", "# c"));
    }

    #[test]
    fn sql_keywords_match_any_case() {
        let t = kinds("sql", "SELECT id FROM posts -- all\nwhere x = 'a'");
        assert!(has(&t, "keyword", "SELECT"));
        assert!(has(&t, "keyword", "where"));
        assert!(has(&t, "comment", "-- all"));
        assert!(has(&t, "string", "'a'"));
    }

    #[test]
    fn html_tags_and_attributes() {
        let t = kinds("html", "<!-- c --><a href=\"/x\">Hi</a>");
        assert!(has(&t, "comment", "<!-- c -->"));
        assert!(has(&t, "tag", "a"));
        assert!(has(&t, "attribute", "href"));
        assert!(has(&t, "string", "\"/x\""));
        assert!(!has(&t, "tag", "Hi"));
    }

    #[test]
    fn ranges_are_ordered_and_inside_the_code() {
        for (lang, code) in [
            ("rust", "let s = \"unterminated\nfn x() {}"),
            ("js", "`open"),
            ("c", "/* open"),
            ("python", "x = 'é' + \"ü\" # ünïcode"),
        ] {
            let syntax = Syntax::of(lang).unwrap();
            let mut last = 0;
            for (range, _) in tokens(code, &syntax) {
                assert!(
                    range.start >= last && range.end <= code.len(),
                    "{lang}: {range:?}"
                );
                assert!(code.is_char_boundary(range.start) && code.is_char_boundary(range.end));
                last = range.end;
            }
        }
    }

    #[test]
    fn diffs_tint_added_and_removed_lines() {
        let colors = DiffColors {
            added: Rgba {
                r: 0.,
                g: 1.,
                b: 0.,
                a: 1.,
            },
            removed: Rgba {
                r: 1.,
                g: 0.,
                b: 0.,
                a: 1.,
            },
            hunk: Rgba {
                r: 0.,
                g: 0.,
                b: 1.,
                a: 1.,
            },
        };
        let code = "--- a/x\n+++ b/x\n@@ -1 +1 @@\n-old\n+new\n same\n";
        let styles = highlight_diff(code, colors);
        let text = |range: &Range<usize>| &code[range.clone()];
        let spans: Vec<&str> = styles.iter().map(|(range, _)| text(range)).collect();
        assert_eq!(spans, ["@@ -1 +1 @@", "-", "old", "+", "new"]);
        assert_eq!(styles[3].1.color, Some(colors.added.into()));
        assert!(styles[4].1.background_color.is_some());
        let theme = HighlightTheme::default_light();
        assert_eq!(highlight("Diff", code, &theme, colors), styles);
        assert!(highlight("klingon", code, &theme, colors).is_empty());
    }
}
