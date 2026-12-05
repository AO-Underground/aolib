//! char.ini parser (`spec/assets/README.md`).
//!
//! char.ini is INI-shaped, but `#` is never a comment (it delimits legacy
//! emote fields), so the base parse keeps `#` out of the comment set and a
//! tuning pass folds the flat sections into a typed result. Two emote
//! encodings normalize to one list: `[emote <name>]` blocks (preferred),
//! else the legacy `[emotions]`/`[soundn]`/`[soundt]` banks.

use std::collections::BTreeMap;
use std::fmt::Display;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::generated::enums::{DeskModifier, EmoteModifier};
use crate::ticks::{ms_to_ticks, ticks_to_ms};

/// A parsed char.ini.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CharIni {
    /// The `[options]` block, typed where the spec models it.
    pub options: CharIniOptions,
    /// Emotes in button order, normalized from blocks or the legacy banks.
    pub emotes: Vec<CharEmote>,
    /// Every raw section, names lowercased, values verbatim.
    pub sections: BTreeMap<String, BTreeMap<String, String>>,
}

/// The `[options]` block. `model` (a `.pmx`) marks the character as 3D.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CharIniOptions {
    /// Character name (required, non-empty).
    pub name: String,
    /// Chatbox name; empty means the character's default showname.
    pub showname: String,
    /// Court position (default `wit`).
    pub side: String,
    /// Blip (typing sound) set (default `male`; falls back to `gender`).
    pub blips: String,
    /// Chat/blip category; `None` when the key is absent.
    pub chat: Option<String>,
    /// Emote/preanim category; `None` when the key is absent.
    pub category: Option<String>,
    /// PMX model file for a 3D character; empty for 2D.
    pub model: String,
    /// Sprite scaling filter (`auto`, `smooth`, or `pixel`).
    pub scaling: String,
    /// Stretch sprites to fill the viewport.
    pub stretch: bool,
    /// Sound played for a realization; `None` when absent or empty.
    pub realization: Option<String>,
    /// Folder for shout bubbles/sounds; `None` when absent or empty.
    pub shouts: Option<String>,
    /// Every raw `[options]` key, including the typed ones.
    pub extra: BTreeMap<String, String>,
}

/// One normalized emote (the same shape covers 2D and 3D).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CharEmote {
    /// Stable identity: block name, or the stringified id for legacy.
    pub key: String,
    /// Display label on the emote button.
    pub name: String,
    /// Animation reference (a stem for legacy, a filename in blocks).
    pub anim: String,
    /// Pre-animation, or `None` for none / legacy `-`.
    pub preanim: Option<String>,
    /// Exit animation (blocks only).
    pub postanim: Option<String>,
    /// Camera-motion file (blocks only).
    pub camera: Option<String>,
    /// Emote modifier.
    pub modifier: EmoteModifier,
    /// Desk modifier.
    pub deskmod: DeskModifier,
    /// Sound effect, or `None`.
    pub sound: Option<String>,
    /// Sound delay in milliseconds.
    pub sounddelayms: i64,
    /// Sound delay in 40 ms ticks.
    pub sounddelayticks: i64,
    /// Loop the emote's sound.
    pub soundlooping: bool,
    /// Cap on the preanimation length in milliseconds, or `None`.
    pub preanimdurationms: Option<i64>,
}

/// Parses char.ini text into options, emotes, and the raw section map.
///
/// Requires an `[options]` section with a non-empty `name` and at least one
/// emote; errors otherwise.
pub fn parse_char_ini(text: &str) -> Result<CharIni, Error> {
    let (sections, block_order) = parse_ini(&strip_comments(text));

    let options_section = sections
        .get("options")
        .ok_or_else(|| Error::new("char.ini: missing required [options] section"))?;
    if options_section
        .get("name")
        .map_or(true, |name| name.is_empty())
    {
        return Err(Error::new(
            "char.ini: [options] is missing the required `name` key",
        ));
    }

    let get = |key: &str| options_section.get(key).cloned();
    let options = CharIniOptions {
        name: get("name").unwrap_or_default(),
        showname: get("showname").unwrap_or_default(),
        side: get("side").unwrap_or_else(|| "wit".to_string()),
        blips: get("blips")
            .or_else(|| get("gender"))
            .unwrap_or_else(|| "male".to_string()),
        chat: get("chat"),
        category: get("category"),
        model: get("model").unwrap_or_default(),
        scaling: match get("scaling").as_deref() {
            Some("smooth") => "smooth".to_string(),
            Some("pixel") | Some("fast") => "pixel".to_string(),
            _ => "auto".to_string(),
        },
        stretch: get("stretch").is_some_and(|value| value.starts_with("true")),
        realization: get("realization").filter(|value| !value.is_empty()),
        shouts: get("shouts").filter(|value| !value.is_empty()),
        extra: options_section.clone(),
    };

    let emotion_section = sections.get("emotions").cloned().unwrap_or_default();
    let count = to_int(emotion_section.get("number").map(String::as_str), 0);
    let emotes = if block_order.is_empty() {
        read_legacy_emotes(&emotion_section, &sections, count)?
    } else {
        read_block_emotes(&sections, &block_order)?
    };
    if emotes.is_empty() {
        return Err(Error::new(
            "char.ini: no emotes; at least one [emote <name>] block or [emotions] row is required",
        ));
    }

    Ok(CharIni {
        options,
        emotes,
        sections,
    })
}

fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        out.push_str(strip_comment_line(line));
        out.push('\n');
    }
    out
}

fn strip_comment_line(line: &str) -> &str {
    let bytes = line.as_bytes();
    for i in 0..bytes.len() {
        let marker =
            bytes[i] == b';' || (bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/');
        if marker && (i == 0 || bytes[i - 1] == b' ' || bytes[i - 1] == b'\t') {
            return &line[..i];
        }
    }
    line
}

fn parse_ini(text: &str) -> (BTreeMap<String, BTreeMap<String, String>>, Vec<String>) {
    let mut sections: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut block_order = Vec::new();
    let mut current: Option<String> = None;

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let original = line[1..line.len() - 1].trim();
            let section = original.to_lowercase();
            current = Some(section.clone());
            sections.entry(section.clone()).or_default();
            if section.starts_with("emote ") {
                block_order.push(original[6..].to_string());
            }
            continue;
        }
        let Some(section) = current.as_ref() else {
            continue;
        };
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        sections
            .entry(section.clone())
            .or_default()
            .insert(key.trim().to_lowercase(), value.trim().to_string());
    }
    (sections, block_order)
}

fn is_integer_token(value: &str) -> bool {
    let mut chars = value.chars();
    match chars.next() {
        Some('+' | '-') => {
            let rest: String = chars.collect();
            !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit())
        }
        Some(first) => first.is_ascii_digit() && chars.all(|c| c.is_ascii_digit()),
        None => false,
    }
}

fn to_int(value: Option<&str>, fallback: i64) -> i64 {
    value
        .map(str::trim)
        .filter(|value| is_integer_token(value))
        .and_then(|value| value.parse().ok())
        .unwrap_or(fallback)
}

fn norm_preanim(value: Option<&String>) -> Option<String> {
    match value.map(String::as_str) {
        None | Some("") | Some("-") => None,
        Some(value) => Some(value.to_string()),
    }
}

fn norm_sound(value: Option<&String>) -> Option<String> {
    value.filter(|value| !value.is_empty()).cloned()
}

fn norm_legacy_sound(value: Option<&String>) -> Option<String> {
    match value.map(String::as_str) {
        None | Some("0") | Some("1") | Some("-") => None,
        Some(value) => norm_sound(Some(&value.to_string())),
    }
}

fn unset_deskmod(modifier: EmoteModifier) -> DeskModifier {
    match modifier {
        EmoteModifier::Zoom | EmoteModifier::ObjectionZoom => DeskModifier::Hidden,
        _ => DeskModifier::Shown,
    }
}

fn positive_ms(value: Option<&String>) -> Option<i64> {
    let number = to_int(value.map(String::as_str), 0);
    (number > 0).then_some(number)
}

fn legacy_modifier(value: &str) -> EmoteModifier {
    let value = value.trim();
    if let Ok(parsed) = value.parse::<EmoteModifier>() {
        return parsed;
    }
    if is_integer_token(value) {
        if let Some(parsed) = value
            .parse::<i64>()
            .ok()
            .and_then(EmoteModifier::from_wire_int)
        {
            return parsed;
        }
    }
    EmoteModifier::NoPreanim
}

fn legacy_deskmod(value: &str) -> DeskModifier {
    let value = value.trim();
    if let Ok(parsed) = value.parse::<DeskModifier>() {
        return parsed;
    }
    if is_integer_token(value) {
        if let Some(parsed) = value
            .parse::<i64>()
            .ok()
            .and_then(DeskModifier::from_wire_int)
        {
            return parsed;
        }
    }
    DeskModifier::Shown
}

fn require_enum_name<T>(value: Option<&String>, field: &str, key: &str) -> Result<Option<T>, Error>
where
    T: FromStr,
    T::Err: Display,
{
    match value.map(String::as_str) {
        None | Some("") => Ok(None),
        Some(value) => value.parse::<T>().map(Some).map_err(|err| {
            Error::new(format!(
                "char.ini emote {key:?}: {field} {value:?} must be a valid name: {err}"
            ))
        }),
    }
}

fn require_extension(value: &str, field: &str, key: &str) -> Result<(), Error> {
    let has_extension = match value.rfind('.') {
        Some(index) => {
            let suffix = &value[index + 1..];
            !suffix.is_empty() && !suffix.chars().any(|c| c == '.' || c.is_whitespace())
        }
        None => false,
    };
    if has_extension {
        Ok(())
    } else {
        Err(Error::new(format!(
            "char.ini emote {key:?}: {field} {value:?} must include a file extension"
        )))
    }
}

fn read_block_emotes(
    sections: &BTreeMap<String, BTreeMap<String, String>>,
    block_order: &[String],
) -> Result<Vec<CharEmote>, Error> {
    let mut emotes = Vec::new();
    for key in block_order {
        let empty = BTreeMap::new();
        let block = sections
            .get(&format!("emote {}", key.to_lowercase()))
            .unwrap_or(&empty);
        let anim = block.get("anim").cloned().unwrap_or_default();
        require_extension(&anim, "anim", key)?;
        let preanim = norm_preanim(block.get("preanim"));
        if let Some(value) = &preanim {
            require_extension(value, "preanim", key)?;
        }
        let postanim = norm_preanim(block.get("postanim"));
        if let Some(value) = &postanim {
            require_extension(value, "postanim", key)?;
        }
        let camera = norm_preanim(block.get("camera"));
        if let Some(value) = &camera {
            require_extension(value, "camera", key)?;
        }
        let sound = norm_sound(block.get("sound"));
        if let Some(value) = &sound {
            require_extension(value, "sound", key)?;
        }
        let modifier = require_enum_name::<EmoteModifier>(block.get("modifier"), "modifier", key)?
            .unwrap_or(EmoteModifier::NoPreanim);
        let deskmod = require_enum_name::<DeskModifier>(block.get("deskmod"), "deskmod", key)?
            .unwrap_or_else(|| unset_deskmod(modifier));
        let delay_ms = to_int(block.get("sounddelayms").map(String::as_str), 0);

        emotes.push(CharEmote {
            key: key.clone(),
            name: block.get("name").cloned().unwrap_or_else(|| key.clone()),
            anim,
            preanim,
            postanim,
            camera,
            modifier,
            deskmod,
            sound,
            sounddelayms: delay_ms,
            sounddelayticks: ms_to_ticks(delay_ms),
            soundlooping: block.get("soundlooping").map(String::as_str) == Some("true"),
            preanimdurationms: positive_ms(block.get("preanimdurationms")),
        });
    }
    Ok(emotes)
}

fn read_legacy_emotes(
    emotion_section: &BTreeMap<String, String>,
    sections: &BTreeMap<String, BTreeMap<String, String>>,
    count: i64,
) -> Result<Vec<CharEmote>, Error> {
    let empty = BTreeMap::new();
    let sound_n = sections.get("soundn").unwrap_or(&empty);
    let sound_t = sections.get("soundt").unwrap_or(&empty);
    let sound_l = sections.get("soundl").unwrap_or(&empty);
    let time = sections.get("time").unwrap_or(&empty);

    let mut emotes = Vec::new();
    for id in 1..=count {
        let id_string = id.to_string();
        let Some(def_row) = emotion_section.get(&id_string) else {
            continue;
        };
        let parts: Vec<&str> = def_row.split('#').collect();
        let field = |index: usize| parts.get(index).copied().unwrap_or("");

        let preanim = match field(1) {
            "" | "-" => None,
            value => Some(value.to_string()),
        };
        let modifier = legacy_modifier(field(3));
        let desk_field = field(4).trim();
        let deskmod = if desk_field.is_empty() {
            unset_deskmod(modifier)
        } else {
            legacy_deskmod(desk_field)
        };
        let delay_ticks = to_int(sound_t.get(&id_string).map(String::as_str), 0);
        let preanimdurationms = match &preanim {
            None => None,
            Some(preanim) => positive_ms(time.get(&preanim.to_lowercase())),
        };

        emotes.push(CharEmote {
            key: id_string.clone(),
            name: field(0).to_string(),
            anim: field(2).to_string(),
            preanim,
            postanim: None,
            camera: None,
            modifier,
            deskmod,
            sound: norm_legacy_sound(sound_n.get(&id_string)),
            sounddelayms: ticks_to_ms(delay_ticks),
            sounddelayticks: delay_ticks,
            soundlooping: sound_l
                .get(&id_string)
                .is_some_and(|value| value.trim() == "1"),
            preanimdurationms,
        });
    }
    Ok(emotes)
}
