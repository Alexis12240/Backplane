// Lamps as the light sources they are: a chip in a body of resin. HeatLayer::prepare fills the list from what the circuit does, in the
// scene's own light, whose measure is in Heat.cpp (kStudioLux). pathtrace.wgsl and deferred_lighting.wgsl are compiled with this in front.
//
// The light a lamp throws follows its data sheet: the intensity along its axis and the angle at which half of it is left, as the power of a
// cosine, and the share the resin clouds goes to all sides, most of it still the way it went. What is seen of the body is the light of the chip that the resin scatters
// toward the eye on the way (single scattering from a point: Kulla and Fajardo, Importance Sampling Techniques for Path Tracing in
// Participating Media, EGSR 2012), dimmed by the resin's own colour (Beer and Lambert).
struct Lamp {
    chip  : vec4<f32>, // where it is; its radius, m
    body  : vec4<f32>, // the middle of its lens; the radius of a sphere of the lens's width
    up    : vec4<f32>, // where it shines; the power of the cosine
    light : vec4<f32>, // along its axis, candela in the scene's light; the share that is clouded
    resin : vec4<f32>, // what 4 mm of the resin leave of each colour; mm between two scatters
    reach : vec4<f32>, // the radius of a sphere round the lens; all the light it gives, in units of `light`; what the chip gives for that, as it is seen from without
};
struct Lamps { count : u32, a : u32, b : u32, c : u32, lamp : array<Lamp> };

// A bound of its own on every loop over them: llvmpipe reads a count of anything where no pixel of a group is left, and fell over.
const MOST_LAMPS : u32 = 256u;
const LAMP_PI : f32 = 3.14159265359;

// Where the light that the resin has scattered leaves it, 1 for the same on all sides: test/sexcrandr/resin_test.py follows it through a bullet of
// 5 and of 3 mm and through a flat body, and this lies between them.
fn cloudedGoes(c : f32) -> f32 { return 0.83 + c * (0.6 + 0.5 * c); }

fn lampIntensity(l : Lamp, away : vec3<f32>) -> vec3<f32> {
    let c = max(0.0, dot(away, l.up.xyz));
    return l.light.rgb * mix(pow(c, l.up.w), l.reach.y / (4.0 * LAMP_PI) * cloudedGoes(dot(away, l.up.xyz)), l.light.w);
}
// The same inside the resin, before its surface bends it, by what is seen of it from without: a chip on a flat base, and a little to the side.
fn chipIntensity(l : Lamp, away : vec3<f32>) -> vec3<f32> {
    return l.light.rgb * (l.reach.z * l.reach.y / LAMP_PI * (0.8 * max(0.0, dot(away, l.up.xyz)) + 0.05));
}
// What a way of so many metres through the resin leaves.
fn resinLeaves(l : Lamp, way : f32) -> vec3<f32> { return pow(l.resin.rgb, vec3<f32>(way / 0.004)) * exp(-way * 1000.0 / l.resin.w); }

// How much of what a grain in the resin scatters goes on at an angle of that cosine, for a steradian (Henyey and Greenstein, 1941).
// Mie's theory gives 0.88 to 0.96 for silica or chalk of 0.5 to 1 um in epoxy, and 0.5 to 0.7 for most sizes of titania: between them.
const ONWARD : f32 = 0.7;
fn goesOn(c : f32) -> f32 {
    let b = 1.0 + ONWARD * ONWARD - 2.0 * ONWARD * c;
    return (1.0 - ONWARD * ONWARD) / (4.0 * LAMP_PI * b * sqrt(b));
}

// The chip's light scattered to `eye` along the first `far` metres of a way through the resin, looked for at one place, u of the angle the
// way is seen under from the chip.
fn lampHaze(l : Lamp, eye : vec3<f32>, dir : vec3<f32>, far : f32, u : f32) -> vec3<f32> {
    let along = dot(l.chip.xyz - eye, dir);
    let off = max(length(eye + dir * along - l.chip.xyz), l.chip.w * 0.5);
    let a = atan2(-along, off);
    let b = atan2(far - along, off);
    let t = clamp(along + off * tan(mix(a, b, u)), 0.0, far);
    let to = eye + dir * t - l.chip.xyz;
    let r = max(length(to), l.chip.w * 0.5);
    // one over the distance squared and the density of u cancel but for the angle
    return chipIntensity(l, to / r) * resinLeaves(l, t + r) * ((b - a) / off * 1000.0 / l.resin.w * goesOn(-dot(to, dir) / r));
}
// And what has scattered more than once, for the pictures that do not follow it: as far from a source its light goes as diffusion has it,
// falling as the distance (Stam, Multiple Scattering as a Diffusion Process, 1995). In a small body much of it leaves: MIST is the share
// that stays, set by comparing with travel() in pathtrace.wgsl.
const MIST : f32 = 0.6;
fn lampGlow(l : Lamp, eye : vec3<f32>, dir : vec3<f32>, far : f32, u : f32) -> vec3<f32> {
    let along = dot(l.chip.xyz - eye, dir);
    let off = max(length(eye + dir * along - l.chip.xyz), l.chip.w * 0.5);
    let a = atan2(-along, off);
    let b = atan2(far - along, off);
    let t = clamp(along + off * tan(mix(a, b, u)), 0.0, far);
    let r = length(vec2<f32>(t - along, off));
    let s = 1000.0 / l.resin.w;
    let stays = pow(l.resin.rgb, vec3<f32>((t + r) / 0.004)) * exp(-(1.0 - ONWARD) * s * t);
    return lampHaze(l, eye, dir, far, u) + l.light.rgb * stays * (MIST * l.reach.z * l.reach.y * s * s * (b - a) * r / (off * 16.0 * LAMP_PI * LAMP_PI));
}
// The chip itself, where the way runs through it.
fn lampChip(l : Lamp, eye : vec3<f32>, dir : vec3<f32>, far : f32) -> vec3<f32> {
    let along = dot(l.chip.xyz - eye, dir);
    if (along < 0.0 || along > far || length(eye + dir * along - l.chip.xyz) > l.chip.w) { return vec3<f32>(0.0); }
    return chipIntensity(l, -dir) * resinLeaves(l, along) / (LAMP_PI * l.chip.w * l.chip.w);
}
