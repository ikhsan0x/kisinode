//! The part of Cloudflare's API that a tunnel behind Access needs.
//!
//! <https://developers.cloudflare.com/api/>

use std::{sync::Arc, time::Duration};

use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use zeroize::Zeroizing;

pub const BASE: &str = "https://api.cloudflare.com/client/v4";

/// Holds the token, which is only ever in memory and only goes into one header.
pub struct Api {
    base: String,
    token: Zeroizing<String>,
    agent: ureq::Agent,
}

#[derive(Deserialize, Clone)]
pub struct Zone {
    pub id: String,
    pub name: String,
    pub account: Account,
}

#[derive(Deserialize, Clone)]
pub struct Account {
    pub id: String,
}

#[derive(Deserialize, Clone)]
pub struct Record {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub proxied: bool,
}

#[derive(Deserialize, Clone)]
pub struct App {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub domain: Option<String>,
    #[serde(default)]
    pub aud: String,
}

#[derive(Deserialize, Clone)]
pub struct Tunnel {
    pub id: String,
    pub name: String,
}

#[derive(Deserialize)]
pub struct Provider {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
}

/// An address for the API that the token may be sent to.
pub fn check_base(base: &str) -> Result<()> {
    let uri: ureq::http::Uri = base.parse().context("the address of the API is damaged")?;
    let authority = uri.authority().map_or("", |a| a.as_str());
    ensure!(
        !authority.contains('@'),
        "the address of the API is damaged"
    );
    match uri.scheme_str() {
        Some("https") => Ok(()),
        // For tests, on this machine only, where nobody can listen in
        Some("http") if is_loopback(uri.host().unwrap_or("")) => Ok(()),
        _ => bail!("the token is only sent over https, or to this machine"),
    }
}

fn is_loopback(host: &str) -> bool {
    let host = host.trim_start_matches('[').trim_end_matches(']');
    host.parse::<std::net::IpAddr>()
        .is_ok_and(|ip| ip.is_loopback())
}

/// An agent that speaks TLS with the same library as the rest of the program, and
/// uses `HTTPS_PROXY` if it is set.
pub fn agent(
    timeout: Duration,
    direct: bool,
) -> ureq::config::ConfigBuilder<ureq::typestate::AgentScope> {
    // rustls marks ring as old because it has no post-quantum key exchange. The other
    // provider would be a second cryptography library, and the websocket uses ring too
    #[allow(deprecated)]
    let provider = rustls::crypto::ring::default_provider();
    let tls = ureq::tls::TlsConfig::builder()
        .unversioned_rustls_crypto_provider(Arc::new(provider))
        .build();
    let config = ureq::Agent::config_builder()
        .tls_config(tls)
        .timeout_global(Some(timeout));
    if direct { config.proxy(None) } else { config }
}

impl Api {
    pub fn new(base: &str, token: Zeroizing<String>) -> Result<Self> {
        check_base(base)?;
        let local = base.starts_with("http://");
        let config = agent(Duration::from_secs(30), local)
            // A refusal carries its reason in the body
            .http_status_as_error(false)
            // The token must not follow a redirect to somewhere else
            .max_redirects(0)
            .https_only(!local);
        Ok(Self {
            base: base.trim_end_matches('/').to_owned(),
            token,
            agent: config.build().into(),
        })
    }

    /// `Ok(None)` means that there is no such thing.
    fn send(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Option<Value>> {
        let url = format!("{}{path}", self.base);
        let bearer = Zeroizing::new(format!("Bearer {}", self.token.as_str()));
        let what = || {
            let path = path.split('?').next().unwrap_or(path);
            format!("Cloudflare: {method} {path}")
        };
        let response = match (method, body) {
            ("GET", _) => self
                .agent
                .get(&url)
                .header("Authorization", bearer.as_str())
                .call(),
            ("DELETE", _) => self
                .agent
                .delete(&url)
                .header("Authorization", bearer.as_str())
                .call(),
            ("PUT", Some(body)) => {
                let request = self
                    .agent
                    .put(&url)
                    .header("Authorization", bearer.as_str());
                request.send_json(body)
            }
            (_, body) => {
                let request = self
                    .agent
                    .post(&url)
                    .header("Authorization", bearer.as_str());
                request.send_json(body.unwrap_or(&Value::Null))
            }
        };
        let mut response = response.with_context(what)?;
        let status = response.status().as_u16();
        let mut answer: Value = response.body_mut().read_json().unwrap_or(Value::Null);
        if status == 404 {
            return Ok(None);
        }
        if (200..300).contains(&status) && answer["success"] != false && !answer.is_null() {
            return Ok(Some(answer["result"].take()));
        }
        let errors = answer["errors"].as_array().into_iter().flatten();
        let errors: Vec<String> = errors
            .filter_map(|error| {
                let message = error["message"].as_str()?;
                Some(format!("{message} ({})", error["code"]))
            })
            .collect();
        // Whatever answers here must not be able to make the token show up
        let errors = errors.join(", ").replace(self.token.as_str(), "[token]");
        let hint = if matches!(status, 401 | 403) {
            ". The token is wrong or expired, or lacks one of the permissions listed above"
        } else {
            ""
        };
        bail!("{}: status {status}: {errors}{hint}", what())
    }

    fn found<T: serde::de::DeserializeOwned>(
        &self,
        method: &str,
        path: &str,
        body: Option<&Value>,
    ) -> Result<T> {
        let result = self.send(method, path, body)?;
        let result = result.with_context(|| format!("Cloudflare does not know {path}"))?;
        serde_json::from_value(result).with_context(|| format!("unexpected answer to {path}"))
    }

    /// Something that is gone already counts as removed.
    fn delete(&self, path: &str) -> Result<()> {
        self.send("DELETE", path, None).map(drop)
    }

    pub fn zones(&self, name: &str) -> Result<Vec<Zone>> {
        self.found("GET", &format!("/zones?name={name}"), None)
    }

    pub fn records(&self, zone: &str, name: &str) -> Result<Vec<Record>> {
        let path = format!("/zones/{zone}/dns_records?name.exact={name}");
        self.found("GET", &path, None)
    }

    pub fn create_record(&self, zone: &str, name: &str, target: &str) -> Result<Record> {
        let body = json!({
            "type": "CNAME", "name": name, "content": target, "proxied": true, "ttl": 1,
            "comment": "Kisinode dashboard",
        });
        self.found("POST", &format!("/zones/{zone}/dns_records"), Some(&body))
    }

    pub fn delete_record(&self, zone: &str, id: &str) -> Result<()> {
        self.delete(&format!("/zones/{zone}/dns_records/{id}"))
    }

    /// The team name of Zero Trust, or `None` if it is not set up.
    pub fn team(&self, account: &str) -> Result<Option<String>> {
        let path = format!("/accounts/{account}/access/organizations");
        let organization = match self.send("GET", &path, None) {
            Ok(organization) => organization,
            // Said this way by accounts that never opened Zero Trust
            Err(error) if format!("{error}").contains("not_enabled") => None,
            Err(error) => return Err(error),
        };
        let domain = organization
            .as_ref()
            .and_then(|o| o["auth_domain"].as_str());
        let team = domain.and_then(|d| d.strip_suffix(".cloudflareaccess.com"));
        Ok(team.filter(|t| !t.is_empty()).map(str::to_owned))
    }

    pub fn providers(&self, account: &str) -> Result<Vec<Provider>> {
        let path = format!("/accounts/{account}/access/identity_providers?per_page=100");
        self.found("GET", &path, None)
    }

    pub fn create_pin_provider(&self, account: &str) -> Result<Provider> {
        let body = json!({"name": "One-time PIN login", "type": "onetimepin", "config": {}});
        let path = format!("/accounts/{account}/access/identity_providers");
        self.found("POST", &path, Some(&body))
    }

    pub fn delete_provider(&self, account: &str, id: &str) -> Result<()> {
        self.delete(&format!(
            "/accounts/{account}/access/identity_providers/{id}"
        ))
    }

    /// Applications that protect exactly this host.
    pub fn apps(&self, account: &str, host: &str) -> Result<Vec<App>> {
        let path = format!("/accounts/{account}/access/apps?domain={host}&exact=true&per_page=100");
        let apps: Vec<App> = self.found("GET", &path, None)?;
        Ok(apps
            .into_iter()
            .filter(|a| a.domain.as_deref() == Some(host))
            .collect())
    }

    /// Makes the application with its policy in one step, or replaces both.
    pub fn save_app(&self, account: &str, id: Option<&str>, body: &Value) -> Result<App> {
        let path = format!("/accounts/{account}/access/apps");
        match id {
            Some(id) => self.found("PUT", &format!("{path}/{id}"), Some(body)),
            None => self.found("POST", &path, Some(body)),
        }
    }

    /// Everybody has to log in to the application again.
    pub fn end_sessions(&self, account: &str, id: &str) -> Result<()> {
        let path = format!("/accounts/{account}/access/apps/{id}/revoke_tokens");
        self.send("POST", &path, Some(&json!({}))).map(drop)
    }

    pub fn delete_app(&self, account: &str, id: &str) -> Result<()> {
        self.delete(&format!("/accounts/{account}/access/apps/{id}"))
    }

    /// Tunnels with exactly this name that are not deleted.
    pub fn tunnels(&self, account: &str, name: &str) -> Result<Vec<Tunnel>> {
        let query = name.replace(' ', "%20");
        let path = format!("/accounts/{account}/cfd_tunnel?name={query}&is_deleted=false");
        let tunnels: Vec<Tunnel> = self.found("GET", &path, None)?;
        Ok(tunnels.into_iter().filter(|t| t.name == name).collect())
    }

    pub fn create_tunnel(&self, account: &str, name: &str) -> Result<Tunnel> {
        let body = json!({"name": name, "config_src": "cloudflare"});
        self.found(
            "POST",
            &format!("/accounts/{account}/cfd_tunnel"),
            Some(&body),
        )
    }

    pub fn configure_tunnel(&self, account: &str, id: &str, config: &Value) -> Result<()> {
        let path = format!("/accounts/{account}/cfd_tunnel/{id}/configurations");
        let _: Value = self.found("PUT", &path, Some(config))?;
        Ok(())
    }

    pub fn tunnel_token(&self, account: &str, id: &str) -> Result<Zeroizing<String>> {
        let path = format!("/accounts/{account}/cfd_tunnel/{id}/token");
        let token: String = self.found("GET", &path, None)?;
        Ok(Zeroizing::new(token))
    }

    /// Only works once no connector is running.
    pub fn delete_tunnel(&self, account: &str, id: &str) -> Result<()> {
        let path = format!("/accounts/{account}/cfd_tunnel/{id}");
        self.delete(&format!("{path}/connections"))?;
        self.delete(&path)
    }
}
