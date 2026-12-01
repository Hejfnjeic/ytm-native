//! Song orders the listener dragged into playlists YouTube Music can't reorder for them:
//! Liked Music, the library's songs, and other people's playlists. (Your own playlists save
//! a drag on YouTube Music itself.)
//!
//! Kept in `playlist-order.gz` in the data folder (`~/.local/share/ytm-native` on Linux,
//! `data` beside the portable exe on Windows): gzip-compressed lines of a playlist id, a
//! tab, and its songs' video ids separated by spaces.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const FILE: &str = "playlist-order.gz";

#[derive(Default)]
pub struct Orders {
    /// None: not saved anywhere (tests).
    path: Option<PathBuf>,
    lists: HashMap<String, Vec<String>>,
}

impl Orders {
    pub fn load(dir: &Path) -> Self {
        let path = dir.join(FILE);
        let lists = std::fs::read(&path).ok().and_then(|b| {
            let mut text = String::new();
            flate2::read::GzDecoder::new(&b[..]).read_to_string(&mut text).map_err(|e| log::warn!("playlist order: {e}")).ok()?;
            Some(parse(&text))
        });
        Self { path: Some(path), lists: lists.unwrap_or_default() }
    }

    /// `id` has an order of the listener's own.
    pub fn has(&self, id: &str) -> bool {
        self.lists.contains_key(id)
    }

    /// The listener's order for `id` over `current` (its songs as YouTube Music sent them):
    /// the indices of `current` in the order to show them. Songs not in the saved order
    /// (added since) go first when `new_first` (Liked Music lists new likes on top), else
    /// last, in the order they came. None when there's no order saved.
    pub fn arrange(&self, id: &str, current: &[&str], new_first: bool) -> Option<Vec<usize>> {
        let saved = self.lists.get(id)?;
        // A song in a playlist twice: each copy takes the next place it has in the order.
        let mut places: HashMap<&str, Vec<usize>> = HashMap::new();
        for (i, v) in saved.iter().enumerate().rev() {
            places.entry(v.as_str()).or_default().push(i);
        }
        let mut known: Vec<(usize, usize)> = Vec::new();
        let mut new = Vec::new();
        for (i, v) in current.iter().enumerate() {
            match places.get_mut(v).and_then(Vec::pop) {
                Some(p) => known.push((p, i)),
                None => new.push(i),
            }
        }
        known.sort_unstable();
        let known = known.into_iter().map(|(_, i)| i);
        Some(if new_first { new.into_iter().chain(known).collect() } else { known.chain(new).collect() })
    }

    /// The listener put `id`'s songs in this order.
    pub fn set(&mut self, id: &str, songs: Vec<String>) {
        self.lists.insert(id.to_owned(), songs);
        self.save();
    }

    /// Back to YouTube Music's order.
    pub fn forget(&mut self, id: &str) {
        if self.lists.remove(id).is_some() {
            self.save();
        }
    }

    /// Written to a new file that then takes the old one's place, so a power cut mid-write
    /// leaves the old orders, not half a file.
    fn save(&self) {
        let Some(path) = &self.path else { return };
        let mut ids: Vec<&String> = self.lists.keys().collect();
        ids.sort();
        let mut text = String::new();
        for id in ids {
            text.push_str(id);
            text.push('\t');
            text.push_str(&self.lists[id].join(" "));
            text.push('\n');
        }
        let write = || -> std::io::Result<()> {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let tmp = path.with_extension("gz.new");
            let mut gz = flate2::write::GzEncoder::new(std::fs::File::create(&tmp)?, flate2::Compression::best());
            gz.write_all(text.as_bytes())?;
            gz.finish()?.sync_all()?;
            std::fs::rename(&tmp, path)
        };
        if let Err(e) = write() {
            log::warn!("playlist order: can't save {}: {e}", path.display());
        }
    }
}

fn parse(text: &str) -> HashMap<String, Vec<String>> {
    text.lines()
        .filter_map(|l| {
            let (id, songs) = l.split_once('\t')?;
            Some((id.to_owned(), songs.split(' ').filter(|s| !s.is_empty()).map(str::to_owned).collect()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::Orders;

    fn orders(id: &str, songs: &[&str]) -> Orders {
        let mut o = Orders::default();
        o.set(id, songs.iter().map(|s| s.to_string()).collect());
        o
    }

    #[test]
    fn songs_come_in_the_saved_order() {
        let o = orders("PL1", &["c", "a", "b"]);
        assert_eq!(o.arrange("PL1", &["a", "b", "c"], false), Some(vec![2, 0, 1]));
        assert_eq!(o.arrange("PL2", &["a", "b"], false), None);
    }

    #[test]
    fn new_songs_go_first_or_last_and_gone_ones_are_skipped() {
        let o = orders("LM", &["b", "gone", "a"]);
        assert_eq!(o.arrange("LM", &["new", "a", "b"], true), Some(vec![0, 2, 1]));
        assert_eq!(o.arrange("LM", &["a", "new", "b"], false), Some(vec![2, 0, 1]));
    }

    #[test]
    fn a_song_listed_twice_keeps_both_places() {
        let o = orders("PL", &["a", "b", "a"]);
        assert_eq!(o.arrange("PL", &["b", "a", "a"], false), Some(vec![1, 0, 2]));
    }

    #[test]
    fn orders_are_saved_compressed_and_read_back() {
        let dir = std::env::temp_dir().join(format!("ytm-order-test-{}", std::process::id()));
        let mut o = Orders::load(&dir);
        o.set("LM", vec!["x1".into(), "y2".into()]);
        o.set("PLz", vec!["q".into()]);
        let raw = std::fs::read(dir.join(super::FILE)).unwrap();
        assert_eq!(&raw[..2], &[0x1f, 0x8b], "gzip");
        let back = Orders::load(&dir);
        assert_eq!(back.arrange("LM", &["y2", "x1"], false), Some(vec![1, 0]));
        assert!(back.has("PLz"));
        let mut back = back;
        back.forget("PLz");
        assert!(!Orders::load(&dir).has("PLz"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
