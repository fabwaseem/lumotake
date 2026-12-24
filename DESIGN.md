# Lumotake design

**An edit suite at night.** The room is dark so the footage is the brightest thing in it. Everything around the picture is neutral, so colours in the picture read true. One red light means one thing: recording.

## Colour

No hue anywhere in the interface except three jobs. Greys carry no more than a trace of blue.

| Token | Dark | Light | Job |
|---|---|---|---|
| `well` | `#0d0e0f` | `#bfc2c4` | Behind the picture and under the tracks |
| `base` | `#151617` | `#dfe1e2` | Window |
| `panel` | `#1c1e1f` | `#eceded` | Inspector, console, lane heads |
| `raised` | `#2a2c2e` | `#fafafa` | Controls, blocks, menus |
| `line` | `#313437` | `#c3c6c8` | 1 px joins between panels |
| `ink` / `ink2` / `ink3` | `#f0f1f2` / `#b3b8bb` / `#9ba1a5` | `#141617` / `#43484b` / `#52585c` | Text, second text, labels |
| `tally` | `#d92e24` | `#cf2319` | Recording only. Never a button for anything else, never an error |
| `caution` | `#e0ad4f` | `#7d5200` | Problems |

Selection and the main action use full-strength ink on its opposite. That is deliberate: with red kept back, brightness is the accent.

Light mode is the suite with the lights up, not an inversion. The well stays a mid grey because editors judge a picture against grey, not white.

The recording bar and the area picker float over other programs, so they are dark in both themes.

## Type

- **Hanken Grotesk** (variable, OFL) for all interface text: open, plain shapes that stay clear at small sizes and do not compete with the picture.
- Its lower-case letters are small for its size, so the scale runs half a step larger than usual: 13.5 px body, 12.5 px labels, 16 px panel titles, 22 px page titles. Titles are drawn slightly closer together.
- Three weights, all tokens: running text 440 on dark and 460 on light, `mid` 560 for controls, `strong` 660 for titles and the main action.
- Hanken Grotesk SemiBold also draws the key badges and the free mark into the video.
- **Martian Mono** (variable, OFL), condensed, for timecode and measurements only. Digits never shift while playing.

## Shape and space

- 4 px grid. Controls are 28 px, the record button is 44 px, toolbars are 40 px.
- Panels meet edge to edge with 1 px lines like rack units. They have no radius and no shadow.
- Controls and timeline blocks: 5 px radius. Menus and dialogs: 8 px and one soft shadow.

## Signature: lens curves

A zoom block is drawn as the curve the camera really follows, sampled from the render model. A taller curve is a closer view. Steep sides are quick moves. Dragging the top of the curve changes the zoom, dragging an end changes the time. Nothing about it is decoration. Height follows the logarithm of the zoom, so 1x to 2x takes the same room as 2x to 4x, as it does to the eye.

## Signature: steps

The steps lane is the first lane because it is how a user thinks about a demo. A step is a plain block with its number and name. It is the only block with text inside, and the selected one is full-strength ink. Everything a step can do sits in one panel, with recording it again as the one main action.

In the video a step's name is a caption at the bottom. A cover is a flat fill in the colour around it, never a blur, because a blur can sometimes be read.

## Camera work

The automatic camera behaves like a careful operator:

- Everything used stays at least 10% inside the frame: the click with its button, the text field, and the way between them.
- One still frame beats two moves. Actions share a frame when they fit at 1.25x or closer.
- Closer is not better. The limit is 1.7x, and activity spread over the screen stays wide.
- While someone types, a cropped frame watches the text, not the resting pointer.

## Motion

120 to 180 ms, ease-out, only to explain a change of place or state. Playback, scrubbing, stepping and other repeated keys never animate. `prefers-reduced-motion` removes everything except the tally light, which stops pulsing and stays lit.

## Refused

Purple, gradients in the interface, glass, glow, cards around cards, emoji, red delete buttons, spinners in the middle of content.
