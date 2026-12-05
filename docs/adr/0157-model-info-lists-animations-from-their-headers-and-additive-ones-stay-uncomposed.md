# `model info` lists animations from their headers, and additive ones stay uncomposed

Decided for issue #386. Follows up ADR-0046 and ADR-0151.

`p4kx model info` read every `.caf` and `.dba` in the model's folders and decoded every key,
only to print names, durations and counts. #386 asked to list from the headers and to say whether
additive animations can be composed onto a base.

## Decision

- **Header listing.** `AnimationListing` (`p4kx-extraction`) is what `AnimationSet` is for
  `AnimationChoice::All`, with `AnimationHeader` in place of `Animation`: name, path, frame rate,
  end frame, additive flag, the controller IDs of the tracks that have keys, and the number of
  keys they declare. `AnimationHeader::read_caf` and `DbaHeaders::read` read the record, the block
  headers and the controller entries and decode no key. They apply the same limits as the
  decoders (frame rate, signatures, bounds, the key budgets), so a file that fails there fails
  in both. `p4kx model info` (text and `--json`) uses it; the MCP tools and the GUI keep their
  own reads. The selection (folders, `--anim-from`, additive ones listed as unread) is the one
  code path of `AnimationSet`, generic over what a file loads to.
- **What the listing does not notice.** An animation whose keys the decoder refuses (an unknown
  key format) is listed from its header and skipped only when it is decoded for an export. The
  duration is the end frame over the frame rate; the full read takes the later of the end frame
  and the last key, and in the 70,058 animations of LIVE both are equal
  (`every_header_of_the_archive_agrees_with_the_decoded_animation`).
- **Where the cost was.** Before the change a call of `AnimationSet::from_archive` took 105 to
  120 ms on LIVE for every model, also for a folder without an animation, and 7 files or 52 files
  made no difference: the folder lookup normalised and compared the path of every Entry of the
  Archive on one thread. It now compares the folder in place, case-insensitively and without
  allocating, over the Entries in parallel, and takes 4 to 7 ms. The decoding of a folder's files
  is about 1 ms; the header listing saves that and the memory of the keys, which only matters for
  a database of thousands of animations named with `--anim-from`.
- **Checker.** The testkit's GLB checker compares the `min` and `max` of the key times with the
  first and last time (the claim of ADR-0046), not only that they exist.
- **Additive animations stay uncomposed.** ADR-0046 still holds: they are written only when
  named, with the note that the pose needs a base. Rotation composition requires an observed
  base pose, the time and weight of the additive frame and the order of the product.
  The installed MotionIdle option below binds a base clip and an additive clip to one
  authored plan. The sampled source keys distinguish two possible products. A runtime
  reference must determine which product the game applies to this plan.

## v0.5.0 acceptance

The accepted scope for #668 delivers CAF/DBA source data, including additive
flags, timing, controller declarations and decoded channel samples with their
original encoding intervals. A named additive clip still exports its stored
keys with a diagnostic that playback requires a base. The MotionIdle evidence
below binds two clips in an authored Preview context. Gameplay base and frame
selection, effective layer weight and multiplication order remain unresolved.
[Animation source export](../media-animation-source.md)

## Scoped installed source check

LIVE `13220821` and PTU `13260598` each supplied the original controller and
Mannequin animation database at uniquely admitted physical entries. The LIVE
payloads matched the retained CRC-verified copies. The PTU extraction verified
the CRC of both current entries and read 185,457 decoded bytes. The Archive stamps
and manifest digests were stable across the checks.

The animation database was byte-identical across Builds. Both controllers named
the same fragment-definition selector and scope. The matching scope carried two
alternative fragments, each with one direct animation layer, one named clip and one
blend declaration. A direct base clip remains unidentified in the inspected
declarations. Binding the scope to a physical rig and its owning DBA or CAF, and
discriminating the composition order in an observed pose, still require
independent runtime evidence.

The retained original payloads also contain a separate fragment outside that
single-layer scope. Re-decoding the byte-identical databases found 64 options
per Build. Exactly one option declared two direct animation layers with
different named clips and two blend declarations. Both original controllers
resolve the fragment to a declared scope. Its layer declarations provide no
additive flag or explicit base selector. The scope and context definitions
supply no physical rig or clip path. The option identifies a source candidate
for binding to a rig and original clip headers before comparing a game pose.

On LIVE 13220821 two original Mannequin Preview setups bind the same controller
and root ADB to two physical rig entries across two of the relevant contexts.
The verified root ADB has one original SubADB link to the candidate database
and explicitly admits the selected fragment. This establishes the authored
editor setup for those contexts. Gameplay can bind the contexts separately.

The adjacent CHRPARAMS files do not explicitly name either candidate clip or
include another CHRPARAMS. An exact basename lookup under their CAF masks
found no loose entry and no matching path field in the verified 0x902 CAF
image. The same-build track-database survey CRC-verified all 181 entries
reached by the two files' literal selectors and observed Archive glob matches.
Neither exact alias stem occurs among the 6,452 metadata names. The survey
reads no controller blocks or keyframes. Runtime alias resolution, base
selection and multiplication order remain unresolved.

An additional directory pass on the same installed LIVE Build checked the two
exact alias stems in the adjoining Rig CHRPARAMS folders for the authored
`.aim`, `.bspace` and `.comb` families. It found no matching Entries. That
pass used the original names and verified the Archive and manifest stamps
before and after the read.

## LIVE MotionIdle comparison

On LIVE 13220821 the original animation database
`Data/Animations/Mannequin/ADB/Players/playerMotionAnims.adb` matched the
retained candidate byte for byte after physical Entry and CRC verification.
The selected `MotionIdle` option names
`stocked_alerted_stand_idle_turn360_raised` in the lower layer and
`nw_neutral_stand_foot_shuffle_03_add` in the upper layer. The original
clip headers in the two verified LIVE DBA files identify the lower clip
as ordinary and the upper clip as additive. The upper declaration has
zero speed and weight. The manual animation controller takes the upper
layer's playback time and weight from `ShuffleTime` and `ShuffleWeight`
on scope layer 1.

The retained `playerAnims.adb` contains one direct SubADB link to the
Motion database and one `MotionIdle` FragmentID selector under that link.
All twelve scope terms for `MotionIdle` in the same-build
`playerControllerDefs.xml` resolve to `Char3P`. The two Preview documents
`Human_Player_Preview.xml` and `Human_Female_Player_Preview.xml` each name
one enabled `Player` context in `Char3P`, the same root ADB and a model
selector that matches a single physical directory entry. These selectors
identify `bhm_skeleton_v7.chr` and `bhf_skeleton_v2.chr` as authored Preview
rigs. Both original rig files were read with CRC verification and each
contains 220 bones. Controller `B328DB12` names `RightFoot_CADIKTarget`
at original bone index 31 with parent index 0 in both rigs. Its bind
translations differ between the rigs. This identifies the comparison
controller in both authored Preview contexts. Full clip binding and the
actor's runtime rig selection remain unresolved.

The two named clips share 29 rotation controllers. Across 307 pairs
of jointly stored rotation keys at the same source frame, the largest
angle between the two quaternion products at unit weight was 4.88°
at source frame 23 on controller `B328DB12`. This comparison nominates
a discriminating source frame. A runtime reference still needs the bound
actor rig, actual base time, `ShuffleTime` and a nonzero `ShuffleWeight`.

In both Preview rigs, `RightFoot` is bone 85 with parent 80. The parent
chain contains no `RightFoot_CADIKTarget` at bone 31. Using a rendered foot
to observe the Target's rotation requires a verified rig or IK link.

A local projection of the two named clips matched the 307 original frame
pairs exactly by source time and matched all 29 joint paths to both Preview
rigs. The `Hips` track separates the two product orders by 2.5672° at source
frame 7 and by more than 1.5° at source frames 4 and 11. These comparisons use
unit upper weight. A runtime comparison needs the actual base phase, upper
phase and weight, plus a verified observable relationship to the joint. The
private numerical receipt SHA-256 was
`eae0ef08f67fc77a765f9304f1b9ba28fcb4324540a16a28115e39f1988c6292`.

### Generic player body and measured skin displacement

On LIVE 13220821, the `player_human_male_generic` and
`player_human_female_generic` actor Records both name `playerControllerDefs.xml`
and `playerAnims.adb` and select their respective Preview skeletons.
Their default loadout, `generic_body_protos_head.xml`, equips `body_01` on
`Body_ItemPort`. The port accepts a skinned `Char_Body` item. The body Record
selects `m_body.skin` for the male tag and `f_body.skin` for the female tag.
The separate `player` Record refers to an empty base loadout.

In a same-build male body GLB, all 220 joint paths and local bind transforms
matched the clip rig. Of the 12,356 indexed body vertices, 1,700 had positive
weight directly on `Hips` and 1,343 directly on `Spine3`.
At source frame 7 and unit upper weight, applying the two rotation products
to `Hips` alone moved corresponding vertices apart by up to 43.56 mm
(median 20.75 mm). Applying the products to `Spine3` alone gave a maximum
of 1.93 mm. Each comparison kept the other joints and all translations in
bind pose. Blender 5.2.5 LTS independently reproduced all indexed vertex
positions across seven diagnostic poses within 0.87 micrometres.

This identifies a measurable surface on the declared generic male body.
The actor actually instantiated, the active option, both clip phases,
the upper weight and the product order in gameplay remain unresolved.

## Consequences

- `AnimationInfo` has public fields and is `#[non_exhaustive]`; `ModelInfo::of_listing` takes the
  listing, `ModelInfo::of` the set.
- The error chain of an unreadable animation file names the file once
  (`cannot read the animation file`, then the cause).
