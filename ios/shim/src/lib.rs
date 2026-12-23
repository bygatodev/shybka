pub use {egui, egui_glow, glow};
use std::sync::Arc;

pub struct CreationContext<'s> { pub egui_ctx: egui::Context, pub gl: Option<Arc<glow::Context>>, pub only: std::marker::PhantomData<&'s ()> }
pub struct Frame { pub gl: Option<Arc<glow::Context>> }
impl Frame { pub fn gl(&self) -> Option<&Arc<glow::Context>> { self.gl.as_ref() } }
pub trait App {
    fn update(&mut self, ctx: &egui::Context, frame: &mut Frame);
    fn on_exit(&mut self, _: Option<&glow::Context>) {}
}
