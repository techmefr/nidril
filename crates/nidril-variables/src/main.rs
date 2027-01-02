use nidril_core::day;
use nidril_variables::{host, seal, text};
use std::{
    env,
    error::Error,
    fs,
    io::{self, Read},
    path::Path,
    process::ExitCode,
    time::{SystemTime, UNIX_EPOCH},
};

const USAGE: &str = "usage: nidril-variables apply <applications.json> <directory> <key> | nidril-variables seal <public-key> <application> <NAME>, with the value on the standard input";

fn run(args: &[&str]) -> Result<(), Box<dyn Error>> {
    match args {
        ["apply", apps, base, key] => {
            let host = host::Host {
                apps: serde_json::from_slice(&fs::read(apps)?)?,
                base: base.into(),
                key: host::key(Path::new(key))?,
                systemctl: "systemctl".into(),
                today: day::of(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs()),
            };
            Ok(host.run()?)
        }
        ["seal", public, app, name] => {
            let public = text::decode(public).ok_or("not a public key")?;
            let mut value = String::new();
            io::stdin().read_to_string(&mut value)?;
            let value = value.strip_suffix('\n').unwrap_or(&value);
            let sealed =
                seal::seal(&public, app, name, value.as_bytes()).map_err(|_| "not a public key")?;
            println!("{}", text::encode(&sealed));
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match run(&args.iter().map(String::as_str).collect::<Vec<_>>()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
