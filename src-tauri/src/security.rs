use crate::error::{AppError, AppResult};
use futures_util::StreamExt;
use reqwest::{header, Client, StatusCode};
use sha2::{Digest, Sha256};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::time::Duration;
use url::Url;

const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;
const MAX_REDIRECTS: usize = 5;

#[derive(Clone)]
pub struct SafeHttp {
    client: Client,
}

pub struct FetchedResource {
    pub status: StatusCode,
    pub body: Vec<u8>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
    pub content_type: Option<String>,
    pub final_url: Url,
}

impl SafeHttp {
    pub fn new() -> AppResult<Self> {
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .user_agent("Briefly/0.1 (+local RSS reader)")
            .build()?;
        Ok(Self { client })
    }

    pub async fn get(
        &self,
        url: &str,
        etag: Option<&str>,
        last_modified: Option<&str>,
    ) -> AppResult<FetchedResource> {
        let mut current = Url::parse(url).map_err(|error| AppError::InvalidInput(format!("invalid URL: {error}")))?;
        for _ in 0..=MAX_REDIRECTS {
            validate_public_url(&current).await?;
            let mut request = self.client.get(current.clone()).header(header::ACCEPT, "application/rss+xml, application/atom+xml, application/xml, text/xml, text/html;q=0.8, */*;q=0.2");
            if let Some(value) = etag { request = request.header(header::IF_NONE_MATCH, value); }
            if let Some(value) = last_modified { request = request.header(header::IF_MODIFIED_SINCE, value); }
            let response = request.send().await?;

            if response.status().is_redirection() {
                let location = response.headers().get(header::LOCATION).and_then(|value| value.to_str().ok())
                    .ok_or_else(|| AppError::InvalidInput("redirect is missing Location".into()))?;
                current = current.join(location).map_err(|error| AppError::InvalidInput(format!("invalid redirect: {error}")))?;
                continue;
            }

            let status = response.status();
            let headers = response.headers().clone();
            if status == StatusCode::NOT_MODIFIED {
                return Ok(FetchedResource { status, body: Vec::new(), etag: header_text(&headers, header::ETAG), last_modified: header_text(&headers, header::LAST_MODIFIED), content_type: header_text(&headers, header::CONTENT_TYPE), final_url: current });
            }
            if !status.is_success() {
                return Err(AppError::Other(format!("remote server returned HTTP {status}")));
            }
            if let Some(length) = response.content_length() {
                if length as usize > MAX_RESPONSE_BYTES {
                    return Err(AppError::InvalidInput("remote content exceeds 8 MiB".into()));
                }
            }
            let mut body = Vec::new();
            let mut stream = response.bytes_stream();
            while let Some(chunk) = stream.next().await {
                let chunk = chunk?;
                if body.len() + chunk.len() > MAX_RESPONSE_BYTES {
                    return Err(AppError::InvalidInput("remote content exceeds 8 MiB".into()));
                }
                body.extend_from_slice(&chunk);
            }
            return Ok(FetchedResource {
                status,
                body,
                etag: header_text(&headers, header::ETAG),
                last_modified: header_text(&headers, header::LAST_MODIFIED),
                content_type: header_text(&headers, header::CONTENT_TYPE),
                final_url: current,
            });
        }
        Err(AppError::InvalidInput(format!("more than {MAX_REDIRECTS} redirects")))
    }
}

fn header_text(headers: &header::HeaderMap, name: header::HeaderName) -> Option<String> {
    headers.get(name).and_then(|value| value.to_str().ok()).map(ToOwned::to_owned)
}

pub async fn validate_public_url(url: &Url) -> AppResult<()> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(AppError::InvalidInput("only http and https URLs are allowed".into()));
    }
    let host = url.host_str().ok_or_else(|| AppError::InvalidInput("URL has no host".into()))?;
    if host.eq_ignore_ascii_case("localhost") || host.ends_with(".localhost") {
        return Err(AppError::InvalidInput("local network URLs are blocked".into()));
    }
    let port = url.port_or_known_default().ok_or_else(|| AppError::InvalidInput("URL has no valid port".into()))?;
    let addresses = tokio::net::lookup_host((host, port)).await.map_err(|error| AppError::InvalidInput(format!("cannot resolve host: {error}")))?;
    let mut found = false;
    for address in addresses {
        found = true;
        if !is_public_ip(address.ip()) {
            return Err(AppError::InvalidInput("private, loopback and link-local hosts are blocked".into()));
        }
    }
    if !found { return Err(AppError::InvalidInput("host resolved to no addresses".into())); }
    Ok(())
}

fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => is_public_v4(ip),
        IpAddr::V6(ip) => is_public_v6(ip),
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let [a,b,_,_] = ip.octets();
    !(ip.is_private() || ip.is_loopback() || ip.is_link_local() || ip.is_unspecified() || ip.is_multicast()
        || a == 0 || a >= 224 || (a == 100 && (64..=127).contains(&b)) || (a == 169 && b == 254)
        || (a == 192 && b == 0) || (a == 198 && (b == 18 || b == 19)))
}

fn is_public_v6(ip: Ipv6Addr) -> bool {
    let first = ip.segments()[0];
    !(ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() || (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80)
}

pub fn canonicalize_url(raw: &str) -> AppResult<String> {
    let mut url = Url::parse(raw).map_err(|error| AppError::InvalidInput(format!("invalid article URL: {error}")))?;
    url.set_fragment(None);
    let kept = url.query_pairs().filter(|(key, _)| {
        let key = key.to_ascii_lowercase();
        !key.starts_with("utm_") && !matches!(key.as_str(), "fbclid" | "gclid" | "mc_cid" | "mc_eid" | "ref" | "source")
    }).map(|(key,value)| (key.into_owned(),value.into_owned())).collect::<Vec<_>>();
    url.set_query(None);
    if !kept.is_empty() { url.query_pairs_mut().extend_pairs(kept); }
    Ok(url.to_string())
}

pub fn content_hash(parts: &[&str]) -> String {
    let mut hasher = Sha256::new();
    for part in parts { hasher.update(part.trim().as_bytes()); hasher.update([0]); }
    hex::encode(hasher.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_tracking_parameters() {
        let url = canonicalize_url("https://example.com/news?a=1&utm_source=x&fbclid=abc#title").unwrap();
        assert_eq!(url, "https://example.com/news?a=1");
    }

    #[test]
    fn private_ranges_are_rejected() {
        assert!(!is_public_ip("127.0.0.1".parse().unwrap()));
        assert!(!is_public_ip("10.1.2.3".parse().unwrap()));
        assert!(is_public_ip("1.1.1.1".parse().unwrap()));
    }
}

