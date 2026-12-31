//! Every icon, as the inside of an SVG drawing 16 units wide.

use gpui::{Canvas, Styled, TransformationMatrix, canvas, px, radians};

use crate::layout::{Panel, StripButton, TableTab};

pub(crate) const DOTS: &str = r#"<path d="M4 8h.01M8 8h.01M12 8h.01" stroke-width="2"/>"#;
pub(crate) const CLOSE: &str = r#"<path d="m4.5 4.5 7 7M11.5 4.5l-7 7"/>"#;
pub(crate) const SEARCH: &str = r#"<circle cx="7" cy="7" r="4.5"/><path d="m10.5 10.5 3.5 3.5"/>"#;
pub(crate) const PLUS: &str = r#"<path d="M8 3.5v9M3.5 8h9"/>"#;
pub(crate) const UP: &str = r#"<path d="M8 12.5v-9M4.5 7 8 3.5 11.5 7" stroke-width="1.6"/>"#;
pub(crate) const DOWN: &str = r#"<path d="M8 3.5v9M4.5 9 8 12.5 11.5 9" stroke-width="1.6"/>"#;
pub(crate) const STAR: &str = r#"<path d="m8 2.4 1.7 3.5 3.8.5-2.8 2.7.7 3.8L8 11.1l-3.4 1.8.7-3.8-2.8-2.7 3.8-.5z"/>"#;
pub(crate) const STAR_FULL: &str =
    r##"<path fill="#000" d="m8 2.4 1.7 3.5 3.8.5-2.8 2.7.7 3.8L8 11.1l-3.4 1.8.7-3.8-2.8-2.7 3.8-.5z"/>"##;
pub(crate) const FLIP: &str = r#"<path d="M8 2v12M6 5 2.5 8 6 11zM10 5l3.5 3L10 11z"/>"#;
pub(crate) const EYE: &str =
    r#"<path d="M1.8 8S4 3.8 8 3.8 14.2 8 14.2 8 12 12.2 8 12.2 1.8 8 1.8 8z"/><circle cx="8" cy="8" r="1.9"/>"#;
pub(crate) const FIT: &str = r#"<path d="M2.5 6V3.5a1 1 0 0 1 1-1H6M10 2.5h2.5a1 1 0 0 1 1 1V6M13.5 10v2.5a1 1 0 0 1-1 1H10M6 13.5H3.5a1 1 0 0 1-1-1V10"/>"#;
pub(crate) const RUN: &str = r#"<path d="M5.5 3.8v8.4L12 8z"/>"#;
pub(crate) const PAUSE: &str = r#"<path d="M5.8 4.2v7.6M10.2 4.2v7.6" stroke-width="1.8"/>"#;
pub(crate) const STOP: &str = r#"<path d="M5 5h6v6H5z"/>"#;
pub(crate) const TABLE: &str = r#"<path d="M3 3.5h10v9H3zM3 6.5h10M3 9.5h10M6.5 6.5v6"/>"#;
pub(crate) const CHECK: &str = r#"<path d="M3 8.5l2 2 3.5-4M9.5 11h4M10.5 6h3"/>"#;
pub(crate) const THOUGHT: &str = r#"<path d="M8 3.9a1.9 1.9 0 0 0-3.7.4A2 2 0 0 0 3 7.4a2 2 0 0 0 .9 3.2A2.1 2.1 0 0 0 8 11.9M8 3.9a1.9 1.9 0 0 1 3.7.4A2 2 0 0 1 13 7.4a2 2 0 0 1-.9 3.2A2.1 2.1 0 0 1 8 11.9M8 3.6v8.7M5.6 7.6c.9 0 1.4-.4 1.6-1M10.4 7.6c-.9 0-1.4-.4-1.6-1"/>"#;
pub(crate) const GLOBE: &str =
    r#"<circle cx="8" cy="8" r="5.5"/><path d="M2.5 8h11M8 2.5c-3.4 3.4-3.4 7.6 0 11M8 2.5c3.4 3.4 3.4 7.6 0 11"/>"#;
pub(crate) const DOCUMENT: &str = r#"<path d="M4 2.5h5.5L12 5v8.5H4zM9.3 2.6v2.6H12M6 8h4M6 10.5h4"/>"#;
pub(crate) const FILTER: &str = r#"<path d="M2.5 3h11L9.5 8v5l-3-1.5V8z"/>"#;

/// Pictures of a piece of track and of a via, heavy enough to carry the colour of a layer.
pub(crate) const TRACK: &str = r#"<path d="M2.3 12h4l4.6-7.6h2.8" stroke-width="2.4"/>"#;
pub(crate) const VIA: &str = r#"<circle cx="8" cy="8" r="4.1" stroke-width="3"/>"#;

/// The kestrel of the logo, from `design/logo/mark.svg`.
pub(crate) const PREVIOUS: &str = r#"<path d="M9.6 4 5.6 8l4 4" stroke-width="1.5"/>"#;
pub(crate) const NEXT: &str = r#"<path d="m6.4 4 4 4-4 4" stroke-width="1.5"/>"#;
pub(crate) const MARK: &str = r##"<path fill="#000" stroke="none" transform="translate(8.4 7.7) scale(.03125) rotate(40)" d="M-4 -136C9 -143 22 -139 28 -130C36 -129 42 -123 42 -113C37 -117 32 -116 29 -112C27 -99 28 -84 38 -86C52 -90 58 -114 82 -117C138 -122 203 -72 246 8C205 -26 169 -38 131 -36C92 -33 50 -20 32 8C24 22 21 44 20 70L40 168Q0 184 -40 168L-20 70C-21 44 -25 22 -35 8C-54 -18 -100 -34 -152 -36C-196 -38 -238 -26 -286 8C-236 -72 -160 -122 -90 -118C-58 -115 -48 -89 -35 -86C-24 -84 -26 -124 -4 -136ZM-42.4 180Q0 197 42.4 180L46.5 200Q0 220 -46.5 200Z"/>"##;
/// The logos of Anthropic's Claude, of OpenAI and of Google's Gemini, which are theirs and stand only for who answers.
pub(crate) const CLAUDE: &str = r##"<path fill="#000" fill-rule="evenodd" stroke="none" transform="scale(.0625)" d="m50.228 170.321 50.357-28.257.843-2.463-.843-1.361h-2.462l-8.426-.518-28.775-.778-24.952-1.037-24.175-1.296-6.092-1.297L0 125.796l.583-3.759 5.12-3.434 7.324.648 16.202 1.101 24.304 1.685 17.629 1.037 26.118 2.722h4.148l.583-1.685-1.426-1.037-1.101-1.037-25.147-17.045-27.22-18.017-14.258-10.37-7.713-5.25-3.888-4.925-1.685-10.758 7-7.713 9.397.649 2.398.648 9.527 7.323 20.35 15.75L94.817 91.9l3.889 3.24 1.555-1.102.195-.777-1.75-2.917-14.453-26.118-15.425-26.572-6.87-11.018-1.814-6.61c-.648-2.723-1.102-4.991-1.102-7.778l7.972-10.823L71.42 0 82.05 1.426l4.472 3.888 6.61 15.101 10.694 23.786 16.591 32.34 4.861 9.592 2.592 8.879.973 2.722h1.685v-1.556l1.36-18.211 2.528-22.36 2.463-28.776.843-8.1 4.018-9.722 7.971-5.25 6.222 2.981 5.12 7.324-.713 4.73-3.046 19.768-5.962 30.98-3.889 20.739h2.268l2.593-2.593 10.499-13.934 17.628-22.036 7.778-8.749 9.073-9.657 5.833-4.601h11.018l8.1 12.055-3.628 12.443-11.342 14.388-9.398 12.184-13.48 18.147-8.426 14.518.778 1.166 2.01-.194 30.46-6.481 16.462-2.982 19.637-3.37 8.88 4.148.971 4.213-3.5 8.62-20.998 5.184-24.628 4.926-36.682 8.685-.454.324.519.648 16.526 1.555 7.065.389h17.304l32.21 2.398 8.426 5.574 5.055 6.805-.843 5.184-12.962 6.611-17.498-4.148-40.83-9.721-14-3.5h-1.944v1.167l11.666 11.406 21.387 19.314 26.767 24.887 1.36 6.157-3.434 4.86-3.63-.518-23.526-17.693-9.073-7.972-20.545-17.304h-1.36v1.814l4.73 6.935 25.017 37.59 1.296 11.536-1.814 3.76-6.481 2.268-7.13-1.297-14.647-20.544-15.1-23.138-12.185-20.739-1.49.843-7.194 77.448-3.37 3.953-7.778 2.981-6.48-4.925-3.436-7.972 3.435-15.749 4.148-20.544 3.37-16.333 3.046-20.285 1.815-6.74-.13-.454-1.49.194-15.295 20.999-23.267 31.433-18.406 19.702-4.407 1.75-7.648-3.954.713-7.064 4.277-6.286 25.47-32.405 15.36-20.092 9.917-11.6-.065-1.686h-.583L44.07 198.125l-12.055 1.555-5.185-4.86.648-7.972 2.463-2.593 20.35-13.999-.064.065Z"/>"##;
pub(crate) const OPENAI: &str = r##"<path fill="#000" fill-rule="evenodd" stroke="none" transform="scale(.0389) translate(-100 -100)" d="M252.794 108.802C289.191 99.0484 326.265 110.305 351.148 135.135C385.113 126.072 422.85 134.862 449.492 161.505C476.136 188.149 484.925 225.888 475.862 259.85V259.854C500.696 284.735 511.95 321.81 502.198 358.207C492.447 394.602 464.161 421.084 430.215 430.217C421.083 464.162 394.603 492.448 358.206 502.199C321.812 511.951 284.734 500.693 259.852 475.864C225.887 484.927 188.15 476.137 161.507 449.495C134.864 422.851 126.073 385.111 135.136 351.149C110.304 326.266 99.0496 289.192 108.801 252.795C118.552 216.4 146.84 189.918 180.784 180.785C189.917 146.841 216.396 118.553 252.794 108.802ZM374.292 407.145C374.292 411.271 372.092 415.086 368.517 417.148L283.723 466.102C302.487 480.585 327.555 486.459 352.217 479.852C386.997 470.532 410.068 439.312 410.555 405.006V317.717C410.555 315.08 409.125 312.621 406.843 311.303L374.292 292.509V407.145ZM251.868 415.897C248.296 417.959 243.893 417.959 240.317 415.897L155.526 366.942C152.366 390.436 159.811 415.08 177.866 433.136H177.863C203.325 458.594 241.896 462.962 271.85 446.232L347.449 402.586C349.735 401.268 351.148 398.8 351.148 396.163V358.579L251.868 415.897ZM368.602 220.628C366.319 219.309 363.474 219.318 361.191 220.637L328.641 239.431L427.921 296.749C431.496 298.811 433.697 302.627 433.697 306.752V404.661C455.622 395.654 473.244 376.881 479.851 352.218C489.169 317.442 473.668 281.85 444.201 264.274L368.602 220.628ZM177.303 206.34C155.377 215.348 137.756 234.122 131.148 258.783C121.832 293.561 137.331 329.153 166.799 346.727L242.398 390.373C244.68 391.692 247.525 391.684 249.807 390.366L282.357 371.572L183.078 314.253C179.504 312.189 177.303 308.375 177.303 304.251V206.34ZM259.849 279.145V331.858L305.5 358.213L351.15 331.858V279.145L305.5 252.789L259.849 279.145ZM327.276 144.9C308.512 130.418 283.445 124.543 258.782 131.15C224.002 140.471 200.931 171.691 200.445 205.995V293.286C200.445 295.923 201.875 298.381 204.158 299.7L236.707 318.493V203.856C236.707 199.731 238.909 195.916 242.483 193.853L327.276 144.9ZM433.137 177.867C407.675 152.407 369.103 148.038 339.149 164.769L263.55 208.415C261.265 209.734 259.852 212.202 259.852 214.838V252.423L359.132 195.105C362.703 193.041 367.108 193.041 370.682 195.105L455.473 244.06C458.635 220.567 451.189 195.922 433.135 177.867H433.137Z"/>"##;
pub(crate) const GEMINI: &str = r##"<path fill="#000" stroke="none" transform="scale(.6667)" d="M11.04 19.32Q12 21.51 12 24q0-2.49.93-4.68.96-2.19 2.58-3.81t3.81-2.55Q21.51 12 24 12q-2.49 0-4.68-.93a12.3 12.3 0 0 1-3.81-2.58 12.3 12.3 0 0 1-2.58-3.81Q12 2.49 12 0q0 2.49-.96 4.68-.93 2.19-2.55 3.81a12.3 12.3 0 0 1-3.81 2.58Q2.49 12 0 12q2.49 0 4.68.96 2.19.93 3.81 2.55t2.55 3.81"/>"##;
/// Drawn pointing down, and turned for a closed section.
pub(crate) const CARET: &str = r#"<path d="M5.2 6.6 8 9.4l2.8-2.8" stroke-width="1.5"/>"#;
/// The same for something folded, where nothing turns it.
pub(crate) const CARET_SHUT: &str = r#"<path d="M6.6 5.2 9.4 8l-2.8 2.8" stroke-width="1.5"/>"#;
/// Back to what a value was without one of its own.
pub(crate) const CLEAR: &str = r#"<path d="M3 8a5 5 0 1 0 1.6-3.7M3 2v3h3"/>"#;
pub(crate) const TICK: &str = r#"<path d="M4 8.2l2.8 2.8L12 5.4" stroke-width="1.6"/>"#;
pub(crate) const MINIMISE: &str = r#"<path d="M4 8h8"/>"#;
#[cfg(not(target_os = "macos"))]
pub(crate) const MAXIMISE: &str = r#"<path d="M4.5 4.5h7v7h-7z"/>"#;

/// The button of a panel at the edge of the window.
pub(crate) fn panel(button: StripButton) -> &'static str {
    match button {
        StripButton::Panel(Panel::Browse) => r#"<path d="M3 4h10M3 8h10M3 12h6.5"/>"#,
        StripButton::Panel(Panel::Props) => {
            r#"<path d="M2.5 5h4.7M11 5h2.5M2.5 11H5M8.8 11h4.7"/><circle cx="9.1" cy="5" r="1.8"/><circle cx="6.9" cy="11" r="1.8"/>"#
        }
        StripButton::Panel(Panel::Simulation) => r#"<path d="M1.8 9h2.7l1.9-5.5 3.2 9L11.5 9h2.7"/>"#,
        StripButton::Panel(Panel::History) => r#"<circle cx="8" cy="8" r="5.7"/><path d="M8 4.8v3.4l2.3 1.4"/>"#,
        StripButton::Panel(Panel::Versions) => {
            r#"<circle cx="4.8" cy="3.8" r="1.7"/><circle cx="4.8" cy="12.2" r="1.7"/><circle cx="11.4" cy="6" r="1.7"/><path d="M4.8 5.5v5M11.4 7.7c0 2.6-4.6 1.6-6.2 3"/>"#
        }
        StripButton::Panel(Panel::Assistant) => r#"<path d="M2.8 3.5h10.4v7H7.4L4.6 13v-2.5H2.8z"/>"#,
        StripButton::Panel(Panel::Tables) | StripButton::Table(TableTab::Parts) => TABLE,
        StripButton::Table(TableTab::Nets) => r#"<path d="M3 4h.01M6 4h7M3 8h.01M6 8h7M3 12h.01M6 12h7"/>"#,
        StripButton::Table(_) => r#"<path d="M3 8.6l3.3 3.2L13 4.6"/>"#,
    }
}

/// A warning is a triangle and an error a dot, so that they differ by more than their colour.
pub(crate) const WARNING: &str = r##"<path fill="#000" d="M8 3 14 13H2z"/>"##;

pub(crate) fn tool(id: &str) -> &'static str {
    match id {
        "select" => r#"<path d="M4 2.5v10l2.6-2.4 1.7 3.7 1.7-.8-1.7-3.6H12z"/>"#,
        "route" => {
            r#"<path d="M3.5 12.5H7l4-4v-5M2 12.5a1.5 1.5 0 1 0 3 0 1.5 1.5 0 0 0-3 0M9.5 3.5a1.5 1.5 0 1 0 3 0 1.5 1.5 0 0 0-3 0"/>"#
        }
        "pair" => r#"<path d="M2 10h4l4-4V2M2 14h5.5L14 7.5V2"/>"#,
        "multi" => r#"<path d="M2 6h2.5L8 2.5V1.5M2 10h4.5L12 4.5v-3M2 14h6.5l6-6V1.5"/>"#,
        "tune" => r#"<path d="M1.5 8h2V4h2.5v8h2.5V4H11v4h3.5"/>"#,
        "via" => {
            r#"<path d="M8 2.5a5.5 5.5 0 1 0 0 11 5.5 5.5 0 0 0 0-11M8 5.8a2.2 2.2 0 1 0 0 4.4 2.2 2.2 0 0 0 0-4.4"/>"#
        }
        "testpoint" => r#"<path d="M8 9a2.6 2.6 0 1 0 0 5.2A2.6 2.6 0 0 0 8 9M8 9V5.5M6 2h4L8 5.5z"/>"#,
        "zone" => r#"<path d="M2.5 5 8 2.5 13.5 6l-2 7.5H4zM5 7l5 5M7.5 5.5l4 4"/>"#,
        "part" => r#"<path d="M5 3.5h6v9H5zM2.5 5.5H5M2.5 8H5M2.5 10.5H5M11 5.5h2.5M11 8h2.5M11 10.5h2.5"/>"#,
        "measure" => r#"<path d="M2 10.5 10.5 2 14 5.5 5.5 14zM5 7.5l1.5 1.5M7.5 5 9 6.5"/>"#,
        "dim" => r#"<path d="M2 3.5v9M14 3.5v9M2.5 8h11M5 5.5 2.5 8 5 10.5M11 5.5 13.5 8 11 10.5"/>"#,
        "probe" => r#"<path d="M2 14l3.5-3.5M4.5 8.5l3 3 6-6-3-3z"/>"#,
        "wire" => r#"<path d="M2 12.5h6v-9h6"/>"#,
        "breakwire" => r#"<path d="M1.5 8H5M11 8h3.5M5 5v6M11 5v6"/>"#,
        "bus" => r#"<path d="M2 13h5V4h7M2 11h3V2h9"/>"#,
        "label" => r#"<path d="M2.5 5h7l4 3-4 3h-7z"/>"#,
        "global" => r#"<path d="M2 8l3-3h9v6H5z"/>"#,
        "port" => r#"<path d="M2.5 5h8L14 8l-3.5 3h-8zM5 8h4"/>"#,
        "entry" => r#"<path d="M3 13.5 12 4.5M2 2.5v11M12 4.5h2.5"/>"#,
        "note" | "text" => r#"<path d="M4 4h8M8 4v8.5M6.5 12.5h3"/>"#,
        "symbol" => r#"<path d="M4.5 3.5h7v9h-7zM2 6h2.5M2 10h2.5M11.5 8H14"/>"#,
        // Two parts that are joined, in a frame.
        "placeblock" | "saveblock" | "layoutblock" => {
            r#"<path d="M2 2h12v12H2zM4.5 4.5h3v3h-3zM8.5 8.5h3v3h-3zM7.5 6H10v2.5"/>"#
        }
        "table" => r#"<path d="M2 3h12v10H2zM2 6.5h12M2 9.8h12M6.5 3v10"/>"#,
        "picture" => r#"<path d="M2 3h12v10H2zM2 11l3.5-3.5 3 3L11 8l3 3M5.5 6h.01"/>"#,
        "power" => r#"<path d="M8 13V5M4.5 6.5 8 3l3.5 3.5"/>"#,
        "nc" => r#"<path d="m4 4 8 8M12 4l-8 8"/>"#,
        "drag" => {
            r#"<path d="M8 2v12M2 8h12M6.3 3.7 8 2l1.7 1.7M6.3 12.3 8 14l1.7-1.7M3.7 6.3 2 8l1.7 1.7M12.3 6.3 14 8l-1.7 1.7"/>"#
        }
        "fanout" => r#"<path d="M6 6h4v4H6zM6 6 2.5 2.5M10 6l3.5-3.5M6 10l-3.5 3.5M10 10l3.5 3.5"/>"#,
        "auto" => r#"<path d="M9 2 4 9h3.5L7 14l5-7H8.5z"/>"#,
        "rulearea" => r#"<path d="M3 3h10v10H3zM5.5 8.2l1.8 1.8 3.4-3.8"/>"#,
        "partroom" => r#"<path d="M2.5 5V2.5H5M11 2.5h2.5V5M13.5 11v2.5H11M5 13.5H2.5V11M6 6h4v4H6z"/>"#,
        "keepout" => r#"<path d="M8 2.5a5.5 5.5 0 1 0 0 11 5.5 5.5 0 0 0 0-11M4.2 4.2l7.6 7.6"/>"#,
        "stitch" => r#"<path d="M4 4h.1M8 4h.1M12 4h.1M4 8h.1M8 8h.1M12 8h.1M4 12h.1M8 12h.1M12 12h.1"/>"#,
        "shield" => r#"<path d="M2 8h12M4 4.5h.1M8 4.5h.1M12 4.5h.1M4 11.5h.1M8 11.5h.1M12 11.5h.1"/>"#,
        "textbox" => r#"<path d="M2.5 3h11v10h-11zM5 6h6M5 8.5h6M5 11h3"/>"#,
        "shape" | "sheetshape" => r#"<path d="M2.5 9.5h6v4h-6zM11 2.5a3 3 0 1 0 0 6 3 3 0 0 0 0-6"/>"#,
        "outline" => r#"<path d="M3 5.5 5.5 3h5L13 5.5v5L10.5 13h-5L3 10.5z"/>"#,
        "hole" => r#"<path d="M8 2.5a5.5 5.5 0 1 0 0 11 5.5 5.5 0 0 0 0-11M8 6v4M6 8h4"/>"#,
        "gridorigin" | "drillorigin" => r#"<path d="M8 4.5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7M8 1.5v13M1.5 8h13"/>"#,
        "similar" => r#"<path d="M2.5 2.5h5v5h-5zM8.5 8.5h5v5h-5z"/>"#,
        "copper" => r#"<path d="M2.5 8a2 2 0 1 0 4 0 2 2 0 0 0-4 0M6.5 8h7"/>"#,
        "wholenet" => {
            r#"<path d="M3.5 5a1.5 1.5 0 1 0 0-3 1.5 1.5 0 0 0 0 3M12.5 6a1.5 1.5 0 1 0 0-3 1.5 1.5 0 0 0 0 3M8 14a1.5 1.5 0 1 0 0-3 1.5 1.5 0 0 0 0 3M3.5 5v3h9V6M8 8v3"/>"#
        }
        "onlayer" => r#"<path d="M8 3 14 6 8 9 2 6zM2 9.5 8 12.5 14 9.5"/>"#,
        "all" => r#"<path d="M2.5 5V2.5H5M11 2.5h2.5V5M13.5 11v2.5H11M5 13.5H2.5V11M5.5 5.5h5v5h-5z"/>"#,
        "sym-pin" => r#"<path d="M2 8h7M9 3.5v9M11.5 3.5h2v9h-2"/>"#,
        "fp-pad" => r#"<path d="M3.5 5h4v6h-4zM9.5 5h3v6h-3z"/>"#,
        "fp-line" | "sym-line" => r#"<path d="M3 13 13 3"/>"#,
        "fp-arc" | "sym-arc" => r#"<path d="M3 12.5a6.5 6.5 0 0 1 10 -7"/>"#,
        "fp-circle" | "sym-circle" => r#"<path d="M8 2.5a5.5 5.5 0 1 0 0 11 5.5 5.5 0 0 0 0-11"/>"#,
        "fp-rect" | "sym-rect" => r#"<path d="M2.5 4h11v8h-11z"/>"#,
        "fp-poly" | "sym-poly" => r#"<path d="M3 5.5 8 2.5l5 3.5-2 7H4.5z"/>"#,
        "fp-text" | "sym-text" => r#"<path d="M4 4h8M8 4v8.5M6.5 12.5h3"/>"#,
        _ => r#"<path d="M2.5 3h11v10h-11zM2.5 6h11"/>"#,
    }
}

/// What can be done with the thing that is selected. The lock is closed when `on`.
pub(crate) fn action(id: &str, on: bool) -> &'static str {
    match id {
        "rotate" => r#"<path d="M13 8a5 5 0 1 1-1.6-3.7M13 2v3h-3"/>"#,
        "mirror" => r#"<path d="M8 2v12M6 5 2 12h4zM10 5l4 7h-4z"/>"#,
        "side" => r#"<path d="M5 13V3.5M2.6 5.9 5 3.5l2.4 2.4M11 3v9.5M8.6 10.1l2.4 2.4 2.4-2.4"/>"#,
        "lock" if on => r#"<path d="M4 7h8v6.5H4zM5.5 7V5a2.5 2.5 0 0 1 5 0v2"/>"#,
        "lock" => r#"<path d="M4 7h8v6.5H4zM5.5 7V4.6a2.5 2.5 0 0 1 4.8-1"/>"#,
        "delete" => r#"<path d="M3 4.5h10M6.2 4.5V3h3.6v1.5M4.3 4.5l.6 8.5h6.2l.6-8.5M6.8 7v3.6M9.2 7v3.6"/>"#,
        "duplicate" => r#"<path d="M5.5 5.5h8v8h-8zM10.5 5.5v-3h-8v8h3"/>"#,
        "route" => tool("route"),
        "wholenet" => {
            r#"<path d="M4 8h4M8 8l3.2-3.8M8 8l3.2 3.8M1.5 8a1.2 1.2 0 1 0 2.4 0 1.2 1.2 0 0 0-2.4 0M11 3.2a1.2 1.2 0 1 0 2.4 0 1.2 1.2 0 0 0-2.4 0M11 12.8a1.2 1.2 0 1 0 2.4 0 1.2 1.2 0 0 0-2.4 0"/>"#
        }
        "vboard" | "vsch" => r#"<path d="M6 3H3v10h10v-3M9 3h4v4M13 3 7 9"/>"#,
        "enter" => r#"<path d="M9 2.5h4.5v11H9M2.5 8h7M7 5.5 9.5 8 7 10.5"/>"#,
        "d3" => r#"<path d="M8 2 13.5 5v6L8 14l-5.5-3V5zM2.5 5 8 8l5.5-3M8 8v6"/>"#,
        "go" => r#"<circle cx="8" cy="8" r="4"/><path d="M8 1.8v3M8 11.2v3M1.8 8h3M11.2 8h3"/>"#,
        "only" => r#"<path d="M8 2.5 14 5.8 8 9 2 5.8zM2 10l6 3.2L14 10"/>"#,
        "refillchosen" => tool("zone"),
        "save" => r#"<path d="M3 3h8l2.5 2.5V13H3zM5.5 3v3.5h4.5V3M5.5 13V9.5h5V13"/>"#,
        "saveas" => r#"<path d="M7 13H3V3h8l2 2v2.5M5.5 3v3h4V3M9 13l.5-2 3.5-3.5 1.5 1.5L11 12.5z"/>"#,
        "sym-close" | "fp-close" => CLOSE,
        "finish" => r#"<path d="M3 13.5c0-5 9-2 9-7.5V3M9.5 5.5 12 3l2.5 2.5"/>"#,
        "assemble" => STOP,
        "prevfound" => r#"<path d="M9.5 4 5.5 8l4 4"/>"#,
        "nextfound" => r#"<path d="M6.5 4l4 4-4 4"/>"#,
        _ => DOTS,
    }
}

pub(crate) const ALIGN: [(&str, &str); 8] = [
    ("al-left", r#"<path d="M2.5 2v12M5 4.5h8v2.5H5zM5 9.5h5V12H5z"/>"#),
    ("al-centre", r#"<path d="M8 2v12M3.5 4.5h9V7h-9zM5 9.5h6V12H5z"/>"#),
    ("al-right", r#"<path d="M13.5 2v12M3 4.5h8V7H3zM6 9.5h5V12H6z"/>"#),
    ("al-top", r#"<path d="M2 2.5h12M4.5 5v8H7V5zM9.5 5v5H12V5z"/>"#),
    ("al-middle", r#"<path d="M2 8h12M4.5 3.5v9H7v-9zM9.5 5v6H12V5z"/>"#),
    ("al-bottom", r#"<path d="M2 13.5h12M4.5 3v8H7V3zM9.5 6v5H12V6z"/>"#),
    ("al-across", r#"<path d="M2.5 2v12M13.5 2v12M6.5 5h3v6h-3z"/>"#),
    ("al-down", r#"<path d="M2 2.5h12M2 13.5h12M5 6.5h6v3H5z"/>"#),
];

/// Takes the text colour of wherever it is put, which GPUI's own `svg` does not.
pub(crate) fn icon(body: &'static str) -> Canvas<()> {
    turned(body, 0.)
}

/// An icon turned about its middle, in degrees.
pub(crate) fn turned(body: &'static str, by: f32) -> Canvas<()> {
    canvas(
        |_, _, _| {},
        move |b, (), window, cx| {
            let whole = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.35" stroke-linejoin="round" stroke-linecap="round">{body}</svg>"##
            );
            let (ink, scale) = (window.text_style().color, window.scale_factor());
            let turn = TransformationMatrix::unit()
                .translate(b.center().scale(scale))
                .rotate(radians(by.to_radians()))
                .translate(b.center().scale(-scale));
            // The bodies are our own, so one that fails to draw is only missing from the picture.
            let _ = window.paint_svg(b, body.into(), Some(whole.as_bytes()), turn, ink, cx);
        },
    )
    .size(px(16.))
    .flex_none()
}
