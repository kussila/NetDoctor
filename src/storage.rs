use crate::model::*;
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OptionalExtension, params};
use std::path::Path;

pub struct Store(Connection);
impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let c = Connection::open(path)?;
        c.busy_timeout(std::time::Duration::from_secs(3))?;
        c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL;")?;
        let version: u32 = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        ensure!(version <= 1, "Base créée par une version plus récente");
        if version == 0 {
            c.execute_batch(include_str!("../migrations/001.sql"))?;
        }
        Ok(Self(c))
    }

    pub fn begin(&self, m: &Meta) -> Result<i64> {
        self.0.execute(
            "INSERT INTO sessions(started,meta,state) VALUES (?1,?2,'ouverte')",
            params![m.started_ms, serde_json::to_string(m)?],
        )?;
        Ok(self.0.last_insert_rowid())
    }

    pub fn save(&self, id: i64, r: &Round) -> Result<()> {
        self.0.execute(
            "INSERT INTO rounds(session,at_ms,samples) VALUES (?1,?2,?3)",
            params![id, r.at_ms, serde_json::to_string(&r.samples)?],
        )?;
        Ok(())
    }

    pub fn finish(&self, id: i64, state: &str) -> Result<()> {
        self.0.execute(
            "UPDATE sessions SET state=?1 WHERE id=?2",
            params![state, id],
        )?;
        Ok(())
    }

    pub fn history(&self, after: i64) -> Result<Vec<(i64, Meta, String, i64)>> {
        let mut query = self.0.prepare(
            "SELECT id, meta, state,
                    (SELECT COUNT(*) FROM rounds WHERE session = s.id)
             FROM sessions AS s
             WHERE started >= ?1
             ORDER BY id DESC",
        )?;
        let mut rows = query.query([after])?;
        let mut v = vec![];
        while let Some(r) = rows.next()? {
            v.push((
                r.get(0)?,
                serde_json::from_str(&r.get::<_, String>(1)?)?,
                r.get(2)?,
                r.get(3)?,
            ));
        }
        Ok(v)
    }

    pub fn has_rounds(&self, id: i64) -> Result<bool> {
        Ok(self.0.query_row(
            "SELECT EXISTS(SELECT 1 FROM rounds WHERE session=?1)",
            [id],
            |r| r.get(0),
        )?)
    }

    pub fn load(&self, selected: Option<i64>) -> Result<Session> {
        let id = match selected {
            Some(n) => n,
            None => self
                .0
                .query_row(
                    "SELECT session FROM rounds ORDER BY session DESC LIMIT 1",
                    [],
                    |r| r.get(0),
                )
                .optional()?
                .context("Aucune mesure. Lancez netdoctor check ou netdoctor demo.")?,
        };
        let (meta, state): (String, String) = self
            .0
            .query_row("SELECT meta,state FROM sessions WHERE id=?1", [id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()?
            .context("Session introuvable")?;
        let mut q = self
            .0
            .prepare("SELECT at_ms,samples FROM rounds WHERE session=?1 ORDER BY seq")?;
        let mut rows = q.query([id])?;
        let mut rounds = vec![];
        while let Some(r) = rows.next()? {
            rounds.push(Round {
                at_ms: r.get(0)?,
                samples: serde_json::from_str(&r.get::<_, String>(1)?)?,
            })
        }
        ensure!(
            !rounds.is_empty(),
            "Aucune série complète dans cette session"
        );
        Ok(Session {
            id,
            meta: serde_json::from_str(&meta)?,
            state,
            rounds,
        })
    }

    pub fn delete(&self, id: i64) -> Result<()> {
        ensure!(
            self.0.execute("DELETE FROM sessions WHERE id=?1", [id])? == 1,
            "Session introuvable"
        );
        Ok(())
    }

    pub fn purge(&self, days: u16) -> Result<()> {
        if days > 0 {
            self.0.execute(
                "DELETE FROM sessions WHERE started<?1 AND state!='ouverte'",
                [now() - i64::from(days) * 86400000],
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn storage_round_trip() {
        let db = Store::open(Path::new(":memory:")).unwrap();
        let s = crate::demo::fixture().unwrap();
        let id = db.begin(&s.meta).unwrap();
        db.save(id, &s.rounds[0]).unwrap();
        assert_eq!(db.load(None).unwrap().state, "ouverte");
        db.finish(id, "terminée").unwrap();
        assert_eq!(db.load(Some(id)).unwrap().rounds[0].samples.len(), 5);
        assert_eq!(db.history(s.meta.started_ms + 1).unwrap().len(), 0);
        db.delete(id).unwrap();
        assert!(db.load(None).is_err());
    }
}
