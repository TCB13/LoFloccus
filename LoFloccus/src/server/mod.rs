//! The WebDAV server: Basic auth, then the access policy, then `dav-server`.

pub mod auth;
pub mod guard;

use std::convert::Infallible;
use std::fmt;
use std::io::ErrorKind;
use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use dav_server::body::Body;
use dav_server::localfs::LocalFs;
use dav_server::memls::MemLs;
use dav_server::{DavHandler, DavMethod, DavMethodSet};
use http::header::{CONTENT_LENGTH, CONTENT_TYPE, WWW_AUTHENTICATE, X_CONTENT_TYPE_OPTIONS};
use http::{HeaderValue, Request, Response, StatusCode, Uri};
use hyper::body::Incoming;
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::{TokioIo, TokioTimer};
use hyper_util::server::graceful::GracefulShutdown;
use tokio::runtime::Runtime;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

use auth::Auth;
use guard::Refusal;

/// How long open connections get to finish when the server stops.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(3);

#[derive(Clone, Debug)]
pub struct Config {
    pub address: String,
    /// Kept as text, as in the settings file.
    pub port: String,
    pub root: PathBuf,
    pub user: String,
    pub password: String,
}

#[derive(Debug)]
pub enum StartError {
    Port(String),
    /// The folder to sync could not be created.
    Folder(PathBuf, std::io::Error),
    InUse(u16),
    Bind(String, std::io::Error),
    Runtime(std::io::Error),
}

impl fmt::Display for StartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Port(port) => write!(f, "'{port}' is not a valid port number."),
            Self::Folder(folder, error) => {
                write!(
                    f,
                    "Could not create the folder {}: {error}",
                    folder.display()
                )
            }
            Self::InUse(port) => write!(f, "Port {port} is already in use."),
            Self::Bind(address, error) => write!(f, "Could not listen on {address}: {error}"),
            Self::Runtime(error) => write!(f, "Could not start the server: {error}"),
        }
    }
}

impl std::error::Error for StartError {}

/// A running server. Stops when dropped.
pub struct Server {
    address: SocketAddr,
    shutdown: Option<oneshot::Sender<()>>,
    task: Option<JoinHandle<()>>,
    runtime: Option<Runtime>,
}

struct State {
    config: Config,
    dav: DavHandler,
}

impl Server {
    pub fn start(config: Config) -> Result<Self, StartError> {
        let port: u16 = config
            .port
            .trim()
            .parse()
            .map_err(|_| StartError::Port(config.port.clone()))?;
        let wanted = format!("{}:{port}", config.address);

        // Bound here, not inside the runtime, so that a port in use is reported.
        let listener = TcpListener::bind((config.address.as_str(), port)).map_err(|error| {
            match error.kind() {
                ErrorKind::AddrInUse => StartError::InUse(port),
                _ => StartError::Bind(wanted.clone(), error),
            }
        })?;
        listener
            .set_nonblocking(true)
            .map_err(StartError::Runtime)?;
        let address = listener.local_addr().map_err(StartError::Runtime)?;

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(StartError::Runtime)?;
        let listener = {
            let _context = runtime.enter();
            tokio::net::TcpListener::from_std(listener).map_err(StartError::Runtime)?
        };

        let state = Arc::new(State {
            dav: dav_handler(&config),
            config,
        });
        let (shutdown, stopped) = oneshot::channel();
        let task = runtime.spawn(serve(listener, state, stopped));
        eprintln!("WEBDAV: Starting server at {wanted}...");

        Ok(Self {
            address,
            shutdown: Some(shutdown),
            task: Some(task),
            runtime: Some(runtime),
        })
    }

    pub fn address(&self) -> SocketAddr {
        self.address
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        eprintln!("WEBDAV: Shutting down...");
        if let Some(shutdown) = self.shutdown.take() {
            let _ = shutdown.send(());
        }
        if let (Some(runtime), Some(task)) = (self.runtime.take(), self.task.take()) {
            let _ = runtime.block_on(task);
            runtime.shutdown_timeout(Duration::from_secs(1));
        }
        eprintln!("WEBDAV: Server is down.");
    }
}

fn dav_handler(config: &Config) -> DavHandler {
    let mut methods = DavMethodSet::none();
    for method in [
        DavMethod::Get,
        DavMethod::Head,
        DavMethod::Options,
        DavMethod::PropFind,
        DavMethod::PropPatch,
        DavMethod::Put,
        DavMethod::Delete,
        DavMethod::Move,
        DavMethod::Copy,
        DavMethod::Lock,
        DavMethod::Unlock,
    ] {
        methods.add(method);
    }
    DavHandler::builder()
        // `public`: new files get the usual permissions, subject to the umask.
        .filesystem(LocalFs::new(&config.root, true, false, false))
        .locksystem(MemLs::new())
        .methods(methods)
        .autoindex(false)
        .build_handler()
}

async fn serve(
    listener: tokio::net::TcpListener,
    state: Arc<State>,
    mut stopped: oneshot::Receiver<()>,
) {
    let connections = GracefulShutdown::new();
    loop {
        let accepted = tokio::select! {
            accepted = listener.accept() => accepted,
            _ = &mut stopped => break,
        };
        let stream = match accepted {
            Ok((stream, _)) => stream,
            Err(error) => {
                eprintln!("WEBDAV: accept failed: {error}");
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let state = Arc::clone(&state);
        let service = service_fn(move |request| handle(Arc::clone(&state), request));
        let connection = http1::Builder::new()
            .timer(TokioTimer::new())
            .header_read_timeout(Duration::from_secs(30))
            .serve_connection(TokioIo::new(stream), service);
        let connection = connections.watch(connection);
        tokio::spawn(async move {
            if let Err(error) = connection.await {
                eprintln!("WEBDAV: connection error: {error}");
            }
        });
    }
    // Free the port first, then let requests in flight finish.
    drop(listener);
    tokio::select! {
        () = connections.shutdown() => {}
        () = tokio::time::sleep(SHUTDOWN_GRACE) => {}
    }
}

async fn handle(
    state: Arc<State>,
    request: Request<Incoming>,
) -> Result<Response<Body>, Infallible> {
    let method = request.method().clone();
    let uri = request.uri().clone();
    let config = &state.config;

    match auth::check(request.headers(), &config.user, &config.password) {
        Auth::Granted => {}
        Auth::Missing => {
            let mut response = status(StatusCode::UNAUTHORIZED);
            response.headers_mut().insert(
                WWW_AUTHENTICATE,
                HeaderValue::from_static("Basic realm=\"Restricted\""),
            );
            return Ok(response);
        }
        Auth::Wrong => {
            return Ok(text(StatusCode::UNAUTHORIZED, "WebDAV: need authorized!"));
        }
    }

    let checked = match guard::check(&method, &uri, request.headers(), &config.root) {
        Ok(checked) => checked,
        Err(refusal) => {
            eprintln!("WEBDAV [{method}]: {uri}, REFUSED: {refusal:?}");
            return Ok(refused(refusal));
        }
    };

    // Forward exactly what was checked.
    let (mut parts, body) = request.into_parts();
    let Ok(path) = checked.path.parse::<Uri>() else {
        return Ok(refused(Refusal::Forbidden));
    };
    parts.uri = path;
    if let Some(destination) = checked.destination {
        let Ok(value) = HeaderValue::from_str(&destination) else {
            return Ok(refused(Refusal::BadDestination));
        };
        parts.headers.insert("destination", value);
    }

    let response = state.dav.handle(Request::from_parts(parts, body)).await;
    eprintln!("WEBDAV [{method}]: {uri} {}", response.status().as_u16());
    Ok(response)
}

fn refused(refusal: Refusal) -> Response<Body> {
    match refusal {
        Refusal::Forbidden => text(StatusCode::UNAUTHORIZED, guard::FORBIDDEN_MESSAGE),
        Refusal::BadDestination => status(StatusCode::BAD_REQUEST),
        Refusal::ForeignHost => status(StatusCode::BAD_GATEWAY),
        Refusal::SameFile => status(StatusCode::FORBIDDEN),
        Refusal::Method => status(StatusCode::METHOD_NOT_ALLOWED),
    }
}

/// A response without a body.
fn status(code: StatusCode) -> Response<Body> {
    respond(code, Body::empty(), 0)
}

fn text(code: StatusCode, message: &str) -> Response<Body> {
    let message = format!("{message}\n");
    let length = message.len();
    let mut response = respond(code, Body::from(message), length);
    let headers = response.headers_mut();
    headers.insert(
        CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    response
}

/// `dav-server`'s body type does not report its size, so it is set here.
fn respond(code: StatusCode, body: Body, length: usize) -> Response<Body> {
    let mut response = Response::new(body);
    *response.status_mut() = code;
    response
        .headers_mut()
        .insert(CONTENT_LENGTH, HeaderValue::from(length));
    response
}
