### Fixed

- Blender Solid view can use paint colours sampled during PNG package
  export. Export a fresh package and update the add-on to use these colours.
  The Pulse LX retains its macro texture on metallic panels and the Shiv
  uses the full reflection colour on bare metal.
- Blender applies the Carrack’s shared shading map to both paint layers.
  Solid view preserves paint under separate patterns and samples tinted
  Dragonfly panels with RGB-only diffuse images.
- Blender uses the authored detail strength and panel shading on
  Caterpillar, Ironclad Assault and Crusader exterior paint. Inactive
  detail maps no longer brighten ARGO and Star Runner paint.
- Blender Solid view weights sampled paint and wear by surface area.
  Small, densely triangulated patches no longer dominate the material
  colour, and alternating UV islands contribute to the preview.
