use nidril_requests::{replace, speed::Speeds, visits::Visits, Counts};
use std::{
    env,
    error::Error,
    fs,
    path::Path,
    process::ExitCode,
    time::{SystemTime, UNIX_EPOCH},
};

const USAGE: &str = "usage: nidril-requests [speed|visits] <journal> <directory> <application>...";

fn now() -> Result<u64, Box<dyn Error>> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}

fn measure(journal: &Path, directory: &Path, names: &[&str]) -> Result<(), Box<dyn Error>> {
    let now = now()?;
    let kept = directory.join("speeds");
    let mut speeds = Speeds::load(&kept);
    speeds.read(journal, names, now)?;
    speeds.save(&kept)?;
    replace(&directory.join("speed"), speeds.report(now).as_bytes())?;
    Ok(())
}

fn follow(journal: &Path, directory: &Path, names: &[&str]) -> Result<(), Box<dyn Error>> {
    let now = now()?;
    let kept = directory.join("seen");
    let mut visits = Visits::load(&kept);
    visits.read(journal, names, now)?;
    visits.save(&kept)?;
    let told = directory.join("visits");
    fs::create_dir_all(&told)?;
    for name in names {
        replace(&told.join(name), visits.report(name, now).as_bytes())?;
    }
    for entry in fs::read_dir(&told)? {
        let entry = entry?;
        if !names.iter().any(|name| entry.file_name() == **name) {
            fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

fn count(journal: &Path, directory: &Path, names: &[&str]) -> Result<(), Box<dyn Error>> {
    let now = now()?;
    let kept = directory.join("counts");
    let mut counts = Counts::load(&kept);
    counts.read(journal, names, now)?;
    counts.save(&kept)?;
    replace(&directory.join("status"), counts.report(now).as_bytes())?;
    Ok(())
}

fn run(args: &[&str]) -> Result<(), Box<dyn Error>> {
    match args {
        ["speed", journal, directory, names @ ..] => {
            measure(Path::new(journal), Path::new(directory), names)
        }
        ["visits", journal, directory, names @ ..] => {
            follow(Path::new(journal), Path::new(directory), names)
        }
        [journal, directory, names @ ..] => count(Path::new(journal), Path::new(directory), names),
        _ => Err(USAGE.into()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
