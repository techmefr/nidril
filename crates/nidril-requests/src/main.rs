use nidril_requests::{replace, Counts};
use std::{
    env,
    error::Error,
    path::Path,
    process::ExitCode,
    time::{SystemTime, UNIX_EPOCH},
};

const USAGE: &str = "usage: nidril-requests <journal> <directory> <application>...";

fn run(args: &[&str]) -> Result<(), Box<dyn Error>> {
    let [journal, directory, names @ ..] = args else {
        return Err(USAGE.into());
    };
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let kept = Path::new(directory).join("counts");
    let mut counts = Counts::load(&kept);
    counts.read(Path::new(journal), names, now)?;
    counts.save(&kept)?;
    replace(
        &Path::new(directory).join("status"),
        counts.report(now).as_bytes(),
    )?;
    Ok(())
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
