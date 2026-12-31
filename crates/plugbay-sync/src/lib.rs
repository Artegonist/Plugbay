//! Opt-in HTTPS sessions. Credentials and certificates exist only for the current session.
mod connections;
use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, StatusCode},
    routing::post,
};
use axum_server::{
    Handle,
    tls_rustls::{RustlsAcceptor, RustlsConfig},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    net::{Ipv4Addr, TcpListener},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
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
    _servers: Vec<ServerGuard>,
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
    deadline: Instant,
    pair: AsyncMutex<Option<Pair>>,
    status: Mutex<Status>,
    archive: PathBuf,
    imports: Arc<AsyncMutex<()>>,
}
impl Shared {
    fn status(&self) -> std::sync::MutexGuard<'_, Status> {
        self.status.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn expired(&self) -> bool {
        let mut status = self.status();
        status.expired |= now() >= self.expires || Instant::now() >= self.deadline;
        status.expired
    }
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

// Bind exactly the local addresses that can appear in a Companion v1 link.
// All listeners share a port, certificate, pairing state and concurrency budget.
struct Prepared {
    listeners: Vec<TcpListener>,
    addresses: Vec<Ipv4Addr>,
    port: u16,
    certificate: Vec<u8>,
    key: Vec<u8>,
}
fn prepare() -> Result<Prepared, String> {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let mut addresses = local_addresses()?;
    let local = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .map_err(|_| "Не удалось открыть локальный приёмник".to_string())?;
    let port = local.local_addr().map_err(|e| e.to_string())?.port();
    let mut listeners = vec![local];
    addresses.retain(|&ip| {
        if ip == Ipv4Addr::LOCALHOST {
            return true;
        }
        if let Ok(listener) = TcpListener::bind((ip, port)) {
            listeners.push(listener);
            true
        } else {
            false
        }
    });
    let names: Vec<String> = addresses
        .iter()
        .map(ToString::to_string)
        .chain(["localhost".into()])
        .collect();
    let certified = rcgen::generate_simple_self_signed(names)
        .map_err(|_| "Не удалось создать сертификат приёмника".to_string())?;
    Ok(Prepared {
        listeners,
        addresses,
        port,
        certificate: certified.cert.der().to_vec(),
        key: certified.signing_key.serialize_der(),
    })
}

impl Receiver {
    pub async fn start(archive: PathBuf) -> Result<Self, String> {
        let Prepared {
            listeners,
            addresses,
            port,
            certificate,
            key,
        } = tokio::task::spawn_blocking(prepare)
            .await
            .map_err(|_| "Не удалось подготовить приёмник".to_string())??;
        let fingerprint = Sha256::digest(&certificate)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        #[cfg(test)]
        let test_certificate = certificate.clone();
        let tls = RustlsConfig::from_der(vec![certificate], key)
            .await
            .map_err(|_| "Не удалось настроить HTTPS".to_string())?;
        let expires = now() + 300_000;
        let shared = Arc::new(Shared {
            code: random()?,
            expires,
            deadline: Instant::now() + Duration::from_secs(300),
            pair: AsyncMutex::new(None),
            status: Mutex::new(Status::default()),
            archive,
            imports: Arc::new(AsyncMutex::new(())),
        });
        let app = Router::new()
            .route("/v1/pair", post(pair).layer(DefaultBodyLimit::max(4096)))
            .route("/v1/snapshot", post(snapshot))
            .layer(DefaultBodyLimit::max(2 * 1024 * 1024))
            .layer(tower::limit::GlobalConcurrencyLimitLayer::new(4))
            .layer(tower_http::timeout::TimeoutLayer::with_status_code(
                StatusCode::REQUEST_TIMEOUT,
                Duration::from_secs(20),
            ))
            .with_state(shared.clone());
        let mut guards = Vec::new();
        let mut handles = Vec::new();
        let connections = connections::Connections::new(32);
        for listener in listeners {
            let handle = Handle::new();
            let acceptor = RustlsAcceptor::new(tls.clone()).acceptor(connections.clone());
            let mut server = axum_server::from_tcp(listener)
                .acceptor(acceptor)
                .handle(handle.clone());
            server
                .http_builder()
                .http1()
                .timer(hyper_util::rt::TokioTimer::new())
                .header_read_timeout(Duration::from_secs(10));
            guards.push(ServerGuard(handle.clone()));
            let status = shared.clone();
            let service = app.clone().into_make_service();
            tokio::spawn(async move {
                if server.serve(service).await.is_err() {
                    status.status().error = Some("Приёмник остановлен из-за ошибки сети".into());
                }
            });
            tokio::time::timeout(Duration::from_secs(5), handle.listening())
                .await
                .ok()
                .flatten()
                .ok_or("Приёмник не запустился")?;
            handles.push(handle);
        }
        let expiry_shared = shared.clone();
        let expiry = tokio::spawn(async move {
            loop {
                // A suspended runtime may miss the wall-clock expiry. Check both
                // clocks and never produce catch-up ticks on wake.
                tokio::time::sleep(Duration::from_secs(1)).await;
                let paired = expiry_shared.pair.lock().await;
                if paired.is_some() {
                    return;
                }
                if expiry_shared.expired() {
                    expiry_shared.status().expired = true;
                    for handle in &handles {
                        handle.shutdown();
                    }
                    return;
                }
            }
        });
        Ok(Self {
            inner: Arc::new(Session {
                _servers: guards,
                expiry: expiry.abort_handle(),
                shared,
                fingerprint,
                addresses,
                port,
                expires,
                #[cfg(test)]
                certificate: test_certificate,
            }),
        })
    }
    pub fn addresses(&self) -> &[Ipv4Addr] {
        &self.inner.addresses
    }
    pub fn status(&self) -> Status {
        self.inner.shared.status().clone()
    }
    pub fn pairing_url(&self, address: Ipv4Addr) -> Option<String> {
        let status = self.status();
        if status.phone.is_some()
            || self.inner.shared.expired()
            || !self.inner.addresses.contains(&address)
        {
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
            deadline: Instant::now() + Duration::from_secs(300),
            pair: AsyncMutex::new(None),
            status: Mutex::new(Status::default()),
            archive: PathBuf::new(),
            imports: Arc::new(AsyncMutex::new(())),
        })
    }

    #[tokio::test]
    async fn concurrent_pairing_selects_one_phone_and_a_monotonic_expiry_is_final() {
        let mut state = shared();
        let request = |id: &str| {
            Json(PairRequest {
                version: 1,
                code: "synthetic".into(),
                installation_id: id.into(),
                name: "Test".into(),
            })
        };
        Arc::get_mut(&mut state).unwrap().deadline = Instant::now();
        assert!(matches!(
            pair(State(state.clone()), request(ID)).await,
            Err((StatusCode::UNAUTHORIZED, _))
        ));
        let state = shared();
        let mut tasks = tokio::task::JoinSet::new();
        for i in 0..32 {
            let request = request(&format!("00000000-0000-4000-8000-{i:012}"));
            tasks.spawn(pair(State(state.clone()), request));
        }
        let mut accepted = 0;
        while let Some(result) = tasks.join_next().await {
            match result.unwrap() {
                Ok(_) => accepted += 1,
                Err((StatusCode::CONFLICT, _)) => (),
                Err(_) => panic!("unexpected pairing error"),
            }
        }
        assert_eq!(accepted, 1);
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
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("history.db");
        let mut state = shared();
        Arc::get_mut(&mut state).unwrap().archive = archive.clone();
        let (started, ready) = tokio::sync::oneshot::channel();
        let (release, wait) = std::sync::mpsc::channel();
        let first = tokio::spawn(commit_snapshot(state.clone(), move || {
            plugbay_history::import_companion(EXAMPLE, &archive)?;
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
            assert_eq!(plugbay_history::load(&before.archive)?.watches.len(), 1);
            Ok(())
        })
        .await
        .unwrap();
        assert_eq!(state.status.lock().unwrap().revision, 2);
    }

    #[tokio::test]
    async fn expired_session_cannot_pair_even_after_clock_rollback() {
        let mut state = shared();
        Arc::get_mut(&mut state).unwrap().expires = now() - 1;
        assert!(state.expired());
        // Move the deadline back into the future without changing the OS clock.
        Arc::get_mut(&mut state).unwrap().expires = now() + 60_000;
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
    async fn failed_disk_commit_does_not_publish_success_and_the_next_import_can_retry() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("history.db");
        std::fs::create_dir(&archive).unwrap();
        let mut state = shared();
        Arc::get_mut(&mut state).unwrap().archive = archive.clone();
        let invalid = archive.clone();
        assert!(matches!(
            commit_snapshot(state.clone(), move || plugbay_history::import_companion(
                EXAMPLE, &invalid
            )
            .map(|_| ()))
            .await,
            Err((StatusCode::UNPROCESSABLE_ENTITY, _))
        ));
        assert_eq!(state.status().revision, 0);
        assert!(state.status().received_at.is_none());
        assert!(state.imports.try_lock().is_ok());
        std::fs::remove_dir(&archive).unwrap();
        let _receipt = commit_snapshot(state.clone(), move || {
            plugbay_history::import_companion(EXAMPLE, &archive).map(|_| ())
        })
        .await
        .unwrap();
        assert_eq!(state.status().revision, 1);
        assert_eq!(
            plugbay_history::load(&state.archive).unwrap().watches.len(),
            1
        );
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
        assert!(receiver.pairing_url(Ipv4Addr::UNSPECIFIED).is_none());
        assert!(receiver.pairing_url(Ipv4Addr::LOCALHOST).is_some());
        for guard in &receiver.inner._servers {
            let address = guard.0.listening().await.unwrap();
            assert!(!address.ip().is_unspecified());
            assert_eq!(address.port(), receiver.inner.port);
        }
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
        for (route, limit) in [("pair", 4096), ("snapshot", 2 * 1024 * 1024)] {
            let response = client
                .post(format!("{base}/v1/{route}"))
                .header("Content-Type", "application/json")
                .body(vec![b' '; limit + 1])
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
        }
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
    if shared.expired() {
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
    shared.status().phone = Some(request.name);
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
        let mut status = shared.status();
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
