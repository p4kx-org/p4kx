# Animations in `.caf`, `.aim` and `.dba` files

What the reader of `p4kx-model` assumes about the animation files and what the real Archives say
about it. The tests are `crates/p4kx-extraction/tests/real_archive/animations/` (`#[ignore]`d, run
with `P4KX_DATA_P4K`; no entry involved is encrypted, so they need no Archive key; they pass on
LIVE). Surveyed on 2026-10-21.

## What there is

| Files of LIVE | Count | Animations | Tracks | Keys |
|---|---|---|---|---|
| `.caf` | 54,148 | 54,148 | 7,589,974 | 489,309,827 |
| `.dba` | 548 | 15,910 | 1,383,250 | 71,194,388 |

All are `#ivo` files; none is encrypted. Every animation runs at 30 frames per second. The longest
`.caf` has 21,599 frames (12 minutes), the longest animation of a database 2,190. The largest
animation holds 425,242 keys, the largest database 6,751,431. 1,475 `.caf` files and 1,905
animations of databases are additive (see below). The five channels of the Archive hold the same
numbers within a few hundred files.

## Directional poses

The model and Character viewers and their GLB writers share one sampler. It accepts a target
in model coordinates or two angles in neutral aim space. Yaw is positive towards the left, pitch positive down.
Both default to zero. On the command line, for example,

```text
p4kx model glb Data.p4k Data/Objects/Actor/actor.chr --aim ready_aimposes --aim-yaw 30 --aim-pitch -15 --out ready.glb
```

The example paths are illustrative. Select a unique stem, file name or path registered
by the skeleton's sibling `.chrparams`. The selection uses the compiled poses from
`Data/Animations/DirectionalBlends.img`. The loose AIM file is unnecessary for sampling.
Registrations accept explicit paths and terminal wildcards. Relative paths use the
preceding `#filepath` in the same list. A recursive `*/*.aim` covers the base folder
and its descendants. Each listed joint needs a unique bone name and controller ID.
The viewer omits incompatible records. A missing or ambiguous explicit selection fails
before the GLB is opened. Timed clip counts and `--anim all` cover CAF and DBA only.

The image has one `#ivo` chunk of type `0x6B8DF259`, version `0x901`. Each length-prefixed
record starts with two words. Relative to the 256-byte path, the following offsets apply.

| Offset | Meaning |
|---|---|
| 256 | CRC-32 of the path relative to Data |
| 260 | Last source pose index as a float |
| 264 | CRC-32 of the lowercase aim or look token |
| 272 | Little-endian 128-bit mask in rotation order |
| 288 | Neutral orientation correction (XYZW), followed by a second quaternion at 304 |
| 320 | 17 × 9 row-major polar grid |
| 2156 | Pose count, extension count and a header word |
| 2168 | Counted local XYZW rotations and XYZ positions for each pose |

Grid nodes are 22.5° apart. The neutral node is column 8, row 4, counting from zero.
Clamp just inside the extreme angles by 0.01 radians. Each of the four surrounding nodes
supplies four byte indices and four signed 16-bit coefficients scaled by 8192. Combine
repeated indices and bilinearly weight the nodes. Invalid indices, non-unit coefficient
sums outside a tolerance of 0.001 and incompatible array counts disqualify the record.

The directional joint list defines the order of the rotations. Positions omit joints with
`Position="Excluded"`. Clear mask bits and `SkipInLookpose` on a look leave the base components
unchanged without changing the order. Blend quaternion components with their stored signs,
then normalise. Overrides replace the local component. Additive components use the
middle source pose as their reference, applying the rotation as
`base × inverse(middle) × sample` and the translation as `base + sample − middle`.
Sample the base at the current frame and use local bind values for missing components.

### Target tracking and overlays

Select a timed base with `--anim` and add `--aim-overlay` to export the original and a
combined clip. For example, to move a point from left to right while the actor walks,

```text
p4kx model glb Data.p4k Data/Objects/Actor/actor.chr --anim-from Data/Animations/Walk.caf --anim Walk --aim ready_aimposes --aim-overlay --aim-target=-2,4,1 --aim-target-end=2,4,2 --out walk.glb
```

Coordinates are metres in the model's source axes (X right, Y forward, Z up). The point
moves linearly with clip time. Omit the end to track a stationary point as the skeleton
moves. Use angles instead to hold a direction relative to the moving rig.

For each sample, compose the ancestor chains of `StartJoint` and `ParameterJoint` from
`DirectionalIK_Definition/Joints`. Use the middle pose for active override components
and the current animation elsewhere. Subtract the start position from the point, then
rotate into the frame given by the parameter rotation times the orientation correction.
Yaw is `atan2(-x, y)` and pitch is `atan2(-z, hypot(x, y))`. Vertical targets use zero
yaw, coincident targets zero for both angles. Missing reference joints or an invalid
correction disable tracking. Explicit angles remain available.

The viewer solves at playback time, including on seek. GLB stores ordinary local bone
keys at the source frame rate, including both endpoints. Channels outside the layer
keep their original keys. The target itself is a preview aid and is absent from the GLB.
The base must be a single non-additive timed clip with a matching controller. The last
frame must fit in 16 bits and the combined output must fit the animation key limit.
Without an overlay, a direction or fixed target produces one key per affected
component at zero seconds on the bind pose.

### Procedural tracking

Both stages are opt-in approximations. The files provide joint assignments, target
tracks and chain lengths. They do not specify the complete runtime solvers, animation
graph, weapon offsets, inertia, contacts or camera state. The exported motion is a
baked result in model space. It cannot respond to a new target after export.

1. With `--aim-smooth-ms 200`, initialise the two angles at frame zero with zero
   angular velocity. Damp yaw and pitch separately with a critically damped spring.
   The left and right limits of the grid can contain distinct poses. Move through
   the grid when crossing behind the actor. Limit the input error to 3600 degrees
   per second times the longer of the damping time and the current time step.
   With IK enabled, cap the yaw input error at half a turn so a rear crossing
   does not drive both the directional pose and the spine with a full turn.
   Advance on the source frame clock. Preview subframes interpolate the two
   surrounding filtered angles. Seeking backwards or changing the path replays
   from frame zero, so the result does not depend on the display refresh rate.
2. Sample the directional grid and layer its active channels over the base.
3. With `--aim-ik`, walk from the parameter joint towards the root by
   `AimAdjust.ParaJointNeckLength` and use the next `SpineLength` joints starting
   there. The parent of the chain stays fixed. Up to four passes turn the parameter
   joint's forward axis (+Y) towards the point. When smoothing is enabled, place
   the point along the filtered direction at its current distance from the neutral
   start bone. This keeps the correction from cancelling the intended lag.

   Share at most 60° of additional rotation across the spine, with at most 15°
   per bone across all passes. These are preview and export limits. They do not
   describe in-game joint constraints. Taper the correction towards zero at 180°
   where the turn axis becomes ambiguous. Recompute the sight position after
   each candidate turn. When the correction would overshoot, interpolate between
   the two directions of error. Halve a step that otherwise fails to improve
   alignment. Keep the best of up to four trials per pass and charge only that
   turn to the budget. Only AIM records with the whole spine active
   support this option. Large turns and nearby points can leave a residual angle.
4. For compatible three-segment arms, match the `IK1P` target with the `3BAS` limb
   and its `ADIKTarget` binding. The weight joint's local X, clamped to 0–1, blends
   the hand position and orientation towards the target. Rotate from the forearm
   back to the shoulder for up to eight passes, stopping within 0.5 mm. For a
   remaining gap within reach, use the two arm lengths to solve the elbow angle.
   A straight arm uses a perpendicular axis in the upper arm's local frame.
   Keep bone lengths unchanged. Missing or inactive chains and zero weights leave the local
   arm pose alone. Unreachable targets can leave a gap.

## Entity rig input discovery

Assembly's `discover_entity_rigs` visits a resolved Loadout's root, attached entities and landing
gear in declaration order. It retains original geometry selectors, CDF model references, the
selected physical skeleton and its primary chunk, and ordered animation parameter rows with
original positions. Repeated placements remain distinct even when they share one Archive Entry.
Each requested input distinguishes missing, ambiguous, key-required, wrong-key and other read
failure. Encryption is unknown for a request whose bytes could not be read, and follows the
observed input and its Archive ancestry after a successful read. Unread or invalid root inputs
leave child and gear discovery available.

The Rust `discover_entity_clips` API inventories CAF, AIM and DBA header declarations under the
resolved rig positions. Tracks-database links preserve the actual source read or why it could
not be selected. A folder directive links the physical CAF, AIM and DBA candidates in its subtree.
Candidates shared by different placements refer to the same inventoried Entry. A concrete CAF or AIM
alias resolves by its rooted path or its preceding folder in the same AnimationList. A relative
alias records the folder as a separate selector. Wildcards remain in the authored parameters.
Each folder orders candidates by their physical Archive Entry position. All requested folders
share a single directory scan.

The header inventory preserves the physical clip ordinal, original metadata bytes and DBA name,
independent timing, and each observed controller descriptor and encoding word. A malformed block
does not discard a separately readable metadata record. The inventory reads one Archive Entry at
a time without decoding animation key samples or generating a pose. The
`discover_entity_clips_with` variant polls a caller checkpoint during discovery, file streaming
and header interpretation. An interrupted inventory returns the checkpoint failure.

## Where the keys are

| Chunk | ID | Version | In |
|---|---|---|---|
| `AnimInfo` | `0x4733C6ED` | `0x901` | every `.caf` |
| `CafData` | `0xA9496CB5` | `0x900` | every `.caf` |
| `DbaData` | `0x194FBC50` | `0x900` | every `.dba` |
| `DbaMetadata` | `0xF7351608` | `0x901`, `0x902` | every `.dba` |

The reader reports `AnimationError::UnsupportedVersion` for other versions of these chunks.
Animations in the older `CrCh` container remain unsupported.

### Clip metadata

Select the layout by **chunk type and version**. A loose CAF has a single record.
A DBA starts with a little-endian `u32` count. The following offsets are relative to
the chunk payload. Each NUL-terminated name belongs to the record at the same ordinal.

| Chunk | First record | Bytes per record | First name |
|---|---:|---:|---|
| CAF `AnimInfo` 0x901 | 0 | 48 | Use the file path |
| AIM `0x1BBC4103` 0x901 | 0 | 16 | Use the file path |
| DBA `DbaMetadata` 0x901 | 4 | 44 | `4 + 44 × count` |
| DBA `DbaMetadata` 0x902 | 8 | 48 | `8 + 48 × count` |

The loose AIM header ends after the last frame at byte offset 12. Its first 16 bytes use
the DBA 0x901 offsets below. Its `0xF5C6EB5B` chunk at version 0x900 contains a `#caf`
controller block. These type IDs have other meanings in model files. Only loose AIM
discovery and Media export interpret them as animation chunks. Directional sampling uses the image and
the registered skeleton as described above.

The short DBA layout has no alignment gap before the names. The following offsets are
relative to each record. The reader rejects a zero frame rate. It retains the pose bytes
without applying a start pose to the keys.

| Field | Bytes | DBA 0x901 | CAF 0x901 or DBA 0x902 |
|---|---:|---:|---:|
| Flags, bit 0 additive | 4 | 0 | 0 |
| Frames per second | 2 | 4 | 4 |
| Controller count | 2 | 6 | 6 |
| Retained intermediate words | variable | 8–11 | 8–15 |
| End frame | 4 | 12 | 16 |
| Start rotation, XYZW | 16 | 16 | 20 |
| Start translation, XYZ | 12 | 32 | 36 |

`AnimationMetadata::bytes()` borrows the exact record as `&[u8]`.
`AnimationSourceHeader::metadata_bytes` owns a `Box<[u8]>`. Callers that require a fixed
array must check the length. Use `AnimationSourceHeader::timing_coordinates` for the
original flags, frame rate and end frame intervals in the decoded Entry. The short
layout has synthetic coverage. The measurements below refer to the longer layout. In the first sample all 592 end frames matched the
last key and controller counts matched the block headers. Clip names use the path stem.

The flag bit 0 marks the additive animations: the 18 of the 11 databases of `male_v7\weapons\no_weapon` in the first sample
(`..._add.caf`, `..._additive.caf`) have first rotations that lie a median 0.00 to 0.21 rad from the identity and 0.4 to 3.1 rad
from the bind pose, while the 489 others lie 0.2 to 0.3 rad from the bind pose and 0.4 to 1.2 rad from the identity. The keys are
additive deltas. The engine's runtime base and composition remain unresolved. Treating the keys as local poses
distorts the skeleton in a viewer. The export skips these clips unless they are named and reports the reason
"additive animation — needs a base animation". A named clip exports its stored keys with the diagnostic
that playback requires a base. [ADR-0157](adr/0157-model-info-lists-animations-from-their-headers-and-additive-ones-stay-uncomposed.md)

### Blocks and controllers

A `.caf` `CafData` chunk starts with one block, a `.dba` `DbaData` chunk with a `u32` (its size
less 4 or so; the reader ignores it) and then one block per animation, back to back, followed by
**one pool of keys** for all of them. A block is

| Offset | Size | Field |
|---|---|---|
| 0 | 4 | `#caf` or `#dba` |
| 4 | 2 | number of controllers *n* |
| 6 | 2 | `0xFFFF` (`.caf`) or `0xAA55` (`.dba`) |
| 8 | 4 | a size that hints at the pool and is not a stride |
| 12 | 4 *n* | controller IDs |
| 12 + 4 *n* | 24 *n* | controller entries |

A controller entry is two halves of 12 bytes, rotations then translations: `u16` key count, `u16`
format (low byte the time format, high byte the key format), `u32` offset of the times, `u32`
offset of the keys. **Offsets are relative to the start of the controller entry** and point into
the pool, which times of several controllers may share. A half with a count of 0 is empty; the
reader drops a controller without any keys.

The second block of `getup.dba` starts 4,100 bytes after the first although the first declares a
size of 72,288, which shows that the size is no stride. The `u32` at the start of its `DbaData` is 438,545 against a
span of 438,552 bytes by the chunk table (the distance to the next chunk).

### Key times

The low byte of the format is `0x40` plus 0, 1 or 2:

| Code | Times |
|---|---|
| `0x40` | one byte per key |
| `0x41` | one `u16` per key |
| `0x42` | `u16` first frame, `u16` last frame, then a bitmap of last − first + 1 bits, least significant bit first, padded to 32 bits; a set bit is a key |

Frames count from the start of the animation and are strictly increasing in every track of the
Archives (the reader refuses a track that does not increase, and a bitmap that marks another number
of frames than the track has keys). Seconds are the frame over the frame rate of the record.

### Rotations

| Code | Keys |
|---|---|
| `0x80` | four `f32` `x, y, z, w` (18,608 controllers) |
| `0x82` | 48 bits, small tree (8,442,432 controllers) |
| `0x83` | 64 bits, small tree (207 controllers, all in `.dba` databases of vehicle and reload animations) |

A small tree stores three of the four components of a unit quaternion, the omitted one being the
largest in magnitude; it is rebuilt as positive (the quaternion or its negation, which is the same
rotation). Each stored component is
an unsigned integer over ±1/√2, `(step / max − ½) · √2`. The three components are stored in
ascending order of `x, y, z, w` without the omitted one, from the low bits up; the two bits above
the components give the index of the omitted one:

| Code | Component bits | Unused | Index of the omitted component |
|---|---|---|---|
| `0x82` | 15, 15, 15 (bits 0 to 44) | bit 45 | bits 46 and 47 |
| `0x83` | 21, 21, 20 (bits 0 to 61) | none | bits 62 and 63 |

How this was found out (the formats are not documented by the tools the issue lists): for `0x82` the
mean angle between consecutive keys of 2.5 million keys is 0.031 rad with this layout and at best
0.064 rad with the alternatives (index in bits 45 and 46, descending order, …); bit 45 is 0 in
all of them. For `0x83` the layouts with 20 or 21 bits for all three components, the index in bits
60 and 61 or 63 and 62, and every permutation of the widths 21, 21, 20 were tried on the 5,065
rotations of `male_v7/vehicles/grin.dba`; this one gives 0.015 rad between consecutive keys and 0.065 rad
median distance of the first key from the bind pose of `bhm_skeleton_v7.chr`, the next best 0.030 and
0.76. StarBreaker decodes unknown rotation formats as small tree 48 without a word; the reader
reports them (`CorruptAnimation::UnknownFormat`) instead. A key is normalised, and a key whose
dot product with the previous one is negative is negated, so interpolating takes the short way
(`q` and `−q` are the same rotation). About 0.5 % of the consecutive keys of `0x82` rotations jump
by more than 0.35 rad per frame; these are cuts in the data, not decode errors.

### Headers only

`AnimationHeader::read_caf` and `DbaHeaders::read` read the record, the block headers and the
controller entries and decode no key (ADR-0157). They give the name, path, frame rate, end frame,
additive flag, the controller IDs of the tracks with keys and the number of keys they declare;
`p4kx model info` lists animations with them. On all 70,058 animations of LIVE they agree with the
decoded animations in every one of these fields and in the duration (end frame over frame rate).
An unknown key format shows only when the keys are decoded.

### Translations

| Code | Keys |
|---|---|
| `0xC0` | three `f32` per key (900,276 controllers) |
| `0xC1` | 24-byte header, then three `u16` per key, interleaved (1,457,403) |
| `0xC2` | 24-byte header, then one array of `u16` per axis whose scale is not `FLT_MAX` (1,998,510) |

The header is a scale and an offset per axis, six `f32`; a value is `u16 · scale + offset`. In
`0xC2` an axis with the scale `f32::MAX` is constant at its offset and has no array (of 4,843
`0xC2` controllers in a sample of 135 files 3,684 had no varying axis, 880 had one and 279 had two, none had three;
all 24,332 `0xC1` controllers of the sample had three). The reader also treats such an axis of
`0xC1` as constant.

### Absolute keys, controller IDs

All rotations and translations are **absolute** and relative to the parent bone, like `Bone::relative`:
the first rotations of 547 animations of the male character (64,287 tracks) lie a median 0.225 rad from the
bind pose and the first translations a median 20 mm from it (6.5 mm for the standing idles; the
rest hold weapon poses); a delta would lie at the identity and at the origin. This contradicts
older notes that call positions deltas.

The controller ID of a track is the CRC-32 (IEEE, as `crc32fast::hash`) of the bone's name **as
the file spells it**, with its case: it equals `Bone::controller_id` for all 59,770 bones of the 2,566 files that read (the 566
`.chr` and the first 2,000 `.cga` files); 0 differ. Cryengine-Converter describes the
hash of the lower-case name; that fits only the 2 of 220 bones of `bhm_skeleton_v7.chr` whose names
are lower-case anyway. 100 % of the tracks of the 547 animations bind to a bone of the male
skeleton; the unbound ones of an animation belong to bones of other skeletons (face bones of the
same database, props).

## Beyond the chunk span (#273)

The `#ivo` chunk table has no sizes, so `ChunkFile::chunk_data` stops at the next chunk's offset.
A shared `.dba` key pool can follow that span. In the 548 databases of LIVE (the same on the
other four channels) **no** controller's time or key offset lies behind the end of the span of
`DbaData` (the keys are in the chunk, `DbaData` before `DbaMetadata`), and none lies behind the end of the file.

Metadata and controller tables must fit inside their own chunks. Even a database with
zero clips requires the four-byte `DbaData` prefix when reading controller data. The
metadata-only iterator can still read `DbaMetadata` independently.

Only key and time offsets can reach beyond the data chunk. The reader bounds these
offsets against the remaining file bytes (`ChunkFile::chunk_data_to_end`).
The test fixture `TestDba::pool_after_metadata` places the pool after the metadata chunk.

## What the reader refuses

A frame rate of zero, a block whose signature is not `#caf` or `#dba`, a block or key array that
reaches past the data, key times that do not increase, a bitmap whose set bits are not the key
count, a quaternion without length or a value that is not finite, a rotation, position or time
format it does not know, a database whose metadata lists more animations than it has bytes for or
whose names are fewer than its animations. An animation of a database that is refused is skipped
and reported; the others are read (`Dba::skipped`). The reader caps the keys one animation may
declare at 4,194,304 (the largest in the Archives has 425,242) and those of a database at
16,777,216 (6,751,431), counted from the controllers' headers before anything is allocated.
Reading all 54,148 `.caf` files and the 548 databases takes about 11 seconds on the development machine.

## glTF

See ADR-0046.
