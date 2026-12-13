//! Availability of front images in Forge's local per-edition picture folders.
use super::{Paper, PrintDb};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

#[derive(Default)]
struct Folder {
    has_files: bool,
    stems: HashSet<String>,
}

impl Folder {
    fn read(path: &Path) -> Self {
        let mut folder = Self::default();
        if let Ok(files) = fs::read_dir(path) {
            for entry in files.flatten() {
                folder.has_files = true;
                let name = entry.file_name();
                if let Some(name) = name.to_str()
                    && (name.ends_with(".jpg") || name.ends_with(".png"))
                    && let Some((stem, _)) = name.split_once('.')
                {
                    folder.stems.insert(stem.into());
                }
            }
        }
        folder
    }
}

#[derive(Default)]
struct Index {
    folders: HashMap<String, Folder>,
    answers: HashMap<String, bool>,
}

#[derive(Default)]
pub(super) struct LocalImages {
    root: Option<PathBuf>,
    index: Mutex<Index>,
}

impl LocalImages {
    fn new(root: PathBuf) -> Self {
        Self {
            root: Some(root),
            ..Default::default()
        }
    }

    fn check(&self, db: &PrintDb, paper: Paper, cached: bool, update: bool) -> bool {
        let Some(root) = &self.root else { return false };
        let mut index = self.index.lock().unwrap();
        let key = cached.then(|| paper.request());
        if !update && let Some(answer) = key.as_ref().and_then(|k| index.answers.get(k)) {
            return *answer;
        }
        let set = &paper.edition.code2;
        let folder = index
            .folders
            .entry(set.clone())
            .or_insert_with(|| Folder::read(&root.join(set)));
        let found = if folder.has_files {
            if update {
                folder.stems.insert(paper.print.name.clone());
            }
            let stem = db.front_image_stem(paper);
            folder
                .stems
                .contains(stem.split('.').next().unwrap_or(&stem))
        } else {
            false
        };
        if let Some(key) = key {
            index.answers.insert(key, found);
        }
        found
    }
}

impl PrintDb {
    /// Use a different local card picture directory with a fresh availability cache.
    pub fn set_card_picture_directory(&mut self, path: impl Into<PathBuf>) {
        self.images = LocalImages::new(path.into());
    }
    pub fn front_image_stem(&self, paper: Paper) -> String {
        let p = paper.print;
        let name = if p.name.contains(" // ") {
            p.name.replace(" // ", "")
        } else if !p.flavor_name.is_empty() {
            p.flavor_name.clone()
        } else if !p.variant.is_empty() {
            format!("{} {}", p.name, p.variant)
        } else {
            p.name.clone()
        };
        let mut stem: String = name
            .nfd()
            .filter(|&c| !is_combining_mark(c) && !matches!(c, '"' | '/' | ':' | '?'))
            .collect();
        // Apache Commons also decomposes the barred L, which Unicode NFD leaves intact.
        if stem.contains(['Ł', 'ł']) {
            stem = stem.replace('Ł', "L").replace('ł', "l");
        }
        let count = self.art_count(Some(&p.name), Some(&paper.edition.code), Some(&p.variant));
        if count > 1 {
            stem.push_str(&((p.art.saturating_sub(1) % count) + 1).to_string());
        }
        stem
    }
    /// Forge ImageKeys.hasImage, using the folder index directly.
    pub fn image_available(&self, paper: Paper) -> bool {
        self.images.check(self, paper, false, false)
    }
}

impl Paper<'_> {
    /// Forge PaperCard.hasImage, which remembers the lookup per printing.
    pub fn has_image(self, db: &PrintDb) -> bool {
        db.images.check(db, self, true, false)
    }
    pub fn update_image(self, db: &PrintDb) -> bool {
        db.images.check(db, self, true, true)
    }
}

pub(super) fn default_directory() -> PathBuf {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_default();
    let cache = if cfg!(target_os = "windows") {
        std::env::var_os("LOCALAPPDATA")
            .or_else(|| std::env::var_os("APPDATA"))
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".forge"))
            .join("Forge/Cache")
    } else if cfg!(target_os = "macos") {
        home.join("Library/Caches/Forge")
    } else {
        home.join(".cache/forge")
    };
    cache.join("pics/cards")
}
