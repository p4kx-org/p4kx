// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

use std::error::Error;
use std::path::{Path, PathBuf};

use p4kx_testkit::{ArchiveBuilder, TestEntry};

use super::{PAINT_ALPHA_RED, SHIP_ALPHA, XML_DIR, builder, english, paint, ship};

pub(crate) const MODELS: [u128; 3] = [SHIP_ALPHA, SHIP_ALPHA + 1, SHIP_ALPHA + 2];
pub(crate) const FINISHES: [usize; 8] = [0, 0, 1, 1, 1, 2, 2, 2];
pub(crate) const FIRST: u128 = PAINT_ALPHA_RED;

pub(crate) fn write(dir: &Path, shared: bool) -> Result<PathBuf, Box<dyn Error>> {
    let tags = if shared {
        ["Paint_Family"; 3]
    } else {
        ["Paint_A", "Paint_B", "Paint_C"]
    };
    let mut archive = ArchiveBuilder::new().entry(english());
    let mut data = builder();
    for (index, (guid, tag)) in MODELS.into_iter().zip(tags).enumerate() {
        let class = format!("ACAS_Rover{index}");
        let xml = format!("Scripts/Entities/Vehicles/Implementations/Xml/{class}.xml");
        let flags = if shared && index == 1 {
            ""
        } else {
            "$editable"
        };
        let contents = format!(
            r#"<Vehicle><Parts><Part class="ItemPort" name="hardpoint_paint">
            <ItemPort id="modPaint" portTags="{tag}" requiredTags="{tag}" flags="{flags}">
                <Types><Type type="Paints"/></Types>
            </ItemPort></Part></Parts></Vehicle>"#
        );
        data = data.record(ship(guid, &class, &xml, "", Vec::new()));
        archive = archive.entry(TestEntry::zstd(
            format!("{XML_DIR}{class}.xml"),
            contents.as_bytes(),
        ));
    }
    for (index, model) in FINISHES.into_iter().enumerate() {
        let &tag = tags.get(model).ok_or("paint references an unknown model")?;
        let selector = if shared && index == 0 {
            "@Paint_Reassigned".to_owned()
        } else {
            format!("@Finish_{index}")
        };
        data = data.record(paint(
            FIRST + index as u128,
            &format!("paint_finish_{index}"),
            &format!("{tag} {selector}"),
            tag,
        ));
    }
    data = data.record(paint(FIRST + 8, "paint_family_template", tags[0], tags[0]));
    let path = dir.join("Data.p4k");
    archive
        .entry(TestEntry::zstd("Data/Game2.dcb", data.build()).encrypted())
        .write_to(&path)?;
    Ok(path)
}
