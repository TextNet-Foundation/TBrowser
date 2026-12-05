use std::collections::HashMap;

use crate::network::base::{ProtocolVersion, Transport};

#[derive(Debug, Default)]
pub struct ErrorContext {
    pub code: String,
    pub title: String,
    pub url: String,
    pub error: String,
    pub transport: Option<Transport>,
    pub version: Option<ProtocolVersion>,
    pub actions: String,
    pub flags: HashMap<&'static str, bool>,
}

impl ErrorContext {
    pub fn variable(&self, name: &str) -> Option<String> {
        match name {
            "code" => Some(self.code.clone()),
            "title" => Some(self.title.clone()),
            "url" => Some(self.url.clone()),
            "error" => Some(self.error.clone()),
            "transport" => Some(
                self.transport
                    .map(|transport| transport.as_str().to_string())
                    .unwrap_or_default(),
            ),
            "version" => Some(
                self.version
                    .map(|version| version.number().to_string())
                    .unwrap_or_default(),
            ),
            "actions" => Some(self.actions.clone()),
            other => self.flags.get(other).map(|value| value.to_string()),
        }
    }

    pub fn flag(&self, name: &str) -> bool {
        let (negated, name) = match name.strip_prefix('!') {
            Some(rest) => (true, rest.trim()),
            None => (false, name),
        };

        let value = self.flags.get(name).copied().unwrap_or(false);

        if negated { !value } else { value }
    }
}
