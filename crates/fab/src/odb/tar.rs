//! A folder of files as one gzipped tar file, the way ODB++ is passed on.

use std::io::{self, Write};

use flate2::{Compression, write::GzEncoder};

/// One block of a tar file.
const BLOCK: usize = 512;

/// The files, by their paths inside, packed and compressed. Folders are made for every path.
pub(super) fn tgz(files: &[(String, Vec<u8>)], time: u64) -> io::Result<Vec<u8>> {
    let mut tar = vec![];
    let mut folders: Vec<String> = vec![];
    for (path, contents) in files {
        let mut at = 0;
        while let Some(slash) = path[at..].find('/') {
            let folder = format!("{}/", &path[..at + slash]);
            if !folders.contains(&folder) {
                header(&mut tar, &folder, 0, b'5', time)?;
                folders.push(folder);
            }
            at += slash + 1;
        }
        header(&mut tar, path, contents.len(), b'0', time)?;
        tar.extend_from_slice(contents);
        tar.resize(tar.len().next_multiple_of(BLOCK), 0);
    }
    // Two empty blocks end the file.
    tar.resize(tar.len() + 2 * BLOCK, 0);
    let mut zipped = GzEncoder::new(vec![], Compression::default());
    zipped.write_all(&tar)?;
    zipped.finish()
}

/// The ustar header of one file or folder.
fn header(tar: &mut Vec<u8>, path: &str, size: usize, kind: u8, time: u64) -> io::Result<()> {
    if path.len() > 99 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("the path {path} is too long"),
        ));
    }
    let mut block = [0u8; BLOCK];
    let mut put = |at: usize, text: &[u8]| block[at..at + text.len()].copy_from_slice(text);
    let mode: &[u8] = if kind == b'5' { b"0000755" } else { b"0000644" };
    put(0, path.as_bytes());
    put(100, mode);
    put(108, b"0000000");
    put(116, b"0000000");
    put(124, format!("{size:011o}").as_bytes());
    put(136, format!("{time:011o}").as_bytes());
    put(148, b"        ");
    put(156, &[kind]);
    put(257, b"ustar\x0000");
    let sum: u32 = block.iter().map(|&b| u32::from(b)).sum();
    block[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    tar.extend_from_slice(&block);
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Read;

    use flate2::read::GzDecoder;

    use super::*;

    #[test]
    fn files_and_their_folders_are_packed() {
        let files = vec![("job/matrix/matrix".to_owned(), b"STEP {\n}\n".to_vec())];
        let packed = tgz(&files, 0).unwrap();
        let mut tar = vec![];
        GzDecoder::new(&packed[..]).read_to_end(&mut tar).unwrap();
        // Two folders, the file's header and its block, and the two blocks at the end.
        assert_eq!(tar.len(), 6 * BLOCK);
        assert_eq!(&tar[..4], b"job/");
        assert_eq!(tar[156], b'5');
        assert_eq!(&tar[2 * BLOCK..2 * BLOCK + 17], b"job/matrix/matrix");
        assert_eq!(&tar[3 * BLOCK..3 * BLOCK + 6], b"STEP {");
        let header = &tar[2 * BLOCK..3 * BLOCK];
        let sum: u32 = header
            .iter()
            .enumerate()
            .map(|(i, &b)| if (148..156).contains(&i) { 32 } else { u32::from(b) })
            .sum();
        let written = u32::from_str_radix(std::str::from_utf8(&header[148..154]).unwrap(), 8).unwrap();
        assert_eq!(sum, written, "the checksum is that of the header");
        assert!(tgz(&[("a".repeat(120), vec![])], 0).is_err());
    }
}
