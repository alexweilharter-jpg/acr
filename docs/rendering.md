
## Sharp bilinear sprites (ACR)

`sprite.wgsl` no longer takes the nearest texel. It blends the four texels around a pixel,
but only across a band one screen pixel wide at each texel edge (scale from `fwidth`). Scaled
to a full-screen window at a fractional factor (1920 × 1080: 1.40625), every original pixel
then keeps an even width and edges are smoothed instead of jagged; at 1:1 on the texel grid
it is the nearest lookup as before. Empty texels count as transparent and are blended
premultiplied, so outlines get a soft edge rather than a dark fringe.
