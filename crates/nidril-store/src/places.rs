//! What the places and their applications are called, how many applications a
//! place may have, and how many it has. The identifiers never change: the
//! rules, the jobs and the secrets name them, and only them.

use crate::{Store, StoreError};
use rusqlite::{params, Connection, OptionalExtension};

/// In `applications`, job 0 is what the host itself said it has. An empty
/// environment in `titles` is the whole project.
pub(crate) const ADD_PLACES: &str = "
CREATE TABLE titles (
    organisation TEXT NOT NULL,
    project TEXT NOT NULL,
    environment TEXT NOT NULL,
    name TEXT,
    tags TEXT NOT NULL DEFAULT '',
    quota INTEGER,
    PRIMARY KEY (organisation, project, environment)
);
CREATE TABLE service_titles (
    agent TEXT NOT NULL,
    application TEXT NOT NULL,
    name TEXT,
    tags TEXT NOT NULL DEFAULT '',
    PRIMARY KEY (agent, application)
);
CREATE TABLE applications (
    agent TEXT NOT NULL,
    application TEXT NOT NULL,
    job INTEGER NOT NULL,
    PRIMARY KEY (agent, application, job)
);
";

/// A creation that failed or was given up holds no place.
const LIVE: &str = "(a.job = 0 OR j.state NOT IN ('failed', 'cancelled'))";
/// What comes before a job: what is there, may be, or was asked for earlier.
const AHEAD: &str = "(a.job < ?1 OR j.state IN ('running', 'unknown', 'succeeded'))";

/// What something is called and filed under, beside its identifier.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Title {
    /// Its identifier is shown without one.
    pub name: Option<String>,
    pub tags: Vec<String>,
}

fn title(name: Option<String>, tags: &str) -> Title {
    Title {
        name,
        tags: tags.split_whitespace().map(String::from).collect(),
    }
}

fn limit(
    connection: &Connection,
    organisation: &str,
    project: &str,
    environment: &str,
) -> Result<Option<u32>, StoreError> {
    let found = connection
        .query_row(
            "SELECT quota FROM titles
             WHERE organisation = ?1 AND project = ?2 AND environment = ?3",
            params![organisation, project, environment],
            |row| row.get::<_, Option<u32>>(0),
        )
        .optional()?;
    Ok(found.flatten())
}

/// The place whose quota leaves no room for what this job creates, if any.
pub(crate) fn excess(
    connection: &Connection,
    agent: &str,
    application: &str,
    job: i64,
) -> Result<Option<String>, StoreError> {
    let place = connection
        .query_row(
            "SELECT organisation, project, environment FROM places WHERE agent = ?1",
            [agent],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            },
        )
        .optional()?;
    let Some((organisation, project, environment)) = place else {
        return Ok(None);
    };
    // What is there already takes no more room by being asked for again.
    let is_held: bool = connection.query_row(
        &format!(
            "SELECT EXISTS (SELECT 1 FROM applications a LEFT JOIN jobs j ON j.id = a.job
             WHERE a.agent = ?2 AND a.application = ?3 AND a.job <> ?1 AND {LIVE} AND {AHEAD})"
        ),
        params![job, agent, application],
        |row| row.get(0),
    )?;
    if is_held {
        return Ok(None);
    }
    for within in ["", &environment] {
        let Some(most) = limit(connection, &organisation, &project, within)? else {
            continue;
        };
        let used: u32 = connection.query_row(
            &format!(
                "SELECT COUNT(*) FROM (SELECT DISTINCT a.agent, a.application
                 FROM applications a JOIN places p ON p.agent = a.agent
                 LEFT JOIN jobs j ON j.id = a.job
                 WHERE p.organisation = ?2 AND p.project = ?3 AND (?4 = '' OR p.environment = ?4)
                     AND a.job <> ?1 AND {LIVE} AND {AHEAD})"
            ),
            params![job, organisation, project, within],
            |row| row.get(0),
        )?;
        if used >= most {
            let end = if within.is_empty() {
                String::new()
            } else {
                format!("/{within}")
            };
            return Ok(Some(format!(
                "{organisation}/{project}{end}, limited to {most}"
            )));
        }
    }
    Ok(None)
}

pub(crate) fn claim(
    connection: &Connection,
    agent: &str,
    application: &str,
    job: i64,
) -> Result<(), StoreError> {
    connection.execute(
        "INSERT OR IGNORE INTO applications (agent, application, job) VALUES (?1, ?2, ?3)",
        params![agent, application, job],
    )?;
    Ok(())
}

/// What is no longer there gives its name back.
fn drop_titles(connection: &Connection, agent: &str) -> Result<(), StoreError> {
    connection.execute(
        "DELETE FROM service_titles WHERE agent = ?1 AND application NOT IN
             (SELECT application FROM applications WHERE agent = ?1)",
        [agent],
    )?;
    Ok(())
}

const ENDED: &str = "(job = 0 OR job IN (SELECT id FROM jobs
    WHERE state IN ('succeeded', 'failed', 'cancelled')))";

impl Store {
    /// Why this creation may not go ahead now, if the quota changed since it
    /// was asked for.
    pub fn over_quota(
        &self,
        agent: &str,
        application: &str,
        job: i64,
    ) -> Result<Option<String>, StoreError> {
        excess(&self.connection, agent, application, job)
    }

    /// Everything a host has, as it says it. What it was asked to create and
    /// has not done yet still counts.
    pub fn learn_applications(&mut self, agent: &str, names: &[String]) -> Result<(), StoreError> {
        let tx = self.write()?;
        tx.execute(
            &format!("DELETE FROM applications WHERE agent = ?1 AND {ENDED}"),
            [agent],
        )?;
        for name in names {
            claim(&tx, agent, name, 0)?;
        }
        drop_titles(&tx, agent)?;
        tx.commit()?;
        Ok(())
    }

    /// A host no longer has this application.
    pub fn forget_application(&mut self, agent: &str, name: &str) -> Result<(), StoreError> {
        let tx = self.write()?;
        tx.execute(
            &format!("DELETE FROM applications WHERE agent = ?1 AND application = ?2 AND {ENDED}"),
            params![agent, name],
        )?;
        drop_titles(&tx, agent)?;
        tx.commit()?;
        Ok(())
    }

    /// Each application known, and its host, those still being created included.
    pub fn applications(&self) -> Result<Vec<(String, String)>, StoreError> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT DISTINCT a.agent, a.application FROM applications a
             LEFT JOIN jobs j ON j.id = a.job WHERE {LIVE} ORDER BY a.agent, a.application"
        ))?;
        let found = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(found.collect::<Result<_, _>>()?)
    }

    /// The quota of an environment, or of the whole project without one.
    pub fn quota(
        &self,
        organisation: &str,
        project: &str,
        environment: Option<&str>,
    ) -> Result<Option<u32>, StoreError> {
        limit(
            &self.connection,
            organisation,
            project,
            environment.unwrap_or_default(),
        )
    }

    pub fn set_quota(
        &mut self,
        organisation: &str,
        project: &str,
        environment: Option<&str>,
        most: Option<u32>,
    ) -> Result<(), StoreError> {
        self.connection.execute(
            "INSERT INTO titles (organisation, project, environment, quota)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (organisation, project, environment) DO UPDATE SET quota = excluded.quota",
            params![organisation, project, environment.unwrap_or_default(), most],
        )?;
        Ok(())
    }

    pub fn title_of_place(
        &self,
        organisation: &str,
        project: &str,
        environment: Option<&str>,
    ) -> Result<Title, StoreError> {
        let found = self
            .connection
            .query_row(
                "SELECT name, tags FROM titles
                 WHERE organisation = ?1 AND project = ?2 AND environment = ?3",
                params![organisation, project, environment.unwrap_or_default()],
                |row| Ok(title(row.get(0)?, &row.get::<_, String>(1)?)),
            )
            .optional()?;
        Ok(found.unwrap_or_default())
    }

    pub fn call_place(
        &mut self,
        organisation: &str,
        project: &str,
        environment: Option<&str>,
        title: &Title,
    ) -> Result<(), StoreError> {
        self.connection.execute(
            "INSERT INTO titles (organisation, project, environment, name, tags)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (organisation, project, environment)
                 DO UPDATE SET name = excluded.name, tags = excluded.tags",
            params![
                organisation,
                project,
                environment.unwrap_or_default(),
                title.name,
                title.tags.join(" ")
            ],
        )?;
        Ok(())
    }

    pub fn title_of_service(&self, agent: &str, application: &str) -> Result<Title, StoreError> {
        let found = self
            .connection
            .query_row(
                "SELECT name, tags FROM service_titles WHERE agent = ?1 AND application = ?2",
                params![agent, application],
                |row| Ok(title(row.get(0)?, &row.get::<_, String>(1)?)),
            )
            .optional()?;
        Ok(found.unwrap_or_default())
    }

    pub fn call_service(
        &mut self,
        agent: &str,
        application: &str,
        title: &Title,
    ) -> Result<(), StoreError> {
        self.connection.execute(
            "INSERT OR REPLACE INTO service_titles (agent, application, name, tags)
             VALUES (?1, ?2, ?3, ?4)",
            params![agent, application, title.name, title.tags.join(" ")],
        )?;
        Ok(())
    }
}
