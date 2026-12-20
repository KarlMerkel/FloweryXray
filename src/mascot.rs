use egui::{ColorImage, Context, Rect, TextureHandle, TextureOptions, Ui};

const MASCOT_SIZE: usize = 64;

const IDLE_RGBA: &[u8] = include_bytes!("../assets/mascot_idle.rgba");
const CONNECTING_RGBA: &[u8] = include_bytes!("../assets/mascot_connecting.rgba");
const CONNECTED_RGBA: &[u8] = include_bytes!("../assets/mascot_connected.rgba");
const WARN_RGBA: &[u8] = include_bytes!("../assets/mascot_warn.rgba");
const ERROR_RGBA: &[u8] = include_bytes!("../assets/mascot_error.rgba");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MascotState {
    Idle,
    Connecting,
    Connected,
    Warn,
    Error,
}

#[derive(Default)]
pub struct MascotTextures {
    idle: Option<TextureHandle>,
    connecting: Option<TextureHandle>,
    connected: Option<TextureHandle>,
    warn: Option<TextureHandle>,
    error: Option<TextureHandle>,
}

impl MascotTextures {
    pub fn texture(&mut self, ctx: &Context, state: MascotState) -> &TextureHandle {
        let (slot, name, bytes) = match state {
            MascotState::Idle => (&mut self.idle, "mascot_idle", IDLE_RGBA),
            MascotState::Connecting => (&mut self.connecting, "mascot_connecting", CONNECTING_RGBA),
            MascotState::Connected => (&mut self.connected, "mascot_connected", CONNECTED_RGBA),
            MascotState::Warn => (&mut self.warn, "mascot_warn", WARN_RGBA),
            MascotState::Error => (&mut self.error, "mascot_error", ERROR_RGBA),
        };
        slot.get_or_insert_with(|| {
            let img = ColorImage::from_rgba_unmultiplied([MASCOT_SIZE, MASCOT_SIZE], bytes);
            ctx.load_texture(name, img, TextureOptions::NEAREST)
        })
    }

    pub fn draw(&mut self, ui: &Ui, state: MascotState, rect: Rect) {
        let tex = self.texture(ui.ctx(), state);
        let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        ui.painter()
            .image(tex.id(), rect, uv, egui::Color32::WHITE);
    }
}
