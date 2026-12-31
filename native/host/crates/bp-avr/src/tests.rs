use super::*;
use crate::screen::Screen;
use std::sync::{Arc, Mutex};

struct Oled(Arc<Mutex<Screen>>);
impl Wire for Oled {
    fn start(&mut self, a: u8, read: bool) -> bool { let mut s = self.0.lock().unwrap(); s.start(); a == s.address && !read }
    fn write(&mut self, v: u8) -> bool { self.0.lock().unwrap().write(v); true }
    fn read(&mut self) -> u8 { 0xff }
    fn stop(&mut self) {}
}
fn chip(words: &[u16]) -> (Avr, Arc<Mutex<Screen>>) {
    let s = Arc::new(Mutex::new(Screen::new(0x3c)));
    (Avr::new(&words.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<_>>(), Box::new(Oled(s.clone()))), s)
}

/// sbi DDRB,5; then: sbi PINB,5; ldi r24,200; dec r24; brne -1; rjmp -4
#[test]
fn a_pin_that_turns_over_does_so_on_its_cycles() {
    let (mut a, _) = chip(&[0x9a25, 0x9a1d, 0xec88, 0x958a, 0xf7f1, 0xcffb]);
    let mut at = vec![];
    while at.len() < 4 { a.run(1_000_000); assert!(a.changed); at.push((a.cycles, a.ddr[0], a.port[0])) }
    // 2 for the pin, 1 for the number, 3 for each time round and 2 for the last, 2 to go back
    assert_eq!(at, [(2, 32, 0), (4, 32, 32), (4 + 604, 32, 0), (4 + 1208, 32, 32)]);
}

/// The arithmetic and its flags, as the instruction set manual has them.
#[test]
fn numbers_and_their_flags() {
    for (op, a, b, sreg, r, f) in [(0x0c01u16, 0x7f, 1, 0, 0x80, H | N | V), (0x0c01, 0xff, 1, 0, 0, H | C | Z), (0x1801, 0, 1, 0, 0xff, H | S | N | C), (0x0801, 5, 4, C | Z, 0, Z), (0x0801, 5, 5, C, 0xff, H | S | N | C), (0x9405, 0x81, 0, 0, 0xc0, C | N | S), (0x9407, 1, 0, C, 0x80, C | N | S), (0x9401, 0x80, 0, 0, 0x80, C | N | V), (0x9402, 0xa5, 0, 0, 0x5a, 0)] {
        let (mut c, _) = chip(&[op]);
        (c.d[0], c.d[1], c.d[SREG]) = (a, b, sreg);
        c.one();
        assert_eq!((c.d[0], c.d[SREG]), (r, f), "{op:04x}");
    }
}

/// analogWrite's two ways: timer 0 counts up and starts over (201 of 256), timer 1 goes up and down (128 of 510).
#[test]
fn a_timer_drives_its_pin() {
    let run = |set: &[(u16, u8)], port: usize, bit: u8| {
        let (mut a, _) = chip(&[0xcfff]);
        a.d[SREG] = 0;
        for (r, v) in set { a.store(*r, *v) }
        a.run(1_000_000);
        let (from, mut last, mut high, mut level) = (a.cycles, a.cycles, 0, a.port[port] >> bit & 1);
        let mut edges = 0;
        while edges < 200 { a.run(u64::MAX); if a.port[port] >> bit & 1 != level { if level == 1 { high += a.cycles - last } level ^= 1; last = a.cycles; edges += 1 } }
        (high as f64 / (last - from) as f64, (last - from) as f64 / 100.0)
    };
    let (duty, every) = run(&[(0x2a, 64), (0x44, 0x83), (0x45, 3), (0x47, 200)], 2, 6);
    assert!((duty - 201.0 / 256.0).abs() < 0.01 && (every - 256.0 * 64.0).abs() < 200.0, "{duty} {every}");
    let (duty, every) = run(&[(0x24, 2), (0x80, 0x81), (0x81, 3), (0x89, 0), (0x88, 64)], 0, 1);
    assert!((duty - 128.0 / 510.0).abs() < 0.01 && (every - 510.0 * 64.0).abs() < 400.0, "{duty} {every}");
}

/// A letter's column goes out over the bus and is where it should be on the glass; the converter reads a voltage.
#[test]
fn the_bus_and_the_converter() {
    let (mut a, s) = chip(&[0xcfff]);
    let say = |a: &mut Avr, v: Option<u8>| { if let Some(v) = v { a.store(0xbb, v) } let start = v.is_none(); a.store(0xbc, if start { 0xa4 } else { 0x84 }); let n = a.cycles; a.run(n + 20_000); a.d[0xb9] & 0xf8 };
    a.store(0xb8, 72);
    assert_eq!([say(&mut a, None), say(&mut a, Some(0x78)), say(&mut a, Some(0))], [0x08, 0x18, 0x28]);
    for c in [0x8d, 0x14, 0xaf, 0xa1, 0xc8, 0x20, 0, 0x21, 5, 127, 0x22, 1, 7] { assert_eq!(say(&mut a, Some(c)), 0x28) }
    a.store(0xbc, 0x94);
    assert_eq!([say(&mut a, None), say(&mut a, Some(0x78)), say(&mut a, Some(0x40)), say(&mut a, Some(0x81))], [0x08, 0x18, 0x28, 0x28]);
    let p = s.lock().unwrap().picture();
    let dots: Vec<(usize, usize)> = (0..8192).filter(|i| p[i / 8] >> (7 - i % 8) & 1 == 1).map(|i| (i % 128, i / 128)).collect();
    assert_eq!(dots, [(5, 8), (5, 15)]);
    // nobody at another address
    a.store(0xbc, 0x94);
    assert_eq!([say(&mut a, None), say(&mut a, Some(0x40))], [0x08, 0x20]);
    a.analog[3] = 1.25; a.store(0x7c, 0x43); a.store(0x7a, 0xc7);
    let n = a.cycles; a.run(n + 25 * 128 + 200);
    assert_eq!((a.d[0x7a] & 0x50, u16::from_le_bytes([a.d[0x78], a.d[0x79]])), (0x10, 256));
}

#[test]
fn a_hex_file() {
    assert_eq!(hex(":0400000001020304F2\n:00000001FF\n").unwrap(), [1, 2, 3, 4]);
    for bad in [":0400000001020304F3\n:00000001FF\n", ":0400000001020304F2\n", "hello", ":00000001FF"] { assert!(hex(bad).is_err(), "{bad}") }
}
