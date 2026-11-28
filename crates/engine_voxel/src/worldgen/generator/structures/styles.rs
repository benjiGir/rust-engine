//! Les quatre styles des hameaux, selon le pays : colombages (tempéré), rondins (froid),
//! grès et toits en terrasse (désert), pilotis d'acacia (savane).

/// Le pays d'un hameau.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Region {
    Temperate,
    Cold,
    Desert,
    Savanna,
}

/// Les matériaux d'un style (des identifiants de blocs du jeu).
#[derive(Debug, Clone, Copy)]
pub(super) struct Style {
    pub region: Region,
    /// Le remplissage des murs.
    pub wall: &'static str,
    /// Les poteaux et les poutres.
    pub post: &'static str,
    /// Une poutre couchée le long de x, puis de z.
    pub beam: [&'static str; 2],
    /// Les planchers, les meubles, les barrières.
    pub planks: &'static str,
    /// Les toits : l'un ou l'autre selon la maison.
    pub roofs: [&'static str; 2],
    /// Le soubassement, jusqu'au sol.
    pub base: &'static str,
    /// Les chemins : surtout le premier.
    pub path: [&'static str; 2],
    /// La place.
    pub paving: [&'static str; 2],
}

impl Style {
    /// Les couleurs vues de loin : les murs, et le toit (`None` : en terrasse).
    pub fn far_colors(&self) -> ([f32; 3], Option<[f32; 3]>) {
        match self.region {
            Region::Temperate => ([0.62, 0.52, 0.40], Some([0.40, 0.19, 0.12])),
            Region::Cold => ([0.24, 0.16, 0.09], Some([0.20, 0.17, 0.15])),
            Region::Desert => ([0.66, 0.55, 0.34], None),
            Region::Savanna => ([0.55, 0.28, 0.12], Some([0.28, 0.13, 0.09])),
        }
    }

    pub fn of(biome: &str) -> Self {
        let name = biome.rsplit(':').next().unwrap_or(biome);
        match name {
            "desert" | "arid_desert" | "flowering_desert" | "badlands" | "sandstone_gorges"
            | "dune_sea" | "palm_grove" | "salt_flats" | "petrified_forest" | "rose_arches" => {
                Self {
                    region: Region::Desert,
                    wall: "core:sandstone",
                    post: "core:sandstone",
                    beam: ["core:acacia_x_log", "core:acacia_z_log"],
                    planks: "core:acacia_planks",
                    roofs: ["core:terracotta", "core:terracotta_pale"],
                    base: "core:sandstone",
                    path: ["core:red_sand", "core:sandstone"],
                    paving: ["core:sandstone", "core:terracotta_pale"],
                }
            }
            "savanna" | "shrubland" | "maquis" | "great_prairie" | "prairie" | "baobab_savanna"
            | "calanques" | "jacaranda_grove" => Self {
                region: Region::Savanna,
                wall: "core:acacia_planks",
                post: "core:acacia_log",
                beam: ["core:acacia_x_log", "core:acacia_z_log"],
                planks: "core:acacia_planks",
                roofs: ["core:terracotta_dark", "core:terracotta"],
                base: "core:cobblestone",
                path: ["core:coarse_dirt", "core:gravel"],
                paving: ["core:cobblestone", "core:coarse_dirt"],
            },
            "taiga" | "old_taiga" | "snowy_taiga" | "snowy_tundra" | "snowy_plains" | "tundra"
            | "steppe" | "highland" | "moor" | "ice_field" | "high_plateau" | "fallen_giants"
            | "peat_bog" | "golden_larch" | "basalt_columns" | "lichen_taiga" | "slate_ridges" => {
                Self {
                    region: Region::Cold,
                    wall: "core:spruce_log",
                    post: "core:spruce_log",
                    beam: ["core:spruce_x_log", "core:spruce_z_log"],
                    planks: "core:spruce_planks",
                    roofs: ["core:spruce_planks", "core:deepstone"],
                    base: "core:deepstone",
                    path: ["core:gravel", "core:cobblestone"],
                    paving: ["core:cobblestone", "core:gravel"],
                }
            }
            _ => Self {
                region: Region::Temperate,
                wall: "core:terracotta_pale",
                post: "core:oak_log",
                beam: ["core:oak_x_log", "core:oak_z_log"],
                planks: "core:oak_planks",
                roofs: ["core:spruce_planks", "core:terracotta"],
                base: "core:cobblestone",
                path: ["core:gravel", "core:coarse_dirt"],
                paving: ["core:cobblestone", "core:mossy_cobblestone"],
            },
        }
    }
}
