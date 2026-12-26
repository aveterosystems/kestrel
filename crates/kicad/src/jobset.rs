//! KiCad's job sets, `.kicad_jobset`: a list of jobs, each a kind of output with its settings, and where their files
//! go. `kicad-cli jobset run` makes them all in one go.
//!
//! The file is JSON, as JOBSET in KiCad's common/jobs/jobset.cpp writes it.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//!
//! Jobs of kinds not known here, settings not known here and everything else in the file are kept as they are.

use serde_json::{Map, Value, json};

/// The ending of the file.
pub const JOBSET_ENDING: &str = "kicad_jobset";

/// The version of the file that is known here.
const VERSION: u64 = 1;

/// A whole job set, as read.
#[derive(Clone, Debug, PartialEq)]
pub struct Jobset {
    all: Map<String, Value>,
}

/// The jobs that both KiCad and this program can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Job {
    BoardCheck,
    SchematicCheck,
    Gerbers,
    Drill,
    Positions,
    PartsList,
    SchematicPdf,
    BoardPdf,
    Ipc2581,
    Odb,
    TestNetlist,
    Step,
}

/// Where the files of a job set go: a folder, or a zip file. The path is relative to the project's folder and may hold
/// `${PROJECTNAME}`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Destination {
    pub is_zip: bool,
    pub path: String,
}

impl Job {
    pub const ALL: [Self; 12] = [
        Self::BoardCheck,
        Self::SchematicCheck,
        Self::Gerbers,
        Self::Drill,
        Self::Positions,
        Self::PartsList,
        Self::SchematicPdf,
        Self::BoardPdf,
        Self::Ipc2581,
        Self::Odb,
        Self::TestNetlist,
        Self::Step,
    ];

    /// The kind as the file names it.
    pub fn kind(self) -> &'static str {
        match self {
            Self::BoardCheck => "pcb_drc",
            Self::SchematicCheck => "sch_erc",
            Self::Gerbers => "pcb_export_gerbers",
            Self::Drill => "pcb_export_drill",
            Self::Positions => "pcb_export_pos",
            Self::PartsList => "sch_export_bom",
            Self::SchematicPdf => "sch_export_plot_pdf",
            Self::BoardPdf => "pcb_export_pdf",
            Self::Ipc2581 => "pcb_export_ipc2581",
            Self::Odb => "pcb_export_odb",
            Self::TestNetlist => "pcb_export_ipcd356",
            Self::Step => "pcb_export_3d",
        }
    }

    /// The known job an entry of the file is. KiCad's 3D job also makes GLB, VRML and others, which are not known here.
    fn of(entry: &Value) -> Option<Self> {
        let kind = entry.get("type")?.as_str()?;
        let job = Self::ALL.into_iter().find(|job| job.kind() == kind)?;
        let format = entry
            .get("settings")
            .and_then(|s| s.get("format"))
            .and_then(Value::as_str);
        (job != Self::Step || format == Some("step")).then_some(job)
    }

    /// What KiCad is told for a new job of this kind, where its own defaults differ from what is made here.
    fn settings(self) -> Value {
        match self {
            // Only errors stop the set, and the report goes beside the files.
            Self::BoardCheck => json!({ "fail_on_error": true, "severity": 32, "format": "report",
                "units": "mm", "output_filename": "drc.rpt" }),
            Self::SchematicCheck => json!({ "fail_on_error": true, "severity": 32, "format": "report",
                "units": "mm", "output_filename": "erc.rpt" }),
            Self::Gerbers => json!({ "use_x2_format": true, "create_gerber_job_file": true,
                "include_netlist_attributes": true, "precision": 6, "use_protel_file_extension": false }),
            Self::Drill => json!({ "format": "excellon", "units": "mm", "generate_map": true,
                "map_format": "gerberx2", "excellon.oval_drill_route": true }),
            Self::Positions => json!({ "format": "csv", "units": "mm", "side": "both", "single_file": true,
                "exclude_dnp": true }),
            // Without columns KiCad's file is empty; these are its command line's own.
            Self::PartsList => json!({ "fields_ordered": ["Reference", "Value", "Footprint", "${QUANTITY}", "${DNP}"],
                "fields_labels": ["Refs", "Value", "Footprint", "Qty", "DNP"], "fields_group_by": ["Value", "Footprint"],
                "sort_field": "Refs", "field_delimiter": ",", "string_delimiter": "\"", "ref_delimiter": ",",
                "ref_range_delimiter": "", "output_filename": "${PROJECTNAME}-parts.csv" }),
            // KiCad otherwise names this file without an ending.
            Self::Ipc2581 => json!({ "units": "mm", "version": "C", "output_filename": "${PROJECTNAME}-ipc2581.xml" }),
            Self::Odb => json!({ "units": "mm", "compression": "tgz", "output_filename": "${PROJECTNAME}-odb.tgz" }),
            Self::Step => json!({ "format": "step", "overwrite": true, "output_filename": "${PROJECTNAME}.step" }),
            Self::SchematicPdf | Self::BoardPdf | Self::TestNetlist => json!({}),
        }
    }

    /// A lasting id for the job made here, so that saving again changes nothing.
    fn id(self) -> String {
        let place = Self::ALL.iter().position(|j| *j == self).unwrap_or_default();
        format!("6b657374-7265-4c00-8000-{place:012x}")
    }
}

impl Default for Jobset {
    fn default() -> Self {
        let all = json!({ "jobs": [], "meta": { "version": VERSION }, "outputs": [] });
        Self {
            all: all.as_object().cloned().unwrap_or_default(),
        }
    }
}

impl Jobset {
    /// Reads a file. The error says what is wrong, in words for the user.
    pub fn parse(text: &str) -> Result<Self, String> {
        let all: Map<String, Value> = serde_json::from_str(text).map_err(|e| format!("it is damaged: {e}"))?;
        let version = all.get("meta").and_then(|m| m.get("version")).and_then(Value::as_u64);
        if version.is_some_and(|v| v > VERSION) {
            return Err("it is from a newer version of KiCad".to_owned());
        }
        let is_list = |key: &str| all.get(key).is_none_or(Value::is_array);
        if !is_list("jobs") || !is_list("outputs") {
            return Err("its jobs are not a list".to_owned());
        }
        Ok(Self { all })
    }

    /// The text to write.
    pub fn text(&self) -> String {
        let mut text = serde_json::to_string_pretty(&self.all).unwrap_or_default();
        text.push('\n');
        text
    }

    /// The known jobs, each once, in the order of the file.
    pub fn jobs(&self) -> Vec<Job> {
        let mut out = vec![];
        for job in self.list("jobs").iter().filter_map(Job::of) {
            if !out.contains(&job) {
                out.push(job);
            }
        }
        out
    }

    /// The settings of a job, if the set has it.
    pub fn settings(&self, job: Job) -> Option<&Map<String, Value>> {
        let found = self.list("jobs").iter().find(|j| Job::of(j) == Some(job));
        found?.get("settings")?.as_object()
    }

    /// Makes the known jobs these, in the order of [`Job::ALL`], each with its settings and `more` laid over them.
    /// Jobs of other kinds stay where they are, after the known ones.
    pub fn set_jobs(&mut self, wanted: &[Job], more: impl Fn(Job) -> Map<String, Value>) {
        let old = self.list("jobs").to_vec();
        let find = |job: Job| old.iter().find(|j| Job::of(j) == Some(job));
        let mut jobs: Vec<Value> = vec![];
        for job in Job::ALL.into_iter().filter(|j| wanted.contains(j)) {
            let mut entry = find(job).cloned().unwrap_or_else(
                || json!({ "id": job.id(), "type": job.kind(), "description": "", "settings": job.settings() }),
            );
            if let Some(settings) = entry.get_mut("settings").and_then(Value::as_object_mut) {
                settings.extend(more(job));
            }
            jobs.push(entry);
        }
        let is_unknown = |j: &&Value| Job::of(j).is_none();
        jobs.extend(old.iter().filter(is_unknown).cloned());
        // An output that names only jobs that are gone would make nothing, so it makes all of them instead.
        let ids: Vec<Value> = jobs.iter().filter_map(|j| j.get("id").cloned()).collect();
        for output in self.list_mut("outputs") {
            if let Some(only) = output.get_mut("only").and_then(Value::as_array_mut) {
                only.retain(|id| ids.contains(id));
            }
        }
        self.all.insert("jobs".to_owned(), jobs.into());
    }

    /// Where the files go: the first output of the set.
    pub fn destination(&self) -> Option<Destination> {
        let first = self.list("outputs").first()?;
        let path = first.get("settings")?.get("output_path")?.as_str()?;
        Some(Destination {
            is_zip: first.get("type").and_then(Value::as_str) == Some("archive"),
            path: path.to_owned(),
        })
    }

    /// Sends the files to one place. Other outputs of the set are kept.
    pub fn set_destination(&mut self, to: &Destination) {
        let kind = if to.is_zip { "archive" } else { "folder" };
        let mut settings = json!({ "output_path": to.path });
        if to.is_zip {
            settings["format"] = "zip".into();
        }
        let outputs = self.list_mut("outputs");
        if outputs.is_empty() {
            outputs.push(json!({ "id": "6b657374-7265-4c00-8000-0000000000ff", "only": [], "description": "" }));
        }
        let first = &mut outputs[0];
        first["type"] = kind.into();
        first["settings"] = settings;
    }

    fn list(&self, key: &str) -> &[Value] {
        self.all.get(key).and_then(Value::as_array).map_or(&[], Vec::as_slice)
    }

    fn list_mut(&mut self, key: &str) -> &mut Vec<Value> {
        let entry = self.all.entry(key).or_insert_with(|| Value::Array(vec![]));
        if !entry.is_array() {
            *entry = Value::Array(vec![]);
        }
        entry.as_array_mut().expect("made a list just now")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cut down from a job set that KiCad 10 wrote.
    const KICAD: &str = r#"{
  "jobs": [
    { "description": "Perform DRC (Errors)", "id": "b0a9bc60", "type": "pcb_drc",
      "settings": { "fail_on_error": true, "severity": 32, "output_filename": "drc_err.txt" } },
    { "description": "", "id": "38795b0e", "type": "pcb_export_3d", "settings": { "format": "vrml" } },
    { "description": "", "id": "ce3a402b", "type": "pcb_export_drill", "settings": { "units": "in" } }
  ],
  "meta": { "version": 1 },
  "outputs": [
    { "description": "Gerber archive", "id": "d289a4c3", "only": ["ce3a402b", "38795b0e"],
      "settings": { "format": "zip", "output_path": "output/${PROJECTNAME}-gerber.zip" }, "type": "archive" }
  ]
}"#;

    #[test]
    fn a_kicad_job_set_is_read() {
        let set = Jobset::parse(KICAD).unwrap();
        assert_eq!(set.jobs(), [Job::BoardCheck, Job::Drill]);
        let to = set.destination().unwrap();
        assert!(to.is_zip && to.path == "output/${PROJECTNAME}-gerber.zip");
        assert_eq!(set.settings(Job::Drill).unwrap()["units"], "in");
        let step = Jobset::parse(&KICAD.replace("vrml", "step")).unwrap();
        assert_eq!(step.jobs(), [Job::BoardCheck, Job::Step, Job::Drill]);
    }

    #[test]
    fn changing_the_jobs_keeps_what_is_not_known_here() {
        let mut set = Jobset::parse(KICAD).unwrap();
        let layers = |job: Job| {
            let mut more = Map::new();
            if job == Job::Gerbers {
                more.insert("layers".to_owned(), json!(["F.Cu"]));
            }
            more
        };
        set.set_jobs(&[Job::Gerbers, Job::Drill], layers);
        let again = Jobset::parse(&set.text()).unwrap();
        assert_eq!(again.jobs(), [Job::Gerbers, Job::Drill]);
        assert_eq!(
            again.settings(Job::Drill).unwrap()["units"],
            "in",
            "its own settings stay"
        );
        assert_eq!(again.settings(Job::Gerbers).unwrap()["layers"], json!(["F.Cu"]));
        assert!(again.text().contains("pcb_export_3d"), "the job not known here stays");
        assert!(
            !again.text().contains("b0a9bc60"),
            "the check that is no longer wanted goes"
        );
        assert_eq!(again.destination(), set.destination());
        assert_eq!(set.text(), again.text(), "saving again changes nothing");
    }

    #[test]
    fn a_new_set_has_one_place_for_its_files() {
        let mut set = Jobset::default();
        let to = Destination {
            is_zip: false,
            path: "outputs/fab".to_owned(),
        };
        set.set_destination(&to);
        set.set_jobs(&[Job::Ipc2581], |_| Map::new());
        let again = Jobset::parse(&set.text()).unwrap();
        assert_eq!(again.destination(), Some(to));
        assert_eq!(again.jobs(), [Job::Ipc2581]);
    }

    #[test]
    fn files_that_cannot_be_kept_whole_are_refused() {
        for bad in ["{", r#"{"meta": {"version": 2}}"#, r#"{"jobs": 3}"#, "[]"] {
            assert!(Jobset::parse(bad).is_err(), "{bad}");
        }
    }
}
