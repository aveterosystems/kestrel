mod support;
use ecad_fill::AreaId;
#[test]
#[ignore]
fn look() {
    let layer = std::env::var("LAYER").unwrap();
    for path in support::refilled_boards() {
        let case = support::Case::read(&path).unwrap();
        let filled = case.fill();
        let l = case.board.layer(&layer).unwrap();
        let mut out = String::new();
        let mut put = |who: &str, n: usize, fills: &[ecad_model::ZoneFill]| {
            for f in fills.iter().filter(|f| f.layer == l) {
                out += &format!("{who} {n} {}", f.island as u8);
                for p in &f.outline {
                    out += &format!(" {} {}", p.x, p.y);
                }
                out.push('\n');
            }
        };
        for (n, z) in case.board.zones.iter().enumerate() {
            put("theirs", n, &z.fills);
            put("ours", n, &filled.fills(AreaId::on_board(n)));
        }
        std::fs::write(std::env::var("OUT").unwrap(), out).unwrap();
    }
}
