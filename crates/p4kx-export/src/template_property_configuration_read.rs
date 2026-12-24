// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use p4kx_extraction::DecimalU64;

use crate::catalog_read::original::{OriginalValueEdge, OriginalValueFact};
use crate::mission_flow_owner::{FlowOwnerKind, MissionFlowOwnerRef};
use crate::source_value_catalog::SourceValueRef;
use crate::template_configuration::{
    DeclarationOutput, MissionPropertyConfiguration, MissionPropertyRef, PropertySelection,
};
use crate::template_objective_plan::TemplateObjectiveSelection;
use crate::template_source_members::TemplateMembers;
use crate::template_source_refs::DeclarationBinding;
use crate::{CatalogError, ExportAccountingError};

pub(crate) fn read<'scope, 'read, 'source>(
    members: &TemplateMembers<'_, 'scope, 'read, 'source>,
    objectives: &[TemplateObjectiveSelection<'_, 'scope, 'read, 'source>],
    kind: FlowOwnerKind,
) -> Result<(Vec<MissionPropertyConfiguration>, Vec<MissionPropertyRef>), CatalogError> {
    let output = if members.fields().collects_evidence() {
        DeclarationOutput::Both
    } else {
        DeclarationOutput::Links
    };
    project(members, objectives, kind, output)
}

pub(crate) fn project<'scope, 'read, 'source>(
    members: &TemplateMembers<'_, 'scope, 'read, 'source>,
    objectives: &[TemplateObjectiveSelection<'_, 'scope, 'read, 'source>],
    kind: FlowOwnerKind,
    output: DeclarationOutput,
) -> Result<(Vec<MissionPropertyConfiguration>, Vec<MissionPropertyRef>), CatalogError> {
    let capacity = objectives.len().saturating_add(1);
    let mut declarations = PropertyDeclarations {
        owner: MissionFlowOwnerRef::read(members.fields(), kind)?,
        output,
        rows: Vec::with_capacity(if output.rows() { capacity } else { 0 }),
        links: Vec::with_capacity(if output.links() { capacity } else { 0 }),
    };
    declarations.read(members, None, kind.properties(), true)?;
    for objective in objectives {
        declarations.read(
            members,
            Some(objective.fact),
            "properties",
            objective.selected,
        )?;
    }
    Ok((declarations.rows, declarations.links))
}

struct PropertyDeclarations {
    owner: MissionFlowOwnerRef,
    output: DeclarationOutput,
    rows: Vec<MissionPropertyConfiguration>,
    links: Vec<MissionPropertyRef>,
}

impl PropertyDeclarations {
    fn read<'scope, 'read, 'source>(
        &mut self,
        members: &TemplateMembers<'_, 'scope, 'read, 'source>,
        owner: Option<&OriginalValueFact<'scope, 'read, 'source>>,
        name: &str,
        selected_owner: bool,
    ) -> Result<(), CatalogError> {
        let fields = members.fields();
        let declarations = fields.declarations(owner, name)?;
        let objective_ref = || owner.map(|fact| members.value_ref(fact)).transpose();
        if declarations.is_empty() {
            let objective = objective_ref()?;
            let binding = DeclarationBinding::Absent {
                origin: fields.absent(owner)?,
            };
            self.push(
                objective,
                None,
                binding,
                PropertySelection::Absent,
                Vec::new(),
            );
            return Ok(());
        }
        for (index, declaration) in declarations.into_iter().enumerate() {
            let OriginalValueEdge::Field { ordinal } = declaration.edge() else {
                return Err(ExportAccountingError::ConflictingSourceDatum.into());
            };
            let values = if owner.is_some()
                && matches!(declaration.value(), p4kx_extraction::Value::Struct(_))
            {
                vec![declaration]
            } else {
                fields.structs(declaration)?
            };
            let empty = values.is_empty();
            let properties = self
                .output
                .references(values.into_iter().map(|fact| members.value_ref(fact)))?;
            let selection = match (selected_owner, index, empty) {
                (false, _, _) => PropertySelection::ShadowedObjective,
                (true, 0, true) => PropertySelection::NoStruct,
                (true, 0, false) => PropertySelection::Selected,
                (true, _, _) => PropertySelection::ShadowedDeclaration,
            };
            let objective = objective_ref()?;
            let binding = DeclarationBinding::Present {
                field: members.field_ref(declaration)?,
            };
            self.push(
                objective,
                Some(DecimalU64::new(ordinal)),
                binding,
                selection,
                properties,
            );
        }
        Ok(())
    }

    fn push(
        &mut self,
        owner_objective: Option<SourceValueRef>,
        declaration_index: Option<DecimalU64>,
        declaration: DeclarationBinding,
        selection: PropertySelection,
        properties: Vec<SourceValueRef>,
    ) {
        if self.output.rows() {
            self.rows.push(MissionPropertyConfiguration {
                owner: self.owner.clone(),
                owner_objective,
                declaration_index,
                declaration,
                selection,
                properties,
            });
        }
        if self.output.links() {
            self.links.push(MissionPropertyRef {
                owner: self.owner.clone(),
                owner_objective,
                declaration_index,
            });
        }
    }
}
