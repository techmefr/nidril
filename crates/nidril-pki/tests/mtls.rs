use nidril_pki::{
    agent_tls, controller_tls, Authority, InvitationError, Invitations, Keys, Role, Validity,
};
use rustls::{
    pki_types::{CertificateDer, ServerName},
    ClientConfig, ClientConnection, RootCertStore, ServerConfig, ServerConnection,
};
use std::sync::Arc;
use time::{Duration, OffsetDateTime};

fn now() -> OffsetDateTime {
    OffsetDateTime::now_utc()
}

fn hours(from: i64, lifetime: i64) -> Validity {
    Validity {
        from: now() + Duration::hours(from),
        lifetime: Duration::hours(lifetime),
    }
}

struct Party {
    keys: Keys,
    certificate: CertificateDer<'static>,
}

fn party(ca: &Authority, name: &str, role: Role, validity: Validity) -> Party {
    let keys = Keys::generate().unwrap();
    let request = keys.signing_request().unwrap();
    let certificate = ca.issue(&request, name, role, validity).unwrap();
    Party { keys, certificate }
}

fn controller(ca: &Authority) -> ServerConfig {
    let p = party(ca, "controller.internal", Role::Controller, hours(-1, 2));
    controller_tls(ca.certificate(), p.certificate, &p.keys).unwrap()
}

fn agent(trusted: &Authority, p: &Party) -> ClientConfig {
    agent_tls(trusted.certificate(), p.certificate.clone(), &p.keys).unwrap()
}

/// Run a handshake in memory; `true` only if both sides accept each other.
fn handshake(client: ClientConfig, server: ServerConfig) -> bool {
    let name = ServerName::try_from("controller.internal").unwrap();
    let mut client = ClientConnection::new(Arc::new(client), name).unwrap();
    let mut server = ServerConnection::new(Arc::new(server)).unwrap();
    for _ in 0..10 {
        let mut wire = Vec::new();
        while client.wants_write() {
            client.write_tls(&mut wire).unwrap();
        }
        let mut wire = wire.as_slice();
        while !wire.is_empty() {
            server.read_tls(&mut wire).unwrap();
            if server.process_new_packets().is_err() {
                return false;
            }
        }
        let mut wire = Vec::new();
        while server.wants_write() {
            server.write_tls(&mut wire).unwrap();
        }
        let mut wire = wire.as_slice();
        while !wire.is_empty() {
            client.read_tls(&mut wire).unwrap();
            if client.process_new_packets().is_err() {
                return false;
            }
        }
        if !client.is_handshaking() && !server.is_handshaking() {
            return true;
        }
    }
    false
}

#[test]
fn an_enrolled_agent_and_the_controller_accept_each_other() {
    let ca = Authority::generate(hours(-1, 24)).unwrap();
    let p = party(&ca, "lab", Role::Agent, hours(-1, 2));
    assert!(handshake(agent(&ca, &p), controller(&ca)));
}

#[test]
fn a_certificate_from_another_authority_is_refused() {
    let ca = Authority::generate(hours(-1, 24)).unwrap();
    let other = Authority::generate(hours(-1, 24)).unwrap();
    let p = party(&other, "lab", Role::Agent, hours(-1, 2));
    assert!(!handshake(agent(&ca, &p), controller(&ca)));
}

#[test]
fn an_expired_agent_certificate_is_refused() {
    let ca = Authority::generate(hours(-10, 24)).unwrap();
    let p = party(&ca, "lab", Role::Agent, hours(-5, 1));
    assert!(!handshake(agent(&ca, &p), controller(&ca)));
}

#[test]
fn a_controller_certificate_cannot_pose_as_an_agent() {
    let ca = Authority::generate(hours(-1, 24)).unwrap();
    let p = party(&ca, "lab", Role::Controller, hours(-1, 2));
    assert!(!handshake(agent(&ca, &p), controller(&ca)));
}

#[test]
fn a_connection_without_a_certificate_is_refused() {
    let ca = Authority::generate(hours(-1, 24)).unwrap();
    let mut roots = RootCertStore::empty();
    roots.add(ca.certificate()).unwrap();
    let anonymous = ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::aws_lc_rs::default_provider(),
    ))
    .with_safe_default_protocol_versions()
    .unwrap()
    .with_root_certificates(roots)
    .with_no_client_auth();
    assert!(!handshake(anonymous, controller(&ca)));
}

#[test]
fn an_invitation_works_once_and_only_in_time() {
    let mut invitations = Invitations::default();
    let later = now() + Duration::minutes(10);
    let token = invitations.invite("lab", later).unwrap();
    assert_eq!(invitations.redeem(&token, now()).unwrap(), "lab");
    assert_eq!(
        invitations.redeem(&token, now()),
        Err(InvitationError::Refused)
    );
    let expired = invitations.invite("lab", later).unwrap();
    assert_eq!(
        invitations.redeem(&expired, later),
        Err(InvitationError::Refused)
    );
    assert_eq!(
        invitations.redeem("guess", now()),
        Err(InvitationError::Refused)
    );
}

#[test]
fn a_certificate_bears_its_own_name_and_not_that_of_its_authority() {
    let ca = Authority::generate(hours(-1, 2)).unwrap();
    let issued = party(&ca, "fleet.internal", Role::Controller, hours(-1, 2));
    let times = |text: &str| {
        let bytes = issued.certificate.as_ref();
        bytes
            .windows(text.len())
            .filter(|part| *part == text.as_bytes())
            .count()
    };
    assert_eq!(times("fleet.internal"), 2, "as its subject and as a host");
    assert_eq!(times("rcgen self signed cert"), 1, "as its issuer alone");
}
