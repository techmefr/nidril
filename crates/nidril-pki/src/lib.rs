//! Internal certificate authority and mutual TLS between the controller and its
//! agents. An agent keeps its private key: only a signing request travels.

mod invitation;

pub use invitation::{InvitationError, Invitations};

use rcgen::{
    BasicConstraints, CertificateParams, CertificateSigningRequestParams, DistinguishedName,
    DnType, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyPair, KeyUsagePurpose,
};
use rustls::{
    crypto::aws_lc_rs::default_provider,
    pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer},
    server::WebPkiClientVerifier,
    ClientConfig, RootCertStore, ServerConfig,
};
use std::{fmt, sync::Arc};
use time::{Duration, OffsetDateTime};

#[derive(Debug)]
pub enum PkiError {
    Certificate(rcgen::Error),
    Tls(rustls::Error),
    Verifier(rustls::server::VerifierBuilderError),
}

impl fmt::Display for PkiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Certificate(e) => write!(f, "certificate error: {e}"),
            Self::Tls(e) => write!(f, "TLS error: {e}"),
            Self::Verifier(e) => write!(f, "client verifier error: {e}"),
        }
    }
}
impl std::error::Error for PkiError {}

impl From<rcgen::Error> for PkiError {
    fn from(e: rcgen::Error) -> Self {
        Self::Certificate(e)
    }
}
impl From<rustls::Error> for PkiError {
    fn from(e: rustls::Error) -> Self {
        Self::Tls(e)
    }
}
impl From<rustls::server::VerifierBuilderError> for PkiError {
    fn from(e: rustls::server::VerifierBuilderError) -> Self {
        Self::Verifier(e)
    }
}

/// A key pair created where it will be used. The key is never serialised to
/// another party.
pub struct Keys(KeyPair);

impl Keys {
    pub fn generate() -> Result<Self, PkiError> {
        Ok(Self(KeyPair::generate()?))
    }

    pub fn signing_request(&self) -> Result<Vec<u8>, PkiError> {
        let request = CertificateParams::default().serialize_request(&self.0)?;
        Ok(request.der().to_vec())
    }

    /// For the owner's own disk only: it is never sent anywhere.
    pub fn to_der(&self) -> Vec<u8> {
        self.0.serialize_der()
    }

    pub fn from_der(der: &[u8]) -> Result<Self, PkiError> {
        Ok(Self(KeyPair::try_from(der)?))
    }

    fn private(&self) -> PrivateKeyDer<'static> {
        PrivatePkcs8KeyDer::from(self.0.serialize_der()).into()
    }
}

#[derive(Clone, Copy)]
pub enum Role {
    Controller,
    Agent,
    Operator,
}

#[derive(Clone, Copy)]
pub struct Validity {
    pub from: OffsetDateTime,
    pub lifetime: Duration,
}

pub struct Authority {
    issuer: Issuer<'static, KeyPair>,
    certificate: CertificateDer<'static>,
}

impl Authority {
    pub fn generate(validity: Validity) -> Result<Self, PkiError> {
        let key = KeyPair::generate()?;
        let params = authority_params(validity);
        let certificate = params.self_signed(&key)?.der().clone();
        Ok(Self {
            issuer: Issuer::new(params, key),
            certificate,
        })
    }

    /// Reload an authority from what it saved. The validity must be the one it
    /// was generated with.
    pub fn restore(
        key: &[u8],
        certificate: CertificateDer<'static>,
        validity: Validity,
    ) -> Result<Self, PkiError> {
        let key = KeyPair::try_from(key)?;
        Ok(Self {
            issuer: Issuer::new(authority_params(validity), key),
            certificate,
        })
    }

    pub fn key_der(&self) -> Vec<u8> {
        self.issuer.key().serialize_der()
    }

    pub fn certificate(&self) -> CertificateDer<'static> {
        self.certificate.clone()
    }

    /// Sign the public key of a request. Name, role and lifetime are decided
    /// here: nothing else the request asks for is kept.
    pub fn issue(
        &self,
        request: &[u8],
        name: &str,
        role: Role,
        validity: Validity,
    ) -> Result<CertificateDer<'static>, PkiError> {
        let request = CertificateSigningRequestParams::from_der(&request.into())?;
        let mut params = CertificateParams::new(vec![name.to_string()])?;
        // Under the name of the authority, it would pass for one that signed
        // itself: OpenSSL, and all that is built on it, refuses that.
        params.distinguished_name = DistinguishedName::new();
        params.distinguished_name.push(DnType::CommonName, name);
        params.use_authority_key_identifier_extension = true;
        params.is_ca = IsCa::ExplicitNoCa;
        params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        params.extended_key_usages = vec![match role {
            Role::Controller => ExtendedKeyUsagePurpose::ServerAuth,
            Role::Agent | Role::Operator => ExtendedKeyUsagePurpose::ClientAuth,
        }];
        params.not_before = validity.from;
        params.not_after = validity.from + validity.lifetime;
        Ok(params
            .signed_by(&request.public_key, &self.issuer)?
            .der()
            .clone())
    }
}

fn authority_params(validity: Validity) -> CertificateParams {
    let mut params = CertificateParams::default();
    params.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
    params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    params.not_before = validity.from;
    params.not_after = validity.from + validity.lifetime;
    params
}

fn roots(authority: CertificateDer<'static>) -> Result<RootCertStore, PkiError> {
    let mut roots = RootCertStore::empty();
    roots.add(authority)?;
    Ok(roots)
}

/// The controller accepts no connection without a certificate from its own CA.
pub fn controller_tls(
    authority: CertificateDer<'static>,
    certificate: CertificateDer<'static>,
    keys: &Keys,
) -> Result<ServerConfig, PkiError> {
    let provider = Arc::new(default_provider());
    let verifier =
        WebPkiClientVerifier::builder_with_provider(Arc::new(roots(authority)?), provider.clone())
            .build()?;
    Ok(ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .with_client_cert_verifier(verifier)
        .with_single_cert(vec![certificate], keys.private())?)
}

pub fn agent_tls(
    authority: CertificateDer<'static>,
    certificate: CertificateDer<'static>,
    keys: &Keys,
) -> Result<ClientConfig, PkiError> {
    Ok(
        ClientConfig::builder_with_provider(Arc::new(default_provider()))
            .with_protocol_versions(&[&rustls::version::TLS13])?
            .with_root_certificates(roots(authority)?)
            .with_client_auth_cert(vec![certificate], keys.private())?,
    )
}
