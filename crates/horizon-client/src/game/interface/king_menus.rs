//! What King Client's menus (`horizon_king_menus`) ask of the game: the HUD widgets' state,
//! switching them, and moving between the screens.

use super::*;
use horizon_hooks::screens::{Entry, OverlayScreen};
use horizon_king_menus::{MENU, MODS, MODS_ID, WARDROBE, data::MODS as LIST};

impl Game<'_> {
    fn king_widget(&mut self, id: &str) -> Option<&mut bool> {
        let hud = &mut self.settings.extras.pvp.hud;
        Some(match id {
            "fps" => &mut hud.fps,
            "cps" => &mut hud.cps,
            "keys" => &mut hud.keys,
            "coords" => &mut hud.coords,
            "armour" => &mut hud.armour,
            "effects" => &mut hud.effects,
            "held" => &mut hud.held,
            "ping" => &mut hud.ping,
            "server" => &mut hud.server,
            "combo" => &mut hud.combo,
            "reach" => &mut hud.reach,
            "speed" => &mut hud.speed,
            "clock" => &mut hud.clock,
            _ => return None,
        })
    }

    /// Whether a mod is on, read from the PvP settings.
    pub(in crate::game) fn king_on(&self, id: &str) -> bool {
        let pvp = &self.settings.extras.pvp;
        if id == "crosshair" {
            let c = &pvp.crosshair;
            c.shape != horizon_client_render::pvp::Shape::Cross
                || c.size != 7
                || c.gap != 0
                || c.thickness != 1
                || c.colour != horizon_client_render::pvp::Colour::Inverted
                || c.outline
                || c.dot
                || c.hover.is_some()
        } else if let Some(on) = hud_bool(&pvp.hud, id) {
            on
        } else {
            match id {
                "hitboxes" => pvp.hitboxes.eye_line || pvp.hitboxes.look_line,
                "hit" => pvp.hit.opacity > 0,
                "outline" => pvp.outline.opacity > 0 || pvp.outline.thickness > 1,
                "itemview" => {
                    pvp.tweaks.fire_lower > 0
                        || pvp.tweaks.shield_size != 100
                        || pvp.tweaks.totem_size != 100
                        || pvp.tweaks.numeric_enchants
                        || pvp.tweaks.glint.is_some()
                }
                "combat18" => {
                    pvp.combat.indicator
                        || pvp.combat.sounds
                        || pvp.tweaks.legacy_crouch_pose
                        || pvp.combat.rules
                }
                "chat" => {
                    pvp.chat.timestamps || pvp.chat.compact || pvp.chat.copy || pvp.chat.search
                }
                "worldview" => {
                    pvp.tweaks.clear_water
                        || pvp.tweaks.clear_lava
                        || pvp.tweaks.time.is_some()
                        || pvp.tweaks.weather.is_some()
                }
                "zoom" => true,
                _ => false,
            }
        }
    }

    /// The mods screen's cards, or `None` when another screen is asking.
    pub(in crate::game) fn king_entries(&mut self) -> Option<Vec<Entry>> {
        if self.screen != Screen::Overlay(MODS_ID) {
            return None;
        }
        Some(
            LIST.iter()
                .map(|m| Entry {
                    id: m.id.into(),
                    label: if self.king_on(m.id) { "on" } else { "off" }.into(),
                })
                .collect(),
        )
    }

    /// Acts on a King menu's button. False for anything else (an emote's id).
    pub(in crate::game) fn king_choose(&mut self, id: &str) -> bool {
        if let Some(widget) = id.strip_prefix("toggle:") {
            if widget == "crosshair" {
                use horizon_client_render::pvp::{Crosshair, Shape};
                let c = &mut self.settings.extras.pvp.crosshair;
                *c = if c.changed() {
                    Crosshair::default()
                } else {
                    Crosshair {
                        shape: Shape::T,
                        outline: true,
                        ..Crosshair::default()
                    }
                };
                self.settings.save(&Self::options_path());
            } else if let Some(on) = self.king_widget(widget) {
                *on = !*on;
                self.settings.save(&Self::options_path());
            }
            return true;
        }
        let next: &'static dyn OverlayScreen = match id {
            "open:mods" => &MODS,
            "open:menu" => &MENU,
            "open:wardrobe" => &WARDROBE,
            "open:hud_editor" => {
                self.close_overlay();
                self.open_hud_editor(false);
                return true;
            }
            _ => return false,
        };
        self.open_overlay_screen(next);
        true
    }
}

// The King Client's mod list: read and write the PvP settings that back each mod.
// The overlay crate sends actions here; the values/options come from the same structs so the
// list and the game cannot disagree.

use horizon_client_render::pvp::Corner;
use horizon_client_render::pvp::{Colour, Crosshair, Hud};

pub(in crate::game) enum KingAction {
    Set { id: String, row: usize, idx: usize },
    Toggle { id: String, row: usize },
    Enable { id: String, on: bool },
    Reset { id: String },
    Notify(String),
}

const CORNERS: [&str; 4] = ["Top left", "Top right", "Bottom left", "Bottom right"];
const OPACITIES: [&str; 5] = ["0%", "25%", "47%", "75%", "100%"];
const TEXTS: [&str; 5] = ["White", "Gold", "Red", "Green", "Aqua"];
const CROSS_SIZES: [&str; 5] = ["3", "5", "7", "9", "11"];
const HIT_STRENGTHS: [&str; 5] = ["0%", "15%", "30%", "50%", "75%"];
const OUTLINE_OPACITIES: [&str; 4] = ["20%", "40%", "70%", "100%"];
const HITBOX_THICKNESS: [&str; 2] = ["1.0", "2.5"];
const OUTLINE_THICKNESS: [&str; 3] = ["1", "2", "3"];

fn corner_index(c: Corner) -> usize {
    match c {
        Corner::TopLeft => 0,
        Corner::TopRight => 1,
        Corner::BottomLeft => 2,
        Corner::BottomRight => 3,
    }
}

fn corner_at(i: usize) -> Corner {
    match i % 4 {
        0 => Corner::TopLeft,
        1 => Corner::TopRight,
        2 => Corner::BottomLeft,
        _ => Corner::BottomRight,
    }
}

fn hud_bool(hud: &Hud, id: &str) -> Option<bool> {
    Some(match id {
        "cps" => hud.cps,
        "combo" => hud.combo,
        "reach" => hud.reach,
        "keys" => hud.keys,
        "armour" => hud.armour,
        "effects" => hud.effects,
        "held" => hud.held,
        "speed" => hud.speed,
        "fps" => hud.fps,
        "ping" => hud.ping,
        "server" => hud.server,
        "clock" => hud.clock,
        "coords" => hud.coords,
        _ => return None,
    })
}

fn hud_corner(hud: &Hud, id: &str) -> Option<Corner> {
    Some(match id {
        "cps" => hud.cps_corner,
        "combo" => hud.combo_corner,
        "reach" => hud.reach_corner,
        "keys" => hud.keys_corner,
        "armour" => hud.armour_corner,
        "effects" => hud.effects_corner,
        "held" => hud.held_corner,
        "speed" => hud.speed_corner,
        "fps" => hud.fps_corner,
        "ping" => hud.ping_corner,
        "server" => hud.server_corner,
        "clock" => hud.clock_corner,
        "coords" => hud.coords_corner,
        _ => return None,
    })
}

fn hud_set_bool(hud: &mut Hud, id: &str, on: bool) -> bool {
    match id {
        "cps" => hud.cps = on,
        "combo" => hud.combo = on,
        "reach" => hud.reach = on,
        "keys" => hud.keys = on,
        "armour" => hud.armour = on,
        "effects" => hud.effects = on,
        "held" => hud.held = on,
        "speed" => hud.speed = on,
        "fps" => hud.fps = on,
        "ping" => hud.ping = on,
        "server" => hud.server = on,
        "clock" => hud.clock = on,
        "coords" => hud.coords = on,
        _ => return false,
    }
    true
}

fn text_colour(t: &str) -> Colour {
    match t {
        "Gold" => Colour::Yellow,
        "Red" => Colour::Red,
        "Green" => Colour::Green,
        "Aqua" => Colour::Cyan,
        _ => Colour::White,
    }
}

fn text_name(c: Colour) -> &'static str {
    match c {
        Colour::Yellow => "Gold",
        Colour::Red => "Red",
        Colour::Green => "Green",
        Colour::Cyan => "Aqua",
        _ => "White",
    }
}

fn opacity_index(options: &[&str], v: u8) -> usize {
    let pct = (f32::from(v) / 100.0 * options.len() as f32).round() as usize;
    // options are evenly spaced percentages in the callers; fall back to nearest
    let mut best = 0;
    let mut bd = u8::MAX;
    for (i, o) in options.iter().enumerate() {
        let n: u8 = o.trim_end_matches('%').parse().unwrap_or(0);
        let d = n.abs_diff(v);
        if d < bd {
            bd = d;
            best = i;
        }
    }
    let _ = pct;
    best
}

pub(in crate::game) fn king_values(
    pvp: &horizon_client_render::pvp::Pvp,
    id: &str,
) -> Option<Vec<usize>> {
    match id {
        "crosshair" => {
            let c: &Crosshair = &pvp.crosshair;
            let shape = horizon_client_render::pvp::Shape::ALL
                .iter()
                .position(|s| *s == c.shape)
                .unwrap_or(0);
            let size = CROSS_SIZES
                .iter()
                .position(|o| o.parse::<u8>().ok() == Some(c.size))
                .unwrap_or(2);
            let gap = ["0", "1", "2", "3"]
                .iter()
                .position(|o| o.parse::<u8>().ok() == Some(c.gap))
                .unwrap_or(0);
            let thickness = ["1", "2", "3"]
                .iter()
                .position(|o| o.parse::<u8>().ok() == Some(c.thickness))
                .unwrap_or(0);
            let colour = ["inverted", "white", "yellow", "red", "green"]
                .iter()
                .position(|o| o == &c.colour.name())
                .unwrap_or(0);
            let hover = match c.hover {
                None => 0,
                Some(Colour::Red) => 1,
                Some(Colour::Yellow) => 2,
                Some(_) => 1,
            };
            Some(vec![
                shape,
                size,
                gap,
                thickness,
                colour,
                c.outline as usize,
                c.dot as usize,
                hover,
            ])
        }
        "hit" => Some(vec![
            ["red", "yellow", "white", "blue"]
                .iter()
                .position(|o| o == &pvp.hit.colour.name())
                .unwrap_or(0),
            opacity_index(&HIT_STRENGTHS, pvp.hit.opacity),
        ]),
        "hitboxes" => Some(vec![
            pvp.hitboxes.eye_line as usize,
            pvp.hitboxes.look_line as usize,
            HITBOX_THICKNESS
                .iter()
                .position(|o| {
                    (*o == "1.0" && pvp.hitboxes.thickness <= 17)
                        || (*o == "2.5" && pvp.hitboxes.thickness > 17)
                })
                .unwrap_or(1),
            ["white", "yellow", "red"]
                .iter()
                .position(|o| o == &pvp.hitboxes.colour.name())
                .unwrap_or(0),
        ]),
        "outline" => Some(vec![
            ["black", "white", "yellow"]
                .iter()
                .position(|o| o == &pvp.outline.colour.name())
                .unwrap_or(0),
            opacity_index(&OUTLINE_OPACITIES, pvp.outline.opacity),
            OUTLINE_THICKNESS
                .iter()
                .position(|o| o.parse::<u8>().ok() == Some(pvp.outline.thickness))
                .unwrap_or(0),
        ]),
        "itemview" => Some(vec![
            ["0", "25", "50"]
                .iter()
                .position(|o| o.parse::<u8>().ok() == Some(pvp.tweaks.fire_lower))
                .unwrap_or(0),
            ["50", "75", "100"]
                .iter()
                .position(|o| o.parse::<u8>().ok() == Some(pvp.tweaks.shield_size))
                .unwrap_or(2),
            ["50", "75", "100"]
                .iter()
                .position(|o| o.parse::<u8>().ok() == Some(pvp.tweaks.totem_size))
                .unwrap_or(2),
            pvp.tweaks.numeric_enchants as usize,
            match pvp.tweaks.glint {
                None => 0,
                Some(Colour::Yellow) => 1,
                Some(Colour::Red) => 2,
                Some(Colour::Cyan) => 3,
                Some(_) => 0,
            },
        ]),
        "combat18" => Some(vec![
            pvp.combat.indicator as usize,
            pvp.combat.sounds as usize,
            pvp.tweaks.legacy_crouch_pose as usize,
            pvp.combat.rules as usize,
        ]),
        "chat" => Some(vec![
            pvp.chat.timestamps as usize,
            pvp.chat.compact as usize,
            pvp.chat.copy as usize,
            pvp.chat.search as usize,
        ]),
        "worldview" => Some(vec![
            match pvp.tweaks.time {
                None => 0,
                Some(horizon_client_render::pvp::ViewTime::Morning) => 1,
                Some(horizon_client_render::pvp::ViewTime::Noon) => 1,
                Some(horizon_client_render::pvp::ViewTime::Sunset) => 2,
                Some(horizon_client_render::pvp::ViewTime::Midnight) => 3,
            },
            match pvp.tweaks.weather {
                None => 0,
                Some(horizon_client_render::pvp::ViewWeather::Clear) => 1,
                Some(horizon_client_render::pvp::ViewWeather::Rain) => 2,
                Some(_) => 0,
            },
            pvp.tweaks.clear_water as usize,
            pvp.tweaks.clear_lava as usize,
        ]),
        _ => hud_bool(&pvp.hud, id).map(|on| {
            let mut v = vec![
                corner_index(hud_corner(&pvp.hud, id).unwrap_or(Corner::TopLeft)),
                pvp.hud.background as usize,
                opacity_index(&OPACITIES, pvp.hud.opacity),
                TEXTS
                    .iter()
                    .position(|t| *t == text_name(pvp.hud.text))
                    .unwrap_or(0),
                pvp.hud.shadow as usize,
            ];
            if id == "armour" {
                v.push(pvp.hud.armour_percent as usize);
                v.push((pvp.hud.armour_gap / 2) as usize);
            }
            let _ = on;
            v
        }),
    }
}

pub(in crate::game) fn king_options(id: &str, row: usize) -> Option<Vec<String>> {
    let some =
        |v: &[&str]| -> Option<Vec<String>> { Some(v.iter().map(|s| (*s).to_string()).collect()) };
    let hud = LIST.iter().find(|m| m.id == id)?.hud;
    match (id, row) {
        ("crosshair", 0) => {
            return Some(
                ["Cross", "T", "X", "Circle", "Square", "Dot"]
                    .iter()
                    .map(|s| s.to_string())
                    .collect(),
            );
        }
        ("crosshair", 1) => return some(&CROSS_SIZES),
        ("crosshair", 2) => return some(&["0", "1", "2", "3"]),
        ("crosshair", 3) => return some(&["1", "2", "3"]),
        ("crosshair", 4) => return some(&["Inverted", "White", "Gold", "Red", "Green"]),
        ("crosshair", 7) => return some(&["Off", "Red", "Gold"]),
        ("hit", 0) => return some(&["Red", "Gold", "White", "Blue"]),
        ("hit", 1) => return some(&HIT_STRENGTHS),
        ("hitboxes", 2) => return some(&HITBOX_THICKNESS[..]),
        ("hitboxes", 3) => return some(&["White", "Gold", "Red"]),
        ("outline", 0) => return some(&["Black", "White", "Gold"]),
        ("outline", 1) => return some(&OUTLINE_OPACITIES),
        ("outline", 2) => return some(&OUTLINE_THICKNESS),
        ("itemview", 0) => return some(&["0%", "25%", "50%"]),
        ("itemview", 1) => return some(&["50%", "75%", "100%"]),
        ("itemview", 2) => return some(&["50%", "75%", "100%"]),
        ("itemview", 4) => return some(&["Off", "Gold", "Red", "Aqua"]),
        ("worldview", 0) => return some(&["World's", "Day", "Sunset", "Night"]),
        ("worldview", 1) => return some(&["World's", "Clear", "Rain"]),
        (_, 0) if hud => return some(&CORNERS),
        (_, 2) if hud => return some(&OPACITIES),
        (_, 3) if hud => return some(&TEXTS),
        _ => {}
    }
    None
}

pub(in crate::game) fn king_apply(
    pvp: &mut horizon_client_render::pvp::Pvp,
    id: &str,
    row: usize,
    idx: usize,
) {
    let idx = idx;
    match id {
        "crosshair" => {
            let c: &mut Crosshair = &mut pvp.crosshair;
            match row {
                0 => c.shape = horizon_client_render::pvp::Shape::ALL[idx % 6],
                1 => c.size = CROSS_SIZES[idx % 5].parse().unwrap_or(7),
                2 => c.gap = ["0", "1", "2", "3"][idx % 4].parse().unwrap_or(0),
                3 => c.thickness = ["1", "2", "3"][idx % 3].parse().unwrap_or(1),
                4 => {
                    c.colour = match idx % 5 {
                        0 => Colour::Inverted,
                        1 => Colour::White,
                        2 => Colour::Yellow,
                        3 => Colour::Red,
                        _ => Colour::Green,
                    }
                }
                5 => c.outline = idx % 2 == 1,
                6 => c.dot = idx % 2 == 1,
                _ => {
                    c.hover = match idx % 3 {
                        0 => None,
                        1 => Some(Colour::Red),
                        _ => Some(Colour::Yellow),
                    }
                }
            }
        }
        "hit" => match row {
            0 => {
                pvp.hit.colour = match idx % 4 {
                    0 => Colour::Red,
                    1 => Colour::Yellow,
                    2 => Colour::White,
                    _ => Colour::Blue,
                }
            }
            _ => {
                pvp.hit.opacity = HIT_STRENGTHS[idx % 5]
                    .trim_end_matches('%')
                    .parse()
                    .unwrap_or(30)
            }
        },
        "hitboxes" => match row {
            0 => pvp.hitboxes.eye_line = idx % 2 == 1,
            1 => pvp.hitboxes.look_line = idx % 2 == 1,
            2 => pvp.hitboxes.thickness = if idx % 2 == 0 { 10 } else { 25 },
            _ => {
                pvp.hitboxes.colour = match idx % 3 {
                    0 => Colour::White,
                    1 => Colour::Yellow,
                    _ => Colour::Red,
                }
            }
        },
        "outline" => match row {
            0 => {
                pvp.outline.colour = match idx % 3 {
                    0 => Colour::Black,
                    1 => Colour::White,
                    _ => Colour::Yellow,
                }
            }
            1 => {
                pvp.outline.opacity = OUTLINE_OPACITIES[idx % 4]
                    .trim_end_matches('%')
                    .parse()
                    .unwrap_or(40)
            }
            _ => pvp.outline.thickness = OUTLINE_THICKNESS[idx % 3].parse().unwrap_or(1),
        },
        "itemview" => match row {
            0 => pvp.tweaks.fire_lower = ["0", "25", "50"][idx % 3].parse().unwrap_or(0),
            1 => pvp.tweaks.shield_size = ["50", "75", "100"][idx % 3].parse().unwrap_or(100),
            2 => pvp.tweaks.totem_size = ["50", "75", "100"][idx % 3].parse().unwrap_or(100),
            3 => pvp.tweaks.numeric_enchants = idx % 2 == 1,
            _ => {
                pvp.tweaks.glint = match idx % 4 {
                    0 => None,
                    1 => Some(Colour::Yellow),
                    2 => Some(Colour::Red),
                    _ => Some(Colour::Cyan),
                }
            }
        },
        "combat18" => match row {
            0 => pvp.combat.indicator = idx % 2 == 1,
            1 => pvp.combat.sounds = idx % 2 == 1,
            2 => pvp.tweaks.legacy_crouch_pose = idx % 2 == 1,
            _ => pvp.combat.rules = idx % 2 == 1,
        },
        "chat" => match row {
            0 => pvp.chat.timestamps = idx % 2 == 1,
            1 => pvp.chat.compact = idx % 2 == 1,
            2 => pvp.chat.copy = idx % 2 == 1,
            _ => pvp.chat.search = idx % 2 == 1,
        },
        "worldview" => match row {
            0 => {
                pvp.tweaks.time = match idx % 4 {
                    0 => None,
                    1 => Some(horizon_client_render::pvp::ViewTime::Noon),
                    2 => Some(horizon_client_render::pvp::ViewTime::Sunset),
                    _ => Some(horizon_client_render::pvp::ViewTime::Midnight),
                }
            }
            1 => {
                pvp.tweaks.weather = match idx % 3 {
                    0 => None,
                    1 => Some(horizon_client_render::pvp::ViewWeather::Clear),
                    _ => Some(horizon_client_render::pvp::ViewWeather::Rain),
                }
            }
            2 => pvp.tweaks.clear_water = idx % 2 == 1,
            _ => pvp.tweaks.clear_lava = idx % 2 == 1,
        },
        _ => {
            // HUD widget
            let is_armour = id == "armour";
            match row {
                0 => {
                    if let Some(c) = hud_corner(&mut pvp.hud, id) {
                        let _ = c;
                    }
                    set_corner(&mut pvp.hud, id, corner_at(idx));
                }
                1 => pvp.hud.background = idx % 2 == 1,
                2 => {
                    pvp.hud.opacity = OPACITIES[idx % 5]
                        .trim_end_matches('%')
                        .parse()
                        .unwrap_or(0)
                }
                3 => pvp.hud.text = text_colour(TEXTS[idx % 5]),
                4 => pvp.hud.shadow = idx % 2 == 1,
                5 if is_armour => pvp.hud.armour_percent = idx % 2 == 1,
                6 if is_armour => pvp.hud.armour_gap = (idx % 5) as u8 * 2,
                _ => {}
            }
        }
    }
    let _ = idx;
}

fn set_corner(hud: &mut Hud, id: &str, c: Corner) {
    match id {
        "cps" => hud.cps_corner = c,
        "combo" => hud.combo_corner = c,
        "reach" => hud.reach_corner = c,
        "keys" => hud.keys_corner = c,
        "armour" => hud.armour_corner = c,
        "effects" => hud.effects_corner = c,
        "held" => hud.held_corner = c,
        "speed" => hud.speed_corner = c,
        "fps" => hud.fps_corner = c,
        "ping" => hud.ping_corner = c,
        "server" => hud.server_corner = c,
        "clock" => hud.clock_corner = c,
        "coords" => hud.coords_corner = c,
        _ => {}
    }
}

pub(in crate::game) fn king_toggle(
    pvp: &mut horizon_client_render::pvp::Pvp,
    id: &str,
    row: usize,
) {
    let values = king_values(pvp, id).unwrap_or_default();
    let cur = values.get(row).copied().unwrap_or(0);
    king_apply(pvp, id, row, 1 - cur);
}

pub(in crate::game) fn king_set_enabled(
    pvp: &mut horizon_client_render::pvp::Pvp,
    id: &str,
    on: bool,
) {
    if hud_bool(&pvp.hud, id).is_some() {
        hud_set_bool(&mut pvp.hud, id, on);
        return;
    }
    match id {
        "hitboxes" => {
            pvp.hitboxes.eye_line = on;
            pvp.hitboxes.look_line = on;
        }
        "hit" => {
            pvp.hit.colour = if on { Colour::Red } else { Colour::Red };
            pvp.hit.opacity = if on { 30 } else { 0 };
        }
        "outline" => {
            pvp.outline.colour = if on { Colour::Black } else { Colour::Black };
            pvp.outline.opacity = if on { 40 } else { 0 };
        }
        "combat18" => {
            pvp.combat.indicator = on;
            pvp.combat.sounds = on;
            pvp.tweaks.legacy_crouch_pose = on;
            pvp.combat.rules = on;
        }
        "chat" => {
            pvp.chat.timestamps = on;
            pvp.chat.compact = on;
            pvp.chat.copy = on;
            pvp.chat.search = on;
        }
        "worldview" => {
            pvp.tweaks.clear_water = on;
            pvp.tweaks.clear_lava = on;
        }
        _ => {}
    }
}

pub(in crate::game) fn king_reset(pvp: &mut horizon_client_render::pvp::Pvp, id: &str) {
    if hud_bool(&pvp.hud, id).is_some() {
        let corner = hud_corner(&pvp.hud, id).unwrap_or(Corner::TopLeft);
        let _ = corner;
        pvp.hud.background = true;
        pvp.hud.opacity = 47;
        pvp.hud.text = Colour::White;
        pvp.hud.shadow = true;
        if id == "armour" {
            pvp.hud.armour_percent = false;
            pvp.hud.armour_gap = 2;
        }
        return;
    }
    match id {
        "crosshair" => {
            let c = &mut pvp.crosshair;
            c.shape = horizon_client_render::pvp::Shape::Cross;
            c.size = 7;
            c.gap = 0;
            c.thickness = 1;
            c.colour = Colour::Inverted;
            c.outline = false;
            c.dot = false;
            c.hover = None;
        }
        "hitboxes" => {
            pvp.hitboxes.eye_line = true;
            pvp.hitboxes.look_line = true;
            pvp.hitboxes.thickness = 25;
            pvp.hitboxes.colour = Colour::White;
        }
        "hit" => {
            pvp.hit.colour = Colour::Red;
            pvp.hit.opacity = 30;
        }
        "outline" => {
            pvp.outline.colour = Colour::Black;
            pvp.outline.opacity = 40;
            pvp.outline.thickness = 1;
        }
        "itemview" => {
            pvp.tweaks.fire_lower = 0;
            pvp.tweaks.shield_size = 100;
            pvp.tweaks.totem_size = 100;
            pvp.tweaks.numeric_enchants = false;
            pvp.tweaks.glint = None;
        }
        "combat18" => {
            pvp.combat.indicator = false;
            pvp.combat.sounds = false;
            pvp.tweaks.legacy_crouch_pose = false;
            pvp.combat.rules = false;
        }
        "chat" => {
            pvp.chat.timestamps = false;
            pvp.chat.compact = false;
            pvp.chat.copy = false;
            pvp.chat.search = false;
        }
        "worldview" => {
            pvp.tweaks.clear_water = false;
            pvp.tweaks.clear_lava = false;
        }
        _ => {}
    }
}

pub(in crate::game) fn king_edit_hud(id: &str) -> bool {
    LIST.iter().find(|m| m.id == id).is_some_and(|m| m.hud)
}

impl Game<'_> {
    pub(in crate::game) fn king_apply_action(&mut self, a: KingAction) {
        let pvp = &mut self.settings.extras.pvp;
        match a {
            KingAction::Set { id, row, idx } => king_apply(pvp, &id, row, idx),
            KingAction::Toggle { id, row } => king_toggle(pvp, &id, row),
            KingAction::Enable { id, on } => king_set_enabled(pvp, &id, on),
            KingAction::Reset { id } => king_reset(pvp, &id),
            KingAction::Notify(msg) => {
                let _ = msg;
            }
        }
        self.settings.save(&Self::options_path());
    }
}
