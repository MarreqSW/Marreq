use rocket::form::{Form, FromForm};
use rocket::http::{Header, Status};
use rocket::response::Redirect;
use rocket::response::content::RawHtml;
use rocket::serde::json::{Json, json};
use rocket::{Request, Response};
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::api::guards::OptionalSessionUser;
use crate::api::prelude::*;
use crate::auth::delegated::{self, AuthorizeRequest, DelegatedOAuthError, SCOPES};
use crate::auth::guards::SessionUser;
use crate::repository::DelegatedOAuthRepository;
use crate::repository::LogRepository;

fn issuer() -> String {
    crate::config::AppConfig::current()
        .public_base_url
        .trim_end_matches('/')
        .to_owned()
}
fn resource() -> String {
    crate::config::AppConfig::current()
        .mcp_public_url
        .trim_end_matches('/')
        .to_owned()
}
fn oauth_error(error: DelegatedOAuthError) -> ApiError {
    match error {
        DelegatedOAuthError::InvalidClient | DelegatedOAuthError::AccessDenied => {
            ApiError::Unauthorized(error.to_string())
        }
        DelegatedOAuthError::InvalidScope
        | DelegatedOAuthError::InvalidTarget
        | DelegatedOAuthError::InvalidGrant
        | DelegatedOAuthError::InvalidRequest => ApiError::BadRequest(error.to_string()),
        DelegatedOAuthError::Repository(_) => {
            ApiError::Internal("delegated authorization unavailable".into())
        }
    }
}

#[derive(Debug, serde::Serialize)]
#[serde(crate = "rocket::serde")]
pub struct OAuthProtocolError {
    error: String,
}
impl OAuthProtocolError {
    fn new(error: impl Into<String>) -> Self {
        Self {
            error: error.into(),
        }
    }
}
impl<'r> rocket::response::Responder<'r, 'static> for OAuthProtocolError {
    fn respond_to(self, request: &'r Request<'_>) -> rocket::response::Result<'static> {
        let status = match self.error.as_str() {
            "invalid_client" => Status::Unauthorized,
            "temporarily_unavailable" => Status::ServiceUnavailable,
            _ => Status::BadRequest,
        };
        Response::build_from(Json(self).respond_to(request)?)
            .status(status)
            .ok()
    }
}

pub struct OAuthRegistrationRateLimiter(Mutex<HashMap<IpAddr, Vec<Instant>>>);
impl OAuthRegistrationRateLimiter {
    pub fn new() -> Self {
        Self(Mutex::new(HashMap::new()))
    }
    fn allow(&self, ip: IpAddr) -> bool {
        let Ok(mut entries) = self.0.lock() else {
            return false;
        };
        let now = Instant::now();
        let attempts = entries.entry(ip).or_default();
        attempts.retain(|at| now.duration_since(*at) < Duration::from_secs(3600));
        if attempts.len() >= 20 {
            return false;
        }
        attempts.push(now);
        true
    }
}
impl Default for OAuthRegistrationRateLimiter {
    fn default() -> Self {
        Self::new()
    }
}
fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[get("/.well-known/oauth-authorization-server")]
pub fn authorization_server_metadata() -> Json<serde_json::Value> {
    let base = issuer();
    Json(
        json!({ "issuer": base, "authorization_endpoint": format!("{base}/oauth/authorize"), "token_endpoint": format!("{base}/oauth/token"), "registration_endpoint": format!("{base}/oauth/register"), "response_types_supported": ["code"], "grant_types_supported": ["authorization_code", "refresh_token"], "code_challenge_methods_supported": ["S256"], "scopes_supported": SCOPES, "token_endpoint_auth_methods_supported": ["none"], "authorization_response_iss_parameter_supported": true }),
    )
}

#[get("/.well-known/oauth-protected-resource")]
pub fn protected_resource_metadata() -> Json<serde_json::Value> {
    Json(
        json!({ "resource": resource(), "authorization_servers": [issuer()], "scopes_supported": SCOPES, "bearer_methods_supported": ["header"] }),
    )
}

#[get("/.well-known/oauth-protected-resource/mcp")]
pub fn protected_resource_metadata_mcp() -> Json<serde_json::Value> {
    protected_resource_metadata()
}

#[derive(serde::Deserialize)]
#[serde(crate = "rocket::serde")]
pub struct RegistrationRequest {
    client_name: String,
    redirect_uris: Vec<String>,
}

#[post("/oauth/register", format = "json", data = "<body>")]
pub fn register(
    body: Json<RegistrationRequest>,
    state: &State<AppState>,
    limiter: &State<OAuthRegistrationRateLimiter>,
    client_ip: Option<IpAddr>,
) -> Result<(Status, Json<serde_json::Value>), OAuthProtocolError> {
    if client_ip.is_some_and(|ip| !limiter.allow(ip)) {
        return Err(OAuthProtocolError::new("temporarily_unavailable"));
    }
    let mut repo = state
        .try_repo_write()
        .map_err(|_| OAuthProtocolError::new("temporarily_unavailable"))?;
    let client =
        delegated::register_client(&mut *repo, &body.client_name, body.redirect_uris.clone())
            .map_err(|error| OAuthProtocolError::new(error.to_string()))?;
    Ok((
        Status::Created,
        Json(
            json!({ "client_id": client.client_id, "client_name": client.name, "redirect_uris": client.redirect_uris, "token_endpoint_auth_method": "none" }),
        ),
    ))
}

#[derive(FromForm)]
pub struct AuthorizeQuery {
    response_type: String,
    client_id: String,
    redirect_uri: String,
    scope: String,
    state: String,
    code_challenge: String,
    code_challenge_method: String,
    resource: String,
}

fn checked_request<R: DelegatedOAuthRepository>(
    repo: &R,
    q: &AuthorizeQuery,
) -> Result<(crate::models::OAuthClient, Vec<String>), ApiError> {
    if q.response_type != "code" || q.code_challenge_method != "S256" || q.resource != resource() {
        return Err(ApiError::BadRequest("invalid_request".into()));
    }
    let client = repo
        .get_oauth_client(&q.client_id)
        .map_err(|_| ApiError::Unauthorized("invalid_client".into()))?;
    let redirects = client
        .redirect_uris
        .as_array()
        .ok_or_else(|| ApiError::BadRequest("invalid_client".into()))?;
    if !redirects
        .iter()
        .any(|v| v.as_str() == Some(q.redirect_uri.as_str()))
    {
        return Err(ApiError::BadRequest("invalid redirect_uri".into()));
    }
    let scopes = q
        .scope
        .split_whitespace()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    if scopes.is_empty() || scopes.iter().any(|s| !SCOPES.contains(&s.as_str())) {
        return Err(ApiError::BadRequest("invalid_scope".into()));
    }
    Ok((client, scopes))
}

fn authorization_return_path(query: &AuthorizeQuery) -> String {
    let mut url =
        url::Url::parse("http://localhost/oauth/authorize").expect("fixed continuation URL");
    url.query_pairs_mut()
        .append_pair("response_type", &query.response_type)
        .append_pair("client_id", &query.client_id)
        .append_pair("redirect_uri", &query.redirect_uri)
        .append_pair("scope", &query.scope)
        .append_pair("state", &query.state)
        .append_pair("code_challenge", &query.code_challenge)
        .append_pair("code_challenge_method", &query.code_challenge_method)
        .append_pair("resource", &query.resource);
    format!("{}?{}", url.path(), url.query().unwrap_or_default())
}

/// Where the browser goes after consent, for the user to judge: the host and any
/// port. `url` has already dropped tricks such as `https://bank.example@evil.example`
/// and writes non-ASCII hosts in punycode.
fn redirect_destination(redirect_uri: &str) -> String {
    let Some((url, host)) = url::Url::parse(redirect_uri)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned).map(|host| (url, host)))
    else {
        return "an unknown address".into();
    };
    let address = match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host,
    };
    if url.scheme() == "http" {
        // Registration accepts plain HTTP only for loopback addresses.
        format!("{address} (an application on this computer)")
    } else {
        address
    }
}

/// Page for a request with a registered redirect URI that is otherwise invalid.
/// Anyone can register a client, so Marreq must not send the browser to its
/// address on its own: the user follows the link, which carries the OAuth error.
fn invalid_request_page(mut redirect: url::Url, code: &str, state: &str) -> String {
    let destination = redirect_destination(redirect.as_str());
    redirect
        .query_pairs_mut()
        .append_pair("error", code)
        .append_pair("state", state)
        .append_pair("iss", &issuer());
    format!(
        r#"<!doctype html><html><head><meta charset="utf-8"><title>Invalid authorization request</title></head><body><main><h1>Invalid authorization request</h1><p>The application sent a request that Marreq cannot accept (<code>{code}</code>). No access was given.</p><p><a href="{href}" rel="noreferrer">Return to {destination}</a></p></main></body></html>"#,
        code = escape(code),
        href = escape(redirect.as_str()),
        destination = escape(&destination),
    )
}

#[get("/oauth/authorize?<query..>")]
pub fn authorize_page(
    query: AuthorizeQuery,
    user: OptionalSessionUser,
    state: &State<AppState>,
    cookies: &rocket::http::CookieJar<'_>,
) -> ApiResult<AuthorizePageResponse> {
    let repo = state
        .try_repo_read()
        .map_err(|_| ApiError::Internal("repository unavailable".into()))?;
    let (client, scopes) = match checked_request(&*repo, &query) {
        Ok(value) => value,
        Err(error) => {
            let trusted_redirect = repo
                .get_oauth_client(&query.client_id)
                .ok()
                .and_then(|client| client.redirect_uris.as_array().cloned())
                .is_some_and(|redirects| {
                    redirects
                        .iter()
                        .any(|value| value.as_str() == Some(query.redirect_uri.as_str()))
                });
            if !trusted_redirect {
                return Err(error);
            }
            let url = url::Url::parse(&query.redirect_uri)
                .map_err(|_| ApiError::BadRequest("invalid redirect_uri".into()))?;
            let code = match error.message() {
                "invalid_scope" => "invalid_scope",
                _ => "invalid_request",
            };
            return Ok(AuthorizePageResponse::Invalid(RawHtml(
                invalid_request_page(url, code, &query.state),
            )));
        }
    };
    // The login returns here with the complete request, and the user then
    // decides on exactly what the consent page shows.
    let Some(user) = user.0 else {
        let return_to = authorization_return_path(&query);
        return Ok(AuthorizePageResponse::Login(Box::new(Redirect::to(
            format!("/login?return_to={}", urlencoding::encode(&return_to)),
        ))));
    };
    let csrf = crate::auth::csrf::get_or_create_csrf_token(cookies);
    let hidden = [
        ("client_id", query.client_id.as_str()),
        ("redirect_uri", query.redirect_uri.as_str()),
        ("scope", query.scope.as_str()),
        ("state", query.state.as_str()),
        ("code_challenge", query.code_challenge.as_str()),
        ("resource", query.resource.as_str()),
    ]
    .iter()
    .map(|(n, v)| {
        format!(
            r#"<input type="hidden" name="{}" value="{}">"#,
            n,
            escape(v)
        )
    })
    .collect::<String>();
    let capabilities = scopes
        .iter()
        .map(|scope| match scope.as_str() {
            "configuration:write" => "<li>Create and update project categories and applicability values (configuration:write)</li>".into(),
            _ => format!("<li>{}</li>", escape(scope)),
        })
        .collect::<String>();
    let csp = consent_csp(&query.redirect_uri);
    Ok(AuthorizePageResponse::Consent(
        RawHtml(format!(
            r#"<!doctype html><html><head><meta charset="utf-8"><title>Authorize {name}</title></head><body><main><h1>Authorize {name}</h1><p>This name is registered metadata; the application's identity has not been independently verified.</p><p>If you allow it, access is sent to <strong>{destination}</strong>. Continue only if you recognise that address.</p><p>Signed in as <strong>{user}</strong></p><p>This application requests:</p><ul>{capabilities}</ul><form method="post" action="/oauth/authorize">{hidden}<input type="hidden" name="csrf" value="{csrf}"><button name="decision" value="allow">Allow</button><button name="decision" value="deny">Deny</button></form></main></body></html>"#,
            name = escape(&client.name),
            destination = escape(&redirect_destination(&query.redirect_uri)),
            user = escape(&user.username),
            capabilities = capabilities,
            hidden = hidden,
            csrf = escape(&csrf)
        )),
        csp,
    ))
}

/// The global CSP with the client's callback origin added to `form-action`.
/// Browsers apply `form-action` to the redirect that follows the consent POST,
/// so `'self'` alone silently drops the 303 to a registered `redirect_uri`.
fn consent_csp(redirect_uri: &str) -> Header<'static> {
    let origin = url::Url::parse(redirect_uri)
        .map(|url| url.origin())
        .ok()
        .filter(url::Origin::is_tuple)
        .map(|origin| origin.ascii_serialization())
        // Legal in a host name, but separators in a policy.
        .filter(|origin| !origin.contains([';', ',']));
    let value = match origin {
        Some(origin) => crate::fairings::security_headers::CSP_VALUE.replace(
            "form-action 'self'",
            &format!("form-action 'self' {origin}"),
        ),
        None => crate::fairings::security_headers::CSP_VALUE.to_string(),
    };
    Header::new("Content-Security-Policy", value)
}

#[derive(rocket::response::Responder)]
pub enum AuthorizePageResponse {
    Consent(RawHtml<String>, Header<'static>),
    #[response(status = 400)]
    Invalid(RawHtml<String>),
    Login(Box<Redirect>),
}

#[derive(FromForm)]
pub struct ConsentForm {
    client_id: String,
    redirect_uri: String,
    scope: String,
    state: String,
    code_challenge: String,
    resource: String,
    decision: String,
}

#[post("/oauth/authorize", data = "<form>")]
pub fn authorize_decision(
    form: Form<ConsentForm>,
    user: SessionUser,
    state: &State<AppState>,
) -> ApiResult<Redirect> {
    let form = form.into_inner();
    let query = AuthorizeQuery {
        response_type: "code".into(),
        client_id: form.client_id.clone(),
        redirect_uri: form.redirect_uri.clone(),
        scope: form.scope.clone(),
        state: form.state.clone(),
        code_challenge: form.code_challenge.clone(),
        code_challenge_method: "S256".into(),
        resource: form.resource.clone(),
    };
    {
        let repo = state
            .try_repo_read()
            .map_err(|_| ApiError::Internal("repository unavailable".into()))?;
        checked_request(&*repo, &query)?;
    }
    let mut url = url::Url::parse(&form.redirect_uri)
        .map_err(|_| ApiError::BadRequest("invalid redirect_uri".into()))?;
    if form.decision != "allow" {
        url.query_pairs_mut()
            .append_pair("error", "access_denied")
            .append_pair("state", &form.state)
            .append_pair("iss", &issuer());
        return Ok(Redirect::to(url.to_string()));
    }
    let scopes = form.scope.split_whitespace().map(str::to_owned).collect();
    let audit_client_id = form.client_id.clone();
    let audit_resource = form.resource.clone();
    let mut repo = state
        .try_repo_write()
        .map_err(|_| ApiError::Internal("repository unavailable".into()))?;
    let code = delegated::authorize(
        &mut *repo,
        user.id,
        AuthorizeRequest {
            client_id: form.client_id,
            redirect_uri: form.redirect_uri,
            scopes,
            resource: form.resource,
            code_challenge: form.code_challenge,
        },
        &resource(),
        chrono::Utc::now().naive_utc(),
    )
    .map_err(oauth_error)?;
    let _ = repo.insert_log(&crate::models::NewLog {
        user_id: user.id,
        action_type: "OAUTH_GRANT_CREATED".into(),
        entity_type: "OAUTH_GRANT".into(),
        entity_id: None,
        project_id: None,
        old_values: None,
        new_values: Some(json!({"client_id": audit_client_id, "scopes": form.scope.split_whitespace().collect::<Vec<_>>(), "resource": audit_resource}).to_string()),
        description: Some("Delegated application authorized".into()),
        ip_address: None,
        user_agent: None,
    });
    url.query_pairs_mut()
        .append_pair("code", &code)
        .append_pair("state", &form.state)
        .append_pair("iss", &issuer());
    Ok(Redirect::to(url.to_string()))
}

#[derive(FromForm)]
pub struct TokenForm {
    grant_type: String,
    code: Option<String>,
    redirect_uri: Option<String>,
    client_id: String,
    code_verifier: Option<String>,
    refresh_token: Option<String>,
    resource: String,
}

#[post("/oauth/token", data = "<form>")]
pub fn token(
    form: Form<TokenForm>,
    state: &State<AppState>,
) -> Result<Json<delegated::TokenResponse>, OAuthProtocolError> {
    let form = form.into_inner();
    let now = chrono::Utc::now().naive_utc();
    let mut repo = state
        .try_repo_write()
        .map_err(|_| OAuthProtocolError::new("temporarily_unavailable"))?;
    let response = match form.grant_type.as_str() {
        "authorization_code" => delegated::exchange_code(
            &mut *repo,
            form.code
                .as_deref()
                .ok_or_else(|| OAuthProtocolError::new("invalid_request"))?,
            form.code_verifier
                .as_deref()
                .ok_or_else(|| OAuthProtocolError::new("invalid_request"))?,
            &form.client_id,
            form.redirect_uri
                .as_deref()
                .ok_or_else(|| OAuthProtocolError::new("invalid_request"))?,
            &form.resource,
            now,
        ),
        "refresh_token" => delegated::refresh(
            &mut *repo,
            form.refresh_token
                .as_deref()
                .ok_or_else(|| OAuthProtocolError::new("invalid_request"))?,
            &form.client_id,
            &form.resource,
            now,
        ),
        _ => return Err(OAuthProtocolError::new("unsupported_grant_type")),
    }
    .map_err(|error| OAuthProtocolError::new(error.to_string()))?;
    Ok(Json(response))
}

#[get("/api/oauth/grants")]
pub fn grants(user: SessionUser, state: &State<AppState>) -> ApiResult<Json<serde_json::Value>> {
    let repo = state
        .try_repo_read()
        .map_err(|_| ApiError::Internal("repository unavailable".into()))?;
    let rows = repo
        .list_oauth_grants(user.id)
        .map_err(|_| ApiError::Internal("repository unavailable".into()))?;
    Ok(Json(
        json!({ "grants": rows.into_iter().map(|(g,c)| json!({"id":g.id,"application_name":c.name,"scopes":g.scopes,"created_at":g.created_at,"last_used_at":g.last_used_at})).collect::<Vec<_>>() }),
    ))
}

#[delete("/api/oauth/grants/<id>")]
pub fn revoke_grant(id: i32, user: SessionUser, state: &State<AppState>) -> ApiResult<Status> {
    let mut repo = state
        .try_repo_write()
        .map_err(|_| ApiError::Internal("repository unavailable".into()))?;
    if repo
        .revoke_oauth_grant(id, user.id, chrono::Utc::now().naive_utc())
        .map_err(|_| ApiError::Internal("repository unavailable".into()))?
    {
        let _ = repo.insert_log(&crate::models::NewLog {
            user_id: user.id,
            action_type: "OAUTH_GRANT_REVOKED".into(),
            entity_type: "OAUTH_GRANT".into(),
            entity_id: Some(id),
            project_id: None,
            old_values: None,
            new_values: None,
            description: Some("Delegated application revoked".into()),
            ip_address: None,
            user_agent: None,
        });
        Ok(Status::NoContent)
    } else {
        Err(ApiError::NotFound("grant not found".into()))
    }
}

/// OAuth and well-known routes with declared access policies.
pub fn routes_with_policies() -> Vec<(super::RoutePolicy, rocket::Route)> {
    let mut r = Vec::new();
    r.extend(super::classify(
        super::RoutePolicy::Public,
        routes![
            authorization_server_metadata,
            protected_resource_metadata,
            protected_resource_metadata_mcp,
            register,
            authorize_page,
            token,
        ],
    ));
    r.extend(super::classify(
        super::RoutePolicy::Authenticated,
        routes![authorize_decision, grants, revoke_grant],
    ));
    r
}

pub fn routes() -> Vec<rocket::Route> {
    routes_with_policies()
        .into_iter()
        .map(|(_, route)| route)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn login_continuation_preserves_the_complete_authorization_request() {
        let query = AuthorizeQuery {
            response_type: "code".into(),
            client_id: "client".into(),
            redirect_uri: "https://client.example/callback".into(),
            scope: "projects:read requirements:read".into(),
            state: "opaque-state".into(),
            code_challenge: "a".repeat(43),
            code_challenge_method: "S256".into(),
            resource: "https://marreq.example/mcp".into(),
        };
        let url = url::Url::parse(&format!(
            "http://localhost{}",
            authorization_return_path(&query)
        ))
        .unwrap();
        let values = url
            .query_pairs()
            .collect::<std::collections::HashMap<_, _>>();
        assert_eq!(values.get("client_id").map(|v| v.as_ref()), Some("client"));
        assert_eq!(
            values.get("state").map(|v| v.as_ref()),
            Some("opaque-state")
        );
        assert_eq!(
            values.get("redirect_uri").map(|v| v.as_ref()),
            Some("https://client.example/callback")
        );
        assert_eq!(
            values.get("resource").map(|v| v.as_ref()),
            Some("https://marreq.example/mcp")
        );
        assert_eq!(values.get("code_challenge").map(|v| v.len()), Some(43));
    }

    #[test]
    fn destination_is_the_real_host() {
        for (uri, expected) in [
            ("https://client.example/callback?x=1", "client.example"),
            ("https://client.example:8443/cb", "client.example:8443"),
            ("https://bank.example@evil.example/cb", "evil.example"),
            ("https://bаnk.example/cb", "xn--bnk-6cd.example"),
            (
                "http://localhost:3118/callback",
                "localhost:3118 (an application on this computer)",
            ),
            ("not a url", "an unknown address"),
        ] {
            assert_eq!(redirect_destination(uri), expected, "{uri}");
        }
    }

    async fn authorize_client() -> rocket::local::asynchronous::Client {
        use crate::app::DieselCachedRepo;
        use crate::repository::diesel_repo_mock::DieselRepoMock;
        use std::sync::{Arc, RwLock};

        crate::config::install_for_tests();
        let mut repo = DieselRepoMock::default();
        repo.users
            .insert(1, DieselRepoMock::make_user(1, "alice", ""));
        repo.insert_oauth_client(&crate::models::NewOAuthClient {
            client_id: "client".into(),
            name: "Helpful <b>assistant</b>".into(),
            redirect_uris: json!(["https://client.example/callback"]),
        })
        .unwrap();
        let app: AppState = AppState {
            repo: Arc::new(RwLock::new(DieselCachedRepo::new(repo, 0))),
        };
        rocket::local::asynchronous::Client::tracked(
            rocket::build()
                .manage(app)
                .mount("/", rocket::routes![authorize_page]),
        )
        .await
        .unwrap()
    }

    fn sign_in(client: &rocket::local::asynchronous::Client) -> rocket::http::Cookie<'static> {
        let state = client.rocket().state::<AppState>().unwrap();
        crate::auth::session::test_session_cookie_for(state, 1)
    }

    fn authorize_uri(scope: &str) -> String {
        let query = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("response_type", "code")
            .append_pair("client_id", "client")
            .append_pair("redirect_uri", "https://client.example/callback")
            .append_pair("scope", scope)
            .append_pair("state", "\"><script>")
            .append_pair("code_challenge", &"a".repeat(43))
            .append_pair("code_challenge_method", "S256")
            .append_pair("resource", &resource())
            .finish();
        format!("/oauth/authorize?{query}")
    }

    async fn authorize(scope: &str) -> (Status, Option<String>, Option<String>, String) {
        let client = authorize_client().await;
        let response = client
            .get(authorize_uri(scope))
            .private_cookie(sign_in(&client))
            .dispatch()
            .await;
        let status = response.status();
        let location = response.headers().get_one("Location").map(str::to_owned);
        let csp = response.headers().get_one("Content-Security-Policy");
        let csp = csp.map(str::to_owned);
        (status, location, csp, response.into_string().await.unwrap())
    }

    #[rocket::async_test]
    async fn consent_page_names_the_destination() {
        let (status, _, csp, body) = authorize("projects:read").await;
        assert_eq!(status, Status::Ok, "{body}");
        assert!(
            csp.unwrap()
                .contains("form-action 'self' https://client.example;")
        );
        assert!(body.contains("access is sent to <strong>client.example</strong>"));
        assert!(!body.contains("<b>") && !body.contains("<script>"));
    }

    #[rocket::async_test]
    async fn an_abandoned_authorization_does_not_block_the_next_one() {
        let client = authorize_client().await;
        // Sent to sign in, then left there.
        let abandoned = client.get(authorize_uri("projects:read")).dispatch().await;
        assert_eq!(abandoned.status(), Status::SeeOther);
        let next = client
            .get(authorize_uri("requirements:read"))
            .private_cookie(sign_in(&client))
            .dispatch()
            .await;
        assert_eq!(next.status(), Status::Ok);
    }

    #[rocket::async_test]
    async fn an_invalid_request_is_explained_instead_of_redirected() {
        let (status, location, _, body) = authorize("no:such:scope").await;
        assert_eq!(status, Status::BadRequest);
        assert_eq!(location, None);
        assert!(body.contains("Return to client.example"));
        assert!(body.contains("https://client.example/callback?error=invalid_scope&amp;state="));
        assert!(!body.contains("<script>"));
    }

    #[test]
    fn consent_csp_allows_the_callback_origin_as_a_form_action() {
        let csp = consent_csp("http://localhost:3118/callback?x=1");
        assert!(
            csp.value()
                .contains("form-action 'self' http://localhost:3118;")
        );
        for uri in ["not a url", "https://a;b.example/", "https://a,b.example/"] {
            let csp = consent_csp(uri);
            assert!(csp.value().contains("form-action 'self';"), "{uri}");
        }
    }
}
