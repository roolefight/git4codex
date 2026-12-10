# Local eframe 0.33.3 patch

Source: https://github.com/emilk/egui/tree/0.33.3/crates/eframe

The registry source is retained unchanged except for `src/native/glow_integration.rs`:
`integration.post_rendering` now runs after the successful `swap_buffers`, so the
first `set_visible(true)` cannot expose an unpresented framebuffer.

Screenshot requests skip zero-sized Windows surfaces (for example while minimized),
instead of passing a zero row width to the OpenGL readback. The application can
request a new capture after the surface becomes drawable again.

The application separately defers Windows startup maximization until that first
presentation. Clearing the OpenGL front buffer alone did not fix the observed flash.

Upstream license: MIT OR Apache-2.0. See the licenses included with this package.
