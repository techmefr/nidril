//! Pages that tell anyone whether chosen applications answer: their name, how they
//! are now, each of the last thirty days and their last outages. Never an address,
//! nor an application that was not chosen.

use crate::replace;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt::Write as _, fs, io, path::Path};

const DAY: u64 = 86_400;
const DAYS: u64 = 30;
/// Beyond this, what the probes said tells nothing of the present.
pub(crate) const FRESH: u64 = 180;
const SHOWN_OUTAGES: usize = 10;

const UNKNOWN: &str = "unknown";

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
struct Outage {
    from: u64,
    to: Option<u64>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Followed {
    /// Answers and silences of each day.
    days: BTreeMap<u64, (u64, u64)>,
    outages: Vec<Outage>,
    /// Silent once: it takes a second time to be an outage.
    doubt: Option<u64>,
}

impl Followed {
    fn take(&mut self, at: u64, is_up: bool) {
        let (up, down) = self.days.entry(at / DAY).or_default();
        let open = self.outages.last_mut().filter(|one| one.to.is_none());
        if is_up {
            *up += 1;
            self.doubt = None;
            if let Some(outage) = open {
                outage.to = Some(at);
            }
            return;
        }
        *down += 1;
        if open.is_some() {
            return;
        }
        match self.doubt.take() {
            Some(from) => self.outages.push(Outage { from, to: None }),
            None => self.doubt = Some(at),
        }
    }

    fn forget(&mut self, at: u64) {
        let first = first(at);
        self.days.retain(|day, _| *day >= first);
        self.outages
            .retain(|one| one.to.is_none_or(|to| to / DAY >= first));
    }

    fn is_out(&self) -> bool {
        self.outages.last().is_some_and(|one| one.to.is_none())
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Standing {
    last: u64,
    applications: BTreeMap<String, Followed>,
}

/// What a page shows: its applications, and those put under maintenance.
#[derive(Debug, Default, Deserialize)]
pub struct Page {
    pub applications: Vec<String>,
    #[serde(default)]
    pub maintained: Vec<String>,
}

pub type Pages = BTreeMap<String, Page>;

fn first(now: u64) -> u64 {
    (now / DAY + 1).saturating_sub(DAYS)
}

/// What the probes saw last, and when.
pub(crate) fn seen(text: &str) -> (u64, BTreeMap<&str, bool>) {
    let at = text.lines().find_map(|line| line.strip_prefix("at="));
    let states = text.lines().filter_map(|line| {
        let mut words = line.split(' ');
        let name = words.next()?;
        match words.next()? {
            "up" => Some((name, true)),
            "down" => Some((name, false)),
            _ => None,
        }
    });
    let at = at.and_then(|at| at.parse().ok()).unwrap_or(0);
    (at, states.collect())
}

impl Standing {
    pub fn load(path: &Path) -> Self {
        fs::read(path)
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        replace(path, &serde_json::to_vec(self)?)
    }

    /// Count what the probes said, once, for the applications of the pages.
    pub fn read(&mut self, said: &str, pages: &Pages, now: u64) {
        let is_shown = |name: &str| {
            let mut every = pages.values().flat_map(|page| &page.applications);
            every.any(|one| one == name)
        };
        let is_kept_up = |name: &str| {
            let mut every = pages.values().flat_map(|page| &page.maintained);
            every.any(|one| one == name)
        };
        self.applications.retain(|name, _| is_shown(name));
        for followed in self.applications.values_mut() {
            followed.forget(now);
        }
        let (at, states) = seen(said);
        if at <= self.last || at > now || now - at > FRESH {
            return;
        }
        self.last = at;
        for (name, is_up) in states {
            if is_shown(name) && !is_kept_up(name) {
                let followed = self.applications.entry(name.into()).or_default();
                followed.take(at, is_up);
            }
        }
    }

    fn state(&self, name: &str, page: &Page, said: &str, now: u64) -> &'static str {
        if page.maintained.iter().any(|one| one == name) {
            return "maintenance";
        }
        let (at, states) = seen(said);
        if now.saturating_sub(at) > FRESH || !states.contains_key(name) {
            return UNKNOWN;
        }
        match self.applications.get(name).is_some_and(Followed::is_out) {
            true => "down",
            false => "up",
        }
    }

    /// One page, in one language.
    pub fn page(&self, page: &Page, said: &str, now: u64, words: &Words) -> String {
        let states: Vec<(&String, &str)> = page
            .applications
            .iter()
            .map(|name| (name, self.state(name, page, said, now)))
            .collect();
        let has = |wanted: &str| states.iter().any(|(_, state)| *state == wanted);
        let (tone, headline) = match (has("down"), has(UNKNOWN), has("maintenance")) {
            (true, _, _) => ("down", words.some_down),
            (_, true, _) => (UNKNOWN, words.some_unknown),
            (_, _, true) => ("maintenance", words.some_maintained),
            _ if states.is_empty() => (UNKNOWN, words.none),
            _ => ("up", words.all_up),
        };
        let mut cards = String::new();
        for (name, state) in &states {
            cards += &self.card(name, state, now, words);
        }
        format!(
            r#"<!doctype html>
<html lang="{}" dir="{}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="refresh" content="60">
<title>{}</title>
<link rel="stylesheet" href="/status.css">
</head>
<body>
<main>
<h1>{}</h1>
<p class="headline {tone}">{headline}</p>
{cards}<section>
<h2>{}</h2>
{}</section>
<footer>{} {}</footer>
</main>
</body>
</html>
"#,
            words.code,
            if words.code == "ar" { "rtl" } else { "ltr" },
            words.title,
            words.title,
            words.outages,
            self.outages(page, words),
            words.updated,
            moment(now),
        )
    }

    fn card(&self, name: &str, state: &str, now: u64, words: &Words) -> String {
        let none = Followed::default();
        let followed = self.applications.get(name).unwrap_or(&none);
        let mut days = String::new();
        for day in first(now)..first(now) + DAYS {
            let share = followed.days.get(&day).map(|count| thousandths(*count));
            let tone = match share {
                None => UNKNOWN,
                Some(1000) => "up",
                Some(share) if share >= 990 => "late",
                Some(_) => "down",
            };
            let told = share.map_or_else(|| words.unknown.into(), percent);
            let _ = write!(
                days,
                r#"<li class="{tone}" title="{} · {told}"><span>{} · {told}</span></li>"#,
                date(day),
                date(day)
            );
        }
        let total = followed
            .days
            .values()
            .fold((0, 0), |sum, one| (sum.0 + one.0, sum.1 + one.1));
        let total = match total {
            (0, 0) => "—".into(),
            total => percent(thousandths(total)),
        };
        let told = match state {
            "up" => words.up,
            "down" => words.down,
            "maintenance" => words.maintenance,
            _ => words.unknown,
        };
        format!(
            "<section>\n<h2><bdi>{name}</bdi> <span class=\"state {state}\">{told}</span></h2>\n<ol>{days}</ol>\n<p>{} <bdi>{total}</bdi></p>\n</section>\n",
            words.over_days
        )
    }

    fn outages(&self, page: &Page, words: &Words) -> String {
        let named = page.applications.iter().filter_map(|name| {
            let followed = self.applications.get(name)?;
            Some(followed.outages.iter().map(move |one| (name, one)))
        });
        let mut every: Vec<(&String, &Outage)> = named.flatten().collect();
        every.sort_by_key(|(_, one)| std::cmp::Reverse(one.from));
        if every.is_empty() {
            return format!("<p>{}</p>\n", words.no_outage);
        }
        let mut lines = String::new();
        for (name, one) in every.into_iter().take(SHOWN_OUTAGES) {
            let end = one.to.map_or_else(|| words.ongoing.into(), moment);
            let _ = writeln!(
                lines,
                "<li><b><bdi>{name}</bdi></b> {} → {end}</li>",
                moment(one.from)
            );
        }
        format!("<ul>\n{lines}</ul>\n")
    }
}

/// A silence is never rounded away.
fn thousandths((up, down): (u64, u64)) -> u64 {
    up * 1000 / (up + down).max(1)
}

fn percent(share: u64) -> String {
    match share % 10 {
        0 => format!("{} %", share / 10),
        tenth => format!("{}.{tenth} %", share / 10),
    }
}

/// The date of a day counted from 1970, in the calendar everyone uses.
fn date(day: u64) -> String {
    let is_leap = |year: u64| {
        year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
    };
    let (mut year, mut left) = (1970, day);
    while left >= 365 + u64::from(is_leap(year)) {
        left -= 365 + u64::from(is_leap(year));
        year += 1;
    }
    let february = 28 + u64::from(is_leap(year));
    let mut month = 1;
    for length in [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30] {
        if left < length {
            break;
        }
        left -= length;
        month += 1;
    }
    format!("{year}-{month:02}-{:02}", left + 1)
}

fn moment(at: u64) -> String {
    let (hour, minute) = (at % DAY / 3600, at % 3600 / 60);
    let day = date(at / DAY);
    format!(
        r#"<time datetime="{day}T{hour:02}:{minute:02}Z">{day} {hour:02}:{minute:02} UTC</time>"#
    )
}

/// Write every page in every language, and take away those no longer asked for.
pub fn publish(
    standing: &Standing,
    pages: &Pages,
    said: &str,
    now: u64,
    directory: &Path,
) -> io::Result<()> {
    for (name, page) in pages {
        let at = directory.join(name);
        fs::create_dir_all(&at)?;
        for words in &LANGUAGES {
            let text = standing.page(page, said, now, words);
            replace(&at.join(format!("{}.html", words.code)), text.as_bytes())?;
        }
    }
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let is_asked = entry
            .file_name()
            .to_str()
            .is_some_and(|name| pages.contains_key(name));
        if !is_asked {
            fs::remove_dir_all(entry.path())?;
        }
    }
    Ok(())
}

pub struct Words {
    pub code: &'static str,
    title: &'static str,
    all_up: &'static str,
    some_down: &'static str,
    some_unknown: &'static str,
    some_maintained: &'static str,
    none: &'static str,
    pub(crate) up: &'static str,
    pub(crate) down: &'static str,
    pub(crate) unknown: &'static str,
    maintenance: &'static str,
    over_days: &'static str,
    outages: &'static str,
    no_outage: &'static str,
    ongoing: &'static str,
    updated: &'static str,
}

/// The first is for whoever asks for none of the others.
pub const LANGUAGES: [Words; 10] = [
    Words {
        code: "en",
        title: "Service status",
        all_up: "Everything answers",
        some_down: "Some services do not answer",
        some_unknown: "The state of some services is not known",
        some_maintained: "Maintenance under way",
        none: "No service is shown here",
        up: "Answers",
        down: "Does not answer",
        unknown: "Unknown",
        maintenance: "Maintenance",
        over_days: "Over 30 days:",
        outages: "Last outages",
        no_outage: "No outage in 30 days",
        ongoing: "under way",
        updated: "Updated",
    },
    Words {
        code: "fr",
        title: "État des services",
        all_up: "Tout répond",
        some_down: "Des services ne répondent pas",
        some_unknown: "L’état de certains services n’est pas connu",
        some_maintained: "Maintenance en cours",
        none: "Aucun service n’est montré ici",
        up: "Répond",
        down: "Ne répond pas",
        unknown: "Inconnu",
        maintenance: "Maintenance",
        over_days: "Sur 30 jours :",
        outages: "Dernières pannes",
        no_outage: "Aucune panne en 30 jours",
        ongoing: "en cours",
        updated: "Mis à jour",
    },
    Words {
        code: "de",
        title: "Status der Dienste",
        all_up: "Alles antwortet",
        some_down: "Einige Dienste antworten nicht",
        some_unknown: "Der Zustand einiger Dienste ist nicht bekannt",
        some_maintained: "Wartung läuft",
        none: "Hier wird kein Dienst gezeigt",
        up: "Antwortet",
        down: "Antwortet nicht",
        unknown: "Unbekannt",
        maintenance: "Wartung",
        over_days: "Über 30 Tage:",
        outages: "Letzte Ausfälle",
        no_outage: "Kein Ausfall in 30 Tagen",
        ongoing: "dauert an",
        updated: "Aktualisiert",
    },
    Words {
        code: "es",
        title: "Estado de los servicios",
        all_up: "Todo responde",
        some_down: "Algunos servicios no responden",
        some_unknown: "No se conoce el estado de algunos servicios",
        some_maintained: "Mantenimiento en curso",
        none: "Aquí no se muestra ningún servicio",
        up: "Responde",
        down: "No responde",
        unknown: "Desconocido",
        maintenance: "Mantenimiento",
        over_days: "En 30 días:",
        outages: "Últimas caídas",
        no_outage: "Ninguna caída en 30 días",
        ongoing: "en curso",
        updated: "Actualizado",
    },
    Words {
        code: "it",
        title: "Stato dei servizi",
        all_up: "Tutto risponde",
        some_down: "Alcuni servizi non rispondono",
        some_unknown: "Lo stato di alcuni servizi non è noto",
        some_maintained: "Manutenzione in corso",
        none: "Qui non è mostrato alcun servizio",
        up: "Risponde",
        down: "Non risponde",
        unknown: "Sconosciuto",
        maintenance: "Manutenzione",
        over_days: "In 30 giorni:",
        outages: "Ultime interruzioni",
        no_outage: "Nessuna interruzione in 30 giorni",
        ongoing: "in corso",
        updated: "Aggiornato",
    },
    Words {
        code: "pt",
        title: "Estado dos serviços",
        all_up: "Tudo responde",
        some_down: "Alguns serviços não respondem",
        some_unknown: "O estado de alguns serviços não é conhecido",
        some_maintained: "Manutenção em curso",
        none: "Nenhum serviço é mostrado aqui",
        up: "Responde",
        down: "Não responde",
        unknown: "Desconhecido",
        maintenance: "Manutenção",
        over_days: "Em 30 dias:",
        outages: "Últimas falhas",
        no_outage: "Nenhuma falha em 30 dias",
        ongoing: "em curso",
        updated: "Atualizado",
    },
    Words {
        code: "ja",
        title: "サービスの状態",
        all_up: "すべて応答しています",
        some_down: "応答しないサービスがあります",
        some_unknown: "状態が不明なサービスがあります",
        some_maintained: "メンテナンス中です",
        none: "表示するサービスはありません",
        up: "応答あり",
        down: "応答なし",
        unknown: "不明",
        maintenance: "メンテナンス",
        over_days: "30日間：",
        outages: "最近の障害",
        no_outage: "30日間に障害はありません",
        ongoing: "継続中",
        updated: "更新",
    },
    Words {
        code: "ko",
        title: "서비스 상태",
        all_up: "모두 응답합니다",
        some_down: "응답하지 않는 서비스가 있습니다",
        some_unknown: "상태를 알 수 없는 서비스가 있습니다",
        some_maintained: "점검 중입니다",
        none: "표시할 서비스가 없습니다",
        up: "응답함",
        down: "응답 없음",
        unknown: "알 수 없음",
        maintenance: "점검",
        over_days: "30일 동안:",
        outages: "최근 장애",
        no_outage: "30일 동안 장애가 없습니다",
        ongoing: "진행 중",
        updated: "업데이트",
    },
    Words {
        code: "zh",
        title: "服务状态",
        all_up: "全部正常响应",
        some_down: "部分服务没有响应",
        some_unknown: "部分服务状态未知",
        some_maintained: "正在维护",
        none: "此处没有显示任何服务",
        up: "有响应",
        down: "无响应",
        unknown: "未知",
        maintenance: "维护",
        over_days: "30 天内：",
        outages: "最近的故障",
        no_outage: "30 天内没有故障",
        ongoing: "进行中",
        updated: "更新于",
    },
    Words {
        code: "ar",
        title: "حالة الخدمات",
        all_up: "كل الخدمات تستجيب",
        some_down: "بعض الخدمات لا تستجيب",
        some_unknown: "حالة بعض الخدمات غير معروفة",
        some_maintained: "الصيانة جارية",
        none: "لا توجد خدمة معروضة هنا",
        up: "تستجيب",
        down: "لا تستجيب",
        unknown: "غير معروفة",
        maintenance: "صيانة",
        over_days: "خلال 30 يومًا:",
        outages: "آخر الأعطال",
        no_outage: "لا أعطال خلال 30 يومًا",
        ongoing: "مستمر",
        updated: "آخر تحديث",
    },
];
