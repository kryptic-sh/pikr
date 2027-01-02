//! Entry icons cached and registered in the renderer's image atlas.

use std::collections::{
    HashMap,
    HashSet,
};
use std::path::PathBuf;
use std::sync::Arc;

use crcbl_image::Rgba8Image;
use crcbl_ui::image::{
    AtlasImage,
    ImageAtlas,
};

use super::view::ICON_SIZE;
use crate::picker::icons::IconCache;

/// Icons registered in the renderer's image atlas, by file.
pub struct IconAtlas {
    cache: IconCache,
    /// The decoded image each file's registration was made from, so a file
    /// decoded afresh (changed on disk) is registered again.
    registered: HashMap<PathBuf, (Arc<Rgba8Image>, AtlasImage)>,
    /// Files drawn this frame, kept when the atlas has to make room.
    used: HashSet<PathBuf>,
    /// Device pixels per logical pixel, rounded up.
    pub scale: u32,
}

impl IconAtlas {
    /// Icons looked up in `themes` first; see [`IconCache::new`].
    pub fn new(themes: &[String]) -> Self {
        Self {
            cache: IconCache::new(themes),
            registered: HashMap::new(),
            used: HashSet::new(),
            scale: 1,
        }
    }

    /// Starts a frame's bookkeeping of which icons are on screen.
    pub fn begin_frame(&mut self) {
        self.used.clear();
    }

    /// Looks up and decodes these `Icon=` values ahead of the first frame,
    /// which then finds them cached. A theme's first lookup reads its
    /// directories, the slow part of drawing a row's icon.
    pub fn warm<'a>(&mut self, icons: impl IntoIterator<Item = Option<&'a str>>) {
        for icon in icons {
            self.decoded(icon);
        }
    }

    /// The file for an entry's `Icon=` value, and its image at this scale.
    fn decoded(&mut self, icon: Option<&str>) -> Option<(PathBuf, Arc<Rgba8Image>)> {
        let path = self.cache.resolve(icon, ICON_SIZE, self.scale)?;
        let image = self.cache.image(&path, ICON_SIZE * self.scale)?;
        Some((path, image))
    }

    /// The atlas image for an entry's `Icon=` value, registering it on first
    /// use. When the atlas is full, icons not drawn this frame make room.
    pub(super) fn get(&mut self, atlas: &mut ImageAtlas, icon: Option<&str>) -> Option<AtlasImage> {
        let (path, image) = self.decoded(icon)?;
        self.used.insert(path.clone());
        if let Some((drawn, registered)) = self.registered.get(&path)
            && Arc::ptr_eq(drawn, &image)
        {
            return Some(*registered);
        }
        if let Some((_, stale)) = self.registered.remove(&path) {
            atlas.unregister(stale.id);
        }
        let register =
            |atlas: &mut ImageAtlas| atlas.register(image.width(), image.height(), image.pixels());
        let registered = match register(atlas) {
            Ok(registered) => registered,
            Err(_) => {
                let used = &self.used;
                self.registered.retain(|path, (_, registered)| {
                    let keep = used.contains(path);
                    if !keep {
                        atlas.unregister(registered.id);
                    }
                    keep
                });
                register(atlas)
                    .inspect_err(|e| tracing::debug!("icon atlas full: {e}"))
                    .ok()?
            }
        };
        self.registered.insert(path, (image, registered));
        Some(registered)
    }
}
