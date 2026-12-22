# `iced_wgpu`
[![Documentation](https://docs.rs/iced_wgpu/badge.svg)][documentation]
[![Crates.io](https://img.shields.io/crates/v/iced_wgpu.svg)](https://crates.io/crates/iced_wgpu)
[![License](https://img.shields.io/crates/l/iced_wgpu.svg)](https://github.com/iced-rs/iced/blob/master/LICENSE)
[![Discord Server](https://img.shields.io/discord/628993209984614400?label=&labelColor=6A7EC2&logo=discord&logoColor=ffffff&color=7389D8)](https://discord.gg/3xZJ65GAhd)

`iced_wgpu` is a [`wgpu`] renderer for [`iced_runtime`]. For now, it is the default renderer of Iced on [native platforms].

[`wgpu`] supports most modern graphics backends: Vulkan, Metal, DX12, OpenGL, and WebGPU.

<p align="center">
  <img alt="The native target" src="../docs/graphs/native.png" width="80%">
</p>

[documentation]: https://docs.rs/iced_wgpu
[`iced_runtime`]: ../runtime
[`wgpu`]: https://github.com/gfx-rs/wgpu
[native platforms]: https://github.com/gfx-rs/wgpu#supported-platforms
[WebGPU API]: https://gpuweb.github.io/gpuweb/
[`wgpu_glyph`]: https://github.com/hecrj/wgpu_glyph


## n0te

This copy is iced_wgpu 0.14.0 from crates.io with three changes. In `src/triangle.rs`: a cached
mesh whose version is unchanged but whose transformation changed gets only its uniforms written
again (`Layer::write_uniforms`), instead of all its vertices and indices too. n0te's page view
draws every cell of ink as a cached mesh under the camera's transformation, so each frame of a
pan or zoom uploaded all visible ink again. In `src/shader/image.wgsl`: a turned image is turned
about its own center in screen space. Upstream turns the texture coordinates of each atlas
fragment about that fragment's middle, so a picture larger than the atlas (2048 px, split into
fragments) came apart into pieces at different places when turned, and a stretched picture was
sheared. In `src/window/compositor.rs` and `src/lib.rs` (headless): on Windows the software
adapter WARP is not taken (the app then draws with tiny-skia, as it does when there is no
adapter at all). WARP compiles shaders on its own threads and crashed there now and then (an
access violation in d3d10warp.dll, `PixelJitProgram::ClassifyVars`). Used through `[patch.crates-io]` in the workspace's Cargo.toml; drop it once iced does
the same.
