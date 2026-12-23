# Via

A fast, cross-platform electronics design tool in Rust that works directly on KiCad projects. It is in early development: see the [plan](docs/PLAN.md). "Via" is a working name.

```sh
cargo test --workspace     # everything that needs no extra files
scripts/corpus.sh          # fetch KiCad's demo and test projects, once
cargo run --release -p ecad-app
```

- [Plan](docs/PLAN.md) and [comparison with Altium and KiCad](docs/PARITY.md)
- [Interface mockup](design/mockup/): open `design/mockup/index.html` in a browser
- [Rules for working on the code](AGENTS.md)

Licensed under [GPL-3.0-or-later](LICENSE).
