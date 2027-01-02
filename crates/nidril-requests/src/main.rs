use nidril_requests::{
    portal::{self, Tiles},
    replace,
    speed::Speeds,
    standing::{publish, Pages, Standing},
    visits::Visits,
    Counts,
};
use std::{
    env,
    error::Error,
    fs,
    path::Path,
    process::ExitCode,
    time::{SystemTime, UNIX_EPOCH},
};

const USAGE: &str = "usage: nidril-requests [speed|visits] <journal> <directory> <application>...\n       nidril-requests standing <probes> <pages> <directory> <public>\n       nidril-requests portal <probes> <indicators> <tiles> <public>";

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

fn stand(
    probes: &Path,
    pages: &Path,
    directory: &Path,
    public: &Path,
) -> Result<(), Box<dyn Error>> {
    let now = now()?;
    let pages: Pages = serde_json::from_slice(&fs::read(pages)?)?;
    // Without a word from the probes nothing is known, and the pages say so.
    let said = fs::read_to_string(probes).unwrap_or_default();
    let kept = directory.join("standing");
    let mut standing = Standing::load(&kept);
    standing.read(&said, &pages, now);
    standing.save(&kept)?;
    publish(&standing, &pages, &said, now, public)?;
    Ok(())
}

fn open(
    probes: &Path,
    indicators: &Path,
    tiles: &Path,
    public: &Path,
) -> Result<(), Box<dyn Error>> {
    let tiles: Tiles = serde_json::from_slice(&fs::read(tiles)?)?;
    let said = fs::read_to_string(probes).unwrap_or_default();
    let told = fs::read_to_string(indicators).unwrap_or_default();
    portal::publish(&tiles, &said, &told, now()?, public)?;
    Ok(())
}

fn run(args: &[&str]) -> Result<(), Box<dyn Error>> {
    match args {
        ["standing", probes, pages, directory, public] => stand(
            Path::new(probes),
            Path::new(pages),
            Path::new(directory),
            Path::new(public),
        ),
        ["portal", probes, indicators, tiles, public] => open(
            Path::new(probes),
            Path::new(indicators),
            Path::new(tiles),
            Path::new(public),
        ),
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
