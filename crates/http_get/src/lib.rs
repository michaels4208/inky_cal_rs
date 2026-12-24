//! Downloads data over HTTP(S) for the fetch crates.

use std::{error, fmt, sync::Arc, time::Duration};

use ureq::{
    Agent,
    tls::{TlsConfig, TlsProvider},
};

const TIMEOUT: Duration = Duration::from_secs(60);
const MAX_BYTES: u64 = 50 * 1024 * 1024;

/// Messages never include the URL, since it can hold private details.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    InvalidUrl,
    /// The server answered with this HTTP status.
    Status(u16),
    /// The download failed for another reason.
    Failed(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::InvalidUrl => write!(f, "the link is not a valid URL"),
            Error::Status(status) => write!(f, "the server returned HTTP {status}"),
            Error::Failed(reason) => write!(f, "download failed: {reason}"),
        }
    }
}

impl error::Error for Error {}

/// Downloads an `https` or `http` URL.
pub fn get(url: &str) -> Result<Vec<u8>, Error> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(Error::InvalidUrl);
    }
    // Deprecated only for lacking post-quantum algorithms. Its replacement,
    // aws-lc-rs, needs a full C cross toolchain to build for the Raspberry Pi.
    #[allow(deprecated)]
    let crypto = rustls::crypto::ring::default_provider();
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .unversioned_rustls_crypto_provider(Arc::new(crypto))
        .build();
    let agent: Agent = Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .tls_config(tls)
        .build()
        .into();
    agent
        .get(url)
        .call()
        .and_then(|mut response| {
            response
                .body_mut()
                .with_config()
                .limit(MAX_BYTES)
                .read_to_vec()
        })
        .map_err(|error| match error {
            ureq::Error::StatusCode(status) => Error::Status(status),
            // These can quote the URL.
            ureq::Error::BadUri(_) | ureq::Error::Http(_) => Error::InvalidUrl,
            error => Error::Failed(error.to_string()),
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
        thread,
    };

    /// Serves one canned HTTP response and returns its URL.
    fn serve(response: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/secret-token.ics", listener.local_addr().unwrap());
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0; 4096]);
            stream.write_all(response.as_bytes()).unwrap();
        });
        url
    }

    #[test]
    fn downloads_the_body() {
        let url = serve("HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello");
        assert_eq!(get(&url).unwrap(), b"hello");
    }

    #[test]
    fn errors_do_not_reveal_the_url() {
        let url = serve("HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
        assert_eq!(get(&url), Err(Error::Status(404)));

        for url in ["secret", "ftp://secret", "https://secret token/"] {
            let error = get(url).unwrap_err();
            assert!(
                !format!("{error} {error:?}").contains("secret"),
                "{error:?}"
            );
        }
        // Nothing listens on port 1.
        let error = get("http://127.0.0.1:1/secret").unwrap_err();
        assert!(
            !format!("{error} {error:?}").contains("secret"),
            "{error:?}"
        );
    }
}
