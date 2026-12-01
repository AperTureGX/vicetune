# fastframe, vendored

A copy of [crmne/fastframe](https://github.com/crmne/fastframe) at v0.17.2
(e71de06), MIT licensed (see LICENSE), used through `[patch]` in ViceTune's
Cargo.toml. The one change: the workspace's `eframe` no longer turns on the
glow (OpenGL) renderer, so the crates also build for iPhone, where glutin has
no backend. fastframe-graphics, which opens windows with glow, asks for it
itself on every other platform, and ViceTune turns it on for the desktop.
