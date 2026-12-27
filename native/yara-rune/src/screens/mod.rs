//! One module per YARA screen: its state, its controller's actions (`dispatch`) and its view.
//! Views emit gestures to their controller (`crate::controllers`); `dispatch` carries out the action.
pub mod about;
pub mod gotenna;
pub mod identities;
pub mod interface_form;
pub mod message_menu;
pub mod messages;
pub mod network;
pub mod profile;
pub mod propagation;
pub mod settings;
pub mod topics;
pub mod welcome;

use crate::Ui;
use digitalrust_client_core::controller::Action;

/// Routes a raised action to the screen whose controller raised it.
pub fn dispatch(s: &mut Ui, a: Action) {
    match a.controller {
        "ShellClient" => crate::shell::dispatch(s, a),
        "MessagesClient" => messages::dispatch(s, a),
        "InterfacesClient" => settings::dispatch(s, a),
        "GoTennaClient" => gotenna::dispatch(s, a),
        "InterfaceFormClient" => interface_form::dispatch(s, a),
        "PropagationClient" => propagation::dispatch(s, a),
        "AboutClient" => about::dispatch(s, a),
        "NetworkClient" => network::dispatch(s, a),
        "ProfileClient" => profile::dispatch(s, a),
        "IdentitiesClient" => identities::dispatch(s, a),
        "WelcomeClient" => welcome::dispatch(s, a),
        "TopicsClient" => topics::dispatch(s, a),
        other => unreachable!("no screen owns controller {other}"),
    }
}
