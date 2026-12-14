# Paired local and central flags establish origin in ordinary nested ZIPs

Decided for #1207. This extends [ADR 0357](0357-source-encryption-provenance-is-explicit-per-data-value.md)
with a separate positive declaration for a ZIP member in an opened Container.
The parent Archive, each intervening Container and every other input still
contribute their own encryption state.

An ordinary ZIP uses its own general-purpose flag words. The reader pairs
the central record with the local header at its declared offset during
Container admission. Both signatures must be standard, both flag words zero,
and the member name, compression method, CRC-32 and both sizes must agree.
The data must fit before the central directory and pass the Container extent
and overlap checks. Only Stored or Deflate members on disk zero are eligible.
The end record must place both the Archive and its directory on disk zero
and declare all entries on that disk. Neither header may have extra fields.
A central comment, a ZIP64 directory, a descriptor, missing declarations in the P4K
format or an unsupported layout cannot acquire this evidence.

Compare names byte for byte. One additional representation is supported
for relative member names. All central separators must be `/` and all local
separators must be `\`, with exactly the same nonempty components and case.
This exception excludes dot components, colons, control characters, mixed
separators and absolute paths. On LIVE Build 13220821 all 165 classified
shop metadata members use this representation. All passed keyless length
and CRC-32 checks with zero flags on both headers.

The supported extraction-version words are 10 and 20. They describe the
required extractor independently of the flag words. LIVE Build 13220821
uses local 10 with central 20 in all three main system descriptors.
The keyless verification probe read each Deflate stream to its declared
length and checked its CRC-32. The reader treats verification and encryption
as independent facts. A successful read alone gives no new marker, and
listing an Archive does not decompress its contents.

The Archive retains the local flags offset relative to the owning Container.
It keeps the central flags and original CIG or v2 declarations separately.
The optional `zipLocalFlagsOffset` on a full physical source records the
paired evidence. The absence of that field preserves the existing rules.
No declaration kind or state changes. Catalog schema version 3 and reduced
format version 1 retain their three marker values. Consumers use the
per-value result and admit only `false` where plain origin is required.
