# Character image prompts

Portraits for the characters: the same neon graffiti mural style as the game cards
(docs/game-image-prompts.md), a different mythical creature and colour pop for each character.
The expression fits the character's play style, and the background gives one light hint of where
their voice is from; no job props or other backstory (the characters have none). The page writes
the name in a graffiti font (Sedgwick Ave Display), so the images carry no lettering.

- Size: 1024 x 1024 (square: a card portrait, and small beside "This scene").
- Render with `python3 -I scripts/character_images.py` (FLUX.2 Klein 9B in ComfyUI, same model,
  sampler and seed as the game images); prefix `char-<id>`.
- Keep every creature clearly non-human and clothed or furry: no bare human-looking bodies.
- Seeds other than the default: Kelly `--seed 2026110301` (the default left scrawls on the hill).
- If lettering or a human appears, add "A purely pictorial mural of creatures only." to the start
  of that prompt, or change the seed.

## 1. Aoife, Dublin voice, specific (`char-aoife`)

```
A puca, a playful black goat spirit, with a bright, attentive look, a little white iron footbridge over a river in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: espresso brown, with neon mint accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 2. Arjun, Indian English voice, thoughtful (`char-arjun`)

```
A purely pictorial mural of creatures only. A garuda, a proud bird creature with golden wings, with a thoughtful look, a lotus pond and an arched sandstone gateway in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: trophy gold, with neon cyan accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 3. Arthur, Irish voice, full of wonder (`char-arthur`)

```
A purely pictorial mural of creatures only. A wise old salmon, a big silver fish with fins and scales, wide-eyed with wonder, little boats with dark red sails on a bay in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: warm candlelight amber, with Atlantic blue accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 4. Bert, Welsh voice, warm and supportive (`char-bert`)

```
A kind red dragon with a warm, encouraging smile, rows of terraced houses climbing a green valley hillside in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: dragon red, with spring green accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 5. Chloe, Mancunian voice, imaginative (`char-chloe`)

```
A cockatrice, a rooster-headed dragon, with an imaginative sparkle in its eyes, red brick warehouses with glowing windows and little worker bees in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: electric bee yellow, with punk pink accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 6. Ciaran, Belfast voice, optimistic (`char-ciaran`)

```
A purely pictorial mural of creatures only. A beaming rock giant built from stacked hexagonal basalt columns, a craggy stone creature with arms flung wide, not human, standing on giant hexagonal basalt stepping stones, two huge yellow shipyard cranes in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: shipyard yellow, with basalt grey and neon green accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 7. Darren, Brummie voice, raises the stakes (`char-darren`)

```
A purely pictorial mural of creatures only. An urchin, a round cheerful hedgehog spirit covered in spines, with an excited, rising grin, not human, a curvy building covered in shiny discs and a canal narrowboat in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: chrome silver, with bright red accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 8. Diane, Northern English voice, enthusiastic (`char-diane`)

```
A serpent dragon with sparkling scales, beaming with enthusiasm, rain falling past red brick mill chimneys in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: glam neon fuchsia, with rain blue accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 9. Ffion, Welsh voice, sincere (`char-ffion`)

```
A purely pictorial mural of creatures only. A harpy with wide feathered wings and a sincere, warm expression, golden daffodils and green hills in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: daffodil yellow, with Welsh green accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 10. Gaz, Geordie voice, playful (`char-gaz`)

```
The Lambton worm, a big friendly serpent-dragon, with a playful grin, a great green steel arch bridge over a dark river in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: electric teal, with warm orange accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 11. Hannah, Yorkshire voice, practical (`char-hannah`)

```
A purely pictorial mural of creatures only. A shaggy four-legged moorland pony spirit with a flowing green mane and a full furry horse body, a sensible, friendly expression, not human, rolling purple heather moors in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: heather purple, with fresh green accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 12. Isla, Aberdeen voice, steady (`char-isla`)

```
A wild haggis, a round shaggy highland creature, with a steady, focused look, sparkling grey granite buildings in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: granite silver, with tartan red accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 13. Jess, New Zealand voice, quick-witted (`char-jess`)

```
A small lizard-like dragonet with a quick, sly grin, a red cable car on a green hillside and silver fern fronds in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: electric cherry red, with silver fern green accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 14. Joe, Cumbrian voice, observant (`char-joe`)

```
A boggart, a big shaggy northern hill spirit, with attentive, kind eyes, misty fells and a still lake in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: misty sage green, with soft orange accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 15. Julian, Southern English voice, fully committed (`char-julian`)

```
A purely pictorial mural of creatures only. A shaggy goat creature with curling ram horns, covered all over in thick fur, wearing a velvet theatre cape, striking a bold, fully committed pose, not human, a seaside pier with fairground lights in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: spotlight gold, with velvet burgundy accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 16. Kelly, Geordie voice, bold choices (`char-kelly`)

```
A purely pictorial mural of creatures only. A coiled green serpent creature with a snake's face and a crown of smaller snakes on its head, a bold, confident smile, not human, a giant rust-red steel sculpture of wide flat wings on a hill in the background, no figure on it. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: rust orange, with neon lilac accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 17. Leanne, Teesside voice, relationship first (`char-leanne`)

```
A purely pictorial mural of creatures only. A small round fluffy pink creature with little feathered wings and big caring eyes, like a winged pom-pom, not human, a huge blue steel transporter bridge with a hanging gondola in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: candy heart pink, with steel blue accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 18. Magnus, Orkney voice, matter-of-fact (`char-magnus`)

```
A purely pictorial mural of creatures only. A round shaggy white ice troll with a big friendly snout, two small tusks, an icicle beard and thick white fur, a calm, matter-of-fact expression, an animal face, not human, a ring of ancient standing stones on a windswept green island and a puffin on a rock in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: arctic ice blue, with puffin orange accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 19. Marcus, London voice, clear status (`char-marcus`)

```
A purely pictorial mural of creatures only. A vampire bat creature with big pointed ears and leathery wings, a poised, confident stance, a tall clock tower beside a river in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: neon London red, with midnight blue accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 20. Maya, South African voice, emotionally honest (`char-maya`)

```
A gentle sky whale with soft, kind eyes, a flat-topped mountain under a tablecloth of cloud and pink protea flowers in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: soft coral pink, with deep sea teal accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 21. Megan, Canadian voice, generous (`char-megan`)

```
A sasquatch with a generous, welcoming smile and open arms, red maple leaves swirling and a tall slim concrete tower with a round pod near its top in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: maple leaf red, with ice white and blue accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 22. Orla, Derry voice, expressive (`char-orla`)

```
A purely pictorial mural of creatures only. A banshee, a pale see-through floating ghost with a wispy tail instead of legs and a big expressive face, old stone city walls and a curving white footbridge in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: dramatic ghost white, with neon violet accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 23. Padraig, Donegal voice, gentle (`char-padraig`)

```
A purely pictorial mural of creatures only. A friendly seal-like sea creature with whiskers, flippers, a scaly fish tail and a little red cap, a gentle, patient smile, not human, wild green sea cliffs and waves in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: sea glass green, with red cap accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 24. Priya, Indian English voice, brings things back (`char-priya`)

```
A naga, a serpent-tailed creature, with a bright, knowing smile, marigold garlands in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: marigold orange, with neon blue accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 25. Rob, Yorkshire voice, plays it straight (`char-rob`)

```
A barghest, a huge shaggy black dog spirit, with a calm, perfectly straight face, green dales criss-crossed by dry-stone walls in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: golden yellow, with moorland brown accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 26. Rosie, West Country voice, curious (`char-rosie`)

```
A purely pictorial mural of creatures only. A small round apple-tree spirit, a stumpy creature made of bark and leaves with a friendly face in its trunk, twig arms and apple blossom on top, with a curious, open look, not human, an apple orchard and a lone green hill with a tower on top in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: apple green, with blossom pink accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 27. Sam, East Midlands voice, vivid (`char-sam`)

```
A leafy forest spirit made entirely of leaves, moss and twigs, with a round leafy face and a vivid, storytelling gesture, not human, tall oak trees of an ancient forest in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: forest green, with silver accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 28. Sue, Scottish voice, dry and understated (`char-sue`)

```
A unicorn with one dryly raised eyebrow and a half smile, purple thistles and the red diamond girders of a great railway bridge in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: royal purple, with thistle pink accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 29. Thabo, South African voice, calm (`char-thabo`)

```
A grootslang, a giant elephant-headed serpent, with a calm, relaxed smile, a flat-topped acacia tree and a city skyline at sunset in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: savannah sunset orange, with acacia green accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```

## 30. Tom, Australian voice, says yes fast (`char-tom`)

```
A drop bear, a koala-like creature with tiny fangs, grinning eagerly, the Sydney Harbour Bridge arch and the white sails of the opera house in the background. Graffiti street-art mural spray-painted on a dark brick wall at night, thick black outlines, spray-paint drips and overspray haze, bold flat fills, blacklight glow. Colour pop: sunny neon yellow, with ocean blue accents. Cartoonish, expressive, friendly creature face. One bold centred character portrait, head and shoulders large and readable at small size, strong silhouette, simple shapes, dark wall space around the edges, purely pictorial artwork, no lettering.
```
