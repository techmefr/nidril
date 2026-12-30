mod manifest;
mod report;

use nidril_core::Revision;
use nidril_static::{deploy, inspect, leftovers, rollback, status, Leftover, Policy, Status};
use std::{env, error::Error, path::Path, process::ExitCode};

const HELP: &str = "Nidril 0.1 — local static publisher (preview)\n\
    nidril plan <artifact-dir> <revision> [--exclude <dir>]...\n\
    nidril deploy <deployment-root> <artifact-dir> <revision> --apply [--exclude <dir>]...\n\
    nidril status <deployment-root>\n\
    nidril rollback <deployment-root> --apply\n\
    nidril doctor <deployment-root>\n\
    nidril report <name>=<deployment-root>...\n\
    nidril manifest check <file>\n\
    nidril manifest diff <old> <new>\n\
    --exclude leaves out a directory found at the artifact root.\n\
    Deployment root must already exist and belong to the dedicated Unix user.\n\
    No remote execution or production service is enabled.";

fn show(s: Status) {
    println!(
        "current={}",
        s.current.map_or_else(|| "none".into(), |r| r.to_string())
    );
    println!(
        "previous={}",
        s.previous.map_or_else(|| "none".into(), |r| r.to_string())
    );
}

fn policy(options: &[String]) -> Result<Policy, Box<dyn Error>> {
    let mut names = Vec::new();
    for pair in options.chunks(2) {
        match pair {
            [flag, name] if flag == "--exclude" => names.push(name.clone()),
            _ => return Err(HELP.into()),
        }
    }
    Ok(Policy::excluding(names)?)
}

fn run(args: &[String]) -> Result<(), Box<dyn Error>> {
    match args {
        [cmd] if cmd == "--help" || cmd == "-h" => println!("{HELP}"),
        [cmd] if cmd == "--version" => println!("nidril {}", env!("CARGO_PKG_VERSION")),
        [cmd, source, rev, options @ ..] if cmd == "plan" => {
            let rev: Revision = rev.parse()?;
            let plan = inspect(Path::new(source), &policy(options)?)?;
            println!(
                "revision={rev}\nfiles={}\nbytes={}\nmode=read-only",
                plan.files, plan.bytes
            );
        }
        [cmd, root, source, rev, apply, options @ ..] if cmd == "deploy" && apply == "--apply" => {
            let rev = rev.parse::<Revision>()?;
            let policy = policy(options)?;
            show(deploy(Path::new(root), Path::new(source), &rev, &policy)?);
        }
        [cmd, root] if cmd == "status" => show(status(Path::new(root))?),
        [cmd, declarations @ ..] if cmd == "report" && !declarations.is_empty() => {
            println!("{}", report::json(declarations)?);
        }
        [cmd, verb, file] if cmd == "manifest" && verb == "check" => {
            println!("{}", manifest::summary(&manifest::load(Path::new(file))?));
        }
        [cmd, verb, old, new] if cmd == "manifest" && verb == "diff" => {
            let old = manifest::load(Path::new(old))?;
            for line in manifest::diff(&old, &manifest::load(Path::new(new))?)? {
                println!("{line}");
            }
        }
        [cmd, root] if cmd == "doctor" => {
            let found = leftovers(Path::new(root))?;
            for leftover in &found {
                match leftover {
                    Leftover::Lock => println!("leftover=lock .nidril-lock"),
                    Leftover::PointerTemp(name) => println!("leftover=pointer {name}"),
                    Leftover::Staging(name) => println!("leftover=staging releases/{name}"),
                }
            }
            if !found.is_empty() {
                return Err("interrupted mutation: check `status` before removing anything".into());
            }
            println!("ok");
        }
        [cmd, root, apply] if cmd == "rollback" && apply == "--apply" => {
            show(rollback(Path::new(root))?)
        }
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
        Err(e) => {
            eprintln!("nidril: {e}");
            ExitCode::FAILURE
        }
    }
}
