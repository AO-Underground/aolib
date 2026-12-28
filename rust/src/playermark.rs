//! Akashi's player mark: `@<player>#` in front of a frame, when one
//! connection has several players.

use crate::error::Error;

/// Splits a FantaCode or JSON frame into its player and the packet. A frame
/// without a valid mark has no player and is returned unchanged.
pub fn split_player_mark(frame: &str) -> (Option<i32>, &str) {
    let marked = frame
        .strip_prefix('@')
        .and_then(|rest| rest.split_once('#'))
        .filter(|(digits, _)| digits.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|(digits, packet)| Some((digits.parse().ok()?, packet)));
    match marked {
        Some((player, packet)) => (Some(player), packet),
        None => (None, frame),
    }
}

/// Puts the mark of `player` in front of an encoded packet.
pub fn add_player_mark(player: i32, packet: &str) -> Result<String, Error> {
    if player < 0 {
        return Err(Error::new(format!(
            "aolib: {player} is not a player number"
        )));
    }
    Ok(format!("@{player}#{packet}"))
}
