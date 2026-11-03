//! Characters: who the partner is. Voice (a designed, frozen Qwen3-TTS voice), personality and
//! backstory. Built-in characters live in characters/*.toml; the
//! player's own (made on the Characters page) in ~/AI/AppData/improv-coach/characters/*.toml.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};

pub const MAX_NAME_CHARS: usize = 40;
pub const MAX_TEXT_CHARS: usize = 400;

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct Character {
    /// File name without .toml.
    #[serde(default)]
    pub id: String,
    pub name: String,
    /// One line for menus and cards.
    pub summary: String,
    /// Qwen3-TTS voice (reference clip <voice_id>.wav in AppData/voices).
    pub voice_id: String,
    /// Who the voice is: used to design it (identity only, never an emotion).
    pub voice: String,
    pub personality: String,
    /// Optional (the built-ins have none: a vivid backstory pulls every scene its way).
    #[serde(default)]
    pub backstory: String,
    /// Shipped with the app (cannot be deleted from the page).
    #[serde(default, skip_deserializing)]
    pub builtin: bool,
}

/// A character picked from `list` by `seed` (None if there are none).
pub fn random(list: &[Character], seed: u64) -> Option<&Character> {
    (!list.is_empty()).then(|| &list[(seed % list.len() as u64) as usize])
}

pub struct CharacterBook {
    builtin_dir: PathBuf,
    user_dir: PathBuf,
    list: Vec<Character>,
}

impl CharacterBook {
    pub fn load(builtin_dir: PathBuf, user_dir: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&user_dir)?;
        let mut book = Self {
            builtin_dir,
            user_dir,
            list: Vec::new(),
        };
        book.reload()?;
        Ok(book)
    }

    pub fn reload(&mut self) -> Result<()> {
        let mut list = load_dir(&self.builtin_dir, true)?;
        for c in load_dir(&self.user_dir, false)? {
            if list.iter().any(|b| b.id == c.id) {
                tracing::warn!("ignoring user character {:?}: a built-in has that id", c.id);
                continue;
            }
            list.push(c);
        }
        self.list = list;
        Ok(())
    }

    pub fn all(&self) -> &[Character] {
        &self.list
    }

    pub fn get(&self, id: &str) -> Option<&Character> {
        self.list.iter().find(|c| c.id == id)
    }

    /// An id for a new character from its name, unique among existing ones.
    pub fn new_id(&self, name: &str) -> String {
        let base: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect::<String>()
            .split('-')
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("-");
        let base = if base.is_empty() {
            "character".to_string()
        } else {
            base
        };
        let mut id = base.clone();
        let mut n = 2;
        while self.get(&id).is_some() {
            id = format!("{base}-{n}");
            n += 1;
        }
        id
    }

    pub fn save_user(&mut self, c: &Character) -> Result<()> {
        let path = self.user_dir.join(format!("{}.toml", c.id));
        std::fs::write(&path, toml::to_string(c)?)
            .with_context(|| format!("writing {}", path.display()))?;
        self.reload()
    }

    /// Removes a player-made character; returns it so its voice files can be cleaned up.
    pub fn delete_user(&mut self, id: &str) -> Result<Character> {
        let Some(c) = self.get(id).cloned() else {
            bail!("no character {id:?}")
        };
        if c.builtin {
            bail!("{} is built in and cannot be deleted", c.name);
        }
        std::fs::remove_file(self.user_dir.join(format!("{id}.toml")))?;
        self.reload()?;
        Ok(c)
    }
}

pub fn load_dir(dir: &Path, builtin: bool) -> Result<Vec<Character>> {
    let mut out = Vec::new();
    if !dir.exists() {
        return Ok(out);
    }
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().is_none_or(|e| e != "toml") {
            continue;
        }
        let text = std::fs::read_to_string(&path)?;
        let mut c: Character =
            toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))?;
        c.id = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        c.builtin = builtin;
        out.push(c);
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// Built-in characters (the ones games may name as their default).
pub fn builtin_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("characters")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_characters_load() {
        let list = load_dir(&builtin_dir(), true).unwrap();
        assert!(list.len() >= 8);
        let bert = list.iter().find(|c| c.id == "bert").unwrap();
        assert_eq!(bert.voice_id, "EN_M_Gentle");
        assert!(bert.builtin);
    }

    #[test]
    fn random_pick_reaches_every_character() {
        let list = load_dir(&builtin_dir(), true).unwrap();
        assert!(random(&[], 7).is_none());
        let picked: std::collections::HashSet<_> = (0..list.len() as u64)
            .map(|s| random(&list, s).unwrap().id.clone())
            .collect();
        assert_eq!(picked.len(), list.len());
    }

    #[test]
    fn user_characters_save_reload_get_unique_ids_and_builtins_cannot_be_deleted() {
        let user = std::env::temp_dir().join(format!("improv-chars-{}", std::process::id()));
        let mut book = CharacterBook::load(builtin_dir(), user.clone()).unwrap();
        assert_eq!(book.new_id("Bert"), "bert-2", "taken by a built-in");
        let c = Character {
            id: book.new_id("Captain Kipper!"),
            name: "Captain Kipper".into(),
            summary: "Gruff sea dog".into(),
            voice_id: "EN_C_CaptainKipper".into(),
            voice: "A gravelly old pirate".into(),
            personality: "Loud".into(),
            backstory: "Lost a ship".into(),
            builtin: false,
        };
        assert_eq!(c.id, "captain-kipper");
        book.save_user(&c).unwrap();
        assert_eq!(book.get("captain-kipper").unwrap().name, "Captain Kipper");
        assert!(book.delete_user("bert").is_err());
        book.delete_user("captain-kipper").unwrap();
        assert!(book.get("captain-kipper").is_none());
        std::fs::remove_dir_all(user).unwrap();
    }
}
