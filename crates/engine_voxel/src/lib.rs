//! `engine_voxel` : le monde en blocs.
//!
//! - [`BlockId`] : le numéro d'un bloc ; [`BlockRegistry`] : ses propriétés, lues
//!   dans `assets/core/blocks.ron` et dans les mods.
//! - [`Chunk`] : un cube de 32×32×32 blocs, l'unité de stockage et de maillage.
//! - [`World`] : tous les chunks, accessibles en coordonnées monde.
//! - [`TerrainGenerator`] : le terrain procédural (bruit de Perlin, biomes, grottes).
//! - [`mesh_culled`], [`mesh_greedy`] et [`mesh_binary`] : transforment un chunk en triangles.
//! - [`ChunkStreamer`] : charge et maille les chunks autour du joueur, en tâche de fond. Serveur
//!   (sans maillage) ou réplique du client, avec [`ChunkSender`] pour les envois.
//! - [`raycast`] : le bloc visé. [`PlayerBody`] : la physique du joueur.
//! - [`SaveStore`] : la sauvegarde du monde sur disque.
//!
//! Cette crate ne connaît pas wgpu : le jeu passe les sommets au renderer.

pub mod blocks;
/// Dimensions communes à la flamme posée et à la flamme des objets.
mod motion;
pub mod worldgen;
pub mod torch {
    use crate::BlockBox;
    use glam::Vec3;

    pub const KEY: &str = "core:torch";
    pub const FLAME: BlockBox = BlockBox {
        min: Vec3::new(4.0 / 16.0, 9.0 / 16.0, 4.0 / 16.0),
        max: Vec3::new(12.0 / 16.0, 1.0, 12.0 / 16.0),
    };
}

mod block;
pub mod chisel;
mod chunk;
pub use tech::conduit_shell::{ConduitShell, conduit_shell};
mod edited_surface;
mod fluids;
mod grid;
mod items;
mod light;
mod mesh;
pub use tech::network_visual::{TransitContent, VisualTransfer};
mod physics;
mod raycast;
mod registry;
mod save;
pub mod shaped;
mod streaming;
mod tech;
mod visibility;
mod world;

pub use block::BlockId;
pub use blocks::block_rules::{Settled, is_supported, is_supported_in, settle};
pub use blocks::connections::ConnectedShape;
pub use blocks::double_chest::storage_pos as chest_storage_pos;
pub use blocks::farming::{
    FarmBlocks, IRRIGATION_REACH, fertilized, is_farmland, is_irrigated, is_ripe, next_stage,
    picked_bush, regrown, tilled,
};
pub use blocks::fire::{FIRE, FireSim};
pub use blocks::machine_placement::machine_placement;
pub use blocks::machine_use::{BUCKET, FERTILIZER, MachineUse, machine_use};
pub use blocks::spatter::{BLOB_STEP, Blob, BlobFlight, SpatterEvent, SpatterSim};
pub use blocks::sprinkler::{MIST_USE, SPRINKLER, SPRINKLER_DROP, SPRINKLER_REACH};
pub use chisel::{ChiselGroup, ChiselGroups, ChiselMode};
pub use chunk::{BlockEntity, CHUNK_SIZE, Chunk, DEFAULT_LIGHT, WireError};
pub use edited_surface::{ChunkSurface, EditedSurfaces};
pub use fluids::sim::{FULL as FLUID_FULL, FluidKind, FluidReport, FluidSim};
pub use fluids::swell::Swell;
pub use fluids::{FluidDef, FluidRegistry};
pub use grid::{BlockAccess, GridId, GridPos, Grids};
pub use items::{
    ArmorDef, ArmorSlot, Category, ChiselDef, FoodDef, Icon, ItemDef, ItemId, ItemRegistry,
    ToolDef, ToolKind, break_time, can_harvest,
};
pub use light::{ColumnLight, LightRegion, MAX_LIGHT, apply_column_light, update_light};
pub use mesh::{
    ChunkMesh, FLAG_AQUATIC, FLAG_CUTOUT, FLAG_FILLED, FLAG_SWAY, FLAG_TURN_SHIFT, MeshVertex,
    Mesher, Neighbourhood, TEXTURE_MASK, mesh_binary, mesh_culled, mesh_greedy,
};
pub use motion::air::wheel::{STEERING as WHEEL_STEERING, ground_contact as wheel_ground_contact};
pub use motion::air::{
    BLADE_THRUST, BRAZIER_BURN, ENGINE_BURN, Flight, FlightPart, MAX_CRUISE, MAX_FLAME, Pocket,
    Rotor, air_density, parts_of as flight_parts, pocket as hot_pocket, rotor as rotor_at,
    rotor_blades, surface, wheel_heading,
};
pub use motion::drive::{
    DrivenCell, MotionDef, StructureDrive, detach, obstacles, passable, rest_cells, settle_drive,
    step_drive, tool_clears,
};
pub use motion::gantry::{Gantry, beam_along};
pub use motion::hull::{DECK_GRIP, boarding, carries, deck_gap, push_out_of_hulls, stays_aboard};
pub use motion::link::{
    Link, LinkEnd, LinkKind, Links, MAX_CABLE, MIN_ROPE, MOORING_REACH, MooringMiss, REEL_STEP,
    SWIVEL_STEP, mooring_face,
};
pub use motion::pathfind::{Path, PathRules, find_path};
pub use motion::pegs::{MAX_PEG_BOX, Peg, PegChange, Pegs, between as peg_between};
pub use motion::piston::{MAX_STROKE, Piston, block_facing, turntable_cells};
pub use motion::pulley::{MAX_ROPE, Pulley};
pub use motion::rail_atlas::{
    RailAtlas, SEMAPHORE, STATION, STATION_NAME_MAX, clean_station_name, station_name,
};
pub use motion::rail_graph::{
    PathRail, find_rail_path, neighbours as rail_neighbours, next_rail, switch_shapes,
};
pub use motion::rail_motion::{
    DEFAULT_MAX_SPEED, Derail, Drive, MAX_STEP, RailMotion, SPEED_LIMIT, bump, couple,
};
pub use motion::rail_save::{SavedCart, SavedRail, load_carts, save_carts};
pub use motion::rails::{
    RAIL_HEIGHT, Rail, RailBehavior, RailEnd, RailKind, RailShape, RailSide, SIDES as RAIL_SIDES,
    choose_shape, follow as follow_rail, forced_switch, links as rail_links, rail_at, set_switch,
};
pub use motion::ship::{ShipInput, StepReport, shaft_speed};
pub use motion::subgrid::{
    ANCHOR_REACH, AssemblyError, MAX_BLOCKS, MAX_LANDING_TILT, SubGrid, SubGrids, TurnAxis,
    assemble as assemble_structure, extract, land, landing_cells, load_grids, quarter_turns,
    restore_pegs, rotate_facing, rotate_y, save_grids,
};
pub use motion::track::atlas::{HALT, SIGNAL as TRACK_SIGNAL, TrackAtlas};
pub use motion::track::cantons::{CantonId, Cantons};
pub use motion::track::car::derail::{derail_car, is_wreck, rerail_car};
pub use motion::track::car::train::{
    COUPLING_PLAY, MAX_COUPLING, Member as TrainMember, TrainStep, couple_cars, coupling_gap,
    drive_train,
};
pub use motion::track::car::turntable::{TURNTABLE, plate_cells, plate_reach};
pub use motion::track::car::{
    BOGIE, CarPlace, RAILYARD, SLIDING_DOOR, TRAIN_CHIMNEY, TRAIN_CONTROLS, TRAIN_LOADER,
    TRAIN_UNLOADER, TRAIN_WHISTLE, TrainCar, TrainError, WHEEL_RADIUS, assemble_car, dock_car,
};
pub use motion::track::consist::{CarEnd, Consist, Coupling, Couplings};
pub use motion::track::geometry::{
    HALF_GAUGE, MONO_HALF_GAUGE, NARROW_HALF_GAUGE, Piece as TrackPiece, RAIL_TOP, TrackBox,
    TrackPath, Unfit, WIDE_HALF_GAUGE, boxes as track_boxes, half_gauge,
};
pub use motion::track::route::{Run as TrackRun, Section as TrackSection, Steering, section_at};
pub use motion::track::routing::{MAX_ROUTE, TrackRoute, find_route};
pub use motion::track::{
    Gauge, Heading, Switch, TRACK, TRACK_MAX_GRADE, TRACK_MAX_LENGTH, TRACK_MAX_LINKS,
    TRACK_MIN_RADIUS, TRACK_SWITCH, TrackError, TrackLink, TrackPlan, plan_track, segment_path,
    track_axis, track_end, track_entity, track_entity_with, track_gauge, track_links,
    track_phantom, track_switch, track_target,
};
pub use physics::{
    GRAVITY, PLAYER_EYE_HEIGHT, PLAYER_HEIGHT, PLAYER_WIDTH, PlayerBody, SNEAK_EYE_HEIGHT,
    SNEAK_HEIGHT, SNEAK_SPEED_FACTOR,
};
pub use raycast::{RayHit, ray_aabb, raycast};
pub use registry::RailFitting;
pub use registry::{
    BlockBox, BlockDef, BlockRegistry, BlockRotation, BlockSounds, CORE_NAMESPACE, EnchantingStats,
    RotationAxis, Shape, StateKind, Support, Tint,
};
pub use save::{
    AdventureSave, ChunkToSave, DeckSave, FORMAT_VERSION, LoadedChunk, PlayerFile, PlayerSave,
    REGION_SIZE, SaveReport, SaveStore, SavedInventory, SavedStack, UNKNOWN_BLOCK, UnknownBlocks,
    WorldMeta, write_atomic,
};
pub use streaming::chunk_sender::{ChunkSender, DEFAULT_SEND_BUDGET};
pub use streaming::pipeline_timing::{PipelineReport, Stage as PipelineStage, StageReport};
pub use streaming::transfer::{TransferBudget, TransferStats};
pub use streaming::{
    ChunkChange, ChunkStreamer, ChunkUpdate, StreamEvent, StreamStats, StreamingConfig, View,
};
pub use tech::belt::band::{BandError, BandSegment, belt_band};
pub use tech::belt::{
    BELT, BeltDef, BeltMotion, BeltSlope, belt_load, belt_motion, belt_put, belt_take,
};
pub use tech::blueprint::{
    BUILDER, CaptureError, Captured, DRAWING_TABLE, Planned, TEMPLATE_SIDE, Template,
    TemplateBlock, build_delay, copy_of, seed_of, would_stay,
};
pub use tech::capabilities::{
    Capabilities, EnergyStorage, Face, FluidTank, Inventory, Io, ItemStack, Kinetic, MAX_STACK,
    Sides,
};
pub use tech::circuits::radio::{RECEIVER, TRANSMITTER, channel_of};
pub use tech::circuits::{FACINGS, PUSH_LIMIT, facing_of, placement_state};
pub use tech::containers::{
    BREW_INPUT, BREW_OUTPUT, BREW_REAGENT, CHEST_SLOTS, Chest, FURNACE_FUEL, FURNACE_INPUT,
    FURNACE_OUTPUT, Furnace, FurnaceState, LOADER_SLOTS, brew_progress, container_slots,
    register as register_containers,
};
pub use tech::crafting::sequence::{Sequence, SequenceStep, Stage};
pub use tech::crafting::{
    BrewRecipe, Brewing, Ingredient, LootEntry, LootTables, MachineRecipe, MachineRecipes, Recipe,
    Recipes, Smelting, SmeltingRecipe,
};
pub use tech::explosives::{FUSE_TICKS, KEG_KEY, TRIGGER_CHEST_KEY};
pub use tech::funnel::{CHUTE, FUNNEL, MoverDef, TUNNEL, mover_filter, set_mover_filter};
pub use tech::kinetics::band_shape::spin_variants;
pub use tech::kinetics::comfort::{SPRING, spring_charge};
pub use tech::kinetics::def::{KineticDef, Link as KineticLink, Spin, SpinBox, Stroke};
pub use tech::kinetics::shape::{SpinShape, SpinVertex, Spinner, spin_shape, tooth_offset};
pub use tech::kinetics::stroke::{direction as stroke_direction, posed_boxes as stroke_boxes};
pub use tech::kinetics::{KineticNetwork, KineticState, KineticStatus, Kinetics, MAX_SPEED};
pub use tech::machines::{
    BlockBehavior, Clock, ItemTransfer, Lamp, MACHINE_TICKS_PER_SECOND, MAX_POWER, MachineAction,
    MachineContext, Machines, Scheduler, TickReport, WorkshopAir, WorkshopEffect, received_power,
};
pub use tech::moorings::{MOORING_SLOTS, face_toward, pour};
pub use tech::networks::{
    ENERGY_RATE, Endpoint, FLUID_RATE, Network, NetworkKind, NetworkStats, Networks,
};
pub use tech::parcels::{
    ADDRESS_MAX, AddressOf, MAILBOX, MAILBOX_RECEIVED, ORDER_DESK, PACKER, PACKER_OUTPUT,
    PACKER_SLOTS, PARCEL_SLOTS, RESTOCK_GAUGE, STOCKKEEPER, UNPACKER, UNPACKER_SLOTS,
    address_matches, block_label, clean_address, filter_passes, gauge_data, gauge_settings,
    mailbox_has_mail,
};
pub use tech::power::{
    ACCUMULATOR, DYNAMO, INSULATOR, ITEM_WEAR_MASK, MAX_WIRES, set_wire_ends, wire_cost, wire_ends,
};
pub use tech::processor::burner::{BURNER, BurnerDef, burner_progress};
pub use tech::processor::coil::{ARC_COST, COIL};
pub use tech::processor::lore::{LoreDef, LoreWork, SIPHON, Scribe, ScribeRef, lore_account};
pub use tech::processor::veins::{Vein, VeinField, Veins};
pub use tech::processor::{
    HeadDef, PROCESSOR, ProcessorDef, processor_cycles, processor_progress,
    register as register_processors,
};
pub use tech::recipe_index::{Choice, RecipeCategory, RecipeIndex, RecipeLayout, RecipeView};
pub use tech::storage::{
    CHEST_TIERS, CONTROLLER_KEY, CONTROLLER_MAX_CONTAINERS, CONTROLLER_RADIUS, ChestTier,
    CompactTable, Controller, FILTER_SLOTS, Fill, Group, KITS, Kit, Layout, MULTIPLIER_CAP, Policy,
    SlotKind, StorageChest, UPGRADE_PERIOD, Upgrade, Voiding, accept as storage_accept,
    chest_layout, chest_tier_of, controller_groups, controller_insert, controller_members,
    controller_room, controller_take, ensure_layout, filter_items, insert as storage_insert,
    installed as installed_upgrades, is_controller, kit_of, kit_target, layout_of, maintain,
    put_in, relayout, room_in, stack_limit, stack_multiplier, upgrade_chest,
};
pub use visibility::{FACE_DIRECTIONS, FaceConnections, VisibilityGraph};
pub use world::World;
pub use worldgen::atmosphere::Air;
pub use worldgen::biome::{BiomeDef, BiomeId, BiomeKind, BiomeRegistry, OreDef, PlantDef, Relief};
pub use worldgen::dimension::{DimensionDef, DimensionRegistry, OVERWORLD, SkyDef, WorldKind};
pub use worldgen::far::{
    CELLS as FAR_CELLS, FarConfig, FarDebug, FarEvent, FarMesh, FarStats, FarStreamer, FarTile,
    build_tile, build_tile_debug, build_tile_with, far_allowance, select_tiles,
    select_tiles_stable,
};
pub use worldgen::generation::{
    DataRecord, DimensionRecord, GenerationIssue, GenerationMeta, GenerationVersion, KindRecord,
};
pub use worldgen::generator::{
    Blueprint, ChestLoot, ChestLootEntry, Climate, Column, DEEPSTONE_LEVEL, FREEZING, LAVA_LEVEL,
    MAX_CHUNK_Y, MIN_CHUNK_Y, PENDING_LOOT, SEA_LEVEL, Spot, StructureDef, StructureKind,
    StructureSet, StructureSite, TerrainGenerator, TreeSite, V3Parameters, WORLD_HEIGHT_CHUNKS,
    pending_loot,
};
pub use worldgen::plants::{Precipitation, precipitation_at};
pub use worldgen::trees::{Part, Rng64, TreeBlocks, TreeKind, Wood, grow as grow_tree};
pub use worldgen::worldmap::{MapArea, MapKind, MapSamples, Raster};
pub use worldgen::worldmap_blocks::{
    BlockMapKind, BlockMapSamples, SectionAxis, SectionSpec, render_section,
};
