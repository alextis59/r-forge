//! Aspect correction for Forge Adventure's stretched viewport.
pub fn width_correction(world: (f32, f32), screen: (f32, f32)) -> f32 {
    if world.0 <= 0. || world.1 <= 0. || screen.0 <= 0. || screen.1 <= 0. {
        return 1.;
    }
    (world.0 / world.1) / (screen.0 / screen.1)
}
