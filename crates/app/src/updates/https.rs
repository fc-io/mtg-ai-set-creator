//! HTTPS for updates, trusting the certificates the operating system
//! trusts, as browsers do: the Keychain on macOS, the certificate store
//! on Windows, the system's CA bundle on Linux (`/etc/ssl/certs`,
//! `/etc/pki/…`). So updates work behind a proxy that inspects TLS (a
//! company's or school's network, an antivirus scanning HTTPS) once its
//! root certificate is installed in the system, where those put it.
//! Velopack's own downloads trust only the Mozilla roots built into it,
//! which is why the app fetches the feed and packages itself
//! ([`super::source`]).
//!
//! `SSL_CERT_FILE` or `SSL_CERT_DIR` (PEM certificates) replace the
//! system's, as in OpenSSL and curl. A Linux without a CA bundle falls
//! back to the Mozilla roots built in.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use ureq::tls::{Certificate, PemItem, RootCerts, TlsConfig};

/// Which certificates HTTPS trusts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trust {
    /// The operating system's verifier and store (`rustls-platform-verifier`).
    System,
    /// The certificates in these PEM files (`SSL_CERT_FILE`, `SSL_CERT_DIR`).
    Files(Vec<PathBuf>),
    /// Only the built-in Mozilla roots (no system store to read).
    BuiltIn,
}

/// The trust this process uses, from its environment.
pub fn trust() -> Trust {
    let var = |name| std::env::var_os(name).map(PathBuf::from).filter(|path| !path.as_os_str().is_empty());
    choose(var("SSL_CERT_FILE"), var("SSL_CERT_DIR"), system_store_found())
}

/// `SSL_CERT_FILE` and `SSL_CERT_DIR` win; else the system's, if it has any.
fn choose(file: Option<PathBuf>, dir: Option<PathBuf>, system: bool) -> Trust {
    let mut files: Vec<PathBuf> = file.into_iter().collect();
    if let Some(dir) = dir {
        let mut in_dir: Vec<PathBuf> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_file())
            .collect();
        in_dir.sort();
        files.extend(in_dir);
    }
    match (files.is_empty(), system) {
        (false, _) => Trust::Files(files),
        (true, true) => Trust::System,
        (true, false) => Trust::BuiltIn,
    }
}

/// Whether the system has certificates to trust: macOS and Windows always
/// do; a Linux may have no CA bundle (a minimal container), where the
/// platform verifier fails every request.
fn system_store_found() -> bool {
    #[cfg(target_os = "linux")]
    {
        !rustls_native_certs::load_native_certs().certs.is_empty()
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
}

/// The certificates in PEM `files` (unreadable files and other PEM items skipped).
fn certificates(files: &[PathBuf]) -> Vec<Certificate<'static>> {
    files
        .iter()
        .filter_map(|path| std::fs::read(path).ok())
        .flat_map(|pem| {
            ureq::tls::parse_pem(&pem)
                .filter_map(|item| match item {
                    Ok(PemItem::Certificate(cert)) => Some(cert),
                    _ => None,
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Files without a certificate in them leave the system's.
fn root_certs(trust: &Trust) -> RootCerts {
    match trust {
        Trust::System => RootCerts::PlatformVerifier,
        Trust::BuiltIn => RootCerts::WebPki,
        Trust::Files(files) => match certificates(files) {
            certs if certs.is_empty() => RootCerts::PlatformVerifier,
            certs => RootCerts::Specific(Arc::new(certs)),
        },
    }
}

/// An agent trusting `trust`; proxies from `HTTPS_PROXY`, `ALL_PROXY`
/// and `NO_PROXY` (and Windows' proxy setting), as before.
pub fn agent_with(trust: &Trust) -> ureq::Agent {
    let tls = TlsConfig::builder().root_certs(root_certs(trust)).build();
    ureq::Agent::config_builder().tls_config(tls).build().into()
}

/// The agent every update request goes through.
pub fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| agent_with(&trust()))
}

/// What About and `update` say about it.
pub fn describe(trust: &Trust) -> String {
    match trust {
        Trust::System => "the system's certificates".to_string(),
        Trust::BuiltIn => "the built-in certificates (no system store found)".to_string(),
        Trust::Files(files) => {
            let shown: Vec<String> = files.iter().take(2).map(|path| shown(path)).collect();
            let more = if files.len() > 2 { format!(" and {} more", files.len() - 2) } else { String::new() };
            format!("the certificates in {}{more} (SSL_CERT_FILE/SSL_CERT_DIR)", shown.join(", "))
        }
    }
}

fn shown(path: &Path) -> String {
    path.display().to_string() // slash-ok: a filesystem path shown as is
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_store_unless_ssl_cert_file_or_dir_says_otherwise() {
        assert_eq!(choose(None, None, true), Trust::System);
        assert_eq!(choose(None, None, false), Trust::BuiltIn);
        let file = PathBuf::from("/etc/proxy-ca.pem");
        assert_eq!(choose(Some(file.clone()), None, true), Trust::Files(vec![file]));

        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("b.pem"), "").unwrap();
        std::fs::write(dir.path().join("a.pem"), "").unwrap();
        let in_dir = vec![dir.path().join("a.pem"), dir.path().join("b.pem")];
        assert_eq!(choose(None, Some(dir.path().into()), true), Trust::Files(in_dir));
        // An empty folder is no reason to drop the system's.
        let empty = tempfile::tempdir().unwrap();
        assert_eq!(choose(None, Some(empty.path().into()), true), Trust::System);
    }

    /// The agent is built with the OS verifier (ureq panics on the first
    /// request without its `platform-verifier` feature).
    #[test]
    fn the_agent_uses_the_platform_verifier() {
        assert!(matches!(root_certs(&Trust::System), RootCerts::PlatformVerifier));
        let agent = agent_with(&Trust::System);
        assert!(matches!(agent.config().tls_config().root_certs(), RootCerts::PlatformVerifier));
    }

    #[test]
    fn ssl_cert_files_replace_the_system_store() {
        let dir = tempfile::tempdir().unwrap();
        let pem = dir.path().join("ca.pem");
        std::fs::write(&pem, format!("not a certificate\n{AMAZON_ROOT_CA_3}")).unwrap();
        assert_eq!(certificates(std::slice::from_ref(&pem)).len(), 1);
        let RootCerts::Specific(all) = root_certs(&Trust::Files(vec![pem])) else { panic!("not the file's") };
        assert_eq!(all.len(), 1);
        let missing = Trust::Files(vec![dir.path().join("missing.pem")]);
        assert!(matches!(root_certs(&missing), RootCerts::PlatformVerifier));
    }

    /// A public root, as a test certificate.
    const AMAZON_ROOT_CA_3: &str = "-----BEGIN CERTIFICATE-----
MIIBtjCCAVugAwIBAgITBmyf1XSXNmY/Owua2eiedgPySjAKBggqhkjOPQQDAjA5
MQswCQYDVQQGEwJVUzEPMA0GA1UEChMGQW1hem9uMRkwFwYDVQQDExBBbWF6b24g
Um9vdCBDQSAzMB4XDTE1MDUyNjAwMDAwMFoXDTQwMDUyNjAwMDAwMFowOTELMAkG
A1UEBhMCVVMxDzANBgNVBAoTBkFtYXpvbjEZMBcGA1UEAxMQQW1hem9uIFJvb3Qg
Q0EgMzBZMBMGByqGSM49AgEGCCqGSM49AwEHA0IABCmXp8ZBf8ANm+gBG1bG8lKl
ui2yEujSLtf6ycXYqm0fc4E7O5hrOXwzpcVOho6AF2hiRVd9RFgdszflZwjrZt6j
QjBAMA8GA1UdEwEB/wQFMAMBAf8wDgYDVR0PAQH/BAQDAgGGMB0GA1UdDgQWBBSr
ttvXBp43rDCGB5Fwx5zEGbF4wDAKBggqhkjOPQQDAgNJADBGAiEA4IWSoxe3jfkr
BqWTrBqYaGFy+uGh0PsceGCmQ5nFuMQCIQCcAu/xlJyzlvnrxir4tiz+OpAUFteM
YyRIHN8wfdVoOw==
-----END CERTIFICATE-----
";
}
