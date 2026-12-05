mod context;
mod fallback;
mod template;

use std::path::{Path, PathBuf};

use crate::core::client_error::{ClientError, ErrorCategory, ErrorId};
use crate::core::config::expand_path;
use crate::core::document::Document;
use crate::core::parser::get_parser;
use crate::core::settings::{Settings, Value};

use context::ErrorContext;
pub use fallback::{Fallback, FallbackAction, fallbacks, normalize};

pub const STANDARD_TEMPLATE: &str = include_str!("standard_ce.tmkup");

const BUILTIN_ACTIONS: &str = "[Reload](tbrowser-action:retry) · [Open URL](tbrowser-action:open) · [Back](tbrowser-action:back)";

fn fallback_verb(action: FallbackAction) -> &'static str {
    match action {
        FallbackAction::RetryTcp => "tcp_fallback",
        FallbackAction::RetryTls => "tls_fallback",
        FallbackAction::ForceV1 => "v1",
        FallbackAction::TrustKey => "trust_key",
        FallbackAction::SwitchScheme => "switch_scheme",
    }
}

fn action_links(fallbacks: &[Fallback]) -> String {
    let mut text = BUILTIN_ACTIONS.to_string();

    for fallback in fallbacks {
        text.push_str(" · [");
        text.push_str(fallback.label);
        text.push_str("](tbrowser-action:");
        text.push_str(fallback_verb(fallback.action));
        text.push(')');
    }

    text
}

/// Writes the built-in standard error template next to the settings file when
/// it does not exist yet, and ensures the custom template directory exists.
pub fn ensure_templates() {
    if let Some(path) = Settings::standard_client_error_template_path() {
        if !path.exists() {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&path, STANDARD_TEMPLATE);
        }
    }

    if let Some(dir) = Settings::client_error_templates_dir() {
        let _ = std::fs::create_dir_all(dir);
    }
}

pub async fn build_error_page(url: &str, error: &ClientError, settings: &Settings) -> Document {
    let offers = fallbacks(error, settings);
    let text = template::render(
        &load_template(settings, error.id),
        &make_context(url, error, settings, &offers),
    );

    let parser = get_parser("text/tmkup");
    let mut doc = parser.parse(&text, "text/tmkup").await;

    if doc.title.is_empty() {
        doc.title = format!("{} — {}", error.id.code(), error.id.title());
    }

    doc
}

fn make_context(
    url: &str,
    error: &ClientError,
    settings: &Settings,
    offers: &[Fallback],
) -> ErrorContext {
    let mut context = ErrorContext {
        code: error.id.code(),
        title: error.id.title().to_string(),
        url: if error.url.is_empty() {
            url.to_string()
        } else {
            error.url.clone()
        },
        error: error.message.clone(),
        transport: error.transport,
        version: error.version,
        actions: action_links(offers),
        flags: Default::default(),
    };

    context.flags.insert("has_url", !context.url.is_empty());
    context.flags.insert("has_error", !context.error.is_empty());

    if let Some(transport) = error.transport {
        let flag = match transport {
            crate::network::base::Transport::Tcp => "tcp",
            crate::network::base::Transport::Tls => "tls",
            crate::network::base::Transport::Ssh => "ssh",
        };
        context.flags.insert(flag, true);
    }

    if let Some(version) = error.version {
        let flag = match version {
            crate::network::base::ProtocolVersion::V1 => "v1",
            crate::network::base::ProtocolVersion::V2 => "v2",
        };
        context.flags.insert(flag, true);
    }

    context.flags.insert(
        "allow_tcp",
        setting_bool(settings, "network.connection.allow_unencrypted_tcp"),
    );
    context.flags.insert(
        "ssh_to_tls",
        setting_bool(settings, "network.connection.ssh_to_tls"),
    );
    context.flags.insert(
        "allow_v1",
        setting_bool(settings, "network.allow_protocols_v1"),
    );

    if let Some(key) = &error.ssh_key {
        context.flags.insert("has_ssh_key", true);
        context
            .flags
            .insert("ssh_key_changed", key.changed_line.is_some());
        context
            .flags
            .insert("ssh_key_unknown", key.changed_line.is_none());
    }

    context
}

fn setting_bool(settings: &Settings, key: &str) -> bool {
    matches!(settings.get(key), Some(Value::Bool(true)))
}

fn mode_index(settings: &Settings, key: &str) -> usize {
    match settings.get(key) {
        Some(Value::EnumIndex(index)) => *index,
        _ => 0,
    }
}

fn template_source(settings: &Settings, key: &str) -> String {
    match settings.get(key) {
        Some(Value::Str(value)) => value.trim().to_string(),
        _ => String::new(),
    }
}

/// Loads the template text for an error page, falling back to the standard
/// template (and then to the built-in copy) when a configured file is unusable.
pub fn load_template(settings: &Settings, id: ErrorId) -> String {
    let category = settings_node(id.category);
    let mode_key = format!("client_errors.{category}.{}.mode", id.key());
    let source_key = format!("client_errors.{category}.{}.template_source", id.key());

    match mode_index(settings, &mode_key) {
        1 | 2 => {
            let source = template_source(settings, &source_key);
            if let Some(path) = configured_path(mode_index(settings, &mode_key), &source) {
                if let Ok(text) = std::fs::read_to_string(path) {
                    return text;
                }
            }
            load_standard(settings)
        }
        _ => load_standard(settings),
    }
}

fn load_standard(settings: &Settings) -> String {
    let mode = mode_index(settings, "client_errors.standard.mode");

    if mode == 0 {
        if let Some(path) = Settings::standard_client_error_template_path() {
            if let Ok(text) = std::fs::read_to_string(path) {
                return text;
            }
        }
        return STANDARD_TEMPLATE.to_string();
    }

    let source = template_source(settings, "client_errors.standard.template_source");
    if let Some(path) = configured_path(mode, &source) {
        if let Ok(text) = std::fs::read_to_string(path) {
            return text;
        }
    }

    STANDARD_TEMPLATE.to_string()
}

fn configured_path(mode: usize, source: &str) -> Option<PathBuf> {
    if source.is_empty() {
        return None;
    }

    if mode == 2 {
        return Some(expand_path(source));
    }

    let name = Path::new(source).file_name()?;
    if name != Path::new(source) {
        return None;
    }

    Some(Settings::client_error_templates_dir()?.join(name))
}

fn settings_node(category: ErrorCategory) -> &'static str {
    match category {
        ErrorCategory::Net => "network",
        ErrorCategory::Trn => "transport",
        ErrorCategory::Ssh => "ssh",
        ErrorCategory::Utnp => "utnp",
        ErrorCategory::Url => "addressing",
        ErrorCategory::Proto => "protocols",
        ErrorCategory::Sec => "security",
        ErrorCategory::Terr => "terr",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::client_error::{self, ErrorCategory};

    fn context() -> ErrorContext {
        ErrorContext {
            code: "NET-002".to_string(),
            title: "TLS connection failed".to_string(),
            url: "tmutp://example.tnet/".to_string(),
            error: "handshake failed".to_string(),
            transport: None,
            version: None,
            actions: "[Reload](tbrowser-action:retry)".to_string(),
            flags: Default::default(),
        }
    }

    #[test]
    fn variables_are_substituted() {
        let mut ctx = context();
        ctx.flags.insert("tls", true);

        let out = template::render(
            "{{code}}|{{title}}|{{url}}|{{error}}|{{#if tls}}TLS{{/if}}|{{actions}}",
            &ctx,
        );

        assert_eq!(
            out,
            "NET-002|TLS connection failed|tmutp://example.tnet/|handshake failed|TLS|[Reload](tbrowser-action:retry)"
        );
    }

    #[test]
    fn conditionals_support_negation_and_nesting() {
        let mut ctx = context();
        ctx.flags.insert("has_url", true);

        let out = template::render(
            "{{#if has_url}}[{{#if !has_error}}no-error{{/if}}]{{/if}}{{#if !has_url}}missing{{/if}}",
            &ctx,
        );

        assert_eq!(out, "[no-error]");
    }

    #[test]
    fn unknown_variable_is_kept_and_unknown_flag_is_false() {
        let ctx = context();

        let out = template::render("{{unknown}}{{#if missing}}x{{/if}}", &ctx);

        assert_eq!(out, "{{unknown}}");
    }

    #[test]
    fn error_ids_use_the_menu_registry() {
        assert_eq!(client_error::net(2).code(), "NET-002");
        assert_eq!(client_error::net(2).key(), "net_002");
        assert_eq!(client_error::net(2).title(), "TLS connection failed");
        assert_eq!(client_error::ssh(1).title(), "Trust server key");
        assert_eq!(client_error::terr(31).code(), "TERR-031");
        assert_eq!(client_error::terr(31).title(), "NOT FOUND");
        assert_eq!(client_error::terr(31).key(), "terr_031");
    }

    #[test]
    fn standard_template_contains_placeholders() {
        assert!(STANDARD_TEMPLATE.contains("{{code}}"));
        assert!(STANDARD_TEMPLATE.contains("{{actions}}"));
    }

    #[test]
    fn configured_path_rejects_nested_template_names() {
        assert_eq!(
            configured_path(1, "../secret.tmkup"),
            None,
            "path traversal must be rejected"
        );

        let allowed = configured_path(1, "custom.tmkup");
        assert!(allowed.is_some());
    }

    #[test]
    fn terr_pages_are_configurable_independently() {
        let settings = Settings::new();

        assert_eq!(
            settings.get("client_errors.terr.terr_031.mode"),
            Some(&Value::EnumIndex(0))
        );
        assert_eq!(
            settings.get("client_errors.terr.terr_040.mode"),
            Some(&Value::EnumIndex(0))
        );
        assert_ne!(
            settings.get("client_errors.terr.terr_031.template_source"),
            None
        );
    }

    fn document_text(doc: &Document) -> String {
        let mut text = String::new();

        for (_, node) in doc.iter() {
            match node {
                crate::core::NodeData::Paragraph(spans) => {
                    for span in spans {
                        text.push_str(&span.text);
                    }
                    text.push('\n');
                }
                crate::core::NodeData::Heading { spans, .. } => {
                    for span in spans {
                        text.push_str(&span.text);
                    }
                    text.push('\n');
                }
                _ => {}
            }
        }

        text
    }

    #[tokio::test]
    async fn error_page_parses_into_a_document() {
        let error = client_error::ClientError::new(
            client_error::terr(31),
            "Server returned 31 NOT FOUND with an empty body",
        );
        let settings = Settings::new();

        let doc = build_error_page("tmutp://example.tnet/missing", &error, &settings).await;

        let text = document_text(&doc);
        assert!(text.contains("TERR-031"));
        assert!(text.contains("NOT FOUND"));
        assert!(text.contains("tmutp://example.tnet/missing"));
    }

    #[tokio::test]
    async fn error_page_renders_action_links() {
        let error = client_error::ClientError::new(client_error::net(1), "boom");
        let settings = Settings::new();

        let doc = build_error_page("tmutp://example.tnet/", &error, &settings).await;
        let renderer = crate::core::renderer::get_renderer(&doc.content_type, &settings);
        let rendered = renderer
            .render(
                &doc,
                "tmutp://example.tnet/",
                80,
                &crate::core::renderer::RenderState::default(),
            )
            .await
            .unwrap();

        let links: Vec<&str> = rendered
            .meta
            .iter()
            .flat_map(|line| line.links.iter().map(|link| link.url.as_str()))
            .collect();

        assert!(links.contains(&"tbrowser-action:retry"));
        assert!(links.contains(&"tbrowser-action:open"));
        assert!(links.contains(&"tbrowser-action:back"));
    }

    #[test]
    fn error_title_falls_back_to_status_name() {
        assert_eq!(
            ErrorId::new(ErrorCategory::Terr, 51).title(),
            "VERSION NOT SUPPORTED"
        );
    }
}
