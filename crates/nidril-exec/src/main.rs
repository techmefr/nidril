use nidril_exec::{bind, procfile, proposal, recognise, Executor};
use std::{
    env,
    error::Error,
    io::{self, Read},
    path::PathBuf,
    process::ExitCode,
};

const USAGE: &str =
    "usage: nidril-executor recipe <name> <source> <branch> < nidril.json
       nidril-executor procfile <name> <source> <branch> < Procfile, a zero byte, package.json
       nidril-executor recognise <name> <source> <branch> < names, package.json, Procfile, Dockerfile, Compose file as JSON, a zero byte between two
       nidril-executor [--allow-uid <uid>] <socket> <name>=<deployment-root>|@<unit>|+<unit>|%<declarations>|!<reports>|?<explanations>|^<probes>|~<certificates>|&<firewall>|:public|:vouch|:disks=<directory>|:nas=<directory>|:proposals=<directory>|:space=<directory>|:accounts=<directory>|:support=<directory>|:backup=<report>|:databases=<directory>|:dns=<directory>|:scripts=<directory>|:events=<directory>|:files=<directory>|:mail=<directory>|:silences=<directory>|:signals=<directory>|:network=<directory>|:domains=<directory>|:found=<directory>|:takes=<directory>|:uplink=<directory>|:mesh=<directory>|:readers=<directory>|:welcome|:rules=<socket>|:components=<directory>|:system=<directory>|:generations=<directory>|:logs=<socket>|:signin=<report>|:metrics=<report>|:requests=<report>|:audit=<report>|:variables=<directory>|:guard=<directory>|:updates=<report>|:decisions=<directory>|:preview=<name>=<directory>=<address>|:stages=<name>=<directory>|:pages=<name>=<directory>|:copies=<name>=<directory>|:shares=<name>,<name>...|:open=<port>,<port>...";

const OPEN: &str = ":open=";
const SHARES: &str = ":shares=";
const BACKUP: &str = ":backup=";
const DATABASES: &str = ":databases=";
const DNS: &str = ":dns=";
const COMPONENTS: &str = ":components=";
const SYSTEM: &str = ":system=";
const GENERATIONS: &str = ":generations=";
const SCRIPTS: &str = ":scripts=";
const EVENTS: &str = ":events=";
const FILES: &str = ":files=";
const MAIL: &str = ":mail=";
const PROPOSALS: &str = ":proposals=";
const SILENCES: &str = ":silences=";
const SIGNALS: &str = ":signals=";
const NETWORK: &str = ":network=";
const DOMAINS: &str = ":domains=";
const FOUND: &str = ":found=";
const TAKES: &str = ":takes=";
const UPLINK: &str = ":uplink=";
const MESH: &str = ":mesh=";
const READERS: &str = ":readers=";
const NAS: &str = ":nas=";
const RULES: &str = ":rules=";
const LOGS: &str = ":logs=";
const SIGNIN: &str = ":signin=";
const METRICS: &str = ":metrics=";
const REQUESTS: &str = ":requests=";
const AUDIT: &str = ":audit=";
const DISKS: &str = ":disks=";
const SPACE: &str = ":space=";
const ACCOUNTS: &str = ":accounts=";
const SUPPORT: &str = ":support=";
const VARIABLES: &str = ":variables=";
const GUARD: &str = ":guard=";
const UPDATES: &str = ":updates=";
const DECISIONS: &str = ":decisions=";
const PREVIEW: &str = ":preview=";
const BUILDS: &str = ":builds=";
const STAGES: &str = ":stages=";
const PAGES: &str = ":pages=";
const COPIES: &str = ":copies=";

type Reader = fn(&str, &str, &str, &str) -> Result<String, String>;

/// Say what the recipe read on the standard input asks for.
fn tell(name: &str, source: &str, branch: &str, read: Reader) -> Result<(), Box<dyn Error>> {
    let mut text = String::new();
    io::stdin()
        .take(recognise::MOST_READ)
        .read_to_string(&mut text)?;
    println!("{}", read(&text, name, source, branch)?);
    Ok(())
}

fn run(args: &[String]) -> Result<(), Box<dyn Error>> {
    if let [word, name, source, branch] = args {
        let reader: Option<Reader> = match word.as_str() {
            "recipe" => Some(proposal::read),
            "procfile" => Some(procfile::read),
            "recognise" => Some(recognise::read),
            _ => None,
        };
        if let Some(reader) = reader {
            return tell(name, source, branch, reader);
        }
    }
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
    let (reports, declarations): (Vec<&String>, Vec<&String>) =
        declarations.iter().partition(|d| d.starts_with('!'));
    let (explanations, declarations): (Vec<&String>, Vec<&String>) =
        declarations.into_iter().partition(|d| d.starts_with('?'));
    let (probes, declarations): (Vec<&String>, Vec<&String>) =
        declarations.into_iter().partition(|d| d.starts_with('^'));
    let (certificates, declarations): (Vec<&String>, Vec<&String>) =
        declarations.into_iter().partition(|d| d.starts_with('~'));
    let (walls, declarations): (Vec<&String>, Vec<&String>) =
        declarations.into_iter().partition(|d| d.starts_with('&'));
    let (ports, declarations): (Vec<&String>, Vec<&String>) =
        declarations.into_iter().partition(|d| d.starts_with(OPEN));
    let (backups, declarations): (Vec<&String>, Vec<&String>) = declarations
        .into_iter()
        .partition(|d| d.starts_with(BACKUP));
    let (kept, declarations): (Vec<&String>, Vec<&String>) =
        declarations.into_iter().partition(|d| d.starts_with(LOGS));
    let (signin, declarations): (Vec<&String>, Vec<&String>) = declarations
        .into_iter()
        .partition(|d| d.starts_with(SIGNIN));
    let (metrics, declarations): (Vec<&String>, Vec<&String>) = declarations
        .into_iter()
        .partition(|d| d.starts_with(METRICS));
    let (requests, declarations): (Vec<&String>, Vec<&String>) = declarations
        .into_iter()
        .partition(|d| d.starts_with(REQUESTS));
    let (audit, declarations): (Vec<&String>, Vec<&String>) =
        declarations.into_iter().partition(|d| d.starts_with(AUDIT));
    let (space, declarations): (Vec<&String>, Vec<&String>) =
        declarations.into_iter().partition(|d| d.starts_with(SPACE));
    let (disks, declarations): (Vec<&String>, Vec<&String>) =
        declarations.into_iter().partition(|d| d.starts_with(DISKS));
    let (accounts, declarations): (Vec<&String>, Vec<&String>) = declarations
        .into_iter()
        .partition(|d| d.starts_with(ACCOUNTS));
    let (support, declarations): (Vec<&String>, Vec<&String>) = declarations
        .into_iter()
        .partition(|d| d.starts_with(SUPPORT));
    let (variables, declarations): (Vec<&String>, Vec<&String>) = declarations
        .into_iter()
        .partition(|d| d.starts_with(VARIABLES));
    let (dns, declarations): (Vec<&String>, Vec<&String>) =
        declarations.into_iter().partition(|d| d.starts_with(DNS));
    let (components, declarations): (Vec<&String>, Vec<&String>) = declarations
        .into_iter()
        .partition(|d| d.starts_with(COMPONENTS));
    let (files, declarations): (Vec<&String>, Vec<&String>) =
        declarations.into_iter().partition(|d| d.starts_with(FILES));
    let (mail, declarations): (Vec<&String>, Vec<&String>) =
        declarations.into_iter().partition(|d| d.starts_with(MAIL));
    let (silences, declarations): (Vec<&String>, Vec<&String>) = declarations
        .into_iter()
        .partition(|d| d.starts_with(SILENCES));
    let (signals, declarations): (Vec<&String>, Vec<&String>) = declarations
        .into_iter()
        .partition(|d| d.starts_with(SIGNALS));
    let (network, declarations): (Vec<&String>, Vec<&String>) = declarations
        .into_iter()
        .partition(|d| d.starts_with(NETWORK));
    let (proposals, declarations): (Vec<&String>, Vec<&String>) = declarations
        .into_iter()
        .partition(|d| d.starts_with(PROPOSALS));
    let (nas, declarations): (Vec<&String>, Vec<&String>) =
        declarations.into_iter().partition(|d| d.starts_with(NAS));
    let (uplink, declarations): (Vec<&String>, Vec<&String>) = declarations
        .into_iter()
        .partition(|d| d.starts_with(UPLINK));
    let (mesh, declarations): (Vec<&String>, Vec<&String>) =
        declarations.into_iter().partition(|d| d.starts_with(MESH));
    let (readers, declarations): (Vec<&String>, Vec<&String>) = declarations
        .into_iter()
        .partition(|d| d.starts_with(READERS));
    let (found, declarations): (Vec<&String>, Vec<&String>) = declarations
        .into_iter()
        .partition(|d| d.starts_with(FOUND) || d.starts_with(TAKES));
    let (domains, declarations): (Vec<&String>, Vec<&String>) = declarations
        .into_iter()
        .partition(|d| d.starts_with(DOMAINS));
    let (welcomes, declarations): (Vec<&String>, Vec<&String>) =
        declarations.into_iter().partition(|d| *d == ":welcome");
    let (rules, declarations): (Vec<&String>, Vec<&String>) =
        declarations.into_iter().partition(|d| d.starts_with(RULES));
    let (events, declarations): (Vec<&String>, Vec<&String>) = declarations
        .into_iter()
        .partition(|d| d.starts_with(EVENTS));
    let (scripts, declarations): (Vec<&String>, Vec<&String>) = declarations
        .into_iter()
        .partition(|d| d.starts_with(SCRIPTS));
    let (generations, declarations): (Vec<&String>, Vec<&String>) = declarations
        .into_iter()
        .partition(|d| d.starts_with(GENERATIONS));
    let (system, declarations): (Vec<&String>, Vec<&String>) = declarations
        .into_iter()
        .partition(|d| d.starts_with(SYSTEM));
    let (databases, declarations): (Vec<&String>, Vec<&String>) = declarations
        .into_iter()
        .partition(|d| d.starts_with(DATABASES));
    let (guard, declarations): (Vec<&String>, Vec<&String>) =
        declarations.into_iter().partition(|d| d.starts_with(GUARD));
    let (updates, declarations): (Vec<&String>, Vec<&String>) = declarations
        .into_iter()
        .partition(|d| d.starts_with(UPDATES));
    let (decisions, declarations): (Vec<&String>, Vec<&String>) = declarations
        .into_iter()
        .partition(|d| d.starts_with(DECISIONS));
    let (previews, declarations): (Vec<&String>, Vec<&String>) = declarations
        .into_iter()
        .partition(|d| d.starts_with(PREVIEW));
    let (builds, declarations): (Vec<&String>, Vec<&String>) = declarations
        .into_iter()
        .partition(|d| d.starts_with(BUILDS));
    let (stages, declarations): (Vec<&String>, Vec<&String>) = declarations
        .into_iter()
        .partition(|d| d.starts_with(STAGES));
    let (pages, declarations): (Vec<&String>, Vec<&String>) =
        declarations.into_iter().partition(|d| d.starts_with(PAGES));
    let (copies, declarations): (Vec<&String>, Vec<&String>) = declarations
        .into_iter()
        .partition(|d| d.starts_with(COPIES));
    let (opened, declarations): (Vec<&String>, Vec<&String>) =
        declarations.into_iter().partition(|d| *d == ":public");
    let (shares, declarations): (Vec<&String>, Vec<&String>) = declarations
        .into_iter()
        .partition(|d| d.starts_with(SHARES));
    let (vouched, declarations): (Vec<&String>, Vec<&String>) =
        declarations.into_iter().partition(|d| *d == ":vouch");
    let (pushes, declarations): (Vec<&String>, Vec<&String>) =
        declarations.into_iter().partition(|d| *d == ":push");
    let (inbox, declarations): (Vec<&String>, Vec<&String>) =
        declarations.into_iter().partition(|d| d.starts_with('%'));
    let (managed, rest): (Vec<&String>, Vec<&String>) =
        declarations.into_iter().partition(|d| d.starts_with('+'));
    let (journals, roots): (Vec<&String>, Vec<&String>) =
        rest.into_iter().partition(|d| d.starts_with('@'));
    let applications = roots
        .iter()
        .map(|d| {
            let (name, root) = d.split_once('=').ok_or(USAGE)?;
            Ok((name.to_string(), PathBuf::from(root)))
        })
        .collect::<Result<Vec<_>, &str>>()?;
    let mut executor = Executor::new(applications)?
        .journals(
            journals
                .iter()
                .map(|d| d.trim_start_matches('@').to_string()),
        )?
        .managing(
            managed
                .iter()
                .map(|d| d.trim_start_matches('+').to_string()),
        )?;
    if let Some(file) = inbox.first() {
        executor = executor.declaring(PathBuf::from(file.trim_start_matches('%')));
    }
    if let Some(directory) = reports.first() {
        executor = executor.scanned(PathBuf::from(directory.trim_start_matches('!')));
    }
    if let Some(directory) = explanations.first() {
        executor = executor.explained(PathBuf::from(directory.trim_start_matches('?')));
    }
    if let Some(directory) = probes.first() {
        executor = executor.probed(PathBuf::from(directory.trim_start_matches('^')));
    }
    if let Some(directory) = certificates.first() {
        executor = executor.certified(PathBuf::from(directory.trim_start_matches('~')));
    }
    if let Some(directory) = walls.first() {
        executor = executor.walled(PathBuf::from(directory.trim_start_matches('&')));
    }
    if let Some(list) = ports.first().and_then(|d| d.strip_prefix(OPEN)) {
        executor = executor.opening(list)?;
    }
    if let Some(directory) = backups.first().and_then(|d| d.strip_prefix(BACKUP)) {
        executor = executor.saved(PathBuf::from(directory));
    }
    if let Some(directory) = files.first().and_then(|d| d.strip_prefix(FILES)) {
        executor = executor.with_files(PathBuf::from(directory));
    }
    if let Some(directory) = proposals.first().and_then(|d| d.strip_prefix(PROPOSALS)) {
        executor = executor.with_proposals(PathBuf::from(directory));
    }
    if let Some(directory) = mail.first().and_then(|d| d.strip_prefix(MAIL)) {
        executor = executor.with_mail(PathBuf::from(directory));
    }
    if let Some(directory) = silences.first().and_then(|d| d.strip_prefix(SILENCES)) {
        executor = executor.with_silences(PathBuf::from(directory));
    }
    if let Some(socket) = rules.first().and_then(|d| d.strip_prefix(RULES)) {
        executor = executor.with_rules(PathBuf::from(socket));
    }
    if let Some(directory) = nas.first().and_then(|d| d.strip_prefix(NAS)) {
        executor = executor.with_nas(PathBuf::from(directory));
    }
    if let Some(directory) = mesh.first().and_then(|d| d.strip_prefix(MESH)) {
        executor = executor.with_mesh(PathBuf::from(directory));
    }
    if let Some(directory) = uplink.first().and_then(|d| d.strip_prefix(UPLINK)) {
        executor = executor.with_uplink(PathBuf::from(directory));
    }
    if let Some(asked) = found.first() {
        let takes = asked.strip_prefix(TAKES);
        if let Some(directory) = takes.or_else(|| asked.strip_prefix(FOUND)) {
            executor = executor.with_found(PathBuf::from(directory), takes.is_some());
        }
    }
    if let Some(directory) = domains.first().and_then(|d| d.strip_prefix(DOMAINS)) {
        executor = executor.with_domains(PathBuf::from(directory));
    }
    if !welcomes.is_empty() {
        executor = executor.welcoming();
    }
    if let Some(directory) = network.first().and_then(|d| d.strip_prefix(NETWORK)) {
        executor = executor.with_network(PathBuf::from(directory));
    }
    if let Some(directory) = signals.first().and_then(|d| d.strip_prefix(SIGNALS)) {
        executor = executor.with_signals(PathBuf::from(directory));
    }
    if let Some(directory) = events.first().and_then(|d| d.strip_prefix(EVENTS)) {
        executor = executor.with_events(PathBuf::from(directory));
    }
    if let Some(directory) = scripts.first().and_then(|d| d.strip_prefix(SCRIPTS)) {
        executor = executor.with_scripts(PathBuf::from(directory));
    }
    if let Some(directory) = system.first().and_then(|d| d.strip_prefix(SYSTEM)) {
        executor = executor.upgrading(PathBuf::from(directory));
    }
    if let Some(directory) = generations
        .first()
        .and_then(|d| d.strip_prefix(GENERATIONS))
    {
        executor = executor.with_generations(PathBuf::from(directory));
    }
    if let Some(directory) = components.first().and_then(|d| d.strip_prefix(COMPONENTS)) {
        executor = executor.with_components(PathBuf::from(directory));
    }
    if let Some(directory) = dns.first().and_then(|d| d.strip_prefix(DNS)) {
        executor = executor.pointing(PathBuf::from(directory));
    }
    if let Some(directory) = databases.first().and_then(|d| d.strip_prefix(DATABASES)) {
        executor = executor.lending(PathBuf::from(directory));
    }
    if let Some(socket) = kept.first().and_then(|d| d.strip_prefix(LOGS)) {
        executor = executor.keeping(PathBuf::from(socket));
    }
    if let Some(directory) = signin.first().and_then(|d| d.strip_prefix(SIGNIN)) {
        executor = executor.joined(PathBuf::from(directory));
    }
    if let Some(directory) = metrics.first().and_then(|d| d.strip_prefix(METRICS)) {
        executor = executor.measured(PathBuf::from(directory));
    }
    if let Some(directory) = requests.first().and_then(|d| d.strip_prefix(REQUESTS)) {
        executor = executor.visited(PathBuf::from(directory));
    }
    if let Some(directory) = audit.first().and_then(|d| d.strip_prefix(AUDIT)) {
        executor = executor.audited(PathBuf::from(directory));
    }
    if let Some(directory) = space.first().and_then(|d| d.strip_prefix(SPACE)) {
        executor = executor.with_space(PathBuf::from(directory));
    }
    if let Some(directory) = disks.first().and_then(|d| d.strip_prefix(DISKS)) {
        executor = executor.with_disks(PathBuf::from(directory));
    }
    if let Some(directory) = accounts.first().and_then(|d| d.strip_prefix(ACCOUNTS)) {
        executor = executor.with_accounts(PathBuf::from(directory));
    }
    if let Some(directory) = support.first().and_then(|d| d.strip_prefix(SUPPORT)) {
        executor = executor.with_support(PathBuf::from(directory));
    }
    if let Some(directory) = variables.first().and_then(|d| d.strip_prefix(VARIABLES)) {
        executor = executor.setting(PathBuf::from(directory));
    }
    if let Some(directory) = guard.first().and_then(|d| d.strip_prefix(GUARD)) {
        executor = executor.guarding(PathBuf::from(directory));
    }
    if let Some(directory) = updates.first().and_then(|d| d.strip_prefix(UPDATES)) {
        executor = executor.watching(PathBuf::from(directory));
    }
    if let Some(directory) = decisions.first().and_then(|d| d.strip_prefix(DECISIONS)) {
        executor = executor.deciding(PathBuf::from(directory));
    }
    for text in previews.iter().filter_map(|d| d.strip_prefix(PREVIEW)) {
        executor = executor.previewing(text)?;
    }
    for text in builds.iter().filter_map(|d| d.strip_prefix(BUILDS)) {
        executor = executor.building(text)?;
    }
    for text in stages.iter().filter_map(|d| d.strip_prefix(STAGES)) {
        executor = executor.staging(text)?;
    }
    for text in pages.iter().filter_map(|d| d.strip_prefix(PAGES)) {
        executor = executor.keeping_pages(text)?;
    }
    for text in copies.iter().filter_map(|d| d.strip_prefix(COPIES)) {
        executor = executor.copying_pages(text)?;
    }
    if !opened.is_empty() {
        executor = executor.publishing();
    }
    if let Some(list) = shares.first().and_then(|d| d.strip_prefix(SHARES)) {
        executor = executor.sharing(list.split(',').map(String::from).collect());
    }
    if !vouched.is_empty() {
        executor = executor.vouching();
    }
    if !pushes.is_empty() {
        executor = executor.pushing();
    }
    if let Some(directory) = readers.first().and_then(|d| d.strip_prefix(READERS)) {
        executor = executor.with_readers(PathBuf::from(directory));
    }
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
