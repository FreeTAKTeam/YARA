//! Cut, Copy, Paste and Select All on a right click in a text field (or Shift+F10, the Menu key).
//! Windows and macOS open their own menu over a field; elsewhere Rune asks the app to draw it, and
//! without this a right click there did nothing. The edits stay Rune's: this only hands back the choice.

use crate::{Ui, rem};
use rune::{El, FieldMenuRequest, PopupEntry, Tx};
use rune_kit::MenuItem;

/// Rune's request for a field's menu (`App::on_field_menu`).
pub fn ask(s: &mut Ui, req: FieldMenuRequest, _: &mut Tx) {
    s.field_menu = Some(req);
}

/// Closes the menu and tells Rune what was picked, or that nothing was.
fn answer(id: Option<String>) -> impl Fn(&mut Ui, &mut Tx) + 'static {
    move |s, tx| {
        s.field_menu = None;
        tx.resolve_field_menu(id.as_deref());
    }
}

pub fn overlay(s: &Ui, layer: &mut Vec<El>) {
    let Some(req) = &s.field_menu else { return };
    let at = req.point();
    let mut menu = rem::context_menu("field", "Text field", (at.x, at.y));
    for e in req.menu().entries() {
        menu = match e {
            PopupEntry::Item(i) => menu.item(MenuItem::new(i.title()).disabled(!i.is_enabled()).on_select_tx(answer(Some(i.id().to_owned())))),
            PopupEntry::Separator => menu.separator(),
            // Only the spellcheck languages open a submenu, and YARA has no spellcheck setting.
            _ => menu,
        };
    }
    let _ = menu.on_close_tx(answer(None)).build(&rem::menu_kit(), layer);
}
