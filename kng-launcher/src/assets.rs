use gpui::{AssetSource, Result, SharedString};
use std::borrow::Cow;

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(match path {
            "crest.png" => Some(Cow::Borrowed(include_bytes!("../assets/crest.png"))),
            "feature-cabin.jpg" => {
                Some(Cow::Borrowed(include_bytes!("../assets/feature-cabin.jpg")))
            }
            "feature-mountains.jpg" => Some(Cow::Borrowed(include_bytes!(
                "../assets/feature-mountains.jpg"
            ))),
            "feature-river.jpg" => {
                Some(Cow::Borrowed(include_bytes!("../assets/feature-river.jpg")))
            }
            "home-world.jpg" => Some(Cow::Borrowed(include_bytes!("../assets/home-world.jpg"))),
            "king-mark.svg" => Some(Cow::Borrowed(include_bytes!("../assets/king-mark.svg"))),
            "nav-home.svg" => Some(Cow::Borrowed(include_bytes!("../assets/nav-home.svg"))),
            "nav-mods.svg" => Some(Cow::Borrowed(include_bytes!("../assets/nav-mods.svg"))),
            "nav-settings.svg" => Some(Cow::Borrowed(include_bytes!("../assets/nav-settings.svg"))),
            _ => None,
        })
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(if path.is_empty() {
            vec![
                "crest.png".into(),
                "feature-cabin.jpg".into(),
                "feature-mountains.jpg".into(),
                "feature-river.jpg".into(),
                "home-world.jpg".into(),
                "king-mark.svg".into(),
                "nav-home.svg".into(),
                "nav-mods.svg".into(),
                "nav-settings.svg".into(),
            ]
        } else {
            Vec::new()
        })
    }
}
