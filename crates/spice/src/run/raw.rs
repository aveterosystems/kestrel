//! Reading the raw file ngspice writes with `-r`: a text header, then the values as binary
//! doubles or as text.
//!
//! The format is described in the ngspice manual, section 17.5 "Batch mode", and in
//! src/frontend/rawfile.c of ngspice.

use super::{Results, Vector};

/// The first plot in the file, or what is wrong with it. A noise analysis writes a second plot,
/// of the noise integrated over the band, which goes into its totals.
pub(crate) fn read(bytes: &[u8]) -> Result<Results, String> {
    let (mut results, rest) = plot(bytes)?;
    if results.plot.starts_with("Noise Spectral") {
        let (totals, _) = plot(rest)?;
        // ngspice names them `v(onoise_total)` in some files and `onoise_total` in others.
        let bare = |name: String| match name.strip_prefix("v(").and_then(|n| n.strip_suffix(')')) {
            Some(inside) => inside.to_owned(),
            None => name,
        };
        let named = totals.vectors.into_iter().map(|v| Vector {
            name: bare(v.name),
            ..v
        });
        results.totals = named.collect();
    }
    Ok(results)
}

/// One plot, and what follows it.
fn plot(bytes: &[u8]) -> Result<(Results, &[u8]), String> {
    let (header, body, binary) = split(bytes).ok_or("ngspice wrote no results.")?;
    let header = String::from_utf8_lossy(header);
    let line = |name: &str| header.lines().find_map(|l| l.strip_prefix(name)).map(str::trim);
    let plot = line("Plotname:").unwrap_or_default().to_owned();
    let complex = line("Flags:").is_some_and(|f| f.contains("complex"));
    let count = |name| {
        line(name)
            .and_then(|n| n.parse::<usize>().ok())
            .ok_or("The results can't be read.")
    };
    let (variables, points) = (count("No. Variables:")?, count("No. Points:")?);
    let mut vectors: Vec<Vector> = header
        .lines()
        .skip_while(|l| !l.starts_with("Variables:"))
        .skip(1)
        .take(variables)
        .filter_map(|l| {
            let mut words = l.split_whitespace().skip(1);
            Some(Vector {
                name: words.next()?.to_owned(),
                unit: words.next()?.to_owned(),
                ..Vector::default()
            })
        })
        .collect();
    if vectors.len() != variables {
        return Err("The results can't be read.".into());
    }
    let width = 1 + usize::from(complex);
    let (numbers, rest) = if binary {
        let count = variables * points * width;
        (doubles(body, count), body.get(count * 8..).unwrap_or_default())
    } else {
        texts(body)
    };
    if numbers.len() < variables * points * width {
        return Err("The results end early.".into());
    }
    for (at, number) in numbers.chunks(width).take(variables * points).enumerate() {
        let vector = &mut vectors[at % variables];
        vector.values.push(number[0]);
        if complex {
            vector.imaginary.push(number[1]);
        }
    }
    // An operating point and integrated noise are one point, with no scale before their vectors.
    let scale = if plot.starts_with("Operating Point") || plot.starts_with("Integrated Noise") {
        Vector::default()
    } else {
        vectors.remove(0)
    };
    let results = Results {
        plot,
        scale,
        vectors,
        totals: vec![],
    };
    Ok((results, rest))
}

/// The header, the values, and whether they are binary.
fn split(bytes: &[u8]) -> Option<(&[u8], &[u8], bool)> {
    for (marker, binary) in [(&b"Binary:\n"[..], true), (&b"Values:\n"[..], false)] {
        if let Some(at) = bytes.windows(marker.len()).position(|w| w == marker) {
            return Some((&bytes[..at], &bytes[at + marker.len()..], binary));
        }
    }
    None
}

/// `count` little-endian doubles, as ngspice writes them on the machines it runs on here.
fn doubles(body: &[u8], count: usize) -> Vec<f64> {
    let (whole, _) = body.as_chunks::<8>();
    whole.iter().take(count).map(|b| f64::from_le_bytes(*b)).collect()
}

/// Text values: each point starts with its number, and complex values are `re,im`. They end
/// where the next plot begins.
fn texts(body: &[u8]) -> (Vec<f64>, &[u8]) {
    let end = body.windows(6).position(|w| w == b"Title:").unwrap_or(body.len());
    let text = String::from_utf8_lossy(&body[..end]);
    let mut numbers = vec![];
    for line in text.lines() {
        let mut words = line.split_whitespace();
        let value = match (words.next(), words.next()) {
            (Some(_index), Some(value)) => value,
            (Some(value), None) => value,
            _ => continue,
        };
        numbers.extend(value.split(',').filter_map(|n| n.parse::<f64>().ok()));
    }
    (numbers, &body[end..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_values_are_read() {
        let file = "Title: t\nPlotname: AC Analysis\nFlags: complex\nNo. Variables: 2\nNo. Points: 2\n\
                    Variables:\n\t0\tfrequency\tfrequency\tgrid=3\n\t1\tv(a)\tvoltage\nValues:\n\
                    0\t1.0,0.0\n\t0.5,-0.5\n\n1\t10.0,0.0\n\t0.25,0.25\n";
        let results = read(file.as_bytes()).unwrap();
        assert_eq!(results.plot, "AC Analysis");
        assert_eq!(results.scale.values, [1.0, 10.0]);
        assert_eq!(results.vectors[0].name, "v(a)");
        assert_eq!(results.vectors[0].values, [0.5, 0.25]);
        assert_eq!(results.vectors[0].imaginary, [-0.5, 0.25]);
    }

    #[test]
    fn an_operating_point_has_no_scale() {
        let file = "Plotname: Operating Point\nFlags: real\nNo. Variables: 2\nNo. Points: 1\n\
                    Variables:\n\t0\tv(/in)\tvoltage\n\t1\ti(r1)\tcurrent\nValues:\n0\t10\n\t-2.5e-3\n";
        let results = read(file.as_bytes()).unwrap();
        assert!(results.scale.values.is_empty());
        assert_eq!(results.vector("V(/in)").unwrap().values, [10.0]);
        assert_eq!(results.vector("i(r1)").unwrap().values, [-2.5e-3]);
    }

    #[test]
    fn binary_values_are_read() {
        let mut file = b"Plotname: Transient Analysis\nFlags: real\nNo. Variables: 2\nNo. Points: 2\n\
                         Variables:\n\t0\ttime\ttime\n\t1\tv(a)\tvoltage\nBinary:\n"
            .to_vec();
        for value in [0.0f64, 1.0, 1e-3, 2.0] {
            file.extend(value.to_le_bytes());
        }
        let results = read(&file).unwrap();
        assert_eq!(results.scale.values, [0.0, 1e-3]);
        assert_eq!(results.vectors[0].values, [1.0, 2.0]);
        assert!(read(&file[..file.len() - 8]).is_err());
    }

    #[test]
    fn noise_has_its_totals_from_the_second_plot() {
        let mut file = b"Title: t\nPlotname: Noise Spectral Density Curves\nFlags: real\nNo. Variables: 2\n\
                         No. Points: 2\nVariables:\n\t0\tfrequency\tfrequency\n\t1\tonoise_spectrum\tvoltage\nBinary:\n"
            .to_vec();
        for value in [1.0f64, 4e-9, 10.0, 3e-9] {
            file.extend(value.to_le_bytes());
        }
        file.extend(
            b"Title: t\nPlotname: Integrated Noise\nFlags: real\nNo. Variables: 1\nNo. Points: 1\n\
              Variables:\n\t0\tonoise_total\tvoltage\nBinary:\n",
        );
        file.extend(2e-6f64.to_le_bytes());
        let results = read(&file).unwrap();
        assert_eq!(results.scale.values, [1.0, 10.0]);
        assert_eq!(results.vectors[0].values, [4e-9, 3e-9]);
        assert_eq!(results.totals[0].name, "onoise_total");
        assert_eq!(results.totals[0].values, [2e-6]);
    }
}
