//! Opt-in HTTPS sessions. Credentials and certificates exist only for the current session.
use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, StatusCode},
    routing::post,
};
use axum_server::{Handle, tls_rustls::RustlsConfig};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    net::{Ipv4Addr, TcpListener},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use subtle::ConstantTimeEq;
use tokio::sync::Mutex as AsyncMutex;

type ApiResult<T> = Result<Json<T>, (StatusCode, &'static str)>;

#[derive(Clone, Debug, Default)]
pub struct Status {
    pub phone: Option<String>,
    pub received_at: Option<i64>,
    pub revision: u64,
    pub error: Option<String>,
    pub expired: bool,
}

#[derive(Clone)]
pub struct Receiver {
    inner: Arc<Session>,
}
struct Session {
    _server: ServerGuard,
    expiry: tokio::task::AbortHandle,
    shared: Arc<Shared>,
    fingerprint: String,
    addresses: Vec<Ipv4Addr>,
    port: u16,
    expires: i64,
    #[cfg(test)]
    certificate: Vec<u8>,
}
// Own shutdown before the first await after spawning, including cancelled starts.
struct ServerGuard(Handle);
impl Drop for ServerGuard {
    fn drop(&mut self) {
        self.0.shutdown();
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.expiry.abort();
    }
}
impl std::fmt::Debug for Receiver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Receiver")
            .field("port", &self.inner.port)
            .finish_non_exhaustive()
    }
}
struct Shared {
    code: String,
    expires: i64,
    pair: AsyncMutex<Option<Pair>>,
    status: Mutex<Status>,
    archive: PathBuf,
    imports: Arc<AsyncMutex<()>>,
}
struct Pair {
    id: String,
    token: String,
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
fn random() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| "Не удалось создать код подключения".to_string())?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
fn equal(a: &str, b: &str) -> bool {
    a.len() == b.len() && bool::from(a.as_bytes().ct_eq(b.as_bytes()))
}
fn local_addresses() -> Result<Vec<Ipv4Addr>, String> {
    let mut addresses: Vec<_> = if_addrs::get_if_addrs()
        .map_err(|_| "Не удалось найти адрес локальной сети".to_string())?
        .into_iter()
        .filter_map(|a| match a.ip() {
            std::net::IpAddr::V4(ip) if ip.is_private() || ip.is_link_local() => Some(ip),
            _ => None,
        })
        .collect();
    addresses.sort();
    addresses.dedup();
    addresses.push(Ipv4Addr::LOCALHOST);
    Ok(addresses)
}

impl Receiver {
    pub async fn start(archive: PathBuf) -> Result<Self, String> {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let addresses = local_addresses()?;
        let names: Vec<String> = addresses
            .iter()
            .map(ToString::to_string)
            .chain(["localhost".into()])
            .collect();
        let certified = rcgen::generate_simple_self_signed(names)
            .map_err(|_| "Не удалось создать сертификат приёмника".to_string())?;
        #[cfg(test)]
        let certificate = certified.cert.der().to_vec();
        let fingerprint = Sha256::digest(certified.cert.der())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let tls = RustlsConfig::from_der(
            vec![certified.cert.der().to_vec()],
            certified.signing_key.serialize_der(),
        )
        .await
        .map_err(|_| "Не удалось настроить HTTPS".to_string())?;
        let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0))
            .map_err(|_| "Не удалось открыть локальный приёмник".to_string())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        let expires = now() + 300_000;
        let shared = Arc::new(Shared {
            code: random()?,
            expires,
            pair: AsyncMutex::new(None),
            status: Mutex::new(Status::default()),
            archive,
            imports: Arc::new(AsyncMutex::new(())),
        });
        let app = Router::new()
            .route("/v1/pair", post(pair))
            .route("/v1/snapshot", post(snapshot))
            .layer(DefaultBodyLimit::max(2 * 1024 * 1024))
            .layer(tower::limit::ConcurrencyLimitLayer::new(4))
            .layer(tower_http::timeout::TimeoutLayer::with_status_code(
                StatusCode::REQUEST_TIMEOUT,
                Duration::from_secs(20),
            ))
            .with_state(shared.clone());
        let handle = Handle::new();
        let mut server = axum_server::from_tcp_rustls(listener, tls).handle(handle.clone());
        server
            .http_builder()
            .http1()
            .timer(hyper_util::rt::TokioTimer::new())
            .header_read_timeout(Duration::from_secs(10));
        let guard = ServerGuard(handle.clone());
        let status = shared.clone();
        tokio::spawn(async move {
            if server.serve(app.into_make_service()).await.is_err() {
                status.status.lock().unwrap().error =
                    Some("Приёмник остановлен из-за ошибки сети".into());
            }
        });
        handle.listening().await.ok_or("Приёмник не запустился")?;
        let expiry_handle = handle.clone();
        let expiry_shared = shared.clone();
        let expiry = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(300)).await;
            let paired = expiry_shared.pair.lock().await;
            if paired.is_none() {
                expiry_shared.status.lock().unwrap().expired = true;
                expiry_handle.shutdown();
            }
        });
        Ok(Self {
            inner: Arc::new(Session {
                _server: guard,
                expiry: expiry.abort_handle(),
                shared,
                fingerprint,
                addresses,
                port,
                expires,
                #[cfg(test)]
                certificate,
            }),
        })
    }
    pub fn addresses(&self) -> &[Ipv4Addr] {
        &self.inner.addresses
    }
    pub fn status(&self) -> Status {
        self.inner.shared.status.lock().unwrap().clone()
    }
    pub fn pairing_url(&self, address: Ipv4Addr) -> Option<String> {
        let status = self.status();
        if status.phone.is_some() || status.expired || now() >= self.inner.expires {
            return None;
        }
        Some(format!(
            "plugbay-companion://pair?v=1&host={address}&port={}&fingerprint={}&code={}&expires={}",
            self.inner.port, self.inner.fingerprint, self.inner.shared.code, self.inner.expires
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const EXAMPLE: &[u8] = include_bytes!(
        "../../../mobile/apple/Tests/PlugbayBridgeCoreTests/Fixtures/snapshot-v1.json"
    );
    const ID: &str = "00000000-0000-4000-8000-000000000001";

    fn shared() -> Arc<Shared> {
        Arc::new(Shared {
            code: "synthetic".into(),
            expires: now() + 60_000,
            pair: AsyncMutex::new(None),
            status: Mutex::new(Status::default()),
            archive: PathBuf::new(),
            imports: Arc::new(AsyncMutex::new(())),
        })
    }

    #[tokio::test]
    async fn pairing_and_snapshot_share_uuid_rules() {
        let state = shared();
        let request = |id: &str| {
            Json(PairRequest {
                version: 1,
                installation_id: id.into(),
                name: "Test".into(),
                code: state.code.clone(),
            })
        };
        let invalid = "a".repeat(36);
        assert!(matches!(
            pair(State(state.clone()), request(&invalid)).await,
            Err((StatusCode::BAD_REQUEST, _))
        ));
        let mut body: serde_json::Value = serde_json::from_slice(EXAMPLE).unwrap();
        body["installation_id"] = invalid.into();
        assert!(plugbay_history::inspect_companion(&serde_json::to_vec(&body).unwrap()).is_err());
        let id = "AABBCCDD-1234-4000-8000-000000000001";
        let _paired = pair(State(state.clone()), request(id)).await.unwrap();
        assert!(
            pair(State(state.clone()), request(&id.to_ascii_lowercase()))
                .await
                .is_ok()
        );
    }

    #[tokio::test]
    async fn cancelled_request_keeps_lock_and_notifies_after_commit() {
        let state = shared();
        let (started, ready) = tokio::sync::oneshot::channel();
        let (release, wait) = std::sync::mpsc::channel();
        let first = tokio::spawn(commit_snapshot(state.clone(), move || {
            started.send(()).unwrap();
            wait.recv_timeout(Duration::from_secs(3)).unwrap();
            Ok(())
        }));
        ready.await.unwrap();
        first.abort();
        assert!(matches!(first.await, Err(e) if e.is_cancelled()));
        assert!(state.imports.try_lock().is_err());
        release.send(()).unwrap();
        let before = state.clone();
        let _receipt = commit_snapshot(state.clone(), move || {
            assert_eq!(before.status.lock().unwrap().revision, 1);
            Ok(())
        })
        .await
        .unwrap();
        assert_eq!(state.status.lock().unwrap().revision, 2);
    }

    #[tokio::test]
    async fn expired_session_cannot_pair_even_after_clock_rollback() {
        let state = shared();
        state.status.lock().unwrap().expired = true;
        let request = PairRequest {
            version: 1,
            code: state.code.clone(),
            installation_id: ID.into(),
            name: "Test".into(),
        };
        assert!(matches!(
            pair(State(state.clone()), Json(request)).await,
            Err((StatusCode::UNAUTHORIZED, _))
        ));
        assert!(state.pair.lock().await.is_none());
    }

    #[tokio::test]
    async fn cancelled_start_releases_listener_before_session_exists() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = listener.local_addr().unwrap();
        let handle = Handle::new();
        let guard = ServerGuard(handle.clone());
        let server = axum_server::from_tcp(listener).handle(handle.clone());
        let task = tokio::spawn(server.serve(Router::new().into_make_service()));
        handle.listening().await.unwrap();
        drop(guard);
        tokio::time::timeout(Duration::from_secs(3), task)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert!(TcpListener::bind(address).is_ok());
    }

    #[tokio::test]
    async fn https_pairing_requires_the_code_and_only_the_paired_phone_can_send() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("history.db");
        let receiver = Receiver::start(archive.clone()).await.unwrap();
        let base = format!("https://127.0.0.1:{}", receiver.inner.port);
        let client = reqwest::Client::builder()
            .add_root_certificate(
                reqwest::Certificate::from_der(&receiver.inner.certificate).unwrap(),
            )
            .build()
            .unwrap();
        assert!(
            reqwest::Client::new()
                .post(format!("{base}/v1/pair"))
                .send()
                .await
                .is_err()
        );
        let unauthorized = client
            .post(format!("{base}/v1/snapshot"))
            .body(EXAMPLE)
            .send()
            .await
            .unwrap();
        assert_eq!(unauthorized.status(), StatusCode::UNAUTHORIZED);
        assert!(!archive.exists());
        let mut request = PairRequest {
            version: 1,
            code: "incorrect".into(),
            installation_id: ID.into(),
            name: "Synthetic iPhone".into(),
        };
        assert_eq!(
            client
                .post(format!("{base}/v1/pair"))
                .json(&request)
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::UNAUTHORIZED
        );
        request.code = receiver.inner.shared.code.clone();
        let response = client
            .post(format!("{base}/v1/pair"))
            .json(&request)
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let pair: PairResponse = response.json().await.unwrap();
        assert!(receiver.pairing_url(Ipv4Addr::LOCALHOST).is_none());
        request.installation_id = "00000000-0000-4000-8000-000000000002".into();
        assert_eq!(
            client
                .post(format!("{base}/v1/pair"))
                .json(&request)
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::CONFLICT
        );
        let mut other: serde_json::Value = serde_json::from_slice(EXAMPLE).unwrap();
        other["installation_id"] = request.installation_id.into();
        assert_eq!(
            client
                .post(format!("{base}/v1/snapshot"))
                .bearer_auth(&pair.token)
                .json(&other)
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        let invalid = client
            .post(format!("{base}/v1/snapshot"))
            .bearer_auth(&pair.token)
            .body("{")
            .send()
            .await
            .unwrap();
        assert_eq!(invalid.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(receiver.status().revision, 0);
        assert!(!archive.exists());
        for _ in 0..2 {
            let response = client
                .post(format!("{base}/v1/snapshot"))
                .bearer_auth(&pair.token)
                .header("Content-Type", "application/json")
                .body(EXAMPLE)
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            assert!(response.json::<Receipt>().await.unwrap().experimental);
        }
        let saved = plugbay_history::load(&archive).unwrap();
        assert_eq!(saved.watches.len(), 1);
        assert_eq!(saved.watches[0].steps.unwrap().value, 1500);
        assert_eq!(receiver.status().revision, 2);
        assert!(!format!("{receiver:?}").contains(&pair.token));
        let port = receiver.inner.port;
        drop(receiver);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(
            tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, port))
                .await
                .is_err()
        );
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PairRequest {
    version: u8,
    code: String,
    installation_id: String,
    name: String,
}
#[derive(Deserialize, Serialize)]
struct PairResponse {
    version: u8,
    token: String,
}
async fn pair(
    State(shared): State<Arc<Shared>>,
    Json(request): Json<PairRequest>,
) -> ApiResult<PairResponse> {
    if request.version != 1 || !equal(&request.code, &shared.code) {
        return Err((StatusCode::UNAUTHORIZED, "Код недействителен или истёк"));
    }
    if !plugbay_history::valid_installation_id(&request.installation_id)
        || request.name.trim().is_empty()
        || request.name.len() > 120
        || request.name.chars().any(char::is_control)
    {
        return Err((StatusCode::BAD_REQUEST, "Некорректное описание телефона"));
    }
    let mut paired = shared.pair.lock().await;
    if now() >= shared.expires || shared.status.lock().unwrap().expired {
        return Err((StatusCode::UNAUTHORIZED, "Код недействителен или истёк"));
    }
    if let Some(paired) = &*paired {
        if !paired.id.eq_ignore_ascii_case(&request.installation_id) {
            return Err((
                StatusCode::CONFLICT,
                "К этому сеансу уже подключён другой телефон",
            ));
        }
        return Ok(Json(PairResponse {
            version: 1,
            token: paired.token.clone(),
        }));
    }
    let token = random().map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Не удалось создать сеанс",
        )
    })?;
    shared.status.lock().unwrap().phone = Some(request.name);
    *paired = Some(Pair {
        id: request.installation_id,
        token: token.clone(),
    });
    Ok(Json(PairResponse { version: 1, token }))
}

#[derive(Deserialize, Serialize)]
struct Receipt {
    version: u8,
    received_at: i64,
    experimental: bool,
}
async fn snapshot(
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    body: Bytes,
) -> ApiResult<Receipt> {
    let supplied = headers
        .get("authorization")
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "))
        .unwrap_or("");
    let id = {
        let pair = shared.pair.lock().await;
        let Some(pair) = pair.as_ref().filter(|pair| equal(supplied, &pair.token)) else {
            return Err((StatusCode::UNAUTHORIZED, "Подключите телефон заново"));
        };
        pair.id.clone()
    };
    let parsed =
        tokio::task::spawn_blocking(move || plugbay_history::PreparedCompanion::parse(&body))
            .await
            .map_err(|_| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Не удалось обработать снимок",
                )
            })?
            .map_err(|_| {
                (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "Нет доступных измерений или формат пакета не поддерживается",
                )
            })?;
    if !parsed.installation_id().eq_ignore_ascii_case(&id) {
        return Err((
            StatusCode::FORBIDDEN,
            "Источник не принадлежит этому телефону",
        ));
    }
    let archive = shared.archive.clone();
    commit_snapshot(shared, move || parsed.save(&archive).map(|_| ())).await
}

async fn commit_snapshot(
    shared: Arc<Shared>,
    write: impl FnOnce() -> Result<(), String> + Send + 'static,
) -> ApiResult<Receipt> {
    // Cancelling an HTTP future cannot interrupt SQLite. Keep serialization and
    // publication in the same task as the commit, even if the caller goes away.
    let serial = shared.imports.clone().lock_owned().await;
    let result = tokio::task::spawn_blocking(move || {
        let _serial = serial;
        write()?;
        let received_at = now();
        let mut status = shared.status.lock().unwrap();
        status.received_at = Some(received_at);
        status.revision += 1;
        status.error = None;
        Ok::<_, String>(Receipt {
            version: 1,
            received_at,
            experimental: true,
        })
    })
    .await;
    match result {
        Ok(Ok(receipt)) => Ok(Json(receipt)),
        _ => Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            "Не удалось сохранить снимок. Проверьте историю и время на телефоне",
        )),
    }
}
