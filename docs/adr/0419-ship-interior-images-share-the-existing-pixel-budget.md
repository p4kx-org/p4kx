# Ship interior images share the existing pixel budget

The textured GLB writer admits up to 1024 images per file. This amends the count
in ADR 0042 and ADR 0138. The aggregate pixel limit remains 2^29. Header checks,
decode limits, image sharing and colour map priority still apply.

The LIVE Javelin with the default Loadout, Interior enabled, detail level 0 and
texture mip 3 exhausts 512 image slots while pixel capacity remains. A higher
count permits the small maps of interior fixtures to travel with the hull.
A finite count also bounds the number of encoded image records for tiny textures.
An image exceeding either limit still produces a fallback report.
