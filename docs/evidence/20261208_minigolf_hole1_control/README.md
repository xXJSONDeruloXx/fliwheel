# Mini Golf hole 1 through the control channel (2026-12-08)

Headed `eapp` window, retail GL renderer, driven with `fliwheel-ctl`:

1. `00_before_live_gl_flipped_course.png`: the live-GL renderer drew the course
   layer upside down under an upright HUD, so the golfer stood on a mirrored hole.
2. `01` retail GL: course matches the recomp reference (lava top-left, cup at
   the top of the fairway, golfer on the tee).
3. `02` Select, Select: stroke 1, ball rolls up the fairway, camera follows.
4. `03` `wheel 1 15`: the aim line rotates.
5. `04` weak stroke 2.
6. `05` aimed stroke 3 sinks the ball: score card `hole 1 par 2 strokes 3`,
   total `3 (+1)`.
