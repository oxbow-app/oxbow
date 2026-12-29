//! MySQL spatial values as text. The server sends a geometry in its internal format: a little-endian `u32`
//! SRID followed by the WKB. It is shown as WKT, with `SRID=n;` in front when the SRID is not 0, the way
//! PostGIS writes EWKT.
//!
//! MySQL keeps the coordinates of a geographic SRS in longitude-latitude order internally, but `ST_AsText`
//! and `ST_GeomFromText` follow the SRS's axis order, which for most of them (4326 included) puts latitude
//! first. [`WktStyle`] holds those SRIDs so the text matches what the server prints and parses.
//!
//! MariaDB stores the same format, but its SRIDs are plain numbers (coordinates are written as stored), and it
//! writes a `MULTIPOINT`'s points bare (`MULTIPOINT(1 2,3 4)`): it cannot parse the `MULTIPOINT((1 2),(3 4))`
//! form MySQL writes, so a value edited in the grid would not write back.

use std::collections::HashSet;
use std::fmt::Write as _;

/// How the session's server writes WKT, so geometries read the way its `ST_AsText` prints them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct WktStyle {
    /// The SRIDs of geographic SRSs whose first axis is latitude, as the session read them.
    latitude_first: HashSet<u32>,
    /// Whether a `MULTIPOINT`'s points are written `1 2` (MariaDB) rather than `(1 2)` (MySQL).
    bare_multipoints: bool,
}

impl WktStyle {
    /// MySQL's style, with the SRIDs the server puts latitude first for.
    pub(super) fn mysql(latitude_first: impl IntoIterator<Item = u32>) -> Self {
        Self {
            latitude_first: latitude_first.into_iter().collect(),
            bare_multipoints: false,
        }
    }

    /// MariaDB's style: coordinates as stored, bare `MULTIPOINT` members.
    pub(super) fn mariadb() -> Self {
        Self {
            latitude_first: HashSet::new(),
            bare_multipoints: true,
        }
    }

    fn swaps_axes(&self, srid: u32) -> bool {
        self.latitude_first.contains(&srid)
    }
}

/// The geographic SRSs whose first `AXIS` is a north or south one; MySQL 8.0 or later (older servers have
/// no geographic SRS, and the query fails there).
pub(super) const LATITUDE_FIRST_QUERY: &str = "SELECT SRS_ID FROM INFORMATION_SCHEMA.ST_SPATIAL_REFERENCE_SYSTEMS \
     WHERE DEFINITION LIKE 'GEOGCS%' \
     AND SUBSTRING(DEFINITION, LOCATE(',', DEFINITION, LOCATE('AXIS[', DEFINITION)) + 1, 5) IN ('NORTH', 'SOUTH')";

/// The WKT (with `SRID=n;` when the SRID is not 0) of a value in MySQL's internal format, or `None` when the
/// bytes are not a well-formed 2D geometry.
pub(super) fn geometry_text(bytes: &[u8], style: &WktStyle) -> Option<String> {
    let (srid, wkb) = bytes.split_first_chunk::<4>()?;
    let srid = u32::from_le_bytes(*srid);
    let mut reader = Reader {
        bytes: wkb,
        swap_axes: style.swaps_axes(srid),
        bare_multipoints: style.bare_multipoints,
    };
    let mut text = String::new();
    if srid != 0 {
        let _ = write!(text, "SRID={srid};");
    }
    reader.geometry(&mut text, true)?;
    reader.bytes.is_empty().then_some(text)
}

/// Reads WKB geometries one after another, writing their WKT.
struct Reader<'a> {
    bytes: &'a [u8],
    swap_axes: bool,
    bare_multipoints: bool,
}

impl Reader<'_> {
    /// One geometry with its byte order and type; `tagged` writes its type name (members of a `MULTIPOINT`,
    /// `MULTILINESTRING` and `MULTIPOLYGON` are written without it).
    fn geometry(&mut self, text: &mut String, tagged: bool) -> Option<()> {
        let little = match self.take::<1>()? {
            [0] => false,
            [1] => true,
            _ => return None,
        };
        let kind = self.u32(little)?;
        let name = match kind {
            1 => "POINT",
            2 => "LINESTRING",
            3 => "POLYGON",
            4 => "MULTIPOINT",
            5 => "MULTILINESTRING",
            6 => "MULTIPOLYGON",
            7 => "GEOMETRYCOLLECTION",
            _ => return None,
        };
        if tagged {
            text.push_str(name);
        }
        match kind {
            1 => {
                text.push('(');
                self.point(text, little)?;
                text.push(')');
                Some(())
            }
            2 => self.points(text, little),
            3 => self.list(text, little, |reader, text| reader.points(text, little)),
            4 if self.bare_multipoints => self.bare_points(text, little),
            4..=6 => self.members(text, little, false),
            _ => self.members(text, little, true),
        }
    }

    /// `(x y,x y,…)`.
    fn points(&mut self, text: &mut String, little: bool) -> Option<()> {
        self.list(text, little, |reader, text| reader.point(text, little))
    }

    /// A count and that many items, in parentheses and separated by commas; `EMPTY` when there are none.
    fn list(
        &mut self,
        text: &mut String,
        little: bool,
        mut item: impl FnMut(&mut Self, &mut String) -> Option<()>,
    ) -> Option<()> {
        let count = self.u32(little)?;
        if count == 0 {
            text.push_str(" EMPTY");
            return Some(());
        }
        text.push('(');
        for index in 0..count {
            if index > 0 {
                text.push(',');
            }
            item(self, text)?;
        }
        text.push(')');
        Some(())
    }

    /// A `MULTIPOINT`'s members as bare coordinates, `(x y,x y)`, the way MariaDB writes them. Each member is
    /// still a whole WKB point with its own byte order and type.
    fn bare_points(&mut self, text: &mut String, little: bool) -> Option<()> {
        self.list(text, little, |reader, text| {
            let member_little = match reader.take::<1>()? {
                [0] => false,
                [1] => true,
                _ => return None,
            };
            if reader.u32(member_little)? != 1 {
                return None;
            }
            reader.point(text, member_little)
        })
    }

    /// The members of a multi-geometry or a collection, each a whole WKB geometry with its own byte order.
    /// A `MULTIPOINT`'s points are written `(x y)`, as MySQL does.
    fn members(&mut self, text: &mut String, little: bool, tagged: bool) -> Option<()> {
        self.list(text, little, |reader, text| reader.geometry(text, tagged))
    }

    fn point(&mut self, text: &mut String, little: bool) -> Option<()> {
        let x = self.f64(little)?;
        let y = self.f64(little)?;
        if !(x.is_finite() && y.is_finite()) {
            return None;
        }
        let (first, second) = if self.swap_axes { (y, x) } else { (x, y) };
        let _ = write!(text, "{first} {second}");
        Some(())
    }

    fn u32(&mut self, little: bool) -> Option<u32> {
        let bytes = self.take::<4>()?;
        Some(if little {
            u32::from_le_bytes(bytes)
        } else {
            u32::from_be_bytes(bytes)
        })
    }

    fn f64(&mut self, little: bool) -> Option<f64> {
        let bytes = self.take::<8>()?;
        Some(if little {
            f64::from_le_bytes(bytes)
        } else {
            f64::from_be_bytes(bytes)
        })
    }

    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (head, rest) = self.bytes.split_first_chunk::<N>()?;
        self.bytes = rest;
        Some(*head)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Decodes the hex `HEX(geometry)` prints.
    fn text_of(hex: &str, latitude_first: &[u32]) -> Option<String> {
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).unwrap())
            .collect();
        geometry_text(&bytes, &WktStyle::mysql(latitude_first.iter().copied()))
    }

    #[test]
    fn a_cartesian_point_is_x_then_y_without_an_srid() {
        // HEX(ST_GeomFromText('POINT(10 20)', 0))
        let point = "00000000010100000000000000000024400000000000003440";
        assert_eq!(text_of(point, &[4326]).as_deref(), Some("POINT(10 20)"));
    }

    #[test]
    fn a_latitude_first_srs_shows_latitude_first_like_st_astext() {
        // HEX(ST_GeomFromText('POINT(10 20)', 4326)): stored as longitude 20, latitude 10.
        let point = "E6100000010100000000000000000034400000000000002440";
        assert_eq!(
            text_of(point, &[4326]).as_deref(),
            Some("SRID=4326;POINT(10 20)")
        );
        assert_eq!(
            text_of(point, &[]).as_deref(),
            Some("SRID=4326;POINT(20 10)")
        );
    }

    #[test]
    fn collections_nest_their_members_with_type_names() {
        // HEX(ST_GeomFromText('GEOMETRYCOLLECTION(POINT(1 2),LINESTRING(0 0,1 1))'))
        let collection = "000000000107000000020000000101000000000000000000F03F00000000000000400102000000\
                          0200000000000000000000000000000000000000000000000000F03F000000000000F03F";
        assert_eq!(
            text_of(collection, &[]).as_deref(),
            Some("GEOMETRYCOLLECTION(POINT(1 2),LINESTRING(0 0,1 1))")
        );
    }

    #[test]
    fn polygons_and_multi_geometries_follow_mysql_wkt() {
        let mut bytes = vec![0, 0, 0, 0];
        // MULTIPOINT((1 2),(3 4))
        bytes.extend([1, 4, 0, 0, 0, 2, 0, 0, 0]);
        for (x, y) in [(1.0_f64, 2.0_f64), (3.0, 4.0)] {
            bytes.extend([1, 1, 0, 0, 0]);
            bytes.extend(x.to_le_bytes());
            bytes.extend(y.to_le_bytes());
        }
        assert_eq!(
            geometry_text(&bytes, &WktStyle::default()).as_deref(),
            Some("MULTIPOINT((1 2),(3 4))")
        );

        let mut polygon = vec![0, 0, 0, 0, 1, 3, 0, 0, 0, 1, 0, 0, 0, 4, 0, 0, 0];
        for (x, y) in [(0.0_f64, 0.0_f64), (1.5, 0.0), (1.5, -2.25), (0.0, 0.0)] {
            polygon.extend(x.to_le_bytes());
            polygon.extend(y.to_le_bytes());
        }
        assert_eq!(
            geometry_text(&polygon, &WktStyle::default()).as_deref(),
            Some("POLYGON((0 0,1.5 0,1.5 -2.25,0 0))")
        );
    }

    #[test]
    fn mariadb_writes_multipoint_members_bare() {
        // HEX(ST_GeomFromText('MULTIPOINT(1 2,3 4)')) on MariaDB.
        let mut bytes = vec![0, 0, 0, 0, 1, 4, 0, 0, 0, 2, 0, 0, 0];
        for (x, y) in [(1.0_f64, 2.0_f64), (3.0, 4.0)] {
            bytes.extend([1, 1, 0, 0, 0]);
            bytes.extend(x.to_le_bytes());
            bytes.extend(y.to_le_bytes());
        }
        assert_eq!(
            geometry_text(&bytes, &WktStyle::mariadb()).as_deref(),
            Some("MULTIPOINT(1 2,3 4)")
        );
    }

    #[test]
    fn an_empty_collection_says_empty() {
        let empty = [0, 0, 0, 0, 1, 7, 0, 0, 0, 0, 0, 0, 0];
        assert_eq!(
            geometry_text(&empty, &WktStyle::default()).as_deref(),
            Some("GEOMETRYCOLLECTION EMPTY")
        );
    }

    #[test]
    fn big_endian_wkb_is_read_too() {
        let mut bytes = vec![0, 0, 0, 0, 0, 0, 0, 0, 1];
        bytes.extend(1.0_f64.to_be_bytes());
        bytes.extend(2.0_f64.to_be_bytes());
        assert_eq!(
            geometry_text(&bytes, &WktStyle::default()).as_deref(),
            Some("POINT(1 2)")
        );
    }

    #[test]
    fn malformed_bytes_are_not_text() {
        let none = WktStyle::default();
        assert_eq!(geometry_text(&[0x00, 0xe6], &none), None);
        // A point cut short, an unknown type, and bytes left over.
        assert_eq!(geometry_text(&[0, 0, 0, 0, 1, 1, 0, 0, 0, 0], &none), None);
        assert_eq!(geometry_text(&[0, 0, 0, 0, 1, 9, 0, 0, 0], &none), None);
        let mut trailing = vec![0, 0, 0, 0, 1, 7, 0, 0, 0, 0, 0, 0, 0];
        trailing.push(0);
        assert_eq!(geometry_text(&trailing, &none), None);
    }
}
