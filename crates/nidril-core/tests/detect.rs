use nidril_core::detect::{detect, plan, Builder, Detection};

#[test]
fn each_type_is_detected_an_ambiguity_asks_and_the_plan_pins_the_builder() {
    for (file, builder) in [
        ("flake.nix", Builder::Flake),
        ("Dockerfile", Builder::Dockerfile),
        ("compose.yaml", Builder::Compose),
        ("docker-compose.yaml", Builder::Compose),
        ("railpack.json", Builder::Railpack),
        ("nixpacks.toml", Builder::Nixpacks),
        ("project.toml", Builder::Buildpacks),
        ("index.html", Builder::Static),
    ] {
        assert_eq!(detect(&["README.md", file]), Detection::One(builder));
    }
    assert_eq!(detect(&["README.md"]), Detection::Unknown);
    let both = detect(&["Dockerfile", "flake.nix"]);
    assert_eq!(
        both,
        Detection::Choice(vec![Builder::Flake, Builder::Dockerfile])
    );
    assert_eq!(plan(&both, None, "1.2", "sha256:aa"), None);
    let chosen = plan(&both, Some(Builder::Dockerfile), "1.2", "sha256:aa").unwrap();
    assert_eq!(chosen.builder, Builder::Dockerfile);
    assert_eq!(
        (chosen.version.as_str(), chosen.digest.as_str()),
        ("1.2", "sha256:aa")
    );
    assert_eq!(plan(&both, Some(Builder::Flake), "1.2", "latest"), None);
}
