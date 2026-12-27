//! The surfaces that the mouse is shown on, one set per output.

use super::{App, NAMESPACE};
use anyhow::{Context, Result};
use cheese_pointer::pet::Pet;
use cheese_pointer::render::{self, Look};
use glam::{IVec2, Vec2};
use smithay_client_toolkit::compositor::{
    CompositorHandler, CompositorState, FrameCallbackData, Region,
};
use smithay_client_toolkit::dispatch2::Dispatch2;
use smithay_client_toolkit::output::{OutputHandler, OutputState};
use smithay_client_toolkit::registry::{ProvidesRegistryState, RegistryState};
use smithay_client_toolkit::shell::WaylandSurface;
use smithay_client_toolkit::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
    LayerSurfaceConfigure,
};
use smithay_client_toolkit::shm::slot::SlotPool;
use smithay_client_toolkit::shm::{Shm, ShmHandler};
use smithay_client_toolkit::subcompositor::SubcompositorState;
use smithay_client_toolkit::{delegate_dispatch2, delegate_registry, registry_handlers};
use tiny_skia::PixmapMut;
use wayland_client::globals::GlobalList;
use wayland_client::protocol::wl_buffer::{self, WlBuffer};
use wayland_client::protocol::wl_output::{Transform, WlOutput};
use wayland_client::protocol::wl_shm::Format;
use wayland_client::protocol::wl_subsurface::WlSubsurface;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Proxy, QueueHandle};
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1;
use wayland_protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::{
    self, WpFractionalScaleV1,
};
use wayland_protocols::wp::single_pixel_buffer::v1::client::wp_single_pixel_buffer_manager_v1::WpSinglePixelBufferManagerV1;
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;
use wayland_protocols::wp::viewporter::client::wp_viewporter::WpViewporter;

/// The unit in which Wayland expresses fractional scales.
const SCALE_UNIT: i32 = 120;

pub struct Overlays {
    registry: RegistryState,
    outputs: OutputState,
    compositor: CompositorState,
    subcompositor: SubcompositorState,
    layer_shell: LayerShell,
    viewporter: WpViewporter,
    fractional_scale: WpFractionalScaleManagerV1,
    shm: Shm,
    pool: SlotPool,
    /// A single transparent pixel.
    nothing: WlBuffer,
    views: Vec<View>,
}

struct View {
    output: WlOutput,
    /// Where the output's top left corner is in the global logical space.
    position: IVec2,
    /// Zero until the compositor has told us.
    size: IVec2,
    /// In multiples of 1/120.
    scale: i32,
    layer: LayerSurface,
    layer_viewport: WpViewport,
    fractional_scale: WpFractionalScaleV1,
    mouse: Sprite,
    /// Above the mouse, as its tip is what the user points with.
    cheese: Sprite,
}

/// A picture somewhere on an output.
struct Sprite {
    surface: WlSurface,
    role: WlSubsurface,
    viewport: WpViewport,
    showing: bool,
}

impl Drop for View {
    fn drop(&mut self) {
        // The layer surface itself is destroyed by its own type.
        for sprite in [&self.cheese, &self.mouse] {
            sprite.viewport.destroy();
            sprite.role.destroy();
            sprite.surface.destroy();
        }
        self.fractional_scale.destroy();
        self.layer_viewport.destroy();
    }
}

impl Overlays {
    pub fn new(globals: &GlobalList, qh: &QueueHandle<App>) -> Result<Self> {
        let compositor = CompositorState::bind(globals, qh)?;
        let subcompositor =
            SubcompositorState::bind(compositor.wl_compositor().clone(), globals, qh)?;
        let shm = Shm::bind(globals, qh)?;
        let nothing = globals
            .bind::<WpSinglePixelBufferManagerV1, _, _>(qh, 1..=1, Silent)
            .context("the compositor lacks single-pixel buffers")?
            .create_u32_rgba_buffer(0, 0, 0, 0, qh, Silent);
        Ok(Self {
            registry: RegistryState::new(globals),
            outputs: OutputState::new(globals, qh),
            layer_shell: LayerShell::bind(globals, qh)
                .context("the compositor lacks wlr-layer-shell")?,
            viewporter: globals
                .bind(qh, 1..=1, Silent)
                .context("the compositor lacks viewporter")?,
            fractional_scale: globals
                .bind(qh, 1..=1, Silent)
                .context("the compositor lacks fractional-scale")?,
            pool: SlotPool::new(1 << 20, &shm)?,
            shm,
            compositor,
            subcompositor,
            nothing,
            views: Vec::new(),
        })
    }

    fn add(&mut self, output: WlOutput, qh: &QueueHandle<App>) -> Result<()> {
        let info = self.outputs.info(&output);
        let position = info.as_ref().and_then(|i| i.logical_position);
        let scale = info.as_ref().map_or(1, |i| i.scale_factor);

        let surface = self.compositor.create_surface(qh);
        let layer = self.layer_shell.create_layer_surface(
            qh,
            surface.clone(),
            Layer::Overlay,
            Some(NAMESPACE),
            Some(&output),
        );
        layer.set_anchor(Anchor::all());
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);

        // Clicks go to whatever is below.
        let untouchable = Region::new(&self.compositor)?;
        surface.set_input_region(Some(untouchable.wl_region()));
        // Each is above those before it.
        let [mouse, cheese] = std::array::from_fn(|_| {
            let (role, sprite) = self.subcompositor.create_subsurface(surface.clone(), qh);
            sprite.set_input_region(Some(untouchable.wl_region()));
            Sprite {
                viewport: self.viewporter.get_viewport(&sprite, qh, Silent),
                surface: sprite,
                role,
                showing: false,
            }
        });

        let view = View {
            output,
            position: position.unwrap_or_default().into(),
            size: IVec2::ZERO,
            scale: scale * SCALE_UNIT,
            layer_viewport: self.viewporter.get_viewport(&surface, qh, Silent),
            fractional_scale: self.fractional_scale.get_fractional_scale(
                &surface,
                qh,
                ScaleOf(surface.clone()),
            ),
            layer,
            mouse,
            cheese,
        };
        view.layer.commit();
        self.views.push(view);
        Ok(())
    }

    /// Shows the pet wherever it is now. Returns whether anything was submitted,
    /// in which case a frame callback will follow.
    pub fn draw(&mut self, pet: &Pet, look: &Look, qh: &QueueHandle<App>) -> Result<bool> {
        let mut submitted = false;
        for view in &mut self.views {
            let place = |at: Vec2, reach: f32| {
                let at = at - view.position.as_vec2();
                Tile::around(at, reach, view.scale, view.size)
            };
            let scale = view.scale as f32 / SCALE_UNIT as f32;
            let origin = |tile: &Tile| (tile.corner + view.position).as_vec2();

            let mouse = place(pet.tip(), pet.reach());
            let cheese = pet.cheese().and_then(|at| {
                let tile = place(at, render::cheese_reach(pet))?;
                Some((tile, at))
            });
            if mouse.is_none() && cheese.is_none() {
                view.hide();
                continue;
            }
            if let Some(tile) = mouse {
                view.mouse
                    .show(&mut self.pool, &tile, view.scale, |target| {
                        render::draw(pet, look, target, origin(&tile), scale);
                    })?;
            } else {
                view.mouse.hide();
            }
            if let Some((tile, at)) = cheese {
                view.cheese
                    .show(&mut self.pool, &tile, view.scale, |target| {
                        render::draw_cheese(pet, at, target, origin(&tile), scale);
                    })?;
            } else {
                view.cheese.hide();
            }

            // The subsurfaces are synchronised: their new pictures and their new
            // positions all take effect with this commit of their parent.
            let parent = view.layer.wl_surface();
            // Each callback has everything drawn again, so there must be only one.
            if !submitted {
                parent.frame(qh, FrameCallbackData(parent.clone()));
            }
            parent.commit();
            submitted = true;
        }
        Ok(submitted)
    }

    /// Takes the pet off all outputs.
    pub fn clear(&mut self) {
        self.views.iter_mut().for_each(View::hide);
    }

    fn view_of(&mut self, surface: &WlSurface) -> Option<&mut View> {
        self.views
            .iter_mut()
            .find(|v| v.layer.wl_surface() == surface)
    }
}

impl View {
    fn hide(&mut self) {
        let hidden = [self.mouse.hide(), self.cheese.hide()];
        if hidden.contains(&true) {
            self.layer.commit();
        }
    }
}

impl Sprite {
    /// Has `paint` fill the tile. It is not seen before the parent's next commit.
    fn show(
        &mut self,
        pool: &mut SlotPool,
        tile: &Tile,
        scale: i32,
        paint: impl FnOnce(&mut PixmapMut),
    ) -> Result<()> {
        let IVec2 {
            x: width,
            y: height,
        } = tile.pixels(scale);
        let (buffer, canvas) = pool.create_buffer(width, height, width * 4, Format::Argb8888)?;
        let mut pixmap = PixmapMut::from_bytes(canvas, width as u32, height as u32)
            .context("the buffer does not have the size of the picture")?;
        paint(&mut pixmap);
        // tiny-skia writes RGBA, while Argb8888 is BGRA in memory.
        canvas
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .for_each(|p| p.swap(0, 2));

        buffer.attach_to(&self.surface)?;
        self.surface.damage_buffer(0, 0, width, height);
        self.viewport.set_destination(tile.size.x, tile.size.y);
        self.role.set_position(tile.corner.x, tile.corner.y);
        self.surface.commit();
        self.showing = true;
        Ok(())
    }

    /// Returns whether it was there. It is gone after the parent's next commit.
    fn hide(&mut self) -> bool {
        let was_showing = std::mem::take(&mut self.showing);
        if was_showing {
            self.surface.attach(None, 0, 0);
            self.surface.commit();
        }
        was_showing
    }
}

/// The part of an output that the picture covers, in logical pixels.
#[derive(Debug, PartialEq)]
struct Tile {
    corner: IVec2,
    size: IVec2,
}

impl Tile {
    /// The surroundings of the nose, as far as they are on an output of size
    /// `bounds`. `None` if they are not.
    ///
    /// The cut at the output's edge is needed because Hyprland squeezes a
    /// subsurface that sticks out of its parent instead of clipping it.
    fn around(nose: Vec2, reach: f32, scale: i32, bounds: IVec2) -> Option<Self> {
        // Subsurfaces can only be placed at whole logical pixels. With a
        // fractional scale most of those lie between physical ones, which would
        // blur the picture and make it tremble, so only use the ones that do not.
        let step = SCALE_UNIT / gcd(scale, SCALE_UNIT);
        let low = ((nose - reach) / step as f32).floor().as_ivec2() * step;
        let high = ((nose + reach) / step as f32).ceil().as_ivec2() * step;
        let corner = low.max(IVec2::ZERO);
        let size = high.min(bounds) - corner;
        size.cmpgt(IVec2::ZERO)
            .all()
            .then_some(Self { corner, size })
    }

    fn pixels(&self, scale: i32) -> IVec2 {
        (self.size * scale / SCALE_UNIT).max(IVec2::ONE)
    }
}

fn gcd(a: i32, b: i32) -> i32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

impl App {
    fn overlay_result(&mut self, result: Result<()>) {
        if let Err(e) = result {
            self.outcome = Some(Err(e));
        }
        self.invalidate();
    }
}

impl CompositorHandler for App {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: i32,
    ) {
        // The fractional-scale protocol tells us more precisely.
    }

    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: Transform,
    ) {
    }

    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: u32) {
        self.frame_done();
    }

    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
    }

    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
    }
}

impl OutputHandler for App {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.overlays.outputs
    }

    fn new_output(&mut self, _: &Connection, qh: &QueueHandle<Self>, output: WlOutput) {
        let result = self.overlays.add(output, qh);
        self.overlay_result(result);
    }

    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, output: WlOutput) {
        let info = self.overlays.outputs.info(&output);
        let position = info.and_then(|i| i.logical_position);
        let view = self.overlays.views.iter_mut().find(|v| v.output == output);
        if let (Some(view), Some(position)) = (view, position) {
            view.position = position.into();
            self.invalidate();
        }
    }

    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, output: WlOutput) {
        self.overlays.views.retain(|v| v.output != output);
        self.invalidate();
    }
}

impl LayerShellHandler for App {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) {
        self.overlays.views.retain(|v| v.layer != *layer);
        self.invalidate();
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        layer: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        let nothing = self.overlays.nothing.clone();
        let Some(view) = self.overlays.view_of(layer.wl_surface()) else {
            return;
        };
        let (width, height) = configure.new_size;
        if width == 0 || height == 0 {
            return;
        }
        view.size = IVec2::new(width as i32, height as i32);
        view.layer_viewport
            .set_destination(view.size.x, view.size.y);
        view.layer.wl_surface().attach(Some(&nothing), 0, 0);
        view.layer.wl_surface().damage_buffer(0, 0, 1, 1);
        view.layer.commit();
        self.invalidate();
    }
}

impl ShmHandler for App {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.overlays.shm
    }
}

impl ProvidesRegistryState for App {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.overlays.registry
    }
    registry_handlers![OutputState];
}

/// For objects that have no events, or none that matter here.
struct Silent;

macro_rules! silent {
    ($($interface:ty),* $(,)?) => {$(
        impl Dispatch2<$interface, App> for Silent {
            fn event(
                &self,
                _: &mut App,
                _: &$interface,
                _: <$interface as Proxy>::Event,
                _: &Connection,
                _: &QueueHandle<App>,
            ) {
            }
        }
    )*};
}

silent![
    WpSinglePixelBufferManagerV1,
    WpViewporter,
    WpViewport,
    WpFractionalScaleManagerV1,
];

impl Dispatch2<WlBuffer, App> for Silent {
    fn event(
        &self,
        _: &mut App,
        _: &WlBuffer,
        _: wl_buffer::Event,
        _: &Connection,
        _: &QueueHandle<App>,
    ) {
        // The transparent pixel is never written to again, so it does not
        // matter when the compositor is done with it.
    }
}

/// The surface that a fractional scale object is about.
struct ScaleOf(WlSurface);

impl Dispatch2<WpFractionalScaleV1, App> for ScaleOf {
    fn event(
        &self,
        app: &mut App,
        _: &WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        _: &Connection,
        _: &QueueHandle<App>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event
            && let Some(view) = app.overlays.view_of(&self.0)
            && scale > 0
        {
            view.scale = scale as i32;
            app.invalidate();
        }
    }
}

delegate_registry!(App);
delegate_dispatch2!(App);

#[cfg(test)]
mod tests {
    use super::*;

    const BOUNDS: IVec2 = IVec2::new(2880, 1620);

    #[test]
    fn tiles_sit_on_whole_physical_pixels_and_cover_the_reach() {
        for scale in [120, 144, 150, 160, 180, 210, 240] {
            for x in 200..400 {
                let nose = Vec2::new(x as f32 + 0.3, 700.0 - x as f32);
                let tile = Tile::around(nose, 97.0, scale, BOUNDS).unwrap();
                for edge in (tile.corner.to_array().into_iter()).chain(tile.size.to_array()) {
                    assert_eq!(edge * scale % SCALE_UNIT, 0, "scale {scale}");
                }
                let (low, high) = (tile.corner.as_vec2(), (tile.corner + tile.size).as_vec2());
                assert!((nose - 97.0).cmpge(low).all() && (nose + 97.0).cmple(high).all());
            }
        }
    }

    #[test]
    fn tiles_never_stick_out_of_the_output() {
        for nose in [Vec2::ZERO, BOUNDS.as_vec2(), Vec2::new(2900.0, -40.0)] {
            let tile = Tile::around(nose, 97.0, 160, BOUNDS).unwrap();
            assert!(tile.corner.cmpge(IVec2::ZERO).all());
            assert!((tile.corner + tile.size).cmple(BOUNDS).all());
        }
    }

    #[test]
    fn there_is_no_tile_away_from_the_output_or_before_it_has_a_size() {
        let around = |x, y, bounds| Tile::around(Vec2::new(x, y), 97.0, 160, bounds);
        assert_eq!(around(-100.0, 500.0, BOUNDS), None);
        assert_eq!(around(500.0, 1720.0, BOUNDS), None);
        assert_eq!(around(0.0, 0.0, IVec2::ZERO), None);
    }
}
