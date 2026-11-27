//! Les mods : leur manifeste (`mod.ron`), l'ordre dans lequel les charger, et leurs
//! scripts WebAssembly exécutés dans un bac à sable.
//!
//! Voir `docs/modding.md` pour écrire un mod.

pub mod ground;
pub mod manifest;
pub mod menu;
pub mod mobs;
pub mod player;
pub mod runtime;
pub mod settings;
pub mod testing;

pub use manifest::{
    CORE, Dependency, ModInfo, ModManifest, Scan, core_mod, discover, load_order, read_manifest,
    scan,
};
pub use menu::{ModMenu, Widget};
pub use runtime::{
    FUEL_PER_CALL, ItemMove, MAX_OVERRUN_TICKS, MEMORY_LIMIT, ModContent, ModEvent, ModRuntime,
    ModStats, Requests, ScriptBehavior, ScriptHost, ScriptMod, TICK_BUDGET, abi,
};
pub use settings::ModSettings;
