//! Provider-neutral OIDC discovery and JWT access-token verification.
//!
//! Configuration is deployment-owned. The verifier never follows token-supplied
//! key URLs, accepts symmetric algorithms, or trusts unverified JWT claims.
use std::{sync::Arc, time::{Duration, Instant}};

use accounting_application::ports::{AuthenticationError, BearerIdentityVerifier, VerifiedIdentity};
use async_trait::async_trait;
use jsonwebtoken::{decode, decode_header, jwk::Jwk, Algorithm, DecodingKey, Validation};
use reqwest::{redirect::Policy, Client};
use serde::Deserialize;
use serde_json::Value;
use tokio::sync::{Mutex, RwLock};
use url::Url;

const DISCOVERY_MAX_BYTES: usize = 256 * 1024;
const JWKS_MAX_BYTES: usize = 1024 * 1024;
const TOKEN_MAX_BYTES: usize = 16 * 1024;
const JWKS_TTL: Duration = Duration::from_secs(300);
const UNKNOWN_KID_REFRESH_COOLDOWN: Duration = Duration::from_secs(60);
const CLOCK_LEEWAY_SECONDS: u64 = 30;

/// Trusted OIDC configuration supplied by deployment configuration, never by a request.
#[derive(Debug, Clone)]
pub struct OidcVerifierConfig {
    pub issuer: String,
    pub audience: String,
    pub discovery_url: String,
}

impl OidcVerifierConfig {
    pub fn new(
        issuer: impl Into<String>,
        audience: impl Into<String>,
        discovery_url: impl Into<String>,
    ) -> Self {
        Self { issuer: issuer.into(), audience: audience.into(), discovery_url: discovery_url.into() }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OidcVerifierBuildError {
    InvalidConfiguration,
    DiscoveryUnavailable,
}

#[derive(Debug, Deserialize)]
struct DiscoveryDocument {
    issuer: String,
    jwks_uri: String,
}

struct CachedJwks {
    value: Value,
    fetched_at: Instant,
}

struct OidcVerifierInner {
    issuer: String,
    audience: String,
    jwks_url: Url,
    client: Client,
    jwks: RwLock<Option<CachedJwks>>,
    refresh_lock: Mutex<()>,
}

/// OIDC verifier using issuer discovery and rotating public JWKS keys.
#[derive(Clone)]
pub struct OidcBearerVerifier {
    inner: Arc<OidcVerifierInner>,
}

impl OidcBearerVerifier {
    /// Discover metadata once at startup. A metadata issuer mismatch or non-HTTPS
    /// endpoint is rejected before the verifier can be used.
    pub async fn discover(config: OidcVerifierConfig) -> Result<Self, OidcVerifierBuildError> {
        let issuer = config.issuer.trim().to_owned();
        let audience = config.audience.trim().to_owned();
        if audience.is_empty() || validate_https_url(&issuer).is_none() {
            return Err(OidcVerifierBuildError::InvalidConfiguration);
        }
        let discovery_url = validate_https_url(&config.discovery_url)
            .ok_or(OidcVerifierBuildError::InvalidConfiguration)?;
        let client = Client::builder()
            .redirect(Policy::none())
            .timeout(Duration::from_secs(5))
            .user_agent("billion-rust-oidc-verifier/0.1")
            .build()
            .map_err(|_| OidcVerifierBuildError::DiscoveryUnavailable)?;
        let response = client.get(discovery_url).send().await
            .map_err(|_| OidcVerifierBuildError::DiscoveryUnavailable)?;
        if !response.status().is_success() || response.url().scheme() != "https" {
            return Err(OidcVerifierBuildError::DiscoveryUnavailable);
        }
        let bytes = read_bounded_body(response, DISCOVERY_MAX_BYTES).await
            .map_err(|_| OidcVerifierBuildError::DiscoveryUnavailable)?;
        let metadata: DiscoveryDocument = serde_json::from_slice(&bytes)
            .map_err(|_| OidcVerifierBuildError::DiscoveryUnavailable)?;
        if metadata.issuer != issuer {
            return Err(OidcVerifierBuildError::InvalidConfiguration);
        }
        let jwks_url = validate_https_url(&metadata.jwks_uri)
            .ok_or(OidcVerifierBuildError::InvalidConfiguration)?;
        let verifier = Self {
            inner: Arc::new(OidcVerifierInner {
                issuer,
                audience,
                jwks_url,
                client,
                jwks: RwLock::new(None),
                refresh_lock: Mutex::new(()),
            }),
        };
        // Prime the trusted signing-key cache before the API listener can open.
        verifier.load_jwks(false).await
            .map_err(|_| OidcVerifierBuildError::DiscoveryUnavailable)?;
        Ok(verifier)
    }

    async fn load_jwks(&self, force_refresh: bool) -> Result<Value, AuthenticationError> {
        if !force_refresh {
            if let Some(cached) = self.inner.jwks.read().await.as_ref() {
                if cached.fetched_at.elapsed() < JWKS_TTL {
                    return Ok(cached.value.clone());
                }
            }
        }
        let _guard = self.inner.refresh_lock.lock().await;
        let cache_max_age = if force_refresh { UNKNOWN_KID_REFRESH_COOLDOWN } else { JWKS_TTL };
        if let Some(cached) = self.inner.jwks.read().await.as_ref() {
            if cached.fetched_at.elapsed() < cache_max_age {
                return Ok(cached.value.clone());
            }
        }
        let response = self.inner.client.get(self.inner.jwks_url.clone()).send().await
            .map_err(|_| AuthenticationError::VerifierUnavailable)?;
        if !response.status().is_success() || response.url().scheme() != "https" {
            return Err(AuthenticationError::VerifierUnavailable);
        }
        let bytes = read_bounded_body(response, JWKS_MAX_BYTES).await
            .map_err(|_| AuthenticationError::VerifierUnavailable)?;
        let value: Value = serde_json::from_slice(&bytes)
            .map_err(|_| AuthenticationError::VerifierUnavailable)?;
        match value.get("keys").and_then(Value::as_array) {
            Some(keys) if !keys.is_empty() && keys.len() <= 100 => {}
            _ => return Err(AuthenticationError::VerifierUnavailable),
        }
        *self.inner.jwks.write().await = Some(CachedJwks { value: value.clone(), fetched_at: Instant::now() });
        Ok(value)
    }
}

#[async_trait]
impl BearerIdentityVerifier for OidcBearerVerifier {
    async fn authenticate_bearer(&self, token: &str) -> Result<VerifiedIdentity, AuthenticationError> {
        if token.is_empty() || token.len() > TOKEN_MAX_BYTES {
            return Err(AuthenticationError::InvalidCredential);
        }
        let header = decode_header(token).map_err(|_| AuthenticationError::InvalidCredential)?;
        if !algorithm_is_allowed(header.alg) {
            return Err(AuthenticationError::InvalidCredential);
        }
        if header.kid.as_deref().filter(|value| !value.is_empty()).is_none() {
            return Err(AuthenticationError::InvalidCredential);
        }
        let jwks = self.load_jwks(false).await?;
        match verify_with_jwks(token, &jwks, &self.inner.issuer, &self.inner.audience) {
            Ok(identity) => Ok(identity),
            Err(TokenValidationError::UnknownKey) => {
                // A single forced refresh supports signing-key rotation. Never
                // accept a token based on stale or token-supplied key material.
                let refreshed = self.load_jwks(true).await?;
                verify_with_jwks(token, &refreshed, &self.inner.issuer, &self.inner.audience)
                    .map_err(|_| AuthenticationError::InvalidCredential)
            }
            Err(TokenValidationError::Invalid) => Err(AuthenticationError::InvalidCredential),
        }
    }
}

#[derive(Debug)]
struct BodyReadError;

async fn read_bounded_body(mut response: reqwest::Response, max_bytes: usize) -> Result<Vec<u8>, BodyReadError> {
    if response.content_length().is_some_and(|length| length > max_bytes as u64) {
        return Err(BodyReadError);
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| BodyReadError)? {
        if body.len().saturating_add(chunk.len()) > max_bytes {
            return Err(BodyReadError);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn validate_https_url(value: &str) -> Option<Url> {
    let parsed = Url::parse(value).ok()?;
    if parsed.scheme() != "https" || parsed.host_str().is_none()
        || !parsed.username().is_empty() || parsed.password().is_some()
        || parsed.query().is_some() || parsed.fragment().is_some()
    {
        return None;
    }
    Some(parsed)
}

fn algorithm_is_allowed(algorithm: Algorithm) -> bool {
    matches!(
        algorithm,
        Algorithm::RS256 | Algorithm::RS384 | Algorithm::RS512
            | Algorithm::PS256 | Algorithm::PS384 | Algorithm::PS512
            | Algorithm::ES256 | Algorithm::ES384
    )
}

fn algorithm_name(algorithm: Algorithm) -> &'static str {
    match algorithm {
        Algorithm::RS256 => "RS256",
        Algorithm::RS384 => "RS384",
        Algorithm::RS512 => "RS512",
        Algorithm::PS256 => "PS256",
        Algorithm::PS384 => "PS384",
        Algorithm::PS512 => "PS512",
        Algorithm::ES256 => "ES256",
        Algorithm::ES384 => "ES384",
        _ => "",
    }
}

#[derive(Debug, Deserialize)]
struct AccessTokenClaims {
    iss: String,
    sub: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TokenValidationError { UnknownKey, Invalid }

fn verify_with_jwks(
    token: &str,
    jwks: &Value,
    expected_issuer: &str,
    expected_audience: &str,
) -> Result<VerifiedIdentity, TokenValidationError> {
    let header = decode_header(token).map_err(|_| TokenValidationError::Invalid)?;
    if !algorithm_is_allowed(header.alg) {
        return Err(TokenValidationError::Invalid);
    }
    // Verification keys come only from the configured issuer JWKS, never from JWT headers.
    if header.jku.is_some() || header.jwk.is_some() || header.x5u.is_some()
        || header.x5c.is_some() || header.x5t.is_some() || header.x5t_s256.is_some()
    {
        return Err(TokenValidationError::Invalid);
    }
    if matches!(header.typ.as_deref(), Some(typ) if typ != "JWT" && typ != "at+jwt") {
        return Err(TokenValidationError::Invalid);
    }
    let kid = header.kid.as_deref().filter(|value| !value.is_empty())
        .ok_or(TokenValidationError::Invalid)?;
    let keys = jwks.get("keys").and_then(Value::as_array).ok_or(TokenValidationError::Invalid)?;
    let matching: Vec<&Value> = keys.iter()
        .filter(|key| key.get("kid").and_then(Value::as_str) == Some(kid))
        .collect();
    if matching.is_empty() {
        return Err(TokenValidationError::UnknownKey);
    }
    if matching.len() != 1 {
        return Err(TokenValidationError::Invalid);
    }
    let key = matching[0];
    let expected_kty = if matches!(header.alg, Algorithm::ES256 | Algorithm::ES384) { "EC" } else { "RSA" };
    if key.get("kty").and_then(Value::as_str) != Some(expected_kty) {
        return Err(TokenValidationError::Invalid);
    }
    if let Some(key_use) = key.get("use").and_then(Value::as_str) {
        if key_use != "sig" { return Err(TokenValidationError::Invalid); }
    }
    if let Some(key_ops) = key.get("key_ops") {
        let operations = key_ops.as_array().ok_or(TokenValidationError::Invalid)?;
        if !operations.iter().any(|operation| operation.as_str() == Some("verify")) {
            return Err(TokenValidationError::Invalid);
        }
    }
    if let Some(key_algorithm) = key.get("alg").and_then(Value::as_str) {
        if key_algorithm != algorithm_name(header.alg) {
            return Err(TokenValidationError::Invalid);
        }
    }
    let jwk: Jwk = serde_json::from_value(key.clone()).map_err(|_| TokenValidationError::Invalid)?;
    let decoding_key = DecodingKey::from_jwk(&jwk).map_err(|_| TokenValidationError::Invalid)?;
    let mut validation = Validation::new(header.alg);
    validation.set_issuer(&[expected_issuer]);
    validation.set_audience(&[expected_audience]);
    validation.set_required_spec_claims(&["exp", "iss", "aud", "sub"]);
    validation.validate_nbf = true;
    validation.leeway = CLOCK_LEEWAY_SECONDS;
    let data = decode::<AccessTokenClaims>(token, &decoding_key, &validation)
        .map_err(|_| TokenValidationError::Invalid)?;
    if data.claims.iss != expected_issuer || data.claims.sub.trim().is_empty() {
        return Err(TokenValidationError::Invalid);
    }
    VerifiedIdentity::new(data.claims.iss, data.claims.sub).map_err(|_| TokenValidationError::Invalid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jsonwebtoken::{encode, EncodingKey, Header};

    const TEST_PRIVATE_KEY: &str = r#"-----BEGIN PRIVATE KEY-----
MIIEvAIBADANBgkqhkiG9w0BAQEFAASCBKYwggSiAgEAAoIBAQC1bud7fVotXC58
qv13Hq99od0lPMzMuF9ZSDTvzSskNRgT6ktDvcOZsbxAdFJLnNWQ9WVLVft5Apo4
pr3EZslfqmGmI64cJZokY2cmTJgmSOqXayeRLT14xbO9/bUH3X4tiTuPlWjkoxLE
sO3m6gbqaP9kyiGpLhBQ5onLb9lVy1Hl4F1G9I42ynG5qgtth39WiIH2SJxAc5BJ
CpgotPU7DM3P4CFkikKfPr31HACxfgVW80rkg5RS/r+A2sjd0KMyNJ/o9VmquMV0
AC2aubP60/qqzDavQOgbTMn16Sa6Qi8KFFqY+gn0UUdabtNsSDrD7D0rBiFwf0y6
p7+h4/zDAgMBAAECggEAEYpnVskHrtr6o5Lkbl/JF5xOhQsbwa8RiNAyTfzH7vgz
G7nLDQGLp5BHYvPcAPNoslsHMAFgDpLx1ghI0HQfg+A1EJrielYoUNxLXKiLDSh/
haQWbzKwfryeY//jQJ9pU32xBHCtc21QozN3zJtTj9YW2uev2WtaqHehWsm1eVXE
3J/Vpm7pJ4div6nWWEuYj8NUcdJH7RVzViiIvWWmowuVz/KyTiY8AQmlvAnN8MUA
2m+XrF9ai6QgyFeNHDRMbTbcjGtaL/Fq6azoKUP2SaJjcmFhD4dnHs9Uy98PNwHr
HvL3tDsBmGq2xKkhIQ6Nca46MVAKbPgeRSxDOK+wAQKBgQDy7fFsCqMUgXs0Qv86
8SjpkyHC/scCblSptCHT8MCrFSaiO7c87kNfQE0GSJDUVNmCn4SO2dL1ktLhyd/n
rwt9eja9C9CA1wQlt9TuiqgpKpmz4DoJQmyJ7oNbbQAlj61Fx6HR6juhtyd2RgFm
RmazZOF0n8RQuHd7jhFGr0NhIQKBgQC/MezpOYxSA4KKwSYL39i7chzhBXTsmAt9
YqbfIWSci03kpeq9o9SzPRmGUB4p/slLJKrFQVsB3KtdNf8vQNBvWsSaU8YyOqvI
A5xNrpvnWt3zNGVurm1Ps6MlCBugmRTTPqVV969NmHbHaHjUK7ZGtyLeitf3oKev
qt6Jjk7NYwKBgGK2696SZ/hiMTVocBx8eLqJbjO1ohrLyJ15NDHSaAhdPOi5yVj6
HOhs0Z/XBvsxS3234n7F5uKheg4EIXcc+1dOvUWOsnhYZzgIfn88Wt73j6O3Xv36
Pu7BvCD/pwqcWrW7THdnbjnlmiSGh/UOcJc/TBo+/eArRWowrbaCa6fhAoGAMcCu
I6qkBxt+tti4K9LeNTjmpu+ik4alRsWLIvkvk0T0yhEa2qptSQ8XO0pR7x+sBe/O
uHHfWsavmRvaAdPd6Xw3OOmf46Y82VmHLPfI/hU5OHZkBr9BFsJqK9LGTa5IKwhc
QdioN4r7LbzT5HJThmdVnY+Hz5pwyFewfR8ZBn0CgYAuqZtD0yLP7SMmrqj6Gj4J
IAjtN0AWsePJwGo26X+H/CvJJW+5KKm/JG0v3PYZXW/9VO69hF9zOCrP6WrP8hfQ
78AzPQOk2oq7AyzIsuWwjRKumpthkBMDLTFJD802nuDcOgrBvygJcuH9pAeaoa5i
33JiEQpYIPArw+OAu+aT9w==
-----END PRIVATE KEY-----"#;

    const TEST_N: &str = "tW7ne31aLVwufKr9dx6vfaHdJTzMzLhfWUg0780rJDUYE-pLQ73DmbG8QHRSS5zVkPVlS1X7eQKaOKa9xGbJX6phpiOuHCWaJGNnJkyYJkjql2snkS09eMWzvf21B91-LYk7j5Vo5KMSxLDt5uoG6mj_ZMohqS4QUOaJy2_ZVctR5eBdRvSONspxuaoLbYd_VoiB9kicQHOQSQqYKLT1OwzNz-AhZIpCnz699RwAsX4FVvNK5IOUUv6_gNrI3dCjMjSf6PVZqrjFdAAtmrmz-tP6qsw2r0DoG0zJ9ekmukIvChRamPoJ9FFHWm7TbEg6w-w9KwYhcH9Muqe_oeP8ww";

    fn jwks() -> Value {
        serde_json::json!({"keys":[{
            "kty":"RSA","kid":"test-key-1","use":"sig","key_ops":["verify"],"alg":"RS256",
            "n":TEST_N,"e":"AQAB"
        }]})
    }

    fn token(issuer: &str, audience: &str, exp: u64, nbf: Option<u64>) -> String {
        #[derive(serde::Serialize)]
        struct Claims<'a> { iss: &'a str, sub: &'a str, aud: &'a str, exp: u64, #[serde(skip_serializing_if="Option::is_none")] nbf: Option<u64> }
        let claims = Claims { iss:issuer, sub:"subject-42", aud:audience, exp, nbf };
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some("test-key-1".into());
        encode(&header, &claims, &EncodingKey::from_rsa_pem(TEST_PRIVATE_KEY.as_bytes()).unwrap()).unwrap()
    }

    #[test]
    fn accepts_a_valid_signature_and_exact_issuer_and_audience() {
        let token = token("https://issuer.example", "billion-api", jsonwebtoken::get_current_timestamp()+300, None);
        let identity = verify_with_jwks(&token, &jwks(), "https://issuer.example", "billion-api").unwrap();
        assert_eq!(identity.issuer(), "https://issuer.example");
        assert_eq!(identity.subject(), "subject-42");
    }

    #[test]
    fn rejects_wrong_issuer_audience_expiry_and_not_before() {
        let now = jsonwebtoken::get_current_timestamp();
        let valid = token("https://issuer.example", "billion-api", now+300, None);
        assert_eq!(verify_with_jwks(&valid, &jwks(), "https://other.example", "billion-api"), Err(TokenValidationError::Invalid));
        assert_eq!(verify_with_jwks(&valid, &jwks(), "https://issuer.example", "other-api"), Err(TokenValidationError::Invalid));
        let expired = token("https://issuer.example", "billion-api", now.saturating_sub(120), None);
        assert_eq!(verify_with_jwks(&expired, &jwks(), "https://issuer.example", "billion-api"), Err(TokenValidationError::Invalid));
        let not_yet_valid = token("https://issuer.example", "billion-api", now+300, Some(now+120));
        assert_eq!(verify_with_jwks(&not_yet_valid, &jwks(), "https://issuer.example", "billion-api"), Err(TokenValidationError::Invalid));
    }

    #[test]
    fn rejects_unknown_or_ambiguous_keys_and_key_usage_mismatch() {
        let valid = token("https://issuer.example", "billion-api", jsonwebtoken::get_current_timestamp()+300, None);
        let mut missing = jwks();
        missing["keys"][0]["kid"] = Value::String("rotated-key".into());
        assert_eq!(verify_with_jwks(&valid, &missing, "https://issuer.example", "billion-api"), Err(TokenValidationError::UnknownKey));
        let mut duplicate = jwks();
        let duplicate_key = duplicate["keys"][0].clone();
        duplicate["keys"].as_array_mut().unwrap().push(duplicate_key);
        assert_eq!(verify_with_jwks(&valid, &duplicate, "https://issuer.example", "billion-api"), Err(TokenValidationError::Invalid));
        let mut wrong_use = jwks();
        wrong_use["keys"][0]["use"] = Value::String("enc".into());
        assert_eq!(verify_with_jwks(&valid, &wrong_use, "https://issuer.example", "billion-api"), Err(TokenValidationError::Invalid));
    }

    #[test]
    fn rejects_symmetric_algorithms_and_missing_key_id() {
        let mut no_kid_header = Header::new(Algorithm::RS256);
        let no_kid_token = encode(&no_kid_header, &serde_json::json!({"iss":"https://issuer.example","sub":"x","aud":"billion-api","exp":jsonwebtoken::get_current_timestamp()+300}), &EncodingKey::from_rsa_pem(TEST_PRIVATE_KEY.as_bytes()).unwrap()).unwrap();
        assert_eq!(verify_with_jwks(&no_kid_token, &jwks(), "https://issuer.example", "billion-api"), Err(TokenValidationError::Invalid));
        no_kid_header.kid = Some("test-key-1".into());
        no_kid_header.jku = Some("https://attacker.example/jwks".into());
        let remote_key_token = encode(&no_kid_header, &serde_json::json!({"iss":"https://issuer.example","sub":"x","aud":"billion-api","exp":jsonwebtoken::get_current_timestamp()+300}), &EncodingKey::from_rsa_pem(TEST_PRIVATE_KEY.as_bytes()).unwrap()).unwrap();
        assert_eq!(verify_with_jwks(&remote_key_token, &jwks(), "https://issuer.example", "billion-api"), Err(TokenValidationError::Invalid));
        let mut header = Header::new(Algorithm::HS256);
        header.kid = Some("test-key-1".into());
        let token = encode(&header, &serde_json::json!({"iss":"https://issuer.example","sub":"x","aud":"billion-api","exp":jsonwebtoken::get_current_timestamp()+300}), &EncodingKey::from_secret(b"not-a-production-secret")).unwrap();
        assert_eq!(verify_with_jwks(&token, &jwks(), "https://issuer.example", "billion-api"), Err(TokenValidationError::Invalid));
    }

    #[test]
    fn only_https_discovery_and_jwks_urls_are_accepted() {
        assert!(validate_https_url("http://issuer.example/.well-known/openid-configuration").is_none());
        assert!(validate_https_url("https://issuer.example/.well-known/openid-configuration").is_some());
        assert!(validate_https_url("https://user:pass@issuer.example/keys").is_none());
    }
}
