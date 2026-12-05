//! char.ini parsing, ported from the Python binding's tests.

use aolib::{parse_char_ini, DeskModifier, EmoteModifier};

const BLOCK_INI: &str = "[options]
name = Fenomeno3D
model = model.pmx ; 3D
side = def

[emote objection]
anim      = objection.gif
preanim   = point.gif
postanim  = bow.gif
camera    = objection_cam.vmd
sound     = objection.opus
sounddelayms = 500
modifier  = zoom
deskmod   = shown

[emote think]
anim = think_loop.gif
";

const LEGACY_INI: &str = "[options]
name = Legacy
blips = female

[emotions]
number = 2
1 = normal#-#normal#1
2 = point#point#point#5

[soundn]
1 = 0
2 = shocked

[soundt]
2 = 8
";

#[test]
fn block_emotes() {
    let parsed = parse_char_ini(BLOCK_INI).expect("parse block ini");
    assert_eq!(parsed.options.name, "Fenomeno3D");
    assert_eq!(parsed.options.side, "def");
    assert_eq!(parsed.options.model, "model.pmx");
    assert_eq!(parsed.emotes.len(), 2);

    let emote = &parsed.emotes[0];
    assert_eq!(emote.key, "objection");
    assert_eq!(emote.anim, "objection.gif");
    assert_eq!(emote.preanim.as_deref(), Some("point.gif"));
    assert_eq!(emote.postanim.as_deref(), Some("bow.gif"));
    assert_eq!(emote.camera.as_deref(), Some("objection_cam.vmd"));
    assert_eq!(emote.sound.as_deref(), Some("objection.opus"));
    assert_eq!(emote.modifier, EmoteModifier::Zoom);
    assert_eq!(emote.deskmod, DeskModifier::Shown);
    assert_eq!(emote.sounddelayms, 500);
    assert_eq!(emote.sounddelayticks, 13);
}

#[test]
fn legacy_emotes() {
    let parsed = parse_char_ini(LEGACY_INI).expect("parse legacy ini");
    assert_eq!(parsed.options.blips, "female");
    assert_eq!(parsed.emotes.len(), 2);

    let emote = &parsed.emotes[1];
    assert_eq!(emote.key, "2");
    assert_eq!(emote.name, "point");
    assert_eq!(emote.preanim.as_deref(), Some("point"));
    assert_eq!(emote.anim, "point");
    assert_eq!(emote.modifier, EmoteModifier::Zoom);
    assert_eq!(emote.sound.as_deref(), Some("shocked"));
    assert_eq!(emote.sounddelayticks, 8);
    assert_eq!(emote.sounddelayms, 320);
}

#[test]
fn options_defaults() {
    let parsed = parse_char_ini("[options]\nname = X\n\n[emotions]\nnumber = 1\n1 = a#-#b\n")
        .expect("parse defaults ini");
    assert_eq!(parsed.options.side, "wit");
    assert_eq!(parsed.options.blips, "male");
    assert_eq!(parsed.options.scaling, "auto");
    assert!(!parsed.options.stretch);
    assert_eq!(parsed.options.chat, None);
}

#[test]
fn rejects_missing_options_and_emotes() {
    assert!(parse_char_ini("[emotions]\nnumber = 1\n1 = a#-#b\n").is_err());
    assert!(parse_char_ini("[options]\nname = X\n").is_err());
    assert!(parse_char_ini("[options]\nname = X\n\n[emote a]\nanim = no-ext\n").is_err());
}
