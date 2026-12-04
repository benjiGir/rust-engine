//! Les sons que le serveur désigne aux joueurs (la simulation ne joue rien : la fenêtre les joue
//! avec `audio.rs`).

/// Le type de son d'un bloc.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum BlockSound {
    Step,
    Break,
    Place,
}

pub const SPLASH: &str = "core:splash";

pub const THUNDER: &str = "core:thunder";

pub const TRAIN_DERAIL: &str = "core:train_derail";
pub const TRAIN_VALVE_HISS: &str = "core:train_valve_hiss";
pub const MAIL_FLAG_RAISE: &str = "core:mail_flag_raise";
pub const TRAIN_COUPLE: &str = "core:train_couple";
pub const TRAIN_BUFFER_HIT: &str = "core:train_buffer_hit";
pub const TRAIN_CLANK: &str = "core:train_clank";
pub const TRAIN_RELEASE: &str = "core:train_release";
pub const TRAIN_WHISTLE: &str = "core:train_whistle";

/// Les portes coulissantes : les prises de porte des coffres.
pub const DOOR_OPEN: &str = "core:chest_open";

pub const DOOR_CLOSE: &str = "core:chest_close";

pub const WIRE_TENSION: &str = "core:wire_tension";

pub const PROSPECT_PING: &str = "core:prospect_ping";

pub const ELECTRIC_ARC: &str = "core:electric_arc";

pub const POTION_MIST: &str = "core:potion_mist";
