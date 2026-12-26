//! Design variants: one project built in more than one way. The variant chosen is how the design is drawn, on the
//! sheets, on the board and in 3D, and how the parts list, the position files, the PDFs and the output sets are made.
//!
//! - `choose`: the chooser at the foot of the window, and what choosing a variant does
//! - `parts`: how one part differs in the variant chosen, changed on its symbols and its footprint together
//! - `naming`: making, naming and taking away variants
//! - `undo`: a change of variants as one step in both views

mod choose;
mod naming;
mod parts;
#[cfg(test)]
mod tests;
mod undo;
