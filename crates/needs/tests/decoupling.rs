//! The decoupling of loads on real boards, worked out from start to end.
//!
//! `cargo test --release -p ecad-needs --test decoupling -- --ignored --nocapture` prints it.

mod corpus;

use std::time::Instant;

use corpus::Design;
use ecad_needs::{Circuit, decoupling};
use ecad_sim::Setup;
use ecad_sim::decoupling::impedance;

#[test]
#[ignore = "needs scripts/corpus.sh"]
fn loads_on_real_boards_see_their_capacitors() {
    for name in ["royalblue54L_feather/RoyalBlue54L-Feather", "cm5_minima/CM5_MINIMA_3"] {
        let design = Design::open(name);
        let board = &design.board;
        let circuit = Circuit::read(board, &design.schematic);
        let nets = (0..board.nets.len() as u32).map(ecad_model::NetId);
        for rail in circuit.rails(nets).iter().take(3) {
            let net = &board.nets[rail.net.0 as usize].name;
            for &load in rail
                .loads
                .iter()
                .filter(|&&l| board.footprints[l].reference().starts_with('U'))
                .take(2)
            {
                let Some(found) = decoupling(board, rail.net, load, rail.source, [1e-3, 20e-9]) else {
                    continue;
                };
                let start = Instant::now();
                let answer = impedance(board, &Setup::default(), &found.network, &Default::default());
                let took = start.elapsed();
                let reference = board.footprints[load].reference();
                match answer {
                    Ok(result) => {
                        let curve = &result.curve;
                        let at = |f: f64| curve.hertz.iter().position(|h| *h >= f).map_or(0.0, |n| curve.ohms[n]);
                        println!(
                            "{name} {net} {reference}: {} capacitors, {} left out, together {:.2} nH, apart {:.2} nH, shared {:.2} nH, \
                             planes {:?}, |Z| 100 kHz {:.4} 10 MHz {:.4} 100 MHz {:.4} 1 GHz {:.4} Ω, {took:.1?}",
                            found.network.capacitors.len(),
                            found.left_out.len(),
                            result.together * 1e9,
                            result.apart * 1e9,
                            result.shared * 1e9,
                            result
                                .planes
                                .as_ref()
                                .map(|p| (p.area * 1e6, p.apart * 1e3, p.cavity.is_some())),
                            at(1e5),
                            at(1e7),
                            at(1e8),
                            at(1e9),
                        );
                        assert!(curve.ohms.iter().all(|z| z.is_finite() && *z > 0.0));
                    }
                    Err(e) => println!("{name} {net} {reference}: {e:?}"),
                }
            }
        }
    }
}
