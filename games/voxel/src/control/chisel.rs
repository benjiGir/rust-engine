//! Les commandes `ctl` du ciseau, pour les essais sans souris (voir `chisel.rs`).
//!
//! - `chisel` : ouvre son écran, comme un clic droit (le bloc visé donne la famille montrée) ;
//! - `chisel strike [reverse]` : le clic gauche sur le bloc visé ;
//! - `chisel mode single|row|column|square|surface` : choisit le mode ;
//! - `chisel pick bloc` : clic sur cette variante dans l'écran ouvert ;
//! - `chisel hold` : met la pile tenue dans la case d'entrée de l'écran ouvert ;
//! - `chisel forget famille` : oublie le modèle de cette famille (écran ouvert).
//!
//! Toutes demandent un ciseau en main, sauf `mode`, `pick`, `hold` et `forget` (écran ouvert).

use anyhow::{Context as _, Result};
use engine_voxel::ChiselMode;

use crate::VoxelGame;
use voxel_sim::net::protocol::{ClientMsg, ScreenAction};
use voxel_sim::server::screens::Screen;

/// Une commande du ciseau, lue par `control.rs`.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Open,
    Strike(bool),
    Mode(ChiselMode),
    Pick(String),
    Hold,
    Forget(String),
}

/// Lit `chisel ...` ; `None` si ce n'est pas une commande du ciseau.
pub fn parse(name: &str, args: &[&str]) -> Option<Result<Command>> {
    if name != "chisel" {
        return None;
    }
    Some(match args {
        [] => Ok(Command::Open),
        ["strike"] => Ok(Command::Strike(false)),
        ["strike", "reverse"] => Ok(Command::Strike(true)),
        ["mode", mode] => ChiselMode::from_short_name(mode)
            .map(Command::Mode)
            .context("chisel mode : single|row|column|square|surface"),
        ["pick", block] => Ok(Command::Pick(block.to_string())),
        ["hold"] => Ok(Command::Hold),
        ["forget", group] => Ok(Command::Forget(group.to_string())),
        _ => Err(anyhow::anyhow!(
            "chisel : [strike [reverse]|mode nom|pick bloc|hold|forget famille]"
        )),
    })
}

impl VoxelGame {
    /// Exécute une commande du ciseau ; renvoie la réponse JSON.
    pub(crate) fn chisel_command(&mut self, command: Command) -> Result<String> {
        let screen = |game: &mut Self, action| {
            anyhow::ensure!(
                game.server.players.me().screen == Some(Screen::Chisel),
                "chisel : l'écran du ciseau n'est pas ouvert"
            );
            game.send_now(ClientMsg::Screen(action));
            Ok(())
        };
        match command {
            Command::Open => {
                let aim = self.body_aim();
                anyhow::ensure!(
                    self.server.held_chisel().is_some(),
                    "chisel : pas de ciseau en main"
                );
                self.send_now(ClientMsg::Use {
                    aim,
                    sneaking: false,
                });
                self.client.mouse_captured = false;
                Ok("{\"ok\":true}".to_string())
            }
            Command::Strike(reverse) => {
                anyhow::ensure!(
                    self.server.held_chisel().is_some(),
                    "chisel : pas de ciseau en main"
                );
                let aim = self.body_aim();
                self.send_now(ClientMsg::Chisel { aim, reverse });
                Ok("{\"ok\":true}".to_string())
            }
            Command::Mode(mode) => {
                self.server.set_chisel_mode(mode);
                Ok("{\"ok\":true}".to_string())
            }
            Command::Pick(block) => {
                screen(self, ScreenAction::ChiselPick(block))?;
                Ok("{\"ok\":true}".to_string())
            }
            Command::Hold => {
                anyhow::ensure!(
                    self.server.players.me().screen == Some(Screen::Chisel),
                    "chisel : l'écran du ciseau n'est pas ouvert"
                );
                // La pile de la case suivante de la barre passe dans la case d'entrée.
                let inventory = &mut self.server.players.me_mut().inventory;
                let next = (inventory.selected + 1) % 9;
                let stack = inventory.slots[next]
                    .take()
                    .context("chisel hold : la case à droite de la main est vide")?;
                if let Some(old) = inventory.craft[0].replace(stack) {
                    self.server.give_or_drop(old);
                }
                Ok("{\"ok\":true}".to_string())
            }
            Command::Forget(group) => {
                screen(self, ScreenAction::ChiselForget(group))?;
                Ok("{\"ok\":true}".to_string())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chisel_commands_are_read() {
        assert_eq!(parse("chisel", &[]).unwrap().unwrap(), Command::Open);
        assert_eq!(
            parse("chisel", &["strike", "reverse"]).unwrap().unwrap(),
            Command::Strike(true)
        );
        assert_eq!(
            parse("chisel", &["mode", "surface"]).unwrap().unwrap(),
            Command::Mode(ChiselMode::Surface)
        );
        assert!(parse("chisel", &["mode", "cube"]).unwrap().is_err());
        assert!(parse("shape", &["slab"]).is_none());
    }
}
