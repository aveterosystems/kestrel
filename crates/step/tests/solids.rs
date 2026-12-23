//! Solids whose size is known exactly, and installed models beside KiCad's own meshes of them.

use std::{f64::consts::PI, path::Path};

use ecad_step::{Error, Mesh, Model};

struct Size {
    lo: [f64; 3],
    hi: [f64; 3],
    area: f64,
    volume: f64,
}

fn size(mesh: &Mesh) -> Size {
    let mut s = Size {
        lo: [f64::MAX; 3],
        hi: [f64::MIN; 3],
        area: 0.0,
        volume: 0.0,
    };
    for piece in &mesh.pieces {
        for t in piece.indices.as_chunks::<3>().0 {
            let p = t.map(|i| glam::Vec3::from(piece.vertices[i as usize].at).as_dvec3());
            for q in p {
                s.lo = [0, 1, 2].map(|k| s.lo[k].min(q[k]));
                s.hi = [0, 1, 2].map(|k| s.hi[k].max(q[k]));
            }
            let n = (p[1] - p[0]).cross(p[2] - p[0]);
            s.area += n.length() / 2.0;
            s.volume += p[0].dot(n) / 6.0;
        }
    }
    s
}

fn file(records: &str) -> String {
    format!(
        "ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\n\
         #1=DIRECTION('',(0.,0.,1.));\n#2=DIRECTION('',(1.,0.,0.));\n\
         #3=CARTESIAN_POINT('',(0.,0.,0.));\n#4=AXIS2_PLACEMENT_3D('',#3,#1,#2);\n\
         {records}ENDSEC;\nEND-ISO-10303-21;\n"
    )
}

/// Radius 2 and 3 high, with its side blue. The seam is one edge used both ways.
const CAN: &str = "#5=CARTESIAN_POINT('',(0.,0.,3.));\n#6=AXIS2_PLACEMENT_3D('',#5,#1,#2);\n\
    #10=CARTESIAN_POINT('',(2.,0.,0.));\n#11=VERTEX_POINT('',#10);\n\
    #12=CARTESIAN_POINT('',(2.,0.,3.));\n#13=VERTEX_POINT('',#12);\n\
    #20=CIRCLE('',#4,2.);\n#21=EDGE_CURVE('',#11,#11,#20,.T.);\n\
    #22=CIRCLE('',#6,2.);\n#23=EDGE_CURVE('',#13,#13,#22,.T.);\n\
    #24=VECTOR('',#1,1.);\n#25=LINE('',#10,#24);\n#26=EDGE_CURVE('',#11,#13,#25,.T.);\n\
    #30=ORIENTED_EDGE('',*,*,#21,.T.);\n#31=ORIENTED_EDGE('',*,*,#26,.T.);\n\
    #32=ORIENTED_EDGE('',*,*,#23,.F.);\n#33=ORIENTED_EDGE('',*,*,#26,.F.);\n\
    #34=EDGE_LOOP('',(#30,#31,#32,#33));\n#35=FACE_BOUND('',#34,.T.);\n\
    #36=CYLINDRICAL_SURFACE('',#4,2.);\n#37=ADVANCED_FACE('',(#35),#36,.T.);\n\
    #40=ORIENTED_EDGE('',*,*,#21,.F.);\n#41=EDGE_LOOP('',(#40));\n#42=FACE_BOUND('',#41,.T.);\n\
    #43=PLANE('',#4);\n#44=ADVANCED_FACE('',(#42),#43,.F.);\n\
    #50=ORIENTED_EDGE('',*,*,#23,.T.);\n#51=EDGE_LOOP('',(#50));\n#52=FACE_BOUND('',#51,.T.);\n\
    #53=PLANE('',#6);\n#54=ADVANCED_FACE('',(#52),#53,.T.);\n\
    #60=CLOSED_SHELL('',(#37,#44,#54));\n#61=MANIFOLD_SOLID_BREP('',#60);\n\
    #70=COLOUR_RGB('',0.,0.,1.);\n#71=FILL_AREA_STYLE_COLOUR('',#70);\n#72=FILL_AREA_STYLE('',(#71));\n\
    #73=SURFACE_STYLE_FILL_AREA(#72);\n#74=SURFACE_SIDE_STYLE('',(#73));\n\
    #75=SURFACE_STYLE_USAGE(.BOTH.,#74);\n#76=PRESENTATION_STYLE_ASSIGNMENT((#75));\n\
    #77=STYLED_ITEM('',(#76),#37);\n";

/// A ball of radius 5, whose only bound is a point.
const BALL: &str = "#10=CARTESIAN_POINT('',(0.,0.,-5.));\n#11=VERTEX_POINT('',#10);\n#12=VERTEX_LOOP('',#11);\n\
    #13=FACE_BOUND('',#12,.T.);\n#14=SPHERICAL_SURFACE('',#4,5.);\n#15=ADVANCED_FACE('',(#13),#14,.T.);\n\
    #16=CLOSED_SHELL('',(#15));\n#17=MANIFOLD_SOLID_BREP('',#16);\n";

#[test]
fn a_can_is_as_large_as_it_should_be() {
    let text = file(CAN);
    let mesh = Model::new(text.as_bytes()).unwrap().mesh(0.001);
    let s = size(&mesh);
    assert_eq!((mesh.faces, mesh.failed), (3, 0));
    assert!((s.area / (20.0 * PI) - 1.0).abs() < 2e-3, "{}", s.area);
    // Turned inside out, any face would take its part away.
    assert!((s.volume / (12.0 * PI) - 1.0).abs() < 2e-3, "{}", s.volume);
    let blue = mesh.pieces.iter().find(|p| p.colour == [0.0, 0.0, 1.0, 1.0]).unwrap();
    let only = Mesh {
        pieces: vec![blue.clone()],
        ..Default::default()
    };
    assert!((size(&only).area / (12.0 * PI) - 1.0).abs() < 2e-3);
    // Normals point straight out of the side.
    for v in &blue.vertices {
        let out = glam::vec3(v.at[0], v.at[1], 0.0).normalize();
        assert!(out.dot(v.normal.into()) > 0.9999);
    }
}

#[test]
fn angles_in_degrees_and_splines_without_knots_are_understood() {
    // The can opens to 5 at its top, and its seam is a spline.
    let text = file(CAN)
        .replace(
            "#12=CARTESIAN_POINT('',(2.,0.,3.))",
            "#12=CARTESIAN_POINT('',(5.,0.,3.))",
        )
        .replace("#22=CIRCLE('',#6,2.)", "#22=CIRCLE('',#6,5.)")
        .replace(
            "#25=LINE('',#10,#24)",
            "#25=QUASI_UNIFORM_CURVE('',1,(#10,#12),.UNSPECIFIED.,.F.,.U.)",
        )
        .replace(
            "#36=CYLINDRICAL_SURFACE('',#4,2.);",
            "#36=CONICAL_SURFACE('',#4,2.,45.);\n#80=(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.));\n\
             #81=PLANE_ANGLE_MEASURE_WITH_UNIT(PLANE_ANGLE_MEASURE(0.0174532925),#80);\n\
             #82=(CONVERSION_BASED_UNIT('DEGREE',#81)NAMED_UNIT(#83)PLANE_ANGLE_UNIT());\n\
             #84=(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNIT_ASSIGNED_CONTEXT((#82)));",
        );
    let mesh = Model::new(text.as_bytes()).unwrap().mesh(0.001);
    assert_eq!(mesh.failed, 0);
    let s = size(&mesh);
    assert!((s.volume / (39.0 * PI) - 1.0).abs() < 2e-3, "{}", s.volume);
}

#[test]
fn a_ball_without_edges_is_whole() {
    let text = file(BALL);
    let s = size(&Model::new(text.as_bytes()).unwrap().mesh(0.01));
    assert!((s.area / (100.0 * PI) - 1.0).abs() < 5e-3, "{}", s.area);
    assert!((s.volume / (500.0 / 3.0 * PI) - 1.0).abs() < 1e-2, "{}", s.volume);
}

#[test]
fn damage_gives_an_error_and_never_a_crash() {
    assert_eq!(Model::new(b"solid cube").err(), Some(Error::WrongKind));
    assert_eq!(Model::new(file("").as_bytes()).err(), Some(Error::Empty));
    let text = file(CAN);
    for at in (0..text.len()).step_by(7) {
        // Cut short, and with one letter wrong.
        let mut wrong = text.clone().into_bytes();
        wrong[at] = b'9';
        for data in [&text.as_bytes()[..at], &wrong] {
            if let Ok(m) = Model::new(data) {
                m.mesh(0.1);
            }
        }
    }
}

/// Boxes, areas and the number of colours of what `kicad-cli pcb export glb` 10.0 makes of the same models.
#[test]
#[ignore = "needs KiCad's installed models"]
fn installed_models_match_kicad() {
    type Known = (&'static str, [f64; 3], [f64; 3], f64, usize);
    const KNOWN: [Known; 7] = [
        (
            "Capacitor_THT.3dshapes/CP_Radial_D10.0mm_P5.00mm",
            [-2.5, -4.994, -2.0],
            [7.5, 4.987, 10.0],
            563.08,
            4,
        ),
        (
            "Connector_USB.3dshapes/USB_C_Receptacle_GCT_USB4085",
            [-1.495, -8.61, -2.11],
            [7.445, 0.56, 3.45],
            628.66,
            3,
        ),
        (
            "Crystal.3dshapes/Crystal_HC49-U_Vertical",
            [-3.01, -2.325, -2.9],
            [7.89, 2.325, 13.1],
            418.41,
            2,
        ),
        (
            "Package_QFP.3dshapes/LQFP-48_7x7mm_P0.5mm",
            [-4.5, -4.5, 0.0],
            [4.5, 4.5, 1.5],
            182.52,
            3,
        ),
        // A coil whose surface goes round many times.
        (
            "Inductor_THT_Wurth.3dshapes/L_Wurth_WE-HCFT-2012_LeadDiameter1.5mm",
            [-0.922, -10.584, -3.8],
            [13.95, 10.584, 13.1],
            3996.68,
            4,
        ),
        // Half a ball that has both poles on its edge.
        (
            "LED_THT.3dshapes/LED_SideEmitter_Rectangular_W4.5mm_H1.6mm",
            [-0.98, -1.548, -2.5],
            [3.52, 0.8, 8.7],
            103.3,
            2,
        ),
        // Bent wire with rational surfaces that close on themselves.
        (
            "TestPoint.3dshapes/TestPoint_Loop_D2.50mm_Drill1.0mm_LowProfile",
            [-1.249, -0.25, -3.0],
            [1.25, 0.25, 2.349],
            18.904,
            1,
        ),
    ];
    let folder = Path::new("/Applications/KiCad/KiCad.app/Contents/SharedSupport/3dmodels");
    for (name, lo, hi, area, colours) in KNOWN {
        let data = std::fs::read(folder.join(format!("{name}.step"))).unwrap();
        let mesh = Model::new(&data).unwrap().mesh(0.01);
        let s = size(&mesh);
        for k in 0..3 {
            assert!(
                (s.lo[k] - lo[k]).abs() < 0.05 && (s.hi[k] - hi[k]).abs() < 0.05,
                "{name}: {:?} {:?}",
                s.lo,
                s.hi
            );
        }
        assert!((s.area / area - 1.0).abs() < 0.02, "{name}: {}", s.area);
        assert_eq!((mesh.pieces.len(), mesh.failed), (colours, 0), "{name}");
    }
}
