use nidril_publish::{
    ondemand::serve_domains, serve, serve_signals, Access, Config, Event, Outcome, Publisher,
    Secrets, LINK_HOURS, TOKEN_DAYS,
};
use std::{
    io::{self, Write},
    net::TcpListener,
    path::Path,
    sync::Arc,
};

const USAGE: &str = "usage:
  nidril-publish serve <config.json> <secrets-dir>
  nidril-publish publish <config.json> <secrets-dir> <commit>
  nidril-publish promote <config.json> <secrets-dir> <release>
  nidril-publish promote <config.json> <secrets-dir> <preview> <commit> <digest>
  nidril-publish history <config.json> <secrets-dir>
  nidril-publish env <config.json> <secrets-dir> <file.env> [--apply]
  nidril-publish health <config.json> <secrets-dir>
  nidril-publish job <config.json> <secrets-dir> <id>
  nidril-publish retry <config.json> <secrets-dir> <id>
  nidril-publish stage <config.json> <secrets-dir> [advance | abandon]
  nidril-publish pages <config.json> <secrets-dir> [drop]
  nidril-publish copies <config.json> <secrets-dir> [<path>...]
  nidril-publish access <config.json> <secrets-dir> link <preview> [hours]
  nidril-publish access <config.json> <secrets-dir> token [days]
  nidril-publish access <config.json> <secrets-dir> list | log | revoke <id>
  nidril-publish signals <settings.json> <state-dir>
  nidril-publish domains <settings.json>";

/// The account behind sudo, when there is one.
fn operator() -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
    std::env::var("SUDO_USER")
        .ok()
        .filter(|name| !name.is_empty() && name.len() <= 64 && name.chars().all(plain))
        .unwrap_or_else(|| "operator".into())
}

/// Whoever reads may stop after the first line: nothing failed here.
fn say(text: &str) -> Outcome<()> {
    if text.is_empty() {
        return Ok(());
    }
    match io::stdout().write_all(format!("{text}\n").as_bytes()) {
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe => Err(e.into()),
        _ => Ok(()),
    }
}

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
        ["signals", settings, directory] => {
            serve_signals(Path::new(settings), Path::new(directory))
        }
        ["domains", settings] => serve_domains(Path::new(settings)),
        // The running service picks it up, and still refuses what is not approved.
        ["publish", config, secrets, commit] => {
            let event = Event::Git(commit.parse()?);
            let (id, _) = load(config, secrets)?.accept_by(&event, "operator")?;
            say(&format!("job {id}"))?;
            Ok(())
        }
        ["promote", config, secrets, release] => {
            let event = Event::Promote(release.parse()?);
            let (id, _) = load(config, secrets)?.accept_by(&event, "operator")?;
            say(&format!("job {id}"))?;
            Ok(())
        }
        ["promote", config, secrets, preview, commit, sealed] => {
            let (commit, sealed) = (commit.parse()?, sealed.parse()?);
            let publisher = load(config, secrets)?;
            let id = publisher.order_adoption(preview, &commit, &sealed, &operator())?;
            say(&format!("job {id}"))
        }
        ["history", config, secrets] => {
            let mut lines = Vec::new();
            for (id, state, report) in load(config, secrets)?.history()? {
                let told: Vec<&str> = report
                    .lines()
                    .filter(|l| l.starts_with("release=") || l.starts_with("initiator="))
                    .collect();
                lines.push(format!("{id} {state:?} {}", told.join(" ")));
            }
            say(&lines.join("\n"))
        }
        // Before the publisher can load: the secrets may not exist yet.
        ["env", config, secrets, file, rest @ ..] if rest.is_empty() || rest == ["--apply"] => {
            let told = nidril_publish::import_secrets(
                &Config::load(Path::new(config))?,
                Path::new(secrets),
                &std::fs::read_to_string(file)?,
                !rest.is_empty(),
            )?;
            say(told.trim_end())?;
            Ok(())
        }
        ["health", config, secrets] => {
            load(config, secrets)?.alive()?;
            say("alive")?;
            Ok(())
        }
        ["job", config, secrets, id] => {
            let (state, report) = load(config, secrets)?.job(id.parse()?)?;
            say(&format!("{state:?}\n{report}"))?;
            Ok(())
        }
        ["freeze", config, secrets, hours, reason @ ..] => {
            load(config, secrets)?.freeze(hours.parse()?, &reason.join(" "))?;
            say("nothing new goes live")
        }
        ["thaw", config, secrets] => {
            load(config, secrets)?.thaw()?;
            say("publications go live again")
        }
        ["halt", config, secrets, id] => {
            say(&format!("{:?}", load(config, secrets)?.halt(id.parse()?)?))?;
            Ok(())
        }
        ["retry", config, secrets, id] => {
            say(&format!(
                "job {}",
                load(config, secrets)?.retry(id.parse()?)?
            ))?;
            Ok(())
        }
        ["stage", config, secrets, rest @ ..] => {
            let publisher = load(config, secrets)?;
            let told = publisher.rollout()?;
            let value = |key: &str| {
                let found = told.split(' ').find_map(|word| word.strip_prefix(key));
                found.ok_or("no release is being rolled out")
            };
            let event = match rest {
                [] => {
                    say(&told.replace(' ', "\n"))?;
                    return Ok(());
                }
                ["advance"] => Event::Advance {
                    release: value("release=")?.parse()?,
                    from: value("share=")?.parse()?,
                },
                ["abandon"] => Event::Abandon(value("release=")?.parse()?),
                _ => return Err(USAGE.into()),
            };
            say(&format!("job {}", publisher.order(&event, &operator())?))?;
            Ok(())
        }
        ["pages", config, secrets, rest @ ..] => {
            let publisher = load(config, secrets)?;
            let told = publisher.kept()?;
            match rest {
                [] => say(&told.replace(' ', "\n"))?,
                ["drop"] => {
                    let found = told
                        .split(' ')
                        .find_map(|word| word.strip_prefix("release="));
                    let release = found.ok_or("no release is kept for its pages")?;
                    publisher.drop_pages(&release.parse()?)?;
                    say(&format!("the pages of {release} go to the live release"))?;
                }
                _ => return Err(USAGE.into()),
            }
            Ok(())
        }
        ["copies", config, secrets, paths @ ..] => {
            let publisher = load(config, secrets)?;
            if paths.is_empty() {
                return say(&publisher.told_copies()?.replace(' ', "\n"));
            }
            let paths: Vec<String> = paths.iter().map(|path| path.to_string()).collect();
            say(&format!("asked {}", publisher.ask_copies(&paths)?))?;
            Ok(())
        }
        ["access", config, _, rest @ ..] => {
            let config = Config::load(Path::new(config))?;
            let access = Access::new(&config);
            let by = operator();
            match rest {
                ["link", preview] => say(&access.link(preview, LINK_HOURS, &by)?)?,
                ["link", preview, hours] => say(&access.link(preview, hours.parse()?, &by)?)?,
                ["token"] => say(&access.token(TOKEN_DAYS, &by)?)?,
                ["token", days] => say(&access.token(days.parse()?, &by)?)?,
                ["list"] => say(&access.list()?.join("\n"))?,
                ["log"] => say(access.log()?.trim_end())?,
                ["revoke", id] => access.revoke(id.parse()?, &by)?,
                _ => return Err(USAGE.into()),
            }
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
