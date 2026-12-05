use crate::core::client_error::{ClientError, ErrorCategory};
use crate::core::settings::{Settings, Value};

/// A recovery strategy offered in the fallback dialog after a failed load.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FallbackAction {
    /// Retry the same URL over unencrypted TCP.
    RetryTcp,
    /// Retry the same URL over TLS.
    RetryTls,
    /// Retry using the legacy TNet 1.0 protocol over TCP.
    ForceV1,
    /// Trust the SSH host key that was seen during the failed connection.
    TrustKey,
    /// Retry the same URL with the scheme switched (TLS <-> SSH).
    SwitchScheme,
}

#[derive(Debug, Clone, Copy)]
pub struct Fallback {
    pub label: &'static str,
    pub action: FallbackAction,
}

/// Returns the fallback actions allowed by the current settings for `error`.
///
/// Insecure or downgraded transports are only offered when the corresponding
/// policy setting explicitly enables them.
pub fn fallbacks(error: &ClientError, settings: &Settings) -> Vec<Fallback> {
    let allow_tcp = flag(settings, "network.connection.allow_unencrypted_tcp");
    let ssh_to_tls = flag(settings, "network.connection.ssh_to_tls");
    let allow_v1 = flag(settings, "network.allow_protocols_v1");
    let ask_new_key = flag(settings, "network.ssh.ask_new_ssh_key");
    let block_changed_key = flag(settings, "network.ssh.block_changed_ssh_key");

    let mut out = Vec::new();

    match (error.id.category, error.id.number) {
        (ErrorCategory::Net, 2) => {
            if allow_tcp {
                out.push(Fallback {
                    label: "Retry over TCP",
                    action: FallbackAction::RetryTcp,
                });
            }
        }
        (ErrorCategory::Net, 3) => {
            if ssh_to_tls {
                out.push(Fallback {
                    label: "Retry over TLS",
                    action: FallbackAction::RetryTls,
                });
            }
        }
        (ErrorCategory::Net, 4) => {
            out.push(Fallback {
                label: "Switch scheme",
                action: FallbackAction::SwitchScheme,
            });
        }
        (ErrorCategory::Proto, 1) | (ErrorCategory::Proto, 4) => {
            if allow_v1 && allow_tcp {
                out.push(Fallback {
                    label: "Use TNet 1.0",
                    action: FallbackAction::ForceV1,
                });
            }
        }
        (ErrorCategory::Ssh, 1) => {
            if ask_new_key && error.ssh_key.is_some() {
                out.push(Fallback {
                    label: "Trust key",
                    action: FallbackAction::TrustKey,
                });
            }
        }
        (ErrorCategory::Ssh, 2) => {
            if !block_changed_key && error.ssh_key.is_some() {
                out.push(Fallback {
                    label: "Trust new key",
                    action: FallbackAction::TrustKey,
                });
            }
        }
        _ => {}
    }

    out
}

/// Applies settings-driven normalization to a classified error before it is
/// rendered (for example, a changed key becomes SSH-003 when blocking).
pub fn normalize(mut error: ClientError, settings: &Settings) -> ClientError {
    let block_changed_key = flag(settings, "network.ssh.block_changed_ssh_key");

    if error.id.category == ErrorCategory::Ssh && error.id.number == 2 && block_changed_key {
        error.id.number = 3;
    }

    let ask_new_key = flag(settings, "network.ssh.ask_new_ssh_key");

    if error.id.category == ErrorCategory::Ssh
        && error.id.number == 1
        && !ask_new_key
        && error.ssh_key.is_some()
    {
        error
            .message
            .push_str(" (the key is not trusted and the client is configured not to ask)");
    }

    error
}

fn flag(settings: &Settings, key: &str) -> bool {
    matches!(settings.get(key), Some(Value::Bool(true)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::client_error::{self, SshHostKey};
    use crate::network::base::Transport;

    fn settings_with(pairs: &[(&str, bool)]) -> Settings {
        let mut settings = Settings::new();

        for (key, value) in pairs {
            settings
                .get_mut(key)
                .map(|slot| *slot = Value::Bool(*value));
        }

        settings
    }

    fn ssh_key() -> SshHostKey {
        SshHostKey {
            host: "example.tnet".to_string(),
            port: 22,
            algorithm: "ssh-ed25519".to_string(),
            fingerprint: "SHA256:test".to_string(),
            openssh: "ssh-ed25519 AAAA".to_string(),
            changed_line: None,
            key_store: None,
        }
    }

    #[test]
    fn tcp_fallback_requires_the_policy_setting() {
        let error =
            ClientError::new(client_error::net(2), "tls failed").with_transport(Transport::Tls);

        assert!(fallbacks(&error, &Settings::new()).is_empty());
        assert_eq!(
            fallbacks(
                &error,
                &settings_with(&[("network.connection.allow_unencrypted_tcp", true)])
            )
            .len(),
            1
        );
    }

    #[test]
    fn tls_fallback_requires_ssh_to_tls() {
        let error =
            ClientError::new(client_error::net(3), "ssh failed").with_transport(Transport::Ssh);

        assert!(fallbacks(&error, &Settings::new()).is_empty());
        assert_eq!(
            fallbacks(
                &error,
                &settings_with(&[("network.connection.ssh_to_tls", true)])
            )[0]
            .action,
            FallbackAction::RetryTls
        );
    }

    #[test]
    fn version_downgrade_requires_both_settings() {
        let error = ClientError::new(client_error::proto(1), "v2 rejected");

        assert!(
            fallbacks(
                &error,
                &settings_with(&[("network.allow_protocols_v1", true)])
            )
            .is_empty()
        );
        assert_eq!(
            fallbacks(
                &error,
                &settings_with(&[
                    ("network.allow_protocols_v1", true),
                    ("network.connection.allow_unencrypted_tcp", true),
                ])
            )[0]
            .action,
            FallbackAction::ForceV1
        );
    }

    #[test]
    fn unknown_key_dialog_requires_permission_and_key() {
        let error = ClientError::new(client_error::ssh(1), "unknown").with_ssh_key(ssh_key());

        assert_eq!(
            fallbacks(&error, &Settings::new())[0].action,
            FallbackAction::TrustKey
        );

        let blocked = settings_with(&[("network.ssh.ask_new_ssh_key", false)]);
        assert!(fallbacks(&error, &blocked).is_empty());
    }

    #[test]
    fn changed_key_is_blocked_or_offered() {
        let error = ClientError::new(client_error::ssh(2), "changed").with_ssh_key(ssh_key());

        assert_eq!(
            fallbacks(&error, &Settings::new())[0].action,
            FallbackAction::TrustKey
        );

        let blocked = settings_with(&[("network.ssh.block_changed_ssh_key", true)]);
        assert!(fallbacks(&error, &blocked).is_empty());
        assert_eq!(normalize(error, &blocked).id, client_error::ssh(3));
    }
}
