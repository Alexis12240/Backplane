//! An ATmega328P that runs a compiled program (docs/kicad-sim.md, "A program on a chip"): the AVR core by the instruction set manual (Microchip
//! DS40002198) and what is around it by the chip's datasheet (DS40002061): ports, pin interrupts, the three timers with their PWM, the converter, the
//! serial port's way out, the two-wire bus as its master, SPI as a master with nobody on it, and the EEPROM. Time is counted in cycles, and nothing here
//! knows of volts: the hub's kicad/chips.rs puts the pins on the board.
//!
//! Checked against avr8js, an open emulator, on 200000 instructions at random. Not here: the watchdog, the bootloader's writes to flash, a serial port that hears, the two-wire bus as a slave, input capture.

pub mod screen;

/// What is on the two-wire bus. `true`: it answered.
pub trait Wire { fn start(&mut self, address: u8, read: bool) -> bool; fn write(&mut self, v: u8) -> bool; fn read(&mut self) -> u8; fn stop(&mut self); }

pub const FLASH: usize = 0x8000;
const RAM: usize = 0x900;
const SREG: usize = 0x5f;
const SPL: usize = 0x5d;
const SPH: usize = 0x5e;
const C: u8 = 1;
const Z: u8 = 2;
const N: u8 = 4;
const V: u8 = 8;
const S: u8 = 16;
const H: u8 = 32;
const T: u8 = 64;
const I: u8 = 128;

#[derive(Default, Clone)]
struct Timer { tccr: [u8; 2], count: u16, ocr: [u16; 2], /** what a PWM takes up at its turn */ next: [u16; 2], icr: u16, flags: u8, mask: u8, down: bool, /** the cycle the count stands at */ at: u64, high: [bool; 2], wide: bool, temp: u8, two: bool }
#[derive(PartialEq, Clone, Copy)]
enum Wave { Plain, Clear, Fast, Slope }
impl Timer {
    fn mode(&self) -> u8 { if self.wide { self.tccr[0] & 3 | self.tccr[1] >> 1 & 12 } else { self.tccr[0] & 3 | self.tccr[1] >> 1 & 4 } }
    /// How it counts, and up to what.
    fn wave(&self) -> (Wave, u16) {
        let (a, i) = (self.ocr[0], self.icr);
        if self.wide {
            match self.mode() { 0 => (Wave::Plain, 0xffff), m @ 1..=3 => (Wave::Slope, 0xff | ((1u16 << (7 + m)) - 1)), 4 => (Wave::Clear, a), m @ 5..=7 => (Wave::Fast, (1u16 << (3 + m)) - 1), 8 | 10 => (Wave::Slope, i), 9 | 11 => (Wave::Slope, a), 12 => (Wave::Clear, i), 14 => (Wave::Fast, i), 15 => (Wave::Fast, a), _ => (Wave::Plain, 0xffff) }
        } else { match self.mode() { 1 => (Wave::Slope, 0xff), 2 => (Wave::Clear, a), 3 => (Wave::Fast, 0xff), 5 => (Wave::Slope, a), 7 => (Wave::Fast, a), _ => (Wave::Plain, 0xff) } }
    }
    fn every(&self) -> u64 { let s = self.tccr[1] & 7; if self.two { [0, 1, 8, 32, 64, 128, 256, 1024][s as usize] } else { [0, 1, 8, 64, 256, 1024, 0, 0][s as usize] } }
    fn com(&self, n: usize) -> u8 { self.tccr[0] >> (6 - 2 * n) & 3 }
    /// Whether the timer has the pin of its output A or B.
    fn has(&self, n: usize) -> bool {
        let (c, (w, top)) = (self.com(n), self.wave());
        match c { 0 => false, 1 if w == Wave::Fast || w == Wave::Slope => n == 0 && top == self.ocr[0] && (self.wide && self.mode() > 8 || !self.wide && self.mode() > 4), _ => true }
    }
    /// The count's own ticks up to the cycle `now`, going from one that matters to the next.
    fn sync(&mut self, now: u64) {
        let every = self.every();
        if every == 0 { self.at = now; return }
        // (the divider runs free: ticks fall on its multiples)
        let mut left = now / every - self.at / every;
        self.at = now;
        while left > 0 {
            let calm = self.calm().min(left);
            if calm > 0 { if self.down { self.count -= calm as u16 } else { self.count += calm as u16 } left -= calm; }
            if left == 0 { break }
            self.tick(); left -= 1;
        }
    }
    /// How many ticks go by with nothing but the count.
    fn calm(&self) -> u64 {
        let (w, top) = self.wave();
        let c = self.count;
        let mut n = if self.down { c } else { let end = if c <= top { top } else if self.wide { 0xffff } else { 0xff }; end - c };
        for o in self.ocr { if self.down { if o <= c { n = n.min(c - o) } } else if o >= c { n = n.min(o - c) } }
        if w == Wave::Slope && self.down && c == 0 { 0 } else { u64::from(n) }
    }
    fn tick(&mut self) {
        let (w, top) = self.wave();
        let (c, max) = (self.count, if self.wide { 0xffff } else { 0xff });
        for n in 0..2 {
            if c != self.ocr[n] { continue }
            self.flags |= 2 << n;
            let up = !self.down;
            self.high[n] = match (self.com(n), w) {
                (1, _) => !self.high[n],
                (2, Wave::Slope) => if c == top { true } else if c == 0 { false } else { !up },
                (3, Wave::Slope) => if c == top { false } else if c == 0 { true } else { up },
                (2, _) => false, (3, _) => true, _ => self.high[n],
            };
        }
        if w == Wave::Slope {
            if self.down { if c == 0 { self.down = false; self.flags |= 1; self.count = 1.min(top) } else { self.count = c - 1 } }
            else if c >= top { self.down = true; self.ocr = self.next; self.count = c.min(top).saturating_sub(1) } else { self.count = c + 1 }
            if self.down && self.count == 0 && top <= 1 { self.down = false }
            return
        }
        self.down = false;
        if c == top && w != Wave::Plain || c == max {
            if c == max || w == Wave::Fast { self.flags |= 1 }
            self.count = 0;
            if w == Wave::Fast { self.ocr = self.next; for n in 0..2 { match self.com(n) { 2 => self.high[n] = true, 3 => self.high[n] = false, _ => {} } } }
        } else { self.count = c + 1 }
    }
    /// The cycle after `now` at which something it does can matter.
    fn due(&self, now: u64) -> u64 {
        let every = self.every();
        if every == 0 { return u64::MAX }
        (now / every + self.calm() + 1) * every
    }
    fn set(&mut self, n: usize, v: u16) { self.next[n] = v; if !matches!(self.wave().0, Wave::Fast | Wave::Slope) { self.ocr[n] = v } }
}

pub struct Avr {
    flash: Vec<u16>, d: [u8; RAM], pc: u16, pub cycles: u64, eeprom: Vec<u8>,
    timers: [Timer; 3], /** when anything around the core has to be looked at next */ next: u64, irq: bool, hold: bool, asleep: bool,
    /** what the pins get from outside: their level by port (B, C, D), and the converter's channels, volts */ pub level: [u8; 3], pub analog: [f64; 8], pub supply: f64, /** the volts at AREF */ pub aref: f64,
    /** the ports as last told: which pins drive, and how */ pub ddr: [u8; 3], pub port: [u8; 3], pub changed: bool,
    pin_flags: u8, adc: u64, sent: Vec<u64>, pub said: Vec<u8>, serial_flags: u8, spi: u64,
    pub wire: Box<dyn Wire + Send>, /** both lines of the bus are up when nobody pulls them */ pub wire_up: bool, bus: Bus, bus_at: u64,
    /** an instruction the chip does not have */ pub lost: Option<u16>,
}
#[derive(PartialEq, Clone, Copy)]
enum Bus { Idle, Started, Writing, Reading, Lost }

impl Avr {
    pub fn new(program: &[u8], wire: Box<dyn Wire + Send>) -> Avr {
        let mut flash = vec![0xffff; FLASH / 2];
        for (i, b) in program.chunks(2).take(FLASH / 2).enumerate() { flash[i] = u16::from_le_bytes([b[0], *b.get(1).unwrap_or(&0xff)]) }
        let mut a = Avr { flash, d: [0; RAM], pc: 0, cycles: 0, eeprom: vec![0xff; 1024], timers: Default::default(), next: 0, irq: false, hold: false, asleep: false, level: [0; 3], analog: [0.0; 8], supply: 5.0, aref: 5.0,
            ddr: [0; 3], port: [0; 3], changed: false, pin_flags: 0, adc: 0, sent: vec![], said: vec![], serial_flags: 0x20, spi: 0, wire, wire_up: true, bus: Bus::Idle, bus_at: 0, lost: None };
        a.reset(); a
    }
    /// As its reset pin does: the program begins again, its memory (but the EEPROM) with it.
    pub fn reset(&mut self) {
        let was = self.cycles;
        self.d = [0; RAM]; self.pc = 0; self.timers = Default::default(); self.timers[1].wide = true; self.timers[2].two = true;
        for t in &mut self.timers { t.at = was }
        (self.d[SPL], self.d[SPH]) = (0xff, 8);
        (self.irq, self.hold, self.asleep, self.pin_flags, self.adc, self.spi, self.bus, self.bus_at, self.serial_flags, self.next, self.lost) = (false, false, false, 0, 0, 0, Bus::Idle, 0, 0x20, 0, None);
        self.sent.clear(); self.d[0xb9] = 0xf8; self.d[0xbb] = 0xff; self.d[0xb8] = 0; self.d[0xc2] = 6; self.d[0x4c] = 0;
        self.ports();
    }
    /// Runs up to the cycle `to`, or to the first change of a pin before it.
    pub fn run(&mut self, to: u64) {
        self.changed = false;
        while self.cycles < to && !self.changed {
            if self.cycles >= self.next { self.around() }
            if self.irq && !self.hold && self.d[SREG] & I != 0 { self.interrupt() }
            self.hold = false;
            if self.asleep || self.lost.is_some() { self.cycles = self.next.min(to).max(self.cycles + 1); continue }
            self.one();
        }
        if self.cycles >= self.next { self.around() }
    }
    /// The level of the pins as the board has them now.
    pub fn hear(&mut self, level: [u8; 3]) {
        for p in 0..3 {
            let moved = (level[p] ^ self.level[p]) & !self.ddr[p];
            if p == 2 { for n in 0..2u8 { if moved & 4 << n != 0 { let up = level[2] & 4 << n != 0; match self.d[0x69] >> (2 * n) & 3 { 1 => self.pin_flags |= 1 << n, 2 if !up => self.pin_flags |= 1 << n, 3 if up => self.pin_flags |= 1 << n, _ => {} } } } }
            if moved & self.d[0x6b + p] != 0 { self.pin_flags |= 4 << p }
        }
        self.level = level; self.pending();
    }

    // ---- around the core

    fn around(&mut self) {
        let now = self.cycles;
        for t in &mut self.timers { t.sync(now) }
        if self.adc != 0 && now >= self.adc { self.convert() }
        while self.sent.first().is_some_and(|t| now >= *t) { self.sent.remove(0); self.serial_flags |= 0x20; if self.sent.is_empty() { self.serial_flags |= 0x40 } }
        if self.spi != 0 && now >= self.spi { self.spi = 0; self.d[0x4d] |= 0x80; self.d[0x4e] = 0xff }
        if self.bus_at != 0 && now >= self.bus_at { if self.wire_up { self.bus_at = 0; self.bus_step() } else { self.bus_at = now + 1600 } }
        self.ports(); self.pending(); self.plan();
    }
    fn plan(&mut self) {
        let now = self.cycles;
        let mut n = self.timers.iter().map(|t| t.due(now)).min().unwrap_or(u64::MAX);
        for t in [self.adc, self.spi, self.bus_at, self.sent.first().copied().unwrap_or(0)] { if t != 0 { n = n.min(t) } }
        self.next = n;
    }
    /// What the pins put out: the port's bits, and a timer's in their place where it has the pin.
    fn ports(&mut self) {
        let mut port = [self.d[0x25], self.d[0x28], self.d[0x2b]];
        let mut ddr = [self.d[0x24], self.d[0x27], self.d[0x2a]];
        for (t, n, p, bit) in [(0, 0, 2, 6), (0, 1, 2, 5), (1, 0, 0, 1), (1, 1, 0, 2), (2, 0, 0, 3), (2, 1, 2, 3)] {
            if ddr[p] >> bit & 1 == 1 && self.timers[t].has(n) { port[p] = port[p] & !(1 << bit) | u8::from(self.timers[t].high[n]) << bit }
        }
        // (the two-wire bus and the serial port take their pins)
        if self.d[0xbc] & 4 != 0 { ddr[1] &= !0x30 }
        if self.d[0xc1] & 8 != 0 { ddr[2] |= 2; port[2] |= 2 }
        if (ddr, port) != (self.ddr, self.port) { (self.ddr, self.port, self.changed) = (ddr, port, true) }
    }
    /// The interrupts that wait, by their vectors.
    fn waiting(&self) -> u32 {
        let mut w = u32::from(self.pin_flags & self.d[0x3d]  & 3) << 1 | u32::from(self.pin_flags >> 2 & self.d[0x68] & 7) << 3;
        // (a pin held low asks for as long as it is, where that is what it is set to)
        for n in 0..2 { if self.d[0x3d] >> n & 1 == 1 && self.d[0x69] >> (2 * n) & 3 == 0 && self.level[2] >> (2 + n) & 1 == 0 { w |= 2 << n } }
        for (t, v) in [(2, 7), (1, 11), (0, 14)] { let f = u32::from(self.timers[t].flags & self.timers[t].mask); w |= (f >> 1 & 3) << v | (f & 1) << (v + 2) }
        if self.d[0x4d] & self.d[0x4c] & 0x80 != 0 { w |= 1 << 17 }
        let s = self.serial_flags & self.d[0xc1];
        w |= u32::from(s >> 5 & 1) << 19 | u32::from(s >> 6 & 1) << 20;
        if self.d[0x7a] & 0x18 == 0x18 { w |= 1 << 21 }
        if self.d[0x3f] & 0xa == 8 { w |= 1 << 22 }
        if self.d[0xbc] & 0x81 == 0x81 { w |= 1 << 24 }
        w
    }
    fn pending(&mut self) { self.irq = self.waiting() != 0; if self.irq { self.asleep = false } }
    fn interrupt(&mut self) {
        let w = self.waiting();
        if w == 0 { self.irq = false; return }
        let v = w.trailing_zeros() as u16;
        match v { 1 | 2 => self.pin_flags &= !(1 << (v - 1)), 3..=5 => self.pin_flags &= !(1 << (v - 1)), 7..=9 => self.timers[2].flags &= !([2, 4, 1][v as usize - 7]), 11..=13 => self.timers[1].flags &= !([2, 4, 1][v as usize - 11]),
            14..=16 => self.timers[0].flags &= !([2, 4, 1][v as usize - 14]), 17 => self.d[0x4d] &= 0x7f, 20 => self.serial_flags &= !0x40, 21 => self.d[0x7a] &= !0x10, _ => {} }
        self.push16(self.pc); self.d[SREG] &= !I; self.pc = 2 * v; self.cycles += 4;
        self.pending();
    }
    fn convert(&mut self) {
        self.adc = 0;
        let (m, a) = (self.d[0x7c], self.d[0x7a]);
        let volts = match m & 15 { n @ 0..=7 => self.analog[n as usize], 14 => 1.1, _ => 0.0 };
        let of = match m >> 6 { 0 => self.aref, 1 => self.supply, _ => 1.1 };
        let mut v = if of > 0.0 { (volts / of * 1024.0).clamp(0.0, 1023.0) as u16 } else { 1023 };
        if m & 0x20 != 0 { v <<= 6 }
        [self.d[0x78], self.d[0x79]] = v.to_le_bytes();
        self.d[0x7a] = a | 0x10;
        if a & 0x20 != 0 && self.d[0x7b] & 7 == 0 { self.adc = self.cycles + 13 * self.adc_every() } else { self.d[0x7a] &= !0x40 }
    }
    fn adc_every(&self) -> u64 { 1 << (self.d[0x7a] & 7).max(1) }
    fn bus_step(&mut self) {
        let cr = self.d[0xbc];
        let (dr, more) = (self.d[0xbb], cr & 0x40 != 0);
        let status = if cr & 0x20 != 0 { let s = if self.bus == Bus::Idle { 0x08 } else { 0x10 }; self.bus = Bus::Started; s } else {
            match self.bus {
                Bus::Started => { let read = dr & 1 == 1; let ok = self.wire.start(dr >> 1, read); self.bus = if !ok { Bus::Lost } else if read { Bus::Reading } else { Bus::Writing }; match (read, ok) { (false, true) => 0x18, (false, false) => 0x20, (true, true) => 0x40, _ => 0x48 } }
                Bus::Writing => if self.wire.write(dr) { 0x28 } else { 0x30 },
                Bus::Reading => { self.d[0xbb] = self.wire.read(); if more { 0x50 } else { 0x58 } }
                Bus::Lost => 0x30, Bus::Idle => 0xf8,
            }
        };
        self.d[0xb9] = self.d[0xb9] & 3 | status; self.d[0xbc] |= 0x80;
    }

    // ---- the memory

    fn load(&mut self, a: u16) -> u8 {
        let a = a as usize;
        if a >= 0x100 { return self.d.get(a).copied().unwrap_or(0) }
        match a {
            0x23 | 0x26 | 0x29 => { let p = (a - 0x23) / 3; self.level[p] & !self.ddr[p] | self.port[p] & self.ddr[p] }
            0x35..=0x37 => self.timers[a - 0x35].flags,
            0x3b => self.pin_flags >> 2, 0x3c => self.pin_flags & 3,
            0x46 | 0xb2 | 0x84 => { let n = match a { 0x46 => 0, 0x84 => 1, _ => 2 }; let now = self.cycles; let t = &mut self.timers[n]; t.sync(now); let c = t.count; if n == 1 { t.temp = (c >> 8) as u8 } if t.flags & t.mask != 0 { self.next = now } c as u8 }
            0x85 | 0x87 => self.timers[1].temp,
            0x86 => { self.timers[1].temp = (self.timers[1].icr >> 8) as u8; self.timers[1].icr as u8 }
            0x47 => self.timers[0].next[0] as u8, 0x48 => self.timers[0].next[1] as u8, 0xb3 => self.timers[2].next[0] as u8, 0xb4 => self.timers[2].next[1] as u8,
            0x88..=0x8b => { let v = self.timers[1].next[(a - 0x88) / 2]; v.to_le_bytes()[a & 1] }
            0xc0 => self.serial_flags | self.d[0xc0] & 3, 0xc6 => 0,
            _ => self.d[a],
        }
    }
    fn store(&mut self, a: u16, v: u8) {
        let a = a as usize;
        if a >= 0x100 { if a < RAM { self.d[a] = v } return }
        if a < 0x20 { self.d[a] = v; return }
        let now = self.cycles;
        match a {
            0x5d..=0x5f => { self.d[a] = v; return }
            0x3e | 0x4a | 0x4b => { self.d[a] = v; return }
            0x23 | 0x26 | 0x29 => self.d[a + 2] ^= v,
            0x24 | 0x25 | 0x27 | 0x28 | 0x2a | 0x2b => self.d[a] = v,
            0x35..=0x37 => { self.timers[a - 0x35].sync(now); self.timers[a - 0x35].flags &= !v }
            0x3b => self.pin_flags &= !(v << 2), 0x3c => self.pin_flags &= !(v & 3),
            // the EEPROM: a write is over at once
            0x3f => { let at = usize::from(self.d[0x41]) | usize::from(self.d[0x42] & 3) << 8; if v & 1 != 0 { self.d[0x40] = self.eeprom[at]; self.cycles += 4 } if v & 2 != 0 && self.d[0x3f] & 4 != 0 { self.eeprom[at] = self.d[0x40]; self.cycles += 2 } self.d[a] = v & 0x3c & if v & 2 != 0 { !4 } else { !0 } }
            0x44 | 0x45 | 0x80 | 0x81 | 0x82 | 0xb0 | 0xb1 => { let (t, n) = match a { 0x44 | 0x45 => (0, a - 0x44), 0xb0 | 0xb1 => (2, a - 0xb0), _ => (1, a - 0x80) }; self.d[a] = v; self.timers[t].sync(now);
                if n < 2 { self.timers[t].tccr[n] = v; let t = &mut self.timers[t]; if !matches!(t.wave().0, Wave::Fast | Wave::Slope) { t.ocr = t.next; } if t.wave().0 != Wave::Slope { t.down = false } } }
            0x46 | 0xb2 => { let t = &mut self.timers[if a == 0x46 { 0 } else { 2 }]; t.sync(now); t.count = v.into() }
            0x47 | 0x48 | 0xb3 | 0xb4 => { let (t, n) = if a < 0x50 { (0, a - 0x47) } else { (2, a - 0xb3) }; self.timers[t].sync(now); self.timers[t].set(n, v.into()) }
            0x85 | 0x87 | 0x89 | 0x8b => { self.timers[1].temp = v; return }
            0x84 | 0x86 | 0x88 | 0x8a => { let t = &mut self.timers[1]; t.sync(now); let w = u16::from(t.temp) << 8 | u16::from(v); match a { 0x84 => t.count = w, 0x86 => t.icr = w, _ => t.set((a - 0x88) / 2, w) } }
            0x6e..=0x70 => { self.d[a] = v; self.timers[a - 0x6e].sync(now); self.timers[a - 0x6e].mask = v & 7 }
            0x7a => { let on = v & 0x80 != 0; if on && v & 0x40 != 0 && self.adc == 0 { self.d[a] = v; self.adc = now + if self.d[0x7d] == 0 { self.d[0x7d] = 1; 25 } else { 13 } * self.adc_every() }
                if !on { self.adc = 0; self.d[0x7d] = 0 }
                let busy = if self.adc != 0 { 0x40 } else { 0 }; self.d[a] = v & 0xaf | busy | if v & 0x10 != 0 { 0 } else { self.d[a] & 0x10 }; if v & 0x10 != 0 { self.d[a] &= !0x10 } }
            0x7d => {}
            0xb9 => self.d[a] = self.d[a] & 0xf8 | v & 3,
            0xbc => { self.d[a] = v & 0x7f | self.d[a] & 0x80;
                if v & 4 == 0 { self.bus_at = 0; if self.bus != Bus::Idle { self.wire.stop(); self.bus = Bus::Idle } self.d[a] &= 0x7f }
                else if v & 0x80 != 0 { self.d[a] &= 0x7f;
                    if v & 0x10 != 0 { if self.bus != Bus::Idle { self.wire.stop(); self.bus = Bus::Idle } self.d[a] &= !0x10; self.d[0xb9] = self.d[0xb9] & 3 | 0xf8 }
                    if v & 0x20 != 0 || v & 0x10 == 0 && self.bus != Bus::Idle { let bit = 16 + 2 * u64::from(self.d[0xb8]) * 4u64.pow(u32::from(self.d[0xb9] & 3)); self.bus_at = now + bit * if v & 0x20 != 0 { 1 } else { 9 } } } }
            0x4e => { let every = [4u64, 16, 64, 128][(self.d[0x4c] & 3) as usize] >> (self.d[0x4d] & 1); self.d[a] = v; self.d[0x4d] &= 0x7f; if self.d[0x4c] & 0x50 == 0x50 { self.spi = now + 8 * every } }
            0x4d => self.d[a] = self.d[a] & 0x80 | v & 1,
            0xc0 => { self.d[a] = v & 3; if v & 0x40 != 0 { self.serial_flags &= !0x40 } }
            0xc6 => if self.d[0xc1] & 8 != 0 && self.serial_flags & 0x20 != 0 {
                let bit = (u64::from(self.d[0xc4]) + 256 * u64::from(self.d[0xc5] & 15) + 1) * if self.d[0xc0] & 2 != 0 { 8 } else { 16 };
                self.said.push(v); let from = self.sent.last().copied().unwrap_or(0).max(now); self.sent.push(from + 10 * bit);
                // (one byte goes out and one waits)
                self.serial_flags &= !0x40; if self.sent.len() > 1 { self.serial_flags &= !0x20 } }
            _ => self.d[a] = v,
        }
        self.ports(); self.pending(); self.plan();
    }
    fn push(&mut self, v: u8) { let s = self.sp(); self.store(s, v); self.set_sp(s.wrapping_sub(1)) }
    fn pop(&mut self) -> u8 { let s = self.sp().wrapping_add(1); self.set_sp(s); self.load(s) }
    fn push16(&mut self, v: u16) { let [l, h] = v.to_le_bytes(); self.push(l); self.push(h) }
    fn pop16(&mut self) -> u16 { let h = self.pop(); let l = self.pop(); u16::from_le_bytes([l, h]) }
    fn sp(&self) -> u16 { u16::from_le_bytes([self.d[SPL], self.d[SPH]]) }
    fn set_sp(&mut self, v: u16) { [self.d[SPL], self.d[SPH]] = v.to_le_bytes() }
    fn pair(&self, r: usize) -> u16 { u16::from_le_bytes([self.d[r], self.d[r + 1]]) }
    fn set_pair(&mut self, r: usize, v: u16) { [self.d[r], self.d[r + 1]] = v.to_le_bytes() }

    // ---- the instructions

    fn flags(&mut self, which: u8, on: u8) { self.d[SREG] = self.d[SREG] & !which | on & which }
    /// Zero, negative, and the sign that overflow leaves.
    fn signs(r: u8, v: bool) -> u8 { let n = r & 0x80 != 0; (if r == 0 { Z } else { 0 }) | (if n { N } else { 0 }) | (if v { V } else { 0 }) | (if n != v { S } else { 0 }) }
    fn add(&mut self, a: u8, b: u8, c: u8) -> u8 {
        let r = a.wrapping_add(b).wrapping_add(c);
        let carry = a & b | (a | b) & !r;
        let f = Self::signs(r, (a ^ r) & (b ^ r) & 0x80 != 0) | carry >> 7 | if carry & 8 != 0 { H } else { 0 };
        self.flags(C | Z | N | V | S | H, f); r
    }
    fn sub(&mut self, a: u8, b: u8, c: u8, keep: bool) -> u8 {
        let r = a.wrapping_sub(b).wrapping_sub(c);
        let carry = !a & b | (!a | b) & r;
        let mut f = Self::signs(r, (a ^ b) & (a ^ r) & 0x80 != 0) | carry >> 7 | if carry & 8 != 0 { H } else { 0 };
        if keep && r == 0 { f = f & !Z | self.d[SREG] & Z }
        self.flags(C | Z | N | V | S | H, f); r
    }
    fn logic(&mut self, r: u8) -> u8 { self.flags(Z | N | V | S, Self::signs(r, false)); r }
    fn shifted(&mut self, r: u8, out: u8) -> u8 { let n = r & 0x80 != 0; self.flags(C | Z | N | V | S, Self::signs(r, n != (out == 1)) | out); r }
    fn product(&mut self, p: u16, twice: bool) { let c = (p >> 15) as u8; let p = if twice { p << 1 } else { p }; self.set_pair(0, p); self.flags(C | Z, c | if p == 0 { Z } else { 0 }) }
    fn long(op: u16) -> bool { op & 0xfe0e == 0x940c || op & 0xfe0e == 0x940e || op & 0xfc0f == 0x9000 }
    fn at(&self, pc: u16) -> u16 { self.flash[pc as usize & (FLASH / 2 - 1)] }
    fn skip(&mut self, yes: bool) { if yes { let n = if Self::long(self.at(self.pc)) { 2 } else { 1 }; self.pc = self.pc.wrapping_add(n); self.cycles += u64::from(n) } }
    fn flash_byte(&self, z: u16) -> u8 { self.at(z >> 1).to_le_bytes()[usize::from(z & 1)] }

    fn one(&mut self) {
        let op = self.at(self.pc);
        self.pc = self.pc.wrapping_add(1) & (FLASH / 2 - 1) as u16;
        self.cycles += 1;
        let d = (op >> 4 & 31) as usize;
        let r = (op & 15 | op >> 5 & 16) as usize;
        let (hi, k) = ((op >> 4 & 15) as usize + 16, (op & 15 | op >> 4 & 0xf0) as u8);
        let carry = self.d[SREG] & C;
        match op >> 12 {
            0 => match op >> 10 & 3 {
                0 => match op >> 8 & 3 {
                    0 if op == 0 => {}
                    1 => { let v = self.pair(2 * (op & 15) as usize); self.set_pair(2 * (op >> 4 & 15) as usize, v) }
                    2 => { self.cycles += 1; let p = i16::from(self.d[hi] as i8) * i16::from(self.d[16 + (op & 15) as usize] as i8); self.product(p as u16, false) }
                    3 => { self.cycles += 1; let (a, b) = (self.d[16 + (op >> 4 & 7) as usize], self.d[16 + (op & 7) as usize]);
                        let (sa, sb) = (i16::from(a as i8), i16::from(b as i8));
                        match (op >> 7 & 1, op >> 3 & 1) { (0, 0) => self.product((sa * i16::from(b)) as u16, false), (0, _) => self.product(u16::from(a) * u16::from(b), true), (_, 0) => self.product(sa.wrapping_mul(sb) as u16, true), _ => self.product((sa * i16::from(b)) as u16, true) } }
                    _ => self.lost = Some(op),
                },
                1 => { self.sub(self.d[d], self.d[r], carry, true); }
                2 => self.d[d] = self.sub(self.d[d], self.d[r], carry, true),
                _ => self.d[d] = self.add(self.d[d], self.d[r], 0),
            },
            1 => match op >> 10 & 3 { 0 => { let e = self.d[d] == self.d[r]; self.skip(e) } 1 => { self.sub(self.d[d], self.d[r], 0, false); } 2 => self.d[d] = self.sub(self.d[d], self.d[r], 0, false), _ => self.d[d] = self.add(self.d[d], self.d[r], carry) },
            2 => match op >> 10 & 3 { 0 => self.d[d] = self.logic(self.d[d] & self.d[r]), 1 => self.d[d] = self.logic(self.d[d] ^ self.d[r]), 2 => self.d[d] = self.logic(self.d[d] | self.d[r]), _ => self.d[d] = self.d[r] },
            3 => { self.sub(self.d[hi], k, 0, false); }
            4 => self.d[hi] = self.sub(self.d[hi], k, carry, true),
            5 => self.d[hi] = self.sub(self.d[hi], k, 0, false),
            6 => self.d[hi] = self.logic(self.d[hi] | k),
            7 => self.d[hi] = self.logic(self.d[hi] & k),
            8 | 10 => { let q = op & 7 | op >> 7 & 0x18 | op >> 8 & 0x20; let a = self.pair(if op & 8 != 0 { 28 } else { 30 }).wrapping_add(q); self.cycles += 1; if op & 0x200 != 0 { self.store(a, self.d[d]) } else { self.d[d] = self.load(a) } }
            9 => self.nine(op, d, r),
            11 => { let a = (op & 15 | op >> 5 & 0x30) + 0x20; if op & 0x800 != 0 { self.store(a, self.d[d]) } else { self.d[d] = self.load(a) } }
            12 => { self.pc = self.pc.wrapping_add(((op << 4) as i16 >> 4) as u16); self.cycles += 1 }
            13 => { self.push16(self.pc); self.pc = self.pc.wrapping_add(((op << 4) as i16 >> 4) as u16); self.cycles += 2 }
            14 => self.d[hi] = k,
            _ => { let b = 1u8 << (op & 7);
                match op >> 10 & 3 {
                    w @ 0..=1 => if (self.d[SREG] & b != 0) == (w == 0) { self.pc = self.pc.wrapping_add(((op << 6) as i16 >> 9) as u16); self.cycles += 1 },
                    2 if op & 8 == 0 => if op & 0x200 == 0 { if self.d[SREG] & T != 0 { self.d[d] |= b } else { self.d[d] &= !b } } else { let on = if self.d[d] & b != 0 { T } else { 0 }; self.flags(T, on) },
                    3 if op & 8 == 0 => { let set = self.d[d] & b != 0; self.skip(set == (op & 0x200 != 0)) }
                    _ => self.lost = Some(op),
                } }
        }
    }
    fn nine(&mut self, op: u16, d: usize, r: usize) {
        match op >> 9 & 7 {
            w @ 0..=1 => {
                self.cycles += 1;
                let write = w == 1;
                let how = op & 15;
                let (reg, step) = match how { 1 => (30, 1), 2 => (30, 2), 9 => (28, 1), 10 => (28, 2), 12 => (26, 0), 13 => (26, 1), 14 => (26, 2), _ => (0, 0) };
                match how {
                    0 => { let a = self.at(self.pc); self.pc = self.pc.wrapping_add(1); if write { self.store(a, self.d[d]) } else { self.d[d] = self.load(a) } }
                    15 => if write { self.push(self.d[d]) } else { self.d[d] = self.pop() },
                    4 | 5 if !write => { self.cycles += 1; let z = self.pair(30); self.d[d] = self.flash_byte(z); if how == 5 { self.set_pair(30, z.wrapping_add(1)) } }
                    _ if reg > 0 => { let mut a = self.pair(reg); if step == 2 { a = a.wrapping_sub(1); self.set_pair(reg, a) } if write { self.store(a, self.d[d]) } else { self.d[d] = self.load(a) } if step == 1 { self.set_pair(reg, a.wrapping_add(1)) } }
                    _ => self.lost = Some(op),
                }
            }
            2 => match op & 15 {
                0 => { let v = !self.d[d]; self.d[d] = self.logic(v); self.flags(C, C) }
                1 => self.d[d] = self.sub(0, self.d[d], 0, false),
                2 => self.d[d] = self.d[d].rotate_left(4),
                3 => { let v = self.d[d].wrapping_add(1); self.d[d] = v; self.flags(Z | N | V | S, Self::signs(v, v == 0x80)) }
                10 => { let v = self.d[d].wrapping_sub(1); self.d[d] = v; self.flags(Z | N | V | S, Self::signs(v, v == 0x7f)) }
                5 => { let v = self.d[d]; self.d[d] = self.shifted((v as i8 >> 1) as u8, v & 1) }
                6 => { let v = self.d[d]; self.d[d] = self.shifted(v >> 1, v & 1) }
                7 => { let v = self.d[d]; self.d[d] = self.shifted(v >> 1 | (self.d[SREG] & C) << 7, v & 1) }
                8 if op & 0x100 == 0 => { let b = 1 << (op >> 4 & 7); if op & 0x80 == 0 { self.d[SREG] |= b; self.hold = b == I } else { self.d[SREG] &= !b } }
                8 => match op >> 4 & 15 {
                    0 | 1 => { self.pc = self.pop16(); self.cycles += 3; if op & 0x10 != 0 { self.d[SREG] |= I; self.hold = true } }
                    8 => { self.asleep = self.d[0x53] & 1 != 0; if self.asleep { self.pending() } }
                    9 | 10 => {}
                    12 => { self.d[0] = self.flash_byte(self.pair(30)); self.cycles += 2 }
                    _ => self.lost = Some(op),
                },
                9 if op & 0xfeff == 0x9409 => { let to = self.pair(30); self.cycles += 1; if op & 0x100 != 0 { self.push16(self.pc); self.cycles += 1 } self.pc = to }
                12..=15 => { let to = self.at(self.pc); self.pc = self.pc.wrapping_add(1); self.cycles += 2; if op & 2 != 0 { self.push16(self.pc); self.cycles += 1 } self.pc = to }
                _ => self.lost = Some(op),
            },
            3 => { let (p, k) = (24 + 2 * (op >> 4 & 3) as usize, op & 15 | op >> 2 & 0x30); let a = self.pair(p); self.cycles += 1;
                let down = op & 0x100 != 0; let v = if down { a.wrapping_sub(k) } else { a.wrapping_add(k) }; self.set_pair(p, v);
                let (over, c) = if down { (a & !v & 0x8000 != 0, !a & v & 0x8000 != 0) } else { (!a & v & 0x8000 != 0, a & !v & 0x8000 != 0) };
                let n = v & 0x8000 != 0;
                self.flags(C | Z | N | V | S, u8::from(c) | if v == 0 { Z } else { 0 } | if n { N } else { 0 } | if over { V } else { 0 } | if n != over { S } else { 0 }) }
            4 | 5 => { let (a, b) = ((op >> 3 & 31) + 0x20, 1u8 << (op & 7));
                match op >> 8 & 3 {
                    // (one bit of a pin's register turns that pin over, and of a flag's clears that flag alone)
                    w @ (0 | 2) => { self.cycles += 1; let v = if matches!(a, 0x23 | 0x26 | 0x29 | 0x35..=0x37 | 0x3b | 0x3c) { 0 } else { self.load(a) }; self.store(a, if w == 2 { v | b } else { v & !b }) }
                    w => { let on = self.load(a) & b != 0; self.skip(on == (w == 3)) }
                } }
            _ => { self.cycles += 1; self.product(u16::from(self.d[d]) * u16::from(self.d[r]), false) }
        }
    }
}

/// The bytes of an Intel HEX file, as avr-gcc and the Arduino IDE write them.
pub fn hex(text: &str) -> Result<Vec<u8>, String> {
    let (mut out, mut base, mut ended) = (vec![], 0usize, false);
    for (n, l) in text.lines().map(str::trim).enumerate().filter(|(_, l)| !l.is_empty()) {
        let bad = || format!("line {} of the .hex is not one", n + 1);
        let l = l.strip_prefix(':').filter(|l| l.is_ascii() && l.len() % 2 == 0).ok_or_else(bad)?;
        let b: Vec<u8> = (0..l.len() / 2).map(|i| u8::from_str_radix(&l[2 * i..2 * i + 2], 16)).collect::<Result<_, _>>().map_err(|_| bad())?;
        if b.len() < 5 || b.len() != b[0] as usize + 5 || b.iter().fold(0u8, |a, v| a.wrapping_add(*v)) != 0 { return Err(bad()) }
        let data = &b[4..b.len() - 1];
        match b[3] {
            0 => { let at = base + usize::from(b[1]) * 256 + usize::from(b[2]); if at + data.len() > FLASH { return Err("the program does not fit in an ATmega328P (32 KB)".into()) } if out.len() < at + data.len() { out.resize(at + data.len(), 0xff) } out[at..at + data.len()].copy_from_slice(data) }
            1 => { ended = true; break }
            2 | 4 if data.len() == 2 => base = (usize::from(data[0]) * 256 + usize::from(data[1])) << if b[3] == 2 { 4 } else { 16 },
            3 | 5 => {}
            _ => return Err(bad()),
        }
    }
    if !ended || out.is_empty() { return Err("the .hex has no program, or is cut short".into()) }
    Ok(out)
}

#[cfg(test)]
mod tests;
