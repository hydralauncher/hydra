# next15s: KosmicKrisp without sampler emulation until a game needs it

The patches of the experimental set `next15s`, in order, for the same Mesa commit as `../../patches/mesa`.
They replace that folder, they do not come after it: some numbers are the same and the contents differ.

`0040` to `0051` are the point of it. Metal on chips before the M5 has no min/max filters and no custom border
colours, so the driver imitates both at every texture sample. Shaders now have a lean and a full form, and take
the full one only when a game has made a sampler that needs it. That others drop the two checks (Mullion, steamac)
showed where the time goes; no code is from there.

Measured with `next14s` (the first form of this) in Black Myth: Wukong's benchmark on an M4 Pro, 1720x720, Low, FSR 60:
23 fps on average against 20 with the same driver and one form, at the price of longer compiles.
`next15s` compiles the second form in the background and covers compute shaders. It is not measured in a game yet.

Licence: MIT, as Mesa; its text is in `../../patches/mesa/LICENSE`.
