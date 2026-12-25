//! A message's own menu: a right click on a message, or the Menu key (Shift+F10) on one of its
//! controls, offers Copy, which puts the message's text on the system clipboard.

use crate::controllers::{MESSAGES, at_point, choose, on};
use crate::{Ui, mdi, rem};
use rune::El;
use rune_kit::{Menu, MenuItem};
use serde_json::Value as Json;

/// The message whose menu is open, and the window point it opened at.
pub struct Open {
    pub hash: String,
    pub at: (f32, f32),
}

/// The text a message shows, if it has any. A hub relay starts with "nick > " for clients without
/// the sender label; YARA shows the sender above the text, so the prefix is dropped.
pub fn words(m: &Json) -> Option<&str> {
    let c = m["content"].as_str()?;
    let c = if m["fields"]["sender_id"].is_string() { c.split_once(" > ").map_or(c, |x| x.1) } else { c };
    (!c.is_empty()).then_some(c)
}

/// Lets a right click on message `m`, drawn as `e`, open its menu. Without text there is nothing to copy.
pub fn opens_on(e: El, m: &Json) -> El {
    match m["hash"].as_str() {
        Some(h) if words(m).is_some() => e.on_secondary_press(at_point(&MESSAGES, "open_message_menu", h)),
        _ => e,
    }
}

/// Asks the frame loop to put message `hash`'s text on the clipboard.
pub fn copy(s: &mut Ui, hash: &str) {
    s.copy = s.msg.messages.iter().find(|m| m["hash"] == hash).and_then(words).map(str::to_owned);
}

pub fn overlay(s: &Ui, layer: &mut Vec<El>) {
    let Some(Open { hash, at: (x, y) }) = &s.msg.message_menu else { return };
    // It opens at a point, so the trigger element `build` returns is empty and not drawn.
    let _ = Menu::new("message")
        .label("Message")
        .open(true)
        .at(*x, *y)
        .surface_fill(rem::menu_fill())
        .inner_border(1.5)
        .padding(6.0)
        .item(MenuItem::new("Copy").icon(mdi::get("content-copy")).on_select(on(&MESSAGES, "copy_message", hash.clone())))
        .on_close(choose(&MESSAGES, "close_message_menu", None))
        .build(&rem::menu_kit(), layer);
}
