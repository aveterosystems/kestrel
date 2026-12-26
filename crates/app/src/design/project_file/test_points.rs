//! The checks of test points as the project's own file has them, in units people type.

use ecad_edit::test_point_checks_fit;
use ecad_model::{Nm, TestPointChecks};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Where they are in the file.
pub(super) const KEY: &str = "test_points";

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct File {
    every_net: bool,
    apart: bool,
    clear_of_parts: bool,
    spacing_mm: f64,
    part_distance_mm: f64,
}

impl Default for File {
    fn default() -> Self {
        Self::from(&TestPointChecks::default())
    }
}

impl From<&TestPointChecks> for File {
    fn from(checks: &TestPointChecks) -> Self {
        Self {
            every_net: checks.every_net,
            apart: checks.apart,
            clear_of_parts: checks.clear_of_parts,
            spacing_mm: checks.spacing as f64 / 1e6,
            part_distance_mm: checks.part_distance as f64 / 1e6,
        }
    }
}

/// The checks the file asks for. The usual ones where it says nothing, and `Err` with what to tell the user when what
/// it says cannot be.
pub(super) fn read(value: Option<&Value>) -> Result<TestPointChecks, String> {
    let Some(value) = value else {
        return Ok(TestPointChecks::default());
    };
    let wrong = |why: &str| format!("The test point checks of the project cannot be read, so they are off: {why}");
    let file = File::deserialize(value).map_err(|e| wrong(&e.to_string()))?;
    let checks = TestPointChecks {
        every_net: file.every_net,
        apart: file.apart,
        clear_of_parts: file.clear_of_parts,
        spacing: (file.spacing_mm * 1e6).round() as Nm,
        part_distance: (file.part_distance_mm * 1e6).round() as Nm,
    };
    test_point_checks_fit(&checks).map_err(wrong)?;
    Ok(checks)
}

/// What the file holds for them. `None` for the usual ones, which need no place.
pub(super) fn value(checks: &TestPointChecks) -> Result<Option<Value>, String> {
    if *checks == TestPointChecks::default() {
        return Ok(None);
    }
    serde_json::to_value(File::from(checks))
        .map(Some)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_come_back_as_they_went_and_the_usual_ones_take_no_place() {
        let checks = TestPointChecks {
            apart: true,
            spacing: 1_905_000,
            ..TestPointChecks::default()
        };
        let value = value(&checks).unwrap().unwrap();
        assert_eq!(value["spacing_mm"], 1.905);
        assert_eq!(read(Some(&value)), Ok(checks));
        assert_eq!(super::value(&TestPointChecks::default()), Ok(None));
        let wrong = serde_json::json!({"apart": true, "spacing_mm": 0.01});
        assert!(read(Some(&wrong)).unwrap_err().contains("0.1 to 50 mm"));
    }
}
