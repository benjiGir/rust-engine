//! Le script du mod Fonderie : les commandes `/fonderie` et `/retour`, pour voyager sans portail.
//! Les portails et la dimension eux-mêmes sont des données (`blocks.ron`, `dimensions.ron`).

use mod_sdk::Mod;

#[derive(Default)]
struct Fonderie;

impl Mod for Fonderie {
    fn init(&mut self) {
        mod_sdk::register_command(
            "fonderie",
            "passer dans la Fonderie (le monde est rechargé)",
        );
        mod_sdk::register_command("retour", "revenir dans le monde de départ");
    }

    fn command(&mut self, name: &str, _args: &str) -> Option<String> {
        let target = match name {
            "fonderie" => "fonderie:foundry",
            "retour" => "core:overworld",
            _ => return None,
        };
        let reply = if mod_sdk::dimension() == target {
            "Vous y êtes déjà."
        } else if mod_sdk::travel_to(target) {
            "En route…"
        } else {
            "Voyage impossible."
        };
        Some(reply.to_string())
    }
}

mod_sdk::export_mod!(Fonderie);
