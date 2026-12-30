use nidril_exec::{bind, Executor};
use std::{env, error::Error, path::PathBuf, process::ExitCode};

const USAGE: &str =
    "usage: nidril-executor [--allow-uid <uid>] <socket> <name>=<deployment-root>...";

fn run(args: &[String]) -> Result<(), Box<dyn Error>> {
    let (allowed, args) = match args {
        [flag, uid, rest @ ..] if flag == "--allow-uid" => (Some(uid.parse::<u32>()?), rest),
        _ => (None, args),
    };
    let [socket, declarations @ ..] = args else {
        return Err(USAGE.into());
    };
    if declarations.is_empty() {
        return Err(USAGE.into());
    }
    let applications = declarations
        .iter()
        .map(|d| {
            let (name, root) = d.split_once('=').ok_or(USAGE)?;
            Ok((name.to_string(), PathBuf::from(root)))
        })
        .collect::<Result<Vec<_>, &str>>()?;
    let mut executor = Executor::new(applications)?;
    if let Some(uid) = allowed {
        executor = executor.only_from(vec![uid]);
    }
    executor.serve(bind(PathBuf::from(socket).as_path())?)?;
    Ok(())
}

fn main() -> ExitCode {
    match run(&env::args().skip(1).collect::<Vec<_>>()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
