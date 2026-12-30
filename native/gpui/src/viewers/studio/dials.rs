//! What the streamed renderer's panel sets: the light around the board, its colour, its layers and a cut through it. The names and the
//! order of the lights and of the colours are those of `native/sexcrandr/assets_src/ui_schema.json`.

/// Message keys of the lights, the studio's own lamps first.
pub const LIGHTS: [&str; 14] = [
    "sexcrandr.light.studio", "sexcrandr.light.softbox", "sexcrandr.light.crisp", "sexcrandr.light.ceiling", "sexcrandr.light.soft",
    "sexcrandr.light.redteal", "sexcrandr.light.neon", "sexcrandr.light.aero", "sexcrandr.light.machine", "sexcrandr.light.garage",
    "sexcrandr.light.loft", "sexcrandr.light.atrium", "sexcrandr.light.sunset", "sexcrandr.light.night",
];
/// The place in the renderer's list and the colour shown for it. The first is the board's own.
pub const COLOURS: [(usize, Option<u32>); 9] = [
    (8, None), (2, Some(0x105938)), (0, Some(0x22242a)), (1, Some(0x15171e)), (4, Some(0x164f8a)),
    (3, Some(0x740d1c)), (6, Some(0x4f2175)), (7, Some(0xe07c00)), (5, Some(0xe9e9e4)),
];
/// Message keys of the ways a cut goes, and the renderer's name for each.
pub const CUTS: [(&str, char); 3] = [("sexcrandr.cut.width", 'X'), ("sexcrandr.cut.depth", 'Y'), ("sexcrandr.cut.height", 'Z')];
const LAYERS: [&str; 4] = ["components", "solder", "silk", "copper"];

#[derive(Clone, Debug, PartialEq)]
pub struct Dials {
    pub light: usize,
    pub colour: usize,
    /// Strength of the light around and of the main lamp, in % of what they start with.
    pub around: i32,
    pub lamp: i32,
    /// Degrees the lights are turned.
    pub turn: i32,
    /// Shown or not, as `LAYERS`. The last shows the copper alone.
    pub layers: [bool; 4],
    pub cut: Option<usize>,
    /// Where along that way the cut is, in %, and whether what lies past it is what stays.
    pub at: i32,
    pub far: bool,
}
impl Default for Dials {
    fn default() -> Self {
        Self { light: 0, colour: 8, around: 100, lamp: 100, turn: 0, layers: [true, true, true, false], cut: None, at: 50, far: false }
    }
}
impl Dials {
    /// What an action changes, as commands for the renderer, or None when it is no action of these.
    pub fn act(&mut self, action: &str) -> Option<String> {
        let step = |less: bool| if less { -1 } else { 1 };
        let out = match action {
            "air-" | "air+" => {
                self.light = (self.light as i32 + step(action == "air-")).rem_euclid(LIGHTS.len() as i32) as usize;
                format!("put hdri {}\n", self.light) // i18n-ok: renderer protocol
            }
            "around-" | "around+" => {
                self.around = (self.around + 10 * step(action == "around-")).clamp(0, 400);
                format!("put env {}\n", 0.006 * self.around as f32) // i18n-ok: renderer protocol
            }
            "lamp-" | "lamp+" => {
                self.lamp = (self.lamp + 10 * step(action == "lamp-")).clamp(0, 250);
                format!("put key {}\n", 0.0195 * self.lamp as f32) // i18n-ok: renderer protocol
            }
            "turn-" | "turn+" => {
                self.turn += 15 * step(action == "turn-");
                self.turn = (self.turn + 180).rem_euclid(360) - 180;
                format!("put rotation {}\n", self.turn) // i18n-ok: renderer protocol
            }
            _ => {
                let (kind, v) = action.split_once(':')?;
                match kind {
                    "colour" => {
                        self.colour = v.parse().ok().filter(|&n| n < COLOURS.len())?;
                        format!("put finish {}\n", self.colour) // i18n-ok: renderer protocol
                    }
                    "layer" => {
                        let i = LAYERS.iter().position(|&l| l == v)?;
                        self.layers[i] = !self.layers[i];
                        format!("set {v} {}\n", u8::from(self.layers[i])) // i18n-ok: renderer protocol
                    }
                    "cut" => {
                        match v {
                            "off" => self.cut = None,
                            "far" => self.far = !self.far,
                            _ => self.cut = Some(v.parse().ok().filter(|&n| n < CUTS.len())?),
                        }
                        self.sawn()
                    }
                    "at" => {
                        self.at = v.parse::<i32>().ok()?.clamp(2, 98);
                        self.sawn()
                    }
                    _ => return None,
                }
            }
        };
        Some(out)
    }
    /// All that is not as a renderer starts with it, for another one that takes over.
    pub fn all(&self) -> String {
        let (start, mut out) = (Self::default(), String::new());
        for (set, line) in [
            (self.light != start.light, format!("put hdri {}\n", self.light)), // i18n-ok: renderer protocol
            (self.colour != start.colour, format!("put finish {}\n", self.colour)), // i18n-ok: renderer protocol
            (self.around != start.around, format!("put env {}\n", 0.006 * self.around as f32)), // i18n-ok: renderer protocol
            (self.lamp != start.lamp, format!("put key {}\n", 0.0195 * self.lamp as f32)), // i18n-ok: renderer protocol
            (self.turn != start.turn, format!("put rotation {}\n", self.turn)), // i18n-ok: renderer protocol
        ] {
            if set {
                out += &line;
            }
        }
        for (i, name) in LAYERS.iter().enumerate() {
            if self.layers[i] != start.layers[i] {
                out += &format!("set {name} {}\n", u8::from(self.layers[i])); // i18n-ok: renderer protocol
            }
        }
        if self.cut.is_some() {
            out += &self.sawn();
        }
        out
    }
    fn sawn(&self) -> String {
        let ends = if self.far { (self.at, 100) } else { (0, self.at) };
        let mut out = String::new();
        for (i, (_, axis)) in CUTS.iter().enumerate() {
            let on = self.cut == Some(i);
            if on {
                out += &format!("put min{axis} {}\nput max{axis} {}\n", ends.0, ends.1); // i18n-ok: renderer protocol
            }
            out += &format!("set clip{axis} {}\n", u8::from(on)); // i18n-ok: renderer protocol
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_lights_and_colours_are_the_renderers_own() {
        let schema: serde_json::Value = serde_json::from_str(include_str!("../../../../sexcrandr/assets_src/ui_schema.json")).unwrap();
        assert_eq!(schema["hdris"].as_array().unwrap().len(), LIGHTS.len());
        let finishes = schema["finishes"].as_array().unwrap();
        assert_eq!(finishes.len(), COLOURS.len());
        for (at, colour) in COLOURS {
            let shown = colour.map_or("#ffffff".into(), |c| format!("#{c:06x}"));
            assert_eq!(finishes[at][1].as_str().unwrap(), shown);
        }
        let start = &schema["defaults"];
        assert_eq!((start["env"].as_f64(), start["key"].as_f64(), start["finish"].as_u64()), (Some(0.6), Some(1.95), Some(8)));
    }
    #[test]
    fn a_cut_is_one_way_at_a_time_and_keeps_either_end() {
        let mut d = Dials::default();
        assert_eq!(d.act("cut:0").unwrap(), "put minX 0\nput maxX 50\nset clipX 1\nset clipY 0\nset clipZ 0\n");
        assert_eq!(d.act("at:30").unwrap().lines().nth(1), Some("put maxX 30"));
        assert!(d.act("cut:far").unwrap().starts_with("put minX 30\nput maxX 100\n"));
        assert!(d.act("cut:2").unwrap().contains("set clipX 0\nset clipY 0\nput minZ 30"));
        assert_eq!(d.act("cut:off").unwrap(), "set clipX 0\nset clipY 0\nset clipZ 0\n");
        assert_eq!(d.act("at:0").map(|_| d.at), Some(2)); // something is always left
        assert!(d.act("cut:3").is_none() && d.act("at:x").is_none() && d.act("fit").is_none());
    }
    #[test]
    fn another_renderer_is_told_all_that_was_changed() {
        let mut d = Dials::default();
        assert_eq!(d.all(), "");
        let said: String = ["air+", "colour:4", "around-", "lamp+", "turn+", "layer:silk", "cut:1"].iter().filter_map(|a| d.act(a)).collect();
        assert_eq!(d.all(), said);
    }
    #[test]
    fn the_dials_stay_in_their_ranges() {
        let mut d = Dials::default();
        assert_eq!(d.act("air-").unwrap(), "put hdri 13\n");
        assert_eq!(d.act("air+").unwrap(), "put hdri 0\n");
        for _ in 0..13 { d.act("turn+"); }
        assert_eq!(d.turn, -165);
        for _ in 0..99 { d.act("lamp+"); d.act("around-"); }
        assert_eq!((d.lamp, d.around), (250, 0));
        assert_eq!(d.act("layer:copper").unwrap(), "set copper 1\n");
        assert!(d.act("layer:mask").is_none() && d.act("colour:9").is_none());
    }
}
