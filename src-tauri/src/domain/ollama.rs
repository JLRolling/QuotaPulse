use serde::Deserialize;

const DEFAULT_OLLAMA_PORT: u16 = 11434;

/// Parsed summary of active models returned by Ollama `/api/ps`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OllamaPsSnapshot {
    pub loaded_count: usize,
    pub detail_label: Option<String>,
    pub expires_fingerprint: String,
}

#[derive(Debug, Deserialize)]
struct OllamaPsResponse {
    #[serde(default)]
    models: Vec<OllamaPsModel>,
}

#[derive(Debug, Deserialize)]
struct OllamaPsModel {
    #[serde(default)]
    name: String,
    #[serde(default)]
    model: String,
    #[serde(default)]
    size_vram: u64,
    #[serde(default)]
    expires_at: Option<String>,
}

fn is_loopback_host(host: &str) -> bool {
    let lower = host.trim().to_ascii_lowercase();
    lower == "127.0.0.1"
        || lower == "localhost"
        || lower == "::1"
        || lower == "[::1]"
        || lower == "0.0.0.0"
        || lower == "::"
        || lower == "[::]"
}

fn normalize_loopback_host(host: &str) -> &'static str {
    let lower = host.trim().to_ascii_lowercase();
    if lower == "::1" || lower == "[::1]" {
        "[::1]"
    } else if lower == "localhost" {
        "localhost"
    } else {
        "127.0.0.1"
    }
}

/// Resolves `OLLAMA_HOST` into a loopback-only HTTP base URL, rejecting remote hosts.
pub fn resolve_ollama_endpoint(raw_env: Option<&str>) -> Option<String> {
    let raw = raw_env.map(str::trim).unwrap_or("");
    if raw.is_empty() {
        return Some(format!("http://127.0.0.1:{DEFAULT_OLLAMA_PORT}"));
    }

    let without_scheme = if let Some(rest) = raw.strip_prefix("http://") {
        rest
    } else if raw.contains("://") {
        return None;
    } else {
        raw
    };

    let authority = without_scheme.split('/').next()?.trim();
    if authority.is_empty() {
        return Some(format!("http://127.0.0.1:{DEFAULT_OLLAMA_PORT}"));
    }

    let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
        let end_bracket = rest.find(']')?;
        let ipv6 = &rest[..end_bracket];
        let after = &rest[end_bracket + 1..];
        let port = if let Some(p_str) = after.strip_prefix(':') {
            p_str.parse::<u16>().ok()?
        } else if after.is_empty() {
            DEFAULT_OLLAMA_PORT
        } else {
            return None;
        };
        (format!("[{ipv6}]"), port)
    } else if let Some(port_only) = authority.strip_prefix(':') {
        let port = port_only.parse::<u16>().ok()?;
        ("127.0.0.1".to_string(), port)
    } else if authority.matches(':').count() == 1 {
        let (h, p_str) = authority.split_once(':')?;
        let port = p_str.parse::<u16>().ok()?;
        (h.to_string(), port)
    } else if authority.eq_ignore_ascii_case("::1") || authority == "::" {
        (authority.to_string(), DEFAULT_OLLAMA_PORT)
    } else if authority.contains(':') {
        return None;
    } else {
        (authority.to_string(), DEFAULT_OLLAMA_PORT)
    };

    if port == 0 || !is_loopback_host(&host) {
        return None;
    }

    let safe_host = normalize_loopback_host(&host);
    Some(format!("http://{safe_host}:{port}"))
}

fn format_vram_gb(bytes: u64) -> String {
    let gb = (bytes as f64) / 1_073_741_824.0;
    format!("{gb:.1} GB")
}

/// Parses Ollama `/api/ps` JSON into a compact display label and `expires_at` fingerprint.
pub fn parse_ollama_ps(raw: &str) -> Result<OllamaPsSnapshot, String> {
    let clean = raw.trim_start_matches('\u{feff}');
    let payload: OllamaPsResponse =
        serde_json::from_str(clean).map_err(|e| format!("invalid ollama /api/ps json: {e}"))?;

    if payload.models.is_empty() {
        return Ok(OllamaPsSnapshot {
            loaded_count: 0,
            detail_label: None,
            expires_fingerprint: String::new(),
        });
    }

    let total_vram: u64 = payload.models.iter().map(|m| m.size_vram).sum();
    let mut parts: Vec<String> = Vec::with_capacity(payload.models.len());
    for m in &payload.models {
        let name = if m.name.trim().is_empty() {
            m.model.trim()
        } else {
            m.name.trim()
        };
        let exp = m.expires_at.as_deref().unwrap_or("");
        parts.push(format!("{name}@{exp}"));
    }
    parts.sort();

    let first_name = {
        let first = &payload.models[0];
        let n = if first.name.trim().is_empty() {
            first.model.trim()
        } else {
            first.name.trim()
        };
        if n.is_empty() {
            "model".to_string()
        } else {
            n.to_string()
        }
    };

    let detail_label = if payload.models.len() == 1 {
        if total_vram > 0 {
            Some(format!("{first_name} · {}", format_vram_gb(total_vram)))
        } else {
            Some(first_name)
        }
    } else if total_vram > 0 {
        Some(format!(
            "{} models · {}",
            payload.models.len(),
            format_vram_gb(total_vram)
        ))
    } else {
        Some(format!("{} models", payload.models.len()))
    };

    Ok(OllamaPsSnapshot {
        loaded_count: payload.models.len(),
        detail_label,
        expires_fingerprint: parts.join("|"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_loopback_ollama_host_formats_and_rejects_remote() {
        assert_eq!(
            resolve_ollama_endpoint(None).as_deref(),
            Some("http://127.0.0.1:11434")
        );
        assert_eq!(
            resolve_ollama_endpoint(Some("")).as_deref(),
            Some("http://127.0.0.1:11434")
        );
        assert_eq!(
            resolve_ollama_endpoint(Some("0.0.0.0:11435")).as_deref(),
            Some("http://127.0.0.1:11435")
        );
        assert_eq!(
            resolve_ollama_endpoint(Some(":11500")).as_deref(),
            Some("http://127.0.0.1:11500")
        );
        assert_eq!(
            resolve_ollama_endpoint(Some("http://localhost:11434/")).as_deref(),
            Some("http://localhost:11434")
        );
        assert_eq!(
            resolve_ollama_endpoint(Some("[::1]:11434")).as_deref(),
            Some("http://[::1]:11434")
        );
        assert!(resolve_ollama_endpoint(Some("http://192.168.1.50:11434")).is_none());
        assert!(resolve_ollama_endpoint(Some("ollama.internal:11434")).is_none());
        assert!(resolve_ollama_endpoint(Some("https://127.0.0.1:11434")).is_none());
    }

    #[test]
    fn parses_ollama_ps_models_and_vram_detail() {
        let empty = r#"{"models":[]}"#;
        let parsed_empty = parse_ollama_ps(empty).expect("empty models ok");
        assert_eq!(parsed_empty.loaded_count, 0);
        assert_eq!(parsed_empty.detail_label, None);

        let single = r#"{
            "models": [
                {
                    "name": "qwen2.5-coder:7b",
                    "size_vram": 5046586572,
                    "expires_at": "2026-12-14T18:20:00Z"
                }
            ]
        }"#;
        let parsed_single = parse_ollama_ps(single).expect("single model ok");
        assert_eq!(parsed_single.loaded_count, 1);
        assert_eq!(
            parsed_single.detail_label.as_deref(),
            Some("qwen2.5-coder:7b · 4.7 GB")
        );
        assert!(parsed_single
            .expires_fingerprint
            .contains("qwen2.5-coder:7b@2026-12-14T18:20:00Z"));
    }
}
