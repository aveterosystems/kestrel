//! Real IBIS files from chip makers, against the IBIS Open Forum's own checker and against their own waveforms.
//!
//! The files may not be copied here, so they are read from the folder that `ECAD_IBIS` names, with one folder for each
//! maker and the damaged copies in `damaged`. Where each came from is in docs/SIGNALS.md.

use std::path::PathBuf;

use ecad_sim::ibis::{Corner, Ibis, OWN_WITHIN, off_own_waveforms, read};

/// Each file, and whether ibischk 7.2.1 passes it. TI's file for the SN74LS04 ends with a byte 0xff after [End].
const VERDICTS: [(&str, bool); 22] = [
    ("analog-devices/ltc6953iukg.ibs", true),
    ("analog-devices/max31865.ibs", true),
    ("infineon-spansion/s29gl512n_laa064.ibs", true),
    ("microchip/89832u.ibs", true),
    ("microchip/lan8742i.ibs", true),
    ("microchip/pic16f18324_soic14.ibs", true),
    ("nxp/axp1t14.ibs", true),
    ("ti/TXU0104.ibs", true),
    ("ti/cdclvc1102.ibs", true),
    ("ti/sn74axc1t45.ibs", true),
    ("ti/sn74ls04.ibs", false),
    ("ti/sn74lvc1g04.ibs", true),
    ("winbond/w25q128jvsiq.ibs", true),
    ("damaged/component_missing.ibs", false),
    ("damaged/end_missing.ibs", false),
    ("damaged/ibis_ver_missing.ibs", false),
    ("damaged/model_in_pin_missing.ibs", false),
    ("damaged/non_numeric_in_iv_table.ibs", false),
    ("damaged/row_too_few_columns.ibs", false),
    ("damaged/truncated_mid_table.ibs", false),
    ("damaged/vinh_below_vinl.ibs", true),
    ("damaged/waveform_time_backwards.ibs", false),
];

/// Models whose two waveforms of one edge disagree with each other, so that no ku and kd can give back both. TI's
/// output_1p2 into 2 kΩ is written to three figures: its pullup at 5 mV is too small to tell anything, and ku swings to
/// −22 while one waveform falls and the other is still at 1.20 V.
const DISAGREE: [(&str, &str); 1] = [("ti/TXU0104.ibs", "output_1p2 ")];

fn folder() -> PathBuf {
    PathBuf::from(std::env::var_os("ECAD_IBIS").expect("ECAD_IBIS names the folder of IBIS files"))
}

fn file(name: &str) -> Vec<u8> {
    std::fs::read(folder().join(name)).unwrap_or_else(|why| panic!("{name}: {why}"))
}

#[test]
#[ignore = "needs the IBIS files of ECAD_IBIS"]
fn verdicts_are_those_of_ibischk() {
    for (name, passes) in VERDICTS {
        let read = read(&file(name));
        if let Err(notes) = &read {
            println!("{name}: {}", notes.iter().find(|n| n.is_error).map_or("", |n| &n.text));
        }
        assert_eq!(read.is_ok(), passes, "{name}");
    }
}

/// How far each model is from its own waveforms, as a share of the swing, with its name, corner and edge.
fn off(ibis: &Ibis) -> Vec<(String, f64)> {
    let mut out = vec![];
    for model in &ibis.models {
        for corner in Corner::ALL {
            for (edge, is_rising) in [("rising", true), ("falling", false)] {
                let share = off_own_waveforms(model, corner, is_rising);
                out.extend(share.map(|share| (format!("{} {corner:?} {edge}", model.name), share)));
            }
        }
    }
    out
}

#[test]
#[ignore = "needs the IBIS files of ECAD_IBIS"]
fn drivers_give_back_their_own_waveforms() {
    let mut failed = vec![];
    for (name, _) in VERDICTS
        .iter()
        .filter(|(name, passes)| *passes && !name.starts_with("damaged"))
    {
        let (ibis, _) = read(&file(name)).unwrap();
        let all = off(&ibis);
        let largest = all.iter().max_by(|a, b| a.1.total_cmp(&b.1));
        let mean = all.iter().map(|(_, share)| share).sum::<f64>() / all.len().max(1) as f64;
        match largest {
            Some((at, share)) => println!(
                "{name}: {} edges, mean {:.3} %, largest {:.3} % ({at})",
                all.len(),
                mean * 100.0,
                share * 100.0
            ),
            None => println!("{name}: no driver with waveforms"),
        }
        let known = |at: &str| {
            DISAGREE
                .iter()
                .any(|(file, model)| file == name && at.starts_with(model))
        };
        let over = all.into_iter().filter(|(at, share)| *share > OWN_WITHIN && !known(at));
        failed.extend(over.map(|(at, share)| format!("{name} {at}: {share}")));
    }
    assert!(failed.is_empty(), "{failed:#?}");
}
