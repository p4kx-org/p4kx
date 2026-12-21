# Interior panels and local fill

This amends ADR 0087. A planar source needs positive width, height and range.
An ambient source needs positive range. A missing shape stays a grouped
omission. An inactive source keeps its transform with zero intensity.

The Blender package carries these shapes in version 1.27. A rectangle spans
the local Y and Z axes and emits along +X. The package uses the same light
frame as a projector. Blender imports it as a rectangular area light. A
shadowless, softened point approximates the diffuse local fill. A global
world light would also illuminate the exterior.

GLB punctual lights have no extent or diffuse-only setting. A hemispherical
spot preserves the panel direction and a ranged point limits the fill.
The viewer instead uses the nearest point on the emitting face of a rectangle.
It bounds shading costs by selecting one panel and one fill per interior draw
from its own container, considering up to 256 neighbours per side along X.
This preview has no shadow or indirect lighting pass.
