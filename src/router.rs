use crate::db::Sample;
use anyhow::{Context, Result, ensure};
use reqwest::{Client, Url};
use rustls::{
    DigitallySignedStruct, Error, SignatureScheme,
    client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    crypto::{WebPkiSupportedAlgorithms, verify_tls12_signature, verify_tls13_signature},
    pki_types::{CertificateDer, ServerName, UnixTime},
};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{env, fs, sync::Arc, time::Duration};

#[derive(Debug)]
struct Pin(String, WebPkiSupportedAlgorithms);

impl ServerCertVerifier for Pin {
    fn verify_server_cert(
        &self,
        cert: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        if format!("{:x}", Sha256::digest(cert.as_ref())) != self.0 {
            return Err(Error::General("certificate pin mismatch".into()));
        }
        let (_, x509) = x509_parser::parse_x509_certificate(cert.as_ref())
            .map_err(|_| Error::General("invalid certificate".into()))?;
        let validity = x509.validity();
        if !(validity.not_before.timestamp()..=validity.not_after.timestamp())
            .contains(&(now.as_secs() as i64))
        {
            return Err(Error::General("invalid certificate date".into()));
        }
        Ok(ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        m: &[u8],
        cert: &CertificateDer<'_>,
        sig: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls12_signature(m, cert, sig, &self.1)
    }
    fn verify_tls13_signature(
        &self,
        m: &[u8],
        cert: &CertificateDer<'_>,
        sig: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(m, cert, sig, &self.1)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.1.supported_schemes()
    }
}

pub struct Router {
    client: Client,
    base: Url,
    user: String,
    password: String,
    wan: String,
}

#[derive(Deserialize)]
struct Resource {
    uptime: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Interface {
    #[serde(default, rename = ".id")]
    id: String,
    name: String,
    rx_byte: String,
    tx_byte: String,
    running: String,
}

fn uptime(value: &str) -> Result<i64> {
    let mut total = 0i64;
    let mut n = None;
    for c in value.chars() {
        if let Some(d) = c.to_digit(10) {
            n = Some(i64::from(d) + n.unwrap_or(0) * 10);
            ensure!(n.unwrap() <= u32::MAX as i64);
        } else {
            let unit = match c {
                'w' => 604800,
                'd' => 86400,
                'h' => 3600,
                'm' => 60,
                's' => 1,
                _ => anyhow::bail!("uptime"),
            };
            total += n.take().context("uptime")? * unit;
        }
    }
    ensure!(!value.is_empty() && n.is_none() && total <= u32::MAX as i64);
    Ok(total)
}

impl Router {
    pub fn new(wan: String) -> Result<Self> {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        let base = Url::parse(&env::var("ROUTER_URL")?)?;
        ensure!(
            base.scheme() == "https"
                && base.username().is_empty()
                && base.password().is_none()
                && base.path() == "/"
                && base.query().is_none()
                && base.fragment().is_none(),
            "ROUTER_URL must be an HTTPS origin"
        );
        let user = env::var("ROUTER_USER")?;
        let password = match env::var("ROUTER_PASSWORD") {
            Ok(value) if !value.is_empty() => value,
            _ => fs::read_to_string(env::var("PASSWORD_FILE")?)?
                .trim_end_matches(['\r', '\n'])
                .to_string(),
        };
        ensure!(!user.is_empty() && !password.is_empty() && !wan.is_empty());
        let mut builder = Client::builder()
            .no_proxy()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(4));
        let pin = env::var("CERT_SHA256")
            .unwrap_or_default()
            .replace(':', "")
            .to_ascii_lowercase();
        let ca = env::var("CA_FILE").unwrap_or_default();
        if !pin.is_empty() {
            ensure!(
                pin.len() == 64 && pin.bytes().all(|b| b.is_ascii_hexdigit()) && ca.is_empty(),
                "set one trust method"
            );
            let cfg = rustls::ClientConfig::builder_with_provider(Arc::new(
                rustls::crypto::aws_lc_rs::default_provider(),
            ))
            .with_safe_default_protocol_versions()?;
            let algorithms = cfg.crypto_provider().signature_verification_algorithms;
            let tls = cfg
                .dangerous()
                .with_custom_certificate_verifier(Arc::new(Pin(pin, algorithms)))
                .with_no_client_auth();
            builder = builder.use_preconfigured_tls(tls);
        } else if !ca.is_empty() {
            builder = builder.add_root_certificate(reqwest::Certificate::from_pem(&fs::read(ca)?)?);
        }
        Ok(Self {
            client: builder.build()?,
            base,
            user,
            password,
            wan,
        })
    }
    async fn get<T: serde::de::DeserializeOwned>(&self, path: &str, fields: &str) -> Result<T> {
        let mut url = self.base.join(path)?;
        if path == "rest/interface" {
            url.query_pairs_mut().append_pair("name", &self.wan);
        }
        url.query_pairs_mut().append_pair(".proplist", fields);
        let response = self
            .client
            .get(url)
            .basic_auth(&self.user, Some(&self.password))
            .send()
            .await?;
        ensure!(response.status().is_success());
        Ok(response.json().await?)
    }
    pub async fn poll(&self) -> Result<Sample> {
        let (interfaces, resource) = tokio::try_join!(
            self.get::<Vec<Interface>>("rest/interface", "name,rx-byte,tx-byte,running"),
            self.get::<Resource>("rest/system/resource", "uptime")
        )?;
        ensure!(interfaces.len() == 1);
        let i = interfaces.into_iter().next().unwrap();
        ensure!(i.name == self.wan && matches!(i.running.as_str(), "true" | "false"));
        let source = format!(
            "{:x}",
            Sha256::digest(format!("{}\0{}\0{}", self.base, self.wan, i.id))
        );
        Ok(Sample {
            at: chrono::Utc::now().timestamp_millis(),
            source,
            bytes: [i.rx_byte.parse()?, i.tx_byte.parse()?],
            uptime: uptime(&resource.uptime)?,
            running: i.running == "true",
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn router_uptime() {
        assert_eq!(uptime("1w6d11h30s").unwrap(), 13 * 86400 + 11 * 3600 + 30);
        assert!(uptime("12x").is_err());
        assert!(uptime("1h12").is_err());
    }
    #[tokio::test]
    async fn mock_router() {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
        use axum::{Json, Router as Mock, extract::Query, routing::get};
        use serde_json::json;
        use std::{
            collections::HashMap,
            sync::atomic::{AtomicU64, Ordering},
        };
        static RX: AtomicU64 = AtomicU64::new(9007199254740993);
        let app=Mock::new().route("/rest/interface",get(|Query(q):Query<HashMap<String,String>>| async move{
            assert_eq!(q["name"],"test /+&");
            assert_eq!(q[".proplist"],"name,rx-byte,tx-byte,running");
            Json(json!([{"name":"test /+&","running":"true","rx-byte":RX.fetch_add(125000000,Ordering::Relaxed).to_string(),"tx-byte":"0"}]))
        })).route("/rest/system/resource",get(||async{Json(json!({"uptime":"1w6d11h30s"}))}));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}/", listener.local_addr().unwrap())
            .parse()
            .unwrap();
        let task = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let router = Router {
            base,
            client: Client::builder().no_proxy().build().unwrap(),
            user: "reader".into(),
            password: "mock".into(),
            wan: "test /+&".into(),
        };
        let first = router.poll().await.unwrap();
        assert_eq!(first.bytes[0], 9007199254740993);
        assert_eq!(
            router.poll().await.unwrap().bytes[0] - first.bytes[0],
            125000000
        );
        task.abort();
    }
}
