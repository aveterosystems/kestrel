//! The resistor at a strong driver on a track that is open at its far end, but for the receiver.

use std::fmt::Write;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use super::tests::{line, route, wiring, with_pads};
use super::*;
use crate::ibis::{Corner, read};
use crate::small_boards::F;

/// Pullup and pulldown of the driver as resistors, in ohms.
const DRIVER: f64 = 10.0;

fn file() -> String {
    let mut text = String::from(
        "[IBIS Ver] 3.2\n[File Name] strong.ibs\n[File Rev] 1\n[Component] S\n[Manufacturer] Nobody\n\
         [Package]\nR_pkg 0 NA NA\nL_pkg 0 NA NA\nC_pkg 0 NA NA\n[Pin] signal_name model_name\n1 OUT out\n2 IN in\n\
         [Model] out\nModel_type Output\nC_comp 1p NA NA\n[Voltage Range] 3.3 NA NA\n[Pulldown]\n",
    );
    for v in [-6.6, 0.0, 6.6] {
        let _ = writeln!(text, "{v} {:e} NA NA", v / DRIVER);
    }
    text += "[Pullup]\n";
    for v in [-6.6, 0.0, 6.6] {
        let _ = writeln!(text, "{v} {:e} NA NA", -v / DRIVER);
    }
    text += "[Ramp]\ndV/dt_r 1.98/0.3n NA NA\ndV/dt_f 1.98/0.3n NA NA\n";
    text + "[Model] in\nModel_type Input\nVinl = 0.8\nVinh = 2.0\nC_comp 1p NA NA\n[Voltage Range] 3.3 NA NA\n[End]\n"
}

#[test]
fn a_resistor_near_the_line_less_the_driver_is_recommended() {
    let mut b = with_pads(&[[0.0, 0.0], [60.0, 0.0]]);
    line(&mut b, F, &[[0.0, 0.0], [60.0, 0.0]]);
    let route = route(&b).unwrap();
    let (ibis, _) = read(file().as_bytes()).unwrap();
    let model = |name: &str| Arc::new(ibis.model(name).unwrap().clone());
    let buffered = |pin: usize, name: &str| Buffered {
        pin,
        model: model(name),
        package: [0.0; 3],
    };
    let wiring = Wiring {
        buffers: Some(Buffers {
            pins: vec![buffered(0, "out"), buffered(1, "in")],
            corner: Corner::Typical,
            is_rising: true,
            series: 0.0,
        }),
        ..wiring(300e-12)
    };
    let tried = route.try_series(&wiring, &AtomicBool::new(false)).unwrap();
    assert_eq!(tried.len(), SERIES.len());
    assert!(tried.iter().all(|t| t.edges.iter().all(|e| e.len() == 1)));
    // 10 Ω into about 50 Ω and back from an open end rings far into the band between Vinl and Vinh.
    assert!(!tried[0].meets(), "{:?}", tried[0]);
    let line = route.lines[0].stretches[0].ohms;
    let best = &tried[recommend(&tried).unwrap()];
    for t in &tried {
        println!("{} Ω: meets {}, delay {:.1} ps", t.ohms, t.meets(), t.delay() * 1e12);
    }
    // Matched at the source is the least that stops it ringing back; more only makes it slower.
    assert!(
        best.ohms <= line - DRIVER + 5.0,
        "{} Ω on a {line:.1} Ω line",
        best.ohms
    );
    assert!(
        tried
            .iter()
            .filter(|t| t.ohms > best.ohms && t.meets())
            .all(|t| t.delay() > best.delay())
    );
}
