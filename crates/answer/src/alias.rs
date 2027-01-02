//! "By X I mean Y": words the user confirmed after "Did you mean …?" (`<personal>.aliases`).
//! They live on the user's machine like the rest of personal memory, and can be listed and
//! deleted (`peeso-cli alias`).

use std::io;
use std::path::{Path, PathBuf};

use understand::calendar::Moment;
use understand::store::{beside, read, write};

const HEADER: &str = "Words you confirmed: date, what you say, what you mean";

pub struct Alias {
    pub date: String,
    pub said: String,
    pub meant: String,
}

pub struct Aliases {
    path: PathBuf,
    pub items: Vec<Alias>,
    /// Added since this was opened.
    session: Vec<String>,
}

impl Aliases {
    pub fn open(personal: &Path) -> io::Result<Self> {
        let path = beside(personal, ".aliases");
        let items = read(&path)?
            .into_iter()
            .filter_map(|r| <[String; 3]>::try_from(r).ok().map(|[date, said, meant]| Alias { date, said, meant }))
            .collect();
        Ok(Self { path, items, session: Vec::new() })
    }

    pub fn get(&self, said: &str) -> Option<&str> {
        self.items.iter().find(|a| a.said == said).map(|a| a.meant.as_str())
    }

    pub fn add(&mut self, said: &str, meant: &str) -> io::Result<()> {
        let _leave = maintenance::writing()?;
        self.items.retain(|a| a.said != said);
        self.items.push(Alias { date: Moment::now().date.to_string(), said: said.into(), meant: meant.into() });
        self.session.push(said.into());
        self.save()
    }

    /// Whether there was one to delete.
    pub fn delete(&mut self, said: &str) -> io::Result<bool> {
        let _leave = maintenance::writing()?;
        let n = self.items.len();
        self.items.retain(|a| a.said != said);
        if self.items.len() == n {
            return Ok(false);
        }
        self.save()?;
        Ok(true)
    }

    /// What was added so far stays, whatever happens later.
    pub(crate) fn keep_session(&mut self) {
        self.session.clear();
    }

    /// Takes back what this session added.
    pub(crate) fn drop_session(&mut self) -> io::Result<()> {
        if self.session.is_empty() {
            return Ok(());
        }
        maintenance::end_early()?;
        for said in std::mem::take(&mut self.session) {
            self.delete(&said)?;
        }
        Ok(())
    }

    fn save(&self) -> io::Result<()> {
        write(&self.path, HEADER, self.items.iter().map(|a| vec![a.date.clone(), a.said.clone(), a.meant.clone()]))
    }
}
