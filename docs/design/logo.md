# The P4KX logo

Keep the data brackets and X from ADR-0075 at their original proportions.
[ADR-0426](../adr/0426-product-mark-colours.md) fixes the colours across all profiles.

Files: [`p4kx-logo.svg`](p4kx-logo.svg) (tile), [`p4kx-mark.svg`](p4kx-mark.svg) (mark),
[`p4kx-logo.png`](p4kx-logo.png) (tile, 512 px), [`p4kx-social-preview.png`](p4kx-social-preview.png)
(1280 x 640, for the repository settings) and `crates/p4kx-gui/assets/p4kx.ico` (tile at 16, 24,
32, 48, 64 and 256 px, embedded in `p4kx-gui.exe`, `p4kx.exe` and the installer).

## Geometry

A 130 x 130 unit square. `p4kx_gui::theme::logo` rasterises exactly this.

| Part | Drawing | Colour |
| --- | --- | --- |
| Tile | rounded square, `rx` 24 | `BRAND_TILE` `#3C1F66` |
| Left bracket | `M42,30 H28 V100 H42`, stroke 9, mitred joins, no fill | `WHITE` `#FFFFFF` |
| Right bracket | `M88,30 H102 V100 H88`, stroke 9, mitred joins, no fill | `WHITE` `#FFFFFF` |
| X, back stroke | line (50,42) to (80,88), stroke 11, round caps | `BRAND_CROSS` `#B2EC5E` |
| X, front stroke | line (80,42) to (50,88), stroke 11, round caps, on top | `BRAND_CROSS` `#B2EC5E` |

The mark is the same drawing without the tile, on a transparent ground. The tile is the icon.

## Use

- **Tile:** window and taskbar icon, executables, installer, the README, avatars. It keeps the
  logo legible on a light or a dark ground.
- **Header** — use the transparent mark on dark surfaces and the tile on light surfaces.
  Both measure 32 points and leave 8 points before the wordmark.
- **Minimum size:** tile 16 px, mark 24 px.
- **Clear space:** at least the length of one bracket arm (14 units, about 11% of the side) on
  every side of the drawing.

## Do not

- Recolour any stroke, or use a colour that is not a `p4kx_gui::theme::palette` constant.
- Put the mark on a light ground; the white brackets vanish.
- Stretch, rotate, outline, shadow or animate the logo, or change the stroke widths.
- Draw the tile without its rounded corners.

## Project page and guides

P4KX is the product. LucWerk is the approved secondary sender on the
project page and in the [quick guide](../guide/README.md). Use the full
[dark-surface](lucwerk-dark.svg) or [light-surface](lucwerk-light.svg)
artwork with alternative text “LucWerk”. Keep the supplied Archivo outlines
and spacing intact. These identities remain with their owner. The permission
for P4KX does not grant endorsement of other products.

The social compositions use Noto Sans SemiBold and the dark Flieder workspace
palette. Keep one tenth of the shorter dimension clear. Use the
[wide preview](p4kx-social-preview.png), [square](p4kx-social-square.png)
or [portrait](p4kx-social-portrait.png) without cropping. The image alternative
is “P4KX”. Supply the purpose, date, action and destination in the post text.
Check the platform preview before sharing.

## Regenerating

The `.ico` and the PNG files are generated from the geometry and committed:

```powershell
$env:P4KX_WRITE_LOGO_ASSETS = '1'
try {
    cargo test --locked -p p4kx-gui --test it -- logo:: linux_platform::the_icon_set_is_the_rasterised_logo_at_every_size
} finally {
    Remove-Item Env:P4KX_WRITE_LOGO_ASSETS
}
```

The tests compare the Windows icon, PNG files and Linux icon set with the reference
geometry. Edit the two design SVGs by hand and check their paths and colours against
`p4kx_gui::theme::logo`. The social images require a graphics adapter. Their tests
check the mark, dimensions, clear space and background. Refresh the profile screenshots
and rebuild both [guide editions](../guide/README.md) when the artwork changes.
