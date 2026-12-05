use super::context::ErrorContext;

/// Applies the error template preprocessor: `{{#if flag}}...{{/if}}`
/// conditionals (with `!` negation and nesting) followed by `{{name}}`
/// substitutions. Unknown variables are left untouched so the parser can
/// still apply document-level `variables:`.
pub fn render(template: &str, context: &ErrorContext) -> String {
    let chars: Vec<char> = template.chars().collect();
    let mut processed = String::new();
    let mut i = 0;

    while i < chars.len() {
        if starts_with(&chars, i, "{{#if ") {
            if let Some((condition, body_start, body_end, next)) = find_conditional(&chars, i) {
                if context.flag(&condition) {
                    let inner: String = chars[body_start..body_end].iter().collect();
                    processed.push_str(&render(&inner, context));
                }
                i = next;
                continue;
            }
        }

        processed.push(chars[i]);
        i += 1;
    }

    substitute(&processed, context)
}

fn starts_with(chars: &[char], at: usize, needle: &str) -> bool {
    let needle: Vec<char> = needle.chars().collect();
    chars.len() >= at + needle.len() && chars[at..at + needle.len()] == needle[..]
}

/// Returns (condition, body start, body end, position after `{{/if}}`).
fn find_conditional(chars: &[char], at: usize) -> Option<(String, usize, usize, usize)> {
    let header_end = find(chars, at + 2, "}}")?;
    let condition: String = chars[at + 6..header_end].iter().collect();
    let condition = condition.trim().to_string();
    let body_start = header_end + 2;

    let mut depth = 1usize;
    let mut cursor = body_start;

    while cursor < chars.len() {
        if starts_with(chars, cursor, "{{#if ") {
            depth += 1;
            cursor += 6;
            continue;
        }

        if starts_with(chars, cursor, "{{/if}}") {
            depth -= 1;

            if depth == 0 {
                return Some((condition, body_start, cursor, cursor + 7));
            }

            cursor += 7;
            continue;
        }

        cursor += 1;
    }

    None
}

fn find(chars: &[char], from: usize, needle: &str) -> Option<usize> {
    let needle: Vec<char> = needle.chars().collect();
    let mut i = from;

    while i + needle.len() <= chars.len() {
        if chars[i..i + needle.len()] == needle[..] {
            return Some(i);
        }
        i += 1;
    }

    None
}

fn substitute(text: &str, context: &ErrorContext) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut result = String::new();
    let mut i = 0;

    while i < chars.len() {
        if i + 1 < chars.len() && chars[i] == '{' && chars[i + 1] == '{' {
            let Some(end) = find(&chars, i + 2, "}}") else {
                result.push(chars[i]);
                i += 1;
                continue;
            };

            let name: String = chars[i + 2..end].iter().collect();
            let name = name.trim();

            if !name.starts_with('#') && !name.starts_with('/') {
                if let Some(value) = context.variable(name) {
                    result.push_str(&value);
                    i = end + 2;
                    continue;
                }
            }
        }

        result.push(chars[i]);
        i += 1;
    }

    result
}
