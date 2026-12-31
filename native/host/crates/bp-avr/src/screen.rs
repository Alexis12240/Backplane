//! A 128 x 64 OLED on the two-wire bus, by the sheet of its driver, the SSD1306 (Solomon Systech, rev. 1.1). What it is sent goes into its memory, and
//! `picture` is what its glass shows of it. Its own scrolling (26h to 2Fh) is taken and not done.

pub struct Screen {
    pub address: u8, ram: [u8; 1024], /** none yet: the first byte after its address is a control byte */ control: Option<u8>, command: Vec<u8>,
    mode: u8, columns: (u8, u8), pages: (u8, u8), column: u8, page: u8, first: u8, offset: u8, rows: u8, turned: (bool, bool), pub contrast: u8, all: bool, inverse: bool, pub on: bool, pump: bool,
    /** a byte it does not know came as a command */ pub unknown: Option<u8>, /** counts what it was sent, to tell when the picture is another */ pub news: u64,
}
impl Screen {
    pub fn new(address: u8) -> Screen { Screen { address, ram: [0; 1024], control: None, command: vec![], mode: 2, columns: (0, 127), pages: (0, 7), column: 0, page: 0, first: 0, offset: 0, rows: 64, turned: (false, false), contrast: 0x7f, all: false, inverse: false, on: false, pump: false, unknown: None, news: 0 } }
    /// As its reset does, when its supply comes. (Its memory is not cleared by a reset: after a supply that comes it is anything, here empty.)
    pub fn reset(&mut self) { let news = self.news + 1; *self = Screen::new(self.address); self.news = news }
    pub fn start(&mut self) { self.control = None }
    pub fn write(&mut self, v: u8) {
        self.news += 1;
        match self.control {
            None => self.control = Some(v),
            // (Co: one byte follows, and then a control byte again)
            Some(c) => { if c & 0x40 != 0 { self.data(v) } else { self.order(v) } if c & 0x80 != 0 { self.control = None } }
        }
    }
    fn data(&mut self, v: u8) {
        self.ram[usize::from(self.page) * 128 + usize::from(self.column)] = v;
        let (c, p) = (self.columns, self.pages);
        let next = |at: u8, (a, b): (u8, u8), last: u8| if at == b { (a, true) } else { (if at == last { 0 } else { at + 1 }, false) };
        match self.mode {
            0 => { let (to, over) = next(self.column, c, 127); self.column = to; if over { self.page = next(self.page, p, 7).0 } }
            1 => { let (to, over) = next(self.page, p, 7); self.page = to; if over { self.column = next(self.column, c, 127).0 } }
            _ => self.column = (self.column + 1) & 127,
        }
    }
    fn order(&mut self, v: u8) {
        self.command.push(v);
        let need = match self.command[0] { 0x20 | 0x81 | 0x8d | 0xa8 | 0xd3 | 0xd5 | 0xd9 | 0xda | 0xdb => 2, 0x21 | 0x22 | 0xa3 => 3, 0x26 | 0x27 => 7, 0x29 | 0x2a => 6, _ => 1 };
        if self.command.len() < need { return }
        let c = std::mem::take(&mut self.command);
        match c[0] {
            n @ 0..=0x0f if self.mode == 2 => self.column = self.column & 0x70 | n,
            n @ 0x10..=0x1f if self.mode == 2 => self.column = self.column & 0x0f | (n & 7) << 4,
            0x20 => self.mode = (c[1] & 3).min(2),
            0x21 => { self.columns = (c[1] & 127, c[2] & 127); self.column = self.columns.0 }
            0x22 => { self.pages = (c[1] & 7, c[2] & 7); self.page = self.pages.0 }
            n @ 0x40..=0x7f => self.first = n & 63,
            0x81 => self.contrast = c[1],
            0x8d => self.pump = c[1] & 4 != 0,
            n @ 0xa0..=0xa1 => self.turned.0 = n & 1 == 1,
            n @ 0xa4..=0xa5 => self.all = n & 1 == 1,
            n @ 0xa6..=0xa7 => self.inverse = n & 1 == 1,
            0xa8 => if c[1] & 63 >= 15 { self.rows = (c[1] & 63) + 1 },
            n @ 0xae..=0xaf => self.on = n & 1 == 1,
            n @ 0xb0..=0xb7 if self.mode == 2 => self.page = n & 7,
            0xc0..=0xc7 => self.turned.1 = false,
            0xc8..=0xcf => self.turned.1 = true,
            0xd3 => self.offset = c[1] & 63,
            0..=0x1f | 0x26 | 0x27 | 0x29 | 0x2a | 0x2e | 0x2f | 0xa3 | 0xb0..=0xb7 | 0xd5 | 0xd9 | 0xda | 0xdb | 0xe3 => {}
            n => self.unknown = Some(n),
        }
    }
    /// Whether anything can be lit: its panel is fed by the driver's own charge pump, which the program has to start (8Dh 14h).
    pub fn lit(&self) -> bool { self.on && self.pump }
    /// What the glass shows: 64 rows of 16 bytes from the top left, with the panel's flat cable at the bottom, a lit dot a 1 (the first is the high bit).
    pub fn picture(&self) -> [u8; 1024] {
        let mut out = [0; 1024];
        if !self.lit() { return out }
        for com in 0..64u8 {
            // the row of the picture that this line is driven with
            let row = if self.turned.1 { (self.rows.wrapping_sub(1).wrapping_sub(com)) & 63 } else { com };
            if com >= self.rows { continue }
            let from = (row + self.offset + self.first) & 63;
            for seg in 0..128u8 {
                let column = if self.turned.0 { 127 - seg } else { seg };
                let dot = self.all || (self.ram[usize::from(from / 8) * 128 + usize::from(column)] >> (from % 8) & 1 == 1) != self.inverse;
                if dot { let (x, y) = (usize::from(127 - seg), usize::from(63 - com)); out[y * 16 + x / 8] |= 0x80 >> (x % 8) }
            }
        }
        out
    }
}
