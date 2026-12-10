//! 공통 HTTP 클라이언트 (User-Agent, 시간 제한, 오프라인 모드)

use std::time::Duration;

use anyhow::{bail, Result};

use crate::config::constants::{APP_VERSION, ENV_OFFLINE};
use crate::config::season::HttpCfg;

/// PO2N_OFFLINE=true 면 외부 요청을 하지 않는다 (캐시/픽스처만 사용)
pub fn is_offline() -> bool {
    std::env::var(ENV_OFFLINE).map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes")).unwrap_or(false)
}

pub fn user_agent(cfg: &HttpCfg) -> String {
    let contact = cfg.user_agent_contact.trim();
    if contact.is_empty() {
        format!("{}/{}", cfg.app_name, APP_VERSION)
    } else {
        cfg.user_agent_template
            .replace("{app_name}", &cfg.app_name)
            .replace("{app_version}", APP_VERSION)
            .replace("{contact}", contact)
    }
}

pub fn client(cfg: &HttpCfg) -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(user_agent(cfg))
        .timeout(Duration::from_millis(cfg.timeout_ms.max(1000)))
        .gzip(true)
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

pub fn ensure_online() -> Result<()> {
    if is_offline() {
        bail!("오프라인 모드 (PO2N_OFFLINE=true)");
    }
    Ok(())
}

/// GET → 텍스트
pub async fn get_text(client: &reqwest::Client, url: &str) -> Result<String> {
    ensure_online()?;
    let res = client.get(url).send().await?;
    let status = res.status();
    let text = res.text().await?;
    if !status.is_success() {
        bail!("HTTP {status}: {url}");
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ua_without_contact() {
        let c = HttpCfg::default();
        assert!(user_agent(&c).starts_with("PO2NFORCE/"));
        let c2 = HttpCfg { user_agent_contact: "me@example.com".into(), ..HttpCfg::default() };
        assert!(user_agent(&c2).contains("contact: me@example.com"));
    }
}
