# Game image prompts

Prompts for the game card images: neon graffiti murals of mythical creatures, a different creature
and colour pop for each game. For FLUX.2 Klein 9B in ComfyUI (workflow "Klein 9B NVFP4 - text to
image"; start ComfyUI with `docker compose up -d` in `~/Infrastructure/docker/comfyui`).

- Size: 1152 x 864. The cards show a 3:2 crop of it, which trims only a sliver from the top and bottom.
- Keep the seed fixed for every prompt so the set shares one style.
- Each prompt is positive only (no negative prompt).
- Set the Save Image filename prefix to the game id in the heading; where two games share an image
  (the Who, Where and What drills), use the first id.
- Then run `python3 -I scripts/game_images.py`: it takes the newest render for each game id from
  `~/AI/Outputs/ComfyUI/`, crops it to 3:2 and writes `static/images/games/<id>.webp` (750 x 500).
  Restart the app to show new images on the cards and game pages.
- If lettering or a human appears, add "A purely pictorial mural of creatures only." to the start
  of that prompt, or change the seed.

## 1. Action, Detail, Emotion (`action-detail-emotion`)

```
A phoenix telling a story with fiery wings flung wide, three glowing symbols bursting above it: an arrow, a magnifying glass and a heart. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: blazing neon orange, with hot pink accents. Cartoonish, expressive, friendly creature face. One bold centred subject, large and readable at thumbnail size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 2. Alphabet Scene (`alphabet-scene`)

```
A one-eyed cyclops giant and a jackalope, a rabbit with antlers, chatting while a chain of chunky glowing building blocks tumbles between them like a staircase. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: electric lime green, with violet accents. Cartoonish, expressive, friendly creature faces. One bold centred subject, large and readable at thumbnail size, strong silhouettes, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 3. Emotional Rollercoaster (`emotional-rollercoaster`)

```
A shaggy white yeti whooping with joy and a terrified pegasus side by side in a rollercoaster car cresting a loop. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: hot neon pink, with electric yellow accents. Cartoonish, expressive, friendly creature faces. One bold centred subject, large and readable at thumbnail size, strong silhouettes, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 4. Expert Interview (`expert-interview`)

```
A griffin thrusting a microphone at a supremely confident dragon turtle, a giant turtle with a dragon's head, wearing tiny spectacles and holding up a fluffy pillow like a trophy. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: electric blue, with gold accents. Cartoonish, expressive, friendly creature faces. One bold centred subject, large and readable at thumbnail size, strong silhouettes, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 5. First Line, Last Line (`first-line-last-line`)

```
A kelpie, a horse made of swirling water, walking a winding glowing path from one empty speech bubble to another on the far side. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: neon aqua, with coral accents. Cartoonish, expressive, friendly creature face. One bold centred subject, large and readable at thumbnail size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 6. First, Second, Third Idea (`first-second-third-idea`)

```
A gremlin with three lightbulbs floating above its head, each bigger and wilder in colour than the last. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: acid yellow, with electric purple accents. Cartoonish, expressive, friendly creature face. One bold centred subject, large and readable at thumbnail size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 7. Genre Switch (`genre-switch`)

```
A nine-tailed fox spirit whose costume splits down the middle: a detective's trench coat and fedora on one side, a cowboy hat and poncho on the other. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: ultraviolet purple, with tangerine accents. Cartoonish, expressive, friendly creature face. One bold centred subject, large and readable at thumbnail size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 8. Gift Exchange (`gift-exchange`)

```
A big mossy troll handing a glowing wrapped present with a huge bow to a hippogriff, half eagle and half horse, sparks of mystery spilling out of the box. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: neon magenta, with mint green accents. Cartoonish, expressive, friendly creature faces. One bold centred subject, large and readable at thumbnail size, strong silhouettes, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 9. I Know (`i-know`)

```
An old grey-whiskered dragon and an old unicorn sitting on a park bench, leaning on each other, laughing together. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: warm neon coral, with sky blue accents. Cartoonish, expressive, friendly creature faces. One bold centred subject, large and readable at thumbnail size, strong silhouettes, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 10. One Thing Changes (`one-thing-changes`)

```
A fire salamander and a wyvern sitting at a table while the wall behind them splits in two: a sunny beach on one half, a snowy mountain on the other. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: sunset red, with icy cyan accents. Cartoonish, expressive, friendly creature faces. One bold centred subject, large and readable at thumbnail size, strong silhouettes, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 11. Open Two-Person Scene (`open-scene`)

```
A will-o'-the-wisp, a floating ball of ghostly light with a cheeky face, drifting onto an empty stage with two small stools under a single spotlight. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: ghostly mint green, with pale gold accents. Cartoonish, expressive, friendly creature face. One bold centred subject, large and readable at thumbnail size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 12. Questions Only (`questions-only`)

```
A tiny horned imp and a stone gargoyle nose to nose, giant glowing question marks bursting between them. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: crimson red, with electric teal accents. Cartoonish, expressive, friendly creature faces. One bold centred subject, large and readable at thumbnail size, strong silhouettes, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 13. Status Swap (`status-swap`)

```
A minotaur and a stone golem on a seesaw, a golden crown flying through the air from the high one to the low one. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: molten gold, with royal purple accents. Cartoonish, expressive, friendly creature faces. One bold centred subject, large and readable at thumbnail size, strong silhouettes, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 14. Superhero, Superhero (`superhero-superhero`)

```
A thunderbird, a giant lightning-crackling eagle, in a flowing cape striding forward heroically, while behind it a small splash grows into a giant tidal wave and a panicking cockatrice, a rooster with a serpent's tail, points at it. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: cobalt blue, with lightning yellow accents. Cartoonish, expressive, friendly creature faces. One bold centred subject, large and readable at thumbnail size, strong silhouettes, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 15. Three-Line Scene (`three-line-scene`)

```
A chimera with a lion's head, a goat's head and a serpent tail, each head breathing out one empty speech bubble glowing a different colour. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: chartreuse, with hot pink accents. Cartoonish, expressive, friendly creature faces. One bold centred subject, large and readable at thumbnail size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 16. What You Just Said Is Important to Me Because... (`important-because`)

```
A gentle tree giant with a kind face in its bark and a qilin, a scaly deer-like creature with one horn and a flowing mane, sitting close at a small table; the tree giant leans in to listen, a soft glowing heart of light between them. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: soft rose pink, with warm amber accents. Cartoonish, expressive, friendly creature faces. One bold centred subject, large and readable at thumbnail size, strong silhouettes, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 17. Who Are We to Each Other? (`who-card / who-are-we / character-intro`)

```
A werewolf and a kappa, a turtle-like river creature with a water-filled dish on its head, joined by a glowing dotted line, a face-down playing card at their feet. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: lavender, with lime accents. Cartoonish, expressive, friendly creature faces. One bold centred subject, large and readable at thumbnail size, strong silhouettes, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 18. Where Are We? (`where-card / where-are-we`)

```
A roc, an enormous bird, and a selkie, a seal with big soulful eyes, with a half-sprayed scene appearing around them, a lighthouse and a palm tree in outline, a face-down playing card at their feet. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: deep teal, with tangerine accents. Cartoonish, expressive, friendly creature faces. One bold centred subject, large and readable at thumbnail size, strong silhouettes, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 19. What Are We Doing? (`what-card / what-are-we-doing`)

```
A three-headed dog, each head busy with its own invisible tool traced only in glowing outline. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: emerald green, with magenta accents. Cartoonish, expressive, friendly creature faces. One bold centred subject, large and readable at thumbnail size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 20. Word at a Time Story (`word-at-a-time`)

```
An open storybook with a ribbon of glowing bubbles streaming out of its pages, two tiny hippocampi, horses with fish tails, riding the ribbon. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: bright sky blue, with sunshine yellow accents. Cartoonish, expressive, friendly creature faces. One bold centred subject, large and readable at thumbnail size, strong silhouettes, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 21. Yes, And (`yes-and`)

```
A big friendly ogre and a bunyip, a furry round swamp creature with flippers, building a tall wobbly tower of blocks together, each placing one on top. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: bubblegum pink, with electric green accents. Cartoonish, expressive, friendly creature faces. One bold centred subject, large and readable at thumbnail size, strong silhouettes, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 22. Good, Bad, Weird Advice (`good-bad-weird-advice`)

```
A three-headed hydra giving advice: one head wears a glowing halo, one has little devil horns, one has wobbly googly eyes. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: deep indigo, with neon orange accents. Cartoonish, expressive, friendly creature faces. One bold centred subject, large and readable at thumbnail size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 23. One Weirdo (`one-weirdo`)

```
A small goblin standing on a soapbox, pointing passionately at a cloud crossed out with a big red circle and slash. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: warm amber, with ultraviolet accents. Cartoonish, expressive, friendly creature face. One bold centred subject, large and readable at thumbnail size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 24. Two Weirdos (`two-weirdos`)

```
A lion-faced manticore with a scorpion tail and a basilisk, a crowned serpent, marching side by side with fists and tail raised, a crossed-out cloud glowing above them. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: burnished copper, with turquoise accents. Cartoonish, expressive, friendly creature faces. One bold centred subject, large and readable at thumbnail size, strong silhouettes, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 25. Object History (`object-history`)

```
A baku, a tapir-like dream-eating creature with a short trunk, holding an ornate old jewellery box, glowing swirls of memories rising from it. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: periwinkle blue, with antique gold accents. Cartoonish, expressive, friendly creature face. One bold centred subject, large and readable at thumbnail size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 26. Scene Painting (`scene-painting`)

```
A kraken spray-painting a room into existence with a can in each tentacle: an armchair, a lamp and a window forming out of the paint. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: vermilion, with electric cyan accents. Cartoonish, expressive, friendly creature face. One bold centred subject, large and readable at thumbnail size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 27. Yes/No Story (`yes-no-story`)

```
A simurgh, a giant mythical bird with a peacock's tail, telling a story between a giant glowing thumbs-up and a giant thumbs-down. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: peacock green, with fuchsia accents. Cartoonish, expressive, friendly creature face. One bold centred subject, large and readable at thumbnail size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 28. One Word POV (`one-word-pov`)

```
The Loch Ness monster peering through a giant glowing magnifying lens that floods everything it sees with colour. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: ultramarine blue, with sunburst orange accents. Cartoonish, expressive, friendly creature face. One bold centred subject, large and readable at thumbnail size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 29. Truth Tellers (`truth-tellers`)

```
A moon rabbit and a round, cheerful tanuki spirit sitting close together on a crescent moon, a soft beam of light passing between their hearts. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: moonlight silver, with neon peach accents. Cartoonish, expressive, friendly creature faces. One bold centred subject, large and readable at thumbnail size, strong silhouettes, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 30. Taxi Driver (`taxi-driver`)

```
A tall, friendly mothman with glowing red eyes driving a neon taxi cab, grinning over its shoulder at a tiny nervous mushroom sprite in the back seat. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: neon cerise, with taxi-cab yellow accents. Cartoonish, expressive, friendly creature faces. One bold centred subject, large and readable at thumbnail size, strong silhouettes, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 31. Say One Thing, Do Another (`say-one-do-another`)

```
A crow-headed tengu and a one-eyed paper-umbrella spirit hopping on one leg, calmly chatting while they snip the wires of a glowing, ticking bomb between them. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: radioactive green, with hot orange accents. Cartoonish, expressive, friendly creature faces. One bold centred subject, large and readable at thumbnail size, strong silhouettes, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 32. Heightening Game (`heightening-game`)

```
A cheerful sea serpent sipping from a tiny teacup while a spiral staircase of teacups climbs up behind it, each cup bigger than the last, the top one enormous and overflowing. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: neon scarlet, with glacier blue accents. Cartoonish, expressive, friendly creature face. One bold centred subject, large and readable at thumbnail size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 33. Reincorporation Drill (`reincorporation-drill`)

```
A wise sphinx and a mermaid passing a glowing golden thread between them, the thread looping round the whole scene and tying back to a pocket watch and a little framed portrait they held at the start. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: electric plum, with neon lemon accents. Cartoonish, expressive, friendly creature faces. One bold centred subject, large and readable at thumbnail size, strong silhouettes, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 34. Yes, Let's (`yes-lets`)

```
Two cheerful brownies, small shaggy house spirits, high-fiving on top of a wobbly tower of paint pots, ladders and bunting they are building together, both mid-cheer. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: hot tangerine orange, with electric violet accents. Cartoonish, expressive, friendly creature faces. One bold centred subject, large and readable at thumbnail size, strong silhouettes, simple shapes, dark wall space around the edges, purely pictorial artwork.
```

## 35. One Line Each (`one-line-each`)

```
A long-necked lake monster and a tiny bat-winged gargoyle sitting face to face, a single glowing ribbon passing back and forth between their mouths and looping back to a little lantern where it began. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: neon jade green, with candy pink accents. Cartoonish, expressive, friendly creature faces. One bold centred subject, large and readable at thumbnail size, strong silhouettes, simple shapes, dark wall space around the edges, purely pictorial artwork.
```
