use std::borrow::Cow;

use gpui::{AssetSource, Img, Result, SharedString, img, prelude::*, px};

const MARK_PATH: &str = "brand/soletrando.svg";
pub(crate) const MARK: &[u8] = include_bytes!("../assets/soletrando.svg");

pub(crate) fn mark(size: f32) -> Img {
    img(MARK_PATH).size(px(size)).flex_shrink_0()
}

pub(crate) struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path == MARK_PATH {
            return Ok(Some(Cow::Borrowed(MARK)));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut assets = gpui_kit::assets::Assets.list(path)?;
        if MARK_PATH.starts_with(path) {
            assets.push(MARK_PATH.into());
        }
        Ok(assets)
    }
}
