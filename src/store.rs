//! Files on disk: the database, the imported images, their thumbnails and the trash.

use crate::model::{self, Id, Image, Vault};
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageReader, imageops::FilterType};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

pub const FORMATS: [&str; 7] = ["jpg", "jpeg", "png", "bmp", "webp", "gif", "jfif"];
pub const THUMB: (u32, u32) = (480, 300);

pub struct Store {
    pub root: PathBuf,
    library: PathBuf,
    thumbs: PathBuf,
    trash: PathBuf,
    db: PathBuf,
}

#[derive(Debug, PartialEq)]
pub enum ImportError {
    Duplicate,
    Failed(String),
}

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

pub fn is_image(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| FORMATS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Every image below a directory, in name order.
pub fn images_in(dir: &Path) -> Vec<PathBuf> {
    let (mut out, mut todo) = (vec![], vec![dir.to_path_buf()]);
    while let Some(d) = todo.pop() {
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            // file_type does not follow links, so a link back up cannot loop forever
            match e.file_type() {
                Ok(t) if t.is_dir() => todo.push(e.path()),
                Ok(_) if is_image(&e.path()) => out.push(e.path()),
                _ => {}
            }
        }
    }
    out.sort();
    out
}

/// FNV-1a. Not for security, only to notice the same file twice.
pub fn fingerprint(bytes: &[u8]) -> String {
    let h = bytes.iter().fold(0xcbf29ce484222325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x100000001b3));
    format!("{h:016x}{:x}", bytes.len())
}

/// Decodes with the camera's rotation applied.
fn decode(bytes: &[u8]) -> Result<(DynamicImage, bool), String> {
    let mut dec = ImageReader::new(io::Cursor::new(bytes)).with_guessed_format().map_err(text)?.into_decoder().map_err(text)?;
    let turn = dec.orientation().unwrap_or(Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(dec).map_err(text)?;
    img.apply_orientation(turn);
    Ok((img, turn != Orientation::NoTransforms))
}

pub fn load(file: &Path) -> Result<DynamicImage, String> {
    Ok(decode(&fs::read(file).map_err(text)?)?.0)
}

impl Store {
    pub fn open(root: PathBuf) -> io::Result<Store> {
        let s = Store {
            library: root.join("library"),
            thumbs: root.join("thumbs"),
            trash: root.join("trash"),
            db: root.join("vault.json"),
            root,
        };
        for d in [&s.library, &s.thumbs, &s.trash] {
            fs::create_dir_all(d)?;
        }
        Ok(s)
    }

    /// The version 1 folder is reused as is, so an existing library shows up on first launch.
    pub fn default_root() -> PathBuf {
        if let Some(p) = std::env::var_os("VAULT_DIR") {
            return p.into();
        }
        dirs::config_dir().unwrap_or_else(|| ".".into()).join("wallpaper-vault")
    }

    /// Loads the database, plus a message if something had to be worked around.
    pub fn load_vault(&self) -> (Vault, Option<String>) {
        let v1 = self.root.join("db.json");
        let (file, old) = if self.db.exists() { (&self.db, false) } else { (&v1, true) };
        let json = match fs::read_to_string(file) {
            Ok(j) => j,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return (Vault::default(), None),
            Err(e) => return (Vault::default(), Some(format!("Could not read {}: {e}", file.display()))),
        };
        let got = if old { model::from_v1(&json) } else { serde_json::from_str(&json) };
        got.map(|v| (v, None)).unwrap_or_else(|e| {
            // Keep the unreadable file. The next save would otherwise overwrite it.
            let keep = file.with_extension(format!("broken-{}.json", model::now()));
            let _ = fs::copy(file, &keep);
            (Vault::default(), Some(format!("The library list was unreadable ({e}). A copy is in {}.", keep.display())))
        })
    }

    /// Written next to the old file and swapped in, so a crash never leaves half a database.
    pub fn save(&self, v: &Vault) -> io::Result<()> {
        let tmp = self.root.join("vault.json.tmp");
        let mut f = fs::File::create(&tmp)?;
        f.write_all(&serde_json::to_vec(v)?)?;
        f.sync_all()?;
        fs::rename(tmp, &self.db)
    }

    pub fn thumb(&self, id: &str) -> PathBuf {
        self.thumbs.join(format!("{id}.jpg"))
    }

    /// Copies an image into the library. Formats Windows cannot use as a wallpaper become PNG.
    pub fn import(&self, src: &Path, known: impl Fn(&str) -> bool) -> Result<Image, ImportError> {
        let fail = |e: String| ImportError::Failed(e);
        let bytes = fs::read(src).map_err(|e| fail(text(e)))?;
        let hash = fingerprint(&bytes);
        if known(&hash) {
            return Err(ImportError::Duplicate);
        }
        let (img, turned) = decode(&bytes).map_err(fail)?;
        let ext = src.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        let ext = if ext == "jfif" { "jpg".into() } else { ext };
        let id = model::new_id();
        let name = src.file_stem().map_or_else(|| id.clone(), |s| s.to_string_lossy().into_owned());
        if turned || !matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "bmp") {
            return self.add(id, &img, name, hash).map_err(fail);
        }
        let file = self.library.join(format!("{id}.{ext}"));
        fs::write(&file, &bytes).map_err(|e| {
            let _ = fs::remove_file(&file);
            fail(text(e))
        })?;
        Ok(self.describe(id, file, name, hash, &img))
    }

    /// Stores a picture made by the app itself.
    pub fn add_made(&self, img: &DynamicImage, name: String) -> Result<Image, String> {
        self.add(model::new_id(), img, name, String::new())
    }

    fn add(&self, id: Id, img: &DynamicImage, name: String, hash: String) -> Result<Image, String> {
        let file = self.library.join(format!("{id}.png"));
        img.save(&file).map_err(|e| {
            let _ = fs::remove_file(&file);
            text(e)
        })?;
        Ok(self.describe(id, file, name, hash, img))
    }

    fn describe(&self, id: Id, file: PathBuf, name: String, hash: String, img: &DynamicImage) -> Image {
        let _ = self.write_thumb(&id, img); // rebuilt on demand if this fails
        let bytes = fs::metadata(&file).map_or(0, |m| m.len());
        Image { id, file, name, w: img.width(), h: img.height(), bytes, added: model::now(), fav: false, hash }
    }

    fn write_thumb(&self, id: &str, img: &DynamicImage) -> Result<DynamicImage, String> {
        // Halve cheaply first: a direct high quality resize of an 8K image takes seconds.
        let big = img.width() > THUMB.0 * 4 && img.height() > THUMB.1 * 4;
        let pre;
        let img = if big {
            let k = (THUMB.0 as f32 / img.width() as f32).max(THUMB.1 as f32 / img.height() as f32) * 2.0;
            pre = img.thumbnail_exact((img.width() as f32 * k) as u32, (img.height() as f32 * k) as u32);
            &pre
        } else {
            img
        };
        let t = DynamicImage::ImageRgb8(img.resize_to_fill(THUMB.0, THUMB.1, FilterType::Triangle).to_rgb8());
        // Written aside and moved into place, so a shutdown halfway never leaves half a picture.
        let tmp = self.thumbs.join(format!("{id}.tmp"));
        let mut out = vec![];
        t.write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88)).map_err(text)?;
        fs::write(&tmp, out).and_then(|_| fs::rename(tmp, self.thumb(id))).map_err(text)?;
        Ok(t)
    }

    /// The thumbnail, rebuilt from the original if it is missing or damaged.
    pub fn load_thumb(&self, id: &str, file: &Path) -> Result<DynamicImage, String> {
        // A cut-off JPEG still decodes, with the rest grey. Whole ones end with this marker.
        let whole = fs::read(self.thumb(id)).ok().filter(|b| b.ends_with(&[0xff, 0xd9]));
        whole.and_then(|b| decode(&b).ok()).map_or_else(|| self.write_thumb(id, &load(file)?), |(i, _)| Ok(i))
    }

    /// Size, date and fingerprint for images that came from version 1.
    pub fn inspect(&self, img: &mut Image) {
        let Ok(bytes) = fs::read(&img.file) else { return };
        img.bytes = bytes.len() as u64;
        img.hash = fingerprint(&bytes);
        if let Ok(r) = ImageReader::new(io::Cursor::new(&bytes)).with_guessed_format() {
            (img.w, img.h) = r.into_dimensions().unwrap_or((0, 0));
        }
        if img.added == 0 {
            let t = fs::metadata(&img.file).and_then(|m| m.modified()).ok();
            img.added = t.and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        }
    }

    fn trashed(&self, img: &Image) -> PathBuf {
        self.trash.join(img.file.file_name().unwrap_or_default())
    }
    pub fn discard(&self, img: &Image) {
        let _ = fs::rename(&img.file, self.trashed(img));
    }
    pub fn recover(&self, img: &Image) {
        let _ = fs::rename(self.trashed(img), &img.file);
    }
    pub fn empty_trash(&self) {
        for e in fs::read_dir(&self.trash).into_iter().flatten().flatten() {
            if let Some(id) = e.path().file_stem().and_then(|s| s.to_str()) {
                let _ = fs::remove_file(self.thumb(id));
            }
            let _ = fs::remove_file(e.path());
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn temp(tag: &str) -> Store {
        let d = std::env::temp_dir().join(format!("vault-test-{tag}-{}-{}", std::process::id(), model::new_id()));
        Store::open(d).unwrap()
    }
    pub fn picture(dir: &Path, name: &str, w: u32, h: u32) -> PathBuf {
        let p = dir.join(name);
        image::RgbImage::from_fn(w, h, |x, y| image::Rgb([x as u8, y as u8, w as u8])).save(&p).unwrap();
        p
    }

    #[test]
    fn import_copies_measures_and_spots_duplicates() {
        let s = temp("import");
        let p = picture(&s.root, "Blue Hill.PNG", 320, 200);
        let i = s.import(&p, |_| false).unwrap();
        assert_eq!((i.name.as_str(), i.w, i.h), ("Blue Hill", 320, 200));
        assert!(i.file.exists() && s.thumb(&i.id).exists() && p.exists());
        assert_eq!(s.import(&p, |h| h == i.hash), Err(ImportError::Duplicate));

        let w = picture(&s.root, "anim.webp", 64, 64);
        assert_eq!(s.import(&w, |_| false).unwrap().file.extension().unwrap(), "png");

        let bad = s.root.join("bad.jpg");
        fs::write(&bad, b"not an image").unwrap();
        assert!(matches!(s.import(&bad, |_| false), Err(ImportError::Failed(_))));
        fs::remove_dir_all(&s.root).unwrap();
    }

    #[test]
    fn missing_thumbnail_is_rebuilt() {
        let s = temp("thumb");
        let i = s.import(&picture(&s.root, "a.png", 3000, 2000), |_| false).unwrap();
        fs::remove_file(s.thumb(&i.id)).unwrap();
        let t = s.load_thumb(&i.id, &i.file).unwrap();
        assert_eq!((t.width(), t.height()), THUMB);
        assert!(s.thumb(&i.id).exists());
        // Half a file, as left behind by a crash.
        let all = fs::read(s.thumb(&i.id)).unwrap();
        fs::write(s.thumb(&i.id), &all[..all.len() / 2]).unwrap();
        s.load_thumb(&i.id, &i.file).unwrap();
        assert_eq!(fs::read(s.thumb(&i.id)).unwrap(), all);
        fs::remove_dir_all(&s.root).unwrap();
    }

    #[test]
    fn trash_can_be_undone_until_emptied() {
        let s = temp("trash");
        let i = s.import(&picture(&s.root, "a.png", 40, 40), |_| false).unwrap();
        s.discard(&i);
        assert!(!i.file.exists());
        s.recover(&i);
        assert!(i.file.exists());
        s.discard(&i);
        s.empty_trash();
        s.recover(&i);
        assert!(!i.file.exists() && !s.thumb(&i.id).exists());
        fs::remove_dir_all(&s.root).unwrap();
    }

    #[test]
    fn database_round_trip_migration_and_damage() {
        let s = temp("db");
        assert_eq!(s.load_vault(), (Vault::default(), None));
        fs::write(s.root.join("db.json"), r#"{"folders":[{"id":"f","name":"old","items":[]}]}"#).unwrap();
        let (v, warn) = s.load_vault();
        assert!(warn.is_none() && v.folders[0].name == "old");
        s.save(&v).unwrap();
        fs::remove_file(s.root.join("db.json")).unwrap();
        assert_eq!(s.load_vault().0, v);
        fs::write(&s.db, "{oops").unwrap();
        assert!(s.load_vault().1.is_some());
        let kept = fs::read_dir(&s.root).unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains("broken"));
        assert!(kept, "the damaged file must be kept");
        fs::remove_dir_all(&s.root).unwrap();
    }
}
