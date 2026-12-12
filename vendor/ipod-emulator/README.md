# ipod-emulator (vendored)

`arm7tdmi` and `ipod-machine` from [siggifly/ipod-emulator](https://github.com/siggifly/ipod-emulator)
at commit `561457307a90622fa24224b55b8325ec5450382c`, GPL-3.0 (see `LICENSE`). They run the
iPod Video's real firmware for fliwheel's optional firmware mode (`runtime/src/firmware.rs`).

Local changes:

- The binaries, tests and research tools are left out.
- `hw/usbbus.rs` builds on non-Unix hosts: its socket is Unix-only, so `Link::listen` reports
  Unsupported there.
- `hw/video.rs`: `next_handle` and `next_surface` are public, so a parked machine can carry the
  surface table a snapshot leaves out (see `park` in `runtime/src/firmware.rs`).
