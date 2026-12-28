use super::*;
#[gpui::test]
#[ignore]
fn zz_look(cx: &mut TestAppContext) {
    let file = std::env::var("ZZ_FILE").unwrap();
    let out = std::env::var("ZZ_OUT").unwrap();
    let (view, cx) = crate::workspace::tests::open(
        crate::design::open::open_design(std::path::Path::new(&file)).unwrap(),
        cx,
    );
    let known = view.update(cx, |this, _| this.known());
    let reader = Reader::alone(Arc::new(std::sync::Mutex::new(Some(Arc::new(known)))), Arc::default());
    for (n, ask) in std::env::var("ZZ_ASK").unwrap().split('|').enumerate() {
        let (name, given) = ask.split_once(' ').unwrap();
        let answer = reader.answer(name, &serde_json::from_str(given).unwrap()).unwrap();
        println!("{}", answer.text);
        for (k, png) in answer.pictures.iter().enumerate() {
            std::fs::write(format!("{out}-{n}-{k}.png"), png).unwrap();
        }
    }
}
