//! Which builder a tree calls for. Reading names only: nothing is run.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Builder {
    Flake,
    Dockerfile,
    Compose,
    Railpack,
    Nixpacks,
    Buildpacks,
    Static,
}

/// In the order they are offered.
const RULES: &[(Builder, &[&str])] = &[
    (Builder::Flake, &["flake.nix"]),
    (Builder::Dockerfile, &["Dockerfile"]),
    (
        Builder::Compose,
        &[
            "compose.yaml",
            "compose.yml",
            "docker-compose.yml",
            "docker-compose.yaml",
        ],
    ),
    (Builder::Railpack, &["railpack.json"]),
    (Builder::Nixpacks, &["nixpacks.toml"]),
    (Builder::Buildpacks, &["project.toml"]),
    (Builder::Static, &["index.html"]),
];

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Detection {
    One(Builder),
    /// More than one fits: a person chooses.
    Choice(Vec<Builder>),
    Unknown,
}

/// All that fit these files, in the order of the rules.
pub fn fitting(files: &[&str]) -> Vec<Builder> {
    RULES
        .iter()
        .filter(|(_, names)| names.iter().any(|name| files.contains(name)))
        .map(|(builder, _)| *builder)
        .collect()
}

pub fn detect(files: &[&str]) -> Detection {
    let found = fitting(files);
    match found[..] {
        [] => Detection::Unknown,
        [one] => Detection::One(one),
        _ => Detection::Choice(found),
    }
}

/// The builder as it will run, fixed when the plan is made.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BuildPlan {
    pub builder: Builder,
    pub version: String,
    pub digest: String,
}

/// No plan until there is one builder, chosen by the tree or by a person.
pub fn plan(
    detection: &Detection,
    chosen: Option<Builder>,
    version: &str,
    digest: &str,
) -> Option<BuildPlan> {
    let builder = match (chosen, detection) {
        (Some(chosen), _) => chosen,
        (None, Detection::One(one)) => *one,
        _ => return None,
    };
    let pinned = !version.is_empty() && digest.starts_with("sha256:");
    pinned.then(|| BuildPlan {
        builder,
        version: version.into(),
        digest: digest.into(),
    })
}
