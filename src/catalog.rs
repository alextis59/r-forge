//! Read Forge's distributed card scripts directly from its zipped resources.
use std::{
    collections::HashMap,
    fs::File,
    io::{BufReader, Read},
    path::{Path, PathBuf},
};
use zip::ZipArchive;

pub(crate) fn printed_name<'a>(script: &'a str, first: &'a str) -> std::borrow::Cow<'a, str> {
    if script.lines().any(|l| l.trim() == "AlternateMode:Split") {
        script
            .lines()
            .filter_map(|l| l.trim_start_matches('\u{feff}').strip_prefix("Name:"))
            .map(str::trim)
            .collect::<Vec<_>>()
            .join(" // ")
            .into()
    } else {
        first.into()
    }
}

pub fn forge_home() -> PathBuf {
    if let Some(path) = std::env::var_os("FORGE_HOME") {
        return path.into();
    }
    let cache = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache")
        });
    cache.join("magic-world/forge-2.0.16")
}
pub struct Catalog {
    scripts: Vec<String>,
    names: HashMap<String, usize>,
    flavor_names: HashMap<String, usize>,
}
impl Catalog {
    pub fn installed() -> Result<Self, String> {
        Self::open(&forge_home().join("res/cardsfolder/cardsfolder.zip"))
    }
    pub fn open(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| {
            format!("{}: {e}. Install the pinned release with scripts/install-forge.sh or set FORGE_HOME", path.display())
        })?;
        let mut zip = ZipArchive::new(BufReader::new(file)).map_err(|e| e.to_string())?;
        let mut catalog = Self {
            scripts: Vec::with_capacity(zip.len()),
            names: HashMap::with_capacity(zip.len()),
            flavor_names: HashMap::new(),
        };
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
            if !entry.name().ends_with(".txt") {
                continue;
            }
            let mut bytes = Vec::with_capacity(
                entry
                    .size()
                    .try_into()
                    .map_err(|_| "oversized card script")?,
            );
            entry
                .read_to_end(&mut bytes)
                .map_err(|e| format!("{}: {e}", entry.name()))?;
            let script = String::from_utf8(bytes).map_err(|e| format!("{}: {e}", entry.name()))?;
            let id = catalog.scripts.len();
            let mut faces = Vec::new();
            for line in script.lines() {
                if let Some(name) = line.trim_start_matches('\u{feff}').strip_prefix("Name:") {
                    let key = name.trim().to_lowercase();
                    catalog.names.entry(key.clone()).or_insert(id);
                    faces.push(key);
                } else if let Some((_, name)) = line.split_once("FlavorName:") {
                    catalog
                        .flavor_names
                        .entry(name.trim().to_lowercase())
                        .or_insert(id);
                }
            }
            if faces.len() > 1 {
                catalog.names.entry(faces.join(" // ")).or_insert(id);
            }
            catalog.scripts.push(script);
        }
        // A prepared spell or a split card may refer to an existing face instead of
        // repeating its rules. Resolve after reading every entry, independent of ZIP order.
        let mut copies = Vec::new();
        for (id, script) in catalog
            .scripts
            .iter()
            .enumerate()
            .filter(|(_, s)| s.lines().any(|l| l.starts_with("CopyFaceFrom:")))
        {
            let mut resolved = String::new();
            let mut faces = Vec::new();
            for line in script.lines() {
                if let Some(name) = line.strip_prefix("CopyFaceFrom:") {
                    let src = catalog
                        .get(name)
                        .ok_or_else(|| format!("missing source face {name}"))?;
                    let face = src
                        .split("\nALTERNATE")
                        .find(|face| {
                            face.lines().any(|l| {
                                l.strip_prefix("Name:")
                                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
                            })
                        })
                        .ok_or_else(|| format!("missing rules for face {name}"))?;
                    for l in face.lines().filter(|l| !l.starts_with("AlternateMode:")) {
                        resolved.push_str(l);
                        resolved.push('\n');
                    }
                    faces.push(name);
                } else {
                    if let Some(n) = line.strip_prefix("Name:") {
                        faces.push(n);
                    }
                    resolved.push_str(line);
                    resolved.push('\n');
                }
            }
            copies.push((id, faces.join(" // ").to_lowercase(), resolved));
        }
        for (id, name, script) in copies {
            catalog.names.entry(name).or_insert(id);
            catalog.scripts[id] = script;
        }
        // Forge also registers the accent-free spelling as an alias for each face.
        // Install these after the exact names so a printed spelling takes precedence.
        for names in [&mut catalog.names, &mut catalog.flavor_names] {
            let mut aliases: Vec<_> = names
                .iter()
                .filter(|(name, _)| !name.is_ascii())
                .map(|(name, &id)| (crate::ai_lists::normalize(name), id))
                .collect();
            aliases.sort_unstable();
            for (name, id) in aliases {
                names.entry(name).or_insert(id);
            }
        }
        if catalog.names.is_empty() {
            return Err("archive has no named cards".into());
        }
        Ok(catalog)
    }
    pub fn get(&self, name: &str) -> Option<&str> {
        let key = name.trim().to_lowercase();
        self.names
            .get(&key)
            .or_else(|| self.flavor_names.get(&key))
            .map(|&i| self.scripts[i].as_str())
    }
    pub fn contains_printed_name(&self, name: &str) -> bool {
        self.names.contains_key(&name.trim().to_lowercase())
    }
    pub fn sticker_sheets(
        &self,
    ) -> impl Iterator<Item = Result<crate::sticker::Sheet<'_>, String>> {
        self.scripts()
            .filter(|s| s.lines().any(|l| l == "Types:Stickers"))
            .map(crate::sticker::Sheet::parse)
    }
    pub fn scripts(&self) -> impl Iterator<Item = &str> {
        self.scripts.iter().map(String::as_str)
    }
    pub fn script_count(&self) -> usize {
        self.scripts.len()
    }
}
