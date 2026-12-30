use nidril_publish::{serve, Config, Event, Outcome, Publisher, Secrets};
use std::{net::TcpListener, path::Path, sync::Arc};

const USAGE: &str = "usage:
  nidril-publish serve <config.json> <secrets-dir>
  nidril-publish publish <config.json> <secrets-dir> <commit>
  nidril-publish promote <config.json> <secrets-dir> <release>
  nidril-publish history <config.json> <secrets-dir>
  nidril-publish job <config.json> <secrets-dir> <id>
  nidril-publish retry <config.json> <secrets-dir> <id>";

fn run() -> Outcome<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let load = |config: &str, secrets: &str| -> Outcome<Publisher> {
        Publisher::new(
            Config::load(Path::new(config))?,
            Secrets::load(Path::new(secrets))?
                .with_build(&Config::load(Path::new(config))?, Path::new(secrets))?,
        )
    };
    match args.as_slice() {
        ["serve", config, secrets] => {
            let publisher = load(config, secrets)?;
            let address = Config::load(Path::new(config))?.listen;
            serve(Arc::new(publisher), TcpListener::bind(address)?)
        }
        // The running service picks it up, and still refuses what is not approved.
        ["publish", config, secrets, commit] => {
            let event = Event::Git(commit.parse()?);
            let (id, _) = load(config, secrets)?.accept_by(&event, "operator")?;
            println!("job {id}");
            Ok(())
        }
        ["promote", config, secrets, release] => {
            let event = Event::Promote(release.parse()?);
            let (id, _) = load(config, secrets)?.accept_by(&event, "operator")?;
            println!("job {id}");
            Ok(())
        }
        ["history", config, secrets] => {
            for (id, state, report) in load(config, secrets)?.history()? {
                let told: Vec<&str> = report
                    .lines()
                    .filter(|l| l.starts_with("release=") || l.starts_with("initiator="))
                    .collect();
                println!("{id} {state:?} {}", told.join(" "));
            }
            Ok(())
        }
        ["job", config, secrets, id] => {
            let (state, report) = load(config, secrets)?.job(id.parse()?)?;
            println!("{state:?}\n{report}");
            Ok(())
        }
        ["retry", config, secrets, id] => {
            println!("job {}", load(config, secrets)?.retry(id.parse()?)?);
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
