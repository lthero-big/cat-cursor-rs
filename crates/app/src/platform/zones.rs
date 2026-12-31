//! Windows Set 1 物理位置。忽略释放、溢出及未知设备自定义键。
use cat_core::KeyZone;

pub(super) fn physical(scan: u16, extended: bool, pause: bool) -> Option<KeyZone> {
    let n = if pause {
        5
    } else if extended {
        match scan {
            0x5b => 12,
            0x1d | 0x38 | 0x5c | 0x5d | 0x48 | 0x4b | 0x4d | 0x50 | 0x52 | 0x53 => 14,
            0x1c | 0x4f | 0x51 => 11,
            0x35 | 0x37 | 0x47 | 0x49 => 5,
            _ => return None,
        }
    } else {
        match scan {
            // Esc、数字行、Q 行及 F1–F12
            0x01..=0x03 | 0x0f..=0x10 | 0x29 | 0x3b..=0x3c => 0,
            0x04..=0x05 | 0x11..=0x12 | 0x3d..=0x3e => 1,
            0x06 | 0x13..=0x14 | 0x3f..=0x40 => 2,
            0x07..=0x08 | 0x15..=0x16 | 0x41..=0x42 => 3,
            0x09..=0x0a | 0x17..=0x18 | 0x43..=0x44 => 4,
            0x0b..=0x0e | 0x19..=0x1b | 0x2b | 0x37 | 0x45..=0x4a | 0x57..=0x58 => 5,
            // A 行、Z 行及数字小键盘
            0x3a | 0x1e | 0x2c | 0x56 => 6,
            0x1f..=0x20 | 0x2d..=0x2e => 7,
            0x21..=0x22 | 0x2f..=0x30 => 8,
            0x23..=0x24 | 0x31..=0x32 => 9,
            0x25..=0x26 | 0x33..=0x34 => 10,
            0x27..=0x28 | 0x1c | 0x35 | 0x4b..=0x51 => 11,
            0x1d | 0x2a | 0x38 => 12,
            0x39 => 13,
            0x36 | 0x52..=0x53 => 14,
            _ => return None,
        }
    };
    Some(KeyZone::ALL[n])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn physical_rows_and_extensions() {
        for (start, sides) in [
            (0x01, "LLLLLLRRRRRRRR"),
            (0x0f, "LLLLLLRRRRRRRR"),
            (0x1d, "LLLLLLRRRRRRLLR"),
            (0x2c, "LLLLLRRRRRRRLSL"),
            (0x3b, "LLLLLLRRRR"),
            (0x45, "RRRRRRRRRRRRRRR"),
            (0x56, "LRR"),
        ] {
            for (i, side) in sides.chars().enumerate() {
                let z = physical(start + i as u16, false, false).unwrap();
                assert_eq!(
                    if z == KeyZone::SPACE {
                        'S'
                    } else if z.left() {
                        'L'
                    } else {
                        'R'
                    },
                    side
                );
            }
        }
        for scan in [0x1c, 0x1d, 0x35, 0x38, 0x48, 0x4b, 0x4d, 0x50, 0x5c] {
            assert!(!physical(scan, true, false).unwrap().left());
        }
        assert!(physical(0x5b, true, false).unwrap().left());
        assert_eq!(physical(0xff, false, false), None);
    }
}
