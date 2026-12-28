// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

#[path = "archive_animation_path.rs"]
mod archive_animation_path;
#[path = "archive_layout_origins.rs"]
pub(crate) mod archive_layout_origins;
#[path = "canvas_bindings.rs"]
mod canvas_bindings;
#[path = "chunk_table_evidence.rs"]
mod chunk_table_evidence;
#[path = "default_material_receipt.rs"]
mod default_material_receipt;
#[path = "entity_material_effects.rs"]
mod entity_material_effects;
#[path = "entry_directory_origins.rs"]
mod entry_directory_origins;
#[path = "evidence_mode.rs"]
mod evidence;
#[path = "glb_mesh_origins.rs"]
mod glb_mesh_origins;
#[path = "glb_primitive_origins.rs"]
pub(crate) mod glb_primitive_origins;
#[path = "provenance_mode.rs"]
pub(crate) mod mode;
#[path = "model_archive_source.rs"]
mod model_archive_source;
#[path = "model_material_origins.rs"]
pub(crate) mod model_material_origins;
#[path = "observed_tag_tree.rs"]
mod observed_tag_tree;
#[path = "source_origin_applicability.rs"]
mod origin_applicability;
#[path = "record_export_provenance.rs"]
mod record_export_provenance;
#[path = "record_json_location.rs"]
mod record_json_location;
#[path = "record_subtree_origins.rs"]
mod record_subtree_origins;
#[path = "sourced_value_seed.rs"]
mod sourced_value_seed;
#[path = "xml_render_origins.rs"]
mod xml_render_origins;

pub use self::canvas_bindings::{
    BindingDeclarations, BindingValues, CanvasBindings, CanvasBindingsError, CanvasFields,
    StyleBindings, StyleFields, style_record_index,
};
pub use self::entity_material_effects::{
    EntityMaterialEffectValues, EntityMaterialEffects, EntityMaterialEffectsComponent,
    EntityMaterialEffectsError,
};
pub use self::evidence::{Assessment, EvidenceMode, EvidenceStatus};
pub use self::mode::ProvenanceMode;
pub use self::observed_tag_tree::{ObservedTagTree, TagPathOrigins};
pub use self::origin_applicability::OriginApplicability;
pub use self::record_export_provenance::{RecordExportProvenance, RecordExportProvenanceError};
pub use self::record_json_location::RecordJsonLocation;
pub use self::sourced_value_seed::SourcedValueSeed;
pub use self::xml_render_origins::{XmlRenderOrigin, XmlRenderOrigins};
pub use crate::animation_sources::{
    AnimationFlagRun, ArchiveAnimationAdmission, ArchiveAnimationRead, ArchiveAnimationValues,
    ArchiveClipEvidence, ArchiveModelAnimationSummary, ArchiveModelAnimations,
    ArchivePositionedAnimation, PositionedUnreadAnimation,
};
pub use crate::chunk_source::{ChunkDumpMode, ChunkDumpPayload, PreparedChunk};
pub use crate::cryxml_field_uses::CryXmlFieldUses;
pub use crate::field_origin::{FieldOrigin, SharedFieldOrigin};
pub use crate::field_origin_seed::FieldOriginSeed;
pub use crate::field_origins::{FieldOrigins, FieldOriginsError, FieldPathPool};
pub use crate::field_origins_seed::FieldOriginsSeed;
pub use crate::field_path::{FieldPath, FieldPathError};
pub use crate::field_path_seed::FieldPathSeed;
pub use crate::file_receipt::{
    DirectoryCommit, DirectoryReceipt, FilePublication, FileReceipt, StdoutReceipt,
};
pub use crate::model_textures::{ArchiveTextureReads, TextureTransferUses};
pub use crate::observed_file_origin::read_observed_file_limit;
pub use crate::origin_artifact::{OriginArtifactDigest, OriginArtifactName, OriginDigestWriter};
pub use crate::origin_companion::spool::{OriginCompanionSpool, StagedOriginCompanion};
pub use crate::origin_companion::{
    OriginArtifactBinding, OriginCompanionRow, OriginOggField, OriginOutputAddress, OriginWavField,
    OriginXmlField, SOURCE_ORIGIN_FORMAT, SOURCE_ORIGIN_VERSION, write_origin_companion,
};
pub use crate::origin_file_io::write_replacing_io_protected;
pub use crate::origin_reader_limits::OriginReaderLimits;
pub use crate::record_combined::{
    export_annotated_combined, export_annotated_combined_with_receipt, export_localized_combined,
};
pub use crate::record_export::export_annotated_record_xml_files;
pub use crate::record_export::{
    RecordExportSources, export_planned_record_json_files_with_origins,
    export_planned_record_xml_files_with_origins,
};
pub use crate::record_format::record_stream_input::RecordStreamInput;
pub use crate::record_format::record_stream_publication::{
    RecordStreamCommit, RecordStreamReceipt, publish_record_stream,
};
pub use crate::record_format::stream_fields::{RecordStreamRows, RecordStreamSpool};
pub use crate::source_details::{SourceCoordinateOmission, SourceDetails};
pub use crate::source_encryption_evidence::SourceDeclarationEvidence;
pub use crate::source_evidence_error::SourceEvidenceError;
pub use crate::source_inventory::{
    ArchiveDirectorySource, ArchiveEntryProof, ArchiveEntrySource, ArchiveFileSource, FileSource,
    PhysicalSource, PhysicalSourceKind, PhysicalSourceRef, SourceDeclarationKind,
    SourceEncryptionDeclaration, SourceEncryptionState, SourceInventory, SourceInventorySelection,
    SourceRecordFormat,
};
pub use crate::source_scope::{SourceInput, SourceScope};
pub use crate::source_use::{
    InputScope, SourceLocation, SourceUse, SourceUseDescription, SourceUseRef, SourceUseRole,
};
pub use crate::source_uses::{SourceInventoryFreezeError, SourceUses};
pub use crate::source_value::{SourceValue, SourceValueState, SourcedValue};
pub use crate::write::{ExtractedFileArtifact, RawEntryArtifact};
pub use crate::xml_receipt::{EmbeddedXml, XmlReceipt};

pub use archive_animation_path::{
    NamedCafSelector, NamedClipSelector, animation_bank_path_crc32, archive_animation_path,
};
pub use archive_layout_origins::{ArchiveLayoutOriginError, ArchiveLayoutOrigins};
pub(crate) use chunk_table_evidence::ChunkHeaderField;
pub use chunk_table_evidence::{ChunkEvidenceError, ChunkTableEvidence, ChunkTableRows};
pub use default_material_receipt::{
    DefaultMaterialContainer, DefaultMaterialReceipt, DefaultMaterialSource, DefaultMaterialState,
};
pub(crate) use entry_directory_origins::issues as entry_issue_origins;
pub use entry_directory_origins::{
    EntryDirectoryFact, EntryDirectoryOrigins, EntryDirectoryOriginsError, directory_path_uses,
};
pub use glb_mesh_origins::{FrozenGlbMeshOrigins, GlbMeshOrigins};
pub use model_archive_source::{ArchiveModelRead, ModelArchiveSource};
pub use model_material_origins::{
    ArchiveMaterialRead, ArchiveMaterialReads, MaterialArchiveOrigins, MaterialLayerOrigin,
};
pub use p4kx_archive::EncryptionFieldEvidence;
pub use p4kx_dataforge::{
    PositionedFields, PositionedRecord, PositionedReferenceSources, PositionedSources,
    PositionedValue, RecordJsonBytes, RecordJsonObserver, RecordJsonRecordField,
    RecordJsonReferenceMember, RecordJsonSource, RecordJsonUse, RecordJsonUseRole,
    RecordXmlHeaderMember, RecordXmlSite, RecordXmlSpan, RecordXmlValueMember,
};
pub use p4kx_gltf::{
    RiggedBufferSource, RiggedBufferView, RiggedGlbEmission, RiggedJsonAddress,
    RiggedMaterialEmission, RiggedMaterialTexture, RiggedPartEmission, TextureMaterialSource,
};
pub use p4kx_gltf::{TextureComponents, TextureReadUse};
