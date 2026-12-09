// tests/support/smtp.rs: Controlled local SMTP endpoint for the mail tests.
//
// Description:
// Runs a minimal SMTP server on a loopback port with either STARTTLS or
// implicit TLS, using a test certificate authority generated for the run. It
// records accepted messages and can answer recipients with a transient or
// permanent failure, or stop answering, so that the delivery tests observe
// the transport's real SMTP and TLS behavior without an external service.
//
// Author: id774 (More info: https://id774.net)
// Source Code: https://github.com/id774/laravel-rust-spa-reference
// License: The GPL version 3, or LGPL version 3 (Dual License).
// Contact: idnanashi@gmail.com
//
// Version History:
// v1.0 2026-12-09
//      Initial release.

use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use rcgen::{BasicConstraints, CertificateParams, CertifiedIssuer, IsCa, KeyPair};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Notify;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls::ServerConfig;
use tokio_rustls::rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};

use super::Directory;

/// How the endpoint secures its connections.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tls {
    StartTls,
    Implicit,
}

/// How the endpoint answers a recipient.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Behavior {
    Accept,
    PauseBeforeAcceptance,
    Transient,
    Permanent,
    Silent,
}

/// Holds a transport after TLS and DATA until the test releases it.
#[derive(Default)]
pub struct DeliveryPause {
    pub waiting: Notify,
    pub release: Notify,
}

/// One message that the endpoint accepted.
#[derive(Clone, Debug)]
pub struct Received {
    pub from: String,
    pub to: Vec<String>,
    pub data: String,
    pub authenticated: bool,
}

/// A running local SMTP endpoint.
pub struct SmtpServer {
    pub port: u16,
    /// A PEM file with the endpoint's certificate authority.
    pub ca_file: PathBuf,
    /// A PEM file containing a different certificate authority that cannot
    /// establish a valid certificate chain for the endpoint.
    pub untrusted_ca_file: PathBuf,
    received: Arc<Mutex<Vec<Received>>>,
    behavior: Arc<Mutex<Behavior>>,
    connections: Arc<Mutex<u32>>,
    pub delivery_pause: Arc<DeliveryPause>,
    _directory: Directory,
}

fn certificate_authority() -> CertifiedIssuer<'static, KeyPair> {
    let mut params = CertificateParams::new(Vec::<String>::new()).unwrap();
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    params
        .distinguished_name
        .push(rcgen::DnType::CommonName, "Reference Test Authority");
    CertifiedIssuer::self_signed(params, KeyPair::generate().unwrap()).unwrap()
}

impl SmtpServer {
    pub async fn start(tls: Tls) -> Self {
        let directory = Directory::create("smtp");
        let authority = certificate_authority();
        let other = certificate_authority();

        let leaf_key = KeyPair::generate().unwrap();
        let leaf = CertificateParams::new(vec!["localhost".to_owned()])
            .unwrap()
            .signed_by(&leaf_key, &authority)
            .unwrap();

        let ca_file = directory.path.join("ca.pem");
        std::fs::write(&ca_file, authority.pem()).unwrap();
        let untrusted_ca_file = directory.path.join("other-ca.pem");
        std::fs::write(&untrusted_ca_file, other.pem()).unwrap();

        let config = ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(
                vec![CertificateDer::from(leaf.der().to_vec())],
                PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(leaf_key.serialize_der())),
            )
            .unwrap();
        let acceptor = TlsAcceptor::from(Arc::new(config));

        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let received = Arc::new(Mutex::new(Vec::new()));
        let behavior = Arc::new(Mutex::new(Behavior::Accept));
        let connections = Arc::new(Mutex::new(0));
        let delivery_pause = Arc::new(DeliveryPause::default());

        let state = (
            received.clone(),
            behavior.clone(),
            connections.clone(),
            delivery_pause.clone(),
        );
        tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    return;
                };
                let acceptor = acceptor.clone();
                let (received, behavior, connections, pause) = state.clone();
                *connections.lock().unwrap() += 1;
                tokio::spawn(async move {
                    let _ = serve(stream, tls, acceptor, received, behavior, pause).await;
                });
            }
        });

        Self {
            port,
            ca_file,
            untrusted_ca_file,
            received,
            behavior,
            connections,
            delivery_pause,
            _directory: directory,
        }
    }

    pub fn set_behavior(&self, behavior: Behavior) {
        *self.behavior.lock().unwrap() = behavior;
    }

    pub fn received(&self) -> Vec<Received> {
        self.received.lock().unwrap().clone()
    }

    pub fn connections(&self) -> u32 {
        *self.connections.lock().unwrap()
    }
}

async fn serve(
    stream: TcpStream,
    tls: Tls,
    acceptor: TlsAcceptor,
    received: Arc<Mutex<Vec<Received>>>,
    behavior: Arc<Mutex<Behavior>>,
    pause: Arc<DeliveryPause>,
) -> std::io::Result<()> {
    match tls {
        Tls::Implicit => {
            let stream = acceptor.accept(stream).await?;
            session(stream, true, &received, &behavior, &pause, true).await?;
        }
        Tls::StartTls => {
            if let Some(stream) = session(stream, false, &received, &behavior, &pause, true).await?
            {
                let stream = acceptor.accept(stream).await?;
                session(stream, true, &received, &behavior, &pause, false).await?;
            }
        }
    }
    Ok(())
}

/// Process SMTP commands over the stream. Return the stream when the client
/// requests TLS on an unencrypted connection.
async fn session<S: AsyncRead + AsyncWrite + Unpin>(
    stream: S,
    secure: bool,
    received: &Arc<Mutex<Vec<Received>>>,
    behavior: &Arc<Mutex<Behavior>>,
    pause: &DeliveryPause,
    greet: bool,
) -> std::io::Result<Option<S>> {
    let mut stream = BufReader::new(stream);
    let current = *behavior.lock().unwrap();
    if current == Behavior::Silent {
        tokio::time::sleep(std::time::Duration::from_secs(120)).await;
        return Ok(None);
    }
    if greet {
        stream
            .get_mut()
            .write_all(b"220 localhost ESMTP reference test endpoint\r\n")
            .await?;
    }

    let mut from = String::new();
    let mut to = Vec::new();
    let mut authenticated = false;
    let mut line = String::new();
    loop {
        line.clear();
        if stream.read_line(&mut line).await? == 0 {
            return Ok(None);
        }
        let command = line.trim_end().to_owned();
        let upper = command.to_ascii_uppercase();
        let reply: Vec<u8> = if upper.starts_with("EHLO") || upper.starts_with("HELO") {
            if secure {
                b"250-localhost\r\n250-AUTH PLAIN LOGIN\r\n250 SIZE 20000000\r\n".to_vec()
            } else {
                b"250-localhost\r\n250-STARTTLS\r\n250 SIZE 20000000\r\n".to_vec()
            }
        } else if upper == "STARTTLS" && !secure {
            stream
                .get_mut()
                .write_all(b"220 2.0.0 Ready to start TLS\r\n")
                .await?;
            return Ok(Some(stream.into_inner()));
        } else if upper.starts_with("AUTH") {
            authenticated = true;
            b"235 2.7.0 Authentication successful\r\n".to_vec()
        } else if upper.starts_with("MAIL FROM") {
            if !secure {
                b"530 5.7.0 Must issue a STARTTLS command first\r\n".to_vec()
            } else {
                from = command[10..].trim().to_owned();
                to.clear();
                b"250 2.1.0 Ok\r\n".to_vec()
            }
        } else if upper.starts_with("RCPT TO") {
            match *behavior.lock().unwrap() {
                Behavior::Accept | Behavior::Silent | Behavior::PauseBeforeAcceptance => {
                    to.push(command[8..].trim().to_owned());
                    b"250 2.1.5 Ok\r\n".to_vec()
                }
                Behavior::Transient => b"451 4.3.0 Try again later\r\n".to_vec(),
                Behavior::Permanent => b"550 5.1.1 Mailbox unavailable\r\n".to_vec(),
            }
        } else if upper == "DATA" {
            stream
                .get_mut()
                .write_all(b"354 End data with <CR><LF>.<CR><LF>\r\n")
                .await?;
            let mut data = String::new();
            loop {
                let mut part = String::new();
                if stream.read_line(&mut part).await? == 0 {
                    return Ok(None);
                }
                if part == ".\r\n" {
                    break;
                }
                data.push_str(&part);
            }
            if current == Behavior::PauseBeforeAcceptance {
                assert!(secure);
                pause.waiting.notify_one();
                pause.release.notified().await;
            }
            received.lock().unwrap().push(Received {
                from: from.clone(),
                to: to.clone(),
                data,
                authenticated,
            });
            b"250 2.0.0 Ok: queued\r\n".to_vec()
        } else if upper == "RSET" || upper == "NOOP" {
            b"250 2.0.0 Ok\r\n".to_vec()
        } else if upper == "QUIT" {
            stream.get_mut().write_all(b"221 2.0.0 Bye\r\n").await?;
            return Ok(None);
        } else {
            b"502 5.5.2 Command not recognized\r\n".to_vec()
        };
        stream.get_mut().write_all(&reply).await?;
    }
}
