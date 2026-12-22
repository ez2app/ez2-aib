// The AIB icon as a Windows resource file (`.res`), so `aib-start.exe` carries it and the
// shortcut shows it ("the shell shows exe's own icon", aib-sys `winshortcut`). One file, read by
// build.rs (`include!`) and tested in the crate (`mod icon_res`), as aibd's `starter_rule.rs`:
// no crate and no resource compiler is needed, the MSVC linker takes a `.res` as it is.

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;

/// A `.res` entry: a 32-byte header (numbered type and name, no language), the data, padded to 4.
fn entry(kind: u16, id: u16, flags: u16, data: &[u8], out: &mut Vec<u8>) {
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(32u32.to_le_bytes());
    for n in [0xffff, kind, 0xffff, id] {
        out.extend(n.to_le_bytes());
    }
    out.extend(0u32.to_le_bytes()); // data version
    out.extend(flags.to_le_bytes());
    out.extend(0u16.to_le_bytes()); // language: neutral
    out.extend([0u8; 8]); // version, characteristics
    out.extend(data);
    out.resize(out.len().next_multiple_of(4), 0);
}

/// `ico` (an `.ico` file) as a `.res`: every picture as an icon 1, 2, …, and the group 1 that
/// names them. `None` = not an `.ico`, or a picture that is not all there.
pub fn icon_res(ico: &[u8]) -> Option<Vec<u8>> {
    let half = |at: usize| Some(u16::from_le_bytes(ico.get(at..at + 2)?.try_into().ok()?));
    let word = |at: usize| Some(u32::from_le_bytes(ico.get(at..at + 4)?.try_into().ok()?));
    let count = half(4)?;
    if half(0)? != 0 || half(2)? != 1 || count == 0 {
        return None;
    }
    let mut out = Vec::new();
    // the empty first entry that says "this is a 32-bit resource file"
    entry(0, 0, 0, &[], &mut out);
    let mut group = ico.get(..6)?.to_vec();
    for i in 0..count {
        let at = 6 + 16 * usize::from(i);
        let (len, from) = (word(at + 8)? as usize, word(at + 12)? as usize);
        let picture = ico.get(from..from.checked_add(len)?)?;
        if picture.is_empty() {
            return None;
        }
        entry(RT_ICON, i + 1, 0x1010, picture, &mut out);
        // the same 12 bytes as in the file (size, colours, length), then the icon's number
        // where the file has the place
        group.extend(ico.get(at..at + 12)?);
        group.extend((i + 1).to_le_bytes());
    }
    entry(RT_GROUP_ICON, 1, 0x1030, &group, &mut out);
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ICO: &[u8] = include_bytes!("../assets/aib.ico");

    /// Every entry of a `.res`: its type, its name and its data.
    fn entries(mut b: &[u8]) -> Vec<(u16, u16, Vec<u8>)> {
        let mut out = Vec::new();
        while !b.is_empty() {
            let len = u32::from_le_bytes(b[..4].try_into().unwrap()) as usize;
            assert_eq!(b[4..8], 32u32.to_le_bytes(), "reason: header_size");
            let n = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
            assert_eq!((n(8), n(12)), (0xffff, 0xffff), "reason: not_numbered");
            out.push((n(10), n(14), b[32..32 + len].to_vec()));
            b = &b[(32 + len).next_multiple_of(4)..];
        }
        out
    }

    #[test]
    fn every_picture_of_the_icon_is_in_the_program_and_the_group_names_it() {
        let all = entries(&icon_res(ICO).unwrap());
        assert_eq!(all[0], (0, 0, vec![]), "reason: first_entry");
        let (kind, name, group) = all.last().unwrap();
        assert_eq!((*kind, *name), (14, 1), "reason: group");
        let count = usize::from(u16::from_le_bytes([group[4], group[5]]));
        assert_eq!(group[..6], ICO[..6], "reason: group_head");
        assert_eq!((count, all.len()), (6, 8), "reason: pictures_lost");
        let mut sizes = Vec::new();
        for i in 0..count {
            let g = &group[6 + 14 * i..20 + 14 * i];
            let len = u32::from_le_bytes(g[8..12].try_into().unwrap()) as usize;
            let id = u16::from_le_bytes([g[12], g[13]]);
            let (kind, name, data) = &all[usize::from(id)];
            assert_eq!((*kind, *name), (3, id), "reason: group_names_another");
            assert_eq!(data.len(), len, "reason: length");
            // a PNG, whose own width is the width the group says (0 = 256)
            assert!(data.starts_with(b"\x89PNG"), "reason: not_a_picture");
            let width = u32::from_be_bytes(data[16..20].try_into().unwrap());
            assert_eq!(width % 256, u32::from(g[0]), "reason: wrong_picture");
            sizes.push(width);
        }
        assert_eq!(sizes, [16, 24, 32, 48, 64, 256], "reason: sizes");
    }

    #[test]
    fn a_file_that_is_not_a_whole_icon_is_refused() {
        assert!(icon_res(b"").is_none(), "reason: empty");
        assert!(icon_res(b"\x89PNG\r\n\x1a\n").is_none(), "reason: png");
        assert!(icon_res(&ICO[..ICO.len() - 1]).is_none(), "reason: cut");
        let mut far = ICO.to_vec();
        far[18..22].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(icon_res(&far).is_none(), "reason: place_outside");
        assert!(icon_res(&[0, 0, 1, 0, 0, 0]).is_none(), "reason: none");
    }
}
