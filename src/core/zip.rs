//! A minimal ZIP writer for the generated resource pack: entries stored
//! uncompressed (STORE), which every resource-pack reader accepts and which
//! keeps the pack bytes deterministic (no timestamps, no compression noise).

use super::crypto::crc32;

/// One file the pack carries.
#[derive(Clone, Debug, PartialEq)]
pub struct ZipEntry {
    /// The in-archive path, `/`-separated (e.g. `assets/ruchat/chat/vip.png`).
    pub name: String,
    pub bytes: Vec<u8>,
}

/// Builds a STORE-only zip archive of `entries` (order preserved).
///
/// DOS timestamps are fixed to a constant so the same inputs always produce
/// the same bytes (the pack identity is its SHA-1).
pub fn write_zip(entries: &[ZipEntry]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    let mut count: u16 = 0;

    for entry in entries {
        let crc = crc32(&entry.bytes);
        let name = entry.name.as_bytes();
        let offset = out.len() as u32;
        let size = entry.bytes.len() as u32;

        // Local file header, version 2.0, no flags, STORE, fixed timestamp.
        out.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
        out.extend_from_slice(&0x0014u16.to_le_bytes()); // version needed
        out.extend_from_slice(&0x0000u16.to_le_bytes()); // flags
        out.extend_from_slice(&0x0000u16.to_le_bytes()); // method STORE
        out.extend_from_slice(&0x0000u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0x2100u16.to_le_bytes()); // mod date (1980-01-01 + 1 day)
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes()); // compressed
        out.extend_from_slice(&size.to_le_bytes()); // uncompressed
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(name);
        out.extend_from_slice(&entry.bytes);

        // Central directory record.
        central.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
        central.extend_from_slice(&0x0014u16.to_le_bytes()); // version made by
        central.extend_from_slice(&0x0014u16.to_le_bytes()); // version needed
        central.extend_from_slice(&0x0000u16.to_le_bytes()); // flags
        central.extend_from_slice(&0x0000u16.to_le_bytes()); // method
        central.extend_from_slice(&0x0000u16.to_le_bytes()); // time
        central.extend_from_slice(&0x2100u16.to_le_bytes()); // date
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // extra
        central.extend_from_slice(&0u16.to_le_bytes()); // comment
        central.extend_from_slice(&0u16.to_le_bytes()); // disk start
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
        central.extend_from_slice(&0u32.to_le_bytes()); // external attrs
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name);
        count += 1;
    }

    let central_offset = out.len() as u32;
    let central_size = central.len() as u32;
    out.extend_from_slice(&central);

    // End of central directory.
    out.extend_from_slice(&0x0605_4B50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // disk
    out.extend_from_slice(&0u16.to_le_bytes()); // cd disk
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    out.extend_from_slice(&central_size.to_le_bytes());
    out.extend_from_slice(&central_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes()); // comment len
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parses a STORE zip back: EOCD count, per-entry names and bytes.
    fn read_entries(zip: &[u8]) -> Vec<ZipEntry> {
        // Locate the EOCD at the end (no comment written).
        let eocd = zip.len() - 22;
        assert_eq!(&zip[eocd..eocd + 4], &0x0605_4B50u32.to_le_bytes());
        let count = u16::from_le_bytes([zip[eocd + 10], zip[eocd + 11]]) as usize;
        let cd_offset = u32::from_le_bytes([zip[eocd + 16], zip[eocd + 17], zip[eocd + 18], zip[eocd + 19]]) as usize;
        let mut out = Vec::new();
        let mut pos = cd_offset;
        for _ in 0..count {
            assert_eq!(&zip[pos..pos + 4], &0x0201_4B50u32.to_le_bytes());
            let crc = u32::from_le_bytes([zip[pos + 16], zip[pos + 17], zip[pos + 18], zip[pos + 19]]);
            let size = u32::from_le_bytes([zip[pos + 24], zip[pos + 25], zip[pos + 26], zip[pos + 27]]) as usize;
            let name_len = u16::from_le_bytes([zip[pos + 28], zip[pos + 29]]) as usize;
            let local = u32::from_le_bytes([zip[pos + 42], zip[pos + 43], zip[pos + 44], zip[pos + 45]]) as usize;
            let name = String::from_utf8(zip[pos + 46..pos + 46 + name_len].to_vec()).unwrap();
            let local_name_len = u16::from_le_bytes([zip[local + 26], zip[local + 27]]) as usize;
            let data_start = local + 30 + local_name_len;
            let data = zip[data_start..data_start + size].to_vec();
            assert_eq!(crc32(&data), crc, "entry '{}' checksum", name);
            out.push(ZipEntry { name, bytes: data });
            pos += 46 + name_len;
        }
        out
    }

    #[test]
    fn round_trips_entries() {
        let entries = vec![
            ZipEntry {
                name: "pack.mcmeta".into(),
                bytes: b"{\"pack\":{}}".to_vec(),
            },
            ZipEntry {
                name: "assets/ruchat/chat/vip.png".into(),
                bytes: vec![1, 2, 3, 4, 5],
            },
        ];
        let zip = write_zip(&entries);
        let read = read_entries(&zip);
        assert_eq!(read, entries);
    }

    #[test]
    fn same_bytes_for_same_input() {
        let entries = vec![ZipEntry {
            name: "a.txt".into(),
            bytes: b"hello".to_vec(),
        }];
        assert_eq!(write_zip(&entries), write_zip(&entries));
    }
}
