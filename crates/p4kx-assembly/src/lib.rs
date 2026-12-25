// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

//! Assembly service of P4KX: resolves the Loadout tree of an Entity and reads the CHF
//! files of Characters.
//!
//! [`Entities`] finds an Entity by record path, GUID or class name. [`LoadoutResolver`] resolves
//! its default Loadout (`SEntityComponentDefaultLoadoutParams`) into an [`EntityNode`] tree: every
//! port with the Entity attached to it, the port's definition (`SItemPortDef`: sizes, types and
//! transform), and recursively the ports of each attached Entity. A Loadout entry's own Loadout
//! overrides the attached Entity's default Loadout per port; ports a Loadout does not name fall
//! back to the port definition's default item. XML Loadouts are read through [`LoadoutFiles`],
//! e.g. [`ArchiveFiles`].
//!
//! A port that cannot be resolved, such as a dangling Reference, an unknown class name or a
//! cycle, is kept in the tree as [`Attachment::Unresolved`] with a [`LoadoutError`]; the rest of
//! the Loadout still resolves.
//!
//! [`EntityCatalogue`] lists every Entity once, with its [`EntityKind`] and [`ItemFacts`], for
//! pickers; [`EntityCatalogue::compatible`] narrows it to what a port takes.
//!
//! [`LoadoutResolver::resolve_with`] applies [`LoadoutChanges`] while it resolves: ports left out
//! and Entities attached instead, each checked against the port's [`PortConstraints`] with the
//! [`ItemFacts`] of the Entity, reported as [`ChangeError`]s.
//!
//! [`Assembly::build`] turns the tree into a scene graph of placed models: the geometry each
//! Entity's Record names ([`Geometry`]), read through a [`ModelProvider`] such as
//! [`ArchiveModels`], placed at its port's helper in the parent's model, with the material
//! library the Entity chooses; [`Assembly::write_glb`] exports it as one GLB with a node per part
//! named `<port>/<entity>`. Parts that cannot be resolved are listed as [`Issue`]s.
//! [`Assembly::build_with_palettes`] also resolves the tint palette of each part
//! ([`ForgePalettes`] reads the `TintPaletteTree` Records), which the GLB draws the materials with
//! that take one; [`Assembly::write_glb_with`] embeds the textures of the materials.
//!
//! [`Assembly::entity_glow_values`] and [`creature_animation_values`] return unassessed values.
//! Use [`Assembly::entity_glow`] and [`creature_animations`] for source reports.
//!
//! An Entity whose Record names a vehicle implementation (`VehicleComponentParams`) gets it with
//! the Modification it selects applied, as [`EntityNode::vehicle`]: the parts with their item
//! ports, treads and wheels, and per port the [`PortVisibility`] that [`PortNode::visibility`]
//! shows.
//!
//! [`PrefabSet`] reads the prefab libraries below `Data\Prefabs` and [`PrefabSet::resolve`] turns
//! a prefab into its [`ResolvedObject`]s with transforms to the prefab's space, every nested prefab
//! expanded in place with the parent's rotation applied. Cycles, depth and size are bounded; what
//! cannot be expanded is listed as [`PrefabIssue`]s.
//!
//! [`audio`] indexes the audio of an Archive once: the ATL definitions that map audio trigger
//! names to Wwise events and the soundbanks whose `HIRC` sections hold those events, matched by
//! the events' Wwise short IDs ([`audio::wwise_id`]). [`audio::AudioIndex::entity_audio`] lists
//! the audio triggers an Entity names with their events and soundbanks.
//!
//! [`character`] reads and writes the CHF files of Characters and their JSON form.
//!
//! [`Armour::build`] puts [`Piece`]s of armour and clothing on the default body of a
//! [`BodyVariant`]: the variant's skeleton and default body skin, constant paths, and per piece
//! the geometry its Record names for the variant's tag ([`Wearable`]), skinned to the body's
//! skeleton by bone name; [`Armour::write_glb`] exports it as one skinned GLB. A piece that cannot
//! be fitted is an [`Issue`]. [`LoadoutResolver::worn`] takes the pieces from a resolved Loadout
//! tree, and [`Piece::layer`] puts pieces given by hand on top of them.
//!
//! [`Head::from_character`] makes the head of a CHF [`character::Character`]: the head skin of its
//! rig, shaped by the Character's face DNA ([`Piece::shaped`]) and worn on the body of the rig's
//! variant. [`Head::dressed`] adds the teeth and the items of the Character's head port (eyes,
//! hair, brows, lashes, beard), read through [`HeadItems`] such as [`ForgeItems`], with the
//! material choices of the Character ([`Look`]); [`Armour::write_glb_with`] embeds the textures.
//! [`Head::with_expressions`] adds the head's expression blendshapes as morph targets.

mod animation_budget;
mod animation_folders;
mod archive_member_selection;
mod armour;
mod assembly;
mod assortment;
mod assortment_group;
mod assortment_requirement;
mod attached;
pub mod audio;
mod bespoke;
mod bone_placement_source;
mod bounded_read_cache;
mod build;
mod build_attachments;
mod build_gear;
mod build_head_library;
mod build_hidden;
mod build_library_name;
mod build_models;
mod build_palettes;
mod build_place;
mod build_shell;
mod build_zones;
mod catalogue;
mod cdf;
mod cdf_attachment_source;
mod cdf_attribute_position;
mod cdf_bone;
mod cdf_model_sources;
mod changes;
mod character_path;
mod chf_name_sources;
mod chf_names;
mod compat;
mod container_ambiguity;
mod creature_animation;
mod creature_rig;
mod entities;
mod entity_clip_catalogue;
mod entity_glow;
mod entity_interior;
mod entity_rig_catalogue;
mod error;
mod files;
mod flatten;
mod gear_clip;
mod gear_params;
mod gear_placement_source;
mod gear_pose;
mod gear_pose_sources;
mod geometry;
mod geometry_choice;
mod head_rig;
mod hide_rule;
mod hologram;
mod interior;
#[cfg(feature = "verification")]
mod interior_check;
mod issue;
mod issue_code;
mod issue_record;
mod issue_text;
mod item_offset_diagnostic;
mod javelin;
mod javelin_thruster;
mod loadout_entry;
mod loadout_failure_path;
mod loadout_file_cache;
mod loadout_file_events;
mod loadout_file_observation;
mod loadout_file_read;
mod loadout_file_source;
mod loadout_file_trace;
mod loadout_path;
mod loadout_record_cache;
mod loadout_record_text;
mod loadout_request;
mod loadout_xml;
mod loadout_xml_record_selector;
mod loadout_xml_use;
mod manual_loadout;
mod markup;
mod material_variant;
mod material_variant_traits;
mod merge;
mod model_cache;
mod model_placement_sources;
mod mount_diagnostic;
mod node;
mod node_body;
mod node_geometry;
mod node_head_skin;
mod node_inputs;
mod node_nested;
mod node_notes;
mod object_containers;
mod outfit;
mod outfit_read;
mod paint_port;
mod paint_provenance;
mod palette;
mod path_match;
mod pick;
mod placement;
mod plan;
mod port;
mod port_helper_selection;
mod port_placement_origin;
mod port_sub_helper;
mod positioned_loadout;
mod prefab;
mod provider;
mod read;
mod record_loadout_effect;
mod resolved_port_helper;
mod resolver;
mod resolver_observation;
mod resolver_path_read;
mod resolver_prefetch;
mod resolver_vehicle;
mod resolver_xml;
mod room_model_helper;
mod skeleton;
mod soc_container_capture;
mod soc_entity_index;
mod soc_light_class;
mod soc_room_index;
mod soc_source_guid;
mod soc_tile_light_anchor;
mod soc_tile_port_index;
mod spec;
mod spec_loadout;
mod tree;
mod tree_walk;
mod vehicle;
mod vehicle_cache_lifetime;
mod vehicle_paint;
mod walk;
#[path = "interior_check/bounds.rs"]
mod world_box;
mod xml;
mod xml_port_replacement;

pub use animation_folders::{
    AnimationFolders, animation_choice, character_animations,
    character_animations_with_archive_sources, character_animations_with_clip_evidence,
};
pub use armour::{
    Armour, ArmourPart, BodyVariant, BodyZoneLayoutError, CharacterAnimationInput,
    CharacterAnimationRole, CharacterAnimations, ClothingZoneCoverage, ClothingZones, Expressions,
    ForgeItems, Head, HeadError, HeadItems, HeadMaterial, Look, LowerMorphSources,
    MAX_ANIMATION_VALUES, MAX_DNA_RIG_LEN, MountModelSource, NpcHead, PartOrigin, Piece, Replaced,
    RigArchiveRead, ShapeArchiveSources, Wearable, WornMountOriginError, WornMountOrigins,
    WornMountSource, ZoneChunk, is_worn_type,
};
#[cfg(feature = "verification")]
pub use armour::{FaceRotationComparison, StandaloneFaceRotationComparison};
pub use assembly::{
    Assembly, AssemblyOptions, CoveredBodyZones, MAX_ASSEMBLY_DEPTH, MAX_ASSEMBLY_PARTS,
    MAX_ASSEMBLY_VERTICES, Part, Placement,
};
pub use attached::AttachedModel;
pub use bone_placement_source::BonePlacementSource;
pub use catalogue::{EntityCatalogue, EntityKind, EntitySummary};
pub use cdf_attachment_source::{CdfAttachmentField, CdfAttachmentSite};
pub use changes::{ChangeError, ChangedLoadout, LoadoutChanges, PortChange, ReplacementMismatch};
pub use chf_name_sources::{ChfNameContributions, ObservedChfNames};
pub use chf_names::{archive_names, archive_names_observed};
pub use compat::{AcceptedType, Incompatibility, ItemFacts, PortConstraints};
pub use container_ambiguity::ContainerAmbiguity;
pub use creature_animation::{
    CreatureAnimationClipSource, CreatureAnimationOwner, CreatureAnimationSourceReport,
    CreatureAnimations, CreatureClipValues, CreatureClips, creature_animation_values,
    creature_animations,
};
pub use entities::{ENTITY_TYPE, Entities};
pub use entity_clip_catalogue::{
    ClipArchiveSource, ClipDatabaseUnavailable, ClipSourceLink, ClipSourceSelection,
    EntityClipCatalogue, EntityClipRig, NamedCafTarget, discover_entity_clips,
    discover_entity_clips_using, discover_entity_clips_with,
};
pub use entity_glow::{
    EntityGlow, EntityGlowBindingError, EntityGlowLink, EntityGlowValues, GlowEffectKind,
    GlowSelection, GlowSubset, GlowSubsetMaterial,
};
pub use entity_interior::{EntityContainer, EntityInterior, INTERIOR_NODE};
pub use entity_rig_catalogue::{
    EntityRig, ModelRig, RigDefinition, RigFile, RigFileRead, RigInput, RigInputs, RigParameter,
    RigPlacement, discover_entity_rigs, discover_entity_rigs_using, discover_model_rig_using,
};
pub use error::{AssemblyError, EntityLookupError, LoadoutError};
pub use files::{ArchiveFiles, LoadoutFileError, LoadoutFiles, MAX_XML_LOADOUT_LEN};
pub use gear_placement_source::GearPlacementSource;
pub use gear_pose_sources::{
    DeployedGear, GearAnimationKey, GearKeyChannel, GearPoseInput, GearPoseSources,
};
pub use geometry::{
    Geometry, GeometrySource, GeometryVariant, PaletteRef, read_geometry_path,
    visit_geometry_sources,
};
pub use hologram::{HologramCamera, HologramCameraField, ObservedHologramCamera};
pub use interior::{
    ChildContainerPath, Interior, InteriorForge, InteriorLightHelper, InteriorLightHelperError,
    InteriorLightHelperFrame, InteriorLightHelperSource, InteriorLightPlacement, InteriorOptions,
    InteriorPart, InteriorPartKind, InteriorProgress, InteriorTilePort, InteriorWatch,
    MAX_INTERIOR_CONTAINERS, MAX_INTERIOR_DEPTH, MAX_INTERIOR_FILE_LEN, MAX_INTERIOR_PARTS,
    RoomLight, is_external_child_value,
};
#[cfg(feature = "verification")]
pub use interior_check::{
    AnimatedPart, ContainerFit, Hardpoint, HardpointFit, HardpointKind, InteriorFit, Misfit,
    ROOM_VOLUME_SHARE,
};
pub use issue::IssueKind;
pub use issue_record::Issue;
pub use item_offset_diagnostic::ItemOffsetDiagnostic;
pub use loadout_entry::LoadoutEntry;
pub use loadout_failure_path::LoadoutFailurePath;
pub use loadout_file_events::{LoadoutDocumentKind, LoadoutFileIdentity};
pub use loadout_file_observation::{LoadoutFileObservation, LoadoutFileOperationKey};
pub use loadout_file_read::LoadoutFileRead;
pub use loadout_file_source::LoadoutFileSource;
pub use loadout_path::{LoadoutPath, LoadoutPathObserver, LoadoutPathOperation, LoadoutSelection};
#[cfg(feature = "verification")]
pub use loadout_record_cache::LoadoutReadCounts;
pub use loadout_record_cache::{LoadoutRecordCache, LoadoutRecordReader};
pub use loadout_record_text::LoadoutRecordText;
pub use loadout_request::LoadoutRequest;
pub use loadout_xml::{LoadoutXmlDecoding, XmlLoadoutPathSite};
pub use loadout_xml_record_selector::LoadoutXmlRecordSelector;
pub use loadout_xml_use::LoadoutXmlClassUse;
pub use material_variant::{MaterialVariant, MaterialVariantSelection};
pub use merge::port_key;
pub use model_cache::{CachedModels, DEFAULT_MODEL_CACHE_BYTES, ModelCache};
pub use model_placement_sources::ModelPlacementInput;
pub use mount_diagnostic::MountDiagnostic;
pub use node_body::CharacterBody;
pub use object_containers::{ContainerSource, ObjectContainerRef};
pub use outfit::{Outfit, OutfitReport};
pub use p4kx_character as character;
pub use paint_port::{PaintPort, PaintPortMatch, PaintTagAncestry, PaintTagIndex};
pub use paint_provenance::{PaintAppearanceValues, PaintProvenance, PaintProvenanceError};
pub use palette::{
    ForgePalettes, PaletteFailure, PaletteProvider, PaletteRead, PaletteRecordSelection,
    PaletteRecords, PaletteSelection, PaletteSource,
};
pub use pick::LoadoutPicks;
pub use placement::offset_transform;
pub use port::{
    PortDefinition, PortDefinitionPosition, PortTransform, PortType, attachment_no_rotation,
};
pub use port_helper_selection::{
    PortHelperChoice, PortHelperObservation, PortHelperPath, PortHelperProblem,
    PortHelperSelection, PortHelperTagMatch,
};
pub use port_placement_origin::{PortPlacementField, PortPlacementSource};
pub use port_sub_helper::PortSubHelper;
pub use positioned_loadout::{PositionedLoadout, PositionedLoadoutNode};
pub use prefab::{
    MAX_PREFAB_DEPTH, MAX_PREFAB_ISSUES, MAX_PREFAB_LIBRARY_LEN, MAX_PREFAB_OBJECTS,
    MAX_PREFAB_VISITS, PrefabError, PrefabFile, PrefabGuidRemappingInstance, PrefabInstanceSource,
    PrefabIssue, PrefabIssueKind, PrefabIssueSource, PrefabLinkSource, PrefabLocation,
    PrefabLookupRoute, PrefabObjectLocation, PrefabResolutionSource, PrefabSelectionSource,
    PrefabSet, PrefabUnreadableEvidence, PrefabUnreadableSource, ResolvedObject, ResolvedPrefab,
};
pub use provider::{
    ArchiveModels, ModelFailure, ModelProvider, ProvidedAttachment, ProvidedModel,
    archive_entry_candidates,
};
pub use record_loadout_effect::{RecordLoadoutEffect, RecordPortSelection, RecordPortTarget};
pub use resolved_port_helper::PortHelperDiagnostic;
pub use resolver::LoadoutResolver;
pub use resolver_observation::{LoadoutReadEvent, LoadoutReadObserver};
pub use resolver_vehicle::read_observed_vehicle_tree;
pub use room_model_helper::RoomModelHelper;
pub use skeleton::{MAX_SKELETON_LEN, SkeletonProblem};
pub use soc_container_capture::{
    SocArchiveMember, SocCaptureError, SocChildInput, SocChildState, SocContainerCapture,
    SocContainerOccurrence, SocGeometryCandidateKind, SocGeometryReference, SocGeometryTarget,
    SocGeometryTier, SocLocationGridError, SocLocationGridSelection, SocLocationGridSource,
    SocMemberError, SocMemberSelection, SocMemberSelector, SocPhysicsVoxelTarget, SocStreamInput,
    resolve_soc_geometry_path,
};
pub use soc_entity_index::{SocEntityIndex, SocEntitySite, SocEntityTarget};
pub use soc_light_class::{SocLightClass, SocLightClassSelector, SocLightClassSource};
pub use soc_room_index::{SocRoomIndex, SocRoomTarget};
pub use soc_source_guid::SocSourceGuid;
pub use soc_tile_light_anchor::{SocTileLightAnchor, SocTileLightAnchorError};
pub use soc_tile_port_index::{SocTilePortIndex, SocTilePortSite, SocTilePortTarget};
pub use spec::LoadoutOrigin;
pub use spec::read_geometry;
pub use tree::{Attachment, EntityNode, PortNode, PortSource, Target, Unresolved};
pub use vehicle::{
    ElemOverride, GearRatio, LandingGear, LegacySuspension, ModificationReport, MovementModel,
    MovementPhysics, MovementSetting, OriginTally, PartKind, PartThreshold, PartialValue,
    PortVisibility, RunningGear, RunningGearNumber, RunningWheel, UnreadableValue, ValueOrigin,
    VehicleAggregateEvidence, VehicleAggregateIssue, VehicleAttributeEvidence,
    VehicleImplementation, VehicleItemPort, VehicleItemType, VehicleLightAttachment,
    VehicleLightPort, VehicleNumberDiagnostic, VehicleNumberUse, VehiclePart, VehiclePortSelection,
    VehicleStructureEvidence, VehicleSums, VehicleThresholdKind, VehicleThresholdUse,
    VehicleTotalFieldPresence, VehicleTotalFieldUse, VehicleTotalMetric, VehicleTotals,
    VehicleXmlSite, WheelSettings,
};
pub use world_box::{HULL_SLACK, WorldBox};
pub use xml_port_replacement::{XmlPortReplacement, XmlPortSelection};

/// The deepest element nesting of a vehicle implementation or patch file that is read; deeper
/// files are refused.
pub const MAX_XML_ELEMENT_DEPTH: usize = markup::MAX_ELEMENT_DEPTH;

/// The deepest chain of attached Entities below the root that is resolved; deeper attachments
/// are [`LoadoutError::TooDeep`].
pub const MAX_LOADOUT_DEPTH: usize = 32;

mod loadout_reference;
mod target_spec;
pub use loadout_reference::{LoadoutReference, LoadoutReferenceSelection};

mod item_classification;
pub use item_classification::ItemClassification;
mod loadout_class;
mod loadout_target_guid;
mod loadout_xml_attribute;
pub use loadout_class::{LoadoutClassName, LoadoutClassSelection};
pub use loadout_target_guid::LoadoutTargetGuid;
pub use loadout_xml_attribute::XmlLoadoutAttributeSite as XmlLoadoutClassSite;
