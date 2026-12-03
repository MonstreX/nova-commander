//! Tables built for the tests: a header, descriptors and records as dBase and Visual FoxPro write them.

/// A field's descriptor: name, kind, length, decimals, flags.
pub struct Spec<'a> {
    pub name: &'a str,
    pub kind: u8,
    pub len: u8,
    pub decimals: u8,
    pub flags: u8,
}

pub const fn spec(name: &str, kind: u8, len: u8, decimals: u8) -> Spec<'_> {
    Spec {
        name,
        kind,
        len,
        decimals,
        flags: 0,
    }
}

/// A table of kind `kind` with `fields`, `extension` after the 0x0D (Visual FoxPro's 263 bytes) and
/// `records` (each its bytes after the deletion flag; `*` first when it starts with it).
pub fn table(kind: u8, fields: &[Spec<'_>], extension: usize, records: &[&[u8]]) -> Vec<u8> {
    let record_len = 1 + fields
        .iter()
        .map(|f| {
            usize::from(f.len)
                + if f.kind == b'C' {
                    usize::from(f.decimals) << 8
                } else {
                    0
                }
        })
        .sum::<usize>();
    let start = 32 + 32 * fields.len() + 1 + extension;
    let mut bytes = vec![0u8; 32];
    bytes[0] = kind;
    bytes[1..4].copy_from_slice(&[124, 12, 3]);
    bytes[4..8].copy_from_slice(&u32::try_from(records.len()).unwrap().to_le_bytes());
    bytes[8..10].copy_from_slice(&u16::try_from(start).unwrap().to_le_bytes());
    bytes[10..12].copy_from_slice(&u16::try_from(record_len).unwrap().to_le_bytes());
    bytes[29] = 0x65;
    for field in fields {
        let mut descriptor = [0u8; 32];
        descriptor[..field.name.len()].copy_from_slice(field.name.as_bytes());
        descriptor[11] = field.kind;
        descriptor[16] = field.len;
        descriptor[17] = field.decimals;
        descriptor[18] = field.flags;
        bytes.extend_from_slice(&descriptor);
    }
    bytes.push(0x0D);
    bytes.extend(std::iter::repeat_n(0u8, extension));
    for record in records {
        let mut line = if record.first() == Some(&b'*') {
            record.to_vec()
        } else {
            let mut line = vec![b' '];
            line.extend_from_slice(record);
            line
        };
        line.resize(record_len, b' ');
        bytes.extend_from_slice(&line);
    }
    bytes.push(0x1A);
    bytes
}

/// `bytes` written as `name` in a new temporary folder.
pub fn file(name: &str, bytes: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    (folder, path)
}

/// A table of a name, a number and three records (the second deleted, the third's name in Windows'
/// Cyrillic), in a window of 80 x 25.
pub fn sample(options: crate::look::Options) -> (tempfile::TempDir, crate::look::Look) {
    let fields = [spec("NAME", b'C', 10, 0), spec("SUM", b'N', 8, 2)];
    let records: [&[u8]; 3] = [
        b"Ivanov        1.50",
        b"*Petrov       22.00",
        b"\xc0\xe1\xe2         333.25",
    ];
    let bytes = table(0x03, &fields, 0, &records);
    let (dir, path) = file("people.dbf", &bytes);
    let look = crate::look::Look::open(&path, options, (80, 25)).unwrap();
    (dir, look)
}
