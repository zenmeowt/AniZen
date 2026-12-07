use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, params};
use std::path::Path;
use url::Url;

pub const HOME: &str = "https://reanime.cz/";

#[derive(Debug, Clone)]
pub struct Entry {
    pub id: i64,
    pub title: String,
    pub url: String,
    pub favorite: bool,
    pub watched: i64,
    pub last_opened: Option<i64>,
}

pub fn reanime_url(input: &str) -> Result<String> {
    let mut url = Url::parse(input.trim()).context("Paste a complete ReAnime HTTPS link")?;
    ensure!(url.scheme() == "https" && url.host_str() == Some("reanime.cz")
        && url.username().is_empty() && url.password().is_none() && url.port().is_none(),
        "Only HTTPS links on reanime.cz are accepted");
    url.set_fragment(None);
    Ok(url.to_string())
}

pub fn data_dir() -> std::path::PathBuf {
    dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("AniZen")
}
pub struct Store(Connection);
impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.busy_timeout(std::time::Duration::from_secs(2))?;
        conn.execute_batch(include_str!("schema.sql"))?;
        Ok(Self(conn))
    }
    pub fn local() -> Result<Self> {
        let dir = dirs::data_local_dir().context("Local application data folder unavailable")?.join("AniZen");
        std::fs::create_dir_all(&dir)?;
        Self::open(&dir.join("library.sqlite3"))
    }
    pub fn add(&self, title: &str, url: &str) -> Result<()> {
        let title = title.trim();
        ensure!(!title.is_empty() && title.chars().count() <= 300, "Enter a title of 1–300 characters");
        let url = reanime_url(url)?;
        self.0.execute("INSERT INTO library(title,url) VALUES (?1,?2) ON CONFLICT(url) DO UPDATE SET title=excluded.title", params![title,url])?;
        Ok(())
    }
    pub fn entries(&self) -> Result<Vec<Entry>> {
        let mut stmt = self.0.prepare("SELECT id,title,url,favorite,watched,last_opened FROM library ORDER BY coalesce(last_opened,created_at) DESC,id DESC")?;
        let rows = stmt.query_map([], |r| Ok(Entry { id:r.get(0)?,title:r.get(1)?,url:r.get(2)?,favorite:r.get(3)?,watched:r.get(4)?,last_opened:r.get(5)? }))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
    pub fn favorite(&self, id:i64) -> Result<()> {
        self.0.execute("UPDATE library SET favorite=1-favorite WHERE id=?1", [id])?; Ok(())
    }
    pub fn progress(&self,id:i64,delta:i64) -> Result<()> {
        self.0.execute("UPDATE library SET watched=max(0,watched+?1) WHERE id=?2", params![delta,id])?; Ok(())
    }
    pub fn opened(&self,id:i64) -> Result<()> {
        self.0.execute("UPDATE library SET last_opened=unixepoch() WHERE id=?1", [id])?; Ok(())
    }
    pub fn remove(&self,id:i64) -> Result<()> {
        self.0.execute("DELETE FROM library WHERE id=?1", [id])?; Ok(())
    }
    pub fn position(&self, key: &str) -> Result<f64> {
        use rusqlite::OptionalExtension;
        Ok(self.0.query_row("SELECT position FROM playback WHERE media_key=?1", [key], |r| r.get(0)).optional()?.unwrap_or(0.0))
    }
    pub fn save_position(&self, key: &str, position: f64, duration: f64) -> Result<()> {
        if !position.is_finite() || position < 0.0 || !duration.is_finite() || duration < 0.0 { return Ok(()); }
        self.0.execute("INSERT INTO playback(media_key,position,duration,updated_at) VALUES (?1,?2,?3,unixepoch()) ON CONFLICT(media_key) DO UPDATE SET position=excluded.position,duration=excluded.duration,updated_at=excluded.updated_at", params![key,position,duration])?;
        Ok(())
    }
    pub fn clear_history(&self) -> Result<()> {
        self.0.execute("UPDATE library SET last_opened=NULL", [])?; Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn rejects_untrusted_links() {
        for bad in ["http://reanime.cz/", "https://reanime.cz.evil.test/", "https://reanime.cz@evil.test/", "file:///tmp/foo", "https://user@reanime.cz/", "https://reanime.cz:444/"] {
            assert!(reanime_url(bad).is_err(), "{bad}");
        }
        assert_eq!(reanime_url("https://reanime.cz/#section").unwrap(), HOME);
    }
    #[test] fn library_lifecycle() -> Result<()> {
        let s=Store::open(Path::new(":memory:"))?;
        s.add("Title",HOME)?; s.add("Updated",HOME)?;
        let e=s.entries()?; assert_eq!(e.len(),1); assert_eq!(e[0].title,"Updated");
        let id=e[0].id;
        s.favorite(id)?; s.progress(id,-1)?; assert_eq!(s.entries()?[0].watched,0);
        s.progress(id,1)?; s.opened(id)?;
        let e=s.entries()?; assert!(e[0].favorite); assert_eq!(e[0].watched,1); assert!(e[0].last_opened.is_some());
        s.clear_history()?; assert!(s.entries()?[0].last_opened.is_none());
        s.remove(id)?; assert!(s.entries()?.is_empty()); Ok(())
    }
}
