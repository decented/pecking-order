// Shared by the course compiler and the simulation.
pub const WIDTH_FACTOR: f32 = 85.0 / 68.0;
pub const LENGTH_FACTOR: f32 = 136.5 / 109.0;

/// Centre x and width in the original course coordinates. The positive-z
/// approach runs beside the low service walkway, whose edge is at x=15.2.
pub const fn pit_spur(north: bool) -> (f32, f32) {
    if north { (18.25, 5.) } else { (-13., 8.) }
}
