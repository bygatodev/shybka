# Changes to eframe 0.33.3

This is the published `eframe` 0.33.3 crate with a few changes, marked `khort:`, `Oko3D:` or `Shybka:` in the code:

- `src/native/glow_integration.rs`: if the default OpenGL context cannot be created, versions 3.1 and 3.0 are tried before GLES; `SHYBKA_ES` forces GLES for checks
- `src/native/glow_integration.rs`: raw mouse motion no longer repaints the window, only motion over the window does
- `src/native/run.rs`: the loop waits for the requested redraw instead of polling
- `src/native/run.rs`: no more frames than the monitor shows (`FRAME`). The program switches vsync off: NVIDIA drivers wait for it in a busy loop
- `src/native/run.rs`: no more than 60 frames a second while the mouse merely passes over the window (`HOVER`)
- `src/native/epi_integration.rs`: the remembered window place (`PLACE`) is applied while the window is still hidden

`eframe` is by Emil Ernerfeldt and the egui contributors, licensed under MIT or Apache-2.0.
