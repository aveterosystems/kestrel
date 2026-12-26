//! Asking a solver again, stopping it, and asking from another thread.

use std::sync::atomic::{AtomicBool, Ordering};

use ecad_sim::*;

use crate::{close, pair, solve};

#[test]
fn a_changed_load_gives_the_same_answer_as_a_fresh_start() {
    let (b, mut s) = pair();
    let aim = Aim::default();
    let mut kept = Solver::new(&b);
    let first = kept.solve(&s, Study::Both, &aim, &Control::default(), |_| ()).unwrap();
    s.loads[0].draws = Demand::Amps(3.0);
    s.air.ambient_c = 50.0;
    let again = kept.solve(&s, Study::Both, &aim, &Control::default(), |_| ()).unwrap();
    let fresh = Solver::new(&b)
        .solve(&s, Study::Both, &aim, &Control::default(), |_| ())
        .unwrap();
    let volts = |r: &Results| 1.0 - r.power.as_ref().unwrap().loads[0].volts;
    close(volts(&again), volts(&fresh), 0.01);
    assert!(volts(&again) > 1.5 * volts(&first));
    let hottest = |r: &Results| r.heat.as_ref().unwrap().hottest[0].celsius;
    // Their meshes differ, so they agree as well as the answer says of itself.
    let error = fresh.heat.as_ref().unwrap().error;
    close(hottest(&again) - 50.0, hottest(&fresh) - 50.0, error);
    assert!(hottest(&again) > 50.0);
    // Going back to power alone must drop the warmth of the last run.
    let cold = kept.solve(&s, Study::Power, &aim, &Control::default(), |_| ()).unwrap();
    assert!(volts(&cold) < volts(&again));
}

#[test]
fn stopping_ends_a_solve_and_leaves_the_solver_usable() {
    let (b, s) = pair();
    let mut solver = Solver::new(&b);
    let stop = AtomicBool::new(false);
    // Stopped at every step in turn.
    let steps = std::sync::atomic::AtomicUsize::new(0);
    for at in 0..12 {
        steps.store(0, Ordering::Relaxed);
        stop.store(false, Ordering::Relaxed);
        let tell = |_: &'static str| {
            if steps.fetch_add(1, Ordering::Relaxed) == at {
                stop.store(true, Ordering::Relaxed);
            }
        };
        let control = Control {
            stop: Some(&stop),
            progress: Some(&tell),
        };
        let r = solver.solve(&s, Study::Both, &Aim::default(), &control, |_| ());
        assert!(
            matches!(r, Err(Failure::Stopped)) || steps.load(Ordering::Relaxed) <= at,
            "step {at}"
        );
    }
    let r = solver
        .solve(&s, Study::Both, &Aim::default(), &Control::default(), |_| ())
        .unwrap();
    let fresh = solve(&b, &s, Study::Both).unwrap();
    close(r.power.unwrap().loss, fresh.power.unwrap().loss, 0.02);
}

#[test]
fn the_background_answers_the_newest_question() {
    let (b, mut s) = pair();
    let (send, news) = std::sync::mpsc::channel();
    let runner = Background::new(move |n, news| _ = send.send((n, news))).unwrap();
    for amps in 1..=20 {
        s.loads[0].draws = Demand::Amps(amps as f64 / 10.0);
        runner.ask(&b, s.clone(), Study::Both, Aim::default());
    }
    let wait = || news.recv_timeout(std::time::Duration::from_secs(60)).unwrap();
    let last = loop {
        match wait() {
            (20, News::Answer(r)) if r.last => break r,
            (_, News::Failed(e)) => panic!("{e:?}"),
            _ => {}
        }
    };
    assert_eq!(last.power.unwrap().loads[0].amps, 2.0);
    s.sources.clear();
    runner.ask(&b, s, Study::Power, Aim::default());
    assert!(matches!(wait(), (21, News::Failed(Failure::Problems(_)))));
    // The thread ends with its owner, and with it the channel.
    drop(runner);
    assert!(news.recv_timeout(std::time::Duration::from_secs(60)).is_err());
}
