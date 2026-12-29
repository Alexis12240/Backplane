/** From light to the screen, the traced picture's and the moving view's: Khronos' PBR Neutral, which keeps a colour what it is and only rounds off
 * what is too bright (github.com/KhronosGroup/ToneMapping), then a little contrast. */
export const TONE_GLSL = `
vec3 toned(vec3 c) {
  c = max(c, vec3(0.0));
  float x = min(c.r, min(c.g, c.b)), off = x < 0.08 ? x - 6.25 * x * x : 0.04;
  c -= off;
  float peak = max(c.r, max(c.g, c.b));
  if (peak >= 0.76) {
    float d = 0.24, to = 1.0 - d * d / (peak + d - 0.76);
    c *= to / peak;
    c = mix(c, vec3(to), 1.0 - 1.0 / (0.15 * (peak - to) + 1.0));
  }
  vec3 s = mix(12.92 * c, 1.055 * pow(max(c, vec3(1e-6)), vec3(1.0 / 2.4)) - 0.055, step(vec3(0.0031308), c));
  return mix(s, s * s * (3.0 - 2.0 * s), 0.22);
}
// the light that comes out as a colour of the screen, for a scale's colours to be what its key says
vec3 untoned(vec3 s) {
  s = clamp(s, 0.0, 0.98);
  vec3 c = s;
  for (int i = 0; i < 3; i++) c -= (mix(c, c * c * (3.0 - 2.0 * c), 0.22) - s) / (0.78 + 1.32 * c * (1.0 - c));
  c = mix(c / 12.92, pow((c + 0.055) / 1.055, vec3(2.4)), step(vec3(0.04045), c));
  float peak = max(c.r, max(c.g, c.b));
  if (peak > 0.76) c *= (0.0576 / (1.0 - min(peak, 0.995)) + 0.52) / peak;
  float x = min(c.r, min(c.g, c.b));
  return c + (x < 0.04 ? sqrt(x / 6.25) - x : 0.04);
}
`;
/** The light that comes out as a colour of the screen (0 to 1 a channel). */
export function lightFor(shown: readonly number[]): [number, number, number] {
  const c = shown.map((s) => {
    let lo = 0, hi = 1;
    for (let i = 0; i < 40; i++) { const m = (lo + hi) / 2; if (m + (m * m * (3 - 2 * m) - m) * 0.22 < s) lo = m; else hi = m; }
    return lo <= 0.04045 ? lo / 12.92 : ((lo + 0.055) / 1.055) ** 2.4;
  });
  const peak = Math.max(...c), was = peak < 0.76 ? 1 : (0.0576 / (1 - Math.min(peak, 0.995)) + 0.52) / peak, least = Math.min(...c) * was;
  const off = least < 0.04 ? Math.sqrt(least / 6.25) - least : 0.04;
  return c.map((x) => x * was + off) as [number, number, number];
}
