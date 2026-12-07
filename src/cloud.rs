use std::io::ErrorKind;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context as _, Result, ensure};
use reqwest::{Client, RequestBuilder, StatusCode, redirect::Policy};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::json;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use tokio::time::Instant;
use url::Url;
use uuid::Uuid;

use crate::settings::atomic_write;

pub(crate) const DASHBOARD: &str = "https://cloud.iii.dev/";
const API: &str = "https://cloud.iii.dev/api/v1/";
const TIMEOUT: Duration = Duration::from_secs(18);

// The Cloud API calls Linux desktop clients "cli". That platform shows a code
// which the user types, rather than a pre-filled verification link.
const PLATFORM: &str = if cfg!(target_os = "macos") {
    "macos"
} else {
    "cli"
};
const APP_NAME: &str = if cfg!(target_os = "macos") {
    "Soletrando for macOS"
} else if cfg!(windows) {
    "Soletrando for Windows"
} else {
    "Soletrando for Linux"
};

#[derive(Debug, thiserror::Error)]
pub(crate) enum ApiError {
    #[error("Could not reach iii Cloud. Try again.")]
    Network,
    #[error("iii Cloud returned an unexpected response.")]
    InvalidResponse,
    #[error("Sign in to iii Cloud again.")]
    SignInRequired,
    #[error("Your sign-in code expired. Get a new code to try again.")]
    Expired,
    #[error("This account cannot sign in to iii Cloud.")]
    AccountBlocked,
    #[error("You do not have access to this iii Cloud resource.")]
    Forbidden,
    #[error("iii Cloud is waiting for browser approval.")]
    Pending,
    #[error("iii Cloud asked the app to wait before trying again.")]
    RateLimited,
}

#[derive(Deserialize, Serialize)]
pub(crate) struct Session {
    token: String,
    expires_at: String,
}

impl Session {
    fn valid(&self) -> bool {
        self.token.strip_prefix("iiia_").is_some_and(|token| {
            token.len() == 64
                && token
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        }) && OffsetDateTime::parse(&self.expires_at, &Rfc3339)
            .is_ok_and(|expiry| expiry > OffsetDateTime::now_utc())
    }

    pub(crate) fn token(&self) -> std::result::Result<&str, ApiError> {
        self.valid()
            .then_some(self.token.as_str())
            .ok_or(ApiError::SignInRequired)
    }

    pub(crate) async fn load(file: &Path) -> Result<Option<Self>> {
        let file = match tokio::fs::File::open(file).await {
            Ok(file) => file,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error).context("Cannot read the saved iii Cloud session"),
        };
        let metadata = file.metadata().await?;
        #[cfg(unix)]
        if metadata.permissions().mode() & 0o077 != 0 {
            return Ok(None);
        }
        if metadata.len() > 4096 {
            return Ok(None);
        }
        use tokio::io::AsyncReadExt;
        let mut data = Vec::new();
        file.take(4097).read_to_end(&mut data).await?;
        if data.len() > 4096 {
            return Ok(None);
        }
        #[cfg(windows)]
        let data = match crate::windows::session_bytes(&data, false) {
            Ok(bytes) => bytes,
            Err(_) => return Ok(None),
        };
        Ok(serde_json::from_slice::<Self>(&data)
            .ok()
            .filter(Self::valid))
    }

    pub(crate) async fn save(self, file: PathBuf) -> Result<Self> {
        ensure!(self.valid(), ApiError::SignInRequired);
        tokio::task::spawn_blocking(move || {
            let bytes = serde_json::to_vec(&self)?;
            #[cfg(windows)]
            let bytes = crate::windows::session_bytes(&bytes, true)?;
            atomic_write(&file, &bytes).context("Cannot store the iii Cloud session")?;
            Ok(self)
        })
        .await
        .context("Cannot store the iii Cloud session")?
    }
}

#[derive(Clone)]
pub(crate) struct Team {
    pub(crate) id: Uuid,
    pub(crate) name: String,
    slug: String,
}

impl Team {
    pub(crate) fn create_computer_url(&self) -> String {
        if valid_slug(&self.slug) {
            format!("{DASHBOARD}{}/computers/new", self.slug)
        } else {
            DASHBOARD.into()
        }
    }
}

fn valid_slug(slug: &str) -> bool {
    slug.len() <= 40
        && slug.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

#[derive(Clone)]
pub(crate) struct Computer {
    pub(crate) name: String,
    pub(crate) endpoint: Url,
    pub(crate) state: ComputerState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ComputerState {
    Running,
    Stopped,
    Restricted,
    NotReady,
}

impl ComputerState {
    fn from_api(state: &str, can_open: bool) -> Self {
        match (can_open, state) {
            (false, _) => Self::Restricted,
            (true, "running") => Self::Running,
            (true, "stopped") => Self::Stopped,
            (true, _) => Self::NotReady,
        }
    }
}

pub(crate) fn engine_url(value: &str) -> std::result::Result<Url, ApiError> {
    let url = Url::parse(value).map_err(|_| ApiError::InvalidResponse)?;
    if url.scheme() != "wss"
        || !url
            .host_str()
            .is_some_and(|host| host.ends_with(".iii.cloud"))
        || url.port_or_known_default() != Some(443)
        || url.path() != "/_iii/ws"
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(ApiError::InvalidResponse);
    }
    Ok(url)
}

fn browser_url(value: &str) -> Option<Url> {
    let url = Url::parse(value).ok()?;
    (url.scheme() == "https"
        && url.host_str() == Some("cloud.iii.dev")
        && url.port_or_known_default() == Some(443)
        && url.path() == "/device"
        && url.fragment().is_none()
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

pub(crate) struct DeviceCode {
    secret: String,
    pub(crate) code: String,
    pub(crate) browser: Url,
    expires: Instant,
    interval: u64,
}

#[derive(Clone)]
pub(crate) struct CloudClient {
    http: Client,
    api: Url,
}

impl CloudClient {
    pub(crate) fn new() -> Result<Self> {
        Ok(Self {
            http: Client::builder()
                .https_only(true)
                .redirect(Policy::none())
                .timeout(TIMEOUT)
                .build()
                .map_err(|_| ApiError::Network)?,
            api: Url::parse(API)?,
        })
    }

    pub(crate) async fn start_sign_in(&self) -> std::result::Result<DeviceCode, ApiError> {
        #[derive(Deserialize)]
        struct Reply {
            device_code: String,
            user_code: String,
            verification_uri: String,
            verification_uri_complete: Option<String>,
            expires_in: u64,
            interval: u64,
        }
        let reply: Reply = self
            .send(
                self.http
                    .post(self.route("auth/device")?)
                    .json(&json!({"name": APP_NAME, "platform": PLATFORM})),
            )
            .await?;
        let browser = reply
            .verification_uri_complete
            .as_deref()
            .and_then(browser_url)
            .or_else(|| browser_url(&reply.verification_uri))
            .ok_or(ApiError::InvalidResponse)?;
        let code = reply.user_code.as_bytes();
        if reply.device_code.is_empty()
            || reply.device_code.len() > 128
            || code.len() != 9
            || code[4] != b'-'
            || code[..4]
                .iter()
                .chain(&code[5..])
                .any(|c| !c.is_ascii_uppercase() && !c.is_ascii_digit())
            || reply.expires_in == 0
            || reply.interval == 0
        {
            return Err(ApiError::InvalidResponse);
        }
        Ok(DeviceCode {
            secret: reply.device_code,
            code: reply.user_code,
            browser,
            expires: Instant::now() + Duration::from_secs(reply.expires_in.min(3600)),
            interval: reply.interval.min(3600),
        })
    }

    pub(crate) async fn await_approval(
        &self,
        device: &DeviceCode,
    ) -> std::result::Result<Session, ApiError> {
        let url = self.route("auth/device/token")?;
        let mut interval = device.interval;
        tokio::time::timeout_at(device.expires, async {
            loop {
                tokio::time::sleep(Duration::from_secs(interval)).await;
                let result: std::result::Result<Session, ApiError> = self
                    .send(
                        self.http
                            .post(url.clone())
                            .json(&json!({"device_code":device.secret})),
                    )
                    .await;
                match result {
                    Ok(session) if session.valid() => return Ok(session),
                    Ok(_) => return Err(ApiError::InvalidResponse),
                    Err(ApiError::Pending | ApiError::Network) => {}
                    Err(ApiError::RateLimited) => interval = (interval + 5).min(3600),
                    Err(error) => return Err(error),
                }
            }
        })
        .await
        .map_err(|_| ApiError::Expired)?
    }

    pub(crate) async fn teams(
        &self,
        session: &Session,
    ) -> std::result::Result<Vec<Team>, ApiError> {
        #[derive(Deserialize)]
        struct Reply {
            teams: Vec<TeamEntry>,
        }
        #[derive(Deserialize)]
        struct TeamEntry {
            id: String,
            name: String,
            #[serde(default)]
            slug: String,
        }
        let reply: Reply = self.get("me", session).await?;
        Ok(reply
            .teams
            .into_iter()
            .filter_map(|item| {
                Some(Team {
                    id: Uuid::parse_str(&item.id).ok()?,
                    name: item.name,
                    slug: item.slug,
                })
            })
            .collect())
    }

    pub(crate) async fn computers(
        &self,
        session: &Session,
        team: Uuid,
    ) -> std::result::Result<Vec<Computer>, ApiError> {
        #[derive(Deserialize)]
        struct Reply {
            computers: Vec<ComputerEntry>,
        }
        #[derive(Deserialize)]
        struct ComputerEntry {
            name: String,
            engine_url: Option<String>,
            state: String,
            can: Option<Permission>,
        }
        #[derive(Deserialize)]
        struct Permission {
            #[serde(default)]
            open: bool,
        }
        let reply: Reply = self
            .get(&format!("teams/{team}/computers"), session)
            .await?;
        Ok(reply
            .computers
            .into_iter()
            .filter_map(|item| {
                Some(Computer {
                    name: item.name,
                    endpoint: engine_url(item.engine_url.as_deref()?).ok()?,
                    state: ComputerState::from_api(
                        &item.state,
                        item.can.is_some_and(|can| can.open),
                    ),
                })
            })
            .collect())
    }

    fn route(&self, route: &str) -> std::result::Result<Url, ApiError> {
        self.api.join(route).map_err(|_| ApiError::InvalidResponse)
    }

    async fn get<T: DeserializeOwned>(
        &self,
        route: &str,
        session: &Session,
    ) -> std::result::Result<T, ApiError> {
        self.send(
            self.http
                .get(self.route(route)?)
                .bearer_auth(session.token()?),
        )
        .await
    }

    async fn send<T: DeserializeOwned>(
        &self,
        request: RequestBuilder,
    ) -> std::result::Result<T, ApiError> {
        let response = request.send().await.map_err(|_| ApiError::Network)?;
        let status = response.status();
        if status.is_success() {
            return response.json().await.map_err(|_| ApiError::InvalidResponse);
        }
        #[derive(Deserialize)]
        struct Reply {
            code: String,
        }
        let code = response.json::<Reply>().await.ok().map(|reply| reply.code);
        Err(match (status, code.as_deref()) {
            (_, Some("AUTHORIZATION_PENDING")) => ApiError::Pending,
            (_, Some("DEVICE_CODE_EXPIRED")) => ApiError::Expired,
            (_, Some("ACCOUNT_BLOCKED")) => ApiError::AccountBlocked,
            (StatusCode::TOO_MANY_REQUESTS, _) => ApiError::RateLimited,
            (StatusCode::UNAUTHORIZED, _) => ApiError::SignInRequired,
            (StatusCode::FORBIDDEN, _) => ApiError::Forbidden,
            _ => ApiError::Network,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
    use tokio::net::{TcpListener, TcpStream};

    fn test_token() -> String {
        format!("iiia_{}", "a".repeat(64))
    }

    #[test]
    fn cloud_credentials_can_only_go_to_a_tls_computer_route() {
        assert!(engine_url("wss://studio.iii.cloud/_iii/ws").is_ok());
        for url in [
            "ws://studio.iii.cloud/_iii/ws",
            "wss://iii.cloud/_iii/ws",
            "wss://studio.iii.cloud.example/_iii/ws",
            "wss://studio.iii.cloud@other.example/_iii/ws",
            "wss://alice@studio.iii.cloud/_iii/ws",
            "wss://studio.iii.cloud:49134/_iii/ws",
            "wss://studio.iii.cloud/_iii/ws?test=1",
            "wss://studio.iii.cloud/_iii/ws#fragment",
            "wss://studio.iii.cloud/",
        ] {
            assert!(engine_url(url).is_err(), "{url}");
        }
        assert!(browser_url("https://cloud.iii.dev/device?code=QWRT-7KX2").is_some());
        assert!(browser_url("https://cloud.iii.dev.example/device").is_none());
        assert!(browser_url("https://cloud.iii.dev/account").is_none());
    }

    #[test]
    fn the_create_link_is_scoped_to_the_selected_team() {
        let mut team = Team {
            id: Uuid::nil(),
            name: "Studio".into(),
            slug: "studio-2".into(),
        };
        assert_eq!(
            team.create_computer_url(),
            "https://cloud.iii.dev/studio-2/computers/new"
        );
        for invalid in [
            "",
            "../account",
            "studio?redirect",
            "other.example",
            "-studio",
        ] {
            team.slug = invalid.into();
            assert_eq!(team.create_computer_url(), DASHBOARD);
        }
    }

    #[tokio::test]
    async fn only_unexpired_owner_only_sessions_are_restored() -> Result<()> {
        let directory = tempfile::tempdir()?;
        let file = directory.path().join("session.json");
        assert!(Session::load(&file).await?.is_none());
        let session = Session {
            token: test_token(),
            expires_at: "2099-03-01T12:00:00.123Z".into(),
        };
        session.save(file.clone()).await?;
        #[cfg(unix)]
        assert_eq!(
            std::fs::metadata(&file)?.permissions().mode() & 0o777,
            0o600
        );
        assert!(Session::load(&file).await?.is_some());
        #[cfg(windows)]
        {
            let stored = std::fs::read(&file)?;
            assert!(
                !stored
                    .windows(test_token().len())
                    .any(|w| w == test_token().as_bytes())
            );
            std::fs::write(&file, b"invalid DPAPI data")?;
        }
        #[cfg(unix)]
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644))?;
        assert!(Session::load(&file).await?.is_none());
        let expired = Session {
            token: test_token(),
            expires_at: "2020-01-01T00:00:00Z".into(),
        };
        assert!(matches!(expired.token(), Err(ApiError::SignInRequired)));
        Ok(())
    }

    #[tokio::test]
    async fn device_approval_lists_the_team_and_respects_computer_access() -> Result<()> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let api = Url::parse(&format!("http://{}/api/v1/", listener.local_addr()?))?;
        let team = Uuid::new_v4();
        let origin = "wss://studio.iii.cloud/_iii/ws";
        let server = tokio::spawn(async move {
            let responses = [
                (
                    "POST",
                    "/api/v1/auth/device".into(),
                    false,
                    200,
                    json!({
                        "device_code":"test-device", "user_code":"QWRT-7KX2",
                        "verification_uri":"https://cloud.iii.dev/device", "expires_in":30, "interval":1
                    }),
                ),
                (
                    "POST",
                    "/api/v1/auth/device/token".into(),
                    false,
                    400,
                    json!({"code":"AUTHORIZATION_PENDING"}),
                ),
                (
                    "POST",
                    "/api/v1/auth/device/token".into(),
                    false,
                    200,
                    json!({"token":test_token(),"expires_at":"2099-01-01T00:00:00Z"}),
                ),
                (
                    "GET",
                    "/api/v1/me".into(),
                    true,
                    200,
                    json!({"teams":[{"id":team.to_string(),"name":"Studio","slug":"studio"}]}),
                ),
                (
                    "GET",
                    format!("/api/v1/teams/{team}/computers"),
                    true,
                    200,
                    json!({"computers":[
                        {"name":"Studio", "engine_url":origin, "state":"running", "can":{"open":true}},
                        {"name":"Stopped", "engine_url":origin, "state":"stopped", "can":{"open":true}},
                        {"name":"Restricted", "engine_url":origin, "state":"running", "can":{"open":false}},
                        {"name":"Invalid", "engine_url":"wss://untrusted.example/_iii/ws", "state":"running", "can":{"open":true}}
                    ]}),
                ),
            ];
            for (method, path, authenticated, status, reply) in responses {
                let (mut stream, _) = listener.accept().await?;
                let (request, authorization, body) = read_http(&mut stream).await?;
                assert_eq!(request, format!("{method} {path} HTTP/1.1"));
                assert_eq!(
                    authorization,
                    authenticated.then(|| format!("Bearer {}", test_token()))
                );
                match path.as_str() {
                    "/api/v1/auth/device" => {
                        let body: Value = serde_json::from_slice(&body)?;
                        assert_eq!(body["platform"], PLATFORM);
                        assert_eq!(body["name"], APP_NAME);
                    }
                    "/api/v1/auth/device/token" => {
                        let body: Value = serde_json::from_slice(&body)?;
                        assert_eq!(body, json!({"device_code":"test-device"}));
                    }
                    _ => assert!(body.is_empty()),
                }
                let reply = reply.to_string();
                stream.write_all(format!("HTTP/1.1 {status} Reply\r\nContent-Length: {}\r\nConnection: close\r\nContent-Type: application/json\r\n\r\n{reply}", reply.len()).as_bytes()).await?;
            }
            Ok::<_, anyhow::Error>(())
        });
        let client = CloudClient {
            http: Client::builder()
                .redirect(Policy::none())
                .timeout(Duration::from_secs(3))
                .build()?,
            api,
        };
        let code = client.start_sign_in().await?;
        assert_eq!(code.code, "QWRT-7KX2");
        assert_eq!(code.browser.as_str(), "https://cloud.iii.dev/device");
        let session = client.await_approval(&code).await?;
        let teams = client.teams(&session).await?;
        assert_eq!(teams[0].id, team);
        assert_eq!(
            teams[0].create_computer_url(),
            "https://cloud.iii.dev/studio/computers/new"
        );
        let computers = client.computers(&session, team).await?;
        assert_eq!(
            computers
                .iter()
                .map(|computer| computer.state)
                .collect::<Vec<_>>(),
            [
                ComputerState::Running,
                ComputerState::Stopped,
                ComputerState::Restricted
            ]
        );
        server.await??;
        Ok(())
    }

    async fn read_http(stream: &mut TcpStream) -> Result<(String, Option<String>, Vec<u8>)> {
        let mut reader = BufReader::new(stream);
        let mut request = String::new();
        reader.read_line(&mut request).await?;
        let mut body_len = 0;
        let mut authorization = None;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).await? == 0 || line.trim().is_empty() {
                break;
            }
            if let Some((name, value)) = line.split_once(':') {
                match name.to_ascii_lowercase().as_str() {
                    "content-length" => body_len = value.trim().parse::<usize>()?,
                    "authorization" => authorization = Some(value.trim().to_owned()),
                    _ => {}
                }
            }
        }
        let mut body = vec![0; body_len];
        reader.read_exact(&mut body).await?;
        Ok((request.trim().to_owned(), authorization, body))
    }
}
