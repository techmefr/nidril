//! A page of tiles for the people of this host: the applications and the links each
//! may open, and whether they answer. One text is written for everyone: nginx leaves
//! out, before sending it, the tiles of the groups a person is not in.

use crate::{
    replace,
    standing::{seen, Words, FRESH, LANGUAGES},
};
use serde::Deserialize;
use std::{collections::BTreeMap, fmt::Write as _, fs, io, path::Path};

#[derive(Debug, Deserialize)]
pub struct Tile {
    pub address: String,
    /// Without any, whoever has signed in sees it.
    pub groups: Vec<String>,
    /// What calls it, when something does.
    pub probe: Option<String>,
    pub is_link: bool,
    /// What it tells of itself, by the names it is shown under.
    #[serde(default)]
    pub indicators: Vec<String>,
}

pub type Tiles = BTreeMap<String, Tile>;

struct Own {
    title: &'static str,
    links: &'static str,
    none: &'static str,
    pin: &'static str,
}

fn own(code: &str) -> Own {
    let [title, links, none, pin] = match code {
        "fr" => [
            "Mes applications",
            "Liens",
            "Rien ne vous est ouvert ici pour l’instant",
            "Garder en premier",
        ],
        "de" => [
            "Meine Anwendungen",
            "Links",
            "Hier ist für Sie noch nichts geöffnet",
            "Oben halten",
        ],
        "es" => [
            "Mis aplicaciones",
            "Enlaces",
            "Aquí aún no hay nada abierto para usted",
            "Mantener primero",
        ],
        "it" => [
            "Le mie applicazioni",
            "Collegamenti",
            "Qui per ora non c’è nulla di aperto per lei",
            "Tenere in cima",
        ],
        "pt" => [
            "As minhas aplicações",
            "Ligações",
            "Ainda não há nada aberto para si aqui",
            "Manter em primeiro",
        ],
        "ja" => [
            "マイアプリケーション",
            "リンク",
            "開けるものはまだありません",
            "先頭に固定",
        ],
        "ko" => [
            "내 애플리케이션",
            "링크",
            "아직 열 수 있는 항목이 없습니다",
            "맨 앞에 고정",
        ],
        "zh" => ["我的应用", "链接", "目前没有对您开放的内容", "置顶"],
        "ar" => [
            "تطبيقاتي",
            "روابط",
            "لا شيء مفتوح لك هنا بعد",
            "إبقاء في المقدمة",
        ],
        _ => [
            "My applications",
            "Links",
            "Nothing is open to you here yet",
            "Keep first",
        ],
    };
    Own {
        title,
        links,
        none,
        pin,
    }
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn is_group(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// What nginx asks before it sends a tile. It sends what follows a condition it
/// cannot read: a name that is not plain never gets this far.
fn kept_for(groups: &[String], tile: &str) -> io::Result<String> {
    if groups.is_empty() {
        return Ok(tile.into());
    }
    if !groups.iter().all(|group| is_group(group)) {
        return Err(io::Error::other("a group has an unacceptable name"));
    }
    Ok(format!(
        "<!--# if expr=\"$nidril_circles = /(?:^|,)(?:{})(?![^,])/\" -->{tile}<!--# endif -->",
        groups.join("|")
    ))
}

type Figures<'a> = BTreeMap<(&'a str, &'a str), &'a str>;

/// What was told of each application, unless it was too long ago.
fn figures(told: &str, now: u64) -> Figures<'_> {
    let at = told.lines().find_map(|line| line.strip_prefix("at="));
    let at: u64 = at.and_then(|at| at.parse().ok()).unwrap_or(0);
    if now.saturating_sub(at) > FRESH {
        return Figures::new();
    }
    let figure = |line| -> Option<_> {
        let mut words = str::splitn(line, 3, ' ');
        let of = (words.next()?, words.next()?);
        Some((of, words.next().filter(|value| !value.is_empty())?))
    };
    told.lines().filter_map(figure).collect()
}

/// One nobody could read is a dash, never a zero nor the last one known.
fn shown(name: &str, one: &Tile, figures: &Figures<'_>) -> String {
    if one.indicators.is_empty() {
        return String::new();
    }
    let all = one.indicators.iter().map(|label| {
        let value = figures.get(&(name, label.as_str())).unwrap_or(&"—");
        let label = escape(&label.replace('-', " "));
        format!(
            "<span>{label} <strong><bdi>{}</bdi></strong></span>",
            escape(value)
        )
    });
    format!(
        r#"<span class="figures">{}</span>"#,
        all.collect::<String>()
    )
}

fn tile(
    name: &str,
    one: &Tile,
    state: Option<bool>,
    figures: &Figures<'_>,
    words: &Words,
    own: &Own,
) -> String {
    let figures = shown(name, one, figures);
    let state = match (&one.probe, state) {
        (None, _) => String::new(),
        (_, Some(true)) => format!(r#"<span class="state up">{}</span>"#, words.up),
        (_, Some(false)) => format!(r#"<span class="state down">{}</span>"#, words.down),
        (_, None) => format!(r#"<span class="state">{}</span>"#, words.unknown),
    };
    let name = escape(name);
    let first = name.chars().next().unwrap_or(' ').to_uppercase();
    format!(
        r#"<li data-tile="{name}"><a href="{}" rel="noreferrer"><span class="icon" aria-hidden="true">{first}</span><b><bdi>{name}</bdi></b>{state}{figures}</a><button type="button" hidden aria-pressed="false" aria-label="{}: {name}">★</button></li>"#,
        escape(&one.address),
        own.pin
    )
}

pub fn page(tiles: &Tiles, said: &str, told: &str, now: u64, words: &Words) -> io::Result<String> {
    let figures = figures(told, now);
    let own = own(words.code);
    let (at, states) = seen(said);
    let is_fresh = now.saturating_sub(at) <= FRESH;
    let (mut applications, mut links) = (String::new(), String::new());
    for (name, one) in tiles {
        let state = one
            .probe
            .as_deref()
            .filter(|_| is_fresh)
            .and_then(|probe| states.get(probe).copied());
        let list = if one.is_link {
            &mut links
        } else {
            &mut applications
        };
        let _ = writeln!(
            list,
            "{}",
            kept_for(&one.groups, &tile(name, one, state, &figures, words, &own))?
        );
    }
    Ok(format!(
        r#"<!doctype html>
<html lang="{}" dir="{}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{}</title>
<link rel="stylesheet" href="/portal.css">
<script src="/portal.js" defer></script>
</head>
<body>
<main>
<header><h1>{}</h1><p><bdi><!--# echo var="nidril_person" encoding="entity" --></bdi></p></header>
<ul>
{applications}</ul>
<p class="none">{}</p>
<section>
<h2>{}</h2>
<ul>
{links}</ul>
</section>
</main>
</body>
</html>
"#,
        words.code,
        if words.code == "ar" { "rtl" } else { "ltr" },
        own.title,
        own.title,
        own.none,
        own.links,
    ))
}

/// Write the page in every language.
pub fn publish(
    tiles: &Tiles,
    said: &str,
    told: &str,
    now: u64,
    directory: &Path,
) -> io::Result<()> {
    fs::create_dir_all(directory)?;
    for words in &LANGUAGES {
        let text = page(tiles, said, told, now, words)?;
        replace(
            &directory.join(format!("{}.html", words.code)),
            text.as_bytes(),
        )?;
    }
    Ok(())
}
