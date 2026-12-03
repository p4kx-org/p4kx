// SPDX-License-Identifier: MIT OR Apache-2.0
// SPDX-FileCopyrightText: 2026 the P4KX contributors

const CENTRAL: [u8; 4] = [0x50, 0x4b, 0x01, 0x02];
const ZIP64_END: [u8; 4] = [0x50, 0x4b, 0x06, 0x06];

pub(crate) fn remove_directory_record_and_end(
    bytes: &mut Vec<u8>,
) -> Result<(), Box<dyn std::error::Error>> {
    let central: Vec<_> = bytes
        .windows(CENTRAL.len())
        .enumerate()
        .filter_map(|(index, value)| (value == CENTRAL).then_some(index))
        .collect();
    assert!(central.len() >= 2, "the fixture retains a directory record");
    let missing = *central.last().ok_or("last central record")?;
    bytes
        .get_mut(missing..missing + CENTRAL.len())
        .ok_or("central signature")?
        .fill(0);
    let end = bytes
        .windows(ZIP64_END.len())
        .rposition(|value| value == ZIP64_END)
        .ok_or("ZIP64 end")?;
    bytes.truncate(end);
    Ok(())
}
