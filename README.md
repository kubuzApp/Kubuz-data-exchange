# Kubuz data exchange

File formats written from the Kubuz kernel's **exact-geometry view**. Today
that is STEP (ISO 10303-21, AP214) of the folded parts, DXF (R12) flat
patterns of the sheet blanks, and a PDF/A dossier of ISO detail drawings,
one sheet per blank. More formats come as the CPQ needs them.

The kernel knows sheet metal: it turns a programme into exact faces (planes,
cylinders, cones, tori, ruled spline strips) and edges (lines, circles, cubic
splines),
with shared vertices and each part's pose. That is the view. This repo makes
**files and technical drawings from the exact view**: it never models a part
itself, it reads what the kernel wrote. Nothing runs on a server; it is one
Rust crate, also built as WebAssembly for the browser.

The file writers are the small part. STEP (`src/step/`) maps the view one
to one onto AP214 entities and writes the parts as an assembly tree; DXF
(`src/dxf/`) writes each flat blank's outline, holes and bend lines. Most
of the crate (about 17,000 of its 21,000 lines, tests left out) is the
drawing dossier in `src/drawing/`, which does real drafting work on the
view:

- **projection and hidden lines**: orthographic views with hidden edges
  found per face (`project.rs`) and the isometric and assembly pictures
  of placed parts (`iso.rs`);
- **sections** through the folded part from the blank and its bends
  (`section.rs`);
- **dimensioning** per ISO 129-1: chain dimensions on the flat pattern
  (`dims.rs`, `features.rs`), running dimensions on the folded views
  (`running.rs`), hole fields, pitch circles and slots (`pattern.rs`);
- **assembly sheets** with item balloons that do not cross, group sheets
  and detail views (`assembly.rs`, `balloons.rs`), and the general
  arrangement with pitch runs, bays and levels (`arrangement.rs`,
  `bays.rs`);
- **lists**: cover, parts list, laser list and bend list (`lists.rs`);
- **the sheet** itself: ISO 5457 frame, title block, text and logo
  (`sheet.rs`, `text.rs`, `logo.rs`), written as PDF/A (`src/pdf/`).

The view carries no drafting rules; the drawing modules hold them. So the
line between the two repos is: the kernel decides what the part is, this
repo decides how it is written down and drawn.

## Use it

In TypeScript, next to the kernel:

```ts
import { exactGeometry } from "@kubuzapp/kernel";
import { exportStep } from "@kubuzapp/data-exchange";

const view = await exactGeometry(programJson);
if (view.ok) {
  const file = await exportStep(view.view, "worktable");
  if (file.ok) saveAs("worktable.step", file.step);
}
```

In Rust:

```rust
let file = kubuz_data_exchange::write_step_json(&view_json, "worktable")?;
```

### DXF flat patterns

The flat view (`exactGeometry(json, undefined, false)`; the second argument is the kernel options) gives each sheet as its blank,
with the kernel's bend lines. `exportDxf` writes one DXF per distinct blank:

```ts
const flat = await exactGeometry(programJson, undefined, false);
if (flat.ok) {
  const out = await exportDxf(flat.view);
  if (out.ok) {
    for (const file of out.files) saveAs(`${file.name}.dxf`, file.dxf);
    for (const part of out.skipped) console.warn(part.id, part.message);
  }
}
```

```
cargo run --release --example view2dxf -- flat.view.json out_dir
```

Each file is DXF R12 (`AC1009`), in millimetres, the blank seen from its
outer skin with its lower-left corner at the origin, on five layers and
with no text, so nothing in the file can be taken for a cut:

| Layer | Holds |
|---|---|
| `CUT` | The outline and every hole, as `LINE`, `ARC` and `CIRCLE` entities. |
| `BEND` | One dashed `LINE` down the middle of each bend zone. |
| `ENGRAVE` | The part's marking (`parts[].engrave`), as single-stroke `LINE`s. Empty when the part has none. |
| `MILL` | The opening of each pocket, blind hole and countersink milled from the outer skin (the side the file shows). Not cut. |
| `MILL_BACK` | The same for mills from the inner skin, dashed. Not cut. |

A part with `engrave` (a part number such as `02.1`: digits, `.`, `-` and
`A`-`Z`, other characters left out) gets it on `ENGRAVE` in a single-stroke
font: 6, 4 or 2.5 mm high, the largest that fits, at least 3 mm from every
cut, hole and mill and outside every bend zone, as near the middle of the
blank as it can, read from the outer skin. When nothing fits, the file has
no marking and `engraved` is false. Parts that share a blank share a file,
so the first part's `engrave` decides.

### Bend sequence

Each file with bends carries `bendPlan`, a proposed bend sequence for the
press brake in the view's `pressBrake` (a generic brake when absent; see
`PressBrake` in the npm types). It is a proposal, not a press programme:

1. Per bend, the die nearest V = 8 × t whose shoulders both flanges still
   rest on at the end of the stroke (flange from the bend's centre line at
   least `V / 2 / cos(fold / 2)`), holes closer than 2 × t to the tangent
   line, a bend longer than the bed and no straight edge for the back gauge.
2. When every bend runs parallel (L, U, Z, hat, rims), an order: bends on
   one line with the same fold are one stroke, outer strokes first, then
   the one that keeps the sheet the same side up. Each stroke is checked
   in the part's cross-section against the punch, the upper beam, the die
   and the lower beam at a third, two thirds and the end of the stroke; a
   dead end steps back.
3. Bends in two directions (trays, boxes): step 1 only, status `manual`.

`status` is `planned`, `manual` or `blocked`; `steps` list the strokes
(`bends`, `angleDeg`, `direction`, `die`, `turn` when the sheet is turned
over); `findings` carry a fixed `code` with its numbers. The drawing's bend
table and the bend list show each bend's step.

A countersunk through hole cuts its bore on `CUT` and has its countersink's
circle on a mill layer. Each file's `mills` lists, in the order of their
outlines, the mill's `id`, `entry` (`outer` or `inner`), `through`, `depth`
and, for a countersink, `countersink: {angleDeg, diameter}`. The drawing's
flat pattern draws the openings thin (dashed from the inner skin) and
notes them by kind.

What the drawing does not say about a bend comes back beside it: each file's
`bends` lists, in the order of the lines, the bend's `id`, `angleDeg`,
`direction` (`up` or `down`, seen from the outer skin) and `insideRadius`,
for a job sheet. A faceted transition's folds are bends too, with inside
radius 0. Parts that share a solid share one file; `partIds` lists
them and `quantity` counts them. A part placed by a mirror image gets a mirrored
blank of its own (the bend directions stay: the outer skin is the same
skin), a uniform scale a scaled one. A part with no flat pattern (a
folded solid, a bar, a mesh, a rolled shell) is listed under `skipped`
with the reason, never written wrong. Splines on an outline are refused;
the kernel fits every curve with arcs before it reaches the view.

From the command line, with a view the kernel wrote (`exact_view` example in
the kernel repo, or any `{ ok, view }` result):

```
cargo run --release --example view2step -- part.view.json part.step
```

One part at the origin becomes a plain part. Anything else becomes an
assembly named `name`, with one `NEXT_ASSEMBLY_USAGE_OCCURRENCE` per part,
carrying the part's id, placed by its pose. Identical parts share one
product, as they share one solid in the view.

Two things the kernel never writes, but an app may add to a view:

- a **mesh solid**, `{"id": "Cube", "mesh": {"vertices": [[x, y, z]],
  "triangles": [[a, b, c]]}}`, for geometry that only ever was a mesh (a
  glTF model, an OpenSCAD part). Coplanar neighbouring triangles merge into
  one planar face with its holes; vertices are welded at 1e-5 mm.
- a part `matrix` that is a **mirror image or a uniform scale**. STEP
  placements are rigid, so such a part gets its own solid with the pose
  baked in (loops reversed, circles turned round, ruled faces flipped).
  Shear and non-uniform scale are refused.

### PDF drawing dossier

A workshop still wants paper: a detail drawing per part, with the flat
pattern, its dimensions, the bend table and a title block. `exportDrawings`
draws them from a view, as one PDF/A-2b file: from the flat view it draws
the flat patterns, from the folded view the folded parts in orthographic
projection:

```ts
const flat = await exactGeometry(programJson, undefined, false);
if (flat.ok) {
  const dossier = await exportDrawings(flat.view, {
    owner: "Kubuz",
    address: ["Bosbeek 56 - 9120 Beveren-Waas", "www.kubuz.net"],
    createdBy: "Kubuz CPQ",
    date: "2026-10-28",
    customer: "Ateliers Dupont",
    title: "Worktable",
    number: "KB-2026-0412",
    language: "nl",
    densities: { S235: 7850, "AISI 304": 8000 },
    logo: { width: 120, height: 40, paths: [{ d: "M0 0H120V40H0Z", fill: "#003366" }] },
  });
  if (dossier.ok) saveAs("worktable-drawings.pdf", dossier.pdfBytes());
}
```

Every distinct blank gets a sheet (parts that share a blank share a sheet;
`quantity` says how many to make), on A4 portrait or A3 landscape, at the
largest ISO 5455 scale that fits; the title block is the same size on both.
The sheet has a plain frame (no centring marks and no grid reference: a
part sheet has no zones to point at) and nothing is written twice: no
heading that repeats the title block, no view names, no table of facts
beside the drawing. The title block follows the Kubuz template on ISO 7200
and carries everything about the part (designer, design date, approved,
approved date, customer, quantity, scale, size, projection symbol, sheet
n/m, the general tolerances line, material, thickness, weight, the folded
L × W × H, the flat pattern's size, the DXF file's name, the part's number
and description, the owner's name and address, the ownership line). What
is left to say goes in a **remarks** cell against the title block (on top
of it on A4, left of it on A3). Tables (bend table, parts list) stand in
the top-right corner against the frame (a list page's table runs from
frame to frame), and the drawing gets the rest of
the sheet with a 4 mm margin. The weight comes from the blank's area, the thickness and the
material's density: `densities` in the meta, else a built-in table by the
usual names (S235, DC01, DX51D, 304, 1.4301, AlMg3, CuZn, …), the lines ISO 128-2 (0,5 outline, 0,25 the
rest), the lettering ISO 3098 (osifont, embedded as a subset) and the
dimension style of the Inventor template (text 3 mm, arrows 3 × 0,75,
extension lines 1 mm past the dimension line, decimal comma, one decimal).

The flat pattern is the main drawing, as a press-brake operator reads it,
and the exporter puts on it what the drafter does:

- **chain dimensions** below and left of the blank, edge to bend line to
  bend line to edge, which are the back-gauge settings of the press brake,
  then the outline's corners (the sharp corner a fillet replaced), then the
  overall size underneath; the holes get their own chain from the opposite
  edge, above or right, unless every hole of that chain lies in the lower
  (or left) half of the blank: then the chain stands on that side, nearest
  the blank, so no extension line crosses the whole part. An oblique bend gets one short dimension across its
  flange, from the bend line to the parallel edge. Every value stands over
  its gap when it fits; values that do not fit are squeezed in along the
  line in their order, pushing their neighbours aside and the first and
  last past the ends, and the extension lines are interrupted where a
  value stands on them. A value that still finds no room goes above a
  neighbouring gap with a leader, or outside the line: never on a line or
  another text;
- **section views** of the folded part for every bend, at the flat
  pattern's scale: a cut across the flanges, drawn as the sheet really is
  (both skins with the inside and outside radii), the flanges dimensioned
  parallel to the flange (outside lengths, interrupted when long), the
  angle between the flanges when the bend is not 90°, and the width and
  height. The section is marked on the flat pattern by one arrow with its
  letter, no cutting line; the view is titled `DOORSNEDE A-A`;
- an **isometric pictorial** of the folded part when the sheet has room
  for it (at the flat pattern's scale or up to two steps smaller, never on
  a bigger sheet for its sake): the outer skin folded from the blank's
  zones and bends, visible lines only;
- **callouts** `⌀d` and `R` next to the feature when the paper around it
  is free, else in a column at the right; equal sizes are counted, `4 × ⌀9`;
- **hole patterns** as ISO 129-1 7.8 and ISO 15786 write them, every one
  from its centres: a **field** of six or more equal holes or cut-outs on
  an equally spaced grid (a grating's mesh, a perforated panel) is located
  by the centres of its first and last cell, the chain writes the spaces
  between them as one run `6 × 40 (=240)` (the pitch to a hundredth when a
  tenth would drift over the field, `28 × 33,33 (=933,2)`), and one callout
  counts the cells, `42 × ⌀10` or `261 × 29 × 29`; holes on a **pitch
  circle** (three or more, equally spaced) are located by the circle's
  centre, the circle is drawn long-dashed dotted with its diameter `⌀150`,
  the holes are called out `8 × ⌀18` with their spacing `8 × 45°` under it,
  and the first hole's angle from the horizontal is dimensioned when it is
  not on it, `22,5°`; a **slot** is located by its centre and called out by
  its width and the distance between its end centres, `12 × 28 h.o.h.`
  (`c/c`, `entraxe`), equal slots counted, `2 × 12 × 28 h.o.h.`;
- **numbered bend lines** with a table in the top-right corner of the
  sheet: angle (deviation from flat), direction (`OP` towards the
  viewer, `NEER` away: the view is the outer skin), inside radius and bend
  allowance; the V-opening is the press-brake operator's choice and is not
  written; a long table runs on in columns;
- a **faceted transition**'s fold lines are sharp (inside radius and
  allowance 0) and fan out from the corners of the outline, which sets
  them out, so they get no dimension of their own; the folds of one fan are
  numbered one after the other and only its first and last line carry a
  tag; the folded size is left out of the notes, because no facet is
  square to the part, and the folded drawing looks along the world axes;
- **reliefs, notches and small rounds** on the outline are not dimensioned
  (the laser cuts them from the DXF) and the notes say so; a cutout is a
  feature at any size;
- a **free-form contour** (a run of tangent arcs, or a polyline standing in
  for a curve) is dimensioned by its ends and extreme points only, with a
  note that the shape is in the DXF.

A folded view gives each sheet-metal part a sheet of **orthographic views**
in first-angle projection (ISO 5456-2): the front view looks at the outer
skin of the largest flange, a side view and a top view are added when they
show a bend axis, a hole or a dimension the front view cannot, and an
isometric view at a smaller scale sits in a free corner. Hidden lines are
dashed, bend radii are drawn as the two tangent lines plus the arc, and the
views are dimensioned together: every value once, in the view that shows it
best: the overall sizes as ordinary dimension lines, and the positions in
between (holes, bends) as coordinates from the view's lower-left corner,
each a short projection line with its value, the origin marked once by a
small circle (ISO 129-1). All orthographic views of a sheet share one
scale; only the isometric may be smaller, and it then says so. Round
holes get `⌀` callouts in the view that looks at them, a bend angle other
than 90° is drawn between the flanges, every bend carries its number in a
circle on a view where it is seen (the tags chain when several sit on one
line), and the same bend table lists angle, direction and inside radius.
A part without bends (a flat bar, a tube, a strip) is looked at square to
the face that carries its holes, so the hole pattern is in the front view,
and no extra view is added that would only show that face from behind. Its
scale comes from a fine ladder (1:2, 1:3, 1:4, 1:5, 1:6, 1:8, 1:10, 1:12,
1:15, 1:20 and on), the largest that fits, and the isometric stands under
or beside the views at that scale when there is room, never smaller than a
fifth of it. A long part cut at an angle carries its **mitre angle** at
each cut end, the acute angle between the cut and the long edge (`56,6°`)
and the angle the saw is set to from square, the two adding up to 90°
(`33,4°`). A round bar or a tube gets its axis as a centre line in the
views that show it lengthwise; a seam where the kernel splits one
cylinder into faces is no edge and is only drawn where it is the outline.
Centre lines, centre crosses and pitch circles are the ISO 128-2 narrow
long-dashed dotted line (04.1: long dash 24 d, gap 3 d, dot), and cross on
their long dashes. Callouts leave the feature on a leader at 45°, or at 60°, 30° or
75° when 45° has no room, and counts are written with a space on both
sides of the sign, `2 × ⌀10,5`. On a thin view the overall dimension
stands next to the view and the coordinates are written past it.

**Bars, tubes and sections** (every skin face a plane holding one
direction or a cylinder about it: a flat bar, a square or round bar, a
hollow section, an angle, a channel, cut square or on a mitre) all get the
same sheet (`bar.rs`, 0.25.0): the bar lies along the sheet, seen where
its mitres show their true angle (a second view when they lie in other
planes), with the length over the long points, the saw angle against the
length and against square at each cut, the holes from the left end and the
section with its name in the title block (`Koker 80 × 80 × 4, L = 1388,2`,
`UPN 180`, `Platstaal 50 × 4`). Any smooth edge whose face turns away
from the viewer there is drawn as outline, visible or hidden (ISO 128-2),
never as a grey tangent line, and a hole in a side wall shows as its bore:
two hidden lines through the wall with the hole's centre line.

Every part sheet of a dossier with two or more positions has a **key
picture** in a fixed cell left of the title block (60 × 40 mm): the whole
assembly in grey with this sheet's part in black, so the reader sees where
the part sits.
A rolled tube shows both diameters. A hollow section (a tube: no bends from
the kernel, one closed outer skin) is not a bent part: no bend table and no
bend tags, the wall thickness is dimensioned on the section (`t = 1,5`),
and its corner radii are counted in one callout (`4 × R3`). A flange with a hole that no principal
view looks straight at gets an **auxiliary view** (ISO 128-30) of its own:
the flange true to shape, titled `AANZICHT A` (with its scale when it is
smaller), and an arrow with the letter on the front view saying where it
looks from. Slits between flanges and the relief corners of a bend are
"small" like reliefs in the flat pattern and are left to the flat pattern.

Numbers are written to a tenth with a decimal comma and no trailing zero
(`45,5`, `36`). The notes are in Dutch, English or French (`language`).
The dossier follows the material through the workshop. It opens with a
**cover** (title, number, revision, customer, date, the totals per
material and thickness, and a table of contents whose rows are links),
then the **assembly sheet** on A3: every part placed as the view places it
(a bent part folded from its blank, a plate, a bar or a tube as its solid),
as one isometric with hidden lines removed (the facets are indexed by
picture area and long outlines by height, so a 200-part staircase draws
in seconds), tangent edges thin, and an
item balloon (ISO 6433) per position, with the **parts list** (ISO 7573)
beside it: position, quantity, description, material, thickness, flat size,
folded size and weight. A part's name in the parts list and on its sheet
comes from the view (`name`, per language). A complex assembly (two or
more groups, `group` and `groupName` on the parts, and more positions than
one picture holds) is split: the assembly sheet becomes an overview that
names each group on a reference line linking to the group's sheet, the
parts list moves to A4 pages behind it, and every group gets an A3 sheet
with its own parts list and balloons. A group sheet shows the assembly as
far as it is built when that group goes on (the earlier groups thin and
grey, the later ones left off), so the parts they would hide (back walls,
rails under the shelves) show. The balloons stand in columns beside the
picture and rows above and below it, each on the side nearest its part,
and swap places until no two leaders cross.

Groups with the same name (two balustrade sides both called *Spijlen*)
are one sub-assembly sheet. The title block of the assembly says quantity
1, every material, the weight when every part has one, and the overall
size.

**Identical parts share a sheet.** Two parts whose solids are the same
part turned and moved (a kernel source per tread bakes each tread's place
into its own solid; two balustrade flights each write their own baluster)
get one position, one sheet and the summed quantity, found from the
geometry (`congruent.rs`: the vertices land on each other under one of the
24 axis turns or the principal axes, within 0,01 mm). A mirror image stays
a position of its own. Each group sheet keeps its own row with the
group's quantity under the shared position. Parts too small to point at
on the sheet's scale (caps, bolts, nuts) get a detail view (ISO 128-30):
a lettered circle on the picture, enlarged beside it at an ISO 5455 scale,
with their balloons around it. A dossier of two or more parts then gets the
**general arrangement** on A3 (ISO 128-30, first angle: front view, top
view under it, left side view right of it, spread over the sheet, without
view names, at the largest scale that fits, 1:15, 1:25, 1:30, 1:40 and
1:75 included) with the overall length, width
and height and, for every position whose parts stand at one pitch along an
axis (the bars of a balustrade), the run `37 × 107,84 (=3990)` from the
first centre to the last, chained to the edges (ISO 129-1). A cabinet or
a rack (uprights dividing the front into bays, each bay holding levels)
gets the upright centres chained above the front view and each bay's
levels chained from the floor (the first bay's left of the view, the last
bay's right of it, the bays in between inside), in place of the height
runs. A balustrade that climbs along a flight gets its run too, the
longest bay between two posts (`6 × 103,13 (=618,8)`).

Which parts are uprights and which are levels comes from the view
when the template says so (`arrangement` on the parts, see
[The view](#the-view)); a view without it gets a guess from the parts'
proportions (full-height narrow members are uprights, flat members
spanning half a bay are levels) and the export says so in `notes`. A flat view
places a sheet part by its neutral plane; the dossier puts every part's
outer skin at its origin, where the kernel has it once folded, so the
placed parts sit as the folded view has them. Then the **laser list** per material and thickness (flat
size, cut length, holes, net area, weight per piece and in total) and the
**bend list** per tool (thickness and inside radius: every bend's angle,
direction, radius, allowance and length). The part sheets come last, in
production order: laser only first, then laser and bending, by material,
thickness and tool; the position numbers follow that order. A mirrored
part gets a sheet of its own that says which position it mirrors. Every
parts list row links to its sheet and every sheet's title block links
back; the dossier has bookmarks and page labels (`Voorblad`, `Pos 1`,
`Pos 2`, …), and it is small: about 20 KB for the font and 1 to 3 KB a
sheet, fully vector.

**Stairs** (`stair.rs`, 0.25.0): three or more flat parts of one position
whose centres climb by one step (the same rise and going each time) are a
flight; a dog-leg stair is one position cut where the step changes, and a
steel tray under a wooden tread gives way to the tread. Per DIN 18065 the
treads are numbered from the bottom along the walking line in the top view
(a circle where it starts, an arrow where it arrives), the rise chain runs
from the floor or landing over every tread's top to the landing it
arrives on (`191,5 | 8 × 176,47 (=1411,8)`), the going chain from nosing
to nosing, the pitch stands where the nosing line meets the floor, the
tread width across the first tread, and the floor and every landing are a
dashed line across the elevations. A flight with no floor or landing found
above its last tread arrives one rise higher, and its remark says so. The
storey height (floor to the floor the last flight arrives on) stands beside
the rise chains and in the remarks. The remarks say each
flight in words: treads, rise, going, pitch, the step length 2 × rise +
going and the tread size.

**Bought parts and weights** (0.25.0): a view part with `"bought": true`
(a grating, a stock tread) is ordered, not made. It keeps its row in the
parts list, with `Aankoop` in the material column and its size as ordered,
longest side first, but it gets no sheet, no line in the laser list and
no DXF; the cover counts it apart as a bought part. A part's `weight` (kg
per piece) in the view wins over the drawings' own. A bar, tube or section
is weighed from its shape: the area of its section times the distance
between its end cuts, times the density of its material, as a saw list's
kg per metre does (the bores of its holes stay in). Its sheet gives the
wall in the thickness field, and the section name measures along the
same two directions the views look along (an angle reads `40 × 40 × 4`).
A part too small to see in the key picture (a cap, an end plate) gets a
black ring where it is. A hole's leader leaves at a multiple of 15°.
The parts list names a bar as its sheet does (`Koker 80 × 80 × 4, L =
1388,2`, a round bar `Rond ⌀12`), and a slice of a bar thinner than half
its section (a cap the kernel built as a profile cut short) is a plate:
`Plaat 50 × 50 × 4`, thickness 4. The route says `bar` or `plate` for
those (cover: `zagen`, `plaat`). Concrete, glass, MDF, HPL, rubber and
wood weigh as themselves (2400, 2500, 750, 1400, 1200, 550 to 700 kg/m³),
no longer as a steel whose grade starts with `C`. A total over parts of
which some have no weight still gives the sum and says how many pieces it
leaves out. A dimension value that does not fit a piece in the middle of
a chain goes beyond the chain's end, after the end's own value, where no
other row's extension line runs through it, and a product that stands on
the view's z = 0 or goes into it (posts, footings) gets that floor as a
dashed line across its general arrangement. A left and a right the model
builds as two solids (a stringer foot each side) are found as mirror
images: the later position says `Spiegelbeeld van pos 13` in the parts
list and on its sheet. A sheet of wood, board, glass or stone is not cut
by the laser: its route is `other` (cover: `overig`), as is a part the
model gives as a mesh, and the laser list leaves it out. A sub-assembly
sheet's title block gives that group's materials, weight and size. Chain
values keep a digit's width apart, and a callout keeps off the centre
marks of the holes and the centre lines across the view.

A strip or pane of glass, wood or stone is never named as a steel
section: its parts list row and title block give its size `a × b × c`
and its smallest size as the thickness. A round tube's sheet gives its
wall (`Dikte 1,5 mm`, `t = 1,5` on the end view), and the lower outline of
a tube is a full line like the upper one. A name such as `60x100` is
written `60 × 100`.

Holes on the middle of a bar across its length get the bar's centre line
instead of a cross ordinate whose projection line would run the whole
bar. A sub-assembly sheet whose group takes a small corner of the whole
closes in on that group with a margin of the rest around it, and a sheet
whose parts list is short puts its picture under the list across the
sheet's width when that gives a bigger scale. A short round part (a foot,
a nut, a rosette) is weighed along its axis and gives that length as its
thickness, plastics (PE, PP, PVC, PA, POM, PMMA, PC) weigh as themselves
and stay off the laser list, and a tangent line that hugs an outline on
paper (the round corners of a thin tube's side) is left out.

The thickness in a title block is never a length: a sheet's thickness, a
bar's smallest size across (a round bar's diameter), or a non-metal part's
smallest size. A title block value too long for its cell goes on two
lines. When the cover cannot list each part it gives one row per route
with its pages and counts. A blank lying at a slant to its straight outer
edge is turned square to it (a stringer plate's sheet is 4860 × 250, not
3975 × 2800). A cap or end plate the kernel built as a bar cut short, and
a flat bar shorter than three times its width (a base plate, a hinge
plate), is cut from plate: it gets a blank, a face-on sheet with every
hole dimensioned, a thickness and a weight, and a line on the laser list.
A bore through a tube is called out once as `⌀9 door`. A part out of
sight in the assembly picture (inside a post, behind a frame, a pane of
glass) still gets its balloon, its leader ending where the part sits; a
detail view only enlarges a part that is small as a whole. A tall
assembly picture may run down left of the title block. Bend lines and
their leaders are broken round a dimension's value.

When the cover runs out of room, the sub-assembly sheets share one row.
A group's picture closes in on the whole group, also the parts hidden
behind others; glass is drawn clear, so what stands behind it shows. The
key picture rings every place the part sits, small rings when there are
many. Parts too small to balloon in the picture without the detail view
get their balloon on the main picture. A piece whose value does not fit
between its extension lines has it written just beside, or stacked as
`8 × 176,47` above `(=1411,8)`. The parts list's name and material
columns take their longest text, within the A4 width. A closed box
section with sharp corners keeps its wall (`Koker 30 × 20 × 2`, thickness
2 mm, `t = 2` on the end view). A round disc thinner than half its
diameter is a laser plate (`Plaat ⌀60 × 6`, its diameter the only size on
its sheet); a short round at least that long is a sawn bar (`Rond staal
⌀30, L = 25`); a disc under ⌀20 (a bolt head, a nut) is neither and goes
on no laser or bend list. A view part may carry `density` (kg/m³, the
kernel body's stock density); the drawings weigh with it unless the meta
sets one for the material. Aluminium composite is no steel and weighs
1500 kg/m³ by name. A callout keeps off the holes' centre crosses and the
centre lines over a view. A round blind bore (a hinge cup) is located
like a hole and called out with its depth (`2 × ⌀35 diep 13`). Of two
runs at one pitch along one axis on the general arrangement (a door's
rails and the glazing beads between them), only the one whose extension
lines end on drawn lines stays. Four holes on the corners of a rectangle
in a square-edged plate (a base plate) are set out x and y from its edges,
not by pitch circle; a round plate keeps its pitch circle. A pictorial's
scale stands at the picture itself, not over an empty corner of its box. A
group sheet that closes in on its group draws a narrow zigzag line along
each edge where it cuts the rest; a group the rest hides wholly (spots
under a roof) is drawn seen through the other groups. A chain value too
long for a middle piece takes the room of an end piece beside it, whose own
value then goes beyond its outer end. Holes that all lie in one half of a
blank are set out from that half's edge only, not in a chain closed to the
far edge (ISO 129-1); holes at one height on both halves (a hinge cup and a
handle hole) are each set out on their own side. Balusters whose posts
stand in a baluster's place on the same pitch are one run over the whole
flight. A height's extension line stops at the end of a dashed floor line
instead of running along it. Hole rims seen edge-on no longer break the
outline over a bore, and a hidden line drawn twice is drawn once, so it
stays dashed. A run value (count above, total below) that fits its own
piece stays there, and a value whose middle sits on an extension line of a
farther row moves along its line clear of it. A narrow angle on a saw cut
is written on the far side of the cut line's extension. The round end of a
bar stays whole in the pictorial, where its edge lies on a face. Laser rows
are grouped by material, then thickness, and a name too long for its cell
takes two lines.

A product that stands on posts or columns (vertical members at least 40 mm
wide both ways, a third of the height tall, their foot on or in the floor)
gets them set out on the plan of the general arrangement from one zero point,
the corner of their grid (ISO 129-1 coordinates: x under the plan, y left of
it, the origin circle at the zero), and level marks from the floor at ±0
right of the elevation: the posts' tops, the top, the foundations below the
floor and, for stairs, every landing and the storey. Levels that would draw
on one another at the sheet's scale are one, the highest. A post may
reach the floor through the parts under it (a levelling foot). Neither
changes the sheet's scale: the y values and the levels are left out where
they would (a long roller conveyor keeps 1:20 and only its x set-out).

A slanted saw cut keeps its angle clear: hole notes stay off the cut line's
extension past either corner, and an angle's arc and extension lines run
through no note, value or hole centre mark (an angle no longer lands inside
the bar between its holes).

A group the rest mostly hides on its sub-assembly sheet (wall rails under a
roof: less of its lines in sight than one and a half times its pictured
diagonal) is drawn seen through the others, as a wholly hidden one was.

Round 18: a value set further out keeps its projection line down to it,
broken where a nearer value stands across it (every value on its own
line). A flight that climbs against the axis is known as a stair too, so
its treads get no second going chain. The overview's pictorial shows the
floor (z = 0) dashed under a product that stands on it. A title block's
materials leave out bought parts and, when two lines cannot hold them,
read "zie stuklijst". A folded blank folds from the kernel's face (the one
flange no bend is named after), so a gutter stands as built. Spaanplaat is
no metal. A bend order the tooling cannot reach is left to the bender, not
written as a question on the sheet. Rolled I and H sections (IPE, HEA, HEB)
are named by their trade name.

Round 19: a cut-out that is a regular polygon with an even number of sides
(the hexagons of a castellated web) is located by its centre like a hole
and called out by its size across the flats (`zeshoek SW 90`). A corner at
the end of a slanted outline edge is set out on both chains, so a tapered
web or a slanted end can be marked out. A tube beside a mast is part of the
mast: it gives no line of the set-out grid. What hangs between the posts
clear of the floor (a gate's leaves) gets a level for its underside and its
top.

Round 20: material names follow the sheet's language (`Staal,
verzinkt`, `Steel, galvanised`, `Acier galvanisé`), and a sheet of wood, glass or concrete gets
no deburr note. A part list or summary of bought parts only reads
`Aankoop` for its material and gives no weight it cannot know. A channel
or C section is drawn standing on its web. The pieces of a chain read the
gaps between their rounded stations, so they add up to the overall size
as printed.

Round 21 (0.26.0): the meta takes `fixings` (`name`, `spec`, `qty`,
`kgEach`), the anchors and bolts that come with the product, and the cover
lists them as bought with their weight. A flight's going chain runs to the
arrival also when the arrival is taken one rise up, so it counts a going
per tread. A field of hexagons is called out as `26 × zeshoek SW 11,2`.
A saw angle's arc meets its cut line, drawn on where the cut is short, and
angle values keep off the centre lines of holes seen from the side.

Besides the file the export describes every sheet (`sheets`): its kind
(`flat` or `folded`), paper, scale, where the blank sits, material, every
chain with its stations and the features that put them there, every section
with its cut and the pieces it shows, the folded extents, where the
isometric sits, and, for a folded sheet, each view's frame and origin in
part coordinates, so an outside judge can rebuild the part from the drawing
alone, plus its page, route, weight, cut length, net area and hole count.
`lists` says where the cover, the assembly, the group sheets, the general
arrangement, the parts list, the laser list and the bend list are,
`assembly` where the isometric sits and where every balloon points,
`assemblies` the same for every assembly sheet (with each overview
callout and its target page, and each detail view's circle, scale and
balloons), and `arrangement` the placed parts' extents, each view's
origin and bounds on the sheet, and every dimension (the overall values,
the runs with their position, count, pitch and first centre, the bays and
the levels, and in `bays` whether they came from the `view` or were
`guessed`). Parts that cannot be drawn (a mesh, a
mirrored folded part) are listed under `skipped`. `notes` holds what an
app should show beside the dossier, each a stable `code` and an English
`message`:

| `code` | When |
|---|---|
| `bays-guessed` | No part has an `arrangement`: the bays and levels on the general arrangement are guessed from the parts' proportions. |
| `bays-incomplete` | Parts have an `arrangement`, but fewer than two upright lines: no bays are drawn. |
| `bays-out-of-range` | A level names a `bay` the uprights do not make: it is left off. |

### The approval drawing (0.17.0)

`meta.profile: "approval"` writes what a customer signs off with an offer
instead of the workshop dossier: the general arrangement first (three
views in first angle with the overall length, width and height and the
pitch runs; also for a product of one part), then the assembly in
isometric with balloons and a parts list of position, quantity, name,
material, thickness and weight. No cover, laser list, bend list or part
sheets, and no links to them; the notes say the drawing is for approval.
A part that has no flat pattern (a bar, a mesh model) is drawn as its
solid there, a mesh from its planar faces, rather than left out. `sheets`
is empty; `lists`, `assembly` and `arrangement` report the pages as for
the dossier, so a judge reads the same dimensions back.

After the assembly comes an exploded view (0.19.0): the same isometric
with each kind of part (a row of the parts list) moved away from the
middle, along the line from the centre of all kinds to its own centre by
0.7 of that distance, so a top rail goes up, a base plate down and the
balusters stay; parts hidden inside the assembly (a cabinet's back, the
fittings) come out and get their balloon. When every kind shares one
centre each part moves alone. There is no exploded view for one part,
above 80 moving units, or when it would show fewer rows than the
assembly; `lists` names it `exploded` and `assemblies` reports its
balloons.

The product's own sizes (0.21.0): `meta.dimensions` lists the dimensions
the configurator shows the customer, in the view's frame (mm, z up), each
`{ points, direction, normal, values, decimals?, prefix? }`: the measured
points in order (two for a linear size, more for a chain), the unit
measuring direction, the unit direction toward the dimension line, one
value per segment as the configurator measured it, the decimals (none: to
a tenth) and a symbol before the value (`R`, `Ø`). On the approval
drawing they take the place of the overall sizes, the runs and the bays.
Each goes in the view that shows its direction at full length (between
equals the one that also shows its normal; front, top, left), above or
left of the front view, under or left of the top view, under or right of
the left view, the shortest nearest the view (ISO 129-1); a slanted size
is drawn square to itself. One that no view shows whole, or that is
malformed, is left out and counted in `arrangement.dimensionsLeftOut`.
`arrangement.dimensions` reports each as `kind: "customer"`. The workshop
dossier ignores them.

A flat view carries every sheet part as its blank. A bent sheet is
folded from its bend lines, but a rolled shell (a transition) or a bent
tube has none, and its blank alone would be drawn unrolled or straight.
For such a part a view part may carry `formed` (0.17.1): `{ "solid",
"position", "matrix" }`, a solid of the view as made (the kernel's folded
solid) with its own pose. The pictures of both profiles (the general
arrangement and the assembly) draw that one; the parts list, the weights
and the flat patterns keep reading `solid`. A bent sheet keeps its own
fold whatever `formed` says.

The flat view also says how each part is placed. A folded pose puts the
part's outer skin at its origin, so the drawings move a flat plate by
half its thickness to match. An app that shows a part flat (a cabinet
panel) places its neutral plane instead: such a part carries
`"neutral": true` (0.17.1) and is drawn where the app shows it.

From the command line:

```
cargo run --example view2pdf -- four_down_flat.view.json out.pdf meta.json
```

In Rust: `kubuz_data_exchange::write_drawings_json(&view_json, &meta_json)`.

## Mesh files: GLB, STL, OBJ, USDZ

`exportMesh(view, { format, name, lang, anchoring, share, quantize })` writes a 3D model to look at,
render or print, from the same view the STEP writer reads, but from triangles:
a part's solid must be `mesh` (the kernel's viewer triangles, or a bought
part's). A B-rep solid has no triangles and is left out under `skipped`.

| Format | Units, axes | Structure | Materials |
| --- | --- | --- | --- |
| `glb` (glTF 2.0 binary) | metres, Y up (one root node: scale 0.001 and Z up to Y up) | a node per part, a group node per group of two or more parts; every part its own mesh and buffers, also equal parts (to animate each one); `extras: {partId, material, thickness}` | PBR metallic-roughness per colour, metalness and roughness |
| `stl` (binary) | millimetres, Z up | every part in one triangle soup | none |
| `obj` + `.mtl` | millimetres, Y up | `o` per part, named as the part in `lang` | `Kd`, `Ks`, `Ns`, `Pm`, `Pr` per look |
| `usdz` (USD text in a stored zip) | metres, Y up (one root `Xform`: scale 0.001 and Z up to Y up) | the same tree as GLB: an `Xform` per part with its own `Mesh`, an `Xform` per group of two or more parts; no instances or references, also for equal parts; `customData: {name, partId, material, thickness}` | `UsdPreviewSurface` per colour, metalness and roughness; textures through `UsdUVTexture` |

A part's `metalness` and `roughness` (0 to 1) default to brushed steel
(1.0, 0.45), its colour to light grey. A part's `opacity` (0 to 1, default 1)
makes it seen through, as glass at about 0.3: GLB writes it as the alpha of
`baseColorFactor` with `alphaMode: BLEND`, USDZ as `inputs:opacity`, OBJ as
`d`; STL has no materials. Parts that differ only in opacity get their own
material. The answer is
`{ ok, files: [{ name, mime, data (base64) }], skipped }`; a name with `/` or
`\` is refused.

USDZ is what AR Quick Look opens on an iPhone or iPad ("view in your room"),
from a link `<a rel="ar" href="model.usdz"><img …></a>`; the model stands in
the room at its true size. Prim names are ASCII identifiers, unique among
their siblings (`Kubus links` becomes `Kubus_links`); the name as written is
in `customData`. The zip is stored, not compressed, with every file on a
multiple of 64 bytes and a fixed date, so equal input gives equal bytes. A
USDZ is about one and a half times the size of the GLB.

Textures (GLB and USDZ, 0.16.0): the view's `textures` lists tiling sets
`{ id, baseColor?, normal?, roughness?, repeat, rotationDeg, normalScale }`,
each image `{ mime: "image/png" | "image/jpeg", data (base64) }`, and a part
names one with `texture`. The writer box-projects the part's UVs in its
solid's own frame, 1 UV unit to 1 metre along the face's strongest normal
axis (as the CPQ viewer lays them), so `repeat` is tiles per metre. The colour
map multiplies the part's colour, the roughness map's green channel its
roughness (keep red and blue white: glTF reads metalness from blue), the
normal map is OpenGL (green up) times `normalScale`. GLB embeds the images and
tiles them with `KHR_texture_transform`; USDZ puts them under `textures/` in
the zip and reads them through `UsdUVTexture` and one `UsdTransform2d`.
Scene Viewer and AR Quick Look read both; keep images at most 2048 px (1024 is
plenty on a phone). Sets no part names are left out.

Cutouts (GLB and USDZ, 0.18.0): a solid may carry `cutout: { width, height,
mask }`, a perforation the app draws by leaving pixels out rather than with
triangles. `mask` is `width × height` bytes in base64, row 0 first, 0 is a hole
and anything else is sheet; the solid's `mesh.uvs` gives one `[u, v]` per
vertex, 0..1 over the mask with v = 0 at row 0 (both skins of a sheet share the
flat blank's coordinates, so a hole goes through). GLB writes the mask as a
white PNG with the holes clear, the material's `baseColorTexture` on those UVs,
`alphaMode: MASK`, `alphaCutoff: 0.5` and double sided; USDZ reads its alpha into
`opacity` with `opacityThreshold = 0.5` (st turned to USD's bottom-up). The
part's tiling texture is left off. A mask over 8192 px a side, or a mesh without
a uv per vertex, drops the cutout: the part is written solid and the cutout is
listed under `skipped` as `<solid> cutout`. STL and OBJ ignore cutouts.

A texture set with `mapping: "uv"` (0.22.0) is not tiled: its images are laid
once on each solid's own `mesh.uvs` (0..1 per vertex, `v` counting down as in
glTF), as a prop's photo, a book cover or a leaf card is drawn in the app.
`repeat` and `rotationDeg` are left off (GLB without `KHR_texture_transform`,
USDZ with an identity `UsdTransform2d`). A part whose solid has no uv per vertex
gets the plain look. `alphaCutoff` (0..1, with a colour map, so a PNG with alpha)
cuts away where the colour map's alpha is under it: GLB `alphaMode: MASK`, that
`alphaCutoff` and double sided; USDZ the colour texture's `outputs:a` into
`opacity` with that `opacityThreshold`.

A solid may carry `occlusion` (0.24.0): ambient occlusion baked where the solid
stands, a grey PNG or JPEG (white is open), laid on `mesh.uvs1` (a second 0..1
coordinate per vertex, `v` counting down as in glTF). GLB writes it as the
material's `occlusionTexture` on `TEXCOORD_1` (clamped, no mipmaps; a mesh without
other uvs carries the same accessor as `TEXCOORD_0` too, since glTF numbers uv
sets without gaps, 0.24.1); USDZ as
`primvars:st1` and a `UsdUVTexture` read through a `UsdPrimvarReader_float2`
whose `varname` is written out as `"st1"`, its `outputs:r` into the preview
surface's `occlusion`. It works beside a tiling or uv texture set and a cutout.
A solid with an occlusion map but no `uvs1` for every vertex is written without
it and listed under `skipped` as `<solid> occlusion`. Each such solid gets a
material of its own; `share` still shares the mesh among its parts.

`share: true` (GLB and USDZ, 0.20.0) keeps the file small for AR: parts of the
same solid and look that are only turned or moved (a row of equal tubes, bolts,
shelves) use one mesh. GLB points their nodes at one glTF mesh; USDZ writes the
mesh once under an abstract `class Scope "Prototypes"` below the root and gives
each part's `Geometry` a `prepend references` to it. Mirrored or scaled parts
keep their own baked mesh. Without it (the default) every part has its own mesh,
to animate or edit each one.

`quantize: true` (GLB only, 0.21.0) halves the geometry for a viewer that reads
`KHR_mesh_quantization`, such as three.js: positions are 16-bit integers over the
mesh's box (one step for all three axes, so the normals stay true), normals 8-bit,
and a child node under the part carries the mesh with the step as `scale` and the
box as `translation`. The extension is required, so Scene Viewer, which reads only
`KHR_texture_transform` and `KHR_materials_unlit`, gets the file without it. Since
0.21.0 every GLB writes 16-bit indices where a mesh has fewer than 65 535 points.

`anchoring: "floor"` or `"wall"` (USDZ only, other formats ignore it) writes
Apple's `Preliminary_AnchoringAPI` on the root: a plane anchor, `horizontal`
for a floor and `vertical` for a wall, so AR Quick Look looks for that surface
before it shows the product. Without the option the file has no anchor. The
writer does not move or turn the model: the app hands the product over where
it should stand (origin where it touches the floor or the wall).

The kernel's viewer triangles are not welded at the bend seams (T-junctions),
so a folded part is not a closed shell: a slicer repairs that for printing.

From the command line:

```
cargo run --example view2mesh -- mesh_washers.view.json glb out/ [name] [lang] [floor|wall]
```

In Rust: `kubuz_data_exchange::write_mesh_json(&view_json, &options_json)`.

The mesh judge reads every file back with trimesh, the Khronos glTF
validator and Pixar's USD library (USDZ), against the view: bounds to 0.01 mm, closed bodies stay closed and
outward, one node or object per part, one material per look:

```
pip install trimesh==4.6.8 numpy networkx==3.4.2 usd-core==26.11
npm install gltf-validator@2.0.0-dev.3.10
python -I judge/judge_mesh.py --views fixtures --gltf-validator node_modules out/mesh/*
```

`kernelmesh_multi_plate` and `kernelmesh_balustrade` are real captures of the
CPQ's kernel triangles; CI writes and judges all four formats for them and
for `mesh_*`. `mesh_glass` has a part with `opacity` and is also written as a USDZ anchored to a wall.

## The view

One JSON document. Units are millimetres.

```jsonc
{
  "units": "mm",
  "solids": [{
    "id": "solid-0",
    "vertices": [[x, y, z]],
    "curves": [
      {"kind": "line"},
      {"kind": "circle", "center": [x, y, z], "axis": [x, y, z], "radius": 3.0},
      {"kind": "bspline", "degree": 3, "controlPoints": [[x, y, z]],
       "knots": [0, 0.3, 1], "multiplicities": [4, 1, 4]}
    ],
    "edges": [{"start": 0, "end": 1, "curve": 0}],
    "surfaces": [
      {"kind": "plane", "origin": [x, y, z], "normal": [x, y, z]},
      {"kind": "cylinder", "origin": [x, y, z], "axis": [x, y, z], "radius": 2.1},
      {"kind": "cone", "origin": [x, y, z], "axis": [x, y, z], "radius": 50.0,
       "semiAngleDeg": -26.57},
      {"kind": "torus", "center": [x, y, z], "axis": [x, y, z],
       "majorRadius": 50.0, "minorRadius": 10.0},
      {"kind": "ruledBspline", "top": 2, "bottom": 3}
    ],
    "faces": [{
      "surface": 0, "sameSense": true,
      "loops": [[{"edge": 0, "forward": true}]],
      "featureId": "Apron", "zoneId": "Apron", "role": "outerSkin"
    }]
  }],
  "bends": [{"id": "BendApron", "zoneId": "BendApron", "angleDeg": 90,
             "direction": "down", "insideRadius": 1.5, "allowance": 3.3,
             "line": [[x, y, 0], [x, y, 0]]}],
  "parts": [{"id": "Apron", "solid": "solid-0", "material": "304", "thickness": 1.5,
             "color": "#b0b0b8",
             "position": [x, y, z], "rotation": [rx, ry, rz],
             "matrix": [[r00, r01, r02], [r10, r11, r12], [r20, r21, r22]],
             "name": {"nl": "Staander", "en": "Upright"},
             "group": "frames", "groupName": {"nl": "Frame"},
             "arrangement": {"role": "upright"}}]
}
```

Rules the kernel keeps and the writer relies on:

- every edge is used exactly twice across a solid's faces, once each way;
- vertices are shared by index, never welded by tolerance;
- an edge runs along its curve's own direction from `start` to `end`: a
  circle turns counter-clockwise about its axis, a spline goes from its first
  control point to its last;
- a face's first loop is its outer bound, the rest are holes;
- a `ruledBspline` is degree 1 between two `bspline` curves with the same
  degree and knots, u along them and v from `top` to `bottom`, normal du × dv;
- a `cone` has `radius` at `origin` and grows by tan(`semiAngleDeg`) per
  millimetre along `axis` (a negative angle narrows); a `torus` sweeps a
  circle of `minorRadius` round `axis` at `majorRadius` from `center`. Both
  have their normal pointing away from the axis (cone) or the tube's centre
  line (torus), like a cylinder; STEP gets a positive semi-angle in radians,
  with the axis flipped where needed;
- identical parts share one solid;
- a flat view's solid lists its `bends`: the centre line of each bend zone
  on the sheet's zero, the unsigned angle, `up` or `down` seen from the
  outer skin, the inside radius and the allowance. A folded solid has none;
- a sheet's solid lists its `mills` (pockets, blind holes, countersinks):
  `{id, entry: "outer"|"inner", through, depth, countersink?: {angleDeg,
  diameter}, opening: [face, loop], exit?: [face, loop]}`. `opening` is
  the loop in the entry skin, `exit` the loop a through mill leaves in the
  other skin. Their bores, cones and floors are ordinary faces;
- world point = `matrix` · local point + `position`. `rotation` is the same
  pose in degrees, R = Rx · Ry · Rz, and is used only when `matrix` is absent.

A part's `material` becomes its product's description and a
`MATERIAL_DESIGNATION`. `color` (`#rrggbb`, which the kernel never writes;
an app adds it from its material library) becomes a `STYLED_ITEM` on the
solid, so Inventor and OpenCascade show the part in that colour. Parts that
share a solid share one product and one `MANIFOLD_SOLID_BREP` per colour,
so a cabinet of twelve equal plates is one model with twelve occurrences.

`name`, `group` and `groupName` name the part and its sub-assembly on the
drawings (all optional). `arrangement` (optional) is the part's place in a
cabinet's or a rack's layout, for the general arrangement:

- `{"role": "upright"}`: the part divides the front into bays. Uprights
  whose centres along x agree (within 1 mm, front and back) are one line;
  two or more lines make the bays between them.
- `{"role": "level", "bay": 1}`: a shelf, shelf frame or rail of bay 1,
  counted 0-based from the left (lowest x). Without `bay` it belongs to
  every bay whose inner width it spans at least half of. Levels within
  40 mm of each other (a board on its frame) are one level, the top one.
- any other role (`"other"`): left out of the layout.

As soon as one part has an `arrangement`, nothing is guessed: parts
without one are neither uprights nor levels. CPQ fills it from the
template.

The Rust types are in [`src/view.rs`](src/view.rs). A field is renamed only
with a matching change in the kernel. The fixtures `mesh_*.view.json` and
`four_down_mirrored.view.json` cover the two additions above; the
`*_flat.view.json` fixtures are flat views with bends. `balustrade.view.json`
(a balcony: 55 parts, an L-shaped rail, 51 bars) and
`balustrade_straight.view.json` (40 parts, 38 bars at one pitch) are the
flat views the CPQ hands the dossier for its balustrade, bars and plates
together.

## The judge

The judge is not us. [`judge/judge.py`](judge/judge.py) reads a STEP file
back with OpenCascade 8.0 (the `cadquery-ocp` package) and checks: the file
reads, the shape passes OpenCascade's validity check, every shell is closed,
there is one shell per solid, and no edge or vertex needed its tolerance
widened past 1e-3 mm. With `--mesh-volume` it also compares the volume with
the kernel's viewer mesh. CI runs it over every fixture here, and the kernel's
CI runs it over every gallery part the view covers.

```
pip install cadquery-ocp==8.0.1
python -I judge/judge.py out/*.step
```

Readers that have opened these files: OpenCascade (FreeCAD's engine) and
Autodesk Inventor, where Convert to Sheet Metal and Unfold give the kernel's
blank back.

DXF files have a judge too: [`judge/judge_dxf.py`](judge/judge_dxf.py)
reads each one back with [ezdxf](https://ezdxf.mozman.at/), audits it,
checks that every entity sits on `CUT`, `BEND`, `ENGRAVE`, `MILL` or
`MILL_BACK`, that there is no text, and that the `CUT` and mill entities
close into loops.

```
pip install ezdxf==1.4.5
python -I judge/judge_dxf.py out/*.dxf
```

The drawings have the strictest judge: [`judge/judge_pdf.py`](judge/judge_pdf.py)
reads each dossier back with PyMuPDF and pikepdf, and the flat patterns it
drew with its own DXF reader, and checks that every page is an ISO sheet,
every font is embedded, every chain the export claims is printed with its
values equal to the gaps between its stations, every station is a corner
of the blank (or the theoretical corner past a relief), a hole centre or a
bend line, every chain runs from edge to edge, every hole centre, slot centre,
cut-out, bend line and blank extent is dimensioned, every hole pattern is
rebuilt from the printed values alone (a field from its first cell and the
run `n × p (=sum)` on each chain, a pitch circle from its centre, `⌀PCD`,
`n × ⌀d`, `n × step°` and the first hole's angle) and every centre so
rebuilt is a hole of the DXF, every hole and slot size has its callout,
every bend
its numbered tag and its row in the table, every section's flange lengths
and angles match the DXF cut (outside length = flat length plus the bend
allowance of the thickness band), the folded extents match the folded
fixture, no two texts overlap (measured with the embedded font's advances),
no line runs through a text, the file stays under 25 KB plus 6 KB a page,
and veraPDF passes it as PDF/A-2b. The front matter is judged the same
way: the parts list prints every sheet's position, quantity, sizes and
weight, every balloon (on every assembly sheet and detail view) is drawn
where the report says, every position has one somewhere, no two leaders
of one picture cross, every overview callout is printed and points at a
group sheet, every detail has its letter and its scale, the laser list's cut
lengths and hole counts are what the judge sums and counts from the DXF,
the bend list carries every bend's angle, radius and DXF line length, and
every link annotation points at a page, every sheet back at the parts list
and every parts list row at its sheet. The general arrangement is judged
against the placed parts (the folded twin of a flat view, or the view
itself with every sheet part's outer skin at its origin): the extents and
the three views' sizes, the overall values, every line of three or more
equally spaced parts of one position has its run, every run rebuilds its
centres from the printed count, pitch and first centre, and the chain to
the edges is printed; every bay runs from one full-height part's centre
to the next (the fixtures carry no `arrangement`, so the bays are the
guessed ones), and every level from the floor or a lower level to a placed
part's top face. A folded sheet
is judged against the view it was drawn from (`--views`): every ordinate
is, in its view's frame, a vertex, a hole centre, a circle's extreme, a
cylinder's silhouette or the corner of two edge-on faces; every axis
reaches the far side; every hole a view looks at is located and called
out; every bend is tabled, tagged, and drawn with its angle when it is not
90° and a view looks along it; and the views sit in first-angle
arrangement. CI runs it over every fixture, flat and folded.

```
pip install pymupdf pikepdf
curl -sSfLO https://repo1.maven.org/maven2/org/verapdf/apps/greenfield-apps/1.28.2/greenfield-apps-1.28.2.jar
python -I judge/judge_pdf.py --dxf out/dxf --views fixtures --verapdf greenfield-apps-1.28.2.jar out/pdf/*.pdf
```

A dossier can be true to the part and still drawn the wrong way for the
workshop. [`judge/judge_rules.py`](judge/judge_rules.py) checks the house
rules: Dennis's review remarks, numbered in
[`judge/rules/regelboek.md`](judge/rules/regelboek.md) (source
`judge/rules/rules.json`). It reads the PDF alone, so it judges a dossier
downloaded from CPQ as well as a fixture: centre lines dash-dot, outer
outlines black, tables flush with the frame or inset alike on both sides,
the title block filled in, no two part sheets with the same drawing, saw
angles with their complement, no balloon on a one-part sheet, stair
dimensions after DIN 18065. Rules still being built sit in
`judge/rules/baseline.json`; CI fails on a finding beyond it. `--marks dir`
writes every flagged page as a PNG with the place circled in red.

```
python -I judge/judge_rules.py --baseline judge/rules/baseline.json --marks out/marks out/pdf/*.pdf
```

What a measurement cannot see, a second agent judges from the rendered
sheets: [`judge/review_sheets.py`](judge/review_sheets.py) prepares the
pictures and checks the verdict, [`judge/rules/visual-review.md`](judge/rules/visual-review.md)
is the reviewer's brief, and [`judge/rules/LOOP.md`](judge/rules/LOOP.md)
is how a round runs until both are green before Dennis sees it.

## Build

```
cargo test
cd npm && npm install && npm run build && npm run smoke
```

`npm run build` needs `wasm-pack` 0.13 and `wasm-opt` on the path. The
package is published to GitHub Packages as `@kubuzapp/data-exchange` on each
release.
