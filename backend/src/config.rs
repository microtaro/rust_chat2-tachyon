pub fn parse_port(value: Option<&str>) -> Result<u16, String> {
    match value {
        Some(value) => value
            .parse::<u16>()
            .map_err(|_| format!("PORT must be a valid u16: {value}")),
        None => Ok(3000),
    }
}

pub fn port_from_env() -> Result<u16, String> {
    parse_port(std::env::var("PORT").ok().as_deref())
}

pub const DEFAULT_OPENAI_ENDPOINT: &str = "http://127.0.0.1:18100";
pub const DEFAULT_OPENAI_MODEL: &str = "gemma-4-e4b-qat-q4";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatConfig {
    pub endpoint: String,
    pub model: String,
}

pub fn parse_chat_config(
    endpoint: Option<&str>,
    model: Option<&str>,
) -> Result<ChatConfig, String> {
    let endpoint = endpoint.unwrap_or(DEFAULT_OPENAI_ENDPOINT).trim();
    let model = model.unwrap_or(DEFAULT_OPENAI_MODEL).trim();

    if endpoint.is_empty() {
        return Err("RUST_CHAT_OPENAI_ENDPOINT must not be empty".to_owned());
    }
    if model.is_empty() {
        return Err("RUST_CHAT_OPENAI_MODEL must not be empty".to_owned());
    }

    Ok(ChatConfig {
        endpoint: endpoint.to_owned(),
        model: model.to_owned(),
    })
}

pub fn chat_config_from_env() -> Result<ChatConfig, String> {
    parse_chat_config(
        std::env::var("RUST_CHAT_OPENAI_ENDPOINT").ok().as_deref(),
        std::env::var("RUST_CHAT_OPENAI_MODEL").ok().as_deref(),
    )
}

#[cfg(test)]
mod tests {
    use super::{DEFAULT_OPENAI_ENDPOINT, DEFAULT_OPENAI_MODEL, parse_chat_config, parse_port};

    #[test]
    fn defaults_to_3000() {
        assert_eq!(parse_port(None), Ok(3000));
    }

    #[test]
    fn parses_configured_port() {
        assert_eq!(parse_port(Some("3100")), Ok(3100));
    }

    #[test]
    fn rejects_invalid_port() {
        assert!(parse_port(Some("not-a-port")).is_err());
    }

    #[test]
    fn chat_config_uses_local_openai_defaults() {
        let config = parse_chat_config(None, None).expect("default chat config");
        assert_eq!(config.endpoint, DEFAULT_OPENAI_ENDPOINT);
        assert_eq!(config.model, DEFAULT_OPENAI_MODEL);
    }

    #[test]
    fn chat_config_accepts_overrides() {
        let config = parse_chat_config(Some("http://localhost:8080/"), Some("test-model"))
            .expect("overridden chat config");
        assert_eq!(config.endpoint, "http://localhost:8080/");
        assert_eq!(config.model, "test-model");
    }

    #[test]
    fn chat_config_rejects_empty_overrides() {
        assert!(parse_chat_config(Some("  "), None).is_err());
        assert!(parse_chat_config(None, Some("\t")).is_err());
    }
}
