use crate::{
    files::{create_private, replace},
    Outcome,
};
use nidril_core::job::Observation;
use nidril_net::Controller;
use nidril_pki::{controller_tls, Authority, Keys, Role, Validity};
use nidril_store::{Decision, Store};
use std::{fs, net::TcpListener, path::Path, sync::Arc, time::Duration as Wait};
use time::{Duration, OffsetDateTime};

pub const NAME: &str = "nidril-controller";
const AUTHORITY_DAYS: i64 = 825;
pub const LEAF_DAYS: i64 = 90;
const RENEW_DAYS: u64 = 30;

pub fn validity(from: OffsetDateTime, days: i64) -> Validity {
    Validity {
        from,
        lifetime: Duration::days(days),
    }
}

pub fn open(dir: &Path) -> Result<Controller, Box<dyn std::error::Error>> {
    Ok(Controller::new(Store::open(&dir.join("state.db"))?))
}

pub fn authority(dir: &Path) -> Result<Authority, Box<dyn std::error::Error>> {
    let from: i64 = fs::read_to_string(dir.join("ca.from"))?.trim().parse()?;
    let from = OffsetDateTime::from_unix_timestamp(from)?;
    Ok(Authority::restore(
        &fs::read(dir.join("ca.key"))?,
        fs::read(dir.join("ca.crt"))?.into(),
        validity(from, AUTHORITY_DAYS),
    )?)
}

/// Create the authority once. The controller's own certificate is renewed at
/// every start.
pub fn init(dir: &Path) -> Outcome {
    let now = OffsetDateTime::now_utc().replace_nanosecond(0)?;
    if !dir.join("ca.crt").exists() {
        let fresh = Authority::generate(validity(now, AUTHORITY_DAYS))?;
        create_private(&dir.join("ca.key"), &fresh.key_der())?;
        replace(
            &dir.join("ca.from"),
            now.unix_timestamp().to_string().as_bytes(),
        )?;
        replace(&dir.join("ca.crt"), &fresh.certificate())?;
    }
    let keys = match fs::read(dir.join("controller.key")) {
        Ok(der) => Keys::from_der(&der)?,
        Err(_) => {
            let keys = Keys::generate()?;
            create_private(&dir.join("controller.key"), &keys.to_der())?;
            keys
        }
    };
    let certificate = authority(dir)?.issue(
        &keys.signing_request()?,
        NAME,
        Role::Controller,
        validity(now, LEAF_DAYS),
    )?;
    replace(&dir.join("controller.crt"), &certificate)?;
    open(dir)?;
    Ok(())
}

pub fn serve(dir: &Path, listen: &str) -> Outcome {
    let keys = Keys::from_der(&fs::read(dir.join("controller.key"))?)?;
    let tls = controller_tls(
        authority(dir)?.certificate(),
        fs::read(dir.join("controller.crt"))?.into(),
        &keys,
    )?;
    let day = 86_400;
    let controller = Arc::new(open(dir)?.renewing(
        authority(dir)?,
        Wait::from_secs(LEAF_DAYS.unsigned_abs() * day),
        Wait::from_secs(RENEW_DAYS * day),
    ));
    let listener = TcpListener::bind(listen)?;
    controller.serve(listener, Arc::new(tls), Wait::from_secs(30))?;
    Ok(())
}

/// Sign an agent's request and enrol the certificate until it expires.
pub fn issue(dir: &Path, request: &Path, agent: &str, out: &Path, days: Option<i64>) -> Outcome {
    let days = days.unwrap_or(LEAF_DAYS);
    if !(1..=LEAF_DAYS).contains(&days) {
        return Err(format!("a certificate lasts 1 to {LEAF_DAYS} days").into());
    }
    let now = OffsetDateTime::now_utc();
    let certificate =
        authority(dir)?.issue(&fs::read(request)?, agent, Role::Agent, validity(now, days))?;
    let expires = u64::try_from((now + Duration::days(days)).unix_timestamp())?;
    let mut store = Store::open(&dir.join("state.db"))?;
    record(
        &mut store,
        "grant",
        agent,
        &format!("certificate until {expires}"),
    )?;
    let controller = Controller::new(store);
    controller.enrol_until(&certificate, agent, expires)?;
    replace(out, &certificate)?;
    replace(
        &out.with_file_name("ca.crt"),
        &authority(dir)?.certificate(),
    )?;
    Ok(())
}

/// Local commands are trusted by file permissions, and still recorded.
pub fn record(store: &mut Store, verb: &str, target: &str, reference: &str) -> Outcome {
    store.record_decision(&Decision {
        actor: "local-admin".into(),
        verb: verb.into(),
        target: target.into(),
        resource: String::new(),
        reference: reference.into(),
        allowed: true,
        at: 0,
    })?;
    Ok(())
}

/// Forget every certificate of an agent; the running service sees it at once.
pub fn revoke(dir: &Path, agent: &str) -> Outcome {
    let mut store = Store::open(&dir.join("state.db"))?;
    record(&mut store, "revoke", agent, "")?;
    Controller::new(store).revoke(agent)?;
    Ok(())
}

pub fn submit(dir: &Path, agent: &str, key: &str, action: &str) -> Outcome {
    let mut store = Store::open(&dir.join("state.db"))?;
    record(&mut store, "submit", agent, &format!("{key}: {action}"))?;
    println!(
        "{}",
        Controller::new(store).submit_action(agent, key, action)?
    );
    Ok(())
}

pub fn job(dir: &Path, id: i64) -> Outcome {
    println!("{:?}", open(dir)?.job_state(id)?);
    Ok(())
}

pub fn cancel(dir: &Path, id: i64) -> Outcome {
    let mut store = Store::open(&dir.join("state.db"))?;
    let target = store.job(id)?.target;
    record(&mut store, "cancel", &target, &id.to_string())?;
    println!("{:?}", Controller::new(store).cancel(id)?);
    Ok(())
}

/// State what an inspection of the host showed for a job in doubt.
pub fn reconcile(dir: &Path, id: i64, seen: &str) -> Outcome {
    let observed = match seen {
        "applied" => Observation::Applied,
        "not-applied" => Observation::NotApplied,
        other => return Err(format!("applied or not-applied, not {other}").into()),
    };
    let mut store = Store::open(&dir.join("state.db"))?;
    let target = store.job(id)?.target;
    record(&mut store, "reconcile", &target, &format!("{id}: {seen}"))?;
    Controller::new(store).reconcile(id, observed)?;
    Ok(())
}
