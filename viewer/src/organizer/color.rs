// SPDX-License-Identifier: AGPL-3.0-only
use super::visual::{Point, rgb};
use serde::{Deserialize, Serialize, de};
use std::{fmt, ops::Deref, str::FromStr};

/// An exact v1 #RRGGBB spelling and its derived Oklab point in one allocation
/// with the rest of the palette. Only the original spelling is persisted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    hex: [u8; 7],
    lab: Point,
}

impl Color {
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.hex).expect("validated ASCII color")
    }

    pub fn lab(&self) -> Point {
        self.lab
    }
}

impl FromStr for Color {
    type Err = &'static str;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        const INVALID: &str = "颜色必须为 #RRGGBB 格式";
        let hex = value.as_bytes().try_into().map_err(|_| INVALID)?;
        let lab = rgb(value).ok_or(INVALID)?;
        Ok(Self { hex, lab })
    }
}

impl Deref for Color {
    type Target = str;

    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl PartialEq<&str> for Color {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

impl Serialize for Color {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // Read from serde_json's scratch buffer without allocating a String.
        struct ReadColor;
        impl de::Visitor<'_> for ReadColor {
            type Value = Color;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("#RRGGBB")
            }

            fn visit_str<E: de::Error>(self, value: &str) -> Result<Color, E> {
                value.parse().map_err(E::custom)
            }
        }
        deserializer.deserialize_str(ReadColor)
    }
}

// The analyzer emits at most six colors. Collect those on the stack so a
// six-color v1 row needs just one allocation, without capping imported palettes.
pub(super) fn palette<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<Color>, D::Error> {
    struct Palette;
    impl<'de> de::Visitor<'de> for Palette {
        type Value = Vec<Color>;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("颜色列表")
        }

        fn visit_seq<A: de::SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<Color>, A::Error> {
            let Some(first) = seq.next_element::<Color>()? else {
                return Ok(Vec::new());
            };
            let mut inline = [first; 6];
            for i in 1..inline.len() {
                let Some(next) = seq.next_element()? else {
                    return Ok(inline[..i].to_vec());
                };
                inline[i] = next;
            }
            let mut colors = inline.to_vec();
            while let Some(next) = seq.next_element()? {
                colors.push(next);
            }
            colors.shrink_to_fit();
            Ok(colors)
        }
    }
    deserializer.deserialize_seq(Palette)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_hash_and_six_hex_digits_are_accepted() {
        for i in 0..7 {
            for byte in 0..=127 {
                let mut raw = *b"#abC123";
                raw[i] = byte;
                let expected = if i == 0 {
                    byte == b'#'
                } else {
                    byte.is_ascii_hexdigit()
                };
                let text = std::str::from_utf8(&raw).unwrap();
                assert_eq!(text.parse::<Color>().is_ok(), expected, "{text:?}");
            }
        }
    }

    #[test]
    fn short_and_long_palettes_preserve_order_and_reject_bad_trailing_colors() {
        #[derive(Deserialize)]
        struct Row(#[serde(deserialize_with = "palette")] Vec<Color>);
        for n in [0, 1, 2, 3, 4, 5, 6, 7, 128] {
            let mut hex = (0..n).map(|i| format!("#{i:06X}")).collect::<Vec<_>>();
            let bytes = serde_json::to_vec(&hex).unwrap();
            let Row(colors) = serde_json::from_reader(&bytes[..]).unwrap();
            assert_eq!(serde_json::to_vec(&colors).unwrap(), bytes);
            hex.push("#ffxxff".into());
            assert!(serde_json::from_slice::<Row>(&serde_json::to_vec(&hex).unwrap()).is_err());
        }
    }

    #[test]
    fn mixed_case_swatch_keeps_its_text_and_exact_oklab_value() {
        for n in 0..4096_u32 {
            let hex = format!("#{:02X}{:02x}{:02X}", n % 256, (n * 13) % 256, n / 16);
            let color: Color = hex.parse().unwrap();
            assert_eq!(
                color.lab().map(f32::to_bits),
                rgb(&hex).unwrap().map(f32::to_bits)
            );
            assert_eq!(color.to_string(), hex);
            let json = serde_json::to_string(&color).unwrap();
            assert_eq!(json, format!(r#""{hex}""#));
            assert_eq!(serde_json::from_str::<Color>(&json).unwrap(), color);
        }
        let escaped: Color = serde_json::from_str(r#""\u0023aBcDef""#).unwrap();
        assert_eq!(escaped, "#aBcDef");
    }
}
