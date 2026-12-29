use nidril_core::Revision;
use nidril_static::{deploy, inspect, rollback, status, Status};
use std::{env, error::Error, path::Path, process::ExitCode};

const HELP: &str = "Nidril 0.1 — local static publisher (preview)\n\
    nidril plan <artifact-dir> <revision>\n\
    nidril deploy <deployment-root> <artifact-dir> <revision> --apply\n\
    nidril status <deployment-root>\n\
    nidril rollback <deployment-root> --apply\n\
    Deployment root must already exist and belong to the dedicated Unix user.\n\
    No remote execution or production service is enabled.";

fn show(s: Status) {
    println!("current={}", s.current.map_or_else(|| "none".into(), |r| r.to_string()));
    println!("previous={}", s.previous.map_or_else(|| "none".into(), |r| r.to_string()));
}

fn run(args: &[String]) -> Result<(), Box<dyn Error>> {
    match args {
        [cmd] if cmd == "--help" || cmd == "-h" => println!("{HELP}"),
        [cmd] if cmd == "--version" => println!("nidril {}", env!("CARGO_PKG_VERSION")),
        [cmd, source, rev] if cmd == "plan" => {
            let rev: Revision = rev.parse()?;
            let plan = inspect(Path::new(source))?;
            println!("revision={rev}\nfiles={}\nbytes={}\nmode=read-only", plan.files, plan.bytes);
        }
        [cmd, root, source, rev, apply] if cmd == "deploy" && apply == "--apply" => {
            show(deploy(Path::new(root), Path::new(source), &rev.parse::<Revision>()?)?);
        }
        [cmd, root] if cmd == "status" => show(status(Path::new(root))?),
        [cmd, root, apply] if cmd == "rollback" && apply == "--apply" => show(rollback(Path::new(root))?),
        _ => return Err(HELP.into()),
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.is_empty() {
        println!("{HELP}");
        return ExitCode::SUCCESS;
    }
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => { eprintln!("nidril: {e}"); ExitCode::FAILURE }
    }
}
