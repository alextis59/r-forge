//! Resolve a preferred printed-card language using the shared, read-only side of the image cache.
use super::image_cache::ImageCache;
use std::path::PathBuf;

pub struct ImageLanguages(ImageCache);
impl ImageLanguages {
    pub fn new(directory: impl Into<PathBuf>) -> Self {
        Self(ImageCache::new(directory))
    }
    pub fn available(&mut self, set: Option<&str>, collector: &str, lang: &str) -> bool {
        self.0.available(set, collector, lang)
    }
    pub fn resolve<'a>(
        &mut self,
        preferred: Option<&'a str>,
        set: &str,
        collector: &str,
        default: &'a str,
    ) -> &'a str {
        preferred
            .filter(|lang| {
                !lang.is_empty()
                    && !lang.eq_ignore_ascii_case("en")
                    && !lang.eq_ignore_ascii_case(default)
                    && self.available(Some(set), collector, lang)
            })
            .unwrap_or(default)
    }
}
